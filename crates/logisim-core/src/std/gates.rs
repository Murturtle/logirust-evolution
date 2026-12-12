//! Port of `std.gates`: AbstractGate geometry/logic, GateFunctions, PainterShaped, NotGate.
//!
//! Painting follows the ANSI "shaped" style (the default `AppPreferences.GATE_SHAPE`).
//! Rectangular (IEC) and DIN painters are not ported yet.

use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, GeneralPath, Graphics};
use std::cell::RefCell;
use std::collections::HashMap;

pub const MAX_INPUTS: i32 = 64;
/// `GateAttributes.DELAY`
pub const DELAY: i32 = 1;

/// `GateAttributes.OUTPUT_*`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputBehavior {
    /// "01"
    Output01,
    /// "0Z"
    Output0Z,
    /// "Z1"
    OutputZ1,
}

/// `GateAttributes.XOR_*`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XorBehavior {
    One,
    Odd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GateKind {
    And,
    Or,
    Nand,
    Nor,
    Xor,
    Xnor,
    OddParity,
    EvenParity,
}

impl GateKind {
    pub const ALL: [GateKind; 8] = [
        Self::And,
        Self::Or,
        Self::Nand,
        Self::Nor,
        Self::Xor,
        Self::Xnor,
        Self::OddParity,
        Self::EvenParity,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::And => "AND Gate",
            Self::Or => "OR Gate",
            Self::Nand => "NAND Gate",
            Self::Nor => "NOR Gate",
            Self::Xor => "XOR Gate",
            Self::Xnor => "XNOR Gate",
            Self::OddParity => "Odd Parity",
            Self::EvenParity => "Even Parity",
        }
    }
    fn bonus_width(self) -> i32 {
        match self {
            Self::Xor | Self::Xnor => 10,
            _ => 0,
        }
    }
    fn negate_output(self) -> bool {
        matches!(self, Self::Nand | Self::Nor | Self::Xnor)
    }
    fn paint_input_lines(self) -> bool {
        matches!(self, Self::Or | Self::Nor | Self::Xor | Self::Xnor)
    }
    pub fn is_xor(self) -> bool {
        matches!(self, Self::Xor | Self::Xnor)
    }
}

/// Port of `GateAttributes` (values only; the attribute-table plumbing comes with attributes).
#[derive(Clone, Debug, PartialEq)]
pub struct GateAttributes {
    pub facing: Direction,
    pub width: BitWidth,
    /// `ATTR_SIZE` option value: 30 (narrow), 50 (medium, default), 70 (wide).
    pub size: i32,
    pub inputs: i32,
    pub negated: i64,
    pub out: OutputBehavior,
    pub xor: Option<XorBehavior>,
    pub label: String,
}

impl GateAttributes {
    pub fn new(is_xor: bool) -> Self {
        GateAttributes {
            facing: Direction::East,
            width: BitWidth::ONE,
            size: 50,
            inputs: 2,
            negated: 0,
            out: OutputBehavior::Output01,
            xor: if is_xor { Some(XorBehavior::One) } else { None },
            label: String::new(),
        }
    }

    /// `setValue(StdAttr.WIDTH, ...)` including the Java negation-mask quirk:
    /// `mask = bits >= 64 ? -1L : ((1L << inputs) - 1)` (note: *inputs*, not bits).
    pub fn set_width(&mut self, width: BitWidth) {
        self.width = width;
        let bits = width.width();
        let mask: i64 = if bits >= 64 {
            -1
        } else {
            (1i64.wrapping_shl(self.inputs as u32)) - 1
        };
        self.negated &= mask;
    }

    /// `setValue(NegateAttribute, bool)`: QUIRK: `negated |= 1 << index` is an *int* shift.
    pub fn set_negated(&mut self, index: i32, value: bool) {
        if value {
            self.negated |= i64::from(1i32.wrapping_shl(index as u32));
        } else {
            self.negated &= !i64::from(1i32.wrapping_shl(index as u32));
        }
    }

