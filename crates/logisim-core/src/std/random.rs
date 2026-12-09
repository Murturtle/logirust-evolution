//! Port of `std.memory.Random` and `Xoshiro256PlusPlus`.
//!
//! NOTE: the logger and HDL generator are not ported.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, H_CENTER, H_LEFT, V_BASELINE, V_CENTER, V_TOP};
use crate::std::gates::PaintInfo;
use crate::std::memory::{draw_clock, draw_port, draw_port_label, update_clock, Trigger};
use crate::std::register::to_hex_string;

pub const NAME: &str = "Random";
pub const OUT: usize = 0;
pub const CK: usize = 1;
pub const NXT: usize = 2;
pub const RST: usize = 3;
/// `state.setPort(OUT, ..., 4)`
pub const DELAY: i32 = 4;
const SPLIT_MIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Clone, Debug, PartialEq)]
pub struct RandomAttributes {
    pub width: BitWidth,
    pub seed: i32,
    pub trigger: Trigger,
    pub label: String,
    pub label_font: Option<String>,
    pub classic: bool,
}

impl Default for RandomAttributes {
    fn default() -> Self {
        RandomAttributes {
            width: BitWidth::create(8),
            seed: 0,
            trigger: Trigger::Rising,
            label: String::new(),
            label_font: None,
            classic: false,
        }
    }
}

pub fn offset_bounds(a: &RandomAttributes) -> Bounds {
    if a.classic {
        Bounds::create(0, 0, 40, 40)
    } else {
        Bounds::create(0, 0, 80, 90)
    }
}

pub fn ports(a: &RandomAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let one = BitWidth::ONE;
    if a.classic {
        vec![
            (l(40, 20), PortType::Output, a.width),
            (l(10, 40), PortType::Input, one),
            (l(0, 30), PortType::Input, one),
            (l(30, 40), PortType::Input, one),
        ]
    } else {
        vec![
            (l(80, 80), PortType::Output, a.width),
            (l(0, 50), PortType::Input, one),
            (l(0, 40), PortType::Input, one),
            (l(0, 30), PortType::Input, one),
        ]
    }
}

