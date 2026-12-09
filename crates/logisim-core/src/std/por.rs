//! Port of `std.wiring.PowerOnReset` (POR).
//!
//! DEVIATION: Java uses a `javax.swing.Timer`; here the timer is a wall-clock `Instant` checked
//! whenever the simulation propagates (and by a UI poll, see `Simulation::por_pending`).

use std::time::{Duration, Instant};

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location};
use crate::gfx::{Color, Font, Graphics};
use crate::library::STD;
use crate::std::gates::PaintInfo;

pub const NAME: &str = "POR";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PorSize {
    Wide,
    Medium,
    Narrow,
}

impl PorSize {
    pub const ALL: [PorSize; 3] = [PorSize::Wide, PorSize::Medium, PorSize::Narrow];
    /// The `AttributeOption` value (saved text).
    pub fn id(self) -> &'static str {
        match self {
            PorSize::Wide => "3",
            PorSize::Medium => "1",
            PorSize::Narrow => "2",
        }
    }
    pub fn display_key(self) -> &'static str {
        match self {
            PorSize::Wide => "porSizeWide",
            PorSize::Medium => "porSizeMedium",
            PorSize::Narrow => "porSizeNarrow",
        }
    }
    pub fn parse(s: &str) -> Option<PorSize> {
        Self::ALL.into_iter().find(|v| v.id() == s)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PorAttributes {
    pub facing: Direction,
    pub size: PorSize,
    /// `PORTRANS`: true = high to low (value "1"), false = low to high ("2").
    pub high_to_low: bool,
    /// `PorHighDuration`, seconds (1..=10).
    pub duration: i32,
}

impl Default for PorAttributes {
    fn default() -> Self {
        PorAttributes {
            facing: Direction::East,
            size: PorSize::Wide,
            high_to_low: true,
            duration: 2,
        }
    }
}

pub fn transition_id(high_to_low: bool) -> &'static str {
    if high_to_low {
        "1"
    } else {
        "2"
    }
}

/// `PORState`
#[derive(Clone, Debug)]
pub struct PorState {
    pub value: bool,
    start: Instant,
    pub tstart: i64,
    pub tend: i64,
    pub duration: Duration,
}

impl PorState {
    pub fn new(a: &PorAttributes) -> PorState {
        let (tstart, tend) = if a.high_to_low { (1, 0) } else { (0, 1) };
        PorState {
            value: true,
            start: Instant::now(),
            tstart,
            tend,
            duration: Duration::from_secs(a.duration.max(0) as u64),
        }
    }

    /// `PORState.reset` (the Poker's `mouseReleased`).
    pub fn reset(&mut self, a: &PorAttributes) {
        *self = PorState::new(a);
    }

    /// The timer fired: true when the state just changed.
    pub fn poll(&mut self) -> bool {
        if self.value && self.start.elapsed() >= self.duration {
            self.value = false;
            return true;
        }
        false
    }

    pub fn output(&self) -> i64 {
        if self.value {
            self.tstart
        } else {
            self.tend
        }
    }
}

pub fn offset_bounds(a: &PorAttributes) -> Bounds {
    let b = match a.size {
        PorSize::Medium => Bounds::create(0, -20, 40, 40),
        PorSize::Narrow => Bounds::create(0, -10, 20, 20),
        PorSize::Wide => Bounds::create(0, -20, 200, 40),
    };
    b.rotate(Direction::West, a.facing, 0, 0)
}

pub fn ports() -> Vec<(Location, PortType, BitWidth)> {
    vec![(
        Location::create(0, 0, true),
        PortType::Output,
        BitWidth::ONE,
    )]
}

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &PorAttributes) {
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let (x, y, width, height) = (bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(2.0);
    g.set_color(Color::WHITE);
    g.fill_rect(x, y, width, height);
    g.set_color(info.component_color);
    g.draw_rect(x, y, width, height);
    let base = Font::DEFAULT;
    if a.size == PorSize::Wide {
        g.set_font(Font {
            size: 16,
            bold: true,
            ..base
        });
        let txt = STD.get("porLongName");
        let wide = width.max(height);
        let offset = (wide - g.string_width(&txt)) / 2;
        // fm.getDescent(): not in the Graphics trait; approximated by height - ascent
        let descent = g.font_height() - g.font_ascent();
        if matches!(a.facing, Direction::North | Direction::South) {
            let xpos = if a.facing == Direction::North {
                x + 20 - descent
            } else {
                x + 20 + descent
            };
            let ypos = if a.facing == Direction::North {
                y + offset
            } else {
                y + height - offset
            };
            g.set_color(Color::BLACK);
            g.save();
            g.translate(f64::from(xpos), f64::from(ypos));
            g.rotate(a.facing.to_radians());
            g.draw_string(&txt, 0, 0);
            g.restore();
        } else {
            g.set_color(Color::BLACK);
            g.draw_string(&txt, x + offset, y + descent + 20);
        }
    } else {
        let (size, offset) = if a.size == PorSize::Narrow {
            (6, 7)
        } else {
            (14, 13)
        };
        g.set_font(Font {
            size,
            bold: true,
            ..base
        });
        let mut y1 = y + height - 4;
        let mut y2 = y + offset;
        let mut x1 = x + 3;
        let x2 = x + width - 4;
        g.set_stroke_width(1.0);
        g.set_color(Color::BLUE);
        g.draw_line(x1, y1, x2, y1);
        x1 += 1;
        y1 += 1;
        g.draw_line(x1, y2, x1, y1);
        g.set_stroke_width(2.0);
        let x1 = x + 4;
        let x2 = x + width / 2;
        let x3 = x + width - 4;
        let mut y1 = y + offset + 2;
        y2 = y + height - 5;
        if !a.high_to_low {
            std::mem::swap(&mut y1, &mut y2);
        }
        g.set_color(Color::from_rgb(0xFF0000));
        g.draw_line(x1, y1, x2, y1);
        g.draw_line(x2, y1, x2, y2);
        g.draw_line(x2, y2, x3, y2);
        g.set_color(info.component_color);
        g.draw_string(&STD.get("PowerOnResetComponent"), x + 2, y + offset - 1);
    }
    let offs: Vec<Location> = ports().iter().map(|p| p.0).collect();
    crate::std::gates::draw_ports(g, info, &offs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Kind, PinAttributes};
    use crate::sim::Simulation;

    #[test]
    fn por_drops_after_its_time() {
        let mut c = Circuit::new("t");
        let a = PorAttributes {
            duration: 1,
            size: PorSize::Narrow,
            ..PorAttributes::default()
        };
        let por = c.add_component(Location::create(100, 100, true), Kind::Por(a));
        let out = c.add_component(
            Location::create(150, 100, true),
            Kind::Pin({
                let mut p = PinAttributes::new(true);
                p.facing = Direction::West;
                p
            }),
        );
        c.add_wire(
            Location::create(100, 100, true),
            Location::create(150, 100, true),
        );
        let _ = (por, out);
        let mut sim = Simulation::new();
        sim.propagate(&c);
        let v = sim.value_at(Location::create(100, 100, true));
        assert_eq!(v.to_long_value(), 1);
        std::thread::sleep(Duration::from_millis(1100));
        sim.propagate(&c);
        assert_eq!(
            sim.value_at(Location::create(100, 100, true))
                .to_long_value(),
            0
        );
    }
}