    fn negated_bit(&self, index: i32) -> i32 {
        ((self.negated.wrapping_shr(index as u32)) & 1) as i32
    }
}

/// `AbstractGate.getInputOffset(attrs, index)`.
pub fn input_offset(kind: GateKind, attrs: &GateAttributes, index: i32) -> Location {
    let inputs = attrs.inputs;
    let facing = attrs.facing;
    let size = attrs.size;
    let axis_length = size + kind.bonus_width() + if kind.negate_output() { 10 } else { 0 };
    let (skip_start, skip_dist, skip_lower_even);
    if inputs <= 3 {
        if size < 40 {
            skip_start = -5;
            skip_dist = 10;
            skip_lower_even = 10;
        } else if size < 60 || inputs <= 2 {
            skip_start = -10;
            skip_dist = 20;
            skip_lower_even = 20;
        } else {
            skip_start = -15;
            skip_dist = 30;
            skip_lower_even = 30;
        }
    } else if inputs == 4 && size >= 60 {
        skip_start = -5;
        skip_dist = 20;
        skip_lower_even = 0;
    } else {
        skip_start = -5;
        skip_dist = 10;
        skip_lower_even = 10;
    }
    let mut dy;
    if (inputs & 1) == 1 {
        dy = skip_start * (inputs - 1) + skip_dist * index;
    } else {
        dy = skip_start * inputs + skip_dist * index;
        if index >= inputs / 2 {
            dy += skip_lower_even;
        }
        if inputs == 4 && size >= 60 {
            dy -= 10;
        }
    }
    let mut dx = axis_length;
    if attrs.negated_bit(index) == 1 {
        dx += 10;
    }
    match facing {
        Direction::North => Location::create(dy, dx, true),
        Direction::South => Location::create(dy, -dx, true),
        Direction::West => Location::create(dx, dy, true),
        Direction::East => Location::create(-dx, dy, true),
    }
}

/// `AbstractGate.getOffsetBounds(attrs)`.
pub fn offset_bounds(kind: GateKind, attrs: &GateAttributes) -> Bounds {
    let facing = attrs.facing;
    let size = attrs.size;
    let mut inputs = attrs.inputs;
    if inputs % 2 == 0 {
        inputs += 1;
    }
    let mut width = size + kind.bonus_width() + if kind.negate_output() { 10 } else { 0 };
    if attrs.negated != 0 {
        width += 10;
    }
    let height = (10 * inputs).max(size);
    match facing {
        Direction::South => Bounds::create(-height / 2, -width, height, width),
        Direction::North => Bounds::create(-height / 2, 0, height, width),
        Direction::West => Bounds::create(0, -height / 2, width, height),
        Direction::East => Bounds::create(-width, -height / 2, width, height),
    }
}

/// Port locations relative to the gate: output first (0,0), then each input.
pub fn port_offsets(kind: GateKind, attrs: &GateAttributes) -> Vec<Location> {
    let mut v = vec![Location::create(0, 0, true)];
    for i in 0..attrs.inputs {
        v.push(input_offset(kind, attrs, i));
    }
    v
}

/// `AbstractGate.contains(loc, attrs)` (loc relative to the component location).
pub fn contains(kind: GateKind, attrs: &GateAttributes, loc: Location) -> bool {
    let bds = offset_bounds(kind, attrs);
    if !bds.contains(loc) {
        return false;
    }
    if attrs.negated == 0 {
        return true;
    }
    let delt = match attrs.facing {
        Direction::North => loc.y() - (bds.y() + bds.height()),
        Direction::South => loc.y() - bds.y(),
        Direction::West => loc.x() - (bds.x() + bds.height()),
        Direction::East => loc.x() - bds.x(),
    };
    if delt.abs() > 5 {
        return true;
    }
    for i in 1..=attrs.inputs {
        let offs = input_offset(kind, attrs, i);
        if loc.manhattan_distance_to(offs) <= 5 {
            return true;
        }
    }
    false
}

// ---- GateFunctions ----

