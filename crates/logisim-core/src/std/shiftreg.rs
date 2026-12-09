//! Port of `std.memory.ShiftRegister` (+ `ShiftRegisterData`).
//!
//! NOTE: the poker, logger and HDL generator are not ported.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_CENTER, H_LEFT, V_BASELINE, V_CENTER};
use crate::std::gates::PaintInfo;
use crate::std::memory::{draw_clock, draw_port, update_clock, Trigger};
use crate::std::register::to_hex_string;

pub const NAME: &str = "Shift Register";
const IN: usize = 0;
const SH: usize = 1;
pub const CK: usize = 2;
const CLR: usize = 3;
pub const OUT: usize = 4;
pub const LD: usize = 5;
const SYMBOL_WIDTH: i32 = 100;
/// `Propagate` delay of every output (`state.setPort(..., 4)`).
pub const DELAY: i32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct ShiftAttributes {
    pub width: BitWidth,
    pub length: i32,
    pub parallel: bool,
    pub trigger: Trigger,
    pub label: String,
    pub label_font: Option<String>,
    /// `StdAttr.APPEAR_CLASSIC`; anything else draws the Evolution shape.
    pub classic: bool,
}

impl Default for ShiftAttributes {
    fn default() -> Self {
        ShiftAttributes {
            width: BitWidth::ONE,
            length: 8,
            parallel: true,
            trigger: Trigger::Rising,
            label: String::new(),
            label_font: None,
            classic: false,
        }
    }
}

pub fn offset_bounds(a: &ShiftAttributes) -> Bounds {
    if a.classic {
        if a.parallel {
            Bounds::create(0, -20, 20 + 10 * a.length, 40)
        } else {
            Bounds::create(0, -20, 30, 40)
        }
    } else {
        Bounds::create(0, 0, SYMBOL_WIDTH + 20, 80 + 20 * a.length)
    }
}

/// `configurePorts`: (offset, type, width), indexed like the Java port array.
pub fn ports(a: &ShiftAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let w = a.width;
    let one = BitWidth::ONE;
    let len = a.length;
    let bds = offset_bounds(a);
    let unset = (l(0, 0), PortType::Input, one);
    let mut ps;
    if a.classic {
        if a.parallel {
            ps = vec![unset; (6 + 2 * len) as usize];
            ps[LD] = (l(10, -20), PortType::Input, one);
            for i in 0..len {
                ps[(6 + 2 * i) as usize] = (l(20 + 10 * i, -20), PortType::Input, w);
                ps[(6 + 2 * i + 1) as usize] = (l(20 + 10 * i, 20), PortType::Output, w);
            }
        } else {
            ps = vec![unset; 5];
        }
        ps[OUT] = (l(bds.width(), 0), PortType::Output, w);
        ps[IN] = (l(0, 0), PortType::Input, w);
        ps[SH] = (l(0, -10), PortType::Input, one);
        ps[CK] = (l(0, 10), PortType::Input, one);
        ps[CLR] = (l(10, 20), PortType::Input, one);
    } else {
        if a.parallel {
            ps = vec![unset; (6 + 2 * len - 1) as usize];
            ps[LD] = (l(0, 30), PortType::Input, one);
            for i in 0..len {
                ps[(6 + 2 * i) as usize] = (l(0, 90 + i * 20), PortType::Input, w);
                if i < len - 1 {
                    ps[(6 + 2 * i + 1) as usize] =
                        (l(SYMBOL_WIDTH + 20, 90 + i * 20), PortType::Output, w);
                }
            }
        } else {
            ps = vec![unset; 5];
        }
        ps[OUT] = (l(SYMBOL_WIDTH + 20, 70 + len * 20), PortType::Output, w);
        ps[IN] = (l(0, 80), PortType::Input, w);
        ps[SH] = (l(0, 40), PortType::Input, one);
        ps[CK] = (l(0, 50), PortType::Input, one);
        ps[CLR] = (l(0, 20), PortType::Input, one);
    }
    ps
}

