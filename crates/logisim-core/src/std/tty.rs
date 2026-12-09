//! Port of `std.io.Tty` (+ `TtyState`) and `std.io.Keyboard` (+ `KeyboardData`).
//!
//! NOTE: the dynamic `TtyShape`, the TTY-to-stdout/`TtyInterface` hook and the TCL interface are
//! not ported. DEVIATION: `Tty.getOffsetBounds` measures `charWidth('W')` of the Java
//! `monospaced` 11 font; the port uses the 7 px that font has on Linux (`Tty.COL_WIDTH`).

// line-by-line ports of the Java index loops
#![allow(clippy::needless_range_loop, clippy::manual_memcpy)]

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Font, Graphics};
use crate::std::gates::PaintInfo;
use crate::std::memory::{draw_clock, draw_port, Trigger};

pub const TTY_NAME: &str = "TTY";
pub const KEYBOARD_NAME: &str = "Keyboard";

const CLR: usize = 0;
const CK: usize = 1;
const WE: usize = 2;
const IN: usize = 3;
pub const BORDER: i32 = 6;
pub const ROW_HEIGHT: i32 = 15;
pub const COL_WIDTH: i32 = 7;

const TTY_FONT: Font = Font {
    family: "monospaced",
    bold: false,
    size: 11,
};
const KEYB_FONT: Font = Font {
    family: "monospaced",
    bold: false,
    size: 12,
};

/// `Character.isISOControl`
fn is_iso_control(c: u32) -> bool {
    c <= 0x1f || (0x7f..=0x9f).contains(&c)
}

// ---- TTY ----

#[derive(Clone, Debug, PartialEq)]
pub struct TtyAttributes {
    pub rows: i32,
    pub cols: i32,
    pub trigger: Trigger,
    pub color: Color,
    pub background: Color,
}

impl Default for TtyAttributes {
    fn default() -> Self {
        TtyAttributes {
            rows: 8,
            cols: 32,
            trigger: Trigger::Rising,
            color: Color::BLACK,
            background: Color::from_argb(0x4000_0000), // new Color(0, 0, 0, 64)
        }
    }
}

pub fn tty_offset_bounds(a: &TtyAttributes) -> Bounds {
    let mut width = 2 * BORDER + a.cols * COL_WIDTH;
    if width < 30 {
        width = 30;
    }
    let mut height = 2 * BORDER + a.rows * ROW_HEIGHT;
    if height < 30 {
        height = 30;
    }
    Bounds::create(0, 10 - height, width, height)
}

pub fn tty_ports() -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    vec![
        (l(20, 10), PortType::Input, BitWidth::ONE),
        (l(0, 0), PortType::Input, BitWidth::ONE),
        (l(10, 10), PortType::Input, BitWidth::ONE),
        (l(0, -10), PortType::Input, BitWidth::create(7)),
    ]
}

/// `TtyState`
#[derive(Clone, Debug)]
pub struct TtyState {
    last_clock: Value,
    row_data: Vec<String>,
    col_count: i32,
    last_row: String,
    row: i32,
}

impl TtyState {
    pub fn new(rows: i32, cols: i32) -> TtyState {
        let mut s = TtyState {
            last_clock: Value::UNKNOWN,
            row_data: vec![String::new(); (rows - 1).max(0) as usize],
            col_count: cols,
            last_row: String::new(),
            row: 0,
        };
        s.clear();
        s
    }

    pub fn add(&mut self, c: u16) {
        let last_length = self.last_row.chars().count() as i32;
        match c {
            12 => {
                // control-L
                self.row = 0;
                self.last_row.clear();
                for r in &mut self.row_data {
                    r.clear();
                }
            }
            8 => {
                // backspace
                if last_length > 0 {
                    self.last_row.pop();
                }
            }
            10 | 13 => self.commit(),
            _ => {
                if !is_iso_control(u32::from(c)) {
                    if last_length == self.col_count {
                        self.commit();
                    }
                    self.last_row
                        .push(char::from_u32(u32::from(c)).unwrap_or('?'));
                }
            }
        }
    }

    pub fn clear(&mut self) {
        for r in &mut self.row_data {
            r.clear();
        }
        self.last_row.clear();
        self.row = 0;
    }

