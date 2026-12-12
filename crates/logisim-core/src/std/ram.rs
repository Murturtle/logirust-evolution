//! Port of `std.memory.{Mem, Ram, Rom, RamAttributes, RomAttributes, RamAppearance, RamState,
//! MemState, ClockState}`.
//!
//! One attribute struct serves both components (`MemAttributes::is_rom`); the attribute list
//! of RAM is dynamic (`RamAttributes.updateAttributes`) exactly like in Java.
//!
//! NOTE: the hex editor window, poker and logger are not ported. `Memory_Startup_Unknown` is
//! false (see `memcontents`).

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{
    Color, Font, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE, V_BOTTOM, V_CENTER, V_TOP,
};
use crate::std::gates::PaintInfo;
use crate::std::memcontents::MemContents;
use crate::std::memory::{draw_clock, draw_port, draw_port_label, update_clock, Trigger};
use crate::std::register::to_hex_string;
use std::cell::Cell;

pub const RAM_NAME: &str = "RAM";
pub const ROM_NAME: &str = "ROM";
/// `Mem.SymbolWidth`
pub const SYMBOL_WIDTH: i32 = 200;
/// `Mem.DELAY`
pub const DELAY: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enables {
    Byte,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineSize {
    Single,
    Dual,
    Quad,
    Octo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DBus {
    Bidir,
    Sep,
    SepControlled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadBehav {
    WriteAfterRead,
    ReadAfterWrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrId {
    Addr,
    Data,
    Enables,
    Type,
    ClearPin,
    Trigger,
    AsyncRead,
    ReadBehav,
    ByteEnables,
    DBus,
    Line,
    Misaligned,
    Contents,
    Label,
    LabelFont,
    LabelVisible,
    Appearance,
}

impl AttrId {
    pub fn name(self) -> &'static str {
        match self {
            AttrId::Addr => "addrWidth",
            AttrId::Data => "dataWidth",
            AttrId::Enables => "enables",
            AttrId::Type => "type",
            AttrId::ClearPin => "clearpin",
            AttrId::Trigger => "trigger",
            AttrId::AsyncRead => "asyncread",
            AttrId::ReadBehav => "readbehav",
            AttrId::ByteEnables => "byteenables",
            AttrId::DBus => "databus",
            AttrId::Line => "line",
            AttrId::Misaligned => "misaligned",
            AttrId::Contents => "contents",
            AttrId::Label => "label",
            AttrId::LabelFont => "labelfont",
            AttrId::LabelVisible => "labelvisible",
            AttrId::Appearance => "appearance",
        }
    }
}

impl Enables {
    pub fn name(self) -> &'static str {
        match self {
            Enables::Byte => "byte",
            Enables::Line => "line",
        }
    }
}

impl LineSize {
    pub fn name(self) -> &'static str {
        match self {
            LineSize::Single => "single",
            LineSize::Dual => "dual",
            LineSize::Quad => "quad",
            LineSize::Octo => "octo",
        }
    }
}

impl DBus {
    pub fn name(self) -> &'static str {
        match self {
            DBus::Bidir => "bidir",
            DBus::Sep => "bibus",
            DBus::SepControlled => "bibusControlled",
        }
    }
}

impl ReadBehav {
    pub fn name(self) -> &'static str {
        match self {
            ReadBehav::WriteAfterRead => "war",
            ReadBehav::ReadAfterWrite => "raw",
        }
    }
}

/// `RamAttributes` / `RomAttributes`
#[derive(Clone, Debug, PartialEq)]
pub struct MemAttributes {
    pub is_rom: bool,
    pub addr_bits: BitWidth,
    pub data_bits: BitWidth,
    pub label: String,
    /// Raw `labelfont` attribute text (not interpreted; kept for saving).
    pub label_font: Option<String>,
    pub label_visible: bool,
    pub trigger: Trigger,
    pub bus_style: DBus,
    /// `ATTR_ByteEnables == BUS_WITH_BYTEENABLES`
    pub byte_enables: bool,
    pub async_read: bool,
    /// `StdAttr.APPEAR_CLASSIC`; anything else draws the Evolution shape.
    pub classic: bool,
    pub read_behav: ReadBehav,
    pub clear_pin: bool,
    pub line: LineSize,
    pub allow_misaligned: bool,
    pub enables: Enables,
    /// `RamAttributes.NONVOLATILE`
    pub non_volatile: bool,
    /// ROM contents (`Rom.CONTENTS_ATTR`).
    pub contents: MemContents,
    list: Vec<AttrId>,
}

fn opt_err() -> String {
    crate::i18n::Strings::new("data/data").get("optionNotAmongChoicesError")
}

fn parse_bool(val: &str) -> Result<bool, String> {
    match val {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(opt_err()),
    }
}

impl MemAttributes {
    pub fn new_ram() -> MemAttributes {
        let mut a = MemAttributes::base(false);
        a.update_attributes();
        a
    }

    pub fn new_rom() -> MemAttributes {
        MemAttributes::base(true)
    }

    fn base(is_rom: bool) -> MemAttributes {
        MemAttributes {
            is_rom,
            addr_bits: BitWidth::create(8),
            data_bits: BitWidth::create(8),
            label: String::new(),
            label_font: None,
            label_visible: false,
            trigger: Trigger::Rising,
            bus_style: DBus::Sep,
            byte_enables: false,
            async_read: false,
            classic: false,
            read_behav: ReadBehav::ReadAfterWrite,
            clear_pin: false,
            line: LineSize::Single,
            allow_misaligned: false,
            enables: Enables::Byte,
            non_volatile: false,
            contents: MemContents::create(8, 8),
            list: Vec::new(),
        }
    }

    /// `getAttributes()`
    pub fn attributes(&self) -> Vec<AttrId> {
        if self.is_rom {
            vec![
                AttrId::Addr,
                AttrId::Data,
                AttrId::Line,
                AttrId::Misaligned,
                AttrId::Contents,
                AttrId::Label,
                AttrId::LabelFont,
                AttrId::LabelVisible,
                AttrId::Appearance,
            ]
        } else {
            self.list.clone()
        }
    }

    /// `containsAttribute`
    pub fn contains(&self, id: AttrId) -> bool {
        self.attributes().contains(&id)
    }

    /// `RamAttributes.updateAttributes()`; returns whether the attribute list changed.
    pub fn update_attributes(&mut self) -> bool {
        let mut new_list = Vec::new();
        let mut changes = false;
        let has = |l: &Vec<AttrId>, id: AttrId| l.contains(&id);
        new_list.push(AttrId::Addr);
        new_list.push(AttrId::Data);
        new_list.push(AttrId::Enables);
        new_list.push(AttrId::Type);
        new_list.push(AttrId::ClearPin);
        if self.enables == Enables::Byte {
            new_list.push(AttrId::Trigger);
            if self.trigger == Trigger::Rising || self.trigger == Trigger::Falling {
                changes |= !has(&self.list, AttrId::AsyncRead);
                new_list.push(AttrId::AsyncRead);
                if !self.async_read {
                    changes |= !has(&self.list, AttrId::ReadBehav);
                    new_list.push(AttrId::ReadBehav);
                } else {
                    changes |= has(&self.list, AttrId::ReadBehav);
                }
                if self.data_bits.width() > 8 {
                    changes |= !has(&self.list, AttrId::ByteEnables);
                    new_list.push(AttrId::ByteEnables);
                } else {
                    changes |= has(&self.list, AttrId::ByteEnables);
                }
            } else {
                changes |= has(&self.list, AttrId::AsyncRead);
            }
            new_list.push(AttrId::DBus);
            changes |= has(&self.list, AttrId::Line);
            changes |= has(&self.list, AttrId::Misaligned);
        } else {
            new_list.push(AttrId::Line);
            new_list.push(AttrId::Misaligned);
            new_list.push(AttrId::Trigger);
            new_list.push(AttrId::DBus);
            changes |= !has(&self.list, AttrId::Line);
            changes |= !has(&self.list, AttrId::Misaligned);
        }
        new_list.push(AttrId::Label);
        new_list.push(AttrId::LabelFont);
        new_list.push(AttrId::LabelVisible);
        new_list.push(AttrId::Appearance);
        if changes {
            self.list = new_list;
        }
        changes
    }

