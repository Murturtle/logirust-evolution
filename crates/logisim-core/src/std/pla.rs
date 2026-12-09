//! Port of `std.gates.Pla` and `std.gates.PlaTable`.
//!
//! NOTE: the HDL generator and the table editor dialog layout (`PlaTable.EditorDialog`) are not
//! ported; the UI edits the program as text (the `toStandardString` form).

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Graphics, H_CENTER};
use crate::library::STD;
use crate::std::gates::PaintInfo;
use crate::std::register::LabelLoc;

pub const NAME: &str = "PLA";

const ONE: char = '1';
const ZERO: char = '0';
const DONTCARE: char = 'x';

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Index 0 is the least significant bit (`inBits` in Java).
    pub in_bits: Vec<char>,
    pub out_bits: Vec<char>,
    pub comment: String,
}

impl Row {
    fn new(in_size: usize, out_size: usize) -> Row {
        Row {
            in_bits: vec![ZERO; in_size],
            out_bits: vec![ZERO; out_size],
            comment: String::new(),
        }
    }

    fn truncate(v: &mut Vec<char>, n: usize) {
        v.resize(n, ZERO);
    }

    pub fn change_in_bit(&mut self, i: usize) -> char {
        self.in_bits[i] = match self.in_bits[i] {
            ZERO => ONE,
            ONE => DONTCARE,
            _ => ZERO,
        };
        self.in_bits[i]
    }

    pub fn change_out_bit(&mut self, i: usize) -> char {
        self.out_bits[i] = match self.out_bits[i] {
            ZERO => ONE,
            ONE => ZERO,
            c => c,
        };
        self.out_bits[i]
    }

    pub fn to_standard_string(&self) -> String {
        let i: String = self.in_bits.iter().rev().collect();
        let o: String = self.out_bits.iter().rev().collect();
        let mut ret = format!("{i} {o}");
        if !crate::java::trim(&self.comment).is_empty() {
            ret += &format!(" # {}", crate::java::trim(&self.comment));
        }
        ret
    }

    fn matches(&self, mut input: i64) -> bool {
        for bit in &self.in_bits {
            let b = input & 1;
            if (*bit == ONE && b != 1) || (*bit == ZERO && b != 0) {
                return false;
            }
            input >>= 1;
        }
        true
    }