fn compute_and(inputs: &[Value]) -> Value {
    inputs[1..].iter().fold(inputs[0], |acc, v| acc.and(*v))
}
fn compute_or(inputs: &[Value]) -> Value {
    inputs[1..].iter().fold(inputs[0], |acc, v| acc.or(*v))
}
fn compute_odd_parity(inputs: &[Value]) -> Value {
    inputs[1..].iter().fold(inputs[0], |acc, v| acc.xor(*v))
}
fn compute_exactly_one(inputs: &[Value]) -> Value {
    let width = inputs[0].width();
    let mut ret = Vec::with_capacity(width as usize);
    for i in 0..width {
        let mut count = 0;
        for inp in inputs {
            let v = inp.get(i);
            if v == Value::TRUE {
                count += 1;
            } else if v == Value::FALSE {
            } else {
                count = -1;
                break;
            }
        }
        ret.push(if count < 0 {
            Value::ERROR
        } else if count == 1 {
            Value::TRUE
        } else {
            Value::FALSE
        });
    }
    Value::from_bits(&ret)
}

/// `computeOutput` of each gate class.
pub fn compute_output(kind: GateKind, xor: Option<XorBehavior>, inputs: &[Value]) -> Value {
    let xor_value = |inputs: &[Value]| match xor {
        Some(XorBehavior::Odd) => compute_odd_parity(inputs),
        _ => compute_exactly_one(inputs),
    };
    match kind {
        GateKind::And => compute_and(inputs),
        GateKind::Or => compute_or(inputs),
        GateKind::Nand => compute_and(inputs).not(),
        GateKind::Nor => compute_or(inputs).not(),
        GateKind::Xor => xor_value(inputs),
        GateKind::Xnor => xor_value(inputs).not(),
        GateKind::OddParity => compute_odd_parity(inputs),
        GateKind::EvenParity => compute_odd_parity(inputs).not(),
    }
}

/// `AbstractGate.pullOutput`.
pub fn pull_output(value: Value, out: OutputBehavior) -> Value {
    if out == OutputBehavior::Output01 {
        return value;
    }
    let mut v = value.get_all();
    for b in v.iter_mut() {
        // OUTPUT_0Z: 1 becomes floating; OUTPUT_Z1: 0 becomes floating.
        let float = (out == OutputBehavior::Output0Z && *b == Value::TRUE)
            || (out == OutputBehavior::OutputZ1 && *b == Value::FALSE);
        if float {
            *b = Value::UNKNOWN;
        }
    }
    Value::from_bits(&v)
}

/// `AbstractGate.propagate`. `port_values[i]` is `None` when the port is not connected.
/// Returns the output value (written to port 0 with delay [`DELAY`]).
pub fn propagate(
    kind: GateKind,
    attrs: &GateAttributes,
    port_values: &[Option<Value>],
    error_if_undefined: bool,
) -> Value {
    propagate_with(
        kind,
        attrs,
        port_values,
        error_if_undefined,
        &mut Vec::new(),
    )
}

/// [`propagate`] with a caller-provided buffer for the input values (no allocation).
pub fn propagate_with(
    kind: GateKind,
    attrs: &GateAttributes,
    port_values: &[Option<Value>],
    error_if_undefined: bool,
    inputs: &mut Vec<Value>,
) -> Value {
    inputs.clear();
    let mut error = false;
    for i in 1..=attrs.inputs {
        match port_values.get(i as usize).copied().flatten() {
            Some(v) => {
                let negated_bit = attrs.negated_bit(i - 1);
                inputs.push(if negated_bit == 1 { v.not() } else { v });
            }
            None => {
                if error_if_undefined {
                    error = true;
                }
            }
        }
    }
    if inputs.is_empty() || error {
        Value::create_error(attrs.width)
    } else {
        pull_output(compute_output(kind, attrs.xor, inputs), attrs.out)
    }
}

// ---- PainterShaped ----