    /// `setValue(attr, value)` with the value given in its standard string form (the
    /// `Attribute.parse` step is included). Returns `Ok(())` also for ignored values.
    pub fn set_attr(&mut self, name: &str, val: &str) -> Result<(), String> {
        let bw = |min, max| BitWidth::parse_attribute(val, min, max).map_err(|e| e.to_string());
        match name {
            "addrWidth" => {
                let new_addr = bw(2, 24)?;
                if self.addr_bits == new_addr {
                    return Ok(());
                }
                self.addr_bits = new_addr;
                if self.is_rom {
                    self.contents
                        .set_dimensions(self.addr_bits.width(), self.data_bits.width());
                }
            }
            "dataWidth" => {
                let new_data = bw(1, 64)?;
                if self.data_bits == new_data {
                    return Ok(());
                }
                self.data_bits = new_data;
                if self.is_rom {
                    self.contents
                        .set_dimensions(self.addr_bits.width(), self.data_bits.width());
                } else if self.enables == Enables::Byte {
                    self.update_attributes();
                }
            }
            "enables" if !self.is_rom => {
                let v = match val {
                    "byte" => Enables::Byte,
                    "line" => Enables::Line,
                    _ => return Err(opt_err()),
                };
                if self.enables != v {
                    self.enables = v;
                    self.update_attributes();
                }
            }
            "type" if !self.is_rom => {
                self.non_volatile = match val {
                    "volatile" => false,
                    "nonvolatile" => true,
                    _ => return Err(opt_err()),
                };
            }
            "label" => self.label = val.to_string(),
            "trigger" if !self.is_rom => {
                let t = Trigger::parse(val).ok_or_else(opt_err)?;
                if self.trigger == t {
                    return Ok(());
                }
                self.trigger = t;
                if self.enables == Enables::Byte {
                    self.update_attributes();
                }
            }
            "asyncread" if !self.is_rom => {
                let v = parse_bool(val)?;
                if self.async_read != v {
                    self.async_read = v;
                    self.update_attributes();
                }
            }
            "readbehav" if !self.is_rom => {
                self.read_behav = match val {
                    "war" => ReadBehav::WriteAfterRead,
                    "raw" => ReadBehav::ReadAfterWrite,
                    _ => return Err(opt_err()),
                };
            }
            "databus" if !self.is_rom => {
                self.bus_style = match val {
                    "bidir" => DBus::Bidir,
                    "bibus" => DBus::Sep,
                    "bibusControlled" => DBus::SepControlled,
                    _ => return Err(opt_err()),
                };
            }
            "labelfont" => self.label_font = Some(val.to_string()),
            "labelvisible" => self.label_visible = parse_bool(val)?,
            "byteenables" if !self.is_rom => {
                let mut new_be = match val {
                    "byteEnables" => true,
                    "NobyteEnables" => false,
                    _ => return Err(opt_err()),
                };
                if self.byte_enables == new_be {
                    return Ok(());
                }
                if self.data_bits.width() < 9 {
                    new_be = false;
                }
                self.byte_enables = new_be;
            }
            "clearpin" if !self.is_rom => self.clear_pin = parse_bool(val)?,
            "line" => {
                self.line = match val {
                    "single" => LineSize::Single,
                    "dual" => LineSize::Dual,
                    "quad" => LineSize::Quad,
                    "octo" => LineSize::Octo,
                    _ => return Err(opt_err()),
                };
            }
            "misaligned" => self.allow_misaligned = parse_bool(val)?,
            "appearance" => self.classic = val == "classic",
            "contents" if self.is_rom => {
                if let Some(c) = parse_contents(val) {
                    self.contents = c;
                }
            }
            _ => return Err(format!("unknown attribute {name}")),
        }
        Ok(())
    }

    /// Standard string form of an attribute (`toStandardString`).
    pub fn attr_string(&self, id: AttrId) -> String {
        match id {
            AttrId::Addr => self.addr_bits.to_string(),
            AttrId::Data => self.data_bits.to_string(),
            AttrId::Enables => self.enables.name().to_string(),
            AttrId::Type => (if self.non_volatile {
                "nonvolatile"
            } else {
                "volatile"
            })
            .to_string(),
            AttrId::ClearPin => self.clear_pin.to_string(),
            AttrId::Trigger => self.trigger.name().to_string(),
            AttrId::AsyncRead => self.async_read.to_string(),
            AttrId::ReadBehav => self.read_behav.name().to_string(),
            AttrId::ByteEnables => (if self.byte_enables {
                "byteEnables"
            } else {
                "NobyteEnables"
            })
            .to_string(),
            AttrId::DBus => self.bus_style.name().to_string(),
            AttrId::Line => self.line.name().to_string(),
            AttrId::Misaligned => self.allow_misaligned.to_string(),
            AttrId::Contents => contents_to_standard_string(&self.contents),
            AttrId::Label => self.label.clone(),
            AttrId::LabelFont => self.label_font.clone().unwrap_or_default(),
            AttrId::LabelVisible => self.label_visible.to_string(),
            AttrId::Appearance => (if self.classic {
                "classic"
            } else {
                "logisim_evolution"
            })
            .to_string(),
        }
    }

    /// The factory default of an attribute in standard string form (used by the writer to omit
    /// unchanged attributes).
    pub fn default_string(&self, id: AttrId) -> Option<String> {
        let d = if self.is_rom {
            MemAttributes::new_rom()
        } else {
            MemAttributes::new_ram()
        };
        match id {
            AttrId::LabelFont => None,
            _ => Some(d.attr_string(id)),
        }
    }

    // ---- RamAppearance helpers -------------------------------------------------------------

    fn contains_enables(&self) -> bool {
        !self.is_rom
    }

    fn seperated_bus(&self) -> bool {
        // `bus != null && isSeparateDataBus(bus)`; ROM has no bus attribute (null).
        !self.is_rom && matches!(self.bus_style, DBus::Sep | DBus::SepControlled)
    }

    fn synchronous(&self) -> bool {
        !self.is_rom && matches!(self.trigger, Trigger::Rising | Trigger::Falling)
    }

    pub fn nr_addr_ports(&self) -> i32 {
        1
    }

    pub fn nr_data_in_ports(&self) -> i32 {
        if !self.seperated_bus() {
            return 0;
        }
        self.nr_data_out_ports()
    }

    pub fn nr_data_out_ports(&self) -> i32 {
        if !self.contains_enables() || self.enables == Enables::Line {
            match self.line {
                LineSize::Dual => return 2,
                LineSize::Quad => return 4,
                LineSize::Octo => return 8,
                LineSize::Single => {}
            }
        }
        1
    }

    pub fn nr_data_ports(&self) -> i32 {
        self.nr_data_in_ports() + self.nr_data_out_ports()
    }

    pub fn nr_oe_ports(&self) -> i32 {
        if !self.contains_enables() {
            return 0;
        }
        if !self.seperated_bus() || (self.seperated_bus() && self.enables == Enables::Byte) {
            1
        } else {
            0
        }
    }

    pub fn nr_we_ports(&self) -> i32 {
        if !self.contains_enables() {
            return 0;
        }
        1
    }

    pub fn nr_clk_ports(&self) -> i32 {
        if !self.contains_enables() {
            return 0;
        }
        let async_ = !self.synchronous();
        if async_ && self.enables == Enables::Byte {
            0
        } else {
            1
        }
    }

    pub fn nr_le_ports(&self) -> i32 {
        if !self.contains_enables() {
            return 0;
        }
        if self.enables == Enables::Line {
            match self.line {
                LineSize::Dual => return 2,
                LineSize::Quad => return 4,
                LineSize::Octo => return 8,
                LineSize::Single => {}
            }
        }
        0
    }

    pub fn nr_be_ports(&self) -> i32 {
        if !self.contains_enables() {
            return 0;
        }
        let async_ = !self.synchronous();
        if self.enables == Enables::Byte && self.byte_enables && !async_ {
            let nr_bits = self.data_bits.width();
            return if nr_bits < 9 { 0 } else { (nr_bits + 7) >> 3 };
        }
        0
    }

    pub fn nr_clr_ports(&self) -> i32 {
        if !self.is_rom && self.clear_pin {
            1
        } else {
            0
        }
    }

    pub fn nr_of_ports(&self) -> i32 {
        self.nr_addr_ports()
            + self.nr_data_ports()
            + self.nr_oe_ports()
            + self.nr_we_ports()
            + self.nr_clk_ports()
            + self.nr_le_ports()
            + self.nr_be_ports()
            + self.nr_clr_ports()
    }

    pub fn addr_index(&self, i: i32) -> i32 {
        if i == 0 {
            0
        } else {
            -1
        }
    }