    fn commit(&mut self) {
        let len = self.row_data.len() as i32;
        if self.row >= len {
            // System.arraycopy(rowData, 1, rowData, 0, len - 1); rowData[row - 1] = lastRow
            if len > 0 {
                self.row_data.remove(0);
                self.row_data.push(String::new());
                self.row_data[(self.row - 1) as usize] = self.last_row.clone();
            }
        } else {
            self.row_data[self.row as usize] = self.last_row.clone();
            self.row += 1;
        }
        self.last_row.clear();
    }

    pub fn cursor_column(&self) -> i32 {
        self.last_row.chars().count() as i32
    }

    pub fn cursor_row(&self) -> i32 {
        self.row
    }

    pub fn row_string(&self, index: i32) -> String {
        if index < self.row {
            self.row_data[index as usize].clone()
        } else if index == self.row {
            self.last_row.clone()
        } else {
            String::new()
        }
    }

    pub fn set_last_clock(&mut self, v: Value) -> Value {
        std::mem::replace(&mut self.last_clock, v)
    }

    pub fn nr_rows(&self) -> i32 {
        self.row_data.len() as i32 + 1
    }

    pub fn update_size(&mut self, rows: i32, cols: i32) {
        let old_rows = self.row_data.len() as i32 + 1;
        if rows != old_rows {
            let mut new_data = vec![String::new(); (rows - 1).max(0) as usize];
            if rows > old_rows || self.row < rows - 1 {
                for i in 0..self.row.max(0) as usize {
                    new_data[i] = self.row_data[i].clone();
                }
            } else {
                let from = (self.row - rows + 1) as usize;
                for i in 0..(rows - 1) as usize {
                    new_data[i] = self.row_data[from + i].clone();
                }
                self.row = rows - 1;
            }
            self.row_data = new_data;
        }
        let old_cols = self.col_count;
        if cols != old_cols {
            self.col_count = cols;
            if cols < old_cols {
                for i in 0..(rows - 1).max(0) as usize {
                    let s = &self.row_data[i];
                    if s.chars().count() as i32 > cols {
                        self.row_data[i] = s.chars().take(cols as usize).collect();
                    }
                }
                if self.last_row.chars().count() as i32 > cols {
                    self.last_row = self.last_row.chars().take(cols as usize).collect();
                }
            }
        }
    }
}

/// `Tty.propagate` (no outputs).
pub fn tty_propagate(a: &TtyAttributes, state: &mut TtyState, rd: &dyn Fn(usize) -> Value) {
    state.update_size(a.rows, a.cols);
    let clear = rd(CLR);
    let clock = rd(CK);
    let enable = rd(WE);
    let input = rd(IN);
    let last_clock = state.set_last_clock(clock);
    if clear == Value::TRUE {
        state.clear();
    } else if enable != Value::FALSE {
        let go = if a.trigger == Trigger::Falling {
            last_clock == Value::TRUE && clock == Value::FALSE
        } else {
            last_clock == Value::FALSE && clock == Value::TRUE
        };
        if go {
            state.add(if input.is_fully_defined() {
                input.to_long_value() as u16
            } else {
                u16::from(b'?')
            });
        }
    }
}