fn path_narrow() -> GeneralPath {
    let mut p = GeneralPath::new();
    p.move_to(0.0, 0.0);
    p.quad_to(-10.0, -15.0, -30.0, -15.0);
    p.quad_to(-22.0, 0.0, -30.0, 15.0);
    p.quad_to(-10.0, 15.0, 0.0, 0.0);
    p.close_path();
    p
}
fn path_medium() -> GeneralPath {
    let mut p = GeneralPath::new();
    p.move_to(0.0, 0.0);
    p.quad_to(-20.0, -25.0, -50.0, -25.0);
    p.quad_to(-37.0, 0.0, -50.0, 25.0);
    p.quad_to(-20.0, 25.0, 0.0, 0.0);
    p.close_path();
    p
}
fn path_wide() -> GeneralPath {
    let mut p = GeneralPath::new();
    p.move_to(0.0, 0.0);
    p.quad_to(-25.0, -35.0, -70.0, -35.0);
    p.quad_to(-50.0, 0.0, -70.0, 35.0);
    p.quad_to(-25.0, 35.0, 0.0, 0.0);
    p.close_path();
    p
}
fn shield_narrow() -> GeneralPath {
    let mut p = GeneralPath::new();
    p.move_to(-30.0, -15.0);
    p.quad_to(-22.0, 0.0, -30.0, 15.0);
    p
}
fn shield_medium() -> GeneralPath {
    let mut p = GeneralPath::new();
    p.move_to(-50.0, -25.0);
    p.quad_to(-37.0, 0.0, -50.0, 25.0);
    p
}
fn shield_wide() -> GeneralPath {
    let mut p = GeneralPath::new();
    p.move_to(-70.0, -35.0);
    p.quad_to(-50.0, 0.0, -70.0, 35.0);
    p
}

/// `PainterShaped.computeShield(width, height)` (int arithmetic like Java).
fn compute_shield(width: i32, height: i32) -> GeneralPath {
    let base = if width < 40 {
        shield_narrow()
    } else if width < 60 {
        shield_medium()
    } else {
        shield_wide()
    };
    if height <= width {
        return base;
    }
    let wing_height = (height - width) / 2;
    let dx = 20.min(wing_height / 4);
    let f = |v: i32| f64::from(v);
    let mut path = GeneralPath::new();
    path.move_to(f(-width), f(-height / 2));
    path.quad_to(
        f(-width + dx),
        f(-(width + height) / 4),
        f(-width),
        f(-width / 2),
    );
    path.append(&base, true);
    path.quad_to(
        f(-width + dx),
        f((width + height) / 4),
        f(-width),
        f(height / 2),
    );
    path
}

thread_local! {
    /// QUIRK (kept): `PainterShaped.INPUT_LENGTHS` is keyed by `inputs * 31 + size` only, so the
    /// first caller's negation pattern determines the cached lengths.
    static INPUT_LENGTHS: RefCell<HashMap<i32, Vec<i32>>> = RefCell::new(HashMap::new());
}

/// `PainterShaped.getInputLineLengths(attrs, factory)`.
pub fn input_line_lengths(attrs: &GateAttributes) -> Vec<i32> {
    let inputs = attrs.inputs;
    let main_height = attrs.size;
    let key = inputs.wrapping_mul(31).wrapping_add(main_height);
    if let Some(v) = INPUT_LENGTHS.with(|m| m.borrow().get(&key).cloned()) {
        return v;
    }
    let mut a = attrs.clone();
    a.facing = Direction::East;
    // OrGate.FACTORY.getInputOffset(...)
    let loc0 = input_offset(GateKind::Or, &a, 0);
    let locn = input_offset(GateKind::Or, &a, inputs - 1);
    let mut total_height = 10 + loc0.manhattan_distance_to(locn);
    if total_height < main_height {
        total_height = main_height;
    }
    let path = compute_shield(main_height, total_height);
    let mut lengths = vec![0; inputs.max(0) as usize];
    for (i, len) in lengths.iter_mut().enumerate() {
        let loci = input_offset(GateKind::Or, &a, i as i32);
        let (mut px, py) = (f64::from(loci.x() + 1) as f32, loci.y() as f32);
        let mut iters = 0;
        while path.contains(f64::from(px), f64::from(py)) && iters < 15 {
            iters += 1;
            px += 1.0;
        }
        if iters >= 15 {
            iters = 0;
        }
        *len = iters;
    }
    INPUT_LENGTHS.with(|m| m.borrow_mut().insert(key, lengths.clone()));
    lengths
}

