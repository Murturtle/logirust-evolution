//! Port of `std.wiring`: Clock, Probe (and the shared Probe/Pin shape helpers).

use crate::data::{Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics};
use crate::std::gates::{self, PaintInfo};

/// `Probe.getOffsetBounds(dir, width, RADIX_2, newLayout, isPin)` for a 1-bit-or-wider binary probe.
pub fn probe_offset_bounds(dir: Direction, len: i32, new_layout: bool, is_pin: bool) -> Bounds {
    let max_bits_per_row = 8;
    let max_rows = 8;
    let mut rows = len / max_bits_per_row;
    if len > rows * max_bits_per_row {
        rows += 1;
    }
    let mut bwidth = if len < 2 {
        20
    } else if len >= max_bits_per_row {
        max_bits_per_row * 10
    } else {
        len * 10
    };
    let mut bheight = if rows < 2 {
        20
    } else if rows >= max_rows {
        max_rows * 20
    } else {
        rows * 20
    };
    if new_layout {
        bwidth += if len == 1 { 20 } else { 25 };
    }
    bwidth = ((bwidth + 9) / 10) * 10;
    let (x, y);
    match dir {
        Direction::East => {
            x = -bwidth;
            y = -(bheight / 2);
        }
        Direction::West => {
            x = 0;
            y = -(bheight / 2);
        }
        Direction::South | Direction::North => {
            if new_layout && is_pin {
                std::mem::swap(&mut bwidth, &mut bheight);
            }
            x = -(bwidth / 2);
            y = if dir == Direction::South { -bheight } else { 0 };
        }
    }
    Bounds::create(x, y, bwidth, bheight)
}

/// `Clock` attributes (`ATTR_HIGH`, `ATTR_LOW`, `ATTR_PHASE`, facing, label, appearance).
#[derive(Clone, Debug, PartialEq)]
pub struct ClockAttributes {
    pub facing: Direction,
    pub high: i32,
    pub low: i32,
    pub phase: i32,
    pub label: String,
    /// `ProbeAttributes.APPEAR_EVOLUTION_NEW` (the Clock factory default) vs classic.
    pub new_appearance: bool,
}

impl Default for ClockAttributes {
    fn default() -> Self {
        ClockAttributes {
            facing: Direction::East,
            high: 1,
            low: 1,
            phase: 0,
            label: String::new(),
            new_appearance: true,
        }
    }
}

pub const CLOCK_NAME: &str = "Clock";

pub fn clock_offset_bounds(a: &ClockAttributes) -> Bounds {
    probe_offset_bounds(a.facing, 1, a.new_appearance, a.new_appearance)
}

/// `ClockState.updateTick`: returns whether the sent value changed.
pub fn clock_update_tick(sending: &mut Value, ticks: i32, a: &ClockAttributes) -> bool {
    let cycle = a.high + a.low;
    let phase = ((a.phase % cycle) + cycle) % cycle;
    let is_low = ((ticks + phase) % cycle) < a.low;
    let desired = if is_low { Value::FALSE } else { Value::TRUE };
    if *sending == desired {
        return false;
    }
    *sending = desired;
    true
}

/// `Clock.paintNewShape` (shared geometry with the new-style Pin/Probe shapes).
fn paint_new_shape(g: &mut dyn Graphics, bds: Bounds, dir: Direction, ghost: bool) {
    let (x, y, width, height) = (bds.x(), bds.y(), bds.width(), bds.height());
    let (mut xpos, mut ypos) = (x + width, y + height / 2);
    let (mut rwidth, mut rheight) = (width, height);
    let mut rotation = 0.0;
    match dir {
        Direction::North => {
            rotation = -std::f64::consts::FRAC_PI_2;
            xpos = x + width / 2;
            ypos = y;
            rwidth = height;
            rheight = width;
        }
        Direction::South => {
            rotation = std::f64::consts::FRAC_PI_2;
            xpos = x + width / 2;
            ypos = y + height;
            rwidth = height;
            rheight = width;
        }
        Direction::West => {
            rotation = std::f64::consts::PI;
            xpos = x;
            ypos = y + height / 2;
        }
        Direction::East => {}
    }
    g.save();
    g.translate(f64::from(xpos), f64::from(ypos));
    g.rotate(rotation);
    g.set_stroke_width(3.0); // Wire.WIDTH
    if !ghost {
        g.draw_line(-5, 0, 0, 0);
    }
    g.set_stroke_width(2.0);
    let xs = [-rwidth, -15, -5, -15, -rwidth];
    let y_bottom = rheight / 2;
    let y_top = -y_bottom;
    let ys = [y_top, y_top, 0, y_bottom, y_bottom];
    g.draw_polygon(&xs, &ys);
    g.restore();
}