    pub fn data_in_index(&self, i: i32) -> i32 {
        if !self.seperated_bus() {
            return self.data_out_index(i);
        }
        let off = self.nr_addr_ports() + self.nr_data_out_ports();
        self.data_offset(off, i)
    }

    pub fn data_out_index(&self, i: i32) -> i32 {
        self.data_offset(self.nr_addr_ports(), i)
    }

    fn data_offset(&self, port_offset: i32, i: i32) -> i32 {
        let line_mode = !self.contains_enables() || self.enables == Enables::Line;
        match i {
            0 => port_offset,
            1 => {
                if line_mode && self.line != LineSize::Single {
                    port_offset + 1
                } else {
                    -1
                }
            }
            2 | 3 => {
                if line_mode && matches!(self.line, LineSize::Quad | LineSize::Octo) {
                    port_offset + i
                } else {
                    -1
                }
            }
            4..=7 if line_mode && self.line == LineSize::Octo => port_offset + i,
            4..=7 => -1,
            _ => -1,
        }
    }

    pub fn oe_index(&self, i: i32) -> i32 {
        let off = self.nr_addr_ports() + self.nr_data_ports();
        let n = self.nr_oe_ports();
        if n == 0 || i < 0 {
            return -1;
        }
        if i < n {
            return off + i;
        }
        -1
    }

    pub fn we_index(&self, i: i32) -> i32 {
        let off = self.nr_addr_ports() + self.nr_data_ports() + self.nr_oe_ports();
        let n = self.nr_we_ports();
        if n == 0 || i < 0 {
            return -1;
        }
        if i < n {
            return off + i;
        }
        -1
    }

    pub fn clk_index(&self, i: i32) -> i32 {
        let off =
            self.nr_addr_ports() + self.nr_data_ports() + self.nr_oe_ports() + self.nr_we_ports();
        if self.nr_clk_ports() == 0 || i != 0 {
            return -1;
        }
        off
    }

    pub fn le_index(&self, i: i32) -> i32 {
        let off = self.nr_addr_ports()
            + self.nr_data_ports()
            + self.nr_oe_ports()
            + self.nr_we_ports()
            + self.nr_clk_ports();
        let n = self.nr_le_ports();
        if n == 0 || i < 0 {
            return -1;
        }
        if i < n {
            return off + i;
        }
        -1
    }

    pub fn be_index(&self, i: i32) -> i32 {
        let off = self.nr_addr_ports()
            + self.nr_data_ports()
            + self.nr_oe_ports()
            + self.nr_we_ports()
            + self.nr_clk_ports()
            + self.nr_le_ports();
        let n = self.nr_be_ports();
        if n == 0 || i < 0 {
            return -1;
        }
        if i < n {
            return off + i;
        }
        -1
    }

    pub fn clr_index(&self, i: i32) -> i32 {
        let off = self.nr_addr_ports()
            + self.nr_data_ports()
            + self.nr_oe_ports()
            + self.nr_we_ports()
            + self.nr_clk_ports()
            + self.nr_le_ports()
            + self.nr_be_ports();
        let n = self.nr_clr_ports();
        if n == 0 || i < 0 {
            return -1;
        }
        if i < n {
            return off + i;
        }
        -1
    }

    pub fn control_height(&self) -> i32 {
        let mut result = 60;
        if self.contains_enables() && self.enables == Enables::Line {
            if !self.classic {
                result += 30;
            }
            result += self.nr_le_ports() * 10;
        } else if !self.is_rom {
            // `containsAttribute(StdAttr.TRIGGER)`
            let async_ = !self.synchronous();
            result += 20;
            if !async_ {
                result += 10;
            }
            result += self.nr_be_ports() * 10;
        }
        result
    }

    fn nr_to_highlight(&self) -> i32 {
        if self.contains_enables() && self.enables == Enables::Byte {
            return 1;
        }
        match self.line {
            LineSize::Dual => 2,
            LineSize::Quad => 4,
            LineSize::Octo => 8,
            LineSize::Single => 1,
        }
    }
}

// ---- Rom.ContentsAttribute -----------------------------------------------------------------

/// `Rom.ContentsAttribute.parse`; `None` where Java returns null.
pub fn parse_contents(value: &str) -> Option<MemContents> {
    let line_break = value.find('\n');
    let (first, rest) = match line_break {
        None => (value, ""),
        Some(i) => (&value[..i], &value[i + 1..]),
    };
    let mut toks = first
        .split([' ', '\t', '\n', '\r', '\x0C'])
        .filter(|s| !s.is_empty());
    let header = toks.next()?;
    if header != "addr/data:" {
        return None;
    }
    let addr = crate::java::parse_int(toks.next()?).ok()?;
    let data = crate::java::parse_int(toks.next()?).ok()?;
    Some(crate::std::memcontents::parse_from_circ_file(
        rest, addr, data,
    ))
}

/// `Rom.ContentsAttribute.toStandardString`
pub fn contents_to_standard_string(state: &MemContents) -> String {
    format!(
        "addr/data: {} {}\n{}",
        state.log_length(),
        state.width(),
        crate::std::memcontents::save_to_string(state)
    )
}

// ---- geometry ---------------------------------------------------------------------------------

/// `RamAppearance.getBounds` (RAM) / `Rom.getOffsetBounds` (ROM).
pub fn offset_bounds(a: &MemAttributes) -> Bounds {
    if a.is_rom {
        let len = 8.min(a.data_bits.width());
        if a.classic {
            Bounds::create(0, 0, SYMBOL_WIDTH + 40, 140)
        } else {
            Bounds::create(0, 0, SYMBOL_WIDTH + 40, a.control_height() + 20 * len)
        }
    } else {
        let xoffset = if a.seperated_bus() { 40 } else { 50 };
        if a.classic {
            let len = 64.max((a.nr_le_ports() + 1) * 10);
            Bounds::create(0, 0, SYMBOL_WIDTH + 40, a.control_height() + len)
        } else {
            let data_block_height = a.data_bits.width() * 20;
            let len = (if data_block_height > 160 {
                160
            } else {
                data_block_height
            })
            .max((a.nr_le_ports() + 1) * 10);
            Bounds::create(0, 0, SYMBOL_WIDTH + xoffset, a.control_height() + len)
        }
    }
}

/// `RamAppearance.configurePorts`: (offset, type, width) per port index.
pub fn ports(a: &MemAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let n = a.nr_of_ports() as usize;
    let mut ps: Vec<Option<(Location, PortType, BitWidth)>> = vec![None; n];
    let width = offset_bounds(a).width();
    let one = BitWidth::ONE;
    let classic = a.classic;
    let bits = a.data_bits;
    let mut put = |idx: i32, p: (Location, PortType, BitWidth)| {
        ps[idx as usize] = Some(p);
    };
    for i in 0..a.nr_addr_ports() {
        put(a.addr_index(i), (l(0, 10), PortType::Input, a.addr_bits));
    }
    for i in 0..a.nr_data_in_ports() {
        let mut y = a.control_height();
        if !classic && bits.width() == 1 {
            y += 10;
        }
        y += i * 10;
        put(a.data_in_index(i), (l(0, y), PortType::Input, bits));
    }
    for i in 0..a.nr_data_out_ports() {
        let mut y = a.control_height();
        let ty = if !a.seperated_bus() && a.contains_enables() {
            PortType::InOut
        } else {
            PortType::Output
        };
        if !classic && bits.width() == 1 {
            y += 10;
        }
        y += i * 10;
        put(a.data_out_index(i), (l(width, y), ty, bits));
    }
    let line_classic = a.enables == Enables::Line && classic;
    for i in 0..a.nr_oe_ports() {
        let y = if line_classic { 20 } else { 60 };
        put(a.oe_index(i), (l(0, y), PortType::Input, one));
    }
    for i in 0..a.nr_we_ports() {
        let y = if line_classic { 30 } else { 50 };
        put(a.we_index(i), (l(0, y), PortType::Input, one));
    }
    for i in 0..a.nr_clk_ports() {
        let mut y = if line_classic { 40 } else { 70 };
        y += a.nr_le_ports() * 10;
        y += a.nr_be_ports() * 10;
        put(a.clk_index(i), (l(0, y), PortType::Input, one));
    }
    for i in 0..a.nr_le_ports() {
        let mut y = if line_classic { 40 } else { 70 };
        y += i * 10;
        put(a.le_index(i), (l(0, y), PortType::Input, one));
    }
    for i in 0..a.nr_be_ports() {
        let y = 70 + (a.nr_be_ports() - i - 1) * 10;
        put(a.be_index(i), (l(0, y), PortType::Input, one));
    }
    for i in 0..a.nr_clr_ports() {
        put(a.clr_index(i), (l(40, 0), PortType::Input, one));
    }
    ps.into_iter()
        .map(|p| p.expect("RamAppearance.configurePorts: unfilled port"))
        .collect()
}

