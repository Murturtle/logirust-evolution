//! Port of `std.plexers`: `Multiplexer`, `Demultiplexer`, `Decoder` (+ `PlexersLibrary` helpers).
//!
//! NOTE: PriorityEncoder and BitSelector are not ported yet.

use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE};
use crate::std::gates::{draw_ports, PaintInfo};
use crate::version::LogisimVersion;

/// `PlexersLibrary.DELAY`
pub const DELAY: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlexKind {
    Mux,
    Demux,
    Decoder,
}

impl PlexKind {
    pub const ALL: [PlexKind; 3] = [PlexKind::Mux, PlexKind::Demux, PlexKind::Decoder];

    /// `_ID` / factory name.
    pub fn name(self) -> &'static str {
        match self {
            PlexKind::Mux => "Multiplexer",
            PlexKind::Demux => "Demultiplexer",
            PlexKind::Decoder => "Decoder",
        }
    }

    pub fn display_key(self) -> &'static str {
        match self {
            PlexKind::Mux => "multiplexerComponent",
            PlexKind::Demux => "demultiplexerComponent",
            PlexKind::Decoder => "decoderComponent",
        }
    }
}

/// The attribute set of the three plexers (each uses a subset).
#[derive(Clone, Debug, PartialEq)]
pub struct PlexerAttributes {
    pub facing: Direction,
    /// `PlexersLibrary.ATTR_SIZE` (Multiplexer only): true = wide.
    pub wide: bool,
    /// `StdAttr.SELECT_LOC`: true = top/right (`SELECT_TOP_RIGHT`).
    pub select_top_right: bool,
    /// `PlexersLibrary.ATTR_SELECT` (1..=8)
    pub select: BitWidth,
    /// `StdAttr.WIDTH` (Multiplexer and Demultiplexer)
    pub width: BitWidth,
    /// `PlexersLibrary.ATTR_TRISTATE` (Demultiplexer and Decoder)
    pub tristate: bool,
    /// `ATTR_DISABLED`: true = `DISABLED_ZERO`, false = `DISABLED_FLOATING`.
    pub disabled_zero: bool,
    pub enable: bool,
}

impl PlexerAttributes {
    /// The factory's default attribute values for a newly created component.
    pub fn new(kind: PlexKind) -> Self {
        PlexerAttributes {
            facing: Direction::East,
            wide: true,
            select_top_right: false,
            select: BitWidth::create(1),
            width: BitWidth::ONE,
            tristate: false,
            disabled_zero: true,
            // Decoder: `Boolean.TRUE`; Multiplexer/Demultiplexer: `DEFAULT_ENABLE` = FALSE.
            enable: kind == PlexKind::Decoder,
        }
    }

    /// `getDefaultAttributeValue(ATTR_ENABLE, ver)` for a file written by `ver`; used by the
    /// loader for a missing `enable` attribute.
    pub fn default_enable_for_version(kind: PlexKind, ver: &LogisimVersion) -> bool {
        match kind {
            // `ver.compareTo(new LogisimVersion(3, 6, 1)) <= 0`
            PlexKind::Mux | PlexKind::Demux => ver.compare_to(&LogisimVersion::new(3, 6, 1)) <= 0,
            // `ver.compareTo(new LogisimVersion(2, 6, 4)) >= 0`
            PlexKind::Decoder => ver.compare_to(&LogisimVersion::new(2, 6, 4)) >= 0,
        }
    }

    pub fn inputs(&self) -> i32 {
        1i32.wrapping_shl(self.select.width() as u32)
    }
}

/// `PlexersLibrary.contains`
pub fn plexers_contains(loc: Location, bds: Bounds, facing: Direction) -> bool {
    if bds.contains_err(loc, 1) {
        let (x, y) = (loc.x(), loc.y());
        let x0 = bds.x();
        let x1 = x0 + bds.width();
        let y0 = bds.y();
        let y1 = y0 + bds.height();
        if facing == Direction::North || facing == Direction::South {
            if x < x0 + 5 || x > x1 - 5 {
                if facing == Direction::South {
                    y < y0 + 5
                } else {
                    y > y1 - 5
                }
            } else {
                true
            }
        } else if y < y0 + 5 || y > y1 - 5 {
            if facing == Direction::East {
                x < x0 + 5
            } else {
                x > x1 - 5
            }
        } else {
            true
        }
    } else {
        false
    }
}

