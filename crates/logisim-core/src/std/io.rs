//! Port of `std.io`: LED, Button, DIP Switch. (The poker is the UI's job: see
//! `Simulation::set_button` / `toggle_dip`.)
//!
//! NOTE: Keyboard, TTY, 7-segment, hex digit, LED bar, RGB LED, dot matrix, joystick ... are not
//! ported yet.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Font, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BOTTOM, V_CENTER, V_TOP};
use crate::std::gates::PaintInfo;
use crate::std::register::LabelLoc;

pub const LED_NAME: &str = "LED";
pub const BUTTON_NAME: &str = "Button";
pub const DIP_NAME: &str = "DipSwitch";

const AVOID_TOP: i32 = 1;
const AVOID_RIGHT: i32 = 2;
const AVOID_BOTTOM: i32 = 4;
const AVOID_LEFT: i32 = 8;
const AVOID_CENTER: i32 = 16;

/// `Instance.computeLabelTextField(avoid, labelLoc)`: (x, y, halign, valign) in absolute
/// coordinates for a component with the given bounds and facing.
pub fn compute_label_field(
    avoid: i32,
    label_loc: LabelLoc,
    facing: Direction,
    bds: Bounds,
) -> (i32, i32, i32, i32) {
    let mut avoid = avoid;
    if avoid != 0 {
        avoid = match facing {
            Direction::North => (avoid & 0x10) | ((avoid << 1) & 0xf) | ((avoid & 0xf) >> 3),
            Direction::East => (avoid & 0x10) | ((avoid << 2) & 0xf) | ((avoid & 0xf) >> 2),
            Direction::South => (avoid & 0x10) | ((avoid << 3) & 0xf) | ((avoid & 0xf) >> 1),
            Direction::West => avoid,
        };
    }
    let mut x = bds.x() + bds.width() / 2;
    let mut y = bds.y() + bds.height() / 2;
    let mut h = H_CENTER;
    let mut v = V_CENTER;
    match label_loc {
        LabelLoc::Center => {
            let offset = if avoid & AVOID_CENTER != 0 { 3 } else { 0 };
            x = bds.x() + (bds.width() - offset) / 2;
            y = bds.y() + (bds.height() - offset) / 2;
        }
        LabelLoc::Dir(Direction::North) => {
            y = bds.y() - 2;
            v = V_BOTTOM;
            if avoid & AVOID_TOP != 0 {
                x += 2;
                h = H_LEFT;
            }
        }
        LabelLoc::Dir(Direction::South) => {
            y = bds.y() + bds.height() + 2;
            v = V_TOP;
            if avoid & AVOID_BOTTOM != 0 {
                x += 2;
                h = H_LEFT;
            }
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
    (x, y, h, v)
}

/// `Attributes.forColor` standard string.
pub fn color_to_string(c: Color) -> String {
    let hex = |v: u8| format!("{v:02x}");
    let ret = format!("#{}{}{}", hex(c.r()), hex(c.g()), hex(c.b()));
    if c.a() == 255 {
        ret
    } else {
        format!("{ret}{}", hex(c.a()))
    }
}

/// `Attributes.forColor` parse (`#rrggbbaa` or `Color.decode`).
pub fn color_from_string(s: &str) -> Option<Color> {
    if s.len() == 9 {
        let r = u32::from_str_radix(&s[1..3], 16).ok()?;
        let g = u32::from_str_radix(&s[3..5], 16).ok()?;
        let b = u32::from_str_radix(&s[5..7], 16).ok()?;
        let a = u32::from_str_radix(&s[7..9], 16).ok()?;
        return Some(Color::from_argb((a << 24) | (r << 16) | (g << 8) | b));
    }
    let v = if let Some(h) = s.strip_prefix('#') {
        u32::from_str_radix(h, 16).ok()?
    } else if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u32::from_str_radix(h, 16).ok()?
    } else {
        s.parse::<u32>().ok()?
    };
    Some(Color::from_rgb(v))
}

/// `Color.darker()`
fn darker(c: Color) -> Color {
    let f = |v: u8| ((f64::from(v) * 0.7) as i32).max(0) as u32;
    Color::from_argb((u32::from(c.a()) << 24) | (f(c.r()) << 16) | (f(c.g()) << 8) | f(c.b()))
}

/// Draws the ports as dots (`painter.drawPorts()`).
fn draw_ports(g: &mut dyn Graphics, info: &PaintInfo, offsets: &[Location]) {
    crate::std::gates::draw_ports(g, info, offsets);
}

// ---- LED ----

#[derive(Clone, Debug, PartialEq)]
pub struct LedAttributes {
    pub facing: Direction,
    pub on_color: Color,
    pub off_color: Color,
    pub active_high: bool,
    pub label: String,
    pub label_loc: LabelLoc,
    pub label_font: Option<String>,
    pub label_color: Option<String>,
    pub label_visible: bool,
}

impl Default for LedAttributes {
    fn default() -> Self {
        LedAttributes {
            facing: Direction::West,
            on_color: Color::from_rgb(0xF00000),
            off_color: Color::from_rgb(0x404040),
            active_high: true,
            label: String::new(),
            label_loc: LabelLoc::Dir(Direction::East),
            label_font: None,
            label_color: None,
            label_visible: true,
        }
    }
}

pub fn led_offset_bounds(a: &LedAttributes) -> Bounds {
    Bounds::create(0, -10, 20, 20).rotate(Direction::West, a.facing, 0, 0)
}

pub fn led_label_field(a: &LedAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() || !a.label_visible {
        return None;
    }
    let bds = led_offset_bounds(a).translate(loc.x(), loc.y());
    let (x, y, h, v) = compute_label_field(AVOID_LEFT, a.label_loc, a.facing, bds);
    Some((a.label.clone(), x, y, h, v))
}

pub fn paint_led(g: &mut dyn Graphics, info: &PaintInfo, a: &LedAttributes, value: Option<Value>) {
    let loc = info.loc;
    let b = led_offset_bounds(a).translate(loc.x(), loc.y());
    if info.ghost {
        g.set_stroke_width(2.0);
        g.draw_oval(b.x() + 1, b.y() + 1, b.width() - 2, b.height() - 2);
        return;
    }
    let val = value.unwrap_or(Value::FALSE);
    let bds = b.expand(-1);
    if info.show_state {
        let desired = if a.active_high {
            Value::TRUE
        } else {
            Value::FALSE
        };
        g.set_color(if val == desired {
            a.on_color
        } else {
            a.off_color
        });
        g.fill_oval(bds.x(), bds.y(), bds.width(), bds.height());
    }
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_oval(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    draw_ports(g, info, &[Location::create(0, 0, true)]);
}

// ---- Button ----

#[derive(Clone, Debug, PartialEq)]
pub struct ButtonAttributes {
    pub facing: Direction,
    pub color: Color,
    /// `ATTR_PRESS == BUTTON_PRESS_PASSIVE`
    pub passive: bool,
    pub label: String,
    pub label_loc: LabelLoc,
    pub label_font: Option<String>,
    pub label_color: Option<String>,
    pub label_visible: bool,
}

impl Default for ButtonAttributes {
    fn default() -> Self {
        ButtonAttributes {
            facing: Direction::East,
            color: Color::from_rgb(0xFFFFFF),
            passive: false,
            label: String::new(),
            label_loc: LabelLoc::Dir(Direction::West),
            label_font: None,
            label_color: None,
            label_visible: true,
        }
    }
}

pub fn button_offset_bounds(a: &ButtonAttributes) -> Bounds {
    Bounds::create(-20, -10, 20, 20).rotate(Direction::East, a.facing, 0, 0)
}

/// `Button.propagate`'s default state: released.
pub fn button_default(a: &ButtonAttributes) -> Value {
    if a.passive {
        Value::TRUE
    } else {
        Value::FALSE
    }
}

pub fn button_label_field(
    a: &ButtonAttributes,
    loc: Location,
) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() || !a.label_visible {
        return None;
    }
    let bds = button_offset_bounds(a).translate(loc.x(), loc.y());
    let (x, y, h, v) = compute_label_field(AVOID_CENTER | AVOID_LEFT, a.label_loc, a.facing, bds);
    Some((a.label.clone(), x, y, h, v))
}

const DEPTH: i32 = 3;

pub fn paint_button(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &ButtonAttributes,
    value: Option<Value>,
) {
    let default_state = button_default(a);
    let bds = button_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let (mut x, mut y) = (bds.x(), bds.y());
    let (w, h) = (bds.width(), bds.height());
    let base = info.component_color;
    let val = if info.show_state {
        value.unwrap_or(default_state)
    } else {
        default_state
    };
    let color = a.color;
    if val != default_state {
        x += DEPTH;
        y += DEPTH;
        if a.facing == Direction::North || a.facing == Direction::West {
            let (px, py) = (info.loc.x(), info.loc.y());
            g.set_stroke_width(3.0); // Wire.WIDTH
            g.set_color(Value::TRUE.color());
            if a.facing == Direction::North {
                g.draw_line(px, py, px, py + 10);
            } else {
                g.draw_line(px, py, px + 10, py);
            }
            g.set_stroke_width(1.0);
        }
        g.set_color(color);
        g.fill_rect(x, y, w - DEPTH, h - DEPTH);
        g.set_color(base);
        g.draw_rect(x, y, w - DEPTH, h - DEPTH);
    } else {
        let xp = [x, x + w - DEPTH, x + w, x + w, x + DEPTH, x];
        let yp = [y, y, y + DEPTH, y + h, y + h, y + h - DEPTH];
        g.set_color(darker(color));
        g.fill_polygon(&xp, &yp);
        g.set_color(color);
        g.fill_rect(x, y, w - DEPTH, h - DEPTH);
        g.set_color(base);
        g.draw_polygon(&xp, &yp);
        // the two "polygons" (really polylines) that give butt-like caps
        let far_x = x + w - DEPTH;
        let far_y = y + h - DEPTH;
        g.draw_polygon(&[far_x, far_x, x, far_x], &[y, far_y, far_y, far_y]);
        g.draw_polygon(&[far_x, x + w], &[far_y, y + h]);
    }
    draw_ports(g, info, &[Location::create(0, 0, true)]);
}

// ---- DIP switch ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DipReset {
    Open,
    Closed,
    Last,
}

