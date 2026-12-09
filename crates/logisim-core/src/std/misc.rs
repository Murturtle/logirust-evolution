//! Port of `std.wiring.BitExtender`, `std.plexers.BitSelector` and `std.plexers.PriorityEncoder`.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE};
use crate::std::gates::{draw_ports, PaintInfo};
use crate::std::memory::draw_port_label;
use crate::std::plexers::DELAY;

pub const EXTENDER_NAME: &str = "Bit Extender";
pub const BIT_SELECTOR_NAME: &str = "BitSelector";
pub const PRIORITY_NAME: &str = "Priority Encoder";

// ---- Bit Extender ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtType {
    Zero,
    One,
    Sign,
    Input,
}

impl ExtType {
    pub const ALL: [ExtType; 4] = [ExtType::Zero, ExtType::One, ExtType::Sign, ExtType::Input];
    pub fn name(self) -> &'static str {
        match self {
            ExtType::Zero => "zero",
            ExtType::One => "one",
            ExtType::Sign => "sign",
            ExtType::Input => "input",
        }
    }
    pub fn parse(s: &str) -> Option<ExtType> {
        ExtType::ALL.into_iter().find(|t| t.name() == s)
    }
    pub fn display_key(self) -> &'static str {
        match self {
            ExtType::Zero => "extenderZeroType",
            ExtType::One => "extenderOneType",
            ExtType::Sign => "extenderSignType",
            ExtType::Input => "extenderInputType",
        }
    }
    fn label_key(self) -> &'static str {
        match self {
            ExtType::Zero => "extenderZeroLabel",
            ExtType::One => "extenderOneLabel",
            ExtType::Sign => "extenderSignLabel",
            ExtType::Input => "extenderInputLabel",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtenderAttributes {
    pub in_width: BitWidth,
    pub out_width: BitWidth,
    pub ty: ExtType,
}

impl Default for ExtenderAttributes {
    fn default() -> Self {
        ExtenderAttributes {
            in_width: BitWidth::create(8),
            out_width: BitWidth::create(16),
            ty: ExtType::Sign,
        }
    }
}

pub fn extender_offset_bounds() -> Bounds {
    Bounds::create(-40, -20, 40, 40)
}

pub fn extender_ports(a: &ExtenderAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let mut v = vec![
        (l(0, 0), PortType::Output, a.out_width),
        (l(-40, 0), PortType::Input, a.in_width),
    ];
    if a.ty == ExtType::Input {
        v.push((l(-20, -20), PortType::Input, BitWidth::ONE));
    }
    v
}

/// `BitExtender.propagate`
pub fn extender_propagate(a: &ExtenderAttributes, input: Value, extra: Option<Value>) -> Value {
    let extend = match a.ty {
        ExtType::One => Value::TRUE,
        ExtType::Sign => {
            let win = input.width();
            if win > 0 {
                input.get(win - 1)
            } else {
                Value::ERROR
            }
        }
        ExtType::Input => {
            let e = extra.unwrap_or(Value::NIL);
            if e.width() != 1 {
                Value::ERROR
            } else {
                e
            }
        }
        ExtType::Zero => Value::FALSE,
    };
    input.extend_width(a.out_width.width(), extend)
}

pub fn paint_extender(g: &mut dyn Graphics, info: &PaintInfo, a: &ExtenderAttributes) {
    let bds = extender_offset_bounds().translate(info.loc.x(), info.loc.y());
    let asc = g.font_ascent();
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    let s0 = crate::library::STD.get(a.ty.label_key());
    let s1 = crate::library::STD.get("extenderMainLabel");
    let x = bds.x() + bds.width() / 2;
    let y0 = bds.y() + (bds.height() / 2 + asc) / 2;
    let y1 = bds.y() + (3 * bds.height() / 2 + asc) / 2;
    g.draw_text(&s0, x, y0, H_CENTER, V_BASELINE);
    g.draw_text(&s1, x, y1, H_CENTER, V_BASELINE);
    let ps = extender_ports(a);
    draw_port_label(
        g,
        info,
        ps[0].0,
        0,
        &a.out_width.width().to_string(),
        Direction::West,
    );
    draw_port_label(
        g,
        info,
        ps[1].0,
        1,
        &a.in_width.width().to_string(),
        Direction::East,
    );
    if a.ty == ExtType::Input {
        crate::std::memory::draw_port(g, info, ps[2].0, 2);
    }
}

// ---- Bit Selector ----

#[derive(Clone, Debug, PartialEq)]
pub struct BitSelAttributes {
    pub facing: Direction,
    /// `StdAttr.SELECT_LOC == SELECT_TOP_RIGHT`
    pub select_top_right: bool,
    pub width: BitWidth,
    pub group: BitWidth,
}

impl Default for BitSelAttributes {
    fn default() -> Self {
        BitSelAttributes {
            facing: Direction::East,
            select_top_right: false,
            width: BitWidth::create(8),
            group: BitWidth::ONE,
        }
    }
}

impl BitSelAttributes {
    /// `SELECT_ATTR`: bits of the select input.
    pub fn select_bits(&self) -> i32 {
        let mut groups = (self.width.width() + self.group.width() - 1) / self.group.width() - 1;
        let mut select_bits = 1;
        if groups > 0 {
            while groups != 1 {
                groups >>= 1;
                select_bits += 1;
            }
        }
        select_bits
    }
}

pub fn bitsel_offset_bounds(a: &BitSelAttributes) -> Bounds {
    Bounds::create(-30, -15, 30, 30).rotate(Direction::East, a.facing, 0, 0)
}

pub fn bitsel_ports(a: &BitSelAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let bl = !a.select_top_right;
    let (in_pt, sel_pt) = match a.facing {
        Direction::West => (l(30, 0), if bl { l(10, -10) } else { l(10, 10) }),
        Direction::North => (l(0, 30), if bl { l(-10, 10) } else { l(10, 10) }),
        Direction::South => (l(0, -30), if bl { l(-10, -10) } else { l(10, -10) }),
        Direction::East => (l(-30, 0), if bl { l(-10, 10) } else { l(-10, -10) }),
    };
    vec![
        (l(0, 0), PortType::Output, a.group),
        (in_pt, PortType::Input, a.width),
        (sel_pt, PortType::Input, BitWidth::create(a.select_bits())),
    ]
}

/// `BitSelector.propagate`
pub fn bitsel_propagate(a: &BitSelAttributes, data: Value, select: Value) -> Value {
    let group_bits = a.group;
    if !select.is_fully_defined() {
        Value::create_unknown(group_bits)
    } else {
        let shift = (select.to_long_value() as i32).wrapping_mul(group_bits.width());
        if shift >= data.width() {
            Value::create_known(group_bits, 0)
        } else if group_bits.width() == 1 {
            data.get(shift)
        } else {
            let bits: Vec<Value> = (0..group_bits.width())
                .map(|i| {
                    if shift + i >= data.width() {
                        Value::FALSE
                    } else {
                        data.get(shift + i)
                    }
                })
                .collect();
            Value::from_bits(&bits)
        }
    }
}

pub fn paint_bitsel(g: &mut dyn Graphics, info: &PaintInfo, a: &BitSelAttributes) {
    let bds = bitsel_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    crate::std::plexers::draw_trapezoid(g, bds, a.facing, 9);
    if !info.ghost {
        g.draw_centered_text("Sel", bds.x() + bds.width() / 2, bds.y() + bds.height() / 2);
        let offs: Vec<Location> = bitsel_ports(a).into_iter().map(|p| p.0).collect();
        draw_ports(g, info, &offs);
    }
}

// ---- Priority Encoder ----

#[derive(Clone, Debug, PartialEq)]
pub struct PriorityAttributes {
    pub facing: Direction,
    pub select: BitWidth,
    /// `DISABLED_ZERO` (true) / `DISABLED_FLOATING`
    pub disabled_zero: bool,
}

impl Default for PriorityAttributes {
    fn default() -> Self {
        PriorityAttributes {
            facing: Direction::East,
            select: BitWidth::create(3),
            disabled_zero: true,
        }
    }
}

const P_OUT: usize = 0;
const P_EN_IN: usize = 1;
const P_EN_OUT: usize = 2;
const P_GS: usize = 3;

pub fn priority_offset_bounds(a: &PriorityAttributes) -> Bounds {
    let inputs = 1 << a.select.width();
    let offs = -5 * inputs;
    let len = 10 * inputs + 10;
    match a.facing {
        Direction::North => Bounds::create(offs, 0, len, 40),
        Direction::South => Bounds::create(offs, -40, len, 40),
        Direction::West => Bounds::create(0, offs, 40, len),
        Direction::East => Bounds::create(-40, offs, 40, len),
    }
}

pub fn priority_ports(a: &PriorityAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let n = 1usize << a.select.width();
    let ni = n as i32;
    let one = BitWidth::ONE;
    let mut ps: Vec<(Location, PortType, BitWidth)> = Vec::with_capacity(n + 4);
    let mut tail = vec![None; 4];
    if matches!(a.facing, Direction::North | Direction::South) {
        let x = -5 * ni + 10;
        let y = if a.facing == Direction::North {
            40
        } else {
            -40
        };
        for i in 0..ni {
            ps.push((l(x + 10 * i, y), PortType::Input, one));
        }
        tail[P_OUT] = Some((l(0, 0), PortType::Output, a.select));
        tail[P_EN_IN] = Some((l(x + 10 * ni, y / 2), PortType::Input, one));
        tail[P_EN_OUT] = Some((l(x - 10, y / 2), PortType::Output, one));
        tail[P_GS] = Some((l(10, 0), PortType::Output, one));
    } else {
        let x = if a.facing == Direction::East { -40 } else { 40 };
        let y = -5 * ni + 10;
        for i in 0..ni {
            ps.push((l(x, y + 10 * i), PortType::Input, one));
        }
        tail[P_OUT] = Some((l(0, 0), PortType::Output, a.select));
        tail[P_EN_IN] = Some((l(x / 2, y + 10 * ni), PortType::Input, one));
        tail[P_EN_OUT] = Some((l(x / 2, y - 10), PortType::Output, one));
        tail[P_GS] = Some((l(0, 10), PortType::Output, one));
    }
    ps.extend(tail.into_iter().flatten());
    ps
}

/// `PriorityEncoder.propagate`: (port index, value) outputs.
pub fn priority_propagate(
    a: &PriorityAttributes,
    rd: &dyn Fn(usize) -> Value,
) -> Vec<(usize, Value)> {
    let select = a.select;
    let n = 1usize << select.width();
    let enabled = rd(n + P_EN_IN) != Value::FALSE;
    let mut out: i32 = -1;
    let out_default;
    if enabled {
        out_default = Value::create_unknown(select);
        for i in (0..n).rev() {
            if rd(i) == Value::TRUE {
                out = i as i32;
                break;
            }
        }
    } else {
        let base = if a.disabled_zero {
            Value::FALSE
        } else {
            Value::UNKNOWN
        };
        out_default = Value::repeat(base, select.width());
    }
    if out < 0 {
        vec![
            (n + P_OUT, out_default),
            (
                n + P_EN_OUT,
                if enabled { Value::TRUE } else { Value::FALSE },
            ),
            (n + P_GS, Value::FALSE),
        ]
    } else {
        vec![
            (n + P_OUT, Value::create_known(select, i64::from(out))),
            (n + P_EN_OUT, Value::FALSE),
            (n + P_GS, Value::TRUE),
        ]
    }
}

pub fn paint_priority(g: &mut dyn Graphics, info: &PaintInfo, a: &PriorityAttributes) {
    let bds = priority_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    g.set_color(Color::from_rgb(0x808080));
    let (x0, y0, halign) = match a.facing {
        Direction::West => (bds.x() + bds.width() - 3, bds.y() + 15, H_RIGHT),
        Direction::North => (bds.x() + 10, bds.y() + bds.height() - 2, H_CENTER),
        Direction::South => (bds.x() + 10, bds.y() + 12, H_CENTER),
        Direction::East => (bds.x() + 3, bds.y() + 15, H_LEFT),
    };
    g.draw_text("0", x0, y0, halign, V_BASELINE);
    g.set_color(info.component_color);
    g.draw_centered_text("Pri", bds.x() + bds.width() / 2, bds.y() + bds.height() / 2);
    let offs: Vec<Location> = priority_ports(a).into_iter().map(|p| p.0).collect();
    draw_ports(g, info, &offs);
}

#[allow(dead_code)]
const _DELAY: i32 = DELAY;