/// `instance.setTextField(LABEL, ..., bds.x + w/2, bds.y - 3, H_CENTER, V_BASELINE)`
pub fn label_field(a: &ShiftAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() {
        return None;
    }
    let bds = offset_bounds(a).translate(loc.x(), loc.y());
    Some((
        a.label.clone(),
        bds.x() + bds.width() / 2,
        bds.y() - 3,
        H_CENTER,
        V_BASELINE,
    ))
}

/// `ShiftRegisterData`
#[derive(Clone, Debug)]
pub struct ShiftData {
    last_clock: Value,
    width: BitWidth,
    vs: Vec<Value>,
    vs_pos: usize,
}

impl ShiftData {
    /// `new ShiftRegisterData(width, len)` (`Memory_Startup_Unknown` is false by default).
    pub fn new(width: BitWidth, len: i32) -> ShiftData {
        ShiftData {
            last_clock: Value::FALSE,
            width,
            vs: vec![Value::create_known(width, 0); len.max(0) as usize],
            vs_pos: 0,
        }
    }

    pub fn clear(&mut self) {
        for v in &mut self.vs {
            *v = Value::create_known(self.width, 0);
        }
        self.vs_pos = 0;
    }

    pub fn get(&self, index: usize) -> Value {
        let mut i = self.vs_pos + index;
        if i >= self.vs.len() {
            i -= self.vs.len();
        }
        self.vs[i]
    }

    pub fn length(&self) -> usize {
        self.vs.len()
    }

    pub fn push(&mut self, v: Value) {
        let pos = self.vs_pos;
        self.vs[pos] = v;
        self.vs_pos = if pos + 1 >= self.vs.len() { 0 } else { pos + 1 };
    }

    pub fn set_dimensions(&mut self, new_width: BitWidth, new_length: i32) {
        let new_length = new_length.max(0) as usize;
        let old_w = self.width.width();
        let new_w = new_width.width();
        if self.vs.len() != new_length {
            let mut new_v = Vec::with_capacity(new_length);
            let mut j = self.vs_pos;
            let copy = new_length.min(self.vs.len());
            for _ in 0..copy {
                new_v.push(self.vs[j]);
                j += 1;
                if j == self.vs.len() {
                    j = 0;
                }
            }
            new_v.resize(new_length, Value::create_known(new_width, 0));
            self.vs_pos = 0;
            self.vs = new_v;
        }
        if old_w != new_w {
            for v in &mut self.vs {
                if v.width() != new_w {
                    *v = v.extend_width(new_w, Value::FALSE);
                }
            }
            self.width = new_width;
        }
    }
}

/// `ShiftRegister.propagate`: returns (output port, value) pairs.
pub fn propagate(
    a: &ShiftAttributes,
    data: &mut ShiftData,
    rd: &dyn Fn(usize) -> Value,
) -> Vec<(usize, Value)> {
    data.set_dimensions(a.width, a.length);
    let len = data.length() as i32;
    let triggered = update_clock(&mut data.last_clock, rd(CK), a.trigger);
    if rd(CLR) == Value::TRUE {
        data.clear();
    } else if triggered {
        if a.parallel && rd(LD) == Value::TRUE {
            data.clear();
            for i in (0..len).rev() {
                data.push(rd((6 + 2 * i) as usize));
            }
        } else if rd(SH) != Value::FALSE {
            data.push(rd(IN));
        }
    }
    let mut out = vec![(OUT, data.get(0))];
    if a.parallel {
        let n = if a.classic { len } else { len - 1 };
        for i in 0..n {
            out.push(((6 + 2 * i + 1) as usize, data.get((len - 1 - i) as usize)));
        }
    }
    out
}

// ---- painting ----

fn stage_value_bounds(nr_of_bits: i32) -> Bounds {
    let full_digits = (nr_of_bits + 3) / 4;
    let displayed = full_digits.min(9);
    let box_width = 2 + displayed * 8;
    let preferred_x = ((SYMBOL_WIDTH - 30) / 2 + 30) - displayed * 4;
    Bounds::create(preferred_x.min(SYMBOL_WIDTH - box_width), 2, box_width, 16)
}