/// The label text field set up by `Mem.configureNewInstance` (drawn only when visible).
pub fn label_field(a: &MemAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() || !a.label_visible {
        return None;
    }
    let bds = offset_bounds(a).translate(loc.x(), loc.y());
    let x = bds.x() + bds.width() / 2;
    let y = bds.y() - 2;
    Some((a.label.clone(), x, y, H_CENTER, V_BOTTOM))
}

/// `Mem.getSizeLabel`
pub fn size_label(nr_address_bits: i32) -> String {
    let labels = ["", "K", "M", "G", "T", "P", "E"];
    let mut pass = 0;
    let mut addr_bits = nr_address_bits;
    while addr_bits > 9 {
        pass += 1;
        addr_bits -= 10;
    }
    let size = 1i32.wrapping_shl(addr_bits as u32);
    format!("{}{}", size, labels[pass])
}

// ---- state -----------------------------------------------------------------------------------

/// Display parameters cached by `MemState.calculateDisplayParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Params {
    window: (i32, i32, i32, i32),
    addr_block_size: i32,
    data_size: i32,
    space_size: i32,
    nr_symbols: i32,
    nr_lines: i32,
    data_block_size: i32,
    x_offset: i32,
    y_offset: i32,
    char_height: i32,
}

/// `RamState` / `MemState` (RAM owns its contents; a ROM state only tracks the address).
#[derive(Clone, Debug)]
pub struct MemState {
    /// RAM contents (`None` for ROM, whose contents live in the attribute).
    pub contents: Option<MemContents>,
    cur_addr: i64,
    cur_scroll: Cell<i64>,
    recalc: Cell<bool>,
    params: Cell<Params>,
    clock: [Value; 2],
    addr_bits: i32,
    /// `MemState.cursorLoc`: the cell the Poke tool edits (-1 = none).
    cursor_loc: i64,
}

impl MemState {
    /// `Ram.getState`: new contents for the current attributes.
    pub fn new_ram(a: &MemAttributes) -> MemState {
        let c = MemContents::create(a.addr_bits.width(), a.data_bits.width());
        MemState::with(Some(c), a.addr_bits.width())
    }

    /// `Rom.getState`
    pub fn new_rom(a: &MemAttributes) -> MemState {
        MemState::with(None, a.addr_bits.width())
    }

    fn with(contents: Option<MemContents>, addr_bits: i32) -> MemState {
        MemState {
            contents,
            cur_addr: -1,
            cur_scroll: Cell::new(0),
            recalc: Cell::new(true),
            params: Cell::new(Params::default()),
            clock: [Value::FALSE, Value::FALSE],
            addr_bits,
            cursor_loc: -1,
        }
    }

    pub fn current(&self) -> i64 {
        self.cur_addr
    }

    /// `RamState.attributeValueChanged`: keep the contents' dimensions in sync.
    pub fn sync_dimensions(&mut self, a: &MemAttributes) {
        let (ab, db) = (a.addr_bits.width(), a.data_bits.width());
        if let Some(c) = &mut self.contents {
            if c.log_length() != ab || c.width() != db {
                c.set_dimensions(ab, db);
                // MemState.metainfoChanged -> setBits
                self.recalc.set(true);
                self.cur_addr = -1;
                self.cur_scroll.set(0);
            }
        } else if self.addr_bits != ab {
            self.recalc.set(true);
            self.cur_addr = -1;
            self.cur_scroll.set(0);
        }
        self.addr_bits = ab;
    }

    fn is_valid_addr(&self, addr: i64) -> bool {
        ((addr as u64) >> (self.addr_bits as u32 & 63)) == 0
    }

    /// `setCurrent`
    fn set_current(&mut self, value: i64) {
        self.cur_addr = if self.is_valid_addr(value) { value } else { -1 };
    }

    /// `scrollToShow`
    fn scroll_to_show(&self, addr: i64) {
        if self.recalc.get() {
            return;
        }
        let addr_bits = self.addr_bits;
        if ((addr as u64) >> (addr_bits as u32 & 63)) != 0 {
            return;
        }
        let p = self.params.get();
        let (nsym, nlines) = (i64::from(p.nr_symbols), i64::from(p.nr_lines));
        let mut cur = self.cur_scroll.get();
        if addr < cur {
            let lines_to_scroll = (cur - addr + nsym - 1) / nsym;
            cur -= lines_to_scroll * nsym;
        } else if addr >= cur + nlines * nsym {
            let cur_scroll_end = cur + nlines * nsym - 1;
            let lines_to_scroll = (addr - cur_scroll_end + nsym - 1) / nsym;
            cur += lines_to_scroll * nsym;
            let total = i64::from(1i32.wrapping_shl(addr_bits as u32));
            if cur + nlines * nsym > total {
                cur = total - nlines * nsym;
            }
        }
        if cur < 0 {
            cur = 0;
        }
        self.cur_scroll.set(cur);
    }

    // ---- `MemPoker` access (`MemState.getAddressAt`, `getBounds`, `getDataBounds`, ...) ----

    /// `getCursor`
    pub fn cursor(&self) -> i64 {
        self.cursor_loc
    }

    /// `setCursor`; `log_len` is the contents' address width (`isValidAddr`).
    pub fn set_cursor(&mut self, value: i64, log_len: i32) {
        self.cursor_loc = if Self::valid_for(value, log_len) {
            value
        } else {
            -1
        };
    }

    fn valid_for(addr: i64, log_len: i32) -> bool {
        ((addr as u64) >> (log_len as u32 & 63)) == 0
    }

    /// `getNrOfLines`
    pub fn nr_lines(&self) -> i32 {
        self.params.get().nr_lines
    }

    /// `getNrOfLineItems`
    pub fn nr_line_items(&self) -> i32 {
        self.params.get().nr_symbols
    }

    /// `getScroll`
    pub fn scroll(&self) -> i64 {
        self.cur_scroll.get()
    }

    /// `setScroll`
    pub fn set_scroll(&self, addr: i64) {
        if self.recalc.get() {
            return;
        }
        let p = self.params.get();
        let max_addr = i64::from(1i32.wrapping_shl(self.addr_bits as u32))
            - i64::from(p.nr_lines) * i64::from(p.nr_symbols);
        let mut addr = addr;
        if addr > max_addr {
            addr = max_addr; // note: maxAddr could be negative
        }
        if addr < 0 {
            addr = 0;
        }
        self.cur_scroll.set(addr);
    }

    /// `getAddressAt`: the address of the data cell under (x, y) relative to the component's
    /// top-left corner, -1 outside the data block.
    pub fn address_at(&self, x: i32, y: i32, log_len: i32) -> i64 {
        let p = self.params.get();
        let ystart = p.y_offset;
        let ystop = ystart + p.nr_lines * (p.char_height + 2);
        let xstart = p.x_offset + p.addr_block_size;
        let xstop = xstart + p.data_block_size;
        if x < xstart || x > xstop || y < ystart || y > ystop {
            return -1;
        }
        let (x, y) = (x - xstart, y - ystart);
        let line = y / (p.char_height + 2);
        let symbol = x / p.data_size;
        let pointed = self.cur_scroll.get() + i64::from(line * p.nr_symbols) + i64::from(symbol);
        if Self::valid_for(pointed, log_len) {
            pointed
        } else {
            (1i64 << log_len) - 1
        }
    }

    /// `getBounds(-1, bds)`: the address block (x, y, w, h).
    pub fn addr_bounds(&self, bds: Bounds) -> Bounds {
        let p = self.params.get();
        Bounds::create(
            bds.x() + p.x_offset,
            bds.y() + p.y_offset,
            p.addr_block_size,
            p.char_height + 2,
        )
    }