pub fn paint_tty(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &TtyAttributes,
    state: Option<&TtyState>,
) {
    let bds = tty_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    if info.ghost {
        g.set_stroke_width(2.0);
        g.draw_round_rect(bds.x(), bds.y(), bds.width(), bds.height(), 10, 10);
        return;
    }
    if !info.print_view {
        g.set_color(a.background);
        g.fill_round_rect(bds.x(), bds.y(), bds.width(), bds.height(), 10, 10);
    }
    g.set_stroke_width(2.0);
    g.set_color(info.component_color);
    let ps = tty_ports();
    draw_clock(g, info, ps[CK].0, Direction::East);
    g.draw_round_rect(
        bds.x(),
        bds.y(),
        bds.width(),
        bds.height(),
        2 * BORDER,
        2 * BORDER,
    );
    g.set_stroke_width(1.0);
    draw_port(g, info, ps[CLR].0, CLR);
    draw_port(g, info, ps[WE].0, WE);
    draw_port(g, info, ps[IN].0, IN);

    if info.show_state {
        let fresh;
        let st = match state {
            Some(s) => s,
            None => {
                fresh = TtyState::new(a.rows, a.cols);
                &fresh
            }
        };
        let rows = a.rows;
        let row_data: Vec<String> = (0..rows).map(|i| st.row_string(i)).collect();
        let (cur_row, cur_col) = (st.cursor_row(), st.cursor_column());
        g.set_font(TTY_FONT);
        g.set_color(a.color);
        let asc = g.font_ascent();
        let x = bds.x() + BORDER;
        let mut y = bds.y() + BORDER + (ROW_HEIGHT + asc) / 2;
        for (i, row) in row_data.iter().enumerate() {
            g.draw_string(row, x, y);
            if i as i32 == cur_row {
                let prefix: String = row.chars().take(cur_col as usize).collect();
                let x0 = x + g.string_width(&prefix);
                g.draw_line(x0, y - asc, x0, y);
            }
            y += ROW_HEIGHT;
        }
    } else {
        let std = &crate::library::STD;
        let mut s = std.fmt("ttyDesc", &[&a.rows, &a.cols]);
        let mut str_w = g.string_width(&s);
        if str_w + BORDER > bds.width() {
            s = std.get("ttyDescShort");
            str_w = g.string_width(&s);
        }
        let x = bds.x() + (bds.width() - str_w) / 2;
        let y = bds.y() + (bds.height() + g.font_ascent()) / 2;
        g.draw_string(&s, x, y);
    }
}

// ---- Keyboard ----

pub const KB_WIDTH: i32 = 145;
pub const KB_HEIGHT: i32 = 25;
const KB_CLR: usize = 0;
const KB_CK: usize = 1;
const KB_RE: usize = 2;
pub const KB_AVL: usize = 3;
pub const KB_OUT: usize = 4;
pub const KB_DELAY0: i32 = 9;
pub const KB_DELAY1: i32 = 11;
const FORM_FEED: u16 = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardAttributes {
    pub buflen: i32,
    pub trigger: Trigger,
}

impl Default for KeyboardAttributes {
    fn default() -> Self {
        KeyboardAttributes {
            buflen: 32,
            trigger: Trigger::Rising,
        }
    }
}

pub fn keyboard_offset_bounds() -> Bounds {
    Bounds::create(0, -15, KB_WIDTH, KB_HEIGHT)
}

pub fn keyboard_ports() -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    vec![
        (l(20, 10), PortType::Input, BitWidth::ONE),
        (l(0, 0), PortType::Input, BitWidth::ONE),
        (l(10, 10), PortType::Input, BitWidth::ONE),
        (l(130, 10), PortType::Output, BitWidth::ONE),
        (l(140, 10), PortType::Output, BitWidth::create(7)),
    ]
}

/// `KeyboardData`
#[derive(Clone, Debug)]
pub struct KeyboardData {
    last_clock: Value,
    buffer: Vec<u16>,
    buffer_length: usize,
    cursor_pos: i32,
    disp_valid: bool,
    disp_start: i32,
    disp_end: i32,
}

impl KeyboardData {
    pub fn new(capacity: i32) -> KeyboardData {
        let mut k = KeyboardData {
            last_clock: Value::UNKNOWN,
            buffer: vec![0; capacity.max(0) as usize],
            buffer_length: 0,
            cursor_pos: 0,
            disp_valid: false,
            disp_start: 0,
            disp_end: 0,
        };
        k.clear();
        k
    }

    pub fn clear(&mut self) {
        self.buffer_length = 0;
        self.cursor_pos = 0;
        self.disp_valid = false;
        self.disp_start = 0;
        self.disp_end = 0;
    }

    pub fn delete(&mut self) -> bool {
        let len = self.buffer_length;
        let pos = self.cursor_pos as usize;
        if pos >= len {
            return false;
        }
        self.buffer.copy_within(pos + 1..len, pos);
        self.buffer_length = len - 1;
        self.disp_valid = false;
        true
    }

    pub fn dequeue(&mut self) -> u16 {
        let len = self.buffer_length;
        if len == 0 {
            return 0;
        }
        let ret = self.buffer[0];
        self.buffer.copy_within(1..len, 0);
        self.buffer_length = len - 1;
        if self.cursor_pos > 0 {
            self.cursor_pos -= 1;
        }
        self.disp_valid = false;
        ret
    }