fn stage_value_text(nr_of_bits: i32, v: Value) -> String {
    if !v.is_fully_defined() {
        return if v.is_unknown() { "?" } else { "!" }.to_string();
    }
    let text = to_hex_string(nr_of_bits, v.to_long_value());
    if text.len() <= 9 {
        text
    } else {
        format!("..{}", &text[text.len() - 7..])
    }
}

pub fn paint(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &ShiftAttributes,
    data: Option<&ShiftData>,
) {
    if a.classic {
        paint_classic(g, info, a, data);
    } else {
        paint_evolution(g, info, a, data);
    }
}

fn clock_symbol(g: &mut dyn Graphics, x: i32, y: i32) {
    g.set_stroke_width(2.0);
    g.draw_polyline(&[x + 1, x + 8, x + 1], &[y - 4, y, y + 4]);
    g.set_stroke_width(1.0);
}

#[allow(clippy::too_many_arguments)]
fn draw_control(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    ps: &[(Location, PortType, BitWidth)],
    xpos: i32,
    ypos: i32,
    nr_of_stages: i32,
    nr_of_bits: i32,
    has_load: bool,
    active_low_clock: bool,
) {
    g.set_stroke_width(2.0);
    let bw = SYMBOL_WIDTH;
    g.set_color(info.component_color);
    g.draw_line(xpos + 10, ypos, xpos + bw + 10, ypos);
    g.draw_line(xpos + 10, ypos, xpos + 10, ypos + 60);
    g.draw_line(xpos + bw + 10, ypos, xpos + bw + 10, ypos + 60);
    g.draw_line(xpos + 10, ypos + 60, xpos + 20, ypos + 60);
    g.draw_line(xpos + bw, ypos + 60, xpos + bw + 10, ypos + 60);
    g.draw_line(xpos + 20, ypos + 60, xpos + 20, ypos + 70);
    g.draw_line(xpos + bw, ypos + 60, xpos + bw, ypos + 70);
    if nr_of_bits > 1 {
        g.draw_line(xpos + bw + 10, ypos + 5, xpos + bw + 15, ypos + 5);
        g.draw_line(xpos + bw + 15, ypos + 5, xpos + bw + 15, ypos + 65);
        g.draw_line(xpos + bw + 5, ypos + 65, xpos + bw + 15, ypos + 65);
        g.draw_line(xpos + bw + 5, ypos + 65, xpos + bw + 5, ypos + 70);
        if nr_of_bits > 2 {
            g.draw_line(xpos + bw + 15, ypos + 10, xpos + bw + 20, ypos + 10);
            g.draw_line(xpos + bw + 20, ypos + 10, xpos + bw + 20, ypos + 70);
            g.draw_line(xpos + bw + 10, ypos + 70, xpos + bw + 20, ypos + 70);
        }
    }
    let ident = format!("SRG{nr_of_stages}");
    g.draw_centered_text(&ident, xpos + (SYMBOL_WIDTH / 2) + 10, ypos + 5);
    clock_symbol(g, xpos + 10, ypos + 50);
    g.set_stroke_width(2.0);
    if active_low_clock {
        g.draw_oval(xpos, ypos + 45, 10, 10);
    } else {
        g.draw_line(xpos, ypos + 50, xpos + 10, ypos + 50);
    }
    draw_port(g, info, ps[CK].0, CK);
    g.draw_text("1\u{2192}/C3", xpos + 20, ypos + 50, H_LEFT, V_CENTER);
    g.draw_line(xpos, ypos + 40, xpos + 10, ypos + 40);
    g.draw_text("M1 [shift]", xpos + 20, ypos + 40, H_LEFT, V_CENTER);
    draw_port(g, info, ps[SH].0, SH);
    if has_load {
        g.draw_line(xpos, ypos + 30, xpos + 10, ypos + 30);
        g.draw_text("M2 [load]", xpos + 20, ypos + 30, H_LEFT, V_CENTER);
        draw_port(g, info, ps[LD].0, LD);
    }
    g.draw_line(xpos, ypos + 20, xpos + 10, ypos + 20);
    g.draw_text("R", xpos + 20, ypos + 20, H_LEFT, V_CENTER);
    draw_port(g, info, ps[CLR].0, CLR);
    g.set_stroke_width(1.0);
}

