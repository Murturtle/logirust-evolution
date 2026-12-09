//! Port of `std/wiring/Transistor.java` and `std/wiring/TransmissionGate.java`.

use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics};
use crate::std::gates::PaintInfo;

pub const TRANSISTOR_NAME: &str = "Transistor";
pub const TRANSGATE_NAME: &str = "Transmission Gate";

pub const OUTPUT: usize = 0;
pub const INPUT: usize = 1;
pub const GATE: usize = 2;
pub const GATE0: usize = 2;
pub const GATE1: usize = 3;

/// Shared attributes: `type` (Transistor only; false = P), `facing`, `selloc`, `width`.
#[derive(Clone, Debug, PartialEq)]
pub struct TransAttributes {
    pub n_type: bool,
    pub facing: Direction,
    pub select_top_right: bool,
    pub width: BitWidth,
}

impl Default for TransAttributes {
    fn default() -> Self {
        TransAttributes {
            n_type: false,
            facing: Direction::East,
            select_top_right: true,
            width: BitWidth::ONE,
        }
    }
}

fn dxy(facing: Direction) -> (i32, i32) {
    match facing {
        Direction::North => (0, 1),
        Direction::East => (-1, 0),
        Direction::South => (0, -1),
        Direction::West => (1, 0),
    }
}

fn flip_of(a: &TransAttributes) -> bool {
    matches!(a.facing, Direction::North | Direction::West) == a.select_top_right
}

/// `Transistor.updatePorts` (location, type, width).
pub fn transistor_ports(
    a: &TransAttributes,
) -> Vec<(Location, crate::circuit::PortType, BitWidth)> {
    use crate::circuit::PortType::{Input, Output};
    let (dx, dy) = dxy(a.facing);
    let l = |x, y| Location::create(x, y, true);
    let gate = if flip_of(a) {
        l(20 * (dx + dy), 20 * (-dx + dy))
    } else {
        l(20 * (dx - dy), 20 * (dx + dy))
    };
    vec![
        (l(0, 0), Output, a.width),
        (l(40 * dx, 40 * dy), Input, a.width),
        (gate, Input, BitWidth::ONE),
    ]
}

/// `TransmissionGate.updatePorts`.
pub fn transgate_ports(a: &TransAttributes) -> Vec<(Location, crate::circuit::PortType, BitWidth)> {
    use crate::circuit::PortType::{Input, Output};
    let (dx, dy) = dxy(a.facing);
    let l = |x, y| Location::create(x, y, true);
    let g_a = l(20 * (dx - dy), 20 * (dx + dy));
    let g_b = l(20 * (dx + dy), 20 * (-dx + dy));
    let (g0, g1) = if flip_of(a) { (g_b, g_a) } else { (g_a, g_b) };
    vec![
        (l(0, 0), Output, a.width),
        (l(40 * dx, 40 * dy), Input, a.width),
        (g0, Input, BitWidth::ONE),
        (g1, Input, BitWidth::ONE),
    ]
}

pub fn transistor_offset_bounds(a: &TransAttributes) -> Bounds {
    let delta = if a.select_top_right { 20 } else { 0 };
    match a.facing {
        Direction::North => Bounds::create(-20 + delta, 0, 20, 40),
        Direction::South => Bounds::create(-20 + delta, -40, 20, 40),
        Direction::West => Bounds::create(0, -delta, 40, 20),
        Direction::East => Bounds::create(-40, -delta, 40, 20),
    }
}

pub fn transgate_offset_bounds(a: &TransAttributes) -> Bounds {
    Bounds::create(0, -20, 40, 40).rotate(Direction::West, a.facing, 0, 0)
}

/// `contains` of both: `super.contains` (bounds) and a diamond around the centre.
pub fn contains(a: &TransAttributes, rel: Location, bounds_contains: bool) -> bool {
    if !bounds_contains {
        return false;
    }
    let center = Location::create(0, 0, true).translate_dir(a.facing, -20);
    (center.x() - rel.x()).abs() + (center.y() - rel.y()).abs() < 24
}

/// `Transistor.computeOutput`
pub fn transistor_output(a: &TransAttributes, gate: Value, input: Value) -> Value {
    let width = a.width;
    let desired = if a.n_type { Value::TRUE } else { Value::FALSE };
    let masked = desired;
    if !gate.is_fully_defined() {
        if input.is_fully_defined() {
            Value::create_error(width)
        } else {
            let mut v = input.get_all();
            for x in v.iter_mut() {
                if *x != Value::UNKNOWN {
                    *x = Value::ERROR;
                }
            }
            Value::from_bits(&v)
        }
    } else if gate != desired {
        Value::create_unknown(width)
    } else {
        let mut v = input.get_all();
        for x in v.iter_mut() {
            if *x == masked {
                *x = Value::UNKNOWN;
            }
        }
        Value::from_bits(&v)
    }
}