pub fn paint_clock_ghost(g: &mut dyn Graphics, loc: Location, a: &ClockAttributes) {
    let bds = clock_offset_bounds(a).translate(loc.x(), loc.y());
    g.set_stroke_width(2.0);
    g.set_color(Color::from_rgb(0x808080)); // Color.GRAY
    if a.new_appearance {
        paint_new_shape(g, bds, a.facing, true);
    } else {
        g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    }
}

/// `Clock.paintInstance`. `sending` is the clock's current output (`ClockState.sending`).
pub fn paint_clock(g: &mut dyn Graphics, info: &PaintInfo, a: &ClockAttributes, sending: Value) {
    let bds = clock_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let (mut x, mut y) = (bds.x(), bds.y());
    g.set_stroke_width(2.0);
    g.set_color(info.component_color);
    if a.new_appearance {
        paint_new_shape(g, bds, a.facing, false);
    } else {
        g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    }
    #[allow(clippy::needless_late_init)]
    let draw_up;
    if info.show_state {
        g.set_color(sending.color());
        draw_up = sending == Value::TRUE;
    } else {
        g.set_color(info.component_color);
        draw_up = true;
    }
    x += if a.facing == Direction::West && a.new_appearance {
        30
    } else {
        10
    };
    y += if a.facing == Direction::North && a.new_appearance {
        30
    } else {
        10
    };
    let xs = [x - 6, x - 6, x, x, x + 6, x + 6];
    let ys = if draw_up {
        [y, y - 4, y - 4, y + 4, y + 4, y]
    } else {
        [y, y + 4, y + 4, y - 4, y - 4, y]
    };
    g.draw_polyline(&xs, &ys);
    gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
}

// ---- Power / Ground ----

/// Attributes shared by `Power` (default facing north) and `Ground` (default south).
#[derive(Clone, Debug, PartialEq)]
pub struct SupplyAttributes {
    pub facing: Direction,
    pub width: crate::data::BitWidth,
}

impl SupplyAttributes {
    pub fn power() -> Self {
        SupplyAttributes {
            facing: Direction::North,
            width: crate::data::BitWidth::ONE,
        }
    }
    pub fn ground() -> Self {
        SupplyAttributes {
            facing: Direction::South,
            width: crate::data::BitWidth::ONE,
        }
    }
}

pub const POWER_NAME: &str = "Power";
pub const GROUND_NAME: &str = "Ground";

pub fn power_offset_bounds(a: &SupplyAttributes) -> Bounds {
    Bounds::create(0, -8, 15, 16).rotate(Direction::East, a.facing, 0, 0)
}

pub fn ground_offset_bounds(a: &SupplyAttributes) -> Bounds {
    Bounds::create(0, -8, 14, 16).rotate(Direction::East, a.facing, 0, 0)
}

/// `Power.drawInstance` / `Ground.drawInstance`.
fn paint_supply(g: &mut dyn Graphics, info: &PaintInfo, a: &SupplyAttributes, ground: bool) {
    let is_ghost = info.ghost;
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    let degrees = (Direction::East.to_degrees() - a.facing.to_degrees() + 360) % 360;
    g.rotate(f64::from(degrees).to_radians());
    g.set_stroke_width(3.0); // Wire.WIDTH
    if !is_ghost && info.show_state {
        g.set_color(
            info.port_values
                .first()
                .copied()
                .unwrap_or(Value::NIL)
                .color(),
        );
    }
    g.draw_line(0, 0, 5, 0);
    g.set_stroke_width(1.0);
    if !is_ghost {
        let level = if ground { Value::FALSE } else { Value::TRUE };
        g.set_color(Value::repeat(level, a.width.width()).color());
    }
    if ground {
        g.draw_line(6, -8, 6, 8);
        g.draw_line(9, -5, 9, 5);
        g.draw_line(12, -2, 12, 2);
    } else {
        g.draw_polygon(&[6, 14, 6], &[-8, 0, 8]);
    }
    g.restore();
}

pub fn paint_supply_instance(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &SupplyAttributes,
    ground: bool,
) {
    paint_supply(g, info, a, ground);
    gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
}