/// `Demultiplexer.contains` / `Decoder.contains` (relative location). The Multiplexer keeps the
/// default bounds test.
pub fn contains(kind: PlexKind, a: &PlexerAttributes, rel: Location) -> bool {
    match kind {
        PlexKind::Mux => offset_bounds(kind, a).contains_err(rel, 0),
        _ => plexers_contains(rel, offset_bounds(kind, a), a.facing.reverse()),
    }
}

pub fn offset_bounds(kind: PlexKind, a: &PlexerAttributes) -> Bounds {
    match kind {
        PlexKind::Mux => {
            let wide = a.wide;
            let dir = a.facing;
            let inputs = a.inputs();
            if inputs == 2 {
                let w = if wide { 30 } else { 20 };
                Bounds::create(-w, -20, w, 40).rotate(Direction::East, dir, 0, 0)
            } else {
                let w = if wide { 40 } else { 20 };
                let length_adjust = if wide { 0 } else { -5 };
                let mut offs = -(inputs / 2) * 10 - 10;
                let length = inputs * 10 + 20 + length_adjust;
                if !wide && (dir == Direction::South || dir == Direction::West) {
                    offs += 5;
                }
                Bounds::create(-w, offs, w, length).rotate(Direction::East, dir, 0, 0)
            }
        }
        PlexKind::Demux => {
            let outputs = a.inputs();
            let bds = if outputs == 2 {
                Bounds::create(0, -25, 30, 50)
            } else {
                Bounds::create(0, -(outputs / 2) * 10 - 10, 40, outputs * 10 + 20)
            };
            bds.rotate(Direction::East, a.facing, 0, 0)
        }
        PlexKind::Decoder => {
            let outputs = a.inputs();
            let mut reversed = a.facing == Direction::West || a.facing == Direction::North;
            if a.select_top_right {
                reversed = !reversed;
            }
            let bds = if outputs == 2 {
                let y = if reversed { 0 } else { -40 };
                Bounds::create(-20, y - 5, 30, 40 + 10)
            } else {
                let x = -20;
                let y = if reversed { -10 } else { -(outputs * 10 + 10) };
                Bounds::create(x, y, 40, outputs * 10 + 20)
            };
            bds.rotate(Direction::East, a.facing, 0, 0)
        }
    }
}

/// One port: offset, input?, width.
pub type PlexPort = (Location, bool, BitWidth);

fn loc(x: i32, y: i32) -> Location {
    Location::create(x, y, true)
}

/// `updatePorts`: the port list in Java order.
pub fn ports(kind: PlexKind, a: &PlexerAttributes) -> Vec<PlexPort> {
    match kind {
        PlexKind::Mux => mux_ports(a),
        PlexKind::Demux => demux_ports(a),
        PlexKind::Decoder => decoder_ports(a),
    }
}

fn mux_ports(a: &PlexerAttributes) -> Vec<PlexPort> {
    let wide = a.wide;
    let dir = a.facing;
    let vertical = dir != Direction::North && dir != Direction::South;
    let bot_left = !a.select_top_right;
    let sel_mult = if bot_left { 1 } else { -1 };
    let data = a.width;
    let select = a.select;
    let enable = a.enable;
    let inputs = a.inputs();
    let mut ps: Vec<PlexPort> = Vec::new();
    let mut sel;
    if inputs == 2 {
        let w = if !wide { 20 } else { 30 };
        let s = if !wide { 10 } else { 20 };
        let (end0, end1);
        if dir == Direction::West {
            end0 = loc(w, -10);
            end1 = loc(w, 10);
            sel = loc(s, sel_mult * 20);
        } else if dir == Direction::North {
            end0 = loc(-10, w);
            end1 = loc(10, w);
            sel = loc(sel_mult * -20, s);
        } else if dir == Direction::South {
            end0 = loc(-10, -w);
            end1 = loc(10, -w);
            sel = loc(sel_mult * -20, -s);
        } else {
            end0 = loc(-w, -10);
            end1 = loc(-w, 10);
            sel = loc(-s, sel_mult * 20);
        }
        ps.push((end0, true, data));
        ps.push((end1, true, data));
    } else {
        let w = if !wide { 20 } else { 40 };
        let s = if !wide { 10 } else { 20 };
        let mut dx = -(inputs / 2) * 10;
        let mut ddx = 10;
        let mut dy = -(inputs / 2) * 10;
        let mut ddy = 10;
        if dir == Direction::West {
            dx = w;
            ddx = 0;
            sel = loc(s, sel_mult * (dy + 10 * inputs));
        } else if dir == Direction::North {
            dy = w;
            ddy = 0;
            sel = loc(sel_mult * dx, s);
        } else if dir == Direction::South {
            dy = -w;
            ddy = 0;
            sel = loc(sel_mult * dx, -s);
        } else {
            dx = -w;
            ddx = 0;
            sel = loc(-s, sel_mult * (dy + 10 * inputs));
        }
        for _ in 0..inputs {
            ps.push((loc(dx, dy), true, data));
            dx += ddx;
            dy += ddy;
        }
    }
    if !wide && !vertical && bot_left && inputs > 2 {
        sel = sel.translate(-10, 0); // left side, adjust selector left
    } else if !wide && vertical && !bot_left && inputs > 2 {
        sel = sel.translate(0, -10); // top side, adjust selector up
    }
    let en = sel.translate_dir(dir, 10);
    ps.push((sel, true, select));
    if enable {
        ps.push((en, true, BitWidth::ONE));
    }
    ps.push((loc(0, 0), false, data));
    ps
}

