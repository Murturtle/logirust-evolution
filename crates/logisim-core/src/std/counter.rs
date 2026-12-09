//! Port of `std.memory.Counter` (+ `CounterAttributes`).
//!
//! NOTE: the poker, logger and dynamic `CounterShape` are not ported.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Font, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE, V_CENTER, V_TOP};
use crate::std::gates::PaintInfo;
use crate::std::io::compute_label_field;
use crate::std::memory::{draw_clock, draw_port, draw_port_label, update_clock, Trigger};
use crate::std::register::{to_hex_string, LabelLoc};

pub const NAME: &str = "Counter";
/// `Counter.DELAY`
pub const DELAY: i32 = 8;
pub const OUT: usize = 0;
pub const IN: usize = 1;
pub const CK: usize = 2;
pub const CLR: usize = 3;
pub const LD: usize = 4;
pub const UD: usize = 5;
pub const EN: usize = 6;
pub const CARRY: usize = 7;

const CONTROL_HEIGHT: i32 = 110;
const DATA_ROW_HEIGHT: i32 = 20;
/// `GraphicsUtil.CONTROL_WIDTH` / `DATA_SINGLE_WIDTH` / `DATA_MULTI_WIDTH`
const CONTROL_WIDTH: f64 = 2.0;
const DATA_SINGLE_WIDTH: f64 = 3.0;
const DATA_MULTI_WIDTH: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnGoal {
    Wrap,
    Stay,
    Continue,
    Load,
}