/// `DoNotConnect.drawInstance` (the ghost is gray, the instance red, plus the ports).
pub fn paint_no_connect(g: &mut dyn Graphics, info: &PaintInfo, ghost: bool) {
    let (x, y) = (info.loc.x(), info.loc.y());
    g.set_color(if ghost {
        Color::from_rgb(0x808080)
    } else {
        Color::from_rgb(0xFF0000)
    });
    g.draw_line(x - 5, y - 5, x + 5, y + 5);
    g.draw_line(x - 5, y + 5, x + 5, y - 5);
    if !ghost {
        gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
    }
}

pub fn paint_supply_ghost(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &SupplyAttributes,
    ground: bool,
) {
    paint_supply(g, info, a, ground);
}

// ---- Constant ----

#[derive(Clone, Debug, PartialEq)]
pub struct ConstantAttributes {
    pub facing: Direction,
    pub width: crate::data::BitWidth,
    pub value: Value,
}

impl Default for ConstantAttributes {
    fn default() -> Self {
        ConstantAttributes {
            facing: Direction::East,
            width: crate::data::BitWidth::ONE,
            value: Value::TRUE,
        }
    }
}

impl ConstantAttributes {
    /// `ConstantAttributes.setValue(WIDTH, ...)`: the value is sign-extended from its top bit.
    pub fn set_width(&mut self, width: crate::data::BitWidth) {
        self.width = width;
        let top = self.value.get(self.value.width() - 1);
        self.value = self.value.extend_width(width.width(), top);
    }

    /// `ConstantAttributes.setValue(ATTR_VALUE, long)`.
    pub fn set_value(&mut self, v: i64) {
        self.value = Value::create_known(self.width, v);
    }
}

pub const CONSTANT_NAME: &str = "Constant";

pub fn constant_offset_bounds(a: &ConstantAttributes) -> Bounds {
    let hex_offset = if a.width.width() == 1 { 0 } else { 2 };
    let chars = ((a.width.width() + 3) / 4) + hex_offset;
    let w = 7 + 7 * chars;
    match a.facing {
        Direction::East => Bounds::create(-w, -8, w, 16),
        Direction::West => Bounds::create(0, -8, w, 16),
        Direction::South => Bounds::create(-w / 2, -16, w, 16),
        Direction::North => Bounds::create(-w / 2, 0, w, 16),
    }
}

pub fn paint_constant_ghost(g: &mut dyn Graphics, info: &PaintInfo, a: &ConstantAttributes) {
    let v = a.value.to_long_value();
    let width = a.width.width();
    let hex = format!("{:x}", v);
    let v_str = if width == 1 { hex } else { format!("0x{hex}") };
    let bds = constant_offset_bounds(a);
    g.set_stroke_width(2.0);
    g.fill_oval(-2, -2, 4, 4);
    g.set_font(crate::gfx::Font::MONOSPACED_12);
    g.draw_centered_text(
        &v_str,
        bds.x() + bds.width() / 2,
        bds.y() + bds.height() / 2 - 2,
    );
    let _ = info;
}

pub fn paint_constant(g: &mut dyn Graphics, info: &PaintInfo, a: &ConstantAttributes) {
    let bds = constant_offset_bounds(a);
    let (x, y) = (info.loc.x(), info.loc.y());
    g.set_color(Color::from_rgb(0xE6E6E6)); // BACKGROUND_COLOR (230,230,230)
    g.fill_rect(x + bds.x(), y + bds.y(), bds.width(), bds.height());
    let v = a.value;
    g.set_font(crate::gfx::Font::MONOSPACED_12);
    if v.width() == 1 {
        g.set_color(v.color());
        g.draw_centered_text(
            &v.to_string(),
            x + bds.x() + bds.width() / 2,
            y + bds.y() + bds.height() / 2 - 2,
        );
    } else {
        g.set_color(Color::BLACK);
        g.draw_centered_text(
            &format!("0x{}", v.to_hex_string()),
            x + bds.x() + bds.width() / 2,
            y + bds.y() + bds.height() / 2 - 2,
        );
    }
    gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
}

// ---- Pull Resistor ----

#[derive(Clone, Debug, PartialEq)]
pub struct PullAttributes {
    pub facing: Direction,
    /// `ATTR_PULL_TYPE`: `Value::FALSE` ("0"), `Value::TRUE` ("1") or `Value::ERROR` ("X").
    pub pull: Value,
}

impl Default for PullAttributes {
    fn default() -> Self {
        PullAttributes {
            facing: Direction::South,
            pull: Value::FALSE,
        }
    }
}

pub const PULL_NAME: &str = "Pull Resistor";