pub fn label_field(a: &RandomAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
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

/// `Xoshiro256PlusPlus`
#[derive(Clone, Debug)]
pub struct Xoshiro {
    state: [u64; 4],
}

impl Xoshiro {
    pub fn new(seed: u64) -> Xoshiro {
        let mut result = [0u64; 4];
        let mut sm = seed;
        for r in &mut result {
            sm = sm.wrapping_add(SPLIT_MIX_GAMMA);
            let mut v = sm;
            v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *r = v ^ (v >> 31);
        }
        Xoshiro { state: result }
    }

    pub fn current_value(&self) -> u64 {
        self.state[0]
            .wrapping_add(self.state[3])
            .rotate_left(23)
            .wrapping_add(self.state[0])
    }

    pub fn step(&mut self) {
        let s = &mut self.state;
        let shifted1 = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= shifted1;
        s[3] = s[3].rotate_left(45);
    }
}

/// `Random.StateData`
#[derive(Clone, Debug)]
pub struct RandomData {
    last_clock: Value,
    reset_seed: u64,
    generator: Xoshiro,
    pub value: u64,
    old_reset: Value,
}

impl RandomData {
    pub fn new(seed: i32) -> RandomData {
        let mut d = RandomData {
            last_clock: Value::FALSE,
            reset_seed: 0,
            generator: Xoshiro::new(0),
            value: 0,
            old_reset: Value::UNKNOWN,
        };
        d.reset_seed = d.random_seed(seed);
        d.reset();
        d.old_reset = Value::UNKNOWN;
        d
    }

    fn random_seed(&self, seed: i32) -> u64 {
        // `Integer.toUnsignedLong`
        let mut ret = u64::from(seed as u32);
        if ret == 0 {
            // QUIRK (kept): a seed of 0 means "use the current time", so the sequence differs
            // from run to run (and every reset with a 0-seed starts a new sequence).
            ret = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if ret == self.reset_seed {
                ret = ret.wrapping_add(SPLIT_MIX_GAMMA);
            }
        }
        ret
    }

    fn propagate_reset(&mut self, reset: Value, seed: i32) {
        if self.old_reset == Value::FALSE && reset == Value::TRUE {
            self.reset_seed = self.random_seed(seed);
        }
        self.old_reset = reset;
    }

    pub fn reset(&mut self) {
        self.generator = Xoshiro::new(self.reset_seed);
        self.value = self.generator.current_value();
    }

    fn step(&mut self) {
        self.generator.step();
        self.value = self.generator.current_value();
    }
}

/// `Random.propagate`: the value for `OUT`.
pub fn propagate(
    a: &RandomAttributes,
    data: &mut RandomData,
    rd: &dyn Fn(usize) -> Value,
) -> Value {
    let triggered = update_clock(&mut data.last_clock, rd(CK), a.trigger);
    data.propagate_reset(rd(RST), a.seed);
    if rd(RST) == Value::TRUE {
        data.reset();
    } else if triggered && rd(NXT) != Value::FALSE {
        data.step();
    }
    Value::create_known(a.width, data.value as i64)
}

fn clock_symbol(g: &mut dyn Graphics, x: i32, y: i32) {
    g.set_stroke_width(2.0);
    g.draw_polyline(&[x + 1, x + 8, x + 1], &[y - 4, y, y + 4]);
    g.set_stroke_width(1.0);
}

fn draw_control(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    ps: &[(Location, PortType, BitWidth)],
    a: &RandomAttributes,
    xpos: i32,
    ypos: i32,
) {
    g.set_stroke_width(2.0);
    g.set_color(info.component_color);
    g.draw_line(xpos + 10, ypos, xpos + 70, ypos);
    g.draw_line(xpos + 10, ypos, xpos + 10, ypos + 60);
    g.draw_line(xpos + 70, ypos, xpos + 70, ypos + 60);
    g.draw_line(xpos + 10, ypos + 60, xpos + 20, ypos + 60);
    g.draw_line(xpos + 60, ypos + 60, xpos + 70, ypos + 60);
    g.draw_line(xpos + 20, ypos + 60, xpos + 20, ypos + 70);
    g.draw_line(xpos + 60, ypos + 60, xpos + 60, ypos + 70);
    let name = format!("RNG{}", a.width.width());
    g.draw_text(&name, xpos + 40, ypos + 8, H_CENTER, V_CENTER);
    g.draw_line(xpos, ypos + 30, xpos + 10, ypos + 30);
    g.draw_text("R", xpos + 20, ypos + 30, H_LEFT, V_CENTER);
    draw_port(g, info, ps[RST].0, RST);
    g.draw_line(xpos, ypos + 40, xpos + 10, ypos + 40);
    g.draw_text("EN", xpos + 20, ypos + 40, H_LEFT, V_CENTER);
    draw_port(g, info, ps[NXT].0, NXT);
    clock_symbol(g, xpos + 10, ypos + 50);
    g.set_stroke_width(2.0);
    if a.trigger == Trigger::Falling {
        g.draw_oval(xpos, ypos + 45, 10, 10);
    } else {
        g.draw_line(xpos, ypos + 50, xpos + 10, ypos + 50);
    }
    draw_port(g, info, ps[CK].0, CK);
    g.set_stroke_width(1.0);
}

pub fn paint(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &RandomAttributes,
    data: Option<&RandomData>,
) {
    let bds = offset_bounds(a).translate(info.loc.x(), info.loc.y());
    let ps = ports(a);
    let width = a.width.width();
    let val = data.map_or(0, |d| d.value as i64);
    if a.classic {
        let (s1, s2): (String, Option<String>);
        if info.show_state {
            let s = to_hex_string(width, val);
            if s.len() <= 4 {
                s1 = s;
                s2 = None;
            } else {
                let split = s.len() - 4;
                s1 = s[..split].to_string();
                s2 = Some(s[split..].to_string());
            }
        } else {
            s1 = "random".to_string(); // randomLabel
            s2 = Some(format!("Width: {width}")); // randomWidthLabel
        }
        g.set_color(info.component_color);
        g.set_stroke_width(2.0);
        g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
        g.set_stroke_width(1.0);
        if s2.is_none() {
            draw_port_label(g, info, ps[OUT].0, OUT, "Q", Direction::West);
        } else {
            draw_port(g, info, ps[OUT].0, OUT);
        }
        g.set_color(Color::from_rgb(0x999999)); // COMPONENT_SECONDARY_COLOR
        draw_port_label(g, info, ps[RST].0, RST, "0", Direction::South);
        draw_port_label(g, info, ps[NXT].0, NXT, "en", Direction::East);
        g.set_color(info.component_color);
        draw_clock(g, info, ps[CK].0, Direction::North);
        match s2 {
            None => g.draw_text(&s1, bds.x() + 20, bds.y() + 4, H_CENTER, V_TOP),
            Some(b) => {
                g.draw_text(&s1, bds.x() + 20, bds.y() + 3, H_CENTER, V_TOP);
                g.draw_text(&b, bds.x() + 20, bds.y() + 15, H_CENTER, V_TOP);
            }
        }
    } else {
        let (x, y) = (bds.x(), bds.y());
        draw_control(g, info, &ps, a, x, y);
        // drawData
        let ypos = y + 70;
        g.set_stroke_width(2.0);
        g.draw_rect(x, ypos, 80, 20);
        if info.show_state {
            let s = to_hex_string(width, val);
            g.draw_centered_text(&s, x + 40, ypos + 10);
        }
        draw_port(g, info, ps[OUT].0, OUT);
        g.set_stroke_width(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xoshiro_is_deterministic() {
        let mut a = Xoshiro::new(1);
        let mut b = Xoshiro::new(1);
        for _ in 0..10 {
            a.step();
            b.step();
            assert_eq!(a.current_value(), b.current_value());
        }
    }
}
