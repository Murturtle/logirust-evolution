//! Port of `std.memory.Register` (+ `RegisterData`).
//!
//! NOTE: the poker, logger and dynamic `RegisterShape` are not ported.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BOTTOM, V_CENTER, V_TOP};
use crate::std::gates::PaintInfo;
use crate::std::memory::{draw_clock, draw_port, draw_port_label, Trigger};

pub const NAME: &str = "Register";
/// `Register.DELAY`
pub const DELAY: i32 = 8;
pub const OUT: usize = 0;
pub const IN: usize = 1;
pub const CK: usize = 2;
pub const CLR: usize = 3;
pub const EN: usize = 4;

/// `StdAttr.LABEL_LOC` options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelLoc {
    Center,
    Dir(Direction),
}

impl LabelLoc {
    pub fn name(self) -> &'static str {
        match self {
            LabelLoc::Center => "center",
            LabelLoc::Dir(d) => d.name(),
        }
    }
    pub fn parse(s: &str) -> Option<LabelLoc> {
        if s == "center" {
            return Some(LabelLoc::Center);
        }
        Direction::parse(s).ok().map(LabelLoc::Dir)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegisterAttributes {
    pub width: BitWidth,
    pub trigger: Trigger,
    pub label: String,
    pub label_loc: LabelLoc,
    pub show_in_tab: bool,
    /// `StdAttr.APPEAR_CLASSIC`; anything else draws the Evolution shape.
    pub classic: bool,
}

impl Default for RegisterAttributes {
    fn default() -> Self {
        RegisterAttributes {
            width: BitWidth::create(8),
            trigger: Trigger::Rising,
            label: String::new(),
            label_loc: LabelLoc::Dir(Direction::North),
            show_in_tab: false,
            classic: false,
        }
    }
}

pub fn offset_bounds(a: &RegisterAttributes) -> Bounds {
    if a.classic {
        Bounds::create(-30, -20, 30, 40)
    } else {
        Bounds::create(0, 0, 60, 90)
    }
}

/// `updatePorts`: (offset, type, width).
pub fn ports(a: &RegisterAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let w = a.width;
    let one = BitWidth::ONE;
    if a.classic {
        vec![
            (l(0, 0), PortType::Output, w),
            (l(-30, 0), PortType::Input, w),
            (l(-20, 20), PortType::Input, one),
            (l(-10, 20), PortType::Input, one),
            (l(-30, 10), PortType::Input, one),
        ]
    } else {
        vec![
            (l(60, 30), PortType::Output, w),
            (l(0, 30), PortType::Input, w),
            (l(0, 70), PortType::Input, one),
            (l(30, 90), PortType::Input, one),
            (l(0, 50), PortType::Input, one),
        ]
    }
}

/// `Instance.computeLabelTextField(AVOID_SIDES)` (Register has no facing attribute).
pub fn label_field(a: &RegisterAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() {
        return None;
    }
    const AVOID_RIGHT: i32 = 2;
    const AVOID_LEFT: i32 = 8;
    let avoid = AVOID_LEFT | AVOID_RIGHT;
    let bds = offset_bounds(a).translate(loc.x(), loc.y());
    let mut x = bds.x() + bds.width() / 2;
    let mut y = bds.y() + bds.height() / 2;
    let (mut h, mut v) = (H_CENTER, V_CENTER);
    match a.label_loc {
        LabelLoc::Center => {}
        LabelLoc::Dir(Direction::North) => {
            y = bds.y() - 2;
            v = V_BOTTOM;
        }
        LabelLoc::Dir(Direction::South) => {
            y = bds.y() + bds.height() + 2;
            v = V_TOP;
        }
        LabelLoc::Dir(Direction::East) => {
            x = bds.x() + bds.width() + 2;
            h = H_LEFT;
            if avoid & AVOID_RIGHT != 0 {
                y -= 2;
                v = V_BOTTOM;
            }
        }
        LabelLoc::Dir(Direction::West) => {
            x = bds.x() - 2;
            h = H_RIGHT;
            if avoid & AVOID_LEFT != 0 {
                y -= 2;
                v = V_BOTTOM;
            }
        }
    }
    Some((a.label.clone(), x, y, h, v))
}

/// `StringUtil.toHexString`
pub fn to_hex_string(bits: i32, value: i64) -> String {
    let mut value = value;
    if bits < 64 {
        value &= (1i64 << bits) - 1;
    }
    let len = ((bits + 3) / 4) as usize;
    let ret = format!("{value:0len$x}");
    if ret.len() > len {
        ret[ret.len() - len..].to_string()
    } else {
        ret
    }
}

/// `Register.propagate` on the externally held `(value, last clock)`; returns the new state.
pub fn propagate(
    a: &RegisterAttributes,
    state: Option<(Value, Value)>,
    ck: Value,
    clr: Value,
    en: Value,
    din: Value,
) -> (Value, Value) {
    // `AppPreferences.Memory_Startup_Unknown` defaults to false.
    let (mut value, mut last) = state.unwrap_or((Value::create_known(a.width, 0), Value::FALSE));
    let triggered = crate::std::memory::update_clock(&mut last, ck, a.trigger);
    if clr == Value::TRUE {
        value = Value::create_known(a.width, 0);
    } else if triggered && en != Value::FALSE {
        value = din;
    }
    (value, last)
}

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &RegisterAttributes, value: Option<Value>) {
    if a.classic {
        paint_classic(g, info, a, value);
    } else {
        paint_evolution(g, info, a, value);
    }
}