    /// `getDataBounds(addr, bds)`: the box of cell `addr`, or `Bounds::EMPTY_BOUNDS`.
    pub fn data_bounds(&self, addr: i64, bds: Bounds, log_len: i32) -> Bounds {
        let p = self.params.get();
        let mut cur = self.cur_scroll.get() as i32 as i64; // `(int) curScroll`
        for row in 0..p.nr_lines {
            for column in 0..p.nr_symbols {
                if cur + i64::from(column) == addr
                    && Self::valid_for(cur + i64::from(column), log_len)
                {
                    let first_x = p.x_offset
                        + p.addr_block_size
                        + (p.space_size / 2)
                        + ((p.data_size - p.space_size) / 2);
                    let first_y = p.y_offset + (p.char_height / 2) + 1;
                    return Bounds::create(
                        bds.x() + first_x + column * p.data_size - (p.data_size / 2) - 1,
                        bds.y() + first_y + row * (p.char_height + 2) - (p.char_height / 2) - 1,
                        p.data_size + 2,
                        p.char_height + 2,
                    );
                }
            }
            cur += i64::from(p.nr_symbols);
        }
        Bounds::EMPTY_BOUNDS
    }

    /// `scrollToShow`
    pub fn show_address(&self, addr: i64) {
        self.scroll_to_show(addr);
    }

    /// `ClockState.updateClock` for clock `index`.
    fn set_clock(&mut self, index: usize, new_clock: Value, trigger: Trigger) -> bool {
        update_clock(&mut self.clock[index], new_clock, trigger)
    }

    /// `Ram.reset` (state kept, volatile contents cleared).
    pub fn reset(&mut self, a: &MemAttributes) {
        if !a.non_volatile {
            if let Some(c) = &mut self.contents {
                c.cond_clear();
            }
        }
    }
}

// ---- propagation -----------------------------------------------------------------------------

pub type Out = Vec<(usize, Value)>;

fn is_separate(a: &MemAttributes) -> bool {
    // `Ram.isSeparate`: `isSeparateDataBus(bus)` with the (non-null) RAM bus attribute
    matches!(a.bus_style, DBus::Sep | DBus::SepControlled)
}

fn has_controlled_output(a: &MemAttributes) -> bool {
    a.bus_style == DBus::SepControlled
}

/// `Ram.propagate`
pub fn propagate_ram(a: &MemAttributes, st: &mut MemState, rd: &dyn Fn(usize) -> Value) -> Out {
    let mut out: Out = Vec::new();
    propagate_ram_into(a, st, rd, &mut out);
    out
}

/// [`propagate_ram`] appending to `out` (no allocation per call; fast mode).
pub fn propagate_ram_into(
    a: &MemAttributes,
    st: &mut MemState,
    rd: &dyn Fn(usize) -> Value,
    out: &mut Out,
) {
    // first we check the clear pin
    if a.clear_pin {
        let clear_value = rd(a.clr_index(0) as usize);
        if clear_value == Value::TRUE {
            st.contents.as_mut().unwrap().clear();
            let data_bits = a.data_bits;
            for i in 0..a.nr_data_out_ports() {
                let port_val = if is_separate(a) {
                    Value::create_known(data_bits, 0)
                } else {
                    Value::create_unknown(data_bits)
                };
                out.push((a.data_out_index(i) as usize, port_val));
            }
            return;
        }
    }

    // next we get the address and the mem value currently stored
    let addr_value = rd(a.addr_index(0) as usize);
    let addr = addr_value.to_long_value();
    let good_addr = addr_value.is_fully_defined() && addr >= 0;
    if good_addr && addr != st.cur_addr {
        st.set_current(addr);
        st.scroll_to_show(addr);
    }

    // now we handle the two different behaviors, line-enables or byte-enables
    if a.enables == Enables::Line {
        propagate_line_enables(a, st, rd, addr, good_addr, addr_value.is_error_value(), out);
    } else {
        propagate_byte_enables(a, st, rd, addr, good_addr, addr_value.is_error_value(), out);
    }
}

fn propagate_line_enables(
    a: &MemAttributes,
    st: &mut MemState,
    rd: &dyn Fn(usize) -> Value,
    addr: i64,
    good_addr: bool,
    error_value: bool,
    out: &mut Out,
) {
    let separate = is_separate(a);
    let data_lines = 1.max(a.nr_le_ports());
    let misaligned = addr % i64::from(data_lines) != 0;
    let misalign_error = misaligned && !a.allow_misaligned;

    // perform writes
    let trigger = a.trigger;
    let triggered = st.set_clock(0, rd(a.clk_index(0) as usize), trigger);
    let write_enabled = triggered && rd(a.we_index(0) as usize) == Value::TRUE;
    if write_enabled && good_addr && !misalign_error {
        for i in 0..data_lines {
            if data_lines > 1 {
                let le = rd(a.le_index(i) as usize);
                if Value::TRUE != le {
                    continue;
                }
            }
            let data_value = rd(a.data_in_index(i) as usize).to_long_value();
            st.contents
                .as_mut()
                .unwrap()
                .set(addr + i64::from(i), data_value);
        }
    }

    // perform reads
    let width = a.data_bits;
    let output_enabled = separate || rd(a.oe_index(0) as usize) != Value::FALSE;
    if output_enabled && good_addr && !misalign_error {
        for i in 0..data_lines {
            let val = st.contents.as_ref().unwrap().get(addr + i64::from(i));
            out.push((
                a.data_out_index(i) as usize,
                Value::create_known(width, val),
            ));
        }
    } else if output_enabled && (error_value || (good_addr && misalign_error)) {
        for i in 0..data_lines {
            out.push((a.data_out_index(i) as usize, Value::create_error(width)));
        }
    } else {
        for i in 0..data_lines {
            out.push((a.data_out_index(i) as usize, Value::create_unknown(width)));
        }
    }
}

fn propagate_byte_enables(
    a: &MemAttributes,
    st: &mut MemState,
    rd: &dyn Fn(usize) -> Value,
    addr: i64,
    good_addr: bool,
    error_value: bool,
    out: &mut Out,
) {
    let separate = is_separate(a);
    let old_mem_value = st.contents.as_ref().unwrap().get(st.cur_addr);
    let mut new_mem_value = old_mem_value;
    // perform writes
    let trigger = a.trigger;
    let we_value = rd(a.we_index(0) as usize);
    let async_ = trigger == Trigger::High || trigger == Trigger::Low;
    let edge = !async_ && st.set_clock(0, rd(a.clk_index(0) as usize), trigger);
    let we_async = (trigger == Trigger::High && we_value == Value::TRUE)
        || (trigger == Trigger::Low && we_value == Value::FALSE);
    let we_triggered = (async_ && we_async) || (edge && we_value == Value::TRUE);
    if good_addr && we_triggered {
        let data_in_value = rd(a.data_in_index(0) as usize).to_long_value();
        if a.nr_be_ports() == 0 {
            new_mem_value = data_in_value;
        } else {
            for i in 0..a.nr_be_ports() {
                let mask = 0xFFi64.wrapping_shl((i * 8) as u32);
                let and_mask = !mask;
                if rd(a.be_index(i) as usize) == Value::TRUE {
                    new_mem_value &= and_mask;
                    new_mem_value |= data_in_value & mask;
                }
            }
        }
        st.contents.as_mut().unwrap().set(addr, new_mem_value);
    }

    // perform reads
    let data_bits = a.data_bits;
    let output_not_enabled = rd(a.oe_index(0) as usize) == Value::FALSE;
    let dout = a.data_out_index(0) as usize;

    if output_not_enabled {
        if !separate || has_controlled_output(a) {
            out.push((dout, Value::create_unknown(data_bits)));
        }
        return;
    }

    // if the address is bogus set error value accordingly
    if error_value {
        out.push((dout, Value::create_error(data_bits)));
        return;
    }

    if !good_addr {
        out.push((dout, Value::create_unknown(data_bits)));
        return;
    }

    let async_read = async_ || a.async_read;
    if async_read {
        out.push((dout, Value::create_known(data_bits, new_mem_value)));
        return;
    }

    if edge {
        if a.read_behav == ReadBehav::ReadAfterWrite {
            out.push((dout, Value::create_known(data_bits, new_mem_value)));
        } else {
            out.push((dout, Value::create_known(data_bits, old_mem_value)));
        }
    }
}

/// `Rom.propagate`
pub fn propagate_rom(a: &MemAttributes, st: &mut MemState, rd: &dyn Fn(usize) -> Value) -> Out {
    let mut out: Out = Vec::new();
    propagate_rom_into(a, st, rd, &mut out);
    out
}