pub fn pull_offset_bounds(a: &PullAttributes) -> Bounds {
    match a.facing {
        Direction::East => Bounds::create(-42, -18, 42, 24),
        Direction::West => Bounds::create(0, -18, 42, 24),
        Direction::North => Bounds::create(-8, 0, 26, 44),
        Direction::South => Bounds::create(-8, -44, 26, 44),
    }
}

/// `PullResistor.paintBase`; coloured parts only when `colors` is given (instance, not ghost).
fn paint_pull_base(g: &mut dyn Graphics, a: &PullAttributes, colors: Option<(Color, Color)>) {
    use crate::gfx::{H_LEFT, H_RIGHT, V_BASELINE, V_CENTER};
    let base_color = Color::BLACK;
    g.set_stroke_width(3.0);
    if let Some((c_in, _)) = colors {
        g.set_color(c_in);
    }
    let text = a.pull.to_display_string();
    match a.facing {
        Direction::East => g.draw_text(&text, -32, -14, H_RIGHT, V_CENTER),
        Direction::West => g.draw_text(&text, 32, -14, H_LEFT, V_CENTER),
        Direction::North => g.draw_text(&text, 10, 38, H_LEFT, V_BASELINE),
        Direction::South => g.draw_text(&text, 10, -32, H_LEFT, V_BASELINE),
    }
    let rotate = Direction::South.to_radians() - a.facing.to_radians();
    g.save();
    if rotate != 0.0 {
        g.rotate(rotate);
    }
    if a.pull == Value::TRUE {
        g.set_stroke_width(3.0);
        g.draw_line(0, -31, 0, -26);
        g.set_stroke_width(2.0);
        g.draw_polygon(&[-6, 6, 0], &[-32, -32, -38]);
    } else if a.pull == Value::ERROR {
        g.set_stroke_width(3.0);
        g.draw_line(0, -34, 0, -26);
        g.set_stroke_width(2.0);
        g.draw_line(-4, -38, 4, -30);
        g.draw_line(-4, -30, 4, -38);
    } else {
        g.set_stroke_width(3.0);
        g.draw_line(0, -31, 0, -26);
        g.set_stroke_width(1.0);
        g.draw_line(-8, -32, 8, -32);
        g.draw_line(-5, -35, 5, -35);
        g.draw_line(-2, -38, 2, -38);
    }
    if let Some((_, c_out)) = colors {
        g.set_color(c_out);
    }
    g.set_stroke_width(3.0);
    g.draw_line(0, -4, 0, 0);
    g.set_color(base_color);
    g.set_stroke_width(2.0);
    // AppPreferences.GATE_SHAPE is "shaped": the zig-zag resistor.
    g.draw_polyline(
        &[0, -5, 5, -5, 5, -5, 0],
        &[-25, -23, -19, -15, -11, -7, -5],
    );
    g.restore();
}

pub fn paint_pull_ghost(g: &mut dyn Graphics, info: &PaintInfo, a: &PullAttributes) {
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    paint_pull_base(g, a, None);
    g.restore();
}

pub fn paint_pull(g: &mut dyn Graphics, info: &PaintInfo, a: &PullAttributes) {
    let actual = info.port_values.first().copied().unwrap_or(Value::NIL);
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    paint_pull_base(g, a, Some((a.pull.color(), actual.color())));
    g.restore();
    gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
}

// ---- Tunnel ----

pub const TUNNEL_NAME: &str = "Tunnel";

/// `TunnelAttributes` (the offset bounds cache is not modelled: see `tunnel_offset_bounds`).
#[derive(Clone, Debug, PartialEq)]
pub struct TunnelAttributes {
    pub facing: Direction,
    pub width: crate::data::BitWidth,
    pub label: String,
    /// Raw `labelfont` attribute text (kept for saving only).
    pub label_font: Option<String>,
}

impl Default for TunnelAttributes {
    fn default() -> Self {
        TunnelAttributes {
            facing: Direction::West,
            width: crate::data::BitWidth::ONE,
            label: String::new(),
            label_font: None,
        }
    }
}

const TUNNEL_MARGIN: i32 = 3;
const TUNNEL_ARROW_MARGIN: i32 = 5;
const TUNNEL_ARROW_DEPTH: i32 = 4;
const TUNNEL_ARROW_MIN_WIDTH: i32 = 16;
const TUNNEL_ARROW_MAX_WIDTH: i32 = 20;

