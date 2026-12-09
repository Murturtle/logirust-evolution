//! Port of `std.io.RealTimeClock`: outputs the wall-clock time as a 64-bit epoch value.
//!
//! DEVIATION: Java refreshes it from a 10 ms Swing `Timer` that invalidates the component and
//! nudges the simulator; here `Simulation::rtc_poll` marks the clocks dirty every 10 ms while the
//! simulation propagates (and the UI polls while one exists).

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location};
use crate::gfx::{Color, Font, Graphics};
use crate::std::gates::PaintInfo;

pub const NAME: &str = "RealTimeClock";

#[derive(Clone, Debug, PartialEq)]
pub struct RtcAttributes {
    pub facing: Direction,
    /// `TIME_TYPE`: false = epoch milliseconds (saved "1"), true = epoch seconds ("2").
    pub seconds: bool,
    /// `TIME_SIZE`: false = medium ("1"), true = narrow ("2").
    pub narrow: bool,
}

impl Default for RtcAttributes {
    fn default() -> Self {
        RtcAttributes {
            facing: Direction::East,
            seconds: false,
            narrow: false,
        }
    }
}

pub fn offset_bounds(a: &RtcAttributes) -> Bounds {
    let b = if a.narrow {
        Bounds::create(0, -10, 20, 20)
    } else {
        Bounds::create(0, -20, 40, 40)
    };
    b.rotate(Direction::West, a.facing, 0, 0)
}

pub fn ports() -> Vec<(Location, PortType, BitWidth)> {
    vec![(
        Location::create(0, 0, true),
        PortType::Output,
        BitWidth::create(64),
    )]
}

/// The value `propagate` outputs.
pub fn now_value(a: &RtcAttributes) -> i64 {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    if a.seconds {
        d.as_secs() as i64
    } else {
        d.as_millis() as i64
    }
}

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &RtcAttributes) {
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let (x, y, width, height) = (bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(2.0);
    g.set_color(Color::WHITE);
    g.fill_rect(x, y, width, height);
    g.set_color(info.component_color);
    g.draw_rect(x, y, width, height);
    let base = Font::DEFAULT;
    let offset = if a.narrow {
        g.set_font(Font {
            size: 6,
            bold: true,
            ..base
        });
        7
    } else {
        g.set_font(Font {
            size: 14,
            bold: true,
            ..base
        });
        15
    };
    let diameter = height - 4 - offset;
    let mut xc = x + (width - diameter) / 2;
    let mut yc = y + offset + 1;
    g.set_color(Color::from_rgb(0x404040)); // Color.darkGray
    g.set_stroke_width(1.5);
    g.draw_arc(xc, yc, diameter, diameter, 0, 360);
    xc += diameter / 2;
    yc += diameter / 2;
    let x1 = xc - (f64::from(diameter) * f64::from(0.24f32)) as i32;
    let y1 = yc - (f64::from(diameter) * f64::from(0.24f32)) as i32;
    let x2 = xc + (f64::from(diameter) * f64::from(0.18f32)) as i32;
    let y2 = yc - (f64::from(diameter) * f64::from(0.18f32)) as i32;
    g.set_stroke_width(1.0);
    g.draw_line(xc, yc, x1, y1);
    g.draw_line(xc, yc, x2, y2);
    g.set_color(Color::BLACK);
    g.draw_string("Time", x + 2, y + offset - 1);
    crate::std::gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
}