/// [`propagate_rom`] appending to `out` (no allocation per call; fast mode).
pub fn propagate_rom_into(
    a: &MemAttributes,
    st: &mut MemState,
    rd: &dyn Fn(usize) -> Value,
    out: &mut Out,
) {
    let data_bits = a.data_bits;
    let addr_value = rd(a.addr_index(0) as usize);
    let nr_data_lines = a.nr_data_out_ports();

    let addr = addr_value.to_long_value();
    if addr_value.is_error_value() || (addr_value.is_fully_defined() && addr < 0) {
        for i in 0..nr_data_lines {
            out.push((a.data_out_index(i) as usize, Value::create_error(data_bits)));
        }
        return;
    }
    if !addr_value.is_fully_defined() {
        for i in 0..nr_data_lines {
            out.push((
                a.data_out_index(i) as usize,
                Value::create_unknown(data_bits),
            ));
        }
        return;
    }
    if addr != st.cur_addr {
        st.set_current(addr);
        st.scroll_to_show(addr);
    }

    let misaligned = addr % i64::from(nr_data_lines) != 0;
    let misalign_error = misaligned && !a.allow_misaligned;

    for i in 0..nr_data_lines {
        let val = a.contents.get(addr + i64::from(i));
        out.push((
            a.data_out_index(i) as usize,
            if misalign_error {
                Value::create_error(data_bits)
            } else {
                Value::create_known(data_bits, val)
            },
        ));
    }
}

// ---- painting --------------------------------------------------------------------------------

fn at(info: &PaintInfo, p: Location) -> (i32, i32) {
    (info.loc.x() + p.x(), info.loc.y() + p.y())
}

const BUS_COLOR: Color = Color::from_rgb(0x000000); // Value.multiColor

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &MemAttributes, state: Option<&MemState>) {
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    // draw label
    if !a.label.is_empty() && a.label_visible {
        g.save();
        g.set_font(Font::LABEL);
        let size = Font::LABEL.size;
        g.draw_centered_text(&a.label, bds.x() + bds.width() / 2, bds.y() - size);
        g.restore();
    }
    let ps = ports(a);
    if a.classic {
        // draw body (`painter.drawBounds`)
        g.set_stroke_width(2.0);
        g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
        g.set_stroke_width(1.0);
        draw_connections(g, info, a, &ps);
        draw_size(g, a, &bds);
        if info.show_state {
            if let Some(st) = state {
                paint_state(
                    g,
                    a,
                    st,
                    bds.x(),
                    bds.y(),
                    30,
                    15,
                    bds.width() - 60,
                    bds.height() - 20,
                );
            }
        }
    } else {
        draw_control_block(g, info, a, &ps, &bds);
        draw_data_blocks(g, a, &bds);
        draw_connections(g, info, a, &ps);
        draw_size(g, a, &bds);
        if info.show_state {
            if let Some(st) = state {
                paint_state(
                    g,
                    a,
                    st,
                    bds.x(),
                    bds.y(),
                    50,
                    a.control_height() + 5,
                    bds.width() - 100,
                    bds.height() - 10 - a.control_height(),
                );
            }
        }
    }
}

fn draw_size(g: &mut dyn Graphics, a: &MemAttributes, bds: &Bounds) {
    let ty = if a.is_rom { "ROM " } else { "RAM " };
    g.draw_centered_text(
        &format!(
            "{}{} x {}",
            ty,
            size_label(a.addr_bits.width()),
            a.data_bits.width()
        ),
        bds.x() + (SYMBOL_WIDTH / 2) + 20,
        bds.y() + 6,
    );
}

fn draw_bidir(g: &mut dyn Graphics, x: i32, y: i32) {
    g.draw_polyline(&[x - 10, x, x, x - 10], &[y - 5, y - 5, y + 5, y + 5]);
    g.draw_polyline(&[x - 4, x - 8, x - 4], &[y + 2, y + 5, y + 8]);
    g.draw_polyline(&[x - 6, x - 2, x - 6], &[y - 8, y - 5, y - 2]);
}

fn draw_connections(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &MemAttributes,
    ps: &[(Location, PortType, BitWidth)],
) {
    let classic = a.classic;
    g.save();
    let font = g.font();
    g.set_stroke_width(4.0);
    let nr_of_bits = a.data_bits.width();
    let nr_of_data_ports = a.nr_data_in_ports().max(a.nr_data_out_ports());
    let comp = info.component_color;

    // Draw data input connections
    for i in 0..a.nr_data_in_ports() {
        let label = if !classic {
            String::new()
        } else if a.nr_data_in_ports() == 1 {
            "D".to_string()
        } else {
            format!("D{i}")
        };
        let idx = a.data_in_index(i) as usize;
        let (x, y) = at(info, ps[idx].0);
        if !classic {
            if nr_of_bits == 1 {
                g.set_stroke_width(2.0);
                if nr_of_data_ports > 1 {
                    let xs = [x, x + 4 + i * 4, x + 4 + i * 4, x + 20];
                    let ys = [y, y, y - (i + 1) * 6, y - (i + 1) * 6];
                    g.draw_polyline(&xs, &ys);
                } else {
                    g.draw_line(x, y, x + 20, y);
                }
                g.set_stroke_width(4.0);
            } else if i != 0 {
                if i == 3 && nr_of_bits == 2 {
                    g.draw_line(x, y, x + 4, y - 4);
                } else {
                    g.draw_line(x, y, x + 4, y + 4);
                }
            } else {
                let xs = [x + 5, x + 10, x + 20];
                let mut ys = [y + 5, y + 10, y + 10];
                g.set_stroke_width(2.0);
                g.set_font(Font { size: 7, ..font });
                g.set_color(comp);
                for j in 0..8.min(nr_of_bits) {
                    g.draw_polyline(&xs, &ys);
                    if nr_of_bits <= 8 {
                        g.draw_text(&j.to_string(), xs[2] - 3, ys[2] - 3, H_RIGHT, V_BASELINE);
                    }
                    ys[0] += 20;
                    ys[1] += 20;
                    ys[2] += 20;
                }
                g.set_color(BUS_COLOR);
                g.set_stroke_width(4.0);
                let xs = [x, x + 5, x + 5];
                let ys = [y, y + 5, y + 5 + 7.min(nr_of_bits - 1) * 20];
                g.draw_polyline(&xs, &ys);
            }
        }
        draw_port_label(g, info, ps[idx].0, idx, &label, Direction::East);
    }

    // Draw data output connections (& in/out)
    for i in 0..a.nr_data_out_ports() {
        let label = if !classic {
            String::new()
        } else if a.nr_data_out_ports() == 1 {
            "D".to_string()
        } else {
            format!("D{i}")
        };
        let idx = a.data_out_index(i) as usize;
        if !classic {
            let seperate = a.seperated_bus() || !a.contains(AttrId::DBus);
            let (x, y) = at(info, ps[idx].0);
            if nr_of_bits == 1 {
                g.set_stroke_width(2.0);
                if nr_of_data_ports > 1 {
                    let xs = [x, x - (i + 1) * 4, x - (i + 1) * 4, x - 20];
                    let ys = [y, y, y - (i + 1) * 6, y - (i + 1) * 6];
                    g.draw_polyline(&xs, &ys);
                } else {
                    g.draw_line(x, y, x - 20, y);
                }
                if !seperate && i == 0 {
                    draw_bidir(g, x - 20, y);
                }
                g.set_stroke_width(4.0);
            } else if i != 0 {
                if i == 3 && nr_of_bits == 2 {
                    g.draw_line(x - 4, y - 4, x, y);
                } else {
                    g.draw_line(x - 4, y + 4, x, y);
                }
            } else {
                let xs = [x - 5, x - 10, x - 20];
                let mut ys = [y + 5, y + 10, y + 10];
                g.set_stroke_width(2.0);
                g.set_font(Font { size: 7, ..font });
                g.set_color(comp);
                for j in 0..8.min(nr_of_bits) {
                    g.draw_polyline(&xs, &ys);
                    if nr_of_bits <= 8 {
                        g.draw_text(&j.to_string(), xs[2] + 3, ys[2] - 3, H_LEFT, V_BASELINE);
                    }
                    if !seperate {
                        draw_bidir(g, xs[2], ys[2]);
                    }
                    ys[0] += 20;
                    ys[1] += 20;
                    ys[2] += 20;
                }
                g.set_stroke_width(4.0);
                g.set_color(BUS_COLOR);
                let xs = [x, x - 5, x - 5];
                let ys = [y, y + 5, y + 5 + 7.min(nr_of_bits - 1) * 20];
                g.draw_polyline(&xs, &ys);
            }
        }
        draw_port_label(g, info, ps[idx].0, idx, &label, Direction::West);
    }

    for i in 0..a.nr_addr_ports() {
        let label = if !classic {
            String::new()
        } else if a.nr_addr_ports() == 1 {
            "A".to_string()
        } else {
            format!("A{i}")
        };
        let idx = a.addr_index(i) as usize;
        if !classic {
            let (x, y) = at(info, ps[idx].0);
            let xs = [x + 5, x + 10, x + 20];
            let mut ys = [y + 5, y + 10, y + 10];
            g.set_stroke_width(2.0);
            g.set_color(comp);
            g.draw_polyline(&xs, &ys);
            for j in 0..3 {
                ys[j as usize] += 20;
                if a.addr_bits.width() > 2 {
                    g.draw_line(x + 15, y + 13 + j * 6, x + 15, y + 15 + j * 6);
                }
            }
            g.draw_polyline(&xs, &ys);
            g.set_color(BUS_COLOR);
            g.set_stroke_width(4.0);
            g.draw_polyline(&[x, x + 5, x + 5], &[y, y + 5, y + 25]);
        }
        draw_port_label(g, info, ps[idx].0, idx, &label, Direction::East);
    }

    // draw controllblock connections
    g.set_color(comp);
    g.set_stroke_width(2.0);
    for i in 0..a.nr_oe_ports() {
        let label = if !classic {
            String::new()
        } else if a.nr_oe_ports() == 1 {
            "OE".to_string()
        } else {
            format!("OE{i}")
        };
        let idx = a.oe_index(i) as usize;
        if !classic {
            let (x, y) = at(info, ps[idx].0);
            g.draw_line(x, y, x + 20, y);
        }
        draw_port_label(g, info, ps[idx].0, idx, &label, Direction::East);
    }
    for i in 0..a.nr_we_ports() {
        let label = if !classic {
            String::new()
        } else if a.nr_we_ports() == 1 {
            "WE".to_string()
        } else {
            format!("WE{i}")
        };
        let idx = a.we_index(i) as usize;
        if !classic {
            let (x, y) = at(info, ps[idx].0);
            g.draw_line(x, y, x + 20, y);
        }
        draw_port_label(g, info, ps[idx].0, idx, &label, Direction::East);
    }
    for i in 0..a.nr_clk_ports() {
        let idx = a.clk_index(i) as usize;
        if !classic {
            let (x, y) = at(info, ps[idx].0);
            let mut xend = 20;
            if a.trigger == Trigger::Falling || a.trigger == Trigger::Low {
                xend -= 8;
                g.draw_oval(x + 12, y - 4, 8, 8);
            }
            g.draw_line(x, y, x + xend, y);
            if a.synchronous() {
                // drawClockSymbol(x + 20, y)
                g.set_stroke_width(2.0);
                g.draw_polyline(&[x + 20 + 1, x + 20 + 8, x + 20 + 1], &[y - 4, y, y + 4]);
                g.set_stroke_width(1.0);
            }
            draw_port(g, info, ps[idx].0, idx);
        } else if a.synchronous() {
            draw_clock(g, info, ps[idx].0, Direction::East);
        } else {
            let label = if a.nr_clk_ports() == 1 {
                "E".to_string()
            } else {
                format!("E{i}")
            };
            draw_port_label(g, info, ps[idx].0, idx, &label, Direction::East);
        }
    }
    for i in 0..a.nr_le_ports() {
        let label = if !classic {
            String::new()
        } else if a.nr_le_ports() == 1 {
            "LE".to_string()
        } else {
            format!("LE{i}")
        };
        let idx = a.le_index(i) as usize;
        if !classic {
            let (x, y) = at(info, ps[idx].0);
            g.draw_line(x, y, x + 20, y);
        }
        draw_port_label(g, info, ps[idx].0, idx, &label, Direction::East);
    }
    for i in 0..a.nr_be_ports() {
        let label = if !classic {
            String::new()
        } else if a.nr_be_ports() == 1 {
            "BE".to_string()
        } else {
            format!("BE{i}")
        };
        let idx = a.be_index(i) as usize;
        if !classic {
            let (x, y) = at(info, ps[idx].0);
            g.draw_line(x, y, x + 20, y);
        }
        draw_port_label(g, info, ps[idx].0, idx, &label, Direction::East);
    }
    for i in 0..a.nr_clr_ports() {
        let idx = a.clr_index(i) as usize;
        draw_port(g, info, ps[idx].0, idx);
    }
    g.restore();
}