fn demux_ports(a: &PlexerAttributes) -> Vec<PlexPort> {
    let facing = a.facing;
    let data = a.width;
    let select = a.select;
    let enable = a.enable;
    let outputs = a.inputs();
    let sel_mult = if a.select_top_right { -1 } else { 1 };
    let mut ps: Vec<PlexPort> = Vec::new();
    let sel;
    if outputs == 2 {
        let (end0, end1);
        if facing == Direction::West {
            end0 = loc(-30, -10);
            end1 = loc(-30, 10);
            sel = loc(-20, sel_mult * 20);
        } else if facing == Direction::North {
            end0 = loc(-10, -30);
            end1 = loc(10, -30);
            sel = loc(sel_mult * -20, -20);
        } else if facing == Direction::South {
            end0 = loc(-10, 30);
            end1 = loc(10, 30);
            sel = loc(sel_mult * -20, 20);
        } else {
            end0 = loc(30, -10);
            end1 = loc(30, 10);
            sel = loc(20, sel_mult * 20);
        }
        ps.push((end0, false, data));
        ps.push((end1, false, data));
    } else {
        let mut dx = -(outputs / 2) * 10;
        let mut ddx = 10;
        let mut dy = dx;
        let mut ddy = 10;
        if facing == Direction::West {
            dx = -40;
            ddx = 0;
            sel = loc(-20, sel_mult * (dy + 10 * outputs));
        } else if facing == Direction::North {
            dy = -40;
            ddy = 0;
            sel = loc(sel_mult * dx, -20);
        } else if facing == Direction::South {
            dy = 40;
            ddy = 0;
            sel = loc(sel_mult * dx, 20);
        } else {
            dx = 40;
            ddx = 0;
            sel = loc(20, sel_mult * (dy + 10 * outputs));
        }
        for _ in 0..outputs {
            ps.push((loc(dx, dy), false, data));
            dx += ddx;
            dy += ddy;
        }
    }
    let en = sel.translate_dir(facing, -10);
    ps.push((sel, true, select));
    if enable {
        ps.push((en, true, BitWidth::ONE));
    }
    ps.push((loc(0, 0), true, data));
    ps
}

fn decoder_ports(a: &PlexerAttributes) -> Vec<PlexPort> {
    let facing = a.facing;
    let select = a.select;
    let enable = a.enable;
    let outputs = a.inputs();
    let top_right = a.select_top_right;
    let mut ps: Vec<PlexPort> = Vec::new();
    if outputs == 2 {
        let (end0, end1);
        if facing == Direction::North || facing == Direction::South {
            let y = if facing == Direction::North { -10 } else { 10 };
            if top_right {
                end0 = loc(-30, y);
                end1 = loc(-10, y);
            } else {
                end0 = loc(10, y);
                end1 = loc(30, y);
            }
        } else {
            let x = if facing == Direction::West { -10 } else { 10 };
            if top_right {
                end0 = loc(x, 10);
                end1 = loc(x, 30);
            } else {
                end0 = loc(x, -30);
                end1 = loc(x, -10);
            }
        }
        ps.push((end0, false, BitWidth::ONE));
        ps.push((end1, false, BitWidth::ONE));
    } else {
        let (mut dx, ddx, mut dy, ddy);
        if facing == Direction::North || facing == Direction::South {
            dy = if facing == Direction::North { -20 } else { 20 };
            ddy = 0;
            dx = if top_right { -10 * outputs } else { 0 };
            ddx = 10;
        } else {
            dx = if facing == Direction::West { -20 } else { 20 };
            ddx = 0;
            dy = if top_right { 0 } else { -10 * outputs };
            ddy = 10;
        }
        for _ in 0..outputs {
            ps.push((loc(dx, dy), false, BitWidth::ONE));
            dx += ddx;
            dy += ddy;
        }
    }
    let en = loc(0, 0).translate_dir(facing, -10);
    ps.push((loc(0, 0), true, select));
    if enable {
        ps.push((en, true, BitWidth::ONE));
    }
    ps
}