    pub fn get_char(&self, pos: i32) -> u16 {
        if pos >= 0 && (pos as usize) < self.buffer_length {
            self.buffer[pos as usize]
        } else {
            0
        }
    }

    pub fn cursor_position(&self) -> i32 {
        self.cursor_pos
    }

    pub fn display_start(&self) -> i32 {
        self.disp_start
    }

    pub fn display_end(&self) -> i32 {
        self.disp_end
    }

    pub fn is_display_valid(&self) -> bool {
        self.disp_valid
    }

    pub fn next_special(&self, pos: i32) -> i32 {
        for i in pos.max(0) as usize..self.buffer_length {
            if is_iso_control(u32::from(self.buffer[i])) {
                return i as i32;
            }
        }
        -1
    }

    pub fn insert(&mut self, value: u16) -> bool {
        let len = self.buffer_length;
        if len >= self.buffer.len() {
            return false;
        }
        let pos = self.cursor_pos as usize;
        self.buffer.copy_within(pos..len, pos + 1);
        self.buffer[pos] = value;
        self.buffer_length = len + 1;
        self.cursor_pos = pos as i32 + 1;
        self.disp_valid = false;
        true
    }

    pub fn move_cursor_by(&mut self, delta: i32) -> bool {
        let new_pos = self.cursor_pos + delta;
        if new_pos < 0 || new_pos > self.buffer_length as i32 {
            return false;
        }
        self.cursor_pos = new_pos;
        self.disp_valid = false;
        true
    }

    pub fn set_cursor(&mut self, value: i32) -> bool {
        let value = value.min(self.buffer_length as i32);
        if self.cursor_pos == value {
            return false;
        }
        self.cursor_pos = value;
        self.disp_valid = false;
        true
    }

    pub fn set_last_clock(&mut self, v: Value) -> Value {
        std::mem::replace(&mut self.last_clock, v)
    }

    /// `KeyboardData.toString` (control characters shown as spaces); one `char` per UTF-16 unit.
    pub fn text(&self) -> Vec<char> {
        self.buffer[..self.buffer_length]
            .iter()
            .map(|&c| {
                if is_iso_control(u32::from(c)) {
                    ' '
                } else {
                    char::from_u32(u32::from(c)).unwrap_or('?')
                }
            })
            .collect()
    }

    pub fn update_buffer_length(&mut self, len: i32) {
        let len = len.max(0) as usize;
        let old_len = self.buffer.len();
        if old_len != len {
            let mut nb = vec![0u16; len];
            let n = len.min(old_len);
            nb[..n].copy_from_slice(&self.buffer[..n]);
            if len < old_len {
                if self.buffer_length > len {
                    self.buffer_length = len;
                }
                if self.cursor_pos > len as i32 {
                    self.cursor_pos = len as i32;
                }
            }
            self.buffer = nb;
            self.disp_valid = false;
        }
    }

    /// `KeyboardData.updateDisplay`; `width` is `FontMetrics.stringWidth`.
    pub fn update_display(&mut self, width: &dyn Fn(&str) -> i32) {
        if self.disp_valid {
            return;
        }
        let pos = self.cursor_pos;
        let mut i0 = self.disp_start;
        let mut i1 = self.disp_end;
        let chars = self.text();
        let s: String = chars.iter().collect();
        let len = chars.len() as i32;
        let sub = |a: i32, b: i32| -> String { chars[a as usize..b as usize].iter().collect() };
        let max = KB_WIDTH - 8 - 4;
        if s.is_empty() || width(&s) <= max {
            i0 = 0;
            i1 = len;
        } else {
            let w0 = width(&format!("{}m", chars[0]));
            let w1 = width("m");
            let fits = |i0: i32, i1: i32| -> bool {
                if i0 >= i1 {
                    return true;
                }
                if i0 < 0 || i1 > len {
                    return false;
                }
                let mut w = width(&sub(i0, i1));
                if i0 > 0 {
                    w += w0;
                }
                if i1 < len {
                    w += w1;
                }
                w <= max
            };
            let w = if i0 == 0 {
                width(&s)
            } else {
                w0 + width(&sub(i0, len))
            };
            if w <= max {
                i1 = len;
            }
            if pos <= i0 {
                if pos < i0 {
                    i1 += pos - i0;
                    i0 = pos;
                }
                if pos == i0 && i0 > 0 {
                    i0 -= 1;
                    i1 -= 1;
                }
            }
            if pos >= i1 {
                if pos > i1 {
                    i0 += pos - i1;
                    i1 = pos;
                }
                if pos == i1 && i1 < len {
                    i0 += 1;
                    i1 += 1;
                }
            }
            if i0 <= 2 {
                i0 = 0;
            }
            if fits(i0, i1) {
                while fits(i0, i1 + 1) {
                    i1 += 1;
                }
                while fits(i0 - 1, i1) {
                    i0 -= 1;
                }
            } else if pos < (i0 + i1) / 2 {
                i1 -= 1;
                while !fits(i0, i1) {
                    i1 -= 1;
                }
            } else {
                i0 += 1;
                while !fits(i0, i1) {
                    i0 += 1;
                }
            }
            if i0 == 1 {
                i0 = 0;
            }
        }
        self.disp_start = i0;
        self.disp_end = i1;
        self.disp_valid = true;
    }
}