/// `TunnelAttributes.configureLabel`: (x, y, halign, valign) relative to the tunnel.
pub fn tunnel_label_params(facing: Direction) -> (i32, i32, i32, i32) {
    use crate::gfx::{H_CENTER, H_LEFT, H_RIGHT, V_BOTTOM, V_CENTER_OVERALL, V_TOP};
    let margin = TUNNEL_ARROW_MARGIN;
    match facing {
        Direction::North => (0, margin, H_CENTER, V_TOP),
        Direction::South => (0, -margin, H_CENTER, V_BOTTOM),
        Direction::East => (-margin, 0, H_RIGHT, V_CENTER_OVERALL),
        Direction::West => (margin, 0, H_LEFT, V_CENTER_OVERALL),
    }
}

/// `Tunnel.computeBounds` (without drawing).
fn tunnel_compute_bounds(a: &TunnelAttributes, text_width: i32, text_height: i32) -> Bounds {
    use crate::gfx::{H_LEFT, H_RIGHT, V_BOTTOM, V_TOP};
    let (x, y, halign, valign) = tunnel_label_params(a.facing);
    let min_dim = TUNNEL_ARROW_MIN_WIDTH - 2 * TUNNEL_MARGIN;
    let bw = min_dim.max(text_width);
    let bh = min_dim.max(text_height);
    let bx = match halign {
        h if h == H_LEFT => x,
        h if h == H_RIGHT => x - bw,
        _ => x - (bw / 2),
    };
    let by = match valign {
        v if v == V_TOP => y,
        v if v == V_BOTTOM => y - bh,
        _ => y - (bh / 2),
    };
    Bounds::create(bx, by, bw, bh)
        .expand(TUNNEL_MARGIN)
        .add_point(0, 0)
}

/// `Tunnel.getOffsetBounds`: the estimate used before the first paint (font size 16, so
/// `wd = ht * label.length() / 2`). Interim: Java replaces it with the font-metrics bounds
/// computed by the first `paintGhost` (`attrs.setOffsetBounds`), which is not modelled.
pub fn tunnel_offset_bounds(a: &TunnelAttributes) -> Bounds {
    let ht = 16;
    let wd = ht * (a.label.encode_utf16().count() as i32) / 2;
    tunnel_compute_bounds(a, wd, ht)
}

/// `Tunnel.paintGhost` (+ `paintInstance` for the ports).
pub fn paint_tunnel(g: &mut dyn Graphics, info: &PaintInfo, a: &TunnelAttributes) {
    use crate::gfx::{Font, V_CENTER_OVERALL};
    let (x, y) = (info.loc.x(), info.loc.y());
    g.save();
    g.translate(f64::from(x), f64::from(y));
    g.set_color(info.component_color);
    g.set_font(Font::LABEL);
    let tw = g.string_width(&a.label);
    let th = g.font_height();
    let bds = tunnel_compute_bounds(a, tw, th);
    // computeBounds draws the label text
    {
        let (lx, ly, ha, va) = tunnel_label_params(a.facing);
        let min_dim = TUNNEL_ARROW_MIN_WIDTH - 2 * TUNNEL_MARGIN;
        let bw = min_dim.max(tw);
        let bh = min_dim.max(th);
        let bx = match ha {
            h if h == crate::gfx::H_LEFT => lx,
            h if h == crate::gfx::H_RIGHT => lx - bw,
            _ => lx - (bw / 2),
        };
        let by = match va {
            v if v == crate::gfx::V_TOP => ly,
            v if v == crate::gfx::V_BOTTOM => ly - bh,
            _ => ly - (bh / 2),
        };
        g.draw_text(
            &a.label,
            bx + bw / 2,
            by + bh / 2,
            crate::gfx::H_CENTER,
            V_CENTER_OVERALL,
        );
    }
    let (x0, y0) = (bds.x(), bds.y());
    let (x1, y1) = (x0 + bds.width(), y0 + bds.height());
    let mw = TUNNEL_ARROW_MAX_WIDTH / 2;
    let (xp, yp): (Vec<i32>, Vec<i32>) = match a.facing {
        Direction::North => {
            let yb = y0 + TUNNEL_ARROW_DEPTH;
            if x1 - x0 <= TUNNEL_ARROW_MAX_WIDTH {
                (vec![x0, 0, x1, x1, x0], vec![yb, y0, yb, y1, y1])
            } else {
                (
                    vec![x0, -mw, 0, mw, x1, x1, x0],
                    vec![yb, yb, y0, yb, yb, y1, y1],
                )
            }
        }
        Direction::South => {
            let yb = y1 - TUNNEL_ARROW_DEPTH;
            if x1 - x0 <= TUNNEL_ARROW_MAX_WIDTH {
                (vec![x0, x1, x1, 0, x0], vec![y0, y0, yb, y1, yb])
            } else {
                (
                    vec![x0, x1, x1, mw, 0, -mw, x0],
                    vec![y0, y0, yb, yb, y1, yb, yb],
                )
            }
        }
        Direction::East => {
            let xb = x1 - TUNNEL_ARROW_DEPTH;
            if y1 - y0 <= TUNNEL_ARROW_MAX_WIDTH {
                (vec![x0, xb, x1, xb, x0], vec![y0, y0, 0, y1, y1])
            } else {
                (
                    vec![x0, xb, xb, x1, xb, xb, x0],
                    vec![y0, y0, -mw, 0, mw, y1, y1],
                )
            }
        }
        Direction::West => {
            let xb = x0 + TUNNEL_ARROW_DEPTH;
            if y1 - y0 <= TUNNEL_ARROW_MAX_WIDTH {
                (vec![xb, x1, x1, xb, x0], vec![y0, y0, y1, y1, 0])
            } else {
                (
                    vec![xb, x1, x1, xb, xb, x0, xb],
                    vec![y0, y0, y1, y1, mw, 0, -mw],
                )
            }
        }
    };
    g.set_stroke_width(2.0);
    g.draw_polygon(&xp, &yp);
    g.restore();
    if !info.ghost {
        gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
    }
}