/// What the painters need to know about the component being painted
/// (`InstancePainter` / `ComponentDrawContext`).
pub struct PaintInfo<'a> {
    /// Component location.
    pub loc: Location,
    /// True when painting a ghost/placement preview (no instance).
    pub ghost: bool,
    pub show_state: bool,
    pub print_view: bool,
    /// Value on each port (0 = output, 1.. = inputs) when `show_state`.
    pub port_values: &'a [Value],
    pub component_color: Color,
}

fn draw_dongle(g: &mut dyn Graphics, x: i32, y: i32) {
    g.set_stroke_width(2.0);
    g.draw_oval(x - 4, y - 4, 9, 9);
}

fn draw_pin_marker(g: &mut dyn Graphics, x: i32, y: i32) {
    // PinAppearance default: DOT_SMALL (radius 4, offset 2)
    g.fill_oval(x - 2, y - 2, 4, 4);
}

fn draw_centered_arc(g: &mut dyn Graphics, x: i32, y: i32, r: i32, start: i32, dist: i32) {
    g.draw_arc(x - r, y - r, 2 * r, 2 * r, start, dist);
}

fn paint_input_lines(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    kind: GateKind,
    attrs: &GateAttributes,
) {
    let loc = info.loc;
    let facing = attrs.facing;
    let lengths = input_line_lengths(attrs);
    if info.ghost {
        // drawing ghost - negation bubbles
        for i in 0..attrs.inputs {
            if attrs.negated_bit(i) == 1 {
                let offs = input_offset(kind, attrs, i);
                let loci = loc.translate(offs.x(), offs.y());
                let cent = loci.translate_dir(facing, lengths[i as usize] + 5);
                draw_dongle(g, cent.x(), cent.y());
            }
        }
    } else {
        let base_color = g.color();
        g.set_stroke_width(3.0);
        for i in 0..attrs.inputs {
            let offs = input_offset(kind, attrs, i);
            let src = loc.translate(offs.x(), offs.y());
            let len = lengths[i as usize];
            if len != 0 && !info.print_view {
                if info.show_state {
                    g.set_color(info.port_values[(i + 1) as usize].color());
                } else {
                    g.set_color(base_color);
                }
                let dst = src.translate_dir(facing, len);
                g.draw_line(src.x(), src.y(), dst.x(), dst.y());
            }
            if attrs.negated_bit(i) == 1 {
                let cent = src.translate_dir(facing, lengths[i as usize] + 5);
                g.set_color(base_color);
                draw_dongle(g, cent.x(), cent.y());
                g.set_stroke_width(3.0);
            }
        }
    }
}

fn paint_and(g: &mut dyn Graphics, width: i32, height: i32) {
    g.set_stroke_width(2.0);
    let xp = [-width / 2, -width + 1, -width + 1, -width / 2];
    let yp = [-width / 2, -width / 2, width / 2, width / 2];
    draw_centered_arc(g, -width / 2, 0, width / 2, -90, 180);
    g.draw_polyline(&xp, &yp);
    if height > width {
        g.draw_line(-width + 1, -height / 2, -width + 1, height / 2);
    }
}

fn paint_shield(g: &mut dyn Graphics, xlate: i32, width: i32, height: i32) {
    g.set_stroke_width(2.0);
    g.translate(f64::from(xlate), 0.0);
    g.draw_path(&compute_shield(width, height));
    g.translate(f64::from(-xlate), 0.0);
}