impl DipReset {
    pub fn name(self) -> &'static str {
        match self {
            DipReset::Open => "open",
            DipReset::Closed => "closed",
            DipReset::Last => "last",
        }
    }
    pub fn parse(s: &str) -> Option<DipReset> {
        Some(match s {
            "open" => DipReset::Open,
            "closed" => DipReset::Closed,
            "last" => DipReset::Last,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DipAttributes {
    pub facing: Direction,
    pub label: String,
    pub label_loc: LabelLoc,
    pub label_font: Option<String>,
    pub label_color: Option<String>,
    pub label_visible: bool,
    pub size: BitWidth,
    pub reset: DipReset,
    pub positions: i32,
}

impl Default for DipAttributes {
    fn default() -> Self {
        DipAttributes {
            facing: Direction::North,
            label: String::new(),
            label_loc: LabelLoc::Dir(Direction::East),
            label_font: None,
            label_color: None,
            label_visible: true,
            size: BitWidth::create(8),
            reset: DipReset::Open,
            positions: 0,
        }
    }
}

/// `DipSwitch.mask(n)`
pub fn dip_mask(n: i32) -> i32 {
    if n >= 32 {
        -1
    } else {
        (1i32 << n) - 1
    }
}

/// `DipSwitch.initialValue`
pub fn dip_initial(a: &DipAttributes) -> i32 {
    let n = a.size.width();
    match a.reset {
        DipReset::Closed => dip_mask(n),
        DipReset::Last => a.positions & dip_mask(n),
        DipReset::Open => 0,
    }
}

pub fn dip_offset_bounds(a: &DipAttributes) -> Bounds {
    let n = a.size.width();
    Bounds::create(0, 0, (n + 1) * 10, 40).rotate(Direction::North, a.facing, 0, 0)
}

/// `DipSwitch.updatePorts`
pub fn dip_ports(a: &DipAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let n = a.size.width();
    let (mut cx, mut cy, mut dx, mut dy) = (0, 0, 0, 0);
    match a.facing {
        Direction::West => dy = -10,
        Direction::East => dy = 10,
        Direction::South => {
            cx = -10 * (n + 1);
            dx = 10;
        }
        Direction::North => dx = 10,
    }
    let _ = &mut cy;
    (0..n)
        .map(|i| {
            (
                Location::create(cx + (i + 1) * dx, cy + (i + 1) * dy, true),
                PortType::Output,
                BitWidth::ONE,
            )
        })
        .collect()
}

pub fn dip_label_field(a: &DipAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() || !a.label_visible {
        return None;
    }
    let bds = dip_offset_bounds(a).translate(loc.x(), loc.y());
    let (x, y, h, v) = compute_label_field(AVOID_LEFT, a.label_loc, a.facing, bds);
    Some((a.label.clone(), x, y, h, v))
}

pub fn paint_dip(g: &mut dyn Graphics, info: &PaintInfo, a: &DipAttributes, state: Option<i32>) {
    let segment_width = 10;
    let n = a.size.width();
    let value = state.unwrap_or_else(|| dip_initial(a)) & dip_mask(n);
    let set = |i: i32| i < n && (value & (1i32.wrapping_shl(i as u32))) != 0;
    let loc = info.loc;
    let (mut x, mut y) = (loc.x(), loc.y());
    if a.facing == Direction::South {
        x -= segment_width * (n + 1);
        y -= 40;
    }
    g.save();
    g.translate(f64::from(x), f64::from(y));
    if a.facing != Direction::North && a.facing != Direction::South {
        g.rotate(-a.facing.right().to_radians());
    }
    // switch background
    g.set_color(Color::from_rgb(0x404040));
    g.fill_rect(1, 1, (n + 1) * segment_width - 2, 40 - 2);
    let draw_font = Font {
        family: "SansSerif",
        bold: false,
        size: 12,
    };
    g.set_font(draw_font);
    if n > 9 {
        g.set_font(Font {
            size: (f64::from(draw_font.size) * 0.6) as i32,
            ..draw_font
        });
    }
    for i in 0..n {
        g.set_color(if set(i) {
            Value::TRUE.color()
        } else {
            Color::WHITE
        });
        g.fill_rect(7 + (i * segment_width), 16, 6, 20);
        g.set_color(Color::WHITE);
        g.draw_centered_text(&(i + 1).to_string(), 9 + (i * segment_width), 8);
    }
    for i in 0..n {
        g.set_color(if set(i) {
            Color::from_rgb(0x404040)
        } else {
            Color::from_rgb(0x808080)
        });
        let ypos = if set(i) { 17 } else { 26 };
        g.fill_rect(8 + (i * segment_width), ypos, 4, 9);
    }
    g.restore();
    let offs: Vec<Location> = dip_ports(a).into_iter().map(|p| p.0).collect();
    draw_ports(g, info, &offs);
}

// ---- 7-segment display / hex digit display ----

pub const SEVEN_SEG_NAME: &str = "7-Segment Display";
pub const HEX_DIGIT_NAME: &str = "Hex Digit Display";

/// `SevenSegment.SEGMENTS`
const SEGMENTS: [(i32, i32, i32, i32); 7] = [
    (3, 8, 19, 4),
    (23, 10, 4, 19),
    (23, 30, 4, 19),
    (3, 47, 19, 4),
    (-2, 30, 4, 19),
    (-2, 10, 4, 19),
    (3, 28, 19, 4),
];

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentAttributes {
    pub on_color: Color,
    pub off_color: Color,
    /// `IoLibrary.ATTR_BACKGROUND`
    pub background: Color,
    /// `IoLibrary.ATTR_ACTIVE` (7-segment only)
    pub active_high: bool,
    pub dp: bool,
    /// `SevenSegment.ATTR_INPUT == INPUT_BUS` (7-segment only)
    pub bus_input: bool,
    /// `SevenSegment.ATTR_BUS_SIDE`
    pub bus_side: Direction,
    pub label: String,
    pub label_loc: LabelLoc,
    pub label_font: Option<String>,
    pub label_visible: bool,
}

impl Default for SegmentAttributes {
    fn default() -> Self {
        SegmentAttributes {
            on_color: Color::from_rgb(0xF00000),
            off_color: Color::from_rgb(0xDCDCDC),
            background: Color::from_argb(0x00FF_FFFF),
            active_high: true,
            dp: true,
            bus_input: false,
            bus_side: Direction::West,
            label: String::new(),
            label_loc: LabelLoc::Dir(Direction::East),
            label_font: None,
            label_visible: false,
        }
    }
}

pub fn seg_offset_bounds(hex: bool) -> Bounds {
    if hex {
        Bounds::create(-15, -60, 40, 60)
    } else {
        Bounds::create(-5, 0, 40, 60)
    }
}

/// `SevenSegment.segmentCount`
fn seg_count(a: &SegmentAttributes) -> i32 {
    if a.dp {
        8
    } else {
        7
    }
}

pub fn seg_ports(hex: bool, a: &SegmentAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let one = BitWidth::ONE;
    if hex {
        let mut v = vec![(l(0, 0), PortType::Input, BitWidth::create(4))];
        if a.dp {
            v.push((l(20, 0), PortType::Input, one));
        }
        return v;
    }
    if a.bus_input {
        // `busPortPosition`
        let grid = 10;
        let (offs_x, offs_y, w, h) = (-5, 0, 40, 60);
        let middle = f64::from(offs_x) + f64::from(w) / 2.0;
        let hx = ((middle / f64::from(grid * 2)).ceil() * f64::from(grid)) as i32;
        let outside = |edge: i32, outward: i32| {
            let cells = f64::from(edge) / f64::from(grid);
            let snapped = if outward > 0 {
                cells.ceil()
            } else {
                cells.floor()
            };
            (snapped * f64::from(grid)) as i32
        };
        let y = offs_y + h / 2;
        let (px, py) = match a.bus_side {
            Direction::North => (hx, offs_y),
            Direction::South => (hx, offs_y + h),
            Direction::East => (outside(offs_x + w, 1), y),
            Direction::West => (outside(offs_x, -1), y),
        };
        return vec![(l(px, py), PortType::Input, BitWidth::create(seg_count(a)))];
    }
    let mut v = vec![
        (l(20, 0), PortType::Input, one),
        (l(30, 0), PortType::Input, one),
        (l(20, 60), PortType::Input, one),
        (l(10, 60), PortType::Input, one),
        (l(0, 60), PortType::Input, one),
        (l(10, 0), PortType::Input, one),
        (l(0, 0), PortType::Input, one),
    ];
    if a.dp {
        v.push((l(30, 60), PortType::Input, one));
    }
    v
}

pub fn seg_label_field(
    hex: bool,
    a: &SegmentAttributes,
    loc: Location,
) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() || !a.label_visible {
        return None;
    }
    let bds = seg_offset_bounds(hex).translate(loc.x(), loc.y());
    let mut x = bds.x() + bds.width() / 2;
    let mut y = bds.y() + bds.height() / 2;
    let mut h = H_CENTER;
    let mut v = V_CENTER;
    match a.label_loc {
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
        }
        LabelLoc::Dir(Direction::West) => {
            x = bds.x() - 2;
            h = H_RIGHT;
        }
        LabelLoc::Center => {}
    }
    Some((a.label.clone(), x, y, h, v))
}

/// `HexDigit.getSegs`: one nibble per segment (FEAGDBC).
fn hex_segs(value: i32) -> i32 {
    const SEG_A: i32 = 0x0010000;
    const SEG_D: i32 = 0x0000100;
    const SEG_G: i32 = 0x0001000;
    match value {
        0 => 0x1110111,
        1 => 0x0000011,
        2 => 0x0111110,
        3 => 0x0011111,
        4 => 0x1001011,
        5 => 0x1011101,
        6 => 0x1111101,
        7 => 0x0010011,
        8 => 0x1111111,
        9 => 0x1011011,
        10 => 0x1111011,
        11 => 0x1101101,
        12 => 0x1110100,
        13 => 0x0101111,
        14 => 0x1111100,
        15 => 0x1111000,
        -1 => 0, // NO_DATA_DISPLAY == BLANK
        _ => SEG_A | SEG_D | SEG_G,
    }
}

/// `HexDigit.propagate`: the segment summary (bit0 A, bit1 B, bit2 C, bit3 D, bit4 E, bit5 F,
/// bit6 G, bit7 DP).
pub fn hex_summary(a: &SegmentAttributes, hex: Value, dp: Option<Value>) -> i32 {
    const SEG_A: i32 = 0x0010000;
    const SEG_B: i32 = 0x0000010;
    const SEG_C: i32 = 0x0000001;
    const SEG_D: i32 = 0x0000100;
    const SEG_E: i32 = 0x0100000;
    const SEG_F: i32 = 0x1000000;
    const SEG_G: i32 = 0x0001000;
    let segs = hex_segs(hex.to_long_value() as i32);
    let mut summary = 0;
    if segs & SEG_C != 0 {
        summary |= 4;
    }
    if segs & SEG_B != 0 {
        summary |= 2;
    }
    if segs & SEG_D != 0 {
        summary |= 8;
    }
    if segs & SEG_G != 0 {
        summary |= 64;
    }
    if segs & SEG_A != 0 {
        summary |= 1;
    }
    if segs & SEG_E != 0 {
        summary |= 16;
    }
    if segs & SEG_F != 0 {
        summary |= 32;
    }
    if a.dp {
        if let Some(d) = dp {
            if d.to_long_value() as i32 == 1 {
                summary |= 128;
            }
        }
    }
    summary
}

/// `SevenSegment.propagate` (`segmentMask(inputBits(state))`).
pub fn seven_seg_summary(a: &SegmentAttributes, rd: &dyn Fn(usize) -> Value) -> i32 {
    let width = seg_count(a);
    let mut summary = 0;
    for i in 0..width {
        let bit = if a.bus_input {
            rd(0).get(i)
        } else {
            rd(i as usize)
        };
        if bit == Value::TRUE {
            summary |= 1 << i;
        }
    }
    summary
}

/// `SevenSegment.drawBase`
pub fn paint_segments(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    hex: bool,
    a: &SegmentAttributes,
    summary: Option<i32>,
) {
    let summ = summary.unwrap_or(0);
    let desired = if hex || a.active_high { 1 } else { 0 };
    let bds = seg_offset_bounds(hex).translate(info.loc.x(), info.loc.y());
    let (x, y) = (bds.x() + 5, bds.y());
    if a.background.a() != 0 {
        g.set_color(a.background);
        g.fill_rect(bds.x(), bds.y(), bds.width(), bds.height());
    }
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    g.set_color(Color::from_rgb(0x999999)); // COMPONENT_SECONDARY_COLOR
    #[allow(clippy::needless_range_loop)] // `i` is also the summary bit index
    for i in 0..=7 {
        if info.show_state {
            g.set_color(if (summ >> i) & 1 == desired {
                a.on_color
            } else {
                a.off_color
            });
        }
        if i < 7 {
            let s = SEGMENTS[i];
            g.fill_rect(x + s.0, y + s.1, s.2, s.3);
        } else if a.dp {
            g.fill_oval(x + 28, y + 48, 5, 5);
        }
    }
    g.set_color(info.component_color);
    let offs: Vec<Location> = seg_ports(hex, a).into_iter().map(|p| p.0).collect();
    draw_ports(g, info, &offs);
}