/// `propagate`: returns `(port index, value)` pairs to drive with [`DELAY`], in Java order.
/// `port(i)` reads a port value; `enable_connected` is `state.isPortConnected(inputs + 1)`.
pub fn propagate(
    kind: PlexKind,
    a: &PlexerAttributes,
    port: &dyn Fn(usize) -> Value,
    enable_connected: bool,
) -> Vec<(usize, Value)> {
    let mut out = Vec::new();
    propagate_into(kind, a, port, enable_connected, &mut out);
    out
}

/// [`propagate`] appending to `out` (no allocation per call; fast mode).
pub fn propagate_into(
    kind: PlexKind,
    a: &PlexerAttributes,
    port: &dyn Fn(usize) -> Value,
    enable_connected: bool,
    out: &mut Vec<(usize, Value)>,
) {
    let inputs = a.inputs() as usize;
    let enable = a.enable;
    let data = if kind == PlexKind::Decoder {
        BitWidth::ONE
    } else {
        a.width
    };
    let en = if enable {
        port(inputs + 1)
    } else {
        Value::TRUE
    };
    match kind {
        PlexKind::Mux => out.push(mux_output(a, port, enable_connected)),
        PlexKind::Demux | PlexKind::Decoder => {
            let mut others = if kind == PlexKind::Decoder {
                if a.tristate {
                    Value::UNKNOWN
                } else {
                    Value::FALSE
                }
            } else if a.tristate {
                Value::create_unknown(data)
            } else {
                Value::create_known(data, 0)
            };
            let mut out_index: i32 = -1;
            let mut sel_out: Option<Value> = None;
            if en == Value::FALSE {
                let base = if a.disabled_zero {
                    Value::FALSE
                } else {
                    Value::UNKNOWN
                };
                others = Value::repeat(base, data.width());
            } else if en == Value::ERROR && enable_connected {
                others = Value::create_error(data);
            } else {
                let sel = port(inputs);
                if sel.is_fully_defined() {
                    out_index = sel.to_long_value() as i32;
                    sel_out = Some(if kind == PlexKind::Decoder {
                        Value::TRUE
                    } else {
                        port(inputs + if enable { 2 } else { 1 })
                    });
                } else if sel.is_error_value() {
                    others = Value::create_error(data);
                } else {
                    others = Value::create_unknown(data);
                }
            }
            for i in 0..inputs {
                let v = if i as i32 == out_index {
                    sel_out.unwrap()
                } else {
                    others
                };
                out.push((i, v));
            }
        }
    }
}

/// The Multiplexer branch of [`propagate`]: (output port, value), without allocating.
pub fn mux_output(
    a: &PlexerAttributes,
    port: &dyn Fn(usize) -> Value,
    enable_connected: bool,
) -> (usize, Value) {
    let inputs = a.inputs() as usize;
    let enable = a.enable;
    let data = a.width;
    let en = if enable {
        port(inputs + 1)
    } else {
        Value::TRUE
    };
    let out;
    if en == Value::FALSE {
        let base = if a.disabled_zero {
            Value::FALSE
        } else {
            Value::UNKNOWN
        };
        out = Value::repeat(base, data.width());
    } else if en == Value::ERROR && enable_connected {
        out = Value::create_error(data);
    } else {
        let sel = port(inputs);
        if sel.is_fully_defined() {
            let idx = sel.to_long_value() as i32;
            // Java would throw ArrayIndexOutOfBounds for a select value wider than the
            // attribute (mismatched widths); the port read is clamped instead.
            out = if idx >= 0 && (idx as usize) < inputs {
                port(idx as usize)
            } else {
                Value::create_error(data)
            };
        } else if sel.is_error_value() {
            out = Value::create_error(data);
        } else {
            out = Value::create_unknown(data);
        }
    }
    (inputs + if enable { 2 } else { 1 }, out)
}

