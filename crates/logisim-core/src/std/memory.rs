//! Port of `std.memory` flip-flops: `AbstractFlipFlop`, D / T / J-K / S-R.

use crate::circuit::PortType;
use crate::data::{Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE, V_CENTER, V_TOP};
use crate::std::gates::PaintInfo;

/// `MemoryLibrary.DELAY`
pub const DELAY: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FfKind {
    D,
    T,
    Jk,
    Sr,
}

impl FfKind {
    pub const ALL: [FfKind; 4] = [FfKind::D, FfKind::T, FfKind::Jk, FfKind::Sr];

    pub fn name(self) -> &'static str {
        match self {
            FfKind::D => "D Flip-Flop",
            FfKind::T => "T Flip-Flop",
            FfKind::Jk => "J-K Flip-Flop",
            FfKind::Sr => "S-R Flip-Flop",
        }
    }

    pub fn display_key(self) -> &'static str {
        match self {
            FfKind::D => "dFlipFlopComponent",
            FfKind::T => "tFlipFlopComponent",
            FfKind::Jk => "jkFlipFlopComponent",
            FfKind::Sr => "srFlipFlopComponent",
        }
    }

    /// Number of data inputs.
    pub fn num_inputs(self) -> usize {
        match self {
            FfKind::D | FfKind::T => 1,
            FfKind::Jk | FfKind::Sr => 2,
        }
    }

    /// D and S-R allow level triggers (`StdAttr.TRIGGER`); T and J-K only edges.
    pub fn allows_level_triggers(self) -> bool {
        matches!(self, FfKind::D | FfKind::Sr)
    }

    fn input_name(self, index: usize) -> &'static str {
        match self {
            FfKind::D => "D",
            FfKind::T => "T",
            FfKind::Jk => {
                if index == 0 {
                    "J"
                } else {
                    "K"
                }
            }
            FfKind::Sr => {
                if index == 0 {
                    "S"
                } else {
                    "R"
                }
            }
        }
    }

    /// `computeValue(inputs, curValue)`
    pub fn compute_value(self, inputs: &[Value], cur: Value) -> Value {
        match self {
            FfKind::D => inputs[0],
            FfKind::T => {
                let cur = if cur == Value::UNKNOWN {
                    Value::FALSE
                } else {
                    cur
                };
                if inputs[0] == Value::TRUE {
                    cur.not()
                } else {
                    cur
                }
            }
            FfKind::Jk => {
                if inputs[0] == Value::FALSE {
                    if inputs[1] == Value::FALSE {
                        return cur;
                    } else if inputs[1] == Value::TRUE {
                        return Value::FALSE;
                    }
                } else if inputs[0] == Value::TRUE {
                    if inputs[1] == Value::FALSE {
                        return Value::TRUE;
                    } else if inputs[1] == Value::TRUE {
                        return cur.not();
                    }
                }
                Value::UNKNOWN
            }
            FfKind::Sr => {
                if inputs[0] == Value::FALSE {
                    if inputs[1] == Value::FALSE {
                        return cur;
                    } else if inputs[1] == Value::TRUE {
                        return Value::FALSE;
                    }
                } else if inputs[0] == Value::TRUE {
                    if inputs[1] == Value::FALSE {
                        return Value::TRUE;
                    } else if inputs[1] == Value::TRUE {
                        return Value::ERROR;
                    }
                }
                Value::UNKNOWN
            }
        }
    }
}

/// `StdAttr.TRIG_*`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Rising,
    Falling,
    High,
    Low,
}

impl Trigger {
    pub fn name(self) -> &'static str {
        match self {
            Trigger::Rising => "rising",
            Trigger::Falling => "falling",
            Trigger::High => "high",
            Trigger::Low => "low",
        }
    }
    pub fn parse(s: &str) -> Option<Trigger> {
        Some(match s {
            "rising" => Trigger::Rising,
            "falling" => Trigger::Falling,
            "high" => Trigger::High,
            "low" => Trigger::Low,
            _ => return None,
        })
    }
    pub fn display_key(self) -> &'static str {
        match self {
            Trigger::Rising => "stdTriggerRising",
            Trigger::Falling => "stdTriggerFalling",
            Trigger::High => "stdTriggerHigh",
            Trigger::Low => "stdTriggerLow",
        }
    }
}