fn paint_classic(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &RegisterAttributes,
    value: Option<Value>,
) {
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let width = a.width.width();
    let ps = ports(a);
    let (txt_a, txt_b);
    if info.show_state {
        let val = value.map_or(0, |v| v.to_long_value());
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
        txt_a = "reg".to_string(); // registerLabel
        txt_b = Some(format!("({width}b)")); // registerWidthLabel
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
    draw_port_label(g, info, ps[CLR].0, CLR, "0", Direction::South);
    draw_port_label(g, info, ps[EN].0, EN, "en", Direction::East); // memEnableLabel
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

fn paint_evolution(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &RegisterAttributes,
    value: Option<Value>,
) {
    let (x, y) = (info.loc.x(), info.loc.y());
    let nr_of_bits = a.width.width();
    let is_latch = matches!(a.trigger, Trigger::High | Trigger::Low);
    let neg_active = matches!(a.trigger, Trigger::Falling | Trigger::Low);
    let dq_width = if nr_of_bits == 1 { 2.0 } else { 5.0 };
    let len = (nr_of_bits + 3) / 4;
    let wid = 8 * len + 2;
    let xoff = (60 - wid) / 2;
    if info.show_state {
        if let Some(value) = value {
            if value.is_fully_defined() {
                g.set_color(Color::from_rgb(0xC0C0C0)); // LIGHT_GRAY
            } else if value.is_error_value() {
                g.set_color(Color::from_rgb(0xFF0000)); // RED
            } else {
                g.set_color(Color::BLUE);
            }
            g.fill_rect(x + xoff, y + 1, wid, 16);
            if value.is_fully_defined() {
                g.set_color(Color::from_rgb(0x404040)); // DARK_GRAY
            } else {
                g.set_color(Color::from_rgb(0xFFFF00)); // YELLOW
            }
            let s = if value.is_fully_defined() {
                to_hex_string(nr_of_bits, value.to_long_value())
            } else {
                "?".repeat(len as usize)
            };
            g.draw_centered_text(&s, x + 30, y + 8);
        }
    }
    let base = info.component_color;
    g.set_color(base);
    g.set_stroke_width(2.0);
    if nr_of_bits > 1 {
        g.draw_line(x + 15, y + 80, x + 15, y + 85);
        g.draw_line(x + 15, y + 85, x + 55, y + 85);
        g.draw_line(x + 55, y + 25, x + 55, y + 85);
        g.draw_line(x + 50, y + 25, x + 55, y + 25);
        if nr_of_bits > 2 {
            g.draw_line(x + 20, y + 85, x + 20, y + 90);
            g.draw_line(x + 20, y + 90, x + 60, y + 90);
            g.draw_line(x + 60, y + 30, x + 60, y + 90);
            g.draw_line(x + 55, y + 30, x + 60, y + 30);
        }
        g.set_color(Color::from_rgb(0x000000)); // Value.multiColor (BUS_COLOR default)
    }
    g.set_stroke_width(dq_width);
    g.draw_line(x, y + 30, x + 8, y + 30);
    g.draw_line(x + 52, y + 30, x + 60, y + 30);
    g.set_color(base);
    g.set_stroke_width(2.0);
    g.draw_rect(x + 10, y + 20, 40, 60);
    g.set_stroke_width(1.0);
    g.draw_centered_text("D", x + 18, y + 28);
    g.draw_centered_text("Q", x + 41, y + 28);
    g.set_stroke_width(2.0);
    g.draw_line(x + 30, y + 81, x + 30, y + 90);
    g.set_stroke_width(1.0);
    g.set_color(Color::from_rgb(0x999999)); // COMPONENT_SECONDARY_COLOR
    g.draw_centered_text("R", x + 30, y + 68);
    g.set_color(base);
    // hasWE is always true here
    g.draw_centered_text("WE", x + 22, y + 48);
    g.set_stroke_width(2.0);
    g.draw_line(x, y + 50, x + 9, y + 50);
    g.set_stroke_width(1.0);
    if !is_latch {
        // drawClockSymbol(x + 10, y + 70)
        g.set_stroke_width(2.0);
        let (cx, cy) = (x + 10, y + 70);
        g.draw_polyline(&[cx + 1, cx + 8, cx + 1], &[cy - 4, cy, cy + 4]);
        g.set_stroke_width(1.0);
    } else {
        g.draw_centered_text("E", x + 18, y + 68);
    }
    if !neg_active {
        g.set_stroke_width(2.0);
        g.draw_line(x, y + 70, x + 9, y + 70);
    } else {
        g.set_stroke_width(2.0);
        g.draw_oval(x, y + 65, 10, 10);
    }
    g.set_stroke_width(1.0);
    // painter.drawLabel() happens in the generic label pass; then the ports.
    let ps = ports(a);
    for i in [IN, OUT, CLR, EN, CK] {
        draw_port(g, info, ps[i].0, i);
    }
}