#[allow(clippy::too_many_arguments)]
fn draw_data_block(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    ps: &[(Location, PortType, BitWidth)],
    xpos: i32,
    ypos: i32,
    nr_of_stages: i32,
    nr_of_bits: i32,
    current_stage: i32,
    data_value: Option<Value>,
    has_load: bool,
) {
    let mut real_ypos = ypos + 70 + current_stage * 20;
    if current_stage > 0 {
        real_ypos += 10;
    }
    let real_xpos = xpos + 10;
    let data_width = if nr_of_bits == 1 { 2.0 } else { 5.0 };
    let line_fix = if nr_of_bits == 1 { 1 } else { 2 };
    let component_color = info.component_color;
    // Value.multiColor (BUS_COLOR default)
    let in_out_color = if nr_of_bits == 1 {
        component_color
    } else {
        Color::from_rgb(0x000000)
    };
    let height = if current_stage == 0 { 30 } else { 20 };
    let last_block = current_stage == nr_of_stages - 1;
    let bw = SYMBOL_WIDTH;
    g.set_stroke_width(2.0);
    g.draw_rect(real_xpos, real_ypos, bw, height);
    if nr_of_bits > 1 {
        g.draw_line(
            real_xpos + bw,
            real_ypos + 5,
            real_xpos + bw + 5,
            real_ypos + 5,
        );
        g.draw_line(
            real_xpos + bw + 5,
            real_ypos + 5,
            real_xpos + bw + 5,
            real_ypos + height + 5,
        );
        if last_block {
            g.draw_line(
                real_xpos + 5,
                real_ypos + height + 5,
                real_xpos + bw + 5,
                real_ypos + height + 5,
            );
            g.draw_line(
                real_xpos + 5,
                real_ypos + height,
                real_xpos + 5,
                real_ypos + height + 5,
            );
        }
        if nr_of_bits > 2 {
            g.draw_line(
                real_xpos + bw + 5,
                real_ypos + 10,
                real_xpos + bw + 10,
                real_ypos + 10,
            );
            g.draw_line(
                real_xpos + bw + 10,
                real_ypos + 10,
                real_xpos + bw + 10,
                real_ypos + height + 10,
            );
            if last_block {
                g.draw_line(
                    real_xpos + 10,
                    real_ypos + height + 10,
                    real_xpos + bw + 10,
                    real_ypos + height + 10,
                );
                g.draw_line(
                    real_xpos + 10,
                    real_ypos + height + 5,
                    real_xpos + 10,
                    real_ypos + height + 10,
                );
            }
        }
    }
    if current_stage == 0 || has_load {
        g.set_stroke_width(data_width);
        g.set_color(in_out_color);
        g.draw_line(
            real_xpos - 10,
            real_ypos + 10,
            real_xpos - line_fix,
            real_ypos + 10,
        );
        g.set_color(component_color);
        if current_stage == 0 {
            draw_port(g, info, ps[IN].0, IN);
            g.draw_text("1,3D", real_xpos + 1, real_ypos + 10, H_LEFT, V_CENTER);
            if has_load {
                g.set_color(in_out_color);
                g.draw_line(
                    real_xpos - 10,
                    real_ypos + 20,
                    real_xpos - line_fix,
                    real_ypos + 20,
                );
                g.set_color(component_color);
                g.draw_text("2,3D", real_xpos + 1, real_ypos + 20, H_LEFT, V_CENTER);
            }
        } else {
            g.draw_text("2,3D", real_xpos + 1, real_ypos + 10, H_LEFT, V_CENTER);
        }
        if has_load {
            let i = (6 + 2 * current_stage) as usize;
            draw_port(g, info, ps[i].0, i);
        }
        g.set_stroke_width(1.0);
    }
    g.set_stroke_width(1.0);
    g.set_stroke_width(data_width);
    g.set_color(in_out_color);
    if has_load || last_block {
        if current_stage == 0 {
            g.draw_line(
                real_xpos + bw + line_fix,
                real_ypos + 20,
                real_xpos + bw + 10,
                real_ypos + 20,
            );
        } else {
            g.draw_line(
                real_xpos + bw + line_fix,
                real_ypos + 10,
                real_xpos + bw + 10,
                real_ypos + 10,
            );
        }
    }
    if last_block {
        draw_port(g, info, ps[OUT].0, OUT);
    } else if has_load {
        let i = (6 + 2 * current_stage + 1) as usize;
        draw_port(g, info, ps[i].0, i);
    }
    g.set_stroke_width(1.0);

    g.set_color(component_color);
    if info.show_state {
        if let Some(v) = data_value {
            if v.is_fully_defined() {
                g.set_color(Color::from_rgb(0xC0C0C0));
            } else if v.is_error_value() {
                g.set_color(Color::from_rgb(0xFF0000));
            } else {
                g.set_color(Color::BLUE);
            }
            let yoff = if current_stage == 0 { 10 } else { 0 };
            let vb = stage_value_bounds(nr_of_bits);
            g.fill_rect(
                real_xpos + vb.x(),
                real_ypos + yoff + vb.y(),
                vb.width(),
                vb.height(),
            );
            if v.is_fully_defined() {
                g.set_color(Color::from_rgb(0x404040));
            } else {
                g.set_color(Color::from_rgb(0xFFFF00));
            }
            g.draw_text(
                &stage_value_text(nr_of_bits, v),
                real_xpos + vb.x() + 1,
                real_ypos + yoff + vb.y() + vb.height() / 2,
                H_LEFT,
                V_CENTER,
            );
            g.set_color(component_color);
        }
    }
}

