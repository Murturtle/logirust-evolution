//! Port of `std.gates.Buffer` and `std.gates.ControlledBuffer` (buffer, controlled buffer,
//! controlled inverter). `AppPreferences.GATE_SHAPE` is "shaped": the rectangular (IEC) shapes
//! are not ported. `Options.ATTR_GATE_UNDEFINED` is fixed to "ignore" (see STATUS.md).

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::Graphics;
use crate::std::gates::{draw_ports, OutputBehavior, PaintInfo};

pub const BUFFER_NAME: &str = "Buffer";
pub const CTL_BUFFER_NAME: &str = "Controlled Buffer";
pub const CTL_INVERTER_NAME: &str = "Controlled Inverter";

// ---- Buffer ----

#[derive(Clone, Debug, PartialEq)]
pub struct BufferAttributes {
    pub facing: Direction,
    pub width: BitWidth,
    pub out: OutputBehavior,
    pub label: String,
}

impl Default for BufferAttributes {
    fn default() -> Self {
        BufferAttributes {
            facing: Direction::East,
            width: BitWidth::ONE,
            out: OutputBehavior::Output01,
            label: String::new(),
        }
    }
}

pub fn buffer_offset_bounds(a: &BufferAttributes) -> Bounds {
    match a.facing {
        Direction::South => Bounds::create(-9, -20, 18, 20),
        Direction::North => Bounds::create(-9, 0, 18, 20),
        Direction::West => Bounds::create(0, -9, 20, 18),
        Direction::East => Bounds::create(-20, -9, 20, 18),
    }
}

/// `Buffer.configurePorts`: (offset, type, width) = [output, input].
pub fn buffer_ports(a: &BufferAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let out = Location::create(0, 0, true).translate_dir(a.facing, -20);
    vec![
        (Location::create(0, 0, true), PortType::Output, a.width),
        (out, PortType::Input, a.width),
    ]
}

/// `Buffer.propagate`
pub fn buffer_propagate(a: &BufferAttributes, input: Value, error_if_undefined: bool) -> Value {
    crate::std::gates::repair(input, a.width, a.out, error_if_undefined)
}

fn paint_buffer_base(g: &mut dyn Graphics, info: &PaintInfo, facing: Direction) {
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    if facing != Direction::East {
        g.rotate(-facing.to_radians());
    }
    g.set_stroke_width(2.0);
    g.draw_polyline(&[0, -19, -19, 0], &[0, -7, 7, 0]);
    g.restore();
}

pub fn paint_buffer(g: &mut dyn Graphics, info: &PaintInfo, a: &BufferAttributes) {
    g.set_color(info.component_color);
    paint_buffer_base(g, info, a.facing);
    if !info.ghost {
        let offs: Vec<Location> = buffer_ports(a).into_iter().map(|p| p.0).collect();
        draw_ports(g, info, &offs);
    }
}

// ---- ControlledBuffer ----

#[derive(Clone, Debug, PartialEq)]
pub struct CtlBufferAttributes {
    pub facing: Direction,
    pub width: BitWidth,
    /// `NotGate.ATTR_SIZE` (inverter only): 20 (narrow) or 30 (wide).
    pub size: i32,
    /// `ATTR_CONTROL == LEFT_HANDED`
    pub left_handed: bool,
    pub label: String,
}

impl Default for CtlBufferAttributes {
    fn default() -> Self {
        CtlBufferAttributes {
            facing: Direction::East,
            width: BitWidth::ONE,
            size: 30,
            left_handed: false,
            label: String::new(),
        }
    }
}

pub fn ctl_offset_bounds(inverter: bool, a: &CtlBufferAttributes) -> Bounds {
    let mut w = 20;
    if inverter && a.size != 20 {
        w = 30;
    }
    match a.facing {
        Direction::North => Bounds::create(-10, 0, 20, w),
        Direction::South => Bounds::create(-10, -w, 20, w),
        Direction::West => Bounds::create(0, -10, w, 20),
        Direction::East => Bounds::create(-w, -10, w, 20),
    }
}