// ---- RadixOption ----

/// `circuit.RadixOption`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radix {
    R2,
    R8,
    R10Signed,
    R10Unsigned,
    R16,
    Float,
}

impl Radix {
    pub const ALL: [Radix; 6] = [
        Radix::R2,
        Radix::R8,
        Radix::R10Signed,
        Radix::R10Unsigned,
        Radix::R16,
        Radix::Float,
    ];

    pub fn save_name(self) -> &'static str {
        match self {
            Radix::R2 => "2",
            Radix::R8 => "8",
            Radix::R10Signed => "10signed",
            Radix::R10Unsigned => "10unsigned",
            Radix::R16 => "16",
            Radix::Float => "float",
        }
    }

    pub fn display_key(self) -> &'static str {
        match self {
            Radix::R2 => "radix2",
            Radix::R8 => "radix8",
            Radix::R10Signed => "radix10Signed",
            Radix::R10Unsigned => "radix10Unsigned",
            Radix::R16 => "radix16",
            Radix::Float => "radixFloat",
        }
    }

    /// `RadixOption.decode`: unknown names give binary.
    pub fn decode(s: &str) -> Radix {
        Radix::ALL
            .into_iter()
            .find(|r| r.save_name() == s)
            .unwrap_or(Radix::R2)
    }

    pub fn index_char(self) -> &'static str {
        match self {
            Radix::R2 => "b",
            Radix::R8 => "o",
            Radix::R10Signed => "s",
            Radix::R10Unsigned => "u",
            Radix::R16 => "h",
            Radix::Float => "f",
        }
    }

    /// `RadixOption.getMaxLength(BitWidth)`
    pub fn max_length(self, width: i32) -> i32 {
        match self {
            Radix::R2 => {
                if width <= 1 {
                    1
                } else {
                    width + (width - 1) / 4
                }
            }
            Radix::R8 => 1.max((width + 2) / 3),
            Radix::R16 => 1.max((width + 3) / 4),
            Radix::Float => {
                if width == 64 {
                    24
                } else {
                    12
                }
            }
            Radix::R10Signed => match width {
                0 => 1,
                1..=4 => 2,
                5..=7 => 3,
                8..=10 => 4,
                11..=14 => 5,
                15..=17 => 6,
                18..=20 => 7,
                21..=24 => 8,
                25..=27 => 9,
                28..=30 => 10,
                31..=34 => 11,
                35..=37 => 12,
                38..=40 => 13,
                41..=44 => 14,
                45..=47 => 15,
                48..=50 => 16,
                51..=54 => 17,
                55..=57 => 18,
                58..=60 => 19,
                61..=64 => 20,
                _ => panic!("unexpected bit width: {width}"),
            },
            Radix::R10Unsigned => match width {
                0..=3 => 1,
                4..=6 => 2,
                7..=9 => 3,
                10..=13 => 4,
                14..=16 => 5,
                17..=19 => 6,
                20..=23 => 7,
                24..=26 => 8,
                27..=29 => 9,
                30..=33 => 10,
                34..=36 => 11,
                37..=39 => 12,
                40..=43 => 13,
                44..=46 => 14,
                47..=49 => 15,
                50..=53 => 16,
                54..=56 => 17,
                57..=59 => 18,
                60..=63 => 19,
                64 => 20,
                _ => panic!("unexpected bit width: {width}"),
            },
        }
    }

    pub fn to_text(self, v: Value) -> String {
        match self {
            Radix::R2 => v.to_display_string_radix(2),
            Radix::R8 => v.to_display_string_radix(8),
            Radix::R16 => v.to_display_string_radix(16),
            Radix::R10Signed => v.to_decimal_string(true),
            Radix::R10Unsigned => v.to_decimal_string(false),
            Radix::Float => v.to_string_from_float_value(),
        }
    }
}