/// `ClockState.updateClock`
pub fn update_clock(last: &mut Value, new_clock: Value, trigger: Trigger) -> bool {
    let old = *last;
    *last = new_clock;
    match trigger {
        Trigger::Rising => old == Value::FALSE && new_clock == Value::TRUE,
        Trigger::Falling => old == Value::TRUE && new_clock == Value::FALSE,
        Trigger::High => new_clock == Value::TRUE,
        Trigger::Low => new_clock == Value::FALSE,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlipFlopAttributes {
    pub trigger: Trigger,
    pub label: String,
    /// `StdAttr.APPEAR_CLASSIC`; every other appearance draws the Evolution shape.
    pub classic: bool,
}

impl Default for FlipFlopAttributes {
    /// `AppPreferences.getDefaultAppearance()` is "logisim_evolution".
    fn default() -> Self {
        FlipFlopAttributes {
            trigger: Trigger::Rising,
            label: String::new(),
            classic: false,
        }
    }
}

/// `AbstractFlipFlop.updatePorts`: input ports, clock, Q, !Q, reset, preset.
pub fn ports(kind: FfKind, a: &FlipFlopAttributes) -> Vec<(Location, PortType)> {
    let n = kind.num_inputs();
    let l = |x, y| Location::create(x, y, true);
    let mut v: Vec<(Location, PortType)> = Vec::new();
    if a.classic {
        if n == 1 {
            v.push((l(-40, 20), PortType::Input));
            v.push((l(-40, 0), PortType::Input));
        } else {
            v.push((l(-40, 0), PortType::Input));
            v.push((l(-40, 20), PortType::Input));
            v.push((l(-40, 10), PortType::Input));
        }
        v.push((l(0, 0), PortType::Output));
        v.push((l(0, 20), PortType::Output));
        v.push((l(-10, 30), PortType::Input));
        v.push((l(-30, 30), PortType::Input));
    } else {
        if n == 1 {
            v.push((l(-10, 10), PortType::Input));
            v.push((l(-10, 50), PortType::Input));
        } else {
            v.push((l(-10, 10), PortType::Input));
            v.push((l(-10, 30), PortType::Input));
            v.push((l(-10, 50), PortType::Input));
        }
        v.push((l(50, 10), PortType::Output));
        v.push((l(50, 50), PortType::Output));
        v.push((l(20, 60), PortType::Input));
        v.push((l(20, 0), PortType::Input));
    }
    v
}

pub fn offset_bounds(a: &FlipFlopAttributes) -> Bounds {
    if a.classic {
        Bounds::create(-40, -10, 40, 40)
    } else {
        Bounds::create(-10, 0, 60, 60)
    }
}

/// Label text field position: top centre of the bounds, baseline aligned.
pub fn label_field(a: &FlipFlopAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() {
        return None;
    }
    let bds = offset_bounds(a).translate(loc.x(), loc.y());
    Some((
        a.label.clone(),
        bds.x() + bds.width() / 2,
        bds.y() - 3,
        H_CENTER,
        V_BASELINE,
    ))
}

/// `AbstractFlipFlop.propagate` for the state held outside: returns the new `(cur, q, !q)`.
pub struct Step {
    pub cur: Value,
}

// ---- painting ----

fn marker(g: &mut dyn Graphics, x: i32, y: i32) {
    g.fill_oval(x - 2, y - 2, 4, 4); // pinAppearance DOT_SMALL
}

/// `InstancePainter.drawPort(i)`
pub(crate) fn draw_port(g: &mut dyn Graphics, info: &PaintInfo, p: Location, index: usize) {
    let cur = g.color();
    if info.show_state {
        g.set_color(info.port_values[index].color());
    } else {
        g.set_color(Color::BLACK);
    }
    marker(g, info.loc.x() + p.x(), info.loc.y() + p.y());
    g.set_color(cur);
}

/// `InstancePainter.drawPort(i, label, dir)`
pub(crate) fn draw_port_label(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    p: Location,
    index: usize,
    label: &str,
    dir: Direction,
) {
    let cur = g.color();
    let (x, y) = (info.loc.x() + p.x(), info.loc.y() + p.y());
    if info.show_state {
        g.set_color(info.port_values[index].color());
    } else {
        g.set_color(Color::BLACK);
    }
    marker(g, x, y);
    g.set_color(cur);
    match dir {
        Direction::East => g.draw_text(label, x + 3, y, H_LEFT, V_CENTER),
        Direction::West => g.draw_text(label, x - 3, y, H_RIGHT, V_CENTER),
        Direction::South => g.draw_text(label, x, y - 3, H_CENTER, V_BASELINE),
        Direction::North => g.draw_text(label, x, y + 3, H_CENTER, V_TOP),
    }
}

/// `ComponentDrawContext.drawClock`
pub(crate) fn draw_clock(g: &mut dyn Graphics, info: &PaintInfo, p: Location, dir: Direction) {
    g.set_stroke_width(2.0);
    let (x, y) = (info.loc.x() + p.x(), info.loc.y() + p.y());
    let (sz, szd) = (4, 3);
    match dir {
        Direction::North => {
            g.draw_line(x - szd, y - 1, x, y - sz);
            g.draw_line(x + szd, y - 1, x, y - sz);
        }
        Direction::South => {
            g.draw_line(x - szd, y + 1, x, y + sz);
            g.draw_line(x + szd, y + 1, x, y + sz);
        }
        Direction::East => {
            g.draw_line(x + 1, y - szd, x + sz, y);
            g.draw_line(x + 1, y + szd, x + sz, y);
        }
        Direction::West => {
            g.draw_line(x - 1, y - szd, x - sz, y);
            g.draw_line(x - 1, y + szd, x - sz, y);
        }
    }
    g.set_stroke_width(1.0);
}

fn state_value_color(cur: Value) -> Color {
    cur.color()
}

fn paint_classic(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    kind: FfKind,
    a: &FlipFlopAttributes,
    cur: Option<Value>,
) {
    let base = info.component_color;
    g.set_color(base);
    // drawBounds
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    if info.show_state {
        if let Some(cur) = cur {
            let (x, y) = (info.loc.x(), info.loc.y());
            g.set_color(state_value_color(cur));
            g.fill_oval(x - 26, y + 4, 13, 13);
            g.set_color(Color::WHITE);
            g.draw_centered_text(&cur.to_display_string(), x - 20, y + 9);
            g.set_color(base);
        }
    }
    let n = kind.num_inputs();
    let ps = ports(kind, a);
    g.set_color(Color::from_rgb(0x999999)); // COMPONENT_SECONDARY_COLOR
    draw_port_label(g, info, ps[n + 3].0, n + 3, "0", Direction::South);
    draw_port_label(g, info, ps[n + 4].0, n + 4, "1", Direction::South);
    g.set_color(base);
    #[allow(clippy::needless_range_loop)] // index also names the port label
    for i in 0..n {
        draw_port_label(g, info, ps[i].0, i, kind.input_name(i), Direction::East);
    }
    draw_clock(g, info, ps[n].0, Direction::East);
    draw_port_label(g, info, ps[n + 1].0, n + 1, "Q", Direction::West);
    draw_port(g, info, ps[n + 2].0, n + 2);
}

fn paint_evolution(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    kind: FfKind,
    a: &FlipFlopAttributes,
    cur: Option<Value>,
) {
    let (x, y) = (info.loc.x(), info.loc.y());
    let base = info.component_color;
    g.set_color(base);
    g.set_stroke_width(2.0);
    g.draw_rect(x, y, 40, 60);
    if info.show_state {
        if let Some(cur) = cur {
            g.set_color(state_value_color(cur));
            g.fill_oval(x + 13, y + 23, 14, 14);
            g.set_color(Color::WHITE);
            g.draw_centered_text(&cur.to_display_string(), x + 20, y + 28);
            g.set_color(base);
        }
    }
    let n = kind.num_inputs();
    let ps = ports(kind, a);
    g.set_color(Color::from_rgb(0x999999));
    draw_port_label(g, info, ps[n + 3].0, n + 3, "R", Direction::South);
    draw_port_label(g, info, ps[n + 4].0, n + 4, "S", Direction::North);
    g.set_color(base);
    #[allow(clippy::needless_range_loop)] // index also selects the port
    for i in 0..n {
        g.set_stroke_width(3.0); // GraphicsUtil.DATA_SINGLE_WIDTH
        g.draw_line(
            x - 10,
            y + 10 + i as i32 * 20,
            x - 1,
            y + 10 + i as i32 * 20,
        );
        draw_port(g, info, ps[i].0, i);
        g.draw_centered_text(kind.input_name(i), x + 8, y + 8 + i as i32 * 20);
    }
    let trig = a.trigger;
    if trig == Trigger::Rising || trig == Trigger::Falling {
        // drawClockSymbol(x, y + 50)
        g.set_stroke_width(2.0);
        g.draw_polyline(&[x + 1, x + 8, x + 1], &[y + 50 - 4, y + 50, y + 50 + 4]);
        g.set_stroke_width(1.0);
    } else {
        g.draw_centered_text("E", x + 8, y + 48);
    }
    if trig == Trigger::Rising || trig == Trigger::High {
        g.set_stroke_width(2.0); // CONTROL_WIDTH
        g.draw_line(x - 10, y + 50, x - 1, y + 50);
    } else {
        g.set_stroke_width(2.0); // NEGATED_WIDTH
        g.draw_oval(x - 10, y + 45, 10, 10);
    }
    draw_port(g, info, ps[n].0, n);
    g.set_stroke_width(3.0);
    g.draw_line(x + 41, y + 10, x + 50, y + 10);
    g.draw_centered_text("Q", x + 31, y + 8);
    draw_port(g, info, ps[n + 1].0, n + 1);
    g.set_stroke_width(2.0);
    g.draw_oval(x + 40, y + 45, 10, 10);
    draw_port(g, info, ps[n + 2].0, n + 2);
    g.set_stroke_width(1.0);
}

pub fn paint(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    kind: FfKind,
    a: &FlipFlopAttributes,
    cur: Option<Value>,
) {
    if a.classic {
        paint_classic(g, info, kind, a, cur);
    } else {
        paint_evolution(g, info, kind, a, cur);
    }
}