fn draw_address(g: &mut dyn Graphics, xpos: i32, ypos: i32, nr_address_bits: i32) {
    g.set_stroke_width(1.0);
    g.draw_text("0", xpos + 22, ypos + 10, H_LEFT, V_CENTER);
    g.draw_text(
        &(nr_address_bits - 1).to_string(),
        xpos + 22,
        ypos + 30,
        H_LEFT,
        V_CENTER,
    );
    g.draw_text("A", xpos + 50, ypos + 20, H_LEFT, V_CENTER);
    g.draw_line(xpos + 40, ypos + 5, xpos + 45, ypos + 10);
    g.draw_line(xpos + 45, ypos + 10, xpos + 45, ypos + 17);
    g.draw_line(xpos + 45, ypos + 17, xpos + 48, ypos + 20);
    g.draw_line(xpos + 48, ypos + 20, xpos + 45, ypos + 23);
    g.draw_line(xpos + 45, ypos + 23, xpos + 45, ypos + 30);
    g.draw_line(xpos + 40, ypos + 35, xpos + 45, ypos + 30);
    let size = i64::from(1i32.wrapping_shl(nr_address_bits as u32)) - 1;
    let size = size.to_string();
    let str_size = g.string_width(&size);
    g.draw_line(xpos + 60, ypos + 20, xpos + 60 + str_size, ypos + 20);
    g.draw_text(
        "0",
        xpos + 60 + (str_size / 2),
        ypos + 19,
        H_CENTER,
        V_BOTTOM,
    );
    g.draw_text(
        &size,
        xpos + 60 + (str_size / 2),
        ypos + 21,
        H_CENTER,
        V_TOP,
    );
}

fn draw_control_block(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &MemAttributes,
    ps: &[(Location, PortType, BitWidth)],
    bds: &Bounds,
) {
    g.save();
    let (x, y) = (bds.x(), bds.y());
    let ch = a.control_height();
    let xs = [
        x + 30,
        x + 30,
        x + 20,
        x + 20,
        x + SYMBOL_WIDTH + 20,
        x + SYMBOL_WIDTH + 20,
        x + SYMBOL_WIDTH + 10,
        x + SYMBOL_WIDTH + 10,
    ];
    let ys = [
        y + ch,
        y + ch - 10,
        y + ch - 10,
        y,
        y,
        y + ch - 10,
        y + ch - 10,
        y + ch,
    ];
    g.set_stroke_width(2.0);
    g.draw_polyline(&xs, &ys);

    // address text
    for i in 0..a.nr_addr_ports() {
        let (lx, ly) = at(info, ps[a.addr_index(i) as usize].0);
        draw_address(g, lx, ly, a.addr_bits.width());
    }
    let mut cidx = 1;
    for i in 0..a.nr_clk_ports() {
        let (lx, ly) = at(info, ps[a.clk_index(i) as usize].0);
        let label = format!("{}{}", if a.synchronous() { "C" } else { "E" }, cidx);
        cidx += 1;
        g.draw_string(&label, lx + 33, ly + 5);
    }
    for i in 0..a.nr_oe_ports() {
        let (lx, ly) = at(info, ps[a.oe_index(i) as usize].0);
        let label = format!("M{cidx} [Output enable]");
        cidx += 1;
        g.draw_string(&label, lx + 33, ly + 5);
    }
    for i in 0..a.nr_we_ports() {
        let (lx, ly) = at(info, ps[a.we_index(i) as usize].0);
        let label = format!("M{cidx} [Write enable]");
        cidx += 1;
        g.draw_string(&label, lx + 33, ly + 5);
    }
    for i in 0..a.nr_le_ports() {
        let (lx, ly) = at(info, ps[a.le_index(i) as usize].0);
        let label = format!("M{cidx} [Line enable {i}]");
        cidx += 1;
        g.draw_string(&label, lx + 33, ly + 5);
    }
    for i in 0..a.nr_be_ports() {
        let (lx, ly) = at(info, ps[a.be_index(i) as usize].0);
        let label = format!("M{cidx} [Byte enable {i}]");
        cidx += 1;
        g.draw_string(&label, lx + 33, ly + 5);
    }
    g.restore();
}