/// `Keyboard.propagate`: updates `state`, returns (output char, output delay values).
pub fn keyboard_propagate(
    a: &KeyboardAttributes,
    state: &mut KeyboardData,
    rd: &dyn Fn(usize) -> Value,
) -> (Value, Value) {
    state.update_buffer_length(a.buflen);
    let clear = rd(KB_CLR);
    let clock = rd(KB_CK);
    let enable = rd(KB_RE);
    let last_clock = state.set_last_clock(clock);
    if clear == Value::TRUE {
        state.clear();
    } else if enable != Value::FALSE {
        let go = if a.trigger == Trigger::Falling {
            last_clock == Value::TRUE && clock == Value::FALSE
        } else {
            last_clock == Value::FALSE && clock == Value::TRUE
        };
        if go {
            state.dequeue();
        }
    }
    let c = state.get_char(0);
    let out = Value::create_known(BitWidth::create(7), i64::from(c & 0x7F));
    (out, if c != 0 { Value::TRUE } else { Value::FALSE })
}

fn draw_dots(g: &mut dyn Graphics, x: i32, y: i32, width: i32) {
    let mut r = width / 10;
    if r < 1 {
        r = 1;
    }
    let d = 2 * r;
    if 2 * r + d <= width {
        g.fill_oval(x + r, y - d, d, d);
    }
    if 3 * r + 2 * d <= width {
        g.fill_oval(x + 2 * r + d, y - d, d, d);
    }
    if 5 * r + 3 * d <= width {
        g.fill_oval(x + 3 * r + 2 * d, y - d, d, d);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_specials(
    specials: &[(u16, i32)],
    x0: i32,
    xs: i32,
    ys: i32,
    asc: i32,
    g: &mut dyn Graphics,
    chars: &[char],
    disp_start: i32,
    disp_end: i32,
) {
    let w = |g: &dyn Graphics, a: i32, b: i32| -> i32 {
        let s: String = chars[a as usize..b as usize].iter().collect();
        g.string_width(&s)
    };
    for &(key, pos) in specials {
        let (w0, w1);
        if pos == 0 {
            w0 = x0;
            w1 = x0 + w(g, 0, 1);
        } else if pos >= disp_start && pos < disp_end {
            w0 = xs + w(g, disp_start, pos);
            w1 = xs + w(g, disp_start, pos + 1);
        } else {
            continue;
        }
        let (w0, w1) = (w0 + 1, w1 - 1);
        if key == 8 {
            let y1 = ys - asc / 2;
            g.draw_line(w0, y1, w1, y1);
            g.draw_polyline(&[w0 + 3, w0, w0 + 3], &[y1 - 3, y1, y1 + 3]);
        } else if key == 10 {
            let y1 = ys - 3;
            g.draw_polyline(&[w1, w1, w0], &[ys - asc, y1, y1]);
            g.draw_polyline(&[w0 + 3, w0, w0 + 3], &[y1 - 3, y1, y1 + 3]);
        } else if key == FORM_FEED {
            g.draw_rect(w0, ys - asc, w1 - w0, asc);
        }
    }
}

pub fn paint_keyboard(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &KeyboardAttributes,
    data: Option<&std::cell::RefCell<KeyboardData>>,
) {
    let bds = keyboard_offset_bounds().translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    let ps = keyboard_ports();
    draw_clock(g, info, ps[KB_CK].0, Direction::East);
    // painter.drawBounds()
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    draw_port(g, info, ps[KB_CLR].0, KB_CLR);
    draw_port(g, info, ps[KB_RE].0, KB_RE);
    draw_port(g, info, ps[KB_AVL].0, KB_AVL);
    draw_port(g, info, ps[KB_OUT].0, KB_OUT);

    if info.show_state {
        let Some(data) = data else { return };
        let mut st = data.borrow_mut();
        g.set_font(KEYB_FONT);
        if !st.is_display_valid() {
            let gg: &dyn Graphics = g;
            st.update_display(&|s: &str| gg.string_width(s));
        }
        let chars = st.text();
        let mut specials = Vec::new();
        let mut i = st.next_special(0);
        while i >= 0 {
            specials.push((st.get_char(i), i));
            i = st.next_special(i + 1);
        }
        let (disp_start, disp_end) = (st.display_start(), st.display_end());
        drop(st);
        if !chars.is_empty() {
            let asc = g.font_ascent();
            let x0 = bds.x() + 8;
            let ys = bds.y() + (KB_HEIGHT + asc) / 2;
            let dots_w = g.string_width("m");
            let len = chars.len() as i32;
            let sub = |g: &dyn Graphics, a: i32, b: i32| -> String {
                let s: String = chars[a as usize..b as usize].iter().collect();
                let _ = g;
                s
            };
            let xs;
            if disp_start > 0 {
                g.draw_string(&sub(g, 0, 1), x0, ys);
                xs = x0 + g.string_width(&format!("{}m", chars[0]));
                draw_dots(g, xs - dots_w, ys, dots_w);
                let s = sub(g, disp_start, disp_end);
                g.draw_string(&s, xs, ys);
                if disp_end < len {
                    let w = g.string_width(&s);
                    draw_dots(g, xs + w, ys, dots_w);
                }
            } else if disp_end < len {
                let s = sub(g, disp_start, disp_end);
                xs = x0;
                g.draw_string(&s, xs, ys);
                let w = g.string_width(&s);
                draw_dots(g, xs + w, ys, dots_w);
            } else {
                xs = x0;
                let s: String = chars.iter().collect();
                g.draw_string(&s, xs, ys);
            }
            if !specials.is_empty() {
                draw_specials(&specials, x0, xs, ys, asc, g, &chars, disp_start, disp_end);
            }
        }
    } else {
        let s = crate::library::STD.fmt("keybDesc", &[&a.buflen]);
        let x = bds.x() + (KB_WIDTH - g.string_width(&s)) / 2;
        let y = bds.y() + (KB_HEIGHT + g.font_ascent()) / 2;
        g.draw_string(&s, x, y);
    }
}

/// Where the Keyboard's poker draws its cursor (`Keyboard.Poker.draw`): x and the y span.
pub fn keyboard_cursor(
    g: &mut dyn Graphics,
    loc: Location,
    data: &std::cell::RefCell<KeyboardData>,
) -> (i32, i32, i32) {
    let bds = keyboard_offset_bounds().translate(loc.x(), loc.y());
    g.set_font(KEYB_FONT);
    let mut st = data.borrow_mut();
    let chars = st.text();
    let cursor = st.cursor_position();
    if !st.is_display_valid() {
        let gg: &dyn Graphics = g;
        st.update_display(&|s: &str| gg.string_width(s));
    }
    let disp_start = st.display_start();
    let asc = g.font_ascent();
    let w = |g: &dyn Graphics, a: usize, b: usize| -> i32 {
        let s: String = chars[a..b].iter().collect();
        g.string_width(&s)
    };
    let mut x = bds.x() + 8;
    if disp_start > 0 {
        x += g.string_width(&format!("{}m", chars[0]));
        x += w(g, disp_start as usize, cursor as usize);
    } else if cursor as usize >= chars.len() {
        x += w(g, 0, chars.len());
    } else {
        x += w(g, 0, cursor as usize);
    }
    let y = bds.y() + (bds.height() + asc) / 2;
    (x, y - asc, y)
}
