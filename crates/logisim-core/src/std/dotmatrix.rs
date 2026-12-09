//! Port of `std.io.DotMatrix` (+ `DotMatrixBase`), `std.io.Joystick` and `std.io.extra.Buzzer`.
//!
//! NOTE: the dynamic `DotMatrixShape`, the FPGA map information (`MAPINFO`), the Joystick poker's
//! painting, and the Buzzer's sound output (a Java `Clip` thread) are not ported: the Buzzer is
//! drawn and takes part in the netlist but makes no sound.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_CENTER, V_BOTTOM};
use crate::std::gates::{draw_ports, PaintInfo};
use crate::std::io::compute_label_field;
use crate::std::register::LabelLoc;

pub const DOT_MATRIX_NAME: &str = "DotMatrix";
pub const JOYSTICK_NAME: &str = "Joystick";
pub const BUZZER_NAME: &str = "Buzzer";
pub const EXTRA_LIB: &str = "#Input/Output-Extra";

// ---------------------------------------------------------------------------------------------
// DotMatrix
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixInput {
    Column,
    Row,
    Select,
}

impl MatrixInput {
    pub const ALL: [MatrixInput; 3] = [MatrixInput::Column, MatrixInput::Row, MatrixInput::Select];
    pub fn name(self) -> &'static str {
        match self {
            MatrixInput::Column => "column",
            MatrixInput::Row => "row",
            MatrixInput::Select => "select",
        }
    }
    pub fn display_key(self) -> &'static str {
        match self {
            MatrixInput::Column => "ioInputColumn",
            MatrixInput::Row => "ioInputRow",
            MatrixInput::Select => "ioInputSelect",
        }
    }
    pub fn parse(s: &str) -> Option<MatrixInput> {
        Self::ALL.into_iter().find(|m| m.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DotShape {
    Circle,
    Square,
    PaddedSquare,
}

impl DotShape {
    pub const ALL: [DotShape; 3] = [DotShape::Circle, DotShape::Square, DotShape::PaddedSquare];
    pub fn name(self) -> &'static str {
        match self {
            DotShape::Circle => "circle",
            DotShape::Square => "square",
            DotShape::PaddedSquare => "clusterSegment",
        }
    }
    pub fn display_key(self) -> &'static str {
        match self {
            DotShape::Circle => "ioShapeCircle",
            DotShape::Square => "ioShapeSquare",
            DotShape::PaddedSquare => "ioShapePaddedSquare",
        }
    }
    pub fn parse(s: &str) -> Option<DotShape> {
        Self::ALL.into_iter().find(|m| m.name() == s)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DotMatrixAttributes {
    pub input: MatrixInput,
    pub cols: BitWidth,
    pub rows: BitWidth,
    /// `StdAttr.SELECT_LOC` is `tr`
    pub select_top_right: bool,
    pub on_color: Color,
    pub off_color: Color,
    pub persist: i32,
    pub shape: DotShape,
    pub label: String,
    pub label_loc: Direction,
    pub label_font: Option<String>,
    pub label_color: Option<String>,
    pub label_visible: bool,
    /// `LedBar` (a `DotMatrixBase` subclass) instead of `DotMatrix`.
    pub bar: bool,
    /// `StdAttr.FACING` (LedBar only; East for the matrix).
    pub facing: Direction,
    /// `LedBar.ATTR_HEIGHT`: cells along Y (`scaleY(attrs)`); 1 for the matrix.
    pub height: i32,
}

impl DotMatrixAttributes {
    /// `new LedBar()`: 8 segments in one row, 3 cells high, padded squares, no border.
    pub fn led_bar() -> Self {
        DotMatrixAttributes {
            cols: BitWidth::create(8),
            rows: BitWidth::create(1),
            shape: DotShape::PaddedSquare,
            bar: true,
            height: 3,
            ..Self::default()
        }
    }
}

impl Default for DotMatrixAttributes {
    /// `new DotMatrix()`: 5 columns, 7 rows.
    fn default() -> Self {
        DotMatrixAttributes {
            input: MatrixInput::Column,
            cols: BitWidth::create(5),
            rows: BitWidth::create(7),
            select_top_right: false,
            on_color: Color::from_rgb(0x00FF00),
            off_color: Color::from_rgb(0x808080),
            persist: 0,
            shape: DotShape::Square,
            label: String::new(),
            label_loc: Direction::North,
            label_font: None,
            label_color: None,
            label_visible: true,
            bar: false,
            facing: Direction::East,
            height: 1,
        }
    }
}

/// `DotMatrixBase.getUnrotatedOffsetBounds` (`scaleX` is 1, `scaleY` the height).
fn unrotated_bounds(a: &DotMatrixAttributes) -> Bounds {
    let (cols, rows) = (a.cols.width(), a.rows.width());
    let sy = a.height;
    match a.input {
        MatrixInput::Column => Bounds::create(-5, -10 * sy * rows, 10 * cols, 10 * sy * rows),
        MatrixInput::Row => Bounds::create(0, -5 * sy, 10 * cols, 10 * sy * rows),
        MatrixInput::Select => {
            if rows == 1 {
                Bounds::create(0, -5 * sy, 10 * cols, 10 * sy * rows)
            } else {
                Bounds::create(0, -5 * sy * rows + 5, 10 * cols, 10 * sy * rows)
            }
        }
    }
}

pub fn matrix_offset_bounds(a: &DotMatrixAttributes) -> Bounds {
    let b = unrotated_bounds(a);
    if a.facing == Direction::East {
        b
    } else {
        b.rotate(Direction::East, a.facing, 0, 0)
    }
}

/// `updatePorts`: (offset, type, width)
pub fn matrix_ports(a: &DotMatrixAttributes) -> Vec<(Location, PortType, BitWidth)> {
    // `portAt`: rotated around the anchor for the non-East facings
    let l = |x, y| {
        let p = Location::create(x, y, false);
        if a.facing == Direction::East {
            p
        } else {
            p.rotate(Direction::East, a.facing, 0, 0)
        }
    };
    let (cols, rows) = (a.cols.width(), a.rows.width());
    let inp = |x, y, w| (l(x, y), PortType::Input, BitWidth::create(w));
    match a.input {
        MatrixInput::Column => (0..cols)
            .map(|i| {
                inp(
                    10 * i,
                    if a.select_top_right {
                        rows * -10 * a.height
                    } else {
                        0
                    },
                    rows,
                )
            })
            .collect(),
        MatrixInput::Row => (0..rows)
            .map(|i| inp(if a.select_top_right { cols * 10 } else { 0 }, 10 * i, cols))
            .collect(),
        MatrixInput::Select => {
            if rows <= 1 {
                vec![inp(0, 0, cols), inp(10 * cols, 0, rows)]
            } else {
                let dx = if a.select_top_right { cols * 10 } else { 0 };
                vec![inp(dx, 0, cols), inp(dx, 10, rows)]
            }
        }
    }
}

pub fn matrix_label_field(
    a: &DotMatrixAttributes,
    loc: Location,
) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() || !a.label_visible {
        return None;
    }
    let bds = matrix_offset_bounds(a).translate(loc.x(), loc.y());
    let (x, y, h, v) = compute_label_field(8, LabelLoc::Dir(a.label_loc), Direction::East, bds);
    Some((a.label.clone(), x, y, h, v))
}

/// `DotMatrixBase.State`
#[inline]
fn code(v: Value) -> u8 {
    if v == Value::FALSE {
        0
    } else if v == Value::TRUE {
        1
    } else if v == Value::UNKNOWN {
        2
    } else {
        3
    }
}

#[inline]
fn decode(c: u8) -> Value {
    match c {
        0 => Value::FALSE,
        1 => Value::TRUE,
        2 => Value::UNKNOWN,
        _ => Value::ERROR,
    }
}

#[derive(Clone, Debug)]
pub struct MatrixState {
    rows: i32,
    cols: i32,
    /// One byte per cell: 0 = FALSE, 1 = TRUE, 2 = UNKNOWN, 3 = ERROR (see `code`).
    grid: Vec<u8>,
    persist_to: Vec<i64>,
}

impl MatrixState {
    pub fn new(rows: i32, cols: i32, cur_clock: i64) -> MatrixState {
        let mut s = MatrixState {
            rows: -1,
            cols: -1,
            grid: Vec::new(),
            persist_to: Vec::new(),
        };
        s.update_size(rows, cols, cur_clock);
        s
    }

    pub fn update_size(&mut self, rows: i32, cols: i32, cur_clock: i64) {
        if self.rows != rows || self.cols != cols {
            self.rows = rows;
            self.cols = cols;
            let len = (rows * cols).max(0) as usize;
            self.grid = vec![2; len];
            self.persist_to = vec![cur_clock - 1; len];
        }
    }

    /// The grid as `1`/`0`/`u`/`e` characters (row-major), as the golden tests compare it.
    pub fn dump(&self, cur_tick: i64) -> String {
        let mut out = String::new();
        for y in 0..self.rows {
            for x in 0..self.cols {
                let v = self.get(y, x, cur_tick);
                out.push(if v == Value::TRUE {
                    '1'
                } else if v == Value::FALSE {
                    '0'
                } else if v == Value::UNKNOWN {
                    'u'
                } else {
                    'e'
                });
            }
        }
        out
    }

    /// `get(row, col, curTick)`
    pub fn get(&self, row: i32, col: i32, cur_tick: i64) -> Value {
        let index = (row * self.cols + col) as usize;
        let mut ret = decode(self.grid[index]);
        if ret == Value::FALSE && self.persist_to[index] - cur_tick >= 0 {
            ret = Value::TRUE;
        }
        ret
    }

    #[inline]
    fn put(&mut self, gridloc: i64, val: Value, persist: i64) {
        if gridloc < 0 || gridloc as usize >= self.grid.len() {
            return; // Java would throw ArrayIndexOutOfBounds
        }
        let g = gridloc as usize;
        let code = code(val);
        if code != 1 && self.grid[g] == code {
            return; // nothing changes: not lit before, not lit now
        }
        if self.grid[g] == 1 {
            self.persist_to[g] = persist - 1;
        }
        self.grid[g] = code;
        if val == Value::TRUE {
            self.persist_to[g] = persist;
        }
    }

    pub fn set_column(&mut self, index: i32, col_vector: Value, persist: i64) {
        let mut gridloc = i64::from((self.rows - 1) * self.cols + index);
        let stride = -i64::from(self.cols);
        for i in 0..col_vector.width() {
            self.put(gridloc, col_vector.get(i), persist);
            gridloc += stride;
        }
    }

    pub fn set_row(&mut self, index: i32, row_vector: Value, persist: i64) {
        let mut gridloc = i64::from((index + 1) * self.cols - 1);
        for i in 0..row_vector.width() {
            self.put(gridloc, row_vector.get(i), persist);
            gridloc -= 1;
        }
    }

    pub fn set_select(&mut self, row_vector: Value, col_vector: Value, persist: i64) {
        let row_vals = row_vector.get_all();
        let col_vals = col_vector.get_all();
        let mut gridloc: i64 = 0;
        for i in (0..row_vals.len()).rev() {
            let mut whole_row = row_vals[i];
            if whole_row == Value::TRUE {
                for j in (0..col_vals.len()).rev() {
                    let val = col_vals[col_vals.len() - 1 - j];
                    self.put(gridloc, val, persist);
                    gridloc += 1;
                }
            } else {
                if whole_row != Value::FALSE {
                    whole_row = Value::ERROR;
                }
                for _ in (0..col_vals.len()).rev() {
                    if gridloc >= 0 && (gridloc as usize) < self.grid.len() {
                        let g = gridloc as usize;
                        if self.grid[g] == 1 {
                            self.persist_to[g] = persist - 1;
                        }
                        self.grid[g] = code(whole_row);
                    }
                    gridloc += 1;
                }
            }
        }
    }
}

/// `DotMatrixBase.propagate`
pub fn matrix_propagate(
    a: &DotMatrixAttributes,
    state: &mut MatrixState,
    clock: i64,
    rd: &dyn Fn(usize) -> Value,
) {
    let (rows, cols) = (a.rows.width(), a.cols.width());
    let persist = clock + i64::from(a.persist);
    state.update_size(rows, cols, clock);
    match a.input {
        MatrixInput::Row => {
            for i in 0..rows {
                state.set_row(i, rd(i as usize), persist);
            }
        }
        MatrixInput::Column => {
            for i in 0..cols {
                state.set_column(i, rd(i as usize), persist);
            }
        }
        MatrixInput::Select => state.set_select(rd(1), rd(0), persist),
    }
}

pub fn paint_matrix(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &DotMatrixAttributes,
    state: Option<&MatrixState>,
    ticks: i64,
) {
    let bounds = unrotated_bounds(a);
    let (rows, cols) = (a.rows.width(), a.cols.width());
    let (sx, sy) = (1, a.height);
    let loc = info.loc;
    // If user wants port dots to be hug it would normally cover the component
    // so we draw ports first, then happily paint over it.
    let offs: Vec<Location> = matrix_ports(a).into_iter().map(|p| p.0).collect();
    draw_ports(g, info, &offs);
    g.save();
    g.translate(f64::from(loc.x()), f64::from(loc.y()));
    if a.facing != Direction::East {
        // Location.rotate is counterclockwise on screen; Graphics2D positive angles are clockwise.
        g.rotate(-a.facing.to_radians());
    }
    g.set_color(Color::from_rgb(0x404040)); // DARK_GRAY
    g.fill_rect(bounds.x(), bounds.y(), cols * 10 * sx, rows * 10 * sy);
    for j in 0..rows {
        for i in 0..cols {
            let x = bounds.x() + 10 * i * sx;
            let y = bounds.y() + 10 * j * sy;
            if !info.show_state {
                g.set_color(Color::from_rgb(0x808080)); // GRAY
                                                        // QUIRK (kept): `drawCircle` scales the absolute position, not just the offset.
                g.fill_oval((x + 1) * sx, (y + 1) * sy, 8 * sx, 8 * sy);
                continue;
            }
            let val = match state {
                Some(s) if j < s.rows && i < s.cols => s.get(j, i, ticks),
                _ => Value::UNKNOWN,
            };
            let c = if val == Value::TRUE {
                a.on_color
            } else if val == Value::FALSE {
                a.off_color
            } else {
                Color::from_rgb(0xC00000) // Value.errorColor
            };
            g.set_color(c);
            match a.shape {
                DotShape::Square => g.fill_rect(x, y, 10 * sx, 10 * sy),
                DotShape::PaddedSquare => {
                    g.fill_rect(x + 2 * sx, y + 2 * sy, (10 - 4) * sx, (10 - 4) * sy);
                }
                DotShape::Circle => g.fill_oval((x + 1) * sx, (y + 1) * sy, 8 * sx, 8 * sy),
            }
        }
    }
    if !a.bar {
        // drawBorder
        g.set_color(Color::from_rgb(0x404040));
        g.set_stroke_width(2.0);
        g.draw_rect(bounds.x(), bounds.y(), bounds.width(), bounds.height());
        g.set_stroke_width(1.0);
    }
    g.restore();
}

// ---------------------------------------------------------------------------------------------
// Joystick
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct JoystickAttributes {
    pub facing: Direction,
    pub bits: BitWidth,
    pub color: Color,
    pub background: Color,
}

impl Default for JoystickAttributes {
    fn default() -> Self {
        JoystickAttributes {
            facing: Direction::East,
            bits: BitWidth::create(4),
            color: Color::from_rgb(0xFF0000),
            background: Color::from_argb(0x00FF_FFFF), // IoLibrary.DEFAULT_BACKGROUND
        }
    }
}

/// QUIRK (kept): `setOffsetBounds(-30, -10, 30, 30)` does not depend on the facing, although the
/// ports move with it.
pub fn joystick_offset_bounds() -> Bounds {
    Bounds::create(-30, -10, 30, 30)
}

pub fn joystick_ports(a: &JoystickAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let (x0, y0, x1, y1) = match a.facing {
        Direction::North => (-20, -10, -10, -10),
        Direction::South => (-20, 20, -10, 20),
        Direction::West => (-30, 0, -30, 10),
        Direction::East => (0, 0, 0, 10),
    };
    let l = |x, y| Location::create(x, y, true);
    vec![
        (l(x0, y0), PortType::Output, a.bits),
        (l(x1, y1), PortType::Output, a.bits),
    ]
}

/// `Joystick.propagate`: the two outputs for the stick position (dx, dy).
pub fn joystick_propagate(a: &JoystickAttributes, pos: (i32, i32)) -> [Value; 2] {
    let bits = a.bits;
    let (mut dx, mut dy) = pos;
    let steps = (1i32 << bits.width()) - 1;
    dx = (dx + 14) * steps / 29 + 1;
    dy = (dy + 14) * steps / 29 + 1;
    if bits.width() > 4 {
        if dx >= steps / 2 {
            dx += 1;
        }
        if dy >= steps / 2 {
            dy += 1;
        }
    }
    [
        Value::create_known(bits, i64::from(dx)),
        Value::create_known(bits, i64::from(dy)),
    ]
}

/// `Joystick.Poker.updateState`'s clamping
pub fn joystick_clamp(dx: i32, dy: i32) -> (i32, i32) {
    (dx.clamp(-14, 14), dy.clamp(-14, 14))
}

fn draw_ball(g: &mut dyn Graphics, x: i32, y: i32, c: Color, in_color: bool, component: Color) {
    if in_color {
        g.set_color(c);
    } else {
        let hue = (i32::from(c.r()) + i32::from(c.g()) + i32::from(c.b())) / 3;
        g.set_color(Color::from_rgb(((hue << 16) | (hue << 8) | hue) as u32));
    }
    g.set_stroke_width(1.0);
    g.fill_oval(x - 4, y - 4, 8, 8);
    g.set_color(component);
    g.draw_oval(x - 4, y - 4, 8, 8);
}

pub fn paint_joystick_ghost(g: &mut dyn Graphics, info: &PaintInfo) {
    g.set_stroke_width(2.0);
    g.draw_round_rect(info.loc.x() - 30, info.loc.y() - 10, 30, 30, 8, 8);
}

pub fn paint_joystick(g: &mut dyn Graphics, info: &PaintInfo, a: &JoystickAttributes) {
    let (x, y) = (info.loc.x(), info.loc.y());
    g.set_color(a.background);
    g.fill_round_rect(x - 30, y - 10, 30, 30, 8, 8);
    g.set_color(info.component_color);
    g.set_stroke_width(1.0);
    g.draw_round_rect(x - 30, y - 10, 30, 30, 8, 8);
    g.draw_round_rect(x - 28, y - 8, 26, 26, 4, 4);
    draw_ball(
        g,
        x - 15,
        y + 5,
        a.color,
        !info.print_view,
        info.component_color,
    );
    let offs: Vec<Location> = joystick_ports(a).into_iter().map(|p| p.0).collect();
    draw_ports(g, info, &offs);
}

/// `Joystick.Poker.paint`: the stick and ball while the mouse holds it at (dx, dy).
pub fn paint_joystick_poker(
    g: &mut dyn Graphics,
    loc: Location,
    a: &JoystickAttributes,
    pos: (i32, i32),
    component: Color,
) {
    let (x, y) = (loc.x(), loc.y());
    g.set_color(component);
    g.fill_oval(x - 19, y + 1, 8, 8);
    g.set_stroke_width(3.0);
    let (dx, dy) = pos;
    let x0 = x - 15
        + if dx > 5 {
            1
        } else if dx < -5 {
            -1
        } else {
            0
        };
    let y0 = y
        + 5
        + if dy > 5 {
            1
        } else if dy < 0 {
            -1
        } else {
            0
        };
    let (x1, y1) = (x - 15 + dx, y + 5 + dy);
    g.draw_line(x0, y0, x1, y1);
    draw_ball(g, x1, y1, a.color, true, component);
}

// ---------------------------------------------------------------------------------------------
// Buzzer
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waveform {
    Sine,
    Square,
    Triangle,
    Sawtooth,
    Noise,
}

impl Waveform {
    pub const ALL: [Waveform; 5] = [
        Waveform::Sine,
        Waveform::Square,
        Waveform::Triangle,
        Waveform::Sawtooth,
        Waveform::Noise,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Waveform::Sine => "Sine",
            Waveform::Square => "Square",
            Waveform::Triangle => "Triangle",
            Waveform::Sawtooth => "Sawtooth",
            Waveform::Noise => "Noise",
        }
    }
    pub fn display_key(self) -> &'static str {
        match self {
            Waveform::Sine => "buzzerSine",
            Waveform::Square => "buzzerSquare",
            Waveform::Triangle => "buzzerTriangle",
            Waveform::Sawtooth => "buzzerSawtooth",
            Waveform::Noise => "buzzerNoise",
        }
    }
    pub fn parse(s: &str) -> Option<Waveform> {
        Self::ALL.into_iter().find(|w| w.name() == s)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuzzerAttributes {
    pub facing: Direction,
    pub select_top_right: bool,
    /// `freq_measure` is `dHz`
    pub dhz: bool,
    pub vol_width: BitWidth,
    pub label: String,
    pub label_font: Option<String>,
    pub waveform: Waveform,
    /// 3 = both, 1 = left, 2 = right
    pub channel: i32,
    pub smooth_level: i32,
    pub smooth_width: i32,
}

impl Default for BuzzerAttributes {
    fn default() -> Self {
        BuzzerAttributes {
            facing: Direction::West,
            select_top_right: false,
            dhz: false,
            vol_width: BitWidth::create(7),
            label: String::new(),
            label_font: None,
            waveform: Waveform::Sine,
            channel: 3,
            smooth_level: 2,
            smooth_width: 2,
        }
    }
}

/// What `Buzzer.Data` holds after `propagate` (the sound thread reads these fields).
#[derive(Clone, Debug, PartialEq)]
pub struct BuzzerState {
    pub on: bool,
    pub hz: i32,
    pub vol: f64,
    pub pw: i32,
    pub waveform: Waveform,
    pub channels: i32,
    pub smooth_level: i32,
    pub smooth_width: i32,
}

/// `Buzzer.propagate` (ports: FREQ 0, ENABLE 1, VOL 2, PW 3).
pub fn buzzer_propagate(a: &BuzzerAttributes, rd: &dyn Fn(usize) -> Value) -> BuzzerState {
    let on = rd(1) == Value::TRUE;
    let mut freq = rd(0).to_long_value() as i32;
    let hz = if freq >= 0 {
        if a.dhz {
            freq /= 10;
        }
        freq
    } else {
        440
    };
    let pwv = rd(3);
    let pw = if pwv.is_fully_defined() {
        pwv.to_long_value() as i32
    } else {
        128
    };
    let volv = rd(2);
    let vol = if volv.is_fully_defined() {
        let v = volv.to_long_value() as i32;
        (f64::from(v as u32) * 32767.0) / (2f64.powi(a.vol_width.width()) - 1.0)
    } else {
        0.5
    };
    BuzzerState {
        on,
        hz,
        vol,
        pw,
        waveform: a.waveform,
        channels: a.channel,
        smooth_level: a.smooth_level,
        smooth_width: a.smooth_width,
    }
}

fn waveform_amplitude(w: Waveform, i: f64, hz: f64, pw: f64) -> f64 {
    match w {
        Waveform::Sine => (i * hz * 2.0 * std::f64::consts::PI).sin(),
        Waveform::Square => {
            if (hz * i) % 1.0 < pw {
                1.0
            } else {
                -1.0
            }
        }
        Waveform::Triangle => {
            (waveform_amplitude(Waveform::Sine, i, hz, pw)).asin() * 2.0 / std::f64::consts::PI
        }
        Waveform::Sawtooth => 2.0 * ((hz * i) % 1.0) - 1.0,
        Waveform::Noise => {
            // `Math.random() * 2 - 1`
            use std::sync::atomic::{AtomicU64, Ordering};
            static SEED: AtomicU64 = AtomicU64::new(0x2545_F491_4F6C_DD1D);
            let mut x = SEED.load(Ordering::Relaxed);
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            SEED.store(x, Ordering::Relaxed);
            (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        }
    }
}

/// The one-second stereo 16-bit little-endian buffer `Buzzer.Data.threadFunc` loops, with its
/// sample rate; `None` when the frequency is outside 20..=20000 Hz (the Java thread returns).
pub fn buzzer_samples(s: &BuzzerState) -> Option<(i32, Vec<u8>)> {
    let hz = s.hz;
    if !(20..=20000).contains(&hz) {
        return None;
    }
    let sample_rate = (44100.0 / f64::from(hz)).ceil() as i32 * hz;
    let cycle = (sample_rate / hz).max(1) as usize;
    let mut values = vec![0f64; 4 * cycle];
    for (i, v) in values.iter_mut().enumerate() {
        *v = waveform_amplitude(
            s.waveform,
            i as f64 / f64::from(sample_rate),
            f64::from(hz),
            f64::from(s.pw) / 256.0,
        );
    }
    if s.waveform != Waveform::Sine && s.smooth_level > 0 && s.smooth_width > 0 {
        let sw = s.smooth_width as usize;
        let mut nsig = vec![0f64; values.len()];
        for _ in 0..s.smooth_level {
            let mut sum = 0.0;
            for i in 0..values.len() {
                if i > 2 * sw {
                    nsig[i - sw - 1] = (sum - values[i - sw - 1]) / (2 * sw) as f64;
                    sum -= values[i - 2 * sw - 1];
                }
                sum += values[i];
            }
            let n = values.len() - 2 * sw;
            values[sw..sw + n].copy_from_slice(&nsig[sw..sw + n]);
        }
    }
    let sr = sample_rate as usize;
    let mut rvalues = vec![0f64; sr];
    let mut i = 0;
    while i < sr {
        let n = cycle.min(sr - i);
        rvalues[i..i + n].copy_from_slice(&values[2 * cycle..2 * cycle + n]);
        i += cycle;
    }
    let mut buf = vec![0u8; 4 * sr];
    for (j, chunk) in buf.chunks_mut(4).enumerate() {
        // `(short) Math.round(...)`
        let val = (rvalues[j] * s.vol + 0.5).floor() as i64 as i16;
        let b = val.to_le_bytes();
        if s.channels & 1 != 0 {
            chunk[0] = b[0];
            chunk[1] = b[1];
        }
        if s.channels & 2 != 0 {
            chunk[2] = b[0];
            chunk[3] = b[1];
        }
    }
    Some((sample_rate, buf))
}

pub fn buzzer_offset_bounds(a: &BuzzerAttributes) -> Bounds {
    if matches!(a.facing, Direction::East | Direction::West) {
        Bounds::create(-40, -20, 40, 40).rotate(Direction::East, a.facing, 0, 0)
    } else {
        Bounds::create(-20, 0, 40, 40).rotate(Direction::North, a.facing, 0, 0)
    }
}

/// `updateports`: indexed FREQ, ENABLE, VOL, PW.
pub fn buzzer_ports(a: &BuzzerAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let vol_w = a.vol_width;
    let (freq, vol) = if matches!(a.facing, Direction::East | Direction::West) {
        (l(0, -10), l(0, 10))
    } else {
        (l(-10, 0), l(10, 0))
    };
    let (mut x_pw, mut y_pw) = (20, 20);
    if matches!(a.facing, Direction::North | Direction::South) {
        x_pw *= if a.select_top_right { 1 } else { -1 };
        y_pw *= if a.facing == Direction::South { -1 } else { 1 };
    } else {
        x_pw *= if a.facing == Direction::East { -1 } else { 1 };
        y_pw *= if a.select_top_right { -1 } else { 1 };
    }
    vec![
        (freq, PortType::Input, BitWidth::create(14)),
        (l(0, 0), PortType::Input, BitWidth::ONE),
        (vol, PortType::Input, vol_w),
        (l(x_pw, y_pw), PortType::Input, BitWidth::create(8)),
    ]
}

pub fn buzzer_label_field(
    a: &BuzzerAttributes,
    loc: Location,
) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() {
        return None;
    }
    let b = buzzer_offset_bounds(a).translate(loc.x(), loc.y());
    Some((
        a.label.clone(),
        b.x() + b.width() / 2,
        b.y() - 3,
        H_CENTER,
        V_BOTTOM,
    ))
}

pub fn paint_buzzer_ghost(g: &mut dyn Graphics, info: &PaintInfo, a: &BuzzerAttributes) {
    let b = buzzer_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    g.set_color(Color::from_rgb(0x808080));
    g.set_stroke_width(1.0);
    g.draw_oval(b.x(), b.y(), 40, 40);
}

pub fn paint_buzzer(g: &mut dyn Graphics, info: &PaintInfo, a: &BuzzerAttributes) {
    let b = buzzer_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let (x, y) = (b.x(), b.y());
    // `(byte) b.getHeight()` / `(byte) b.getWidth()`: 40 fits
    let (height, width) = (b.height(), b.width());
    g.set_color(Color::from_rgb(0x404040));
    g.fill_oval(x, y, 40, 40);
    g.set_color(Color::from_rgb(0x808080));
    g.set_stroke_width(2.0);
    let mut k = 8;
    while k <= 16 {
        g.draw_oval(x + 20 - k, y + 20 - k, k * 2, k * 2);
        k += 4;
    }
    g.set_stroke_width(2.0);
    g.set_color(Color::from_rgb(0x404040));
    g.draw_line(x + 4, y + height / 2, x + 36, y + height / 2);
    g.draw_line(x + width / 2, y + 4, x + width / 2, y + 36);
    g.set_color(Color::BLACK);
    g.fill_oval(x + 15, y + 15, 10, 10);
    g.set_color(info.component_color);
    g.draw_oval(x, y, 40, 40);
    let offs: Vec<Location> = buzzer_ports(a).into_iter().map(|p| p.0).collect();
    g.set_stroke_width(1.0);
    draw_ports(g, info, &offs);
}

#[cfg(test)]
mod buzzer_tests {
    use super::*;

    fn state(hz: i32, w: Waveform) -> BuzzerState {
        BuzzerState {
            on: true,
            hz,
            vol: 16383.5,
            pw: 128,
            waveform: w,
            channels: 3,
            smooth_level: 2,
            smooth_width: 2,
        }
    }

    #[test]
    fn sine_buffer_is_one_second_stereo() {
        let (rate, buf) = buzzer_samples(&state(440, Waveform::Sine)).unwrap();
        assert_eq!(rate, 101 * 440);
        assert_eq!(buf.len(), 4 * rate as usize);
        let peak = buf
            .chunks(4)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
            .max()
            .unwrap();
        assert!(peak > 16000 && peak <= 16384);
        assert_eq!(buf[0..2], buf[2..4]); // both channels
    }

    #[test]
    fn out_of_range_frequency_is_silent() {
        assert!(buzzer_samples(&state(19, Waveform::Square)).is_none());
        assert!(buzzer_samples(&state(20001, Waveform::Square)).is_none());
        assert!(buzzer_samples(&state(1000, Waveform::Square)).is_some());
    }
}