/// `Pin.DIGIT_WIDTH`
pub const DIGIT_WIDTH: i32 = 8;

/// `Probe.getOffsetBounds(dir, width, radix, newLayout, isPin)`
pub fn probe_offset_bounds_radix(
    dir: Direction,
    width: i32,
    radix: Radix,
    new_layout: bool,
    is_pin: bool,
) -> Bounds {
    if radix == Radix::R2 {
        return probe_offset_bounds(dir, width, new_layout, is_pin);
    }
    let len = radix.max_length(width);
    let mut bwidth = if len < 2 { 20 } else { len * DIGIT_WIDTH };
    let mut bheight = 20;
    if new_layout {
        bwidth += if len == 1 { 20 } else { 25 };
    }
    bwidth = ((bwidth + 9) / 10) * 10;
    let (x, y);
    match dir {
        Direction::East => {
            x = -bwidth;
            y = -(bheight / 2);
        }
        Direction::West => {
            x = 0;
            y = -(bheight / 2);
        }
        Direction::South | Direction::North => {
            if new_layout && is_pin {
                std::mem::swap(&mut bwidth, &mut bheight);
            }
            x = -(bwidth / 2);
            y = if dir == Direction::South { -bheight } else { 0 };
        }
    }
    Bounds::create(x, y, bwidth, bheight)
}

// ---- Probe ----

pub const PROBE_NAME: &str = "Probe";

/// `ProbeAttributes`. `width` is mutated by `Probe.propagate` (the width of the last value seen),
/// like the Java attribute set that the component shares between all circuit states.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeAttributes {
    pub facing: Direction,
    pub label: String,
    pub label_loc: Direction,
    pub label_font: Option<String>,
    pub radix: Radix,
    pub width: std::cell::Cell<i32>,
    /// `APPEAR_EVOLUTION_NEW` (toolbox default) vs classic (a file without the attribute).
    pub new_appearance: bool,
}

impl Default for ProbeAttributes {
    fn default() -> Self {
        ProbeAttributes {
            facing: Direction::East,
            label: String::new(),
            label_loc: Direction::West,
            label_font: None,
            radix: Radix::R2,
            width: std::cell::Cell::new(1),
            new_appearance: true,
        }
    }
}

pub fn probe_offset_bounds_of(a: &ProbeAttributes) -> Bounds {
    probe_offset_bounds_radix(a.facing, a.width.get(), a.radix, a.new_appearance, false)
}

/// `Probe.paintOldStyleValue` for a bare radix (used by `Pin`).
pub fn paint_old_style_radix(g: &mut dyn Graphics, bds: Bounds, radix: Radix, value: Value) {
    let a = ProbeAttributes {
        radix,
        ..ProbeAttributes::default()
    };
    paint_old_style_value(g, bds, &a, value);
}

/// `Probe.paintOldStyleValue`
fn paint_old_style_value(g: &mut dyn Graphics, bds: Bounds, a: &ProbeAttributes, value: Value) {
    if a.radix == Radix::R2 {
        let (x, y) = (bds.x(), bds.y());
        let wid = value.width();
        if wid == 0 {
            let (x, y) = (x + bds.width() / 2, y + bds.height() / 2);
            g.set_stroke_width(2.0);
            g.draw_line(x - 4, y, x + 4, y);
            return;
        }
        let mut x0 = bds.x() + bds.width() - 5;
        let comp_width = wid * 10;
        if comp_width < bds.width() - 3 {
            x0 = bds.x() + (bds.width() + comp_width) / 2 - 5;
        }
        let mut cx = x0;
        let mut cy = bds.y() + bds.height() - 10;
        let mut cur = 0;
        for k in 0..wid {
            g.draw_centered_text(&value.get(k).to_display_string(), cx, cy);
            cur += 1;
            if cur == 8 {
                cur = 0;
                cx = x0;
                cy -= 14;
            } else {
                cx -= 10;
            }
        }
        let _ = y;
    } else {
        let text = a.radix.to_text(value);
        g.draw_centered_text(
            &text,
            bds.x() + bds.width() / 2,
            bds.y() + bds.height() / 2 - 2,
        );
    }
}

