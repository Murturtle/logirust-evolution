//! Port of `circuit.Splitter`, `SplitterAttributes`, `SplitterParameters`, `SplitterPainter`.

use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_LEFT, H_RIGHT, V_BASELINE, V_TOP};

pub const SPLITTER_NAME: &str = "Splitter";
/// `Wire.WIDTH + 2`, `Wire.WIDTH + 4`
const SPINE_WIDTH: i32 = 5;
const SPINE_DOT: i32 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appear {
    Left,
    Right,
    Center,
    Legacy,
}

impl Appear {
    pub fn name(self) -> &'static str {
        match self {
            Appear::Left => "left",
            Appear::Right => "right",
            Appear::Center => "center",
            Appear::Legacy => "legacy",
        }
    }
    pub fn parse(s: &str) -> Option<Appear> {
        Some(match s {
            "left" => Appear::Left,
            "right" => Appear::Right,
            "center" => Appear::Center,
            "legacy" => Appear::Legacy,
            _ => return None,
        })
    }
}

/// `SplitterAttributes` values. `bit_end[i]` is the end (1..=fanout, 0 = none) of incoming bit i.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitterAttributes {
    pub facing: Direction,
    pub fanout: i32,
    pub bit_end: Vec<i32>,
    pub appear: Appear,
    pub spacing: i32,
}

/// `SplitterAttributes.computeDistribution(fanout, bits, order)`.
pub fn compute_distribution(fanout: i32, bits: i32, order: i32) -> Vec<i32> {
    let mut ret = vec![0; bits.max(0) as usize];
    if order >= 0 {
        if fanout >= bits {
            for (i, r) in ret.iter_mut().enumerate() {
                *r = i as i32 + 1;
            }
        } else {
            let threads_per_end = bits / fanout;
            let mut ends_with_extra = bits % fanout;
            let mut cur_end = -1;
            let mut left_in_end = 0;
            for r in ret.iter_mut() {
                if left_in_end == 0 {
                    cur_end += 1;
                    left_in_end = threads_per_end;
                    if ends_with_extra > 0 {
                        left_in_end += 1;
                        ends_with_extra -= 1;
                    }
                }
                *r = 1 + cur_end;
                left_in_end -= 1;
            }
        }
    } else if fanout >= bits {
        for (i, r) in ret.iter_mut().enumerate() {
            *r = fanout - i as i32;
        }
    } else {
        let threads_per_end = bits / fanout;
        let mut ends_with_extra = bits % fanout;
        let mut cur_end = -1;
        let mut left_in_end = 0;
        for i in (0..bits as usize).rev() {
            if left_in_end == 0 {
                cur_end += 1;
                left_in_end = threads_per_end;
                if ends_with_extra > 0 {
                    left_in_end += 1;
                    ends_with_extra -= 1;
                }
            }
            ret[i] = 1 + cur_end;
            left_in_end -= 1;
        }
    }
    ret
}

impl SplitterAttributes {
    /// `new SplitterAttributes()`: east, fanout 2, 2 incoming bits, left appearance, spacing 1.
    pub fn new() -> Self {
        SplitterAttributes {
            facing: Direction::East,
            fanout: 2,
            bit_end: compute_distribution(2, 2, 1),
            appear: Appear::Left,
            spacing: 1,
        }
    }

    pub fn incoming(&self) -> i32 {
        self.bit_end.len() as i32
    }

    /// `setValue(ATTR_FANOUT)` (+ `clampBitEndsToFanout`).
    pub fn set_fanout(&mut self, n: i32) {
        if self.fanout == n {
            return;
        }
        self.fanout = n;
        for b in self.bit_end.iter_mut() {
            if *b > n {
                *b = n;
            }
        }
    }

    /// `setValue(ATTR_WIDTH)`: re-distributes every bit (`configureDefaults`).
    pub fn set_incoming(&mut self, w: i32) {
        if self.incoming() == w {
            return;
        }
        self.bit_end = compute_distribution(self.fanout, w, 1);
    }

    /// `setValue(BitOutAttribute)`: values outside 0..=fanout are ignored.
    pub fn set_bit(&mut self, which: usize, val: i32) {
        if val >= 0 && val <= self.fanout && which < self.bit_end.len() {
            self.bit_end[which] = val;
        }
    }
}

impl Default for SplitterAttributes {
    fn default() -> Self {
        Self::new()
    }
}

/// `SplitterParameters`
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub end0: (i32, i32),
    pub end_to_end: (i32, i32),
    pub end_to_spine: (i32, i32),
    pub spine0: (i32, i32),
    pub spine1: (i32, i32),
    pub text_angle: i32,
    pub halign: i32,
    pub valign: i32,
}