impl OnGoal {
    pub const ALL: [OnGoal; 4] = [OnGoal::Wrap, OnGoal::Stay, OnGoal::Continue, OnGoal::Load];
    pub fn name(self) -> &'static str {
        match self {
            OnGoal::Wrap => "wrap",
            OnGoal::Stay => "stay",
            OnGoal::Continue => "continue",
            OnGoal::Load => "load",
        }
    }
    pub fn parse(s: &str) -> Option<OnGoal> {
        OnGoal::ALL.into_iter().find(|g| g.name() == s)
    }
    pub fn display_key(self) -> &'static str {
        match self {
            OnGoal::Wrap => "counterGoalWrap",
            OnGoal::Stay => "counterGoalStay",
            OnGoal::Continue => "counterGoalContinue",
            OnGoal::Load => "counterGoalLoad",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CounterAttributes {
    pub width: BitWidth,
    /// `ATTR_MAX` (unsigned 64-bit)
    pub max: u64,
    pub on_goal: OnGoal,
    /// `StdAttr.EDGE_TRIGGER`: rising or falling
    pub trigger: Trigger,
    pub label: String,
    pub label_font: Option<String>,
    pub label_loc: LabelLoc,
    pub show_in_tab: bool,
    pub classic: bool,
}

impl Default for CounterAttributes {
    fn default() -> Self {
        CounterAttributes {
            width: BitWidth::create(8),
            max: 0xFF,
            on_goal: OnGoal::Wrap,
            trigger: Trigger::Rising,
            label: String::new(),
            label_font: None,
            label_loc: LabelLoc::Dir(Direction::North),
            show_in_tab: false,
            classic: false,
        }
    }
}

impl CounterAttributes {
    fn mask(&self) -> u64 {
        self.width.mask() as u64
    }

    /// `CounterAttributes.setValue(WIDTH)`: the maximum follows the width.
    pub fn set_width(&mut self, new_width: BitWidth) {
        if self.width == new_width {
            return;
        }
        let mask = new_width.mask() as u64;
        let old_max = self.max;
        let new_max = if new_width.width() < self.width.width() {
            mask & old_max
        } else {
            mask
        };
        self.max = new_max;
        self.width = new_width;
    }

    /// `CounterAttributes.setValue(ATTR_MAX)`: masked with the width.
    pub fn set_max(&mut self, v: u64) {
        self.max = self.mask() & v;
    }
}

/// `Counter.getSymbolWidth`
pub fn symbol_width(bits: i32) -> i32 {
    150 + ((bits - 8) / 5) * 10
}

fn bits_per_data_row(bits: i32) -> i32 {
    if bits <= 8 {
        1
    } else if bits <= 32 {
        4
    } else {
        8
    }
}

fn data_row_count(bits: i32) -> i32 {
    let per = bits_per_data_row(bits);
    (bits + per - 1) / per
}

fn first_data_row_bit(row: i32, bits: i32) -> i32 {
    row * bits_per_data_row(bits)
}

fn last_data_row_bit(row: i32, bits: i32) -> i32 {
    (bits - 1).min(first_data_row_bit(row, bits) + bits_per_data_row(bits) - 1)
}

fn data_row_label(row: i32, bits: i32) -> String {
    let (f, l) = (first_data_row_bit(row, bits), last_data_row_bit(row, bits));
    if f == l {
        f.to_string()
    } else {
        format!("{f}-{l}")
    }
}

fn data_row_value(value: &Value, row: i32, bits: i32) -> String {
    let (f, l) = (first_data_row_bit(row, bits), last_data_row_bit(row, bits));
    let mut s = String::new();
    for bit in (f..=l).rev() {
        let b = value.get(bit);
        s.push(if b == Value::TRUE {
            '1'
        } else if b == Value::FALSE {
            '0'
        } else if b == Value::UNKNOWN {
            '?'
        } else {
            '!'
        });
    }
    s
}

fn evolution_height(bits: i32) -> i32 {
    CONTROL_HEIGHT + DATA_ROW_HEIGHT * data_row_count(bits)
}

pub fn control_value_bounds(bits: i32) -> Bounds {
    let len = (bits + 3) / 4;
    let value_width = len * 8;
    let preferred_x = symbol_width(bits) - 25 - value_width / 2;
    let right_edge = 20 + symbol_width(bits);
    Bounds::create(
        preferred_x.min(right_edge - value_width),
        22,
        value_width,
        16,
    )
}

pub fn offset_bounds(a: &CounterAttributes) -> Bounds {
    let w = a.width.width();
    if a.classic {
        Bounds::create(-30, -20, 30, 40)
    } else {
        Bounds::create(0, 0, symbol_width(w) + 40, evolution_height(w))
    }
}

/// `configurePorts`: (offset, type, width) by port index.
pub fn ports(a: &CounterAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let w = a.width;
    let one = BitWidth::ONE;
    if a.classic {
        vec![
            (l(0, 0), PortType::Output, w),
            (l(-30, 0), PortType::Input, w),
            (l(-20, 20), PortType::Input, one),
            (l(-10, 20), PortType::Input, one),
            (l(-30, -10), PortType::Input, one),
            (l(-20, -20), PortType::Input, one),
            (l(-30, 10), PortType::Input, one),
            (l(0, 10), PortType::Output, one),
        ]
    } else {
        let sw = symbol_width(w.width());
        let (out, inp) = if w.width() == 1 {
            (l(sw + 40, 120), l(0, 120))
        } else {
            (l(sw + 40, 110), l(0, 110))
        };
        vec![
            (out, PortType::Output, w),
            (inp, PortType::Input, w),
            (l(0, 80), PortType::Input, one),
            (l(0, 20), PortType::Input, one),
            (l(0, 30), PortType::Input, one),
            (l(0, 50), PortType::Input, one),
            (l(0, 70), PortType::Input, one),
            (l(40 + sw, 50), PortType::Output, one),
        ]
    }
}

/// Label text field (`computeLabelTextField(AVOID_SIDES)`).
pub fn label_field(a: &CounterAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() {
        return None;
    }
    let bds = offset_bounds(a).translate(loc.x(), loc.y());
    let (x, y, h, v) = compute_label_field(2 | 8, a.label_loc, Direction::West, bds);
    Some((a.label.clone(), x, y, h, v))
}

/// `Counter.propagate`: returns the new (value, last clock) and the outputs, or `None` for the
/// case where Java's `propagate` throws (a `NullPointerException` when the stored value is
/// undefined at an active edge without load): the clock state is still updated.
pub struct CounterResult {
    pub value: Value,
    pub last_clock: Value,
    /// (value, carry) to drive; `None` when Java threw before `setPort`.
    pub outputs: Option<(Value, bool)>,
}

pub fn propagate(
    a: &CounterAttributes,
    state: Option<(Value, Value)>,
    rd: &dyn Fn(usize) -> Value,
) -> CounterResult {
    // `AppPreferences.Memory_Startup_Unknown` defaults to false.
    let (old_val, mut last) = state.unwrap_or((Value::create_known(a.width, 0), Value::FALSE));
    let data_width = a.width;
    let max = i128::from(a.max);
    let clock = rd(CK);
    let triggered = update_clock(&mut last, clock, a.trigger);

    let new_value;
    let carry;
    if rd(CLR) == Value::TRUE {
        new_value = Value::create_known(data_width, 0);
        carry = false;
    } else {
        let ld = rd(LD) == Value::TRUE;
        let en = rd(EN) != Value::FALSE;
        let up_count = rd(UD) != Value::FALSE;
        let old_value = i128::from(old_val.to_long_value() as u64);
        let load_value = i128::from(rd(IN).to_long_value() as u64);
        let masked_load = |v: i128| if v > max { v & max } else { v };
        let new_val: Option<i128> = if !triggered {
            Some(i128::from(old_val.to_long_value() as u64))
        } else if ld {
            Some(masked_load(load_value))
        } else if !old_val.is_fully_defined() {
            None
        } else if en {
            let goal = if up_count { max } else { 0 };
            if old_value == goal {
                match a.on_goal {
                    OnGoal::Wrap => Some(if up_count { 0 } else { max }),
                    OnGoal::Stay => Some(old_value),
                    OnGoal::Load => Some(masked_load(load_value)),
                    OnGoal::Continue => Some(if up_count {
                        old_value + 1
                    } else {
                        old_value - 1
                    }),
                }
            } else {
                Some(if up_count {
                    old_value + 1
                } else {
                    old_value - 1
                })
            }
        } else {
            Some(old_value)
        };
        match new_val {
            None => {
                // `Value.createError`, then `newVal.compareTo(...)` throws a NullPointerException
                // QUIRK (kept): Java never reaches `data.value = ...`/`setPort` here.
                return CounterResult {
                    value: old_val,
                    last_clock: last,
                    outputs: None,
                };
            }
            Some(v) => {
                new_value = Value::create_known(data_width, v as i64);
                let comp_val = if up_count { max } else { 0 };
                carry = v == comp_val;
            }
        }
    }
    CounterResult {
        value: new_value,
        last_clock: last,
        outputs: Some((new_value, carry)),
    }
}

// ---- painting ----

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &CounterAttributes, state: Option<Value>) {
    if a.classic {
        paint_classic(g, info, a, state);
        return;
    }
    let (x, y) = (info.loc.x(), info.loc.y());
    draw_control(g, info, a, state, x, y);
    let w = a.width.width();
    for row in 0..data_row_count(w) {
        draw_data_block(g, info, a, state, x, y + CONTROL_HEIGHT, row, w);
    }
}