fn paint_or(g: &mut dyn Graphics, width: i32, height: i32) {
    g.set_stroke_width(2.0);
    let path = if width < 40 {
        path_narrow()
    } else if width < 60 {
        path_medium()
    } else {
        path_wide()
    };
    g.draw_path(&path);
    if height > width {
        paint_shield(g, 0, width, height);
    }
}

fn paint_xor(g: &mut dyn Graphics, width: i32, height: i32) {
    paint_or(g, width - 10, width - 10);
    paint_shield(g, -10, width - 10, height);
}

/// `AbstractGate.paintRectangular` + `ComponentDrawContext.drawRectangle(x, y, w, h, label)`
/// (parity gates draw this in the shaped style too; `negateOutput` is false for them).
fn paint_rectangular(g: &mut dyn Graphics, width: i32, height: i32, label: &str) {
    let (x, y) = (-width, -height / 2);
    g.set_stroke_width(2.0);
    g.draw_rect(x, y, width, height);
    if !label.is_empty() {
        let lwid = g.string_width(label);
        let ascent = g.font_ascent();
        if height > 20 {
            // centered at top edge
            g.draw_string(label, x + (width - lwid) / 2, y + 2 + ascent);
        } else {
            // centered overall
            g.draw_string(label, x + (width - lwid) / 2, y + (height + ascent) / 2 - 1);
        }
    }
}

fn paint_shape(g: &mut dyn Graphics, kind: GateKind, width: i32, height: i32) {
    match kind {
        GateKind::And | GateKind::Nand => paint_and(g, width, height),
        GateKind::Or | GateKind::Nor => paint_or(g, width, height),
        GateKind::Xor | GateKind::Xnor => paint_xor(g, width, height),
        GateKind::OddParity => paint_rectangular(g, width, height, "2k+1"),
        GateKind::EvenParity => paint_rectangular(g, width, height, "2k"),
    }
}

/// `AbstractGate.paintBase` (shaped style).
fn paint_base(g: &mut dyn Graphics, info: &PaintInfo, kind: GateKind, attrs: &GateAttributes) {
    let facing = attrs.facing;
    let loc = info.loc;
    let bds = offset_bounds(kind, attrs);
    let (mut width, mut height) = (bds.width(), bds.height());
    if facing == Direction::North || facing == Direction::South {
        std::mem::swap(&mut width, &mut height);
    }
    if attrs.negated != 0 {
        width -= 10;
    }
    let base_color = info.component_color;
    if kind.paint_input_lines() {
        g.set_color(base_color);
        paint_input_lines(g, info, kind, attrs);
    } else if attrs.negated != 0 {
        g.set_color(base_color);
        for i in 0..attrs.inputs {
            if attrs.negated_bit(i) == 1 {
                let inp = input_offset(kind, attrs, i);
                let cen = inp.translate_dir(facing, 5);
                draw_dongle(g, loc.x() + cen.x(), loc.y() + cen.y());
            }
        }
    }
    g.set_color(base_color);
    g.save();
    g.translate(f64::from(loc.x()), f64::from(loc.y()));
    if facing != Direction::East {
        g.rotate(-facing.to_radians());
    }
    if kind.negate_output() {
        g.translate(-10.0, 0.0);
        paint_shape(g, kind, width - 10, height);
        draw_dongle(g, 5, 0);
        g.translate(10.0, 0.0);
    } else {
        paint_shape(g, kind, width, height);
    }
    g.restore();
    // painter.drawLabel(): label text fields are drawn by the component (not ported yet).
}

/// `AbstractGate.paintGhost`.
pub fn paint_ghost(g: &mut dyn Graphics, info: &PaintInfo, kind: GateKind, attrs: &GateAttributes) {
    paint_base(g, info, kind, attrs);
}

/// `AbstractGate.paintInstance` (shaped style: ports are drawn unless in print view).
pub fn paint_instance(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    kind: GateKind,
    attrs: &GateAttributes,
) {
    paint_base(g, info, kind, attrs);
    if !info.print_view {
        draw_ports(g, info, &port_offsets(kind, attrs));
    }
}