pub fn params(a: &SplitterAttributes) -> Params {
    let fanout = a.fanout;
    let justify = match a.appear {
        Appear::Center | Appear::Legacy => 0,
        Appear::Right => 1,
        Appear::Left => -1,
    };
    let width = 20;
    let gap = a.spacing * 10;
    let offs = 6;
    if matches!(a.facing, Direction::North | Direction::South) {
        let m = if a.facing == Direction::North { 1 } else { -1 };
        let dx_end0 = if justify == 0 {
            gap * ((fanout + 1) / 2 - 1)
        } else if m * justify < 0 {
            -10
        } else {
            10 + gap * (fanout - 1)
        };
        Params {
            end0: (dx_end0, -m * width),
            end_to_end: (-gap, 0),
            end_to_spine: (0, m * (width - offs)),
            spine0: (m * justify * (10 + gap * (fanout - 1) - 1), -m * offs),
            spine1: (m * justify * offs, -m * offs),
            text_angle: 90,
            halign: if m > 0 { H_RIGHT } else { H_LEFT },
            valign: V_BASELINE,
        }
    } else {
        let m = if a.facing == Direction::West { -1 } else { 1 };
        let dy_end0 = if justify == 0 {
            -gap * (fanout / 2)
        } else if m * justify > 0 {
            10
        } else {
            -(10 + gap * (fanout - 1))
        };
        Params {
            end0: (m * width, dy_end0),
            end_to_end: (0, gap),
            end_to_spine: (-m * (width - offs), 0),
            spine0: (m * offs, m * justify * (10 + gap * (fanout - 1) - 1)),
            spine1: (m * offs, m * justify * offs),
            text_angle: 0,
            halign: if m > 0 { H_LEFT } else { H_RIGHT },
            valign: if m * justify < 0 { V_TOP } else { V_BASELINE },
        }
    }
}

/// `SplitterFactory.getOffsetBounds`
pub fn offset_bounds(a: &SplitterAttributes) -> Bounds {
    let p = params(a);
    let mut bds = Bounds::create(0, 0, 1, 1);
    bds = bds.add_point(p.end0.0, p.end0.1);
    bds = bds.add_point(
        p.end0.0 + (a.fanout - 1) * p.end_to_end.0,
        p.end0.1 + (a.fanout - 1) * p.end_to_end.1,
    );
    bds
}

/// Ends relative to the splitter: end 0 at the origin (width = incoming), then one per
/// fan-out with the number of bits mapped to it (`Splitter.configureComponent`).
pub fn end_offsets(a: &SplitterAttributes) -> Vec<(Location, BitWidth)> {
    let p = params(a);
    let mut end_width = vec![0i32; a.fanout as usize + 1];
    end_width[0] = a.incoming();
    for &thr in &a.bit_end {
        if thr > 0 {
            end_width[thr as usize] += 1;
        }
    }
    let mut v = vec![(Location::create(0, 0, true), BitWidth::create(a.incoming()))];
    let (mut x, mut y) = p.end0;
    for i in 0..a.fanout as usize {
        v.push((
            Location::create(x, y, true),
            BitWidth::create(end_width[i + 1]),
        ));
        x += p.end_to_end.0;
        y += p.end_to_end.1;
    }
    v
}

/// For each incoming bit, its thread index within the end it maps to (`bitThread`; -1 if none).
pub fn bit_thread(a: &SplitterAttributes) -> Vec<i32> {
    let mut end_width = vec![0i32; a.fanout as usize + 1];
    end_width[0] = a.incoming();
    let mut out = vec![-1; a.bit_end.len()];
    for (i, &thr) in a.bit_end.iter().enumerate() {
        if thr > 0 {
            out[i] = end_width[thr as usize];
            end_width[thr as usize] += 1;
        }
    }
    out
}

/// `Splitter.contains(Location)` (loc relative to the splitter, after the bounds test).
pub fn contains(a: &SplitterAttributes, rel: Location) -> bool {
    // `super.contains` = `AbstractComponent.contains`: `bds.contains(pt, 1)`
    if !offset_bounds(a).contains_err(rel, 1) {
        return false;
    }
    let origin = Location::create(0, 0, false);
    if matches!(a.facing, Direction::East | Direction::West) {
        rel.x().abs() > 5 || rel.manhattan_distance_to(origin) <= 5
    } else {
        rel.y().abs() > 5 || rel.manhattan_distance_to(origin) <= 5
    }
}

/// What the painters need from the circuit state: the value on a location.
pub trait ValueAt {
    fn value_at(&self, loc: Location) -> Value;
}