/// `TransmissionGate.computeOutput`
pub fn transgate_output(a: &TransAttributes, input: Value, gate0: Value, gate1: Value) -> Value {
    let width = a.width;
    if gate0.is_fully_defined() && gate1.is_fully_defined() && gate0 != gate1 {
        if gate0 == Value::TRUE {
            Value::create_unknown(width)
        } else {
            input
        }
    } else if input.is_fully_defined() {
        Value::create_error(width)
    } else {
        let mut v = input.get_all();
        for x in v.iter_mut() {
            if *x != Value::UNKNOWN {
                *x = Value::ERROR;
            }
        }
        Value::from_bits(&v)
    }
}

fn pv(info: &PaintInfo, i: usize) -> Value {
    info.port_values.get(i).copied().unwrap_or(Value::NIL)
}

/// `Transistor.drawInstance`
pub fn paint_transistor(g: &mut dyn Graphics, info: &PaintInfo, a: &TransAttributes) {
    let is_ghost = info.ghost;
    let flip = flip_of(a);
    let degrees = Direction::East.to_degrees() - a.facing.to_degrees();
    let radians = f64::from((degrees + 360) % 360).to_radians();
    let m = if flip { 1 } else { -1 };
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    g.rotate(radians);
    let base = g.color();
    let (gate, input, output, platform);
    if !is_ghost && info.show_state {
        gate = pv(info, GATE).color();
        input = pv(info, INPUT).color();
        output = pv(info, OUTPUT).color();
        let out = transistor_output(a, pv(info, GATE), pv(info, INPUT));
        platform = if out.is_unknown() {
            Value::UNKNOWN.color()
        } else {
            out.color()
        };
    } else {
        gate = base;
        input = base;
        output = base;
        platform = base;
    }
    g.set_stroke_width(3.0);
    g.set_color(output);
    g.draw_line(0, 0, -13, 0);
    g.draw_line(-13, m * 6, -13, 0);
    g.set_color(input);
    g.draw_line(-40, 0, -27, 0);
    g.draw_line(-27, m * 6, -27, 0);
    g.set_color(gate);
    if !a.n_type {
        g.draw_line(-20, m * 20, -20, m * 18);
        g.set_stroke_width(2.0);
        g.draw_oval(-20 - 3, m * 15 - 3, 6, 6);
    } else {
        g.draw_line(-20, m * 20, -20, m * 13);
        g.set_stroke_width(2.0);
    }
    g.draw_line(-12, m * 12, -28, m * 12);
    g.set_color(platform);
    g.draw_line(-9, m * 7, -31, m * 7);
    g.set_stroke_width(1.0);
    g.draw_line(-21, m * 4, -19, m * 2);
    g.draw_line(-21, 0, -19, m * 2);
    g.restore();
    g.set_color(base);
}

/// `TransmissionGate.drawInstance`
pub fn paint_transgate(g: &mut dyn Graphics, info: &PaintInfo, a: &TransAttributes) {
    let bds = transgate_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let flip = flip_of(a);
    let mut degrees = Direction::West.to_degrees() - a.facing.to_degrees();
    if flip {
        degrees += 180;
    }
    let radians = f64::from((degrees + 360) % 360).to_radians();
    let base = g.color();
    g.save();
    // g.rotate(radians, cx, cy); g.translate(x, y)
    let (cx, cy) = (f64::from(bds.x() + 20), f64::from(bds.y() + 20));
    g.translate(cx, cy);
    g.rotate(radians);
    g.translate(-cx, -cy);
    g.translate(f64::from(bds.x()), f64::from(bds.y()));
    g.set_stroke_width(3.0);
    let (gate0, gate1, input, output, platform);
    if !info.ghost && info.show_state {
        gate0 = pv(info, GATE0).color();
        gate1 = pv(info, GATE0).color(); // QUIRK (kept): Java reads GATE0 for both colours
        input = pv(info, INPUT).color();
        output = pv(info, OUTPUT).color();
        platform = transgate_output(a, pv(info, INPUT), pv(info, GATE0), pv(info, GATE1)).color();
    } else {
        gate0 = base;
        gate1 = base;
        input = base;
        output = base;
        platform = base;
    }
    g.set_color(if flip { input } else { output });
    g.draw_line(0, 20, 13, 20);
    g.draw_line(13, 14, 13, 26);
    g.set_color(if flip { output } else { input });
    g.draw_line(27, 20, 40, 20);
    g.draw_line(27, 14, 27, 26);
    g.set_color(gate0);
    g.draw_line(20, 38, 20, 40);
    g.set_stroke_width(2.0);
    g.draw_oval(17, 32, 6, 6);
    g.draw_line(11, 31, 29, 31);
    g.set_stroke_width(3.0);
    g.set_color(gate1);
    g.draw_line(20, 7, 20, 0);
    g.set_stroke_width(2.0);
    g.draw_line(11, 9, 29, 9);
    g.set_color(platform);
    g.draw_line(9, 13, 31, 13);
    g.draw_line(9, 27, 31, 27);
    g.set_stroke_width(1.0);
    if flip {
        g.draw_line(19, 18, 21, 20);
        g.draw_line(19, 22, 21, 20);
    } else {
        g.draw_line(21, 18, 19, 20);
        g.draw_line(21, 22, 19, 20);
    }
    g.restore();
    g.set_color(base);
}

#[allow(dead_code)]
fn _unused(_: Color) {}