/// `ComponentDrawContext.drawPins`: a dot on every port, coloured by value when showing state.
pub fn draw_ports(g: &mut dyn Graphics, info: &PaintInfo, offsets: &[Location]) {
    let cur = g.color();
    for (i, o) in offsets.iter().enumerate() {
        if info.show_state {
            g.set_color(info.port_values[i].color());
        } else {
            g.set_color(Color::BLACK);
        }
        draw_pin_marker(g, info.loc.x() + o.x(), info.loc.y() + o.y());
    }
    g.set_color(cur);
}

// ---- NotGate ----

/// `NotGate.ATTR_SIZE` options: 20 (narrow) and 30 (wide, default).
#[derive(Clone, Debug, PartialEq)]
pub struct NotAttributes {
    pub facing: Direction,
    pub width: BitWidth,
    pub size: i32,
    pub out: OutputBehavior,
    pub label: String,
}

impl Default for NotAttributes {
    fn default() -> Self {
        NotAttributes {
            facing: Direction::East,
            width: BitWidth::ONE,
            size: 30,
            out: OutputBehavior::Output01,
            label: String::new(),
        }
    }
}

pub const NOT_NAME: &str = "NOT Gate";

pub fn not_offset_bounds(attrs: &NotAttributes) -> Bounds {
    let len = if attrs.size == 20 { 20 } else { 30 };
    match attrs.facing {
        Direction::South => Bounds::create(-9, -len, 18, len),
        Direction::North => Bounds::create(-9, 0, 18, len),
        Direction::West => Bounds::create(0, -9, len, 18),
        Direction::East => Bounds::create(-len, -9, len, 18),
    }
}

/// `NotGate.configurePorts`: output at (0,0), input at `facing` * dx.
pub fn not_port_offsets(attrs: &NotAttributes) -> Vec<Location> {
    let dx = if attrs.size == 20 { -20 } else { -30 };
    let out = Location::create(0, 0, true).translate_dir(attrs.facing, dx);
    vec![Location::create(0, 0, true), out]
}

/// `Buffer.repair`: with the "error" gate-undefined option, undefined and missing bits become
/// error bits; then `AbstractGate.pullOutput`.
pub fn repair(v: Value, width: BitWidth, out: OutputBehavior, error_if_undefined: bool) -> Value {
    let repaired = if error_if_undefined {
        let vw = v.width();
        let ww = width.width();
        if vw == ww && v.is_fully_defined() {
            return v;
        }
        let vs: Vec<Value> = (0..ww)
            .map(|i| {
                let ini = if i < vw { v.get(i) } else { Value::ERROR };
                if ini.is_fully_defined() {
                    ini
                } else {
                    Value::ERROR
                }
            })
            .collect();
        Value::from_bits(&vs)
    } else {
        v
    };
    pull_output(repaired, out)
}

/// `NotGate.propagate`
pub fn not_propagate(attrs: &NotAttributes, input: Value, error_if_undefined: bool) -> Value {
    // `Buffer.repair` already applies `pullOutput`; the inverter applies it again to the result
    let repaired = repair(
        input,
        attrs.width,
        OutputBehavior::Output01,
        error_if_undefined,
    );
    pull_output(repaired.not(), attrs.out)
}

pub fn paint_not(g: &mut dyn Graphics, info: &PaintInfo, attrs: &NotAttributes) {
    g.set_color(info.component_color);
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    if attrs.facing != Direction::East {
        g.rotate(-attrs.facing.to_radians());
    }
    g.set_stroke_width(2.0);
    if attrs.size == 20 {
        g.draw_polyline(&[-7, -19, -19, -7], &[-1, -6, 6, 1]);
        g.draw_oval(-6, -3, 6, 6);
    } else {
        g.draw_polyline(&[-10, -29, -29, -10], &[0, -7, 7, 0]);
        g.draw_oval(-9, -4, 9, 9);
    }
    g.restore();
    if !info.ghost {
        draw_ports(g, info, &not_port_offsets(attrs));
    }
}