// ---- painting ----

/// `PlexersLibrary.drawTrapezoid`
pub(crate) fn draw_trapezoid(g: &mut dyn Graphics, bds: Bounds, facing: Direction, lean: i32) {
    let wid = bds.width();
    let ht = bds.height();
    let x0 = bds.x();
    let x1 = x0 + wid;
    let y0 = bds.y();
    let y1 = y0 + ht;
    let mut xp = [x0, x1, x1, x0];
    let mut yp = [y0, y0, y1, y1];
    if facing == Direction::West {
        yp[0] += lean;
        yp[3] -= lean;
    } else if facing == Direction::North {
        xp[0] += lean;
        xp[1] -= lean;
    } else if facing == Direction::South {
        xp[2] -= lean;
        xp[3] += lean;
    } else {
        yp[1] += lean;
        yp[2] -= lean;
    }
    g.set_stroke_width(2.0);
    g.draw_polygon(&xp, &yp);
}

/// `Multiplexer.drawSelectCircle`
fn draw_select_circle(g: &mut dyn Graphics, bds: Bounds, l: Location) {
    if bds.height().min(bds.width()) <= 20 {
        return; // no dot for narrow mode
    }
    let loc_delta = if bds.height().max(bds.width()) <= 50 {
        8
    } else {
        6
    };
    // QUIRK (kept): the `loc.translate(+-4, ...)` statements in the Java discard their result.
    let circ = if bds.height() >= bds.width() {
        // vertically oriented
        if l.y() < bds.y() + bds.height() / 2 {
            l.translate(0, loc_delta)
        } else {
            l.translate(0, -loc_delta)
        }
    } else if l.x() < bds.x() + bds.width() / 2 {
        l.translate(loc_delta, 0)
    } else {
        l.translate(-loc_delta, 0)
    };
    g.set_color(Color::from_rgb(0xC0C0C0)); // Color.LIGHT_GRAY
    g.fill_oval(circ.x() - 3, circ.y() - 3, 6, 6);
}

fn abs_port(info: &PaintInfo, off: Location) -> Location {
    info.loc.translate(off.x(), off.y())
}

fn set_state_color(g: &mut dyn Graphics, info: &PaintInfo, i: usize) {
    if info.show_state {
        g.set_color(info.port_values[i].color());
    }
}

/// The 2-input / generic lean helpers shared by the ghost and instance painters.
fn demux_like_trapezoid(g: &mut dyn Graphics, bds: Bounds, facing: Direction, select_bits: i32) {
    if select_bits == 1 {
        if facing == Direction::East || facing == Direction::West {
            draw_trapezoid(
                g,
                Bounds::create(bds.x(), bds.y() + 5, bds.width(), bds.height() - 10),
                facing.reverse(),
                10,
            );
        } else {
            draw_trapezoid(
                g,
                Bounds::create(bds.x() + 5, bds.y(), bds.width() - 10, bds.height()),
                facing.reverse(),
                10,
            );
        }
    } else {
        draw_trapezoid(g, bds, facing.reverse(), 20);
    }
}