fn paint_classic(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &CounterAttributes,
    state: Option<Value>,
) {
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let width = a.width.width();
    let ps = ports(a);
    let (txt_a, txt_b);
    if info.show_state {
        let val = state.map_or(0, |v| v.to_long_value());
        let s = to_hex_string(width, val);
        if s.len() <= 4 {
            txt_a = s;
            txt_b = None;
        } else {
            let split = s.len() - 4;
            txt_a = s[..split].to_string();
            txt_b = Some(s[split..].to_string());
        }
    } else {
        txt_a = crate::library::STD.get("counterLabel");
        txt_b = Some(format!("({width}b)"));
    }
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    if txt_b.is_none() {
        draw_port_label(g, info, ps[IN].0, IN, "D", Direction::East);
        draw_port_label(g, info, ps[OUT].0, OUT, "Q", Direction::West);
    } else {
        draw_port(g, info, ps[IN].0, IN);
        draw_port(g, info, ps[OUT].0, OUT);
    }
    g.set_color(Color::from_rgb(0x999999)); // COMPONENT_SECONDARY_COLOR
    draw_port(g, info, ps[LD].0, LD);
    draw_port(g, info, ps[UD].0, UD);
    draw_port(g, info, ps[CARRY].0, CARRY);
    draw_port_label(g, info, ps[CLR].0, CLR, "0", Direction::South);
    draw_port_label(
        g,
        info,
        ps[EN].0,
        EN,
        &crate::library::STD.get("counterEnableLabel"),
        Direction::East,
    );
    g.set_color(info.component_color);
    draw_clock(g, info, ps[CK].0, Direction::North);
    match txt_b {
        None => g.draw_text(&txt_a, bds.x() + 15, bds.y() + 4, H_CENTER, V_TOP),
        Some(b) => {
            g.draw_text(&txt_a, bds.x() + 15, bds.y() + 3, H_CENTER, V_TOP);
            g.draw_text(&b, bds.x() + 15, bds.y() + 15, H_CENTER, V_TOP);
        }
    }
}