/// `SplitterPainter.drawLines`. `values` is `Some` when showing state.
pub fn draw_lines(
    g: &mut dyn Graphics,
    a: &SplitterAttributes,
    origin: Location,
    values: Option<&dyn ValueAt>,
) {
    let p = params(a);
    let (x0, y0) = (origin.x(), origin.y());
    let (mut x, mut y) = (x0 + p.end0.0, y0 + p.end0.1);
    let (dx, dy) = p.end_to_end;
    let (dxs, dys) = p.end_to_spine;
    let mut end_bit_counts = vec![0; a.fanout as usize + 1];
    for &b in &a.bit_end {
        if b >= 1 && b <= a.fanout {
            end_bit_counts[b as usize] += 1;
        }
    }
    let old_color = g.color();
    for i in 0..a.fanout as usize {
        if let Some(v) = values {
            g.set_color(v.value_at(Location::create(x, y, true)).color());
        }
        let width = if end_bit_counts[i + 1] >= 2 { 4 } else { 3 }; // Wire.WIDTH_BUS / WIDTH
        g.set_stroke_width(f64::from(width));
        g.draw_line(x, y, x + dxs, y + dys);
        x += dx;
        y += dy;
    }
    g.set_stroke_width(f64::from(SPINE_WIDTH));
    g.set_color(Value::repeat(Value::TRUE, 2).color()); // Value.multiColor (bus colour)
    let (mut s0x, mut s0y) = (x0 + p.spine0.0, y0 + p.spine0.1);
    let (mut s1x, mut s1y) = (x0 + p.spine1.0, y0 + p.spine1.1);
    if s0x == s1x && s0y == s1y {
        // centered
        let fanout = a.fanout;
        s0x = x0 + p.end0.0 + p.end_to_spine.0;
        s0y = y0 + p.end0.1 + p.end_to_spine.1;
        s1x = s0x + (fanout - 1) * p.end_to_end.0;
        s1y = s0y + (fanout - 1) * p.end_to_end.1;
        if p.end_to_end.0 == 0 {
            // vertical spine
            if s0y < s1y {
                s0y += 1;
                s1y -= 1;
            } else {
                s0y -= 1;
                s1y += 1;
            }
            g.draw_line(x0 + p.spine1.0 / 4, y0, s0x, y0);
        } else {
            if s0x < s1x {
                s0x += 1;
                s1x -= 1;
            } else {
                s0x -= 1;
                s1x += 1;
            }
            g.draw_line(x0, y0 + p.spine1.1 / 4, x0, s0y);
        }
        if fanout <= 1 {
            // spine is empty
            g.fill_oval(
                s0x - SPINE_DOT / 2,
                s0y - SPINE_DOT / 2,
                SPINE_DOT,
                SPINE_DOT,
            );
        } else {
            g.draw_line(s0x, s0y, s1x, s1y);
        }
    } else {
        let xs = [s0x, s1x, x0 + p.spine1.0 / 4];
        let ys = [s0y, s1y, y0 + p.spine1.1 / 4];
        g.draw_polyline(&xs, &ys);
    }
    g.set_color(old_color);
}

/// `SplitterPainter.drawLabels`
pub fn draw_labels(g: &mut dyn Graphics, a: &SplitterAttributes, origin: Location) {
    let mut ends: Vec<Option<String>> = vec![None; a.fanout as usize + 1];
    let mut cur_end = -1i32;
    let mut cur0 = 0i32;
    let n = a.bit_end.len() as i32;
    for i in 0..=n {
        let bit = if i == n { -1 } else { a.bit_end[i as usize] };
        if bit != cur_end {
            let cur1 = i - 1;
            let to_add = if cur_end <= 0 {
                None
            } else if cur0 == cur1 {
                Some(cur0.to_string())
            } else {
                Some(format!("{cur1}-{cur0}"))
            };
            if let Some(t) = to_add {
                let slot = &mut ends[cur_end as usize];
                *slot = Some(match slot.take() {
                    None => t,
                    Some(old) => format!("{t},{old}"),
                });
            }
            cur_end = bit;
            cur0 = i;
        }
    }
    g.save();
    g.set_color(Color::BLACK);
    g.set_font(crate::gfx::Font {
        family: "Dialog",
        bold: false,
        size: 7,
    });
    let p = params(a);
    let mut x = origin.x() + p.end0.0 + p.end_to_spine.0;
    let mut y = origin.y() + p.end0.1 + p.end_to_spine.1;
    let (mut dx, mut dy) = p.end_to_end;
    if p.text_angle != 0 {
        g.rotate(std::f64::consts::FRAC_PI_2);
        let t = -x;
        x = y;
        y = t;
        let t = -dx;
        dx = dy;
        dy = t;
    }
    let (halign, valign) = (p.halign, p.valign);
    x += if halign == H_RIGHT { -1 } else { 1 } * (SPINE_WIDTH / 2 + 1);
    y += if valign == V_TOP { 0 } else { -3 };
    for i in 0..a.fanout as usize {
        if let Some(text) = &ends[i + 1] {
            g.draw_text(text, x, y, halign, valign);
        }
        x += dx;
        y += dy;
    }
    g.restore();
}