pub fn paint_ghost(g: &mut dyn Graphics, info: &PaintInfo, kind: PlexKind, a: &PlexerAttributes) {
    let bds = offset_bounds(kind, a).translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    match kind {
        PlexKind::Mux => {
            let lean = if a.select.width() == 1 {
                if !a.wide {
                    7
                } else {
                    10
                }
            } else if !a.wide {
                10
            } else {
                20
            };
            draw_trapezoid(g, bds, a.facing, lean);
        }
        _ => demux_like_trapezoid(g, bds, a.facing, a.select.width()),
    }
}

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, kind: PlexKind, a: &PlexerAttributes) {
    let bds = offset_bounds(kind, a).translate(info.loc.x(), info.loc.y());
    let offs: Vec<Location> = ports(kind, a).into_iter().map(|p| p.0).collect();
    let facing = a.facing;
    let n = a.inputs();
    let enable = a.enable;
    let sel_port = n as usize;
    g.set_stroke_width(3.0);
    if kind == PlexKind::Mux {
        let wide = a.wide;
        let vertical = facing != Direction::North && facing != Direction::South;
        let sel_mult = if !a.select_top_right { 1 } else { -1 };
        let oddside = vertical == (sel_mult < 0);
        let (dx, dy);
        if wide {
            dx = if vertical { 0 } else { -2 * sel_mult };
            dy = if vertical { 2 * sel_mult } else { 0 };
        } else if vertical {
            dx = if facing == Direction::East { 1 } else { -1 };
            dy = 2 * sel_mult;
        } else {
            dx = -2 * sel_mult;
            dy = if facing == Direction::South { 1 } else { -1 };
        }
        if n == 2 || (!wide && oddside) {
            // draw select wire
            let pt = abs_port(info, offs[sel_port]);
            set_state_color(g, info, sel_port);
            let len = if wide { 2 } else { 1 };
            g.draw_line(pt.x() - len * dx, pt.y() - len * dy, pt.x(), pt.y());
        }
        if enable {
            let en = abs_port(info, offs[sel_port + 1]);
            set_state_color(g, info, sel_port + 1);
            let len = if n == 2 {
                3
            } else if wide {
                2
            } else if oddside {
                4
            } else {
                2
            };
            g.draw_line(en.x() - len * dx, en.y() - len * dy, en.x(), en.y());
        }
        g.set_stroke_width(1.0);
        draw_select_circle(g, bds, abs_port(info, offs[sel_port]));
        let (x0, y0, halign);
        if facing == Direction::West {
            x0 = bds.x() + bds.width() - 3;
            y0 = bds.y() + 15;
            halign = H_RIGHT;
        } else if facing == Direction::North {
            x0 = bds.x() + 10;
            y0 = bds.y() + bds.height() - 2;
            halign = H_CENTER;
        } else if facing == Direction::South {
            x0 = bds.x() + 10;
            y0 = bds.y() + 12;
            halign = H_CENTER;
        } else {
            x0 = bds.x() + 3;
            y0 = bds.y() + 15;
            halign = H_LEFT;
        }
        g.set_color(Color::from_rgb(0x808080)); // Color.GRAY
        g.draw_text("0", x0, y0, halign, V_BASELINE);
        g.set_color(info.component_color);
        let lean = if n == 2 {
            if !wide {
                7
            } else {
                10
            }
        } else if !wide {
            10
        } else {
            20
        };
        draw_trapezoid(g, bds, facing, lean);
        if wide {
            g.draw_centered_text("MUX", bds.x() + bds.width() / 2, bds.y() + bds.height() / 2);
        }
        draw_ports(g, info, &offs);
        return;
    }

    // Demultiplexer / Decoder
    let sel_mult = if a.select_top_right { -1 } else { 1 };
    let vertical = facing == Direction::North || facing == Direction::South;
    let dx = if vertical { sel_mult } else { 0 };
    let dy = if vertical { 0 } else { -sel_mult };
    if n == 2 {
        // draw select wire
        let pt = abs_port(info, offs[sel_port]);
        set_state_color(g, info, sel_port);
        g.draw_line(pt.x(), pt.y(), pt.x() + 2 * dx, pt.y() + 2 * dy);
    }
    if enable {
        let en = abs_port(info, offs[sel_port + 1]);
        let len = if n == 2 { 6 } else { 4 };
        set_state_color(g, info, sel_port + 1);
        g.draw_line(en.x(), en.y(), en.x() + len * dx, en.y() + len * dy);
    }
    g.set_stroke_width(1.0);
    draw_select_circle(g, bds, abs_port(info, offs[sel_port]));
    let (x0, y0, halign);
    let two = if n == 2 { 5 } else { 0 };
    if facing == Direction::West {
        x0 = 3;
        y0 = 15 + two;
        halign = H_LEFT;
    } else if facing == Direction::North {
        x0 = 10 + two;
        y0 = 15;
        halign = H_CENTER;
    } else if facing == Direction::South {
        x0 = 10 + two;
        y0 = bds.height() - 3;
        halign = H_CENTER;
    } else {
        x0 = bds.width() - 3;
        y0 = 15 + two;
        halign = H_RIGHT;
    }
    g.set_color(Color::from_rgb(0x808080));
    g.draw_text("0", bds.x() + x0, bds.y() + y0, halign, V_BASELINE);
    g.set_color(info.component_color);
    demux_like_trapezoid(g, bds, facing, a.select.width());
    let label = if kind == PlexKind::Demux {
        "DMX"
    } else {
        "Decd"
    };
    g.draw_centered_text(label, bds.x() + bds.width() / 2, bds.y() + bds.height() / 2);
    draw_ports(g, info, &offs);
}