/// `Probe.paintValue(painter, value)` with the new-appearance branch.
fn paint_value(g: &mut dyn Graphics, bds: Bounds, a: &ProbeAttributes, value: Value) {
    if !a.new_appearance {
        paint_old_style_value(g, bds, a, value);
        return;
    }
    g.set_font(crate::gfx::Font::MONOSPACED_12);
    let radix = a.radix;
    let mut label_value_x_offset = 15;
    if radix != Radix::R2 {
        label_value_x_offset += 3;
    }
    g.set_color(Color::BLUE);
    g.scale(0.7, 0.7);
    g.draw_string(
        radix.index_char(),
        ((bds.x() + bds.width() - label_value_x_offset) as f64 / 0.7) as i32,
        ((bds.y() + bds.height() - 2) as f64 / 0.7) as i32,
    );
    g.scale(1.0 / 0.7, 1.0 / 0.7);
    g.set_color(Color::BLACK);
    if radix == Radix::R2 {
        let (x, y) = (bds.x(), bds.y());
        let wid = value.width();
        if wid == 0 {
            let (x, y) = (x + bds.width() / 2, y + bds.height() / 2);
            g.set_stroke_width(2.0);
            g.draw_line(x - 4, y, x + 4, y);
            return;
        }
        let yoffset = 12;
        let x0 = bds.x() + bds.width() - 20;
        let mut cx = x0;
        let mut cy = bds.y() + bds.height() - yoffset;
        let mut cur = 0;
        for k in 0..wid {
            g.draw_centered_text(&value.get(k).to_display_string(), cx, cy);
            cur += 1;
            if cur == 8 {
                cur = 0;
                cx = x0;
                cy -= 20;
            } else {
                cx -= 10;
            }
        }
        let _ = y;
    } else {
        let text = radix.to_text(value);
        let mut cx = bds.x() + bds.width() - label_value_x_offset - 2;
        let chars: Vec<char> = text.chars().collect();
        for k in (0..chars.len()).rev() {
            g.draw_text(
                &chars[k].to_string(),
                cx,
                bds.y() + bds.height() / 2 - 1,
                crate::gfx::H_RIGHT,
                crate::gfx::H_CENTER,
            );
            cx -= DIGIT_WIDTH;
        }
    }
}

pub fn paint_probe_ghost(g: &mut dyn Graphics, info: &PaintInfo, a: &ProbeAttributes) {
    let b = probe_offset_bounds_of(a).translate(info.loc.x(), info.loc.y());
    // paintGhost uses `painter.getOffsetBounds()` (not translated; the graphics is translated)
    g.set_stroke_width(1.0);
    g.draw_oval(b.x() + 1, b.y() + 1, b.width() - 1, b.height() - 1);
}

pub fn paint_probe(g: &mut dyn Graphics, info: &PaintInfo, a: &ProbeAttributes, value: Value) {
    let bds = probe_offset_bounds_of(a).translate(info.loc.x(), info.loc.y());
    let (x, y) = (bds.x(), bds.y());
    let back = Color::from_rgb(0xFFF099);
    g.set_stroke_width(1.0);
    if value.width() <= 1 {
        g.set_color(back);
        g.fill_oval(x + 1, y + 1, bds.width() - 2, bds.height() - 2);
        g.set_color(Color::from_rgb(0xC0C0C0));
        g.draw_oval(x + 1, y + 1, bds.width() - 2, bds.height() - 2);
    } else {
        g.set_color(back);
        g.fill_round_rect(x + 1, y + 1, bds.width() - 2, bds.height() - 2, 20, 20);
        g.set_color(Color::from_rgb(0xC0C0C0));
        g.draw_round_rect(x + 1, y + 1, bds.width() - 2, bds.height() - 2, 20, 20);
    }
    g.set_color(Color::from_rgb(0x404040));
    if !info.show_state {
        if value.width() > 0 {
            g.draw_centered_text(
                &format!("x{}", value.width()),
                bds.x() + bds.width() / 2,
                bds.y() + bds.height() / 2,
            );
        }
    } else {
        paint_value(g, bds, a, value);
    }
    gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
}