    fn output(&self) -> i64 {
        let mut out = 0i64;
        let mut bit = 1i64;
        for c in &self.out_bits {
            if *c == ONE {
                out |= bit;
            }
            bit = bit.wrapping_shl(1);
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaTable {
    pub rows: Vec<Row>,
    in_size: usize,
    out_size: usize,
}

impl PlaTable {
    pub fn new(in_size: usize, out_size: usize) -> PlaTable {
        PlaTable {
            rows: Vec::new(),
            in_size,
            out_size,
        }
    }

    pub fn in_size(&self) -> usize {
        self.in_size
    }
    pub fn out_size(&self) -> usize {
        self.out_size
    }

    pub fn resize(&mut self, in_size: usize, out_size: usize) {
        self.in_size = in_size;
        self.out_size = out_size;
        for r in &mut self.rows {
            Row::truncate(&mut r.in_bits, in_size);
            Row::truncate(&mut r.out_bits, out_size);
        }
    }

    pub fn add_row(&mut self) -> &mut Row {
        self.rows.push(Row::new(self.in_size, self.out_size));
        self.rows.last_mut().unwrap()
    }

    pub fn to_standard_string(&self) -> String {
        let mut s = String::new();
        for r in &self.rows {
            s += &r.to_standard_string();
            s.push('\n');
        }
        s
    }

    pub fn value_for(&self, input: i64) -> i64 {
        self.rows
            .iter()
            .find(|r| r.matches(input))
            .map_or(0, Row::output)
    }

    pub fn comment_for(&self, input: i64) -> String {
        self.rows
            .iter()
            .find(|r| r.matches(input))
            .map_or_else(|| "n/a".to_string(), |r| r.comment.clone())
    }

    /// `PlaTable.parse(String)`: the table and the messages of the rows that were rejected
    /// (Java shows each in an error dialog).
    pub fn parse(s: &str) -> (PlaTable, Vec<String>) {
        let mut tt: Option<PlaTable> = None;
        let mut errors = Vec::new();
        for line in s.split('\n') {
            if let Err(e) = parse_one_line(&mut tt, line) {
                errors.push(e);
            }
        }
        (tt.unwrap_or_else(|| PlaTable::new(2, 2)), errors)
    }
}

fn inputs_outputs(line: &str) -> String {
    match line.find('#') {
        Some(i) => crate::java::trim(&line[..i]).to_string(),
        None => line.to_string(),
    }
}

fn comment(line: &str) -> String {
    match line.find('#') {
        Some(i) => crate::java::trim(&line[i + 1..]).to_string(),
        None => String::new(),
    }
}

fn compact_can_parse(line: &str) -> bool {
    // io.matches("[01x]+\\s+[01]+")
    let io = inputs_outputs(line);
    let chars: Vec<char> = io.chars().collect();
    let mut i = 0;
    while i < chars.len() && matches!(chars[i], '0' | '1' | 'x') {
        i += 1;
    }
    if i == 0 {
        return false;
    }
    let ws = i;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i == ws {
        return false;
    }
    let outs = i;
    while i < chars.len() && matches!(chars[i], '0' | '1') {
        i += 1;
    }
    i > outs && i == chars.len()
}

fn compact_inputs(line: &str) -> String {
    let io = inputs_outputs(line);
    match io.find(' ') {
        Some(i) => crate::java::trim(&io[..i]).to_string(),
        None => String::new(),
    }
}

fn compact_outputs(line: &str) -> String {
    let io = inputs_outputs(line);
    match io.find(' ') {
        Some(i) => crate::java::trim(&io[i + 1..]).to_string(),
        None => String::new(),
    }
}

fn strip_separators(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| *c != '|' && !c.is_whitespace())
        .collect();
    crate::java::trim(&t).to_string()
}

fn flexible_inputs(line: &str) -> String {
    let io = inputs_outputs(line);
    match io.find("||") {
        Some(i) => strip_separators(&io[..i]),
        None => String::new(),
    }
}

fn flexible_outputs(line: &str) -> String {
    let io = inputs_outputs(line);
    match io.find("||") {
        Some(i) => strip_separators(&io[i + 1..]),
        None => String::new(),
    }
}

fn to_logic_array(line: &str, key: &str) -> Result<Vec<char>, String> {
    let arr: Vec<char> = line.chars().rev().collect();
    for ch in &arr {
        if *ch != ONE && *ch != ZERO && *ch != DONTCARE {
            return Err(STD.fmt(key, &[&line, &ch.to_string()]));
        }
    }
    Ok(arr)
}

fn parse_one_line(tt: &mut Option<PlaTable>, line: &str) -> Result<(), String> {
    let (and_bits, or_bits) = if compact_can_parse(line) {
        (compact_inputs(line), compact_outputs(line))
    } else if inputs_outputs(line).contains("||") {
        (flexible_inputs(line), flexible_outputs(line))
    } else {
        return Ok(());
    };
    if and_bits.is_empty() && or_bits.is_empty() {
        return Ok(());
    }
    let (ni, no) = (and_bits.chars().count(), or_bits.chars().count());
    match tt {
        None => *tt = Some(PlaTable::new(ni, no)),
        Some(t) if ni != t.in_size => {
            return Err(STD.fmt("plaRowExactInBitError", &[&line, &t.in_size]))
        }
        Some(t) if no != t.out_size => {
            return Err(STD.fmt("plaRowExactOutBitError", &[&line, &t.out_size]))
        }
        _ => {}
    }
    let t = tt.as_mut().unwrap();
    let r = t.add_row();
    // QUIRK (kept): the row is added before its bits are validated, so an invalid row
    // stays in the table as an all-zero row (Java adds it, then `toLogicArray` throws).
    r.in_bits = to_logic_array(&and_bits, "plaInvalidInputBitError")?;
    r.out_bits = to_logic_array(&or_bits, "plaInvalidOutputBitError")?;
    r.comment = comment(line);
    Ok(())
}

// ---- component ----

#[derive(Clone, Debug, PartialEq)]
pub struct PlaAttributes {
    pub facing: Direction,
    pub in_width: BitWidth,
    pub out_width: BitWidth,
    pub table: PlaTable,
    pub label: String,
    pub label_loc: LabelLoc,
    pub label_font: Option<String>,
}

impl Default for PlaAttributes {
    fn default() -> Self {
        PlaAttributes {
            facing: Direction::East,
            in_width: BitWidth::create(2),
            out_width: BitWidth::create(2),
            table: PlaTable::new(2, 2),
            label: String::new(),
            label_loc: LabelLoc::Dir(Direction::North),
            label_font: None,
        }
    }
}

impl PlaAttributes {
    /// `PLAAttributes.setValue(ATTR_IN_WIDTH)`
    pub fn set_in_width(&mut self, w: BitWidth) {
        self.in_width = w;
        let o = self.table.out_size();
        self.table.resize(w.width() as usize, o);
    }

    pub fn set_out_width(&mut self, w: BitWidth) {
        self.out_width = w;
        let i = self.table.in_size();
        self.table.resize(i, w.width() as usize);
    }

    /// `PLAAttributes.setValue(ATTR_TABLE)`
    pub fn set_table(&mut self, t: PlaTable) {
        self.table = t;
        if self.table.in_size() as i32 != self.in_width.width() {
            self.in_width = BitWidth::create(self.table.in_size() as i32);
        }
        if self.table.out_size() as i32 != self.out_width.width() {
            self.out_width = BitWidth::create(self.table.out_size() as i32);
        }
    }
}

pub fn offset_bounds(a: &PlaAttributes) -> Bounds {
    Bounds::create(0, -25, 50, 50).rotate(Direction::East, a.facing, 0, 0)
}

pub fn ports(a: &PlaAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let (mut dx, mut dy) = (0, 0);
    match a.facing {
        Direction::West => dx = -50,
        Direction::North => dy = -50,
        Direction::South => dy = 50,
        Direction::East => dx = 50,
    }
    vec![
        (Location::create(0, 0, true), PortType::Input, a.in_width),
        (
            Location::create(dx, dy, true),
            PortType::Output,
            a.out_width,
        ),
    ]
}

pub fn label_field(a: &PlaAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() {
        return None;
    }
    let bds = offset_bounds(a).translate(loc.x(), loc.y());
    // AVOID_LEFT | AVOID_RIGHT
    let (x, y, h, v) = crate::std::io::compute_label_field(10, a.label_loc, a.facing, bds);
    Some((a.label.clone(), x, y, h, v))
}

pub fn propagate(a: &PlaAttributes, input: Value) -> Value {
    let val = a.table.value_for(input.to_long_value());
    Value::create_known(a.out_width, val)
}

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &PlaAttributes) {
    let input = info.port_values.first().copied().unwrap_or(Value::NIL);
    let ghost = info.ghost;
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let (x, y, w, h) = (bds.x(), bds.y(), bds.width(), bds.height());
    if !ghost {
        g.set_color(info.component_color);
    }
    g.set_stroke_width(2.0);
    g.draw_rect(x, y, w, h);
    g.set_font(crate::gfx::Font::LABEL);
    g.draw_centered_text("PLA", x + w / 2, y + h / 3);
    if !ghost {
        if info.show_state {
            let mut c = a.table.comment_for(input.to_long_value());
            if let Some(j) = c.find('#') {
                c = crate::java::trim(&c[..j]).to_string();
            }
            g.draw_text(&c, x + w / 2, y + 2 * h / 3, H_CENTER, crate::gfx::V_CENTER);
        }
        crate::std::gates::draw_ports(g, info, &ports(a).iter().map(|p| p.0).collect::<Vec<_>>());
    }
}