fn paint_evolution(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &ShiftAttributes,
    data: Option<&ShiftData>,
) {
    let (xpos, ypos) = (info.loc.x(), info.loc.y());
    let wid = a.width.width();
    let len = a.length;
    let neg_edge = a.trigger == Trigger::Falling;
    let ps = ports(a);
    draw_control(g, info, &ps, xpos, ypos, len, wid, a.parallel, neg_edge);
    // the painter's `data.setDimensions(...)` is on the live state; read with the attribute sizes
    for stage in 0..len {
        let v = data.and_then(|d| {
            let i = (len - stage - 1) as usize;
            (i < d.length()).then(|| d.get(i))
        });
        draw_data_block(g, info, &ps, xpos, ypos, len, wid, stage, v, a.parallel);
    }
}

fn paint_classic(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &ShiftAttributes,
    data: Option<&ShiftData>,
) {
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    if a.parallel {
        let wid = a.width.width();
        let len = a.length;
        if info.show_state {
            if wid <= 4 {
                let mut x = bds.x() + 20;
                let mut y = bds.y();
                if a.label.is_empty() {
                    y += bds.height() / 2;
                } else {
                    y += 3 * bds.height() / 4;
                }
                for i in 0..len {
                    if let Some(d) = data {
                        let idx = (len - 1 - i) as usize;
                        if idx < d.length() {
                            let s = d.get(idx).to_hex_string();
                            g.draw_centered_text(&s, x, y);
                        }
                    }
                    x += 10;
                }
            }
        } else {
            let x = bds.x() + bds.width() / 2;
            let y = bds.y();
            let h = bds.height();
            if a.label.is_empty() {
                g.draw_centered_text("shift reg", x, y + h / 4); // shiftRegisterLabel1
            }
            let b = format!("{len}x{wid}"); // shiftRegisterLabel2
            g.draw_centered_text(&b, x, y + 3 * h / 4);
        }
    }
    let ps = ports(a);
    for (i, p) in ps.iter().enumerate() {
        if i != CK {
            draw_port(g, info, p.0, i);
        }
    }
    draw_clock(g, info, ps[CK].0, Direction::East);
}