fn clock_symbol(g: &mut dyn Graphics, x: i32, y: i32) {
    g.set_stroke_width(2.0);
    g.draw_polyline(&[x + 1, x + 8, x + 1], &[y - 4, y, y + 4]);
    g.set_stroke_width(1.0);
}

fn draw_control(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &CounterAttributes,
    state: Option<Value>,
    xpos: i32,
    ypos: i32,
) {
    let ps = ports(a);
    g.set_stroke_width(CONTROL_WIDTH);
    let width = a.width.width();
    let sw = symbol_width(width);
    let top_x = [
        xpos + 30,
        xpos + 30,
        xpos + 20,
        xpos + 20,
        xpos + 20 + sw,
        xpos + 20 + sw,
        xpos + 10 + sw,
        xpos + 10 + sw,
    ];
    let top_y = [
        ypos + 110,
        ypos + 100,
        ypos + 100,
        ypos,
        ypos,
        ypos + 100,
        ypos + 100,
        ypos + 110,
    ];
    g.set_color(info.component_color);
    g.draw_polyline(&top_x, &top_y);
    clock_symbol(g, xpos + 20, ypos + 80);
    clock_symbol(g, xpos + 20, ypos + 90);
    // label
    let max = a.max;
    let mut is_ctrm = max == a.width.mask() as u64;
    is_ctrm |= a.on_goal == OnGoal::Continue;
    let label = if is_ctrm {
        format!("CTR{width}")
    } else {
        format!("CTR DIV0x{max:x}")
    };
    g.draw_centered_text(&label, xpos + (sw / 2) + 20, ypos + 5);
    g.set_stroke_width(CONTROL_WIDTH);
    // reset input
    g.draw_line(xpos, ypos + 20, xpos + 20, ypos + 20);
    g.draw_text("R", xpos + 30, ypos + 20, H_LEFT, V_CENTER);
    draw_port(g, info, ps[CLR].0, CLR);
    // load input
    g.draw_line(xpos, ypos + 30, xpos + 20, ypos + 30);
    g.draw_line(xpos + 5, ypos + 40, xpos + 12, ypos + 40);
    g.draw_line(xpos + 5, ypos + 30, xpos + 5, ypos + 40);
    g.draw_oval(xpos + 12, ypos + 36, 8, 8);
    g.fill_oval(xpos + 2, ypos + 27, 6, 6);
    draw_port(g, info, ps[LD].0, LD);
    g.draw_text("M2 [count]", xpos + 30, ypos + 40, H_LEFT, V_CENTER);
    g.draw_text("M1 [load]", xpos + 30, ypos + 30, H_LEFT, V_CENTER);
    // up/down input
    g.draw_line(xpos, ypos + 50, xpos + 20, ypos + 50);
    g.draw_line(xpos + 5, ypos + 60, xpos + 12, ypos + 60);
    g.draw_line(xpos + 5, ypos + 50, xpos + 5, ypos + 60);
    g.draw_oval(xpos + 12, ypos + 56, 8, 8);
    g.fill_oval(xpos + 2, ypos + 47, 6, 6);
    g.draw_text("M3 [up]", xpos + 30, ypos + 50, H_LEFT, V_CENTER);
    g.draw_text("M4 [down]", xpos + 30, ypos + 60, H_LEFT, V_CENTER);
    draw_port(g, info, ps[UD].0, UD);
    // enable
    g.draw_line(xpos, ypos + 70, xpos + 20, ypos + 70);
    g.draw_text("G5", xpos + 30, ypos + 70, H_LEFT, V_CENTER);
    draw_port(g, info, ps[EN].0, EN);
    // clock
    let inverted = a.trigger == Trigger::Falling;
    let xend = if inverted { xpos + 12 } else { xpos + 20 };
    g.draw_line(xpos, ypos + 80, xend, ypos + 80);
    g.draw_line(xpos + 5, ypos + 90, xend, ypos + 90);
    g.draw_line(xpos + 5, ypos + 80, xpos + 5, ypos + 90);
    g.fill_oval(xpos + 2, ypos + 77, 6, 6);
    if inverted {
        g.draw_oval(xend, ypos + 76, 8, 8);
        g.draw_oval(xend, ypos + 86, 8, 8);
    }
    g.draw_text("2,3,5+/C6", xpos + 30, ypos + 80, H_LEFT, V_CENTER);
    g.draw_text("2,4,5-", xpos + 30, ypos + 90, H_LEFT, V_CENTER);
    draw_port(g, info, ps[CK].0, CK);
    // carry
    g.draw_line(xpos + 20 + sw, ypos + 50, xpos + 40 + sw, ypos + 50);
    g.draw_line(xpos + 20 + sw, ypos + 60, xpos + 35 + sw, ypos + 60);
    g.draw_line(xpos + 35 + sw, ypos + 50, xpos + 35 + sw, ypos + 60);
    g.fill_oval(xpos + 32 + sw, ypos + 47, 6, 6);
    let max_val = format!("3CT=0x{:X}", a.max);
    g.draw_text(&max_val, xpos + 17 + sw, ypos + 50, H_RIGHT, V_CENTER);
    g.draw_text("4CT=0", xpos + 17 + sw, ypos + 60, H_RIGHT, V_CENTER);
    draw_port(g, info, ps[CARRY].0, CARRY);
    // counter value
    if info.show_state {
        if let Some(val) = state {
            let vb = control_value_bounds(width);
            if val.is_fully_defined() {
                g.set_color(Color::from_rgb(0xC0C0C0));
            } else if val.is_error_value() {
                g.set_color(Color::from_rgb(0xFF0000));
            } else {
                g.set_color(Color::BLUE);
            }
            g.fill_rect(xpos + vb.x(), ypos + vb.y(), vb.width(), vb.height());
            let value = if val.is_fully_defined() {
                g.set_color(Color::from_rgb(0x404040));
                to_hex_string(width, val.to_long_value()).to_uppercase()
            } else {
                g.set_color(Color::from_rgb(0xFFFF00));
                let n = to_hex_string(width, val.to_long_value()).len();
                (if val.is_unknown() { "?" } else { "!" }).repeat(n)
            };
            g.draw_text(
                &value,
                xpos + vb.x() + 1,
                ypos + vb.y() + vb.height() / 2,
                H_LEFT,
                V_CENTER,
            );
            g.set_color(info.component_color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_data_block(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &CounterAttributes,
    state: Option<Value>,
    xpos: i32,
    ypos: i32,
    row: i32,
    bits: i32,
) {
    let ps = ports(a);
    let row_count = data_row_count(bits);
    let real_y = ypos + row * DATA_ROW_HEIGHT;
    let first = row == 0;
    let last = row == row_count - 1;
    let sw = symbol_width(bits);
    let font = g.font();
    g.set_font(Font { size: 7, ..font });
    g.set_stroke_width(2.0);
    g.draw_rect(xpos + 20, real_y, sw, 20);
    if bits > 1 {
        g.draw_polyline(
            &[xpos + 5, xpos + 10, xpos + 20],
            &[real_y + 5, real_y + 10, real_y + 10],
        );
        g.draw_polyline(
            &[xpos + 20 + sw, xpos + 30 + sw, xpos + 35 + sw],
            &[real_y + 10, real_y + 10, real_y + 5],
        );
    } else {
        g.draw_line(xpos, real_y + 10, xpos + 20, real_y + 10);
        g.draw_line(xpos + 20 + sw, real_y + 10, xpos + 40 + sw, real_y + 10);
    }
    g.set_color(info.component_color);
    if bits > 1 {
        g.draw_text(
            &data_row_label(row, bits),
            xpos + 30 + sw,
            real_y + 8,
            H_RIGHT,
            V_BASELINE,
        );
        g.draw_text(
            &data_row_label(row, bits),
            xpos + 10,
            real_y + 8,
            H_LEFT,
            V_BASELINE,
        );
    }
    g.set_font(font);
    if bits_per_data_row(bits) == 1 {
        g.draw_text("1,6D", xpos + 21, real_y + 10, H_LEFT, V_CENTER);
    }
    let line_width = if bits == 1 {
        DATA_SINGLE_WIDTH
    } else {
        DATA_MULTI_WIDTH
    };
    g.set_stroke_width(line_width);
    g.set_color(Color::from_rgb(0x000000)); // Value.multiColor
    if first {
        draw_port(g, info, ps[IN].0, IN);
        draw_port(g, info, ps[OUT].0, OUT);
        if bits > 1 {
            g.draw_polyline(
                &[xpos, xpos + 5, xpos + 5],
                &[real_y, real_y + 5, real_y + 20],
            );
            g.draw_polyline(
                &[xpos + 35 + sw, xpos + 35 + sw, xpos + 40 + sw],
                &[real_y + 20, real_y + 5, real_y],
            );
        }
    } else if last {
        g.draw_line(xpos + 5, real_y, xpos + 5, real_y + 5);
        g.draw_line(xpos + 35 + sw, real_y, xpos + 35 + sw, real_y + 5);
    } else {
        g.draw_line(xpos + 5, real_y, xpos + 5, real_y + 20);
        g.draw_line(xpos + 35 + sw, real_y, xpos + 35 + sw, real_y + 20);
    }
    g.set_stroke_width(1.0);
    if info.show_state {
        if let Some(val) = state {
            let width = a.width.width();
            let xcenter = (symbol_width(width) / 2) + 10;
            let value = data_row_value(&val, row, width);
            if val.is_fully_defined() {
                g.set_color(Color::from_rgb(0xC0C0C0));
            } else if val.is_error_value() {
                g.set_color(Color::from_rgb(0xFF0000));
            } else {
                g.set_color(Color::BLUE);
            }
            let value_width = 8.max(value.len() as i32 * 8);
            let value_x = xpos + xcenter + 20 - value_width / 2;
            g.fill_rect(value_x, real_y + 4, value_width, 16);
            if val.is_fully_defined() {
                g.set_color(Color::from_rgb(0x404040));
            } else {
                g.set_color(Color::from_rgb(0xFFFF00));
            }
            g.draw_text(
                &value,
                value_x + value_width / 2,
                real_y + 10,
                H_CENTER,
                V_CENTER,
            );
            g.set_color(info.component_color);
        }
    }
}