/// `ControlledBuffer.configurePorts`: (offset, type, width) = [output, input, control].
pub fn ctl_ports(inverter: bool, a: &CtlBufferAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let bds = ctl_offset_bounds(inverter, a);
    let d = bds.width().max(bds.height()) - 20;
    let loc0 = Location::create(0, 0, true);
    let loc1 = loc0.translate_dir(a.facing.reverse(), 20 + d);
    let loc2 = if a.left_handed {
        loc0.translate_dir_right(a.facing.reverse(), 10 + d, 10)
    } else {
        loc0.translate_dir_right(a.facing.reverse(), 10 + d, -10)
    };
    vec![
        (loc0, PortType::Output, a.width),
        (loc1, PortType::Input, a.width),
        (loc2, PortType::Input, BitWidth::ONE),
    ]
}

/// `ControlledBuffer.propagate`
pub fn ctl_propagate(
    inverter: bool,
    a: &CtlBufferAttributes,
    control: Value,
    input: Value,
    error_if_undefined: bool,
) -> Value {
    let width = a.width;
    if control == Value::TRUE {
        if inverter {
            input.not()
        } else {
            input
        }
    } else if control == Value::ERROR {
        Value::create_error(width)
    } else {
        if (control == Value::UNKNOWN || control == Value::NIL) && error_if_undefined {
            Value::create_error(width)
        } else {
            Value::create_unknown(width)
        }
    }
}

fn paint_ctl_shape(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    inverter: bool,
    a: &CtlBufferAttributes,
) {
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    if a.facing != Direction::East {
        g.rotate(-a.facing.to_radians());
    }
    g.set_stroke_width(2.0);
    if inverter {
        // PainterShaped.paintNot
        if a.size == 20 {
            g.draw_polyline(&[-7, -19, -19, -7], &[-1, -6, 6, 1]);
            g.draw_oval(-6, -3, 6, 6);
        } else {
            g.draw_polyline(&[-10, -29, -29, -10], &[0, -7, 7, 0]);
            g.draw_oval(-9, -4, 9, 9);
        }
    } else {
        // `d` is 0 for the plain buffer
        g.draw_polyline(&[0, -19, -19, 0], &[0, -7, 7, 0]);
    }
    g.restore();
}

pub fn paint_ctl(g: &mut dyn Graphics, info: &PaintInfo, inverter: bool, a: &CtlBufferAttributes) {
    let ps = ctl_ports(inverter, a);
    if !info.ghost {
        // draw control wire
        g.set_stroke_width(3.0);
        // QUIRK (kept): the port location snaps to the grid, so `translate(face, 0, +-6)` below
        // yields a 10 px long control wire.
        let pt0 =
            Location::create(info.loc.x(), info.loc.y(), true).translate(ps[2].0.x(), ps[2].0.y());
        let pt1 = if a.left_handed {
            pt0.translate_dir_right(a.facing, 0, 6)
        } else {
            pt0.translate_dir_right(a.facing, 0, -6)
        };
        if info.show_state {
            g.set_color(info.port_values[2].color());
        }
        g.draw_line(pt0.x(), pt0.y(), pt1.x(), pt1.y());
    }
    g.set_color(info.component_color);
    paint_ctl_shape(g, info, inverter, a);
    if !info.ghost && !info.print_view {
        // painter.drawPort(0); painter.drawPort(1)
        let offs: Vec<Location> = ps.iter().take(2).map(|p| p.0).collect();
        let cur = g.color();
        for (i, o) in offs.iter().enumerate() {
            if info.show_state {
                g.set_color(info.port_values[i].color());
            } else {
                g.set_color(crate::gfx::Color::BLACK);
            }
            g.fill_oval(info.loc.x() + o.x() - 2, info.loc.y() + o.y() - 2, 4, 4);
        }
        g.set_color(cur);
    }
}

/// Label text field: `NotGate.configureLabel(instance, false, control)`.
pub fn label_field(
    label: &str,
    facing: Direction,
    bds: Bounds,
    control: Option<Location>,
) -> Option<(String, i32, i32, i32, i32)> {
    use crate::gfx::{H_CENTER, H_LEFT, V_BASELINE};
    if label.is_empty() {
        return None;
    }
    let (x, y, halign);
    if matches!(facing, Direction::North | Direction::South) {
        x = bds.x() + bds.width() / 2 + 2;
        y = bds.y() - 2;
        halign = H_LEFT;
    } else {
        y = bds.y();
        match control {
            Some(c) if c.y() == bds.y() => {
                // the control line will get in the way
                x = c.x() + 2;
                halign = H_LEFT;
            }
            _ => {
                x = bds.x() + bds.width() / 2;
                halign = H_CENTER;
            }
        }
    }
    Some((label.to_string(), x, y, halign, V_BASELINE))
}