fn draw_data_blocks(g: &mut dyn Graphics, a: &MemAttributes, bds: &Bounds) {
    g.save();
    let x = bds.x() + 20;
    let mut y = bds.y() + a.control_height();
    let width = SYMBOL_WIDTH;
    let height = 20;
    let font = g.font();
    g.set_font(Font { size: 9, ..font });
    let nr_of_bits = a.data_bits.width();
    let mut dout_label = String::from("A");
    let mut din_label = String::from("A");
    let mut cidx = 1;
    let async_ = !a.synchronous() || (a.contains(AttrId::AsyncRead) && a.async_read);
    let draw_din = a.contains(AttrId::DBus);
    let seperate = a.seperated_bus() || !draw_din;
    for _ in 0..a.nr_clk_ports() {
        if !async_ {
            dout_label.push_str(&format!(",{cidx}"));
        }
        din_label.push_str(&format!(",{cidx}"));
        cidx += 1;
    }
    for _ in 0..a.nr_oe_ports() {
        dout_label.push_str(&format!(",{cidx}"));
        cidx += 1;
    }
    for _ in 0..a.nr_we_ports() {
        din_label.push_str(&format!(",{cidx}"));
        cidx += 1;
    }
    for _ in 0..a.nr_le_ports() {
        din_label.push_str(&format!(",{cidx}"));
        cidx += 1;
    }
    let append_be = a.nr_be_ports() > 0;
    let d_label = if seperate { "" } else { "D" };
    for i in 0..nr_of_bits.min(8) {
        g.set_stroke_width(2.0);
        g.draw_rect(x, y, width, height);
        g.set_stroke_width(1.0);
        g.draw_text(
            &dout_label,
            x - (if seperate { 3 } else { 10 }) + SYMBOL_WIDTH,
            y + (if seperate { 10 } else { 5 }),
            H_RIGHT,
            V_CENTER,
        );
        if !seperate {
            let xs = [
                x - 8 + SYMBOL_WIDTH,
                x - 5 + SYMBOL_WIDTH,
                x - 2 + SYMBOL_WIDTH,
            ];
            let ys = [y + 5, y + 8, y + 5];
            g.draw_polygon(&xs, &ys);
        }
        let mut be_index = String::new();
        if append_be {
            be_index = format!(",{}", cidx + (i >> 3));
        }
        if draw_din {
            g.draw_text(
                &format!("{din_label}{be_index}{d_label}"),
                x + if seperate { 3 } else { SYMBOL_WIDTH - 3 },
                y + if seperate { 10 } else { 13 },
                if seperate { H_LEFT } else { H_RIGHT },
                V_CENTER,
            );
        }
        y += 20;
    }
    g.restore();
}

/// `MemState.paint` (display parameters cached in the state).
#[allow(clippy::too_many_arguments)]
fn paint_state(
    g: &mut dyn Graphics,
    a: &MemAttributes,
    st: &MemState,
    left_x: i32,
    top_y: i32,
    offset_x: i32,
    offset_y: i32,
    display_width: i32,
    display_height: i32,
) {
    let contents: &MemContents = match &st.contents {
        Some(c) => c,
        None => &a.contents,
    };
    let nr_items_to_highlight = a.nr_to_highlight();
    let addr_bits = contents.log_length();
    let data_bits = contents.width();
    let window = (offset_x, offset_y, display_width, display_height);
    let mut p = st.params.get();
    let metrics_changed = |p: &Params, g: &dyn Graphics| {
        p.char_height != g.font_height()
            || p.addr_block_size != ((g.string_width(&to_hex_string(addr_bits, 0)) + 9) / 10) * 10
            || p.data_size != g.string_width(&format!("{} ", to_hex_string(data_bits, 0)))
            || p.space_size != g.string_width(" ")
    };
    if st.recalc.get() || p.window != window || metrics_changed(&p, g) {
        // calculateDisplayParameters
        st.recalc.set(false);
        p = Params {
            window,
            ..Params::default()
        };
        p.addr_block_size = ((g.string_width(&to_hex_string(addr_bits, 0)) + 9) / 10) * 10;
        p.data_size = g.string_width(&format!("{} ", to_hex_string(data_bits, 0)));
        p.space_size = g.string_width(" ");
        p.nr_symbols = (display_width - p.addr_block_size) / p.data_size;
        if p.nr_symbols == 0 {
            p.nr_symbols += 1;
        }
        if p.nr_symbols > 3 && p.nr_symbols % 2 != 0 {
            p.nr_symbols -= 1;
        }
        p.nr_lines = display_height / (g.font_height() + 2);
        if p.nr_lines == 0 {
            p.nr_lines = 1;
        }
        let mut total_showable = p.nr_symbols * p.nr_lines;
        let total_entries = 1i32.wrapping_shl(addr_bits as u32);
        while total_showable > (total_entries + p.nr_symbols - 1) {
            p.nr_lines -= 1;
            total_showable -= p.nr_symbols;
        }
        if p.nr_lines == 0 {
            p.nr_lines = 1;
            p.nr_symbols = total_entries;
        }
        p.data_block_size = p.nr_symbols * p.data_size;
        let total_width = p.addr_block_size + p.data_block_size;
        p.x_offset = offset_x + (display_width / 2) - (total_width / 2);
        p.char_height = g.font_height();
        p.y_offset = offset_y;
        st.params.set(p);
    }
    let block_height = p.nr_lines * (p.char_height + 2);
    let total_entries = 1i32.wrapping_shl(addr_bits as u32);
    g.set_color(Color::from_rgb(0xC0C0C0)); // LIGHT_GRAY
    g.fill_rect(
        left_x + p.x_offset,
        top_y + p.y_offset,
        p.data_block_size + p.addr_block_size,
        block_height,
    );
    g.set_color(Color::from_rgb(0x404040)); // DARK_GRAY
    g.draw_rect(
        left_x + p.x_offset + p.addr_block_size,
        top_y + p.y_offset,
        p.data_block_size,
        block_height,
    );
    g.set_color(Color::BLACK);
    // draw the addresses
    let mut addr = st.cur_scroll.get() as i32;
    if addr + (p.nr_lines * p.nr_symbols) > total_entries {
        addr = total_entries - (p.nr_lines * p.nr_symbols);
        if addr < 0 {
            addr = 0;
        }
        st.cur_scroll.set(i64::from(addr));
    }
    // draw the contents
    let first_y_off = p.y_offset + (p.char_height / 2) + 1;
    let first_x_off =
        p.x_offset + p.addr_block_size + (p.space_size / 2) + ((p.data_size - p.space_size) / 2);
    let firsty = top_y + first_y_off;
    let yinc = p.char_height + 2;
    let firstx = left_x + first_x_off;
    for i in 0..p.nr_lines {
        g.draw_text(
            &to_hex_string(addr_bits, i64::from(addr)),
            left_x + p.x_offset + (p.addr_block_size / 2),
            firsty + i * yinc,
            H_CENTER,
            V_CENTER,
        );
        for j in 0..p.nr_symbols {
            let value = contents.get(i64::from(addr + j));
            // MemState.isValidAddr uses the contents' own address width
            if ((i64::from(addr + j) as u64) >> (addr_bits as u32 & 63)) == 0 {
                let a_j = i64::from(addr + j);
                let high =
                    a_j >= st.cur_addr && a_j < st.cur_addr + i64::from(nr_items_to_highlight);
                let s = to_hex_string(data_bits, value);
                if high {
                    // getDataBound(leftX, topY, i, j)
                    let bx = left_x + first_x_off + j * p.data_size - (p.data_size / 2) - 1;
                    let by = top_y + first_y_off + i * yinc - (p.char_height / 2) - 1;
                    g.set_color(Color::from_rgb(0x404040));
                    g.fill_rect(bx, by, p.data_size + 2, yinc);
                    g.set_color(Color::WHITE);
                    g.draw_text(
                        &s,
                        firstx + j * p.data_size,
                        firsty + i * yinc,
                        H_CENTER,
                        V_CENTER,
                    );
                    g.set_color(Color::BLACK);
                } else {
                    g.draw_text(
                        &s,
                        firstx + j * p.data_size,
                        firsty + i * yinc,
                        H_CENTER,
                        V_CENTER,
                    );
                }
            }
        }
        addr += p.nr_symbols;
    }
}
