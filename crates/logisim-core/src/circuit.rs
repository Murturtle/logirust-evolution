//! Minimal circuit model: components, wires and a net-based simulator.
//!
//! Ports the data shapes of `circuit.Circuit` / `circuit.Wire` / `std.wiring.Pin`.
//! NOTE: the simulator here (`Circuit::simulate`) is an interim fixed-point evaluation of the
//! netlist, NOT the Java `Propagator` (no delays/oscillation limit/ticks). Replace with a
//! faithful port of `Propagator`/`CircuitState`/`CircuitWires` before relying on timing.

use crate::appearance::{AppearStyle, CustomAppearance};
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{
    Color, Font, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE, V_BOTTOM, V_CENTER, V_TOP,
};
use crate::sim::Simulation;
use crate::splitter::{self, Appear, SplitterAttributes};
use crate::std::arith::{self, ArithAttributes, ArithKind};
use crate::std::buffers::{self, BufferAttributes, CtlBufferAttributes};
use crate::std::counter::{self, CounterAttributes};
use crate::std::dotmatrix;
use crate::std::fparith::{self, FpAttributes, FpKind};
use crate::std::gates::{self, GateAttributes, GateKind, NotAttributes, PaintInfo};
use crate::std::image;
use crate::std::io::{self, ButtonAttributes, DipAttributes, LedAttributes, SegmentAttributes};
use crate::std::memory::{self, FfKind, FlipFlopAttributes, Trigger};
use crate::std::misc::{self, BitSelAttributes, ExtenderAttributes, PriorityAttributes};
use crate::std::pla;
use crate::std::plexers::{self, PlexKind, PlexerAttributes};
use crate::std::por;
use crate::std::ram::{self, MemAttributes};
use crate::std::random;
use crate::std::register::{self, LabelLoc, RegisterAttributes};
use crate::std::rtc;
use crate::std::shiftreg;
use crate::std::telnet;
use crate::std::text;
use crate::std::transistor;
use crate::std::tty;
use crate::std::video;
use crate::std::wiring::{
    self, ClockAttributes, ConstantAttributes, PullAttributes, SupplyAttributes,
};
use crate::subcircuit::{self, SubAttributes};
use std::collections::HashMap;

/// `Wire.WIDTH`, `Wire.WIDTH_BUS`, `Wire.DOT_MULTIPLY_FACTOR`.
pub const WIRE_WIDTH: i32 = 3;
pub const WIRE_WIDTH_BUS: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortType {
    Input,
    Output,
    InOut,
}

#[derive(Clone, Copy, Debug)]
pub struct PortInfo {
    pub loc: Location,
    pub ty: PortType,
}

/// The `behavior` option name of a pin.
pub fn pin_behavior_name(a: &PinAttributes) -> &'static str {
    if a.tristate {
        "tristate"
    } else {
        match a.pull {
            Some(true) => "pullup",
            Some(false) => "pulldown",
            None => "simple",
        }
    }
}

/// An unported component read from a file: no ports, drawn as a labelled box, saved verbatim.
#[derive(Clone, Debug, PartialEq)]
pub struct OpaqueAttributes {
    /// The library descriptor (`#I/O`, `#Base`, ...) and the factory name.
    pub lib_desc: String,
    pub name: String,
    pub attrs: Vec<(String, String)>,
}

/// `PinAttributes` (values only).
#[derive(Clone, Debug, PartialEq)]
pub struct PinAttributes {
    pub facing: Direction,
    pub width: BitWidth,
    pub output: bool,
    pub tristate: bool,
    /// `Pin.PULL_UP` (`Some(true)`) / `Pin.PULL_DOWN` (`Some(false)`) behavior.
    pub pull: Option<bool>,
    /// `Pin.ATTR_INITIAL`: the value an input pin starts with (not for tristate pins).
    pub initial: u64,
    pub label: String,
    /// `RadixOption.ATTRIBUTE` (always binary for 1-bit pins).
    pub radix: wiring::Radix,
    /// `ProbeAttributes.APPEAR_EVOLUTION_NEW` (toolbox default) vs classic.
    pub new_appearance: bool,
}

impl PinAttributes {
    /// Defaults of `new PinAttributes()`: east, 1 bit, simple, classic appearance (`output`
    /// selects the type attribute only; the default facing is east for both).
    pub fn new(output: bool) -> Self {
        PinAttributes {
            facing: Direction::East,
            width: BitWidth::ONE,
            output,
            tristate: false,
            pull: None,
            initial: 0,
            label: String::new(),
            radix: wiring::Radix::R2,
            new_appearance: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Gate(GateKind, GateAttributes),
    Not(NotAttributes),
    Pin(PinAttributes),
    Clock(ClockAttributes),
    Power(SupplyAttributes),
    Ground(SupplyAttributes),
    /// `DoNotConnect` (NoConnect): only a bit width.
    NoConnect(BitWidth),
    Constant(ConstantAttributes),
    Pull(PullAttributes),
    Splitter(SplitterAttributes),
    FlipFlop(FfKind, FlipFlopAttributes),
    Plexer(PlexKind, PlexerAttributes),
    Register(RegisterAttributes),
    ShiftReg(shiftreg::ShiftAttributes),
    Random(random::RandomAttributes),
    Pla(pla::PlaAttributes),
    Por(por::PorAttributes),
    Rtc(rtc::RtcAttributes),
    Telnet(telnet::TelnetAttributes),
    Ram(MemAttributes),
    Rom(MemAttributes),
    Tunnel(wiring::TunnelAttributes),
    Subcircuit(SubAttributes),
    Arith(ArithKind, ArithAttributes),
    Fp(FpKind, FpAttributes),
    BitAdder(arith::BitAdderAttributes),
    BitFinder(arith::BitFinderAttributes),
    Transistor(transistor::TransAttributes),
    TransGate(transistor::TransAttributes),
    Counter(CounterAttributes),
    Probe(wiring::ProbeAttributes),
    DotMatrix(dotmatrix::DotMatrixAttributes),
    Joystick(dotmatrix::JoystickAttributes),
    Buzzer(dotmatrix::BuzzerAttributes),
    Tty(tty::TtyAttributes),
    Keyboard(tty::KeyboardAttributes),
    /// RGB Video, or the port-extension Buffered RGB Video (`buffered`).
    Video(video::VideoAttributes),
    /// A component of a library that is not ported yet: kept (and saved) as an inert box.
    Opaque(OpaqueAttributes),
    Text(text::TextAttributes),
    Image(image::ImageAttributes),
    Extender(ExtenderAttributes),
    BitSelector(BitSelAttributes),
    Priority(PriorityAttributes),
    Led(LedAttributes),
    SevenSeg(SegmentAttributes),
    HexDigit(SegmentAttributes),
    Button(ButtonAttributes),
    Dip(DipAttributes),
    Buffer(BufferAttributes),
    /// (is inverter, attributes)
    CtlBuffer(bool, CtlBufferAttributes),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub id: u32,
    pub loc: Location,
    pub kind: Kind,
}

/// `Probe.getOffsetBounds(dir, width, RADIX_2, newLayout = false, isPin = true)`.
fn pin_offset_bounds(attrs: &PinAttributes) -> Bounds {
    wiring::probe_offset_bounds_radix(
        attrs.facing,
        attrs.width.width(),
        attrs.radix,
        attrs.new_appearance,
        true,
    )
}

impl Component {
    /// The factory name (`<comp name=...>` in `.circ`).
    pub fn name(&self) -> &str {
        match &self.kind {
            Kind::Subcircuit(a) => &a.name,
            Kind::Arith(k, _) => k.name(),
            Kind::Fp(k, _) => k.name(),
            Kind::BitAdder(_) => arith::BIT_ADDER_NAME,
            Kind::BitFinder(_) => arith::BIT_FINDER_NAME,
            Kind::Transistor(_) => transistor::TRANSISTOR_NAME,
            Kind::TransGate(_) => transistor::TRANSGATE_NAME,
            Kind::Counter(_) => counter::NAME,
            Kind::Probe(_) => wiring::PROBE_NAME,
            Kind::DotMatrix(a) => {
                if a.bar {
                    "LedBar"
                } else {
                    dotmatrix::DOT_MATRIX_NAME
                }
            }
            Kind::Joystick(_) => dotmatrix::JOYSTICK_NAME,
            Kind::Buzzer(_) => dotmatrix::BUZZER_NAME,
            Kind::Tty(_) => tty::TTY_NAME,
            Kind::Keyboard(_) => tty::KEYBOARD_NAME,
            Kind::Video(a) => {
                if a.buffered {
                    video::BUFFERED_NAME
                } else {
                    video::NAME
                }
            }
            Kind::Opaque(a) => &a.name,
            Kind::Text(_) => text::NAME,
            Kind::Image(_) => image::NAME,
            Kind::Extender(_) => misc::EXTENDER_NAME,
            Kind::BitSelector(_) => misc::BIT_SELECTOR_NAME,
            Kind::Priority(_) => misc::PRIORITY_NAME,
            Kind::Led(_) => io::LED_NAME,
            Kind::SevenSeg(_) => io::SEVEN_SEG_NAME,
            Kind::HexDigit(_) => io::HEX_DIGIT_NAME,
            Kind::Button(_) => io::BUTTON_NAME,
            Kind::Dip(_) => io::DIP_NAME,
            Kind::Gate(k, _) => k.name(),
            Kind::Not(_) => gates::NOT_NAME,
            Kind::Pin(_) => "Pin",
            Kind::Clock(_) => wiring::CLOCK_NAME,
            Kind::Power(_) => wiring::POWER_NAME,
            Kind::Ground(_) => wiring::GROUND_NAME,
            Kind::NoConnect(_) => "NoConnect",
            Kind::Constant(_) => wiring::CONSTANT_NAME,
            Kind::Pull(_) => wiring::PULL_NAME,
            Kind::Splitter(_) => splitter::SPLITTER_NAME,
            Kind::FlipFlop(k, _) => k.name(),
            Kind::Plexer(k, _) => k.name(),
            Kind::Register(_) => register::NAME,
            Kind::ShiftReg(_) => shiftreg::NAME,
            Kind::Random(_) => random::NAME,
            Kind::Pla(_) => pla::NAME,
            Kind::Por(_) => por::NAME,
            Kind::Rtc(_) => rtc::NAME,
            Kind::Telnet(_) => telnet::NAME,
            Kind::Ram(_) => ram::RAM_NAME,
            Kind::Rom(_) => ram::ROM_NAME,
            Kind::Tunnel(_) => wiring::TUNNEL_NAME,
            Kind::Buffer(_) => buffers::BUFFER_NAME,
            Kind::CtlBuffer(inv, _) => {
                if *inv {
                    buffers::CTL_INVERTER_NAME
                } else {
                    buffers::CTL_BUFFER_NAME
                }
            }
        }
    }

    pub fn offset_bounds(&self) -> Bounds {
        match &self.kind {
            Kind::Gate(k, a) => gates::offset_bounds(*k, a),
            Kind::Not(a) => gates::not_offset_bounds(a),
            Kind::Pin(a) => pin_offset_bounds(a),
            Kind::Clock(a) => wiring::clock_offset_bounds(a),
            Kind::Power(a) => wiring::power_offset_bounds(a),
            Kind::Ground(a) => wiring::ground_offset_bounds(a),
            Kind::NoConnect(_) => Bounds::create(-5, -5, 10, 10),
            Kind::Constant(a) => wiring::constant_offset_bounds(a),
            Kind::Pull(a) => wiring::pull_offset_bounds(a),
            Kind::Splitter(a) => splitter::offset_bounds(a),
            Kind::FlipFlop(_, a) => memory::offset_bounds(a),
            Kind::Plexer(k, a) => plexers::offset_bounds(*k, a),
            Kind::Register(a) => register::offset_bounds(a),
            Kind::ShiftReg(a) => shiftreg::offset_bounds(a),
            Kind::Random(a) => random::offset_bounds(a),
            Kind::Pla(a) => pla::offset_bounds(a),
            Kind::Por(a) => por::offset_bounds(a),
            Kind::Rtc(a) => rtc::offset_bounds(a),
            Kind::Telnet(_) => telnet::offset_bounds(),
            Kind::Ram(a) | Kind::Rom(a) => ram::offset_bounds(a),
            Kind::Tunnel(a) => wiring::tunnel_offset_bounds(a),
            Kind::Subcircuit(a) => subcircuit::offset_bounds(a),
            Kind::Arith(k, _) => arith::offset_bounds(*k),
            Kind::Fp(k, a) => fparith::offset_bounds(*k, a),
            Kind::BitAdder(a) => arith::bit_adder_offset_bounds(a),
            Kind::BitFinder(_) => arith::bit_finder_offset_bounds(),
            Kind::Transistor(a) => transistor::transistor_offset_bounds(a),
            Kind::TransGate(a) => transistor::transgate_offset_bounds(a),
            Kind::Counter(a) => counter::offset_bounds(a),
            Kind::Probe(a) => wiring::probe_offset_bounds_of(a),
            Kind::DotMatrix(a) => dotmatrix::matrix_offset_bounds(a),
            Kind::Joystick(_) => dotmatrix::joystick_offset_bounds(),
            Kind::Buzzer(a) => dotmatrix::buzzer_offset_bounds(a),
            Kind::Tty(a) => tty::tty_offset_bounds(a),
            Kind::Keyboard(_) => tty::keyboard_offset_bounds(),
            Kind::Video(a) => video::offset_bounds(a),
            Kind::Text(a) => text::offset_bounds(a),
            Kind::Image(a) => a.offset_bounds(),
            Kind::Opaque(a) => {
                Bounds::create(0, 0, (a.name.chars().count() as i32 * 7 + 10).max(30), 20)
            }
            Kind::Extender(_) => misc::extender_offset_bounds(),
            Kind::BitSelector(a) => misc::bitsel_offset_bounds(a),
            Kind::Priority(a) => misc::priority_offset_bounds(a),
            Kind::Led(a) => io::led_offset_bounds(a),
            Kind::SevenSeg(_) => io::seg_offset_bounds(false),
            Kind::HexDigit(_) => io::seg_offset_bounds(true),
            Kind::Button(a) => io::button_offset_bounds(a),
            Kind::Dip(a) => io::dip_offset_bounds(a),
            Kind::Buffer(a) => buffers::buffer_offset_bounds(a),
            Kind::CtlBuffer(inv, a) => buffers::ctl_offset_bounds(*inv, a),
        }
    }

    pub fn bounds(&self) -> Bounds {
        self.offset_bounds().translate(self.loc.x(), self.loc.y())
    }

    /// Width of the data carried at each port (`StdAttr.WIDTH` for these components).
    pub fn port_widths(&self) -> Vec<BitWidth> {
        let w = match &self.kind {
            Kind::Gate(_, a) => a.width,
            Kind::Not(a) => a.width,
            Kind::Pin(a) => a.width,
            Kind::Clock(_) => BitWidth::ONE,
            Kind::Power(a) | Kind::Ground(a) => a.width,
            Kind::NoConnect(w) => *w,
            Kind::Constant(a) => a.width,
            Kind::Pull(_) | Kind::Probe(_) => BitWidth::UNKNOWN, // adopts the bundle's width
            Kind::Tunnel(a) => a.width,
            Kind::Subcircuit(a) => {
                return a.info.ports.iter().map(|p| p.2).collect();
            }
            Kind::SevenSeg(a) => {
                return io::seg_ports(false, a).into_iter().map(|p| p.2).collect();
            }
            Kind::HexDigit(a) => {
                return io::seg_ports(true, a).into_iter().map(|p| p.2).collect();
            }
            Kind::Led(_) | Kind::Button(_) => BitWidth::ONE,
            Kind::Dip(a) => {
                return io::dip_ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Arith(k, a) => {
                return arith::ports(*k, a).into_iter().map(|p| p.2).collect();
            }
            Kind::Fp(k, a) => {
                return fparith::ports(*k, a).into_iter().map(|p| p.2).collect();
            }
            Kind::BitAdder(a) => {
                return arith::bit_adder_ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Transistor(a) => {
                return transistor::transistor_ports(a)
                    .into_iter()
                    .map(|p| p.2)
                    .collect();
            }
            Kind::TransGate(a) => {
                return transistor::transgate_ports(a)
                    .into_iter()
                    .map(|p| p.2)
                    .collect();
            }
            Kind::BitFinder(a) => {
                return arith::bit_finder_ports(a)
                    .into_iter()
                    .map(|p| p.2)
                    .collect();
            }
            Kind::Counter(a) => {
                return counter::ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::DotMatrix(a) => {
                return dotmatrix::matrix_ports(a)
                    .into_iter()
                    .map(|p| p.2)
                    .collect();
            }
            Kind::Joystick(a) => {
                return dotmatrix::joystick_ports(a)
                    .into_iter()
                    .map(|p| p.2)
                    .collect();
            }
            Kind::Buzzer(a) => {
                return dotmatrix::buzzer_ports(a)
                    .into_iter()
                    .map(|p| p.2)
                    .collect();
            }
            Kind::Tty(_) => return tty::tty_ports().into_iter().map(|p| p.2).collect(),
            Kind::Keyboard(_) => return tty::keyboard_ports().into_iter().map(|p| p.2).collect(),
            Kind::Video(a) => return video::ports(a).into_iter().map(|p| p.2).collect(),
            Kind::Opaque(_) | Kind::Text(_) | Kind::Image(_) => return Vec::new(),
            Kind::Extender(a) => {
                return misc::extender_ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::BitSelector(a) => {
                return misc::bitsel_ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Priority(a) => {
                return misc::priority_ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Splitter(a) => {
                return splitter::end_offsets(a)
                    .into_iter()
                    .map(|(_, w)| w)
                    .collect();
            }
            Kind::FlipFlop(..) => BitWidth::ONE,
            Kind::Plexer(k, a) => {
                return plexers::ports(*k, a).into_iter().map(|p| p.2).collect();
            }
            Kind::Register(a) => {
                return register::ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::ShiftReg(a) => {
                return shiftreg::ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Random(a) => {
                return random::ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Pla(a) => {
                return pla::ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Por(_) => {
                return por::ports().into_iter().map(|p| p.2).collect();
            }
            Kind::Telnet(_) => return telnet::ports().into_iter().map(|p| p.2).collect(),
            Kind::Rtc(_) => {
                return rtc::ports().into_iter().map(|p| p.2).collect();
            }
            Kind::Ram(a) | Kind::Rom(a) => {
                return ram::ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::Buffer(a) => {
                return buffers::buffer_ports(a).into_iter().map(|p| p.2).collect();
            }
            Kind::CtlBuffer(inv, a) => {
                return buffers::ctl_ports(*inv, a)
                    .into_iter()
                    .map(|p| p.2)
                    .collect();
            }
        };
        vec![w; self.port_offsets().len()]
    }

    pub fn port_offsets(&self) -> Vec<PortType> {
        match &self.kind {
            Kind::Gate(_, a) => {
                let mut v = vec![PortType::Output];
                v.extend((0..a.inputs).map(|_| PortType::Input));
                v
            }
            Kind::Not(_) => vec![PortType::Output, PortType::Input],
            Kind::Pin(a) => vec![if a.output {
                PortType::Input
            } else {
                PortType::Output
            }],
            Kind::Clock(_) | Kind::Power(_) | Kind::Ground(_) | Kind::Constant(_) => {
                vec![PortType::Output]
            }
            Kind::Pull(_) | Kind::Tunnel(_) | Kind::NoConnect(_) => vec![PortType::InOut],
            Kind::Subcircuit(a) => a.info.ports.iter().map(|p| p.1).collect(),
            Kind::Arith(k, a) => arith::ports(*k, a).into_iter().map(|p| p.1).collect(),
            Kind::Fp(k, a) => fparith::ports(*k, a).into_iter().map(|p| p.1).collect(),
            Kind::BitAdder(a) => arith::bit_adder_ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Transistor(a) => transistor::transistor_ports(a)
                .into_iter()
                .map(|p| p.1)
                .collect(),
            Kind::TransGate(a) => transistor::transgate_ports(a)
                .into_iter()
                .map(|p| p.1)
                .collect(),
            Kind::BitFinder(a) => arith::bit_finder_ports(a)
                .into_iter()
                .map(|p| p.1)
                .collect(),
            Kind::Counter(a) => counter::ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Probe(_) => vec![PortType::Input],
            Kind::DotMatrix(a) => dotmatrix::matrix_ports(a)
                .into_iter()
                .map(|p| p.1)
                .collect(),
            Kind::Joystick(a) => dotmatrix::joystick_ports(a)
                .into_iter()
                .map(|p| p.1)
                .collect(),
            Kind::Buzzer(a) => dotmatrix::buzzer_ports(a)
                .into_iter()
                .map(|p| p.1)
                .collect(),
            Kind::Tty(_) => tty::tty_ports().into_iter().map(|p| p.1).collect(),
            Kind::Keyboard(_) => tty::keyboard_ports().into_iter().map(|p| p.1).collect(),
            Kind::Video(a) => video::ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Opaque(_) | Kind::Text(_) | Kind::Image(_) => Vec::new(),
            Kind::Extender(a) => misc::extender_ports(a).into_iter().map(|p| p.1).collect(),
            Kind::BitSelector(a) => misc::bitsel_ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Priority(a) => misc::priority_ports(a).into_iter().map(|p| p.1).collect(),
            Kind::SevenSeg(a) => io::seg_ports(false, a).into_iter().map(|p| p.1).collect(),
            Kind::HexDigit(a) => io::seg_ports(true, a).into_iter().map(|p| p.1).collect(),
            Kind::Led(_) => vec![PortType::Input],
            Kind::Button(_) => vec![PortType::Output],
            Kind::Dip(a) => io::dip_ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Splitter(a) => vec![PortType::InOut; a.fanout as usize + 1],
            Kind::FlipFlop(k, a) => memory::ports(*k, a).into_iter().map(|(_, t)| t).collect(),
            Kind::Register(a) => register::ports(a).into_iter().map(|p| p.1).collect(),
            Kind::ShiftReg(a) => shiftreg::ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Random(a) => random::ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Pla(a) => pla::ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Por(_) => por::ports().into_iter().map(|p| p.1).collect(),
            Kind::Rtc(_) => rtc::ports().into_iter().map(|p| p.1).collect(),
            Kind::Telnet(_) => telnet::ports().into_iter().map(|p| p.1).collect(),
            Kind::Ram(a) | Kind::Rom(a) => ram::ports(a).into_iter().map(|p| p.1).collect(),
            Kind::Buffer(a) => buffers::buffer_ports(a).into_iter().map(|p| p.1).collect(),
            Kind::CtlBuffer(inv, a) => buffers::ctl_ports(*inv, a)
                .into_iter()
                .map(|p| p.1)
                .collect(),
            Kind::Plexer(k, a) => plexers::ports(*k, a)
                .into_iter()
                .map(|p| {
                    if p.1 {
                        PortType::Input
                    } else {
                        PortType::Output
                    }
                })
                .collect(),
        }
    }

    /// `WireRepair.shouldRepairWire(new WireRepairData(wire, point))` of this component's feature
    /// (false when the component has none).
    pub fn should_repair_wire(&self, point: Location) -> bool {
        match &self.kind {
            Kind::Splitter(_) | Kind::Transistor(_) | Kind::TransGate(_) => true,
            Kind::Gate(GateKind::Or | GateKind::Nor | GateKind::Xor | GateKind::Xnor, _) => {
                point != self.loc
            }
            Kind::CtlBuffer(..) => self.ports().get(2).is_some_and(|p| p.loc == point),
            _ => false,
        }
    }

    pub fn ports(&self) -> Vec<PortInfo> {
        let offs: Vec<Location> = match &self.kind {
            Kind::Gate(k, a) => gates::port_offsets(*k, a),
            Kind::Not(a) => gates::not_port_offsets(a),
            Kind::Pin(_)
            | Kind::Clock(_)
            | Kind::Power(_)
            | Kind::Ground(_)
            | Kind::Constant(_)
            | Kind::Pull(_)
            | Kind::Tunnel(_) => {
                vec![Location::create(0, 0, true)]
            }
            Kind::Subcircuit(a) => a.info.ports.iter().map(|p| p.0).collect(),
            Kind::SevenSeg(a) => io::seg_ports(false, a).into_iter().map(|p| p.0).collect(),
            Kind::HexDigit(a) => io::seg_ports(true, a).into_iter().map(|p| p.0).collect(),
            Kind::Led(_) | Kind::Button(_) | Kind::NoConnect(_) => {
                vec![Location::create(0, 0, true)]
            }
            Kind::Dip(a) => io::dip_ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Arith(k, a) => arith::ports(*k, a).into_iter().map(|p| p.0).collect(),
            Kind::Fp(k, a) => fparith::ports(*k, a).into_iter().map(|p| p.0).collect(),
            Kind::BitAdder(a) => arith::bit_adder_ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Transistor(a) => transistor::transistor_ports(a)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            Kind::TransGate(a) => transistor::transgate_ports(a)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            Kind::BitFinder(a) => arith::bit_finder_ports(a)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            Kind::Counter(a) => counter::ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Probe(_) => vec![Location::create(0, 0, true)],
            Kind::DotMatrix(a) => dotmatrix::matrix_ports(a)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            Kind::Joystick(a) => dotmatrix::joystick_ports(a)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            Kind::Buzzer(a) => dotmatrix::buzzer_ports(a)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            Kind::Tty(_) => tty::tty_ports().into_iter().map(|p| p.0).collect(),
            Kind::Keyboard(_) => tty::keyboard_ports().into_iter().map(|p| p.0).collect(),
            Kind::Video(a) => video::ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Opaque(_) | Kind::Text(_) | Kind::Image(_) => Vec::new(),
            Kind::Extender(a) => misc::extender_ports(a).into_iter().map(|p| p.0).collect(),
            Kind::BitSelector(a) => misc::bitsel_ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Priority(a) => misc::priority_ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Splitter(a) => splitter::end_offsets(a)
                .into_iter()
                .map(|(l, _)| l)
                .collect(),
            Kind::FlipFlop(k, a) => memory::ports(*k, a).into_iter().map(|(l, _)| l).collect(),
            Kind::Plexer(k, a) => plexers::ports(*k, a).into_iter().map(|p| p.0).collect(),
            Kind::Register(a) => register::ports(a).into_iter().map(|p| p.0).collect(),
            Kind::ShiftReg(a) => shiftreg::ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Random(a) => random::ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Pla(a) => pla::ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Por(_) => por::ports().into_iter().map(|p| p.0).collect(),
            Kind::Rtc(_) => rtc::ports().into_iter().map(|p| p.0).collect(),
            Kind::Telnet(_) => telnet::ports().into_iter().map(|p| p.0).collect(),
            Kind::Ram(a) | Kind::Rom(a) => ram::ports(a).into_iter().map(|p| p.0).collect(),
            Kind::Buffer(a) => buffers::buffer_ports(a).into_iter().map(|p| p.0).collect(),
            Kind::CtlBuffer(inv, a) => buffers::ctl_ports(*inv, a)
                .into_iter()
                .map(|p| p.0)
                .collect(),
        };
        offs.iter()
            .zip(self.port_offsets())
            .map(|(o, ty)| PortInfo {
                loc: self.loc.translate(o.x(), o.y()),
                ty,
            })
            .collect()
    }

    /// The label text field (`InstanceTextField`): (text, x, y, halign, valign) in absolute
    /// coordinates, for the components that have one.
    pub fn label_field(&self) -> Option<(String, i32, i32, i32, i32)> {
        let bds = self.bounds();
        match &self.kind {
            Kind::Gate(k, a) => {
                if a.label.is_empty() {
                    return None;
                }
                let axis = a.size / 2
                    + if matches!(k, GateKind::Nand | GateKind::Nor | GateKind::Xnor) {
                        10
                    } else {
                        0
                    };
                let perp = 0; // AppPreferences.GATE_SHAPE is "shaped" (rectangular adds 6)
                let (x, y) = (self.loc.x(), self.loc.y());
                let (cx, cy) = match a.facing {
                    Direction::North => (x + perp, y + axis),
                    Direction::South => (x - perp, y - axis),
                    Direction::West => (x + axis, y - perp),
                    Direction::East => (x - axis, y + perp),
                };
                Some((a.label.clone(), cx, cy, H_CENTER, V_CENTER))
            }
            Kind::Not(a) => {
                if a.label.is_empty() {
                    return None;
                }
                // `NotGate.configureLabel(instance, false, null)`
                let (x, y, halign);
                if matches!(a.facing, Direction::North | Direction::South) {
                    x = bds.x() + bds.width() / 2 + 2;
                    y = bds.y() - 2;
                    halign = H_LEFT;
                } else {
                    y = bds.y();
                    x = bds.x() + bds.width() / 2;
                    halign = H_CENTER;
                }
                Some((a.label.clone(), x, y, halign, V_BASELINE))
            }
            Kind::Pin(PinAttributes { label, facing, .. })
            | Kind::Clock(ClockAttributes { label, facing, .. }) => {
                if label.is_empty() {
                    return None;
                }
                Some(Self::compute_label_west(label, *facing, bds))
            }
            Kind::FlipFlop(_, a) => memory::label_field(a, self.loc),
            Kind::Register(a) => register::label_field(a, self.loc),
            Kind::ShiftReg(a) => shiftreg::label_field(a, self.loc),
            Kind::Random(a) => random::label_field(a, self.loc),
            Kind::Telnet(a) => telnet::label_field(a, self.loc),
            Kind::Pla(a) => pla::label_field(a, self.loc),
            Kind::Ram(a) | Kind::Rom(a) => ram::label_field(a, self.loc),
            Kind::Buffer(a) => buffers::label_field(&a.label, a.facing, bds, None),
            Kind::Subcircuit(a) => subcircuit::label_field(a, self.loc),
            Kind::SevenSeg(a) => io::seg_label_field(false, a, self.loc),
            Kind::HexDigit(a) => io::seg_label_field(true, a, self.loc),
            Kind::Led(a) => io::led_label_field(a, self.loc),
            Kind::DotMatrix(a) => dotmatrix::matrix_label_field(a, self.loc),
            Kind::Buzzer(a) => dotmatrix::buzzer_label_field(a, self.loc),
            Kind::Probe(a) => {
                if a.label.is_empty() {
                    return None;
                }
                let (x, y, h, v) =
                    io::compute_label_field(8, LabelLoc::Dir(a.label_loc), a.facing, bds);
                Some((a.label.clone(), x, y, h, v))
            }
            Kind::Counter(a) => counter::label_field(a, self.loc),
            Kind::Button(a) => io::button_label_field(a, self.loc),
            Kind::Dip(a) => io::dip_label_field(a, self.loc),
            // Tunnel: the original draws its label in `paintGhost` (black); the text field set
            // up by `Tunnel.configureLabel` never shows up in the reference render.
            Kind::CtlBuffer(inv, a) => {
                let ctl = buffers::ctl_ports(*inv, a)[2].0;
                let ctl = self.loc.translate(ctl.x(), ctl.y());
                buffers::label_field(&a.label, a.facing, bds, Some(ctl))
            }
            _ => None,
        }
    }

    /// `Instance.computeLabelTextField(AVOID_LEFT)` with the default label location (west).
    fn compute_label_west(
        label: &str,
        facing: Direction,
        bds: Bounds,
    ) -> (String, i32, i32, i32, i32) {
        const AVOID_LEFT: i32 = 8;
        // The avoid mask rotates with the facing; only a west-facing component keeps AVOID_LEFT.
        let avoid = match facing {
            Direction::North => ((AVOID_LEFT) & 0xf) >> 3,
            Direction::East => ((AVOID_LEFT << 2) & 0xf) | (((AVOID_LEFT) & 0xf) >> 2),
            Direction::South => ((AVOID_LEFT << 3) & 0xf) | (((AVOID_LEFT) & 0xf) >> 1),
            Direction::West => AVOID_LEFT,
        };
        let x = bds.x() - 2;
        let mut y = bds.y() + bds.height() / 2;
        let mut valign = V_CENTER;
        if avoid & AVOID_LEFT != 0 {
            y -= 2;
            valign = V_BOTTOM;
        }
        (label.to_string(), x, y, H_RIGHT, valign)
    }

    /// `Component.contains(loc)`.
    pub fn contains(&self, loc: Location) -> bool {
        let rel = Location::create(loc.x() - self.loc.x(), loc.y() - self.loc.y(), false);
        match &self.kind {
            Kind::Gate(k, a) => gates::contains(*k, a, rel),
            Kind::Splitter(a) => splitter::contains(a, rel),
            Kind::Transistor(a) | Kind::TransGate(a) => {
                transistor::contains(a, rel, self.bounds().contains(loc))
            }
            Kind::Plexer(k, a) => plexers::contains(*k, a, rel),
            // `Video` is a `ManagedComponent`: `AbstractComponent.contains` = `bds.contains(pt, 1)`
            Kind::Video(_) => self.bounds().contains_err(loc, 1),
            Kind::Subcircuit(a) => {
                self.bounds().contains(loc) && crate::subcircuit::contains(a, rel)
            }
            _ => self.bounds().contains(loc),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Wire {
    pub id: u32,
    pub e0: Location,
    pub e1: Location,
}

impl Wire {
    /// `Wire.create(e0, e1)`: endpoints ordered along the wire's axis.
    pub fn create(id: u32, a: Location, b: Location) -> Wire {
        let x_equal = a.x() == b.x();
        let swap = if x_equal {
            a.y() > b.y()
        } else {
            a.x() > b.x()
        };
        if swap {
            Wire { id, e0: b, e1: a }
        } else {
            Wire { id, e0: a, e1: b }
        }
    }

    /// `isXEqual`
    pub fn is_vertical(&self) -> bool {
        self.e0.x() == self.e1.x()
    }

    pub fn is_parallel(&self, other: &Wire) -> bool {
        self.is_vertical() == other.is_vertical()
    }

    /// `Wire.contains(Location)`. QUIRK (kept): tolerates +-2 in the cross-axis coordinate.
    pub fn contains(&self, q: Location) -> bool {
        if self.is_vertical() {
            let wx = self.e0.x();
            q.x() >= wx - 2 && q.x() <= wx + 2 && self.e0.y() <= q.y() && q.y() <= self.e1.y()
        } else {
            let wy = self.e0.y();
            q.y() >= wy - 2 && q.y() <= wy + 2 && self.e0.x() <= q.x() && q.x() <= self.e1.x()
        }
    }

    fn overlaps_range(&self, q0: Location, q1: Location, include_ends: bool) -> bool {
        if self.is_vertical() {
            let x0 = q0.x();
            if x0 != q1.x() || x0 != self.e0.x() {
                return false;
            }
            if include_ends {
                self.e1.y() >= q0.y() && self.e0.y() <= q1.y()
            } else {
                self.e1.y() > q0.y() && self.e0.y() < q1.y()
            }
        } else {
            let y0 = q0.y();
            if y0 != q1.y() || y0 != self.e0.y() {
                return false;
            }
            if include_ends {
                self.e1.x() >= q0.x() && self.e0.x() <= q1.x()
            } else {
                self.e1.x() > q0.x() && self.e0.x() < q1.x()
            }
        }
    }

    pub fn overlaps(&self, other: &Wire, include_ends: bool) -> bool {
        self.overlaps_range(other.e0, other.e1, include_ends)
    }

    /// `WireIterator`: the locations along the wire in steps of 10 (ends included).
    pub fn points(&self) -> Vec<Location> {
        let (mut cx, mut cy) = (self.e0.x(), self.e0.y());
        let (mut dest_x, mut dest_y) = (self.e1.x(), self.e1.y());
        let dx = (dest_x - cx).signum() * 10;
        let dy = (dest_y - cy).signum() * 10;
        if (dest_x - cx) % 10 != 0 {
            dest_x = cx + dx * ((dest_x - cx) / 10);
        }
        if (dest_y - cy) % 10 != 0 {
            dest_y = cy + dy * ((dest_y - cy) / 10);
        }
        let mut out = Vec::new();
        loop {
            out.push(Location::create(cx, cy, true));
            let done = cx == dest_x && cy == dest_y;
            cx += dx;
            cy += dy;
            if done || (dx == 0 && dy == 0) {
                break;
            }
        }
        out
    }

    /// True if `p` lies strictly inside the segment (not at an endpoint).
    pub fn contains_interior(&self, p: Location) -> bool {
        p != self.e0 && p != self.e1 && self.contains(p)
    }
}

/// `CircuitAttributes` of a circuit itself (the static attributes).
#[derive(Clone, Debug, PartialEq)]
pub struct CircuitAttrs {
    pub appearance: AppearStyle,
    /// `circuitnamedboxfixedsize`
    pub fixed_size: bool,
    pub label: String,
    pub label_up: Direction,
    pub label_font: Option<String>,
    /// `CircuitAttributes.SIMULATION_FREQUENCY` (hidden attribute, ticks per second)
    pub sim_freq: f64,
    /// `<appear>` element of a custom appearance.
    pub custom: Option<CustomAppearance>,
}

impl Default for CircuitAttrs {
    fn default() -> Self {
        CircuitAttrs {
            appearance: AppearStyle::Classic,
            // `CircuitAttributes.STATIC_DEFAULTS`: the fixed-size box flag defaults to false
            fixed_size: false,
            label: String::new(),
            label_up: Direction::East,
            label_font: None,
            sim_freq: 1.0,
            custom: None,
        }
    }
}

#[derive(Default, Clone, Debug)]
pub struct Circuit {
    pub name: String,
    /// Key of the library file this circuit was loaded from (`None` = it belongs to the project).
    pub lib_key: Option<String>,
    pub attrs: CircuitAttrs,
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    next_id: u32,
    version: u64,
    /// Lookup tables rebuilt when `version` changes (`CircuitPoints` / the component set).
    cache: std::cell::RefCell<LookupCache>,
}

#[derive(Default, Clone, Debug)]
struct LookupCache {
    /// `version + 1` the tables were built for (0 = never built).
    built_for: u64,
    /// Position in `components` by component id (ids are handed out sequentially).
    pos: Vec<u32>,
    wire_ends:
        std::collections::HashSet<Location, std::hash::BuildHasherDefault<crate::fxmap::FxHasher>>,
    comps_at: crate::fxmap::FastMap<Location, Vec<u32>>,
    /// `Component::ports()` per component id (the simulation asks for them on every propagation)
    ports: Vec<Vec<PortInfo>>,
    len: usize,
}

impl Circuit {
    /// Whether `a` (a subcircuit component) refers to this circuit.
    pub fn is_target_of(&self, a: &crate::subcircuit::SubAttributes) -> bool {
        self.name == a.name && self.lib_key == a.lib
    }

    pub fn new(name: &str) -> Circuit {
        Circuit {
            name: name.to_string(),
            ..Default::default()
        }
    }

    /// Structural version, bumped by every edit (`CircuitWires.connectivity` invalidation).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Used by undo/redo to keep the structural version monotonic across restores.
    pub fn set_version(&mut self, v: u64) {
        self.version = v;
    }

    fn alloc_id(&mut self) -> u32 {
        self.version += 1;
        self.next_id += 1;
        self.next_id
    }

    pub fn add_component(&mut self, loc: Location, kind: Kind) -> u32 {
        let id = self.alloc_id();
        self.components.push(Component { id, loc, kind });
        id
    }

    /// Rebuilds the lookup tables if the circuit changed.
    fn with_cache<R>(&self, f: impl FnOnce(&LookupCache) -> R) -> R {
        self.ensure_cache();
        f(&self.cache.borrow())
    }

    fn ensure_cache(&self) {
        let stale = {
            let cache = self.cache.borrow();
            cache.built_for != self.version + 1 || cache.len != self.components.len()
        };
        if stale {
            let top = self.components.iter().map(|c| c.id as usize + 1).max();
            let mut pos = vec![u32::MAX; top.unwrap_or(0)];
            let mut comps_at: crate::fxmap::FastMap<Location, Vec<u32>> = Default::default();
            let mut ports = vec![Vec::new(); pos.len()];
            for (i, c) in self.components.iter().enumerate() {
                pos[c.id as usize] = i as u32;
                let ps = c.ports();
                for p in &ps {
                    comps_at.entry(p.loc).or_default().push(c.id);
                }
                ports[c.id as usize] = ps;
            }
            let mut wire_ends: std::collections::HashSet<
                Location,
                std::hash::BuildHasherDefault<crate::fxmap::FxHasher>,
            > = Default::default();
            wire_ends.reserve(self.wires.len() * 2);
            for w in &self.wires {
                wire_ends.insert(w.e0);
                wire_ends.insert(w.e1);
            }
            *self.cache.borrow_mut() = LookupCache {
                built_for: self.version + 1,
                pos,
                wire_ends,
                comps_at,
                ports,
                len: self.components.len(),
            };
        }
    }

    /// `comp.ports()` without recomputing it (cached until the circuit changes). The result
    /// borrows the cache: do not mutate the circuit while holding it.
    pub fn comp_ports(&self, comp: &Component) -> std::cell::Ref<'_, [PortInfo]> {
        self.ensure_cache();
        std::cell::Ref::map(self.cache.borrow(), |c| {
            c.ports
                .get(comp.id as usize)
                .map_or(&[][..], |v| v.as_slice())
        })
    }

    pub fn component(&self, id: u32) -> Option<&Component> {
        let i = self.with_cache(|c| c.pos.get(id as usize).copied())?;
        self.components.get(i as usize).filter(|c| c.id == id)
    }

    pub fn remove_component(&mut self, id: u32) {
        self.version += 1;
        self.components.retain(|c| c.id != id);
    }

    pub fn remove_wire(&mut self, id: u32) {
        self.version += 1;
        self.wires.retain(|w| w.id != id);
    }

    pub fn move_component(&mut self, id: u32, dx: i32, dy: i32) {
        self.version += 1;
        if let Some(c) = self.components.iter_mut().find(|c| c.id == id) {
            c.loc = c.loc.translate(dx, dy);
        }
    }

    pub fn move_wire(&mut self, id: u32, dx: i32, dy: i32) {
        self.version += 1;
        if let Some(w) = self.wires.iter_mut().find(|w| w.id == id) {
            w.e0 = w.e0.translate(dx, dy);
            w.e1 = w.e1.translate(dx, dy);
        }
    }

    /// Adds a wire as a transaction: `CircuitMutation.add` then `WireRepair`.
    pub fn add_wire(&mut self, a: Location, b: Location) {
        if a == b {
            return;
        }
        self.push_wire(a, b);
        self.repair_wires();
    }

    /// Adds a wire exactly as stored in a file (no junction splitting).
    pub fn add_wire_raw(&mut self, e0: Location, e1: Location) {
        if e0 == e1 {
            return;
        }
        self.push_wire(e0, e1);
    }

    fn push_wire(&mut self, e0: Location, e1: Location) {
        if e0 == e1 {
            return;
        }
        // No duplicates.
        if self
            .wires
            .iter()
            .any(|w| (w.e0 == e0 && w.e1 == e1) || (w.e0 == e1 && w.e1 == e0))
        {
            return;
        }
        let id = self.alloc_id();
        self.wires.push(Wire::create(id, e0, e1));
    }

    /// `Circuit.getBounds(Graphics)` (component text fields are not included yet).
    /// QUIRK (kept): the wire bounds from `CircuitWires.recomputeBounds` are one unit larger
    /// than the wires' extent (`xmax - xmin + 1`).
    pub fn bounds(&self) -> Bounds {
        let wire_bounds = if self.wires.is_empty() {
            Bounds::EMPTY_BOUNDS
        } else {
            let (mut xmin, mut ymin) = (self.wires[0].e0.x(), self.wires[0].e0.y());
            let (mut xmax, mut ymax) = (self.wires[0].e1.x(), self.wires[0].e1.y());
            for w in &self.wires[1..] {
                xmin = xmin.min(w.e0.x());
                xmax = xmax.max(w.e1.x());
                ymin = ymin.min(w.e0.y());
                ymax = ymax.max(w.e1.y());
            }
            Bounds::create(xmin, ymin, xmax - xmin + 1, ymax - ymin + 1)
        };
        let (mut x_min, mut y_min, mut x_max, mut y_max) = if wire_bounds.is_empty_bounds() {
            (i32::MAX, i32::MAX, i32::MIN, i32::MIN)
        } else {
            (
                wire_bounds.x(),
                wire_bounds.y(),
                wire_bounds.x() + wire_bounds.width(),
                wire_bounds.y() + wire_bounds.height(),
            )
        };
        for c in &self.components {
            let b = c.bounds();
            x_min = x_min.min(b.x());
            x_max = x_max.max(b.x() + b.width());
            y_min = y_min.min(b.y());
            y_max = y_max.max(b.y() + b.height());
        }
        if x_min > x_max || y_min > y_max {
            return Bounds::EMPTY_BOUNDS;
        }
        Bounds::create(x_min, y_min, x_max - x_min, y_max - y_min)
    }

    /// Edits a component attribute as a transaction (ends may move, so wires are repaired).
    pub fn set_attr(&mut self, id: u32, name: &str, val: &str) -> Result<(), String> {
        let c = self
            .components
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or("no such component")?;
        c.set_attr(name, val)?;
        self.version += 1;
        self.repair_wires();
        Ok(())
    }

    /// First component containing `loc`, as `getAllContaining(loc).iterator().next()` picks it.
    /// QUIRK (kept): that is the earliest added one, not the one drawn on top.
    pub fn component_at(&self, loc: Location) -> Option<&Component> {
        self.components.iter().find(|c| c.contains(loc))
    }

    pub fn wire_by_id(&self, id: u32) -> Option<&Wire> {
        self.wires.iter().find(|w| w.id == id)
    }

    pub fn wire_at(&self, loc: Location) -> Option<&Wire> {
        self.wires.iter().rev().find(|w| {
            let (x0, x1) = (w.e0.x().min(w.e1.x()), w.e0.x().max(w.e1.x()));
            let (y0, y1) = (w.e0.y().min(w.e1.y()), w.e0.y().max(w.e1.y()));
            loc.x() >= x0 - 3 && loc.x() <= x1 + 3 && loc.y() >= y0 - 3 && loc.y() <= y1 + 3
        })
    }

    /// Number of wire ends / ports meeting at `loc` (`CircuitPoints.getComponentCount`).
    /// `Circuit.getWires(loc)`: the wires with an end at `loc`.
    pub fn wires_with_end(&self, loc: Location) -> Vec<u32> {
        self.wires
            .iter()
            .filter(|w| w.e0 == loc || w.e1 == loc)
            .map(|w| w.id)
            .collect()
    }

    /// `Circuit.getNonWires(loc)`: the components with an end (port) at `loc`.
    pub fn non_wires_at(&self, loc: Location) -> Vec<u32> {
        self.components
            .iter()
            .filter(|c| c.ports().iter().any(|p| p.loc == loc))
            .map(|c| c.id)
            .collect()
    }

    pub fn component_count_at(&self, loc: Location) -> usize {
        self.wires
            .iter()
            .filter(|w| w.e0 == loc || w.e1 == loc)
            .count()
            + self
                .components
                .iter()
                .flat_map(|c| c.ports())
                .filter(|p| p.loc == loc)
                .count()
    }

    /// `Circuit.isConnected(loc, ignore)`
    pub fn is_connected(&self, loc: Location, own_id: u32) -> bool {
        self.with_cache(|c| {
            c.wire_ends.contains(&loc)
                || c.comps_at
                    .get(&loc)
                    .is_some_and(|ids| ids.iter().any(|id| *id != own_id))
        })
    }

    // ---- painting ----

    /// `Circuit.draw`: wires, junction dots, then components.
    /// Probes remember the width of the last value they saw (`Probe.propagate` sets the shared
    /// attribute); a simulation that ran on another copy of the circuit (the auto-tick worker)
    /// leaves this copy behind, so it is brought up to date from the state before painting.
    pub fn sync_probe_widths(&self, sim: &Simulation) {
        for c in &self.components {
            if let Kind::Probe(a) = &c.kind {
                if let Some(v) = sim.io_value(c.id) {
                    a.width.set(v.width());
                }
            }
        }
    }

    pub fn paint(&self, g: &mut dyn Graphics, show_state: bool, sim: &Simulation) {
        self.paint_hiding(g, show_state, sim, None);
    }

    /// `Circuit.draw(context, hidden)` where `hidden` is at most one wire (`WiringTool.getHiddenComponents`).
    pub fn paint_hiding(
        &self,
        g: &mut dyn Graphics,
        show_state: bool,
        sim: &Simulation,
        hidden_wire: Option<u32>,
    ) {
        self.sync_probe_widths(sim);
        let component_color = Color::BLACK;
        g.set_color(Color::BLACK);
        g.set_stroke_width(f64::from(WIRE_WIDTH));
        let valid = sim.is_valid();
        // Only what intersects the clip (plus a margin for labels and thick strokes) is drawn;
        // the pixels are identical, a big CPU circuit just costs far less per frame.
        let vis = g.clip_bounds().map(|r| {
            (
                r.x - 150,
                r.y - 150,
                r.x + r.width + 150,
                r.y + r.height + 150,
            )
        });
        let outside = |x0: i32, y0: i32, x1: i32, y1: i32| {
            vis.is_some_and(|(vx0, vy0, vx1, vy1)| {
                x1.max(x0) < vx0 || x0.min(x1) > vx1 || y1.max(y0) < vy0 || y0.min(y1) > vy1
            })
        };
        for w in &self.wires {
            if hidden_wire == Some(w.id) || outside(w.e0.x(), w.e0.y(), w.e1.x(), w.e1.y()) {
                continue;
            }
            // CircuitWires.draw
            let color = if !sim.bundle_valid_at(w.e0) {
                Color::from_rgb(0xFF7B00) // Value.widthErrorColor
            } else if !show_state {
                Color::BLACK
            } else if !valid {
                Value::NIL.color()
            } else {
                sim.bus_value_at(w.e0).color()
            };
            g.set_color(color);
            let width = if sim.is_bus_at(w.e0) {
                WIRE_WIDTH_BUS
            } else {
                WIRE_WIDTH
            };
            g.set_stroke_width(f64::from(width));
            g.draw_line(w.e0.x(), w.e0.y(), w.e1.x(), w.e1.y());
        }
        // Junction dots where more than two things meet.
        let mut seen: std::collections::HashSet<Location> = std::collections::HashSet::new();
        let mut counts: Option<std::collections::HashMap<Location, usize>> = None;
        for w in &self.wires {
            for p in [w.e0, w.e1] {
                if outside(p.x(), p.y(), p.x(), p.y()) {
                    continue;
                }
                if seen.insert(p) {
                    // `component_count_at` for every point, counted once per paint
                    let counts = counts.get_or_insert_with(|| {
                        let mut m: std::collections::HashMap<Location, usize> =
                            std::collections::HashMap::new();
                        for w in &self.wires {
                            *m.entry(w.e0).or_default() += 1;
                            *m.entry(w.e1).or_default() += 1;
                        }
                        for c in &self.components {
                            for p in c.ports() {
                                *m.entry(p.loc).or_default() += 1;
                            }
                        }
                        m
                    });
                    if counts.get(&p).copied().unwrap_or(0) > 2 {
                        let color = if !sim.bundle_valid_at(p) {
                            Color::from_rgb(0xFF7B00)
                        } else if show_state {
                            if valid {
                                sim.value_at(p).color()
                            } else {
                                Value::NIL.color()
                            }
                        } else {
                            Color::BLACK
                        };
                        g.set_color(color);
                        let bus = sim.is_bus_at(p);
                        let base = if bus { WIRE_WIDTH_BUS } else { WIRE_WIDTH };
                        let radius = (f64::from(base) * DOT_MULTIPLY_FACTOR) as i32;
                        let radius = (f64::from(radius) * DOT_MULTIPLY_FACTOR) as i32;
                        g.fill_oval(p.x() - radius, p.y() - radius, radius * 2, radius * 2);
                    }
                }
            }
        }
        for c in &self.components {
            if vis.is_some() {
                let b = c.bounds();
                if outside(b.x(), b.y(), b.x() + b.width(), b.y() + b.height()) {
                    continue;
                }
            }
            let pv: Vec<Value> = c.ports().iter().map(|p| sim.value_at(p.loc)).collect();
            // `Circuit.drawComponents`: each component paints on a fresh copy of the graphics
            // (black, stroke width 1).
            g.save();
            g.set_color(Color::BLACK);
            g.set_stroke_width(1.0);
            self.paint_component(g, c, show_state, &pv, component_color, sim);
            g.restore();
        }
    }

    fn paint_component(
        &self,
        g: &mut dyn Graphics,
        c: &Component,
        show_state: bool,
        port_values: &[Value],
        component_color: Color,
        sim: &Simulation,
    ) {
        let show = show_state && !port_values.is_empty();
        let info = PaintInfo {
            loc: c.loc,
            ghost: false,
            show_state: show,
            print_view: false,
            port_values,
            component_color,
        };
        match &c.kind {
            Kind::Gate(k, a) => gates::paint_instance(g, &info, *k, a),
            Kind::Not(a) => gates::paint_not(g, &info, a),
            Kind::Clock(a) => {
                let sending = sim.clock_sending(c.id).unwrap_or(Value::UNKNOWN);
                wiring::paint_clock(g, &info, a, sending);
            }
            Kind::Power(a) => wiring::paint_supply_instance(g, &info, a, false),
            Kind::Ground(a) => wiring::paint_supply_instance(g, &info, a, true),
            Kind::NoConnect(_) => wiring::paint_no_connect(g, &info, false),
            Kind::Constant(a) => wiring::paint_constant(g, &info, a),
            Kind::Pull(a) => wiring::paint_pull(g, &info, a),
            Kind::Tunnel(a) => wiring::paint_tunnel(g, &info, a),
            Kind::Subcircuit(a) => subcircuit::paint(g, &info, a),
            Kind::Arith(k, a) => arith::paint(g, &info, *k, a),
            Kind::Fp(k, a) => fparith::paint(g, &info, *k, a),
            Kind::BitAdder(a) => arith::paint_bit_adder(g, &info, a),
            Kind::BitFinder(a) => arith::paint_bit_finder(g, &info, a),
            Kind::Transistor(a) => transistor::paint_transistor(g, &info, a),
            Kind::TransGate(a) => transistor::paint_transgate(g, &info, a),
            Kind::Counter(a) => counter::paint(g, &info, a, sim.ff_value(c.id)),
            Kind::Probe(a) => {
                wiring::paint_probe(g, &info, a, sim.io_value(c.id).unwrap_or(Value::NIL))
            }
            Kind::DotMatrix(a) => dotmatrix::paint_matrix(
                g,
                &info,
                a,
                sim.matrix_state(c.id),
                i64::from(sim.tick_count()),
            ),
            Kind::Joystick(a) => dotmatrix::paint_joystick(g, &info, a),
            Kind::Buzzer(a) => dotmatrix::paint_buzzer(g, &info, a),
            Kind::Tty(a) => tty::paint_tty(g, &info, a, sim.tty_state(c.id)),
            Kind::Keyboard(a) => tty::paint_keyboard(g, &info, a, sim.keyboard_data(c.id)),
            Kind::Video(a) => video::paint(g, &info, a, sim.video_state(c.id), video::blink_now()),
            Kind::Extender(a) => misc::paint_extender(g, &info, a),
            Kind::BitSelector(a) => misc::paint_bitsel(g, &info, a),
            Kind::Priority(a) => misc::paint_priority(g, &info, a),
            Kind::Opaque(a) => paint_opaque(g, &info, a),
            Kind::Text(a) => text::paint(g, &info, a),
            Kind::Image(a) => image::paint(g, &info, a),
            Kind::SevenSeg(a) => io::paint_segments(g, &info, false, a, sim.seg_summary(c.id)),
            Kind::HexDigit(a) => io::paint_segments(g, &info, true, a, sim.seg_summary(c.id)),
            Kind::Led(a) => io::paint_led(g, &info, a, sim.io_value(c.id)),
            Kind::Button(a) => io::paint_button(g, &info, a, sim.io_value(c.id)),
            Kind::Dip(a) => io::paint_dip(g, &info, a, sim.dip_state(c.id)),
            Kind::FlipFlop(k, a) => memory::paint(g, &info, *k, a, sim.ff_value(c.id)),
            Kind::Plexer(k, a) => plexers::paint(g, &info, *k, a),
            Kind::Register(a) => register::paint(g, &info, a, sim.ff_value(c.id)),
            Kind::ShiftReg(a) => shiftreg::paint(g, &info, a, sim.shift_data(c.id)),
            Kind::Random(a) => random::paint(g, &info, a, sim.random_data(c.id)),
            Kind::Pla(a) => pla::paint(g, &info, a),
            Kind::Por(a) => por::paint(g, &info, a),
            Kind::Rtc(a) => rtc::paint(g, &info, a),
            Kind::Telnet(a) => telnet::paint(g, &info, a),
            Kind::Ram(a) | Kind::Rom(a) => ram::paint(g, &info, a, sim.mem_state(c.id)),
            Kind::Buffer(a) => buffers::paint_buffer(g, &info, a),
            Kind::CtlBuffer(inv, a) => buffers::paint_ctl(g, &info, *inv, a),
            Kind::Splitter(a) => {
                // Legacy appearance is not ported; it falls back to the standard drawing.
                let values: Option<&dyn splitter::ValueAt> =
                    if show_state { Some(sim) } else { None };
                splitter::draw_lines(g, a, c.loc, values);
                splitter::draw_labels(g, a, c.loc);
                let offs: Vec<Location> = splitter::end_offsets(a)
                    .into_iter()
                    .map(|(l, _)| l)
                    .collect();
                gates::draw_ports(g, &info, &offs);
            }
            Kind::Pin(a) => {
                let st = sim.pin_state(c.id);
                paint_pin(
                    g,
                    &info,
                    a,
                    c.bounds(),
                    st.map(|p| p.found),
                    st.map(|p| p.intended),
                );
            }
        }
        // `InstanceComponent.drawLabel` -> `InstanceTextField.draw`: label font, default label
        // colour (blue in the light theme), on a copy of the graphics state.
        if let Some((text, x, y, halign, valign)) = c.label_field() {
            g.save();
            g.set_font(Font::LABEL);
            g.set_color(Color::BLUE); // StdAttr.DEFAULT_LABEL_COLOR (light theme)
            g.draw_text(&text, x, y, halign, valign);
            g.restore();
        }
    }

    /// Paints a placement preview (`paintGhost`).
    pub fn paint_ghost(g: &mut dyn Graphics, loc: Location, kind: &Kind) {
        let info = PaintInfo {
            loc,
            ghost: true,
            show_state: false,
            print_view: false,
            port_values: &[],
            component_color: Color::from_argb(0x9999_9999),
        };
        match kind {
            Kind::Gate(k, a) => gates::paint_ghost(g, &info, *k, a),
            Kind::Not(a) => gates::paint_not(g, &info, a),
            Kind::Clock(a) => wiring::paint_clock_ghost(g, loc, a),
            Kind::Power(a) => wiring::paint_supply_ghost(g, &info, a, false),
            Kind::Ground(a) => wiring::paint_supply_ghost(g, &info, a, true),
            Kind::NoConnect(_) => wiring::paint_no_connect(g, &info, true),
            Kind::Constant(a) => wiring::paint_constant_ghost(g, &info, a),
            Kind::Pull(a) => wiring::paint_pull_ghost(g, &info, a),
            Kind::Tunnel(a) => wiring::paint_tunnel(g, &info, a),
            Kind::Subcircuit(a) => subcircuit::paint(g, &info, a),
            Kind::Arith(k, a) => arith::paint(g, &info, *k, a),
            Kind::Fp(k, a) => fparith::paint(g, &info, *k, a),
            Kind::BitAdder(a) => arith::paint_bit_adder(g, &info, a),
            Kind::BitFinder(a) => arith::paint_bit_finder(g, &info, a),
            Kind::Transistor(a) => transistor::paint_transistor(g, &info, a),
            Kind::TransGate(a) => transistor::paint_transgate(g, &info, a),
            Kind::Counter(a) => counter::paint(g, &info, a, None),
            Kind::Probe(a) => wiring::paint_probe_ghost(g, &info, a),
            Kind::DotMatrix(a) => dotmatrix::paint_matrix(g, &info, a, None, 0),
            Kind::Joystick(_) => dotmatrix::paint_joystick_ghost(g, &info),
            Kind::Buzzer(a) => dotmatrix::paint_buzzer_ghost(g, &info, a),
            Kind::Tty(a) => tty::paint_tty(g, &info, a, None),
            Kind::Keyboard(a) => tty::paint_keyboard(g, &info, a, None),
            Kind::Video(a) => video::paint(g, &info, a, None, false),
            Kind::Extender(a) => misc::paint_extender(g, &info, a),
            Kind::BitSelector(a) => misc::paint_bitsel(g, &info, a),
            Kind::Priority(a) => misc::paint_priority(g, &info, a),
            Kind::Opaque(a) => paint_opaque(g, &info, a),
            Kind::Text(a) => text::paint(g, &info, a),
            Kind::Image(a) => image::paint(g, &info, a),
            Kind::SevenSeg(a) => io::paint_segments(g, &info, false, a, None),
            Kind::HexDigit(a) => io::paint_segments(g, &info, true, a, None),
            Kind::Led(a) => io::paint_led(g, &info, a, None),
            Kind::Button(a) => io::paint_button(g, &info, a, None),
            Kind::Dip(a) => io::paint_dip(g, &info, a, None),
            Kind::FlipFlop(k, a) => memory::paint(g, &info, *k, a, None),
            Kind::Plexer(k, a) => plexers::paint_ghost(g, &info, *k, a),
            Kind::Register(a) => register::paint(g, &info, a, None),
            Kind::ShiftReg(a) => shiftreg::paint(g, &info, a, None),
            Kind::Random(a) => random::paint(g, &info, a, None),
            Kind::Pla(a) => pla::paint(g, &info, a),
            Kind::Por(a) => por::paint(g, &info, a),
            Kind::Rtc(a) => rtc::paint(g, &info, a),
            Kind::Telnet(a) => telnet::paint(g, &info, a),
            Kind::Ram(a) | Kind::Rom(a) => ram::paint(g, &info, a, None),
            Kind::Buffer(a) => buffers::paint_buffer(g, &info, a),
            Kind::CtlBuffer(inv, a) => buffers::paint_ctl(g, &info, *inv, a),
            Kind::Splitter(a) => {
                g.set_color(Color::from_argb(0x9999_9999));
                splitter::draw_lines(g, a, loc, None);
            }
            Kind::Pin(a) => {
                let b = pin_offset_bounds(a).translate(loc.x(), loc.y());
                paint_pin(g, &info, a, b, None, None);
            }
        }
    }
}

/// `Wire.DOT_MULTIPLY_FACTOR`
pub const DOT_MULTIPLY_FACTOR: f64 = 1.35;

/// Bits per digit of a radix for the Pin poker (`r` in `PinPoker`); `None` for decimal/float.
pub fn pin_radix_bits(radix: wiring::Radix) -> Option<i32> {
    match radix {
        wiring::Radix::R16 => Some(4),
        wiring::Radix::R8 => Some(3),
        wiring::Radix::R2 => Some(1),
        _ => None,
    }
}

/// `Pin.PinPoker.handleBitPress` on the pin's intended value: the new value, or `None` when the
/// press is rejected (Java returns false).
pub fn pin_handle_bit(a: &PinAttributes, cur: Value, bit: i32, ch: Option<char>) -> Option<Value> {
    if a.output {
        return None;
    }
    let width = a.width.width();
    let mut r = pin_radix_bits(a.radix).unwrap_or(1);
    if bit + r > width {
        r = width - bit;
    }
    let mut val = cur.get_all();
    let tristate = a.tristate;
    for v in val.iter_mut() {
        if tristate {
            if *v != Value::TRUE && *v != Value::FALSE && *v != Value::UNKNOWN {
                *v = Value::UNKNOWN;
            }
        } else if *v != Value::TRUE && *v != Value::FALSE {
            *v = Value::TRUE;
        }
    }
    let (b0, b1) = (bit as usize, (bit + r) as usize);
    match ch {
        None => {
            let (mut ones, mut defined) = (true, true);
            for v in &val[b0..b1] {
                if *v == Value::FALSE {
                    ones = false;
                } else if *v != Value::TRUE {
                    defined = false;
                }
            }
            if !defined || (ones && !tristate) {
                val[b0..b1].fill(Value::FALSE);
            } else if ones && tristate {
                val[b0..b1].fill(Value::UNKNOWN);
            } else {
                let mut carry = 1;
                for v in &mut val[b0..b1] {
                    let sum = i32::from(*v == Value::TRUE) + carry;
                    *v = if sum % 2 == 1 {
                        Value::TRUE
                    } else {
                        Value::FALSE
                    };
                    carry = sum / 2;
                }
            }
        }
        Some(c)
            if tristate
                && (c == crate::data::ValueChars::unknown_char().to_ascii_lowercase()
                    || c == crate::data::ValueChars::unknown_char().to_ascii_uppercase()) =>
        {
            val[b0..b1].fill(Value::UNKNOWN)
        }
        Some(c) => {
            let d = if c.is_ascii_digit() {
                c as i32 - '0' as i32
            } else if ('a'..='f').contains(&c) {
                10 + (c as i32 - 'a' as i32)
            } else if ('A'..='F').contains(&c) {
                10 + (c as i32 - 'A' as i32)
            } else {
                return None;
            };
            if d >= 1 << r {
                return None;
            }
            for i in 0..r as usize {
                val[b0 + i] = if d & (1 << i) != 0 {
                    Value::TRUE
                } else {
                    Value::FALSE
                };
            }
        }
    }
    Some(Value::from_bits(&val))
}

/// `Pin.PinPoker.getBit`: the bit (or lowest bit of the digit) under a click, or `None`
/// (Java -1) outside the value area.
pub fn pin_bit_at(a: &PinAttributes, bds: Bounds, x: i32, y: i32) -> Option<i32> {
    let r = pin_radix_bits(a.radix)?;
    let width = a.width.width();
    if width <= r {
        return Some(0);
    }
    let (i, j);
    if a.new_appearance {
        let distance = if r == 1 { 10 } else { wiring::DIGIT_WIDTH };
        let row = match a.facing {
            Direction::East | Direction::West => (bds.y() + bds.height() - y) / 20,
            Direction::North => (bds.x() + bds.width() - x) / 20,
            Direction::South => (x - bds.x()) / 20,
        };
        let col = match a.facing {
            Direction::East | Direction::West => {
                let offset = if a.facing == Direction::East { 20 } else { 10 };
                (bds.x() + bds.width() - x - offset) / distance
            }
            Direction::North => (y - bds.y() - 20) / distance,
            Direction::South => (bds.y() + bds.height() - y - 20) / distance,
        };
        i = col;
        j = row;
    } else {
        i = (bds.x() + bds.width() - x - if r == 1 { 0 } else { 4 }) / if r == 1 { 10 } else { 8 };
        j = (bds.y() + bds.height() - y - 2) / 14;
    }
    let bit = if r == 1 { 8 * j + i } else { i * r };
    if bit < 0 || bit >= width {
        None
    } else {
        Some(bit)
    }
}

/// `Pin.PinPoker.paint`: the red caret.
pub fn paint_pin_caret(g: &mut dyn Graphics, a: &PinAttributes, bds: Bounds, caret: i32) {
    let Some(r) = pin_radix_bits(a.radix) else {
        return;
    };
    let width = a.width.width();
    if caret < 0 || width <= r {
        return;
    }
    g.set_color(Color::from_rgb(0xFF0000));
    let mut y = bds.y() + bds.height();
    let mut x = bds.x() + bds.width();
    let dw = wiring::DIGIT_WIDTH;
    if a.new_appearance {
        let distance = if r == 1 { 10 } else { dw };
        let (mut bwidth, mut bheight) = (15, distance - 1);
        let idx = if r == 1 { caret % 8 } else { caret / r };
        let rowoff = if r == 1 { 20 * (caret / 8) } else { 0 };
        match a.facing {
            Direction::East | Direction::West => {
                let offset = if a.facing == Direction::East { 20 } else { 10 };
                x -= offset + distance * idx;
                y -= rowoff;
                bwidth = distance - 1;
                bheight = 15;
                x -= bwidth;
                y -= 18;
            }
            Direction::North => {
                y = bds.y() + 21 + distance * idx;
                x -= 18 + rowoff;
            }
            Direction::South => {
                y -= 19 + distance + distance * idx;
                x = bds.x() + 3 + rowoff;
            }
        }
        g.set_stroke_width(1.0);
        g.draw_rect(x, y, bwidth, bheight);
    } else {
        if r == 1 {
            x -= 2 + 10 * (caret % 8);
            y -= 2 + 14 * (caret / 8);
        } else {
            x -= 4 + dw * (caret / r);
            y -= 4;
        }
        g.set_stroke_width(2.0);
        g.draw_line(x - 6, y, x, y);
    }
}

/// `Pin.paintInstance` / `paintGhost`: `bds` is the translated bounds.
fn paint_pin(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    attrs: &PinAttributes,
    bds: Bounds,
    found: Option<Value>,
    intended: Option<Value>,
) {
    g.set_stroke_width(2.0);
    // `Pin.getState` defaults (a pin that has not propagated yet)
    // `CircuitState.getValue` answers `createUnknown(width)` for an undriven, unconnected point
    // (the simulation keeps NIL there, see `Simulation::value_at`); only the display needs it.
    let found = found
        .filter(|v| *v != Value::NIL)
        .unwrap_or(Value::create_unknown(attrs.width));
    let value = if attrs.output {
        found
    } else {
        intended.unwrap_or(if attrs.tristate {
            Value::create_unknown(attrs.width)
        } else {
            Value::create_known(attrs.width, attrs.initial as i64)
        })
    };
    let line = found.color();
    if info.ghost {
        pin_shape(
            g,
            info,
            attrs,
            (bds.x(), bds.y(), bds.width(), bds.height()),
            line,
            value,
        );
    } else {
        g.set_color(info.component_color);
        pin_shape(
            g,
            info,
            attrs,
            (bds.x() + 1, bds.y() + 1, bds.width() - 1, bds.height() - 1),
            line,
            value,
        );
        g.set_color(info.component_color);
        gates::draw_ports(g, info, &[Location::create(0, 0, true)]);
    }
}

/// `Pin.drawInputShape` / `drawOutputShape`.
fn pin_shape(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &PinAttributes,
    (x, y, width, height): (i32, i32, i32, i32),
    line: Color,
    value: Value,
) {
    let is_bus = a.width.width() > 1;
    let ghost = info.ghost;
    let out = a.output;
    if !a.new_appearance {
        if out {
            if is_bus {
                g.draw_round_rect(x + 1, y + 1, width - 1, height - 1, 6, 6);
            } else {
                g.draw_oval(x + 1, y + 1, width - 1, height - 1);
            }
        } else {
            g.draw_rect(x + 1, y + 1, width - 1, height - 1);
        }
        if !ghost {
            if !info.show_state {
                g.set_color(info.component_color);
                g.draw_centered_text(
                    &format!("x{}", a.width.width()),
                    x + width / 2,
                    y + height / 2,
                );
            } else {
                // Probe.paintValue(painter, value, !isBus) (classic)
                g.set_font(Font::MONOSPACED_12);
                let b = Bounds::create(x - 1, y - 1, width + 1, height + 1);
                if !is_bus {
                    if !out {
                        g.set_color(value.get(0).color());
                        g.fill_oval(b.x() + 5, b.y() + 4, 11, 13);
                        g.set_color(Color::WHITE);
                    }
                    g.draw_centered_text(&value.get(0).to_display_string(), b.x() + 10, b.y() + 9);
                } else {
                    wiring::paint_old_style_radix(g, b, a.radix, value);
                }
            }
        }
        return;
    }
    let (mut xpos, mut ypos, mut rwidth, mut rheight, mut rotation) =
        (x + width, y + height / 2, width, height, 0.0f64);
    match a.facing {
        Direction::North => {
            rotation = -std::f64::consts::FRAC_PI_2;
            xpos = x + width / 2;
            ypos = y;
            rwidth = height;
            rheight = width;
        }
        Direction::South => {
            rotation = std::f64::consts::FRAC_PI_2;
            xpos = x + width / 2;
            ypos = y + height;
            rwidth = height;
            rheight = width;
        }
        Direction::West => {
            rotation = std::f64::consts::PI;
            xpos = x;
            ypos = y + height / 2;
        }
        Direction::East => {}
    }
    g.save();
    g.translate(f64::from(xpos), f64::from(ypos));
    g.rotate(rotation);
    let col = g.color();
    let bus_color = Color::BLACK; // Value.multiColor (default theme)
    if is_bus {
        g.set_color(bus_color);
        g.set_stroke_width(f64::from(WIRE_WIDTH_BUS));
        if out {
            g.draw_line(-3, 0, -WIRE_WIDTH_BUS / 2, 0);
        } else {
            g.draw_line(WIRE_WIDTH_BUS / 2 - 5, 0, 0, 0);
        }
        g.set_stroke_width(2.0);
    } else {
        if info.show_state {
            g.set_color(line);
        }
        g.set_stroke_width(f64::from(WIRE_WIDTH));
        if out {
            g.draw_line(-3, 0, 0, 0);
        } else {
            g.draw_line(-5, 0, 0, 0);
        }
        g.set_stroke_width(2.0);
    }
    g.set_color(col);
    let y_bottom = rheight / 2;
    if out {
        g.draw_polygon(
            &[-5, 10 - rwidth, -rwidth, 10 - rwidth, -5],
            &[y_bottom, y_bottom, 0, -y_bottom, -y_bottom],
        );
    } else {
        g.draw_polygon(
            &[-rwidth, -15, -5, -15, -rwidth],
            &[-y_bottom, -y_bottom, 0, y_bottom, y_bottom],
        );
    }
    if !ghost {
        pin_new_style_value(g, info, a, rwidth, rheight, out, value);
    }
    g.rotate(-rotation);
    g.restore();
}

/// `Pin.drawNewStyleValue` (in the translated/rotated frame of the pin).
fn pin_new_style_value(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &PinAttributes,
    width: i32,
    height: i32,
    is_output: bool,
    value: Value,
) {
    use crate::gfx::{H_CENTER, H_RIGHT};
    g.set_font(Font::MONOSPACED_12);
    let radix = a.radix;
    let west_translate = if is_output { width } else { width + 10 };
    let west = a.facing == Direction::West;
    let base = info.component_color;
    if west {
        g.rotate(-std::f64::consts::PI);
        g.translate(f64::from(west_translate), 0.0);
    }
    let undo = |g: &mut dyn Graphics| {
        if west {
            g.translate(f64::from(-west_translate), 0.0);
            g.rotate(std::f64::consts::PI);
        }
    };
    if !info.show_state {
        g.set_color(base);
        g.draw_centered_text(&format!("x{}", a.width.width()), -15 - (width - 15) / 2, 0);
    } else {
        let label_y = height / 2 - 2;
        let label_x = if is_output { -15 } else { -20 };
        g.set_color(Color::BLUE);
        g.scale(0.7, 0.7);
        g.draw_string(
            radix.index_char(),
            (f64::from(label_x) / 0.7) as i32,
            (f64::from(label_y) / 0.7) as i32,
        );
        g.scale(1.0 / 0.7, 1.0 / 0.7);
        g.set_color(base);
        if radix == wiring::Radix::R2 {
            let wid = value.width();
            if wid == 0 {
                g.set_stroke_width(2.0);
                let x = -15 - (width - 15) / 2;
                g.draw_line(x - 4, 0, x + 4, 0);
                undo(g);
                return;
            }
            let x0 = if is_output { -20 } else { -25 };
            let (mut cx, mut cy) = (x0, height / 2 - 12);
            let mut cur = 0;
            for k in 0..wid {
                if !is_output {
                    g.set_color(value.get(k).color());
                    g.fill_oval(cx - 4, cy - 5, 9, 14);
                    g.set_color(Color::WHITE);
                }
                g.draw_centered_text(&value.get(k).to_display_string(), cx, cy);
                if !is_output {
                    g.set_color(base);
                }
                cur += 1;
                if cur == 8 {
                    cur = 0;
                    cx = x0;
                    cy -= 20;
                } else {
                    cx -= 10;
                }
            }
        } else {
            let text: Vec<char> = radix.to_text(value).chars().collect();
            let mut cx = if is_output { -15 } else { -20 };
            for k in (0..text.len()).rev() {
                g.draw_text(&text[k].to_string(), cx, -2, H_RIGHT, H_CENTER);
                cx -= wiring::DIGIT_WIDTH;
            }
        }
    }
    undo(g);
}

/// An unported component: a gray labelled box.
fn paint_opaque(g: &mut dyn Graphics, info: &PaintInfo, a: &OpaqueAttributes) {
    let w = (a.name.chars().count() as i32 * 7 + 10).max(30);
    g.set_color(Color::from_rgb(0x808080));
    g.set_stroke_width(1.0);
    g.draw_rect(info.loc.x(), info.loc.y(), w, 20);
    g.set_font(Font::DEFAULT);
    g.draw_text(
        &a.name,
        info.loc.x() + w / 2,
        info.loc.y() + 10,
        H_CENTER,
        V_CENTER,
    );
}

// ---- WireRepair ----

/// Wire ends / component ends by location, plus the wires by id (see `Circuit::point_index`).
struct PointIndex {
    wires: HashMap<Location, Vec<u32>>,
    comps: HashMap<Location, usize>,
    by_id: HashMap<u32, Wire>,
}

impl PointIndex {
    /// Wires with an end at `loc` and the number of non-wire components with an end there.
    fn wires_and_comps_at(&self, loc: Location) -> (Vec<u32>, usize) {
        (
            self.wires.get(&loc).cloned().unwrap_or_default(),
            self.comps.get(&loc).copied().unwrap_or(0),
        )
    }
}

impl Circuit {
    /// `CircuitPoints.getAllLocations()`: every wire end and component end.
    fn all_locations(&self) -> Vec<Location> {
        let mut v: Vec<Location> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for w in &self.wires {
            for p in [w.e0, w.e1] {
                if seen.insert(p) {
                    v.push(p);
                }
            }
        }
        for c in &self.components {
            for p in c.ports() {
                if seen.insert(p.loc) {
                    v.push(p.loc);
                }
            }
        }
        v
    }

    /// Index of the wire ends and component ends (`CircuitPoints`), built once per repair step.
    fn point_index(&self) -> PointIndex {
        let mut wires: HashMap<Location, Vec<u32>> = HashMap::new();
        for w in &self.wires {
            wires.entry(w.e0).or_default().push(w.id);
            if w.e1 != w.e0 {
                wires.entry(w.e1).or_default().push(w.id);
            }
        }
        let mut comps: HashMap<Location, usize> = HashMap::new();
        for c in &self.components {
            for p in c.ports() {
                *comps.entry(p.loc).or_default() += 1;
            }
        }
        let by_id: HashMap<u32, Wire> = self.wires.iter().map(|w| (w.id, *w)).collect();
        PointIndex {
            wires,
            comps,
            by_id,
        }
    }

    fn replace_wires(&mut self, repl: Vec<(u32, Vec<(Location, Location)>)>) {
        for (old, _) in &repl {
            self.remove_wire(*old);
        }
        for (_, news) in repl {
            for (a, b) in news {
                self.push_wire(a, b);
            }
        }
    }

    /// `WireRepair.run`: merges, overlaps, splits (each step sees the previous step's result).
    pub fn repair_wires(&mut self) {
        self.do_merges();
        self.do_overlaps();
        self.do_splits();
    }

    fn do_merges(&mut self) {
        let idx = self.point_index();
        let locs = self.all_locations();
        let mut parent: HashMap<u32, u32> = HashMap::new();
        fn root(parent: &mut HashMap<u32, u32>, x: u32) -> u32 {
            let p = *parent.entry(x).or_insert(x);
            if p == x {
                x
            } else {
                let r = root(parent, p);
                parent.insert(x, r);
                r
            }
        }
        for loc in locs {
            let (ws, comps) = idx.wires_and_comps_at(loc);
            if ws.len() + comps == 2 && comps == 0 {
                let w0 = idx.by_id[&ws[0]];
                let w1 = idx.by_id[&ws[1]];
                if w0.is_parallel(&w1) {
                    let (a, b) = (root(&mut parent, w0.id), root(&mut parent, w1.id));
                    parent.insert(a, b);
                }
            }
        }
        let mut sets: Vec<Vec<u32>> = Vec::new();
        let ids: Vec<u32> = parent.keys().copied().collect();
        let mut by_root: HashMap<u32, usize> = HashMap::new();
        let mut sorted_ids = ids;
        sorted_ids.sort_unstable();
        for id in sorted_ids {
            let r = root(&mut parent, id);
            let i = *by_root.entry(r).or_insert_with(|| {
                sets.push(Vec::new());
                sets.len() - 1
            });
            sets[i].push(id);
        }
        let mut repl = Vec::new();
        for set in sets.iter().filter(|s| s.len() > 1) {
            let mut locs: Vec<Location> = Vec::new();
            for id in set {
                let w = &idx.by_id[id];
                locs.push(w.e0);
                locs.push(w.e1);
            }
            locs.sort();
            let wnew = Wire::create(0, locs[0], *locs.last().unwrap());
            for id in set {
                let w = idx.by_id[id];
                if !(w.e0 == wnew.e0 && w.e1 == wnew.e1) {
                    repl.push((w.id, vec![(wnew.e0, wnew.e1)]));
                }
            }
        }
        self.replace_wires(repl);
    }

    fn do_overlaps(&mut self) {
        let idx = self.point_index();
        let mut wire_points: Vec<(Location, Vec<u32>)> = Vec::new();
        let mut index: HashMap<Location, usize> = HashMap::new();
        for w in &self.wires {
            for loc in w.points() {
                let i = *index.entry(loc).or_insert_with(|| {
                    wire_points.push((loc, Vec::new()));
                    wire_points.len() - 1
                });
                wire_points[i].1.push(w.id);
            }
        }
        let mut parent: HashMap<u32, u32> = HashMap::new();
        fn root(parent: &mut HashMap<u32, u32>, x: u32) -> u32 {
            let p = *parent.entry(x).or_insert(x);
            if p == x {
                x
            } else {
                let r = root(parent, p);
                parent.insert(x, r);
                r
            }
        }
        let get = |_c: &Circuit, id: u32| idx.by_id[&id];
        for (_, lw) in &wire_points {
            if lw.len() > 1 {
                for i in 0..lw.len() {
                    for j in (i + 1)..lw.len() {
                        let (w0, w1) = (get(self, lw[i]), get(self, lw[j]));
                        if w0.overlaps(&w1, false) {
                            let (a, b) = (root(&mut parent, w0.id), root(&mut parent, w1.id));
                            parent.insert(a, b);
                        }
                    }
                }
            }
        }
        let mut sets: Vec<Vec<u32>> = Vec::new();
        let mut by_root: HashMap<u32, usize> = HashMap::new();
        let mut ids: Vec<u32> = parent.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let r = root(&mut parent, id);
            let i = *by_root.entry(r).or_insert_with(|| {
                sets.push(Vec::new());
                sets.len() - 1
            });
            sets[i].push(id);
        }
        let all_locs: std::collections::HashSet<Location> =
            self.all_locations().into_iter().collect();
        let mut repl = Vec::new();
        for set in sets.iter().filter(|s| s.len() > 1) {
            let mut ends: Vec<Location> = Vec::new();
            for id in set {
                let w = get(self, *id);
                ends.push(w.e0);
                ends.push(w.e1);
            }
            ends.sort();
            ends.dedup();
            let whole = Wire::create(0, ends[0], *ends.last().unwrap());
            let mut mids: Vec<Location> = vec![whole.e0, whole.e1];
            for loc in whole.points() {
                if all_locs.contains(&loc) {
                    let (ws, comps) = idx.wires_and_comps_at(loc);
                    if comps > 0 || ws.iter().any(|w| !set.contains(w)) {
                        mids.push(loc);
                    }
                }
            }
            mids.sort();
            mids.dedup();
            let merge_result: Vec<Wire> = if mids.len() == 2 {
                vec![whole]
            } else {
                mids.windows(2)
                    .map(|p| Wire::create(0, p[0], p[1]))
                    .collect()
            };
            for id in set {
                let w = get(self, *id);
                let news: Vec<(Location, Location)> = merge_result
                    .iter()
                    .filter(|w2| w2.overlaps(&w, false))
                    .map(|w2| (w2.e0, w2.e1))
                    .collect();
                repl.push((w.id, news));
            }
        }
        self.replace_wires(repl);
    }

    fn do_splits(&mut self) {
        let all_locs = self.all_locations();
        // `Wire.contains` tolerates +-2 across the wire, so bucket the points by row and column.
        let mut by_x: HashMap<i32, Vec<Location>> = HashMap::new();
        let mut by_y: HashMap<i32, Vec<Location>> = HashMap::new();
        for l in &all_locs {
            by_x.entry(l.x()).or_default().push(*l);
            by_y.entry(l.y()).or_default().push(*l);
        }
        let mut repl = Vec::new();
        for w in &self.wires {
            let candidates: Vec<Location> = if w.is_vertical() {
                let wx = w.e0.x();
                (wx - 2..=wx + 2)
                    .filter_map(|x| by_x.get(&x))
                    .flatten()
                    .copied()
                    .collect()
            } else {
                let wy = w.e0.y();
                (wy - 2..=wy + 2)
                    .filter_map(|y| by_y.get(&y))
                    .flatten()
                    .copied()
                    .collect()
            };
            let mut splits: Vec<Location> = candidates
                .into_iter()
                .filter(|l| w.contains(*l) && *l != w.e0 && *l != w.e1)
                .collect();
            if !splits.is_empty() {
                splits.push(w.e1);
                splits.sort();
                let mut e0 = w.e0;
                let mut subs = Vec::new();
                for e1 in splits {
                    subs.push((e0, e1));
                    e0 = e1;
                }
                repl.push((w.id, subs));
            }
        }
        self.replace_wires(repl);
    }
}

// ---- attribute rows (AttrTable model) ----

const CIRC: crate::i18n::Strings = crate::i18n::Strings::new("circuit/circuit");
const STD: crate::i18n::Strings = crate::i18n::Strings::new("std/std");
const DATA: crate::i18n::Strings = crate::i18n::Strings::new("data/data");

fn direction_display(d: Direction) -> String {
    DATA.get(d.display_key())
}

fn yes_no(b: bool) -> String {
    DATA.get(if b {
        "booleanTrueOption"
    } else {
        "booleanFalseOption"
    })
}

/// `StdAttr.DEFAULT_LABEL_FONT` rendered like `Attributes.forFont` (family style size).
const DEFAULT_LABEL_FONT: &str = "SansSerif Bold 16";

impl Component {
    /// `AttrTableComponentModel.getTitle()`: display name, then label or location.
    pub fn attr_title(&self) -> String {
        let (display, label) = self.display_and_label();
        if label.is_empty() {
            format!("{display} {}", self.loc)
        } else {
            format!("{display} \"{label}\"")
        }
    }

    /// `getFactory().getDisplayName()` and the label attribute.
    pub fn display_and_label(&self) -> (String, String) {
        match &self.kind {
            Kind::Gate(k, a) => (STD.get(gate_display_key(*k)), a.label.clone()),
            Kind::Not(a) => (STD.get("notGateComponent"), a.label.clone()),
            Kind::Pin(a) => (STD.get("pinComponent"), a.label.clone()),
            Kind::Clock(a) => (STD.get("clockComponent"), a.label.clone()),
            Kind::Power(_) => (STD.get("powerComponent"), String::new()),
            Kind::Ground(_) => (STD.get("groundComponent"), String::new()),
            Kind::NoConnect(_) => (STD.get("noConnectionComponent"), String::new()),
            Kind::Constant(_) => (STD.get("constantComponent"), String::new()),
            Kind::Pull(_) => (STD.get("pullComponent"), String::new()),
            Kind::Tunnel(a) => (STD.get("tunnelComponent"), a.label.clone()),
            Kind::Subcircuit(a) => (a.name.clone(), a.label.clone()),
            Kind::Arith(k, _) => (STD.get(k.display_key()), String::new()),
            Kind::Fp(k, _) => (STD.get(k.display_key()), String::new()),
            Kind::BitAdder(_) => (STD.get("bitAdderComponent"), String::new()),
            Kind::BitFinder(_) => (STD.get("bitFinderComponent"), String::new()),
            Kind::Transistor(_) => (STD.get("transistorComponent"), String::new()),
            Kind::TransGate(_) => (STD.get("transmissionGateComponent"), String::new()),
            Kind::Counter(a) => (STD.get("counterComponent"), a.label.clone()),
            Kind::Probe(a) => (STD.get("probeComponent"), a.label.clone()),
            Kind::DotMatrix(a) => (
                STD.get(if a.bar {
                    "ioLedBarComponent"
                } else {
                    "dotMatrixComponent"
                }),
                a.label.clone(),
            ),
            Kind::Joystick(_) => (STD.get("joystickComponent"), String::new()),
            Kind::Buzzer(a) => (STD.get("buzzerComponent"), a.label.clone()),
            Kind::Tty(_) => (STD.get("ttyComponent"), String::new()),
            Kind::Keyboard(_) => (STD.get("keyboardComponent"), String::new()),
            // PORT EXTENSION: Buffered RGB Video has no Java string
            Kind::Video(a) => (
                if a.buffered {
                    "Buffered RGB Video".to_string()
                } else {
                    STD.get("rgbVideoComponent")
                },
                String::new(),
            ),
            Kind::Opaque(a) => (a.name.clone(), String::new()),
            Kind::Text(_) => (STD.get("textComponent"), String::new()),
            Kind::Image(_) => (STD.get("imageComponent"), String::new()),
            Kind::Extender(_) => (STD.get("extenderComponent"), String::new()),
            Kind::BitSelector(_) => (STD.get("bitSelectorComponent"), String::new()),
            Kind::Priority(_) => (STD.get("priorityEncoderComponent"), String::new()),
            Kind::SevenSeg(a) => (STD.get("sevenSegmentComponent"), a.label.clone()),
            Kind::HexDigit(a) => (STD.get("hexDigitComponent"), a.label.clone()),
            Kind::Led(a) => (STD.get("ledComponent"), a.label.clone()),
            Kind::Button(a) => (STD.get("buttonComponent"), a.label.clone()),
            Kind::Dip(a) => (STD.get("dipswitchComponent"), a.label.clone()),
            Kind::Splitter(_) => (CIRC.get("splitterComponent"), String::new()),
            Kind::FlipFlop(k, a) => (STD.get(k.display_key()), a.label.clone()),
            Kind::Plexer(k, _) => (STD.get(k.display_key()), String::new()),
            Kind::Register(a) => (STD.get("registerComponent"), a.label.clone()),
            Kind::ShiftReg(a) => (STD.get("shiftRegisterComponent"), a.label.clone()),
            Kind::Random(a) => (STD.get("randomComponent"), a.label.clone()),
            Kind::Pla(a) => (STD.get("PLA"), a.label.clone()),
            Kind::Por(_) => (STD.get("PowerOnResetComponent"), String::new()),
            Kind::Rtc(_) => (STD.get("realTimeClockComponent"), String::new()),
            Kind::Telnet(a) => (STD.get("telnetComponent"), a.label.clone()),
            Kind::Ram(a) => (STD.get("ramComponent"), a.label.clone()),
            Kind::Rom(a) => (STD.get("romComponent"), a.label.clone()),
            Kind::Buffer(a) => (STD.get("bufferComponent"), a.label.clone()),
            Kind::CtlBuffer(inv, a) => (
                STD.get(if *inv {
                    "controlledInverterComponent"
                } else {
                    "controlledBufferComponent"
                }),
                a.label.clone(),
            ),
        }
    }

    /// Attribute name/value pairs in the order of the Java attribute list.
    pub fn attr_rows(&self) -> Vec<(String, String)> {
        self.attr_specs()
            .into_iter()
            .map(|s| (s.label, s.display))
            .collect()
    }

    /// Editable attribute descriptions in the order of the Java attribute list
    /// (`GateAttributeList`, `PinAttributes`, `Clock` ...).
    pub fn attr_specs(&self) -> Vec<AttrSpec> {
        let std = |k: &str| STD.get(k);
        let dirs = || {
            Direction::CARDINALS
                .iter()
                .map(|d| (d.name().to_string(), direction_display(*d)))
                .collect::<Vec<_>>()
        };
        let spec =
            |name: &str, label: String, kind: AttrKind, value: String, display: String| AttrSpec {
                name: name.to_string(),
                label,
                kind,
                value,
                display,
            };
        let text = |name: &str, label: &str, v: &str| {
            spec(
                name,
                std(label),
                AttrKind::Text,
                v.to_string(),
                v.to_string(),
            )
        };
        let font = || {
            spec(
                "labelfont",
                std("stdLabelFontAttr"),
                AttrKind::Fixed,
                String::new(),
                DEFAULT_LABEL_FONT.to_string(),
            )
        };
        let facing = |d: Direction| {
            spec(
                "facing",
                std("stdFacingAttr"),
                AttrKind::Choice(dirs()),
                d.name().to_string(),
                direction_display(d),
            )
        };
        let width = |w: BitWidth| {
            spec(
                "width",
                std("stdDataWidthAttr"),
                AttrKind::Int { min: 1, max: 64 },
                w.to_string(),
                w.to_string(),
            )
        };
        let size_choices = |vals: &[(i32, &str)]| -> Vec<(String, String)> {
            vals.iter().map(|(v, k)| (v.to_string(), std(k))).collect()
        };
        let out_spec = |o: gates::OutputBehavior| {
            let (v, k) = match o {
                gates::OutputBehavior::Output01 => ("01", "gateOutput01"),
                gates::OutputBehavior::Output0Z => ("0Z", "gateOutput0Z"),
                gates::OutputBehavior::OutputZ1 => ("Z1", "gateOutputZ1"),
            };
            spec(
                "out",
                std("gateOutputAttr"),
                AttrKind::Choice(vec![
                    ("01".into(), std("gateOutput01")),
                    ("0Z".into(), std("gateOutput0Z")),
                    ("Z1".into(), std("gateOutputZ1")),
                ]),
                v.to_string(),
                std(k),
            )
        };
        match &self.kind {
            Kind::Gate(_, a) => {
                let mut v = vec![
                    facing(a.facing),
                    width(a.width),
                    spec(
                        "size",
                        std("gateSizeAttr"),
                        AttrKind::Choice(size_choices(&[
                            (30, "gateSizeNarrowOpt"),
                            (50, "gateSizeNormalOpt"),
                            (70, "gateSizeWideOpt"),
                        ])),
                        a.size.to_string(),
                        std(match a.size {
                            30 => "gateSizeNarrowOpt",
                            50 => "gateSizeNormalOpt",
                            _ => "gateSizeWideOpt",
                        }),
                    ),
                    spec(
                        "inputs",
                        std("gateInputsAttr"),
                        AttrKind::Int {
                            min: 2,
                            max: gates::MAX_INPUTS,
                        },
                        a.inputs.to_string(),
                        a.inputs.to_string(),
                    ),
                    out_spec(a.out),
                    text("label", "stdLabelAttr", &a.label),
                    font(),
                ];
                if let Some(x) = a.xor {
                    let (val, key) = if x == gates::XorBehavior::One {
                        ("1", "xorBehaviorOne")
                    } else {
                        ("odd", "xorBehaviorOdd")
                    };
                    v.push(spec(
                        "xor",
                        std("xorBehaviorAttr"),
                        AttrKind::Choice(vec![
                            ("1".into(), std("xorBehaviorOne")),
                            ("odd".into(), std("xorBehaviorOdd")),
                        ]),
                        val.to_string(),
                        std(key),
                    ));
                }
                for i in 0..a.inputs {
                    let bit = (a.negated >> i) & 1 == 1;
                    v.push(spec(
                        &format!("negate{i}"),
                        STD.fmt("gateNegateAttr", &[&(i + 1)]),
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        bit.to_string(),
                        yes_no(bit),
                    ));
                }
                v
            }
            Kind::Not(a) => vec![
                facing(a.facing),
                width(a.width),
                spec(
                    "size",
                    std("gateSizeAttr"),
                    AttrKind::Choice(size_choices(&[
                        (20, "gateSizeNarrowOpt"),
                        (30, "gateSizeWideOpt"),
                    ])),
                    a.size.to_string(),
                    std(if a.size == 20 {
                        "gateSizeNarrowOpt"
                    } else {
                        "gateSizeWideOpt"
                    }),
                ),
                out_spec(a.out),
                text("label", "stdLabelAttr", &a.label),
                font(),
            ],
            Kind::Plexer(k, a) => {
                let yn = |b: bool| {
                    spec(
                        "",
                        String::new(),
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        b.to_string(),
                        yes_no(b),
                    )
                };
                let size = spec(
                    "size",
                    std("gateSizeAttr"),
                    AttrKind::Choice(size_choices(&[
                        (20, "gateSizeNarrowOpt"),
                        (40, "gateSizeWideOpt"),
                    ])),
                    (if a.wide { 40 } else { 20 }).to_string(),
                    std(if a.wide {
                        "gateSizeWideOpt"
                    } else {
                        "gateSizeNarrowOpt"
                    }),
                );
                let selloc = spec(
                    "selloc",
                    std("stdSelectLocAttr"),
                    AttrKind::Choice(vec![
                        ("bl".into(), std("stdSelectBottomLeftOption")),
                        ("tr".into(), std("stdSelectTopRightOption")),
                    ]),
                    (if a.select_top_right { "tr" } else { "bl" }).to_string(),
                    std(if a.select_top_right {
                        "stdSelectTopRightOption"
                    } else {
                        "stdSelectBottomLeftOption"
                    }),
                );
                let select = spec(
                    "select",
                    std("plexerSelectBitsAttr"),
                    AttrKind::Choice((1..=8).map(|i| (i.to_string(), i.to_string())).collect()),
                    a.select.to_string(),
                    a.select.to_string(),
                );
                let bool_spec = |name: &str, key: &str, b: bool| {
                    let mut sp = yn(b);
                    sp.name = name.to_string();
                    sp.label = std(key);
                    sp
                };
                let disabled = spec(
                    "disabled",
                    std("plexerDisabledAttr"),
                    AttrKind::Choice(vec![
                        ("Z".into(), std("plexerDisabledFloating")),
                        ("0".into(), std("plexerDisabledZero")),
                    ]),
                    (if a.disabled_zero { "0" } else { "Z" }).to_string(),
                    std(if a.disabled_zero {
                        "plexerDisabledZero"
                    } else {
                        "plexerDisabledFloating"
                    }),
                );
                let tristate = bool_spec("tristate", "plexerThreeStateAttr", a.tristate);
                let enable = bool_spec("enable", "plexerEnableAttr", a.enable);
                match k {
                    PlexKind::Mux => vec![
                        facing(a.facing),
                        size,
                        selloc,
                        select,
                        width(a.width),
                        disabled,
                        enable,
                    ],
                    PlexKind::Demux => vec![
                        facing(a.facing),
                        selloc,
                        select,
                        width(a.width),
                        tristate,
                        disabled,
                        enable,
                    ],
                    PlexKind::Decoder => {
                        vec![facing(a.facing), selloc, select, tristate, disabled, enable]
                    }
                }
            }
            Kind::Buffer(a) => vec![
                facing(a.facing),
                width(a.width),
                out_spec(a.out),
                text("label", "stdLabelAttr", &a.label),
                font(),
            ],
            Kind::CtlBuffer(inv, a) => {
                let mut v = vec![facing(a.facing), width(a.width)];
                if *inv {
                    v.push(spec(
                        "size",
                        std("gateSizeAttr"),
                        AttrKind::Choice(size_choices(&[
                            (20, "gateSizeNarrowOpt"),
                            (30, "gateSizeWideOpt"),
                        ])),
                        a.size.to_string(),
                        std(if a.size == 20 {
                            "gateSizeNarrowOpt"
                        } else {
                            "gateSizeWideOpt"
                        }),
                    ));
                }
                v.push(spec(
                    "control",
                    std("controlledControlOption"),
                    AttrKind::Choice(vec![
                        ("right".into(), std("controlledRightHanded")),
                        ("left".into(), std("controlledLeftHanded")),
                    ]),
                    (if a.left_handed { "left" } else { "right" }).to_string(),
                    std(if a.left_handed {
                        "controlledLeftHanded"
                    } else {
                        "controlledRightHanded"
                    }),
                ));
                v.push(text("label", "stdLabelAttr", &a.label));
                v.push(font());
                v
            }
            Kind::Ram(a) | Kind::Rom(a) => {
                let bool_spec = |name: &str, key: &str, v: bool| {
                    spec(
                        name,
                        std(key),
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        v.to_string(),
                        yes_no(v),
                    )
                };
                let opt = |name: &str, key: &str, choices: &[(&str, &str)], cur: &str| {
                    let disp = choices
                        .iter()
                        .find(|c| c.0 == cur)
                        .map(|c| std(c.1))
                        .unwrap_or_default();
                    spec(
                        name,
                        std(key),
                        AttrKind::Choice(
                            choices
                                .iter()
                                .map(|(v, k)| (v.to_string(), std(k)))
                                .collect(),
                        ),
                        cur.to_string(),
                        disp,
                    )
                };
                a.attributes()
                    .into_iter()
                    .map(|id| match id {
                        ram::AttrId::Addr => spec(
                            "addrWidth",
                            std("ramAddrWidthAttr"),
                            AttrKind::Int { min: 2, max: 24 },
                            a.addr_bits.to_string(),
                            a.addr_bits.to_string(),
                        ),
                        ram::AttrId::Data => spec(
                            "dataWidth",
                            std("ramDataWidthAttr"),
                            AttrKind::Choice(
                                [1, 2, 3, 4, 5, 6, 7, 8, 16, 24, 32, 64]
                                    .iter()
                                    .map(|w| (w.to_string(), w.to_string()))
                                    .collect(),
                            ),
                            a.data_bits.to_string(),
                            a.data_bits.to_string(),
                        ),
                        ram::AttrId::Enables => opt(
                            "enables",
                            "memEnables",
                            &[("byte", "memByte"), ("line", "memLine")],
                            a.enables.name(),
                        ),
                        ram::AttrId::Type => opt(
                            "type",
                            "ramTypeAttr",
                            &[
                                ("volatile", "ramTypeVolatile"),
                                ("nonvolatile", "ramTypeNonVolatile"),
                            ],
                            &a.attr_string(id),
                        ),
                        ram::AttrId::ClearPin => bool_spec("clearpin", "RamClearPin", a.clear_pin),
                        ram::AttrId::Trigger => spec(
                            "trigger",
                            std("stdTriggerAttr"),
                            AttrKind::Choice(
                                [
                                    Trigger::Rising,
                                    Trigger::Falling,
                                    Trigger::High,
                                    Trigger::Low,
                                ]
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                            ),
                            a.trigger.name().to_string(),
                            std(a.trigger.display_key()),
                        ),
                        ram::AttrId::AsyncRead => {
                            bool_spec("asyncread", "memAsyncRead", a.async_read)
                        }
                        ram::AttrId::ReadBehav => opt(
                            "readbehav",
                            "memReadBehav",
                            &[("war", "memWar"), ("raw", "memRaw")],
                            a.read_behav.name(),
                        ),
                        ram::AttrId::ByteEnables => opt(
                            "byteenables",
                            "ramByteEnables",
                            &[
                                ("byteEnables", "ramWithByteEnables"),
                                ("NobyteEnables", "ramNoByteEnables"),
                            ],
                            &a.attr_string(id),
                        ),
                        ram::AttrId::DBus => opt(
                            "databus",
                            "ramDataAttr",
                            &[
                                ("bidir", "ramBidirDataBus"),
                                ("bibus", "ramSeparateDataBus"),
                                ("bibusControlled", "ramSeparateDataBusControlled"),
                            ],
                            a.bus_style.name(),
                        ),
                        ram::AttrId::Line => opt(
                            "line",
                            "memLineSize",
                            &[
                                ("single", "memSingle"),
                                ("dual", "memDual"),
                                ("quad", "memQuad"),
                                ("octo", "memOcto"),
                            ],
                            a.line.name(),
                        ),
                        ram::AttrId::Misaligned => {
                            bool_spec("misaligned", "memMisaligned", a.allow_misaligned)
                        }
                        ram::AttrId::Contents => spec(
                            "contents",
                            std("romContentsAttr"),
                            AttrKind::Fixed,
                            String::new(),
                            std("romContentsValue"),
                        ),
                        ram::AttrId::Label => text("label", "stdLabelAttr", &a.label),
                        ram::AttrId::LabelFont => font(),
                        ram::AttrId::LabelVisible => {
                            bool_spec("labelvisible", "stdLabelVisibility", a.label_visible)
                        }
                        ram::AttrId::Appearance => spec(
                            "appearance",
                            std("stdAppearanceAttr"),
                            AttrKind::Choice(vec![
                                ("classic".into(), std("stdClassicAppearance")),
                                (
                                    "logisim_evolution".into(),
                                    std("stdLogisimEvolutionAppearance"),
                                ),
                            ]),
                            a.attr_string(id),
                            std(if a.classic {
                                "stdClassicAppearance"
                            } else {
                                "stdLogisimEvolutionAppearance"
                            }),
                        ),
                    })
                    .collect()
            }
            Kind::Register(a) => {
                let triggers = [
                    Trigger::Rising,
                    Trigger::Falling,
                    Trigger::High,
                    Trigger::Low,
                ];
                let locs = [
                    LabelLoc::Center,
                    LabelLoc::Dir(Direction::North),
                    LabelLoc::Dir(Direction::South),
                    LabelLoc::Dir(Direction::East),
                    LabelLoc::Dir(Direction::West),
                ];
                let loc_display = |l: LabelLoc| match l {
                    LabelLoc::Center => std("stdLabelCenter"),
                    LabelLoc::Dir(d) => direction_display(d),
                };
                vec![
                    width(a.width),
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            triggers
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        a.trigger.name().to_string(),
                        std(a.trigger.display_key()),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    spec(
                        "labelloc",
                        std("stdLabelLocAttr"),
                        AttrKind::Choice(
                            locs.iter()
                                .map(|l| (l.name().to_string(), loc_display(*l)))
                                .collect(),
                        ),
                        a.label_loc.name().to_string(),
                        loc_display(a.label_loc),
                    ),
                    font(),
                    spec(
                        "showInTab",
                        std("registerShowInTab"),
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        a.show_in_tab.to_string(),
                        yes_no(a.show_in_tab),
                    ),
                    spec(
                        "appearance",
                        std("stdAppearanceAttr"),
                        AttrKind::Choice(vec![
                            ("classic".into(), std("stdClassicAppearance")),
                            (
                                "logisim_evolution".into(),
                                std("stdLogisimEvolutionAppearance"),
                            ),
                        ]),
                        (if a.classic {
                            "classic"
                        } else {
                            "logisim_evolution"
                        })
                        .to_string(),
                        std(if a.classic {
                            "stdClassicAppearance"
                        } else {
                            "stdLogisimEvolutionAppearance"
                        }),
                    ),
                ]
            }
            Kind::FlipFlop(k, a) => {
                let triggers: Vec<Trigger> = if k.allows_level_triggers() {
                    vec![
                        Trigger::Rising,
                        Trigger::Falling,
                        Trigger::High,
                        Trigger::Low,
                    ]
                } else {
                    vec![Trigger::Rising, Trigger::Falling]
                };
                vec![
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            triggers
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        a.trigger.name().to_string(),
                        std(a.trigger.display_key()),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    font(),
                    spec(
                        "appearance",
                        std("stdAppearanceAttr"),
                        AttrKind::Choice(vec![
                            ("classic".into(), std("stdClassicAppearance")),
                            (
                                "logisim_evolution".into(),
                                std("stdLogisimEvolutionAppearance"),
                            ),
                        ]),
                        (if a.classic {
                            "classic"
                        } else {
                            "logisim_evolution"
                        })
                        .to_string(),
                        std(if a.classic {
                            "stdClassicAppearance"
                        } else {
                            "stdLogisimEvolutionAppearance"
                        }),
                    ),
                ]
            }
            Kind::Splitter(a) => {
                let circ = |k: &str| CIRC.get(k);
                let appear_choices = vec![
                    ("left".to_string(), circ("splitterAppearanceLeft")),
                    ("right".to_string(), circ("splitterAppearanceRight")),
                    ("center".to_string(), circ("splitterAppearanceCenter")),
                    ("legacy".to_string(), circ("splitterAppearanceLegacy")),
                ];
                let appear_display = appear_choices
                    .iter()
                    .find(|(v, _)| v == a.appear.name())
                    .map(|(_, d)| d.clone())
                    .unwrap_or_default();
                let mut v = vec![
                    facing(a.facing),
                    spec(
                        "fanout",
                        circ("splitterFanOutAttr"),
                        AttrKind::Int { min: 1, max: 64 },
                        a.fanout.to_string(),
                        a.fanout.to_string(),
                    ),
                    spec(
                        "incoming",
                        circ("splitterBitWidthAttr"),
                        AttrKind::Int { min: 1, max: 64 },
                        a.incoming().to_string(),
                        a.incoming().to_string(),
                    ),
                    spec(
                        "appear",
                        circ("splitterAppearanceAttr"),
                        AttrKind::Choice(appear_choices),
                        a.appear.name().to_string(),
                        appear_display,
                    ),
                    spec(
                        "spacing",
                        circ("splitterSpacing"),
                        AttrKind::Int { min: 1, max: 9 },
                        a.spacing.to_string(),
                        a.spacing.to_string(),
                    ),
                ];
                // BitOutOption display: "None" or "Output N" with a direction note on the first/last end.
                let vertical = matches!(a.facing, Direction::East | Direction::West);
                let option = |value: i32| -> String {
                    if value < 0 {
                        return circ("splitterBitNone");
                    }
                    let mut s = CIRC.fmt("splitterBitEndOption", &[&value]);
                    let note = if value == 0 {
                        Some(if vertical {
                            Direction::North
                        } else {
                            Direction::East
                        })
                    } else if value == a.fanout - 1 {
                        Some(if vertical {
                            Direction::South
                        } else {
                            Direction::West
                        })
                    } else {
                        None
                    };
                    if let Some(d) = note {
                        s += &format!(" ({})", DATA.get(d.vertical_display_key()));
                    }
                    s
                };
                let choices: Vec<(String, String)> =
                    std::iter::once(("none".to_string(), option(-1)))
                        .chain((0..a.fanout).map(|i| (i.to_string(), option(i))))
                        .collect();
                for (i, &b) in a.bit_end.iter().enumerate() {
                    let stored = if b == 0 {
                        "none".to_string()
                    } else {
                        (b - 1).to_string()
                    };
                    v.push(spec(
                        &format!("bit{i}"),
                        CIRC.fmt("splitterBitAttr", &[&i]),
                        AttrKind::Choice(choices.clone()),
                        stored,
                        option(b - 1),
                    ));
                }
                v
            }
            Kind::Image(a) => {
                let lic_disp = |l: &str| match l {
                    "Unspecified" => std("imageLicenseUnspecifiedOpt"),
                    "Other" => std("imageLicenseOtherOpt"),
                    o => o.to_string(),
                };
                vec![
                    spec(
                        "image",
                        std("imageSourceAttr"),
                        AttrKind::ImageSource,
                        a.source.clone(),
                        a.source_display(&std("imageSourceNone")),
                    ),
                    spec(
                        "width",
                        std("imageWidthAttr"),
                        AttrKind::Text,
                        a.width.to_string(),
                        a.width.to_string(),
                    ),
                    spec(
                        "height",
                        std("imageHeightAttr"),
                        AttrKind::Text,
                        a.height.to_string(),
                        a.height.to_string(),
                    ),
                    spec(
                        "scale",
                        std("imageScaleAttr"),
                        AttrKind::Choice(
                            image::ImageScale::ALL
                                .iter()
                                .map(|v| (v.name().to_string(), std(v.display_key())))
                                .collect(),
                        ),
                        a.scale.name().to_string(),
                        std(a.scale.display_key()),
                    ),
                    spec(
                        "dataSize",
                        std("imageDataSizeAttr"),
                        AttrKind::Fixed,
                        a.data_size_formatted(),
                        a.data_size_formatted(),
                    ),
                    spec(
                        "license",
                        std("imageLicenseAttr"),
                        AttrKind::Choice(
                            image::LICENSES
                                .iter()
                                .map(|l| (l.to_string(), lic_disp(l)))
                                .collect(),
                        ),
                        a.license.clone(),
                        lic_disp(&a.license),
                    ),
                    text("attribution", "imageAttributionAttr", &a.attribution),
                ]
            }
            Kind::Text(a) => {
                let hs = [H_LEFT, H_RIGHT, H_CENTER];
                let vs = [V_TOP, V_BASELINE, V_BOTTOM, V_CENTER];
                let hkey = |v: i32| match v {
                    H_LEFT => "textHorzAlignLeftOpt",
                    H_RIGHT => "textHorzAlignRightOpt",
                    _ => "textHorzAlignCenterOpt",
                };
                let vkey = |v: i32| match v {
                    V_TOP => "textVertAlignTopOpt",
                    V_BASELINE => "textVertAlignBaseOpt",
                    V_BOTTOM => "textVertAlignBottomOpt",
                    _ => "textVertAlignCenterOpt",
                };
                vec![
                    spec(
                        "text",
                        std("textTextAttr"),
                        AttrKind::Text,
                        a.text.clone(),
                        a.text.clone(),
                    ),
                    spec(
                        "font",
                        std("textFontAttr"),
                        AttrKind::Fixed,
                        a.font.clone(),
                        a.font.clone(),
                    ),
                    spec(
                        "color",
                        std("textColorAttr"),
                        AttrKind::Text,
                        io::color_to_string(a.color),
                        io::color_to_string(a.color),
                    ),
                    spec(
                        "halign",
                        std("textHorzAlignAttr"),
                        AttrKind::Choice(
                            hs.iter()
                                .map(|v| (text::halign_name(*v).to_string(), std(hkey(*v))))
                                .collect(),
                        ),
                        text::halign_name(a.halign).to_string(),
                        std(hkey(a.halign)),
                    ),
                    spec(
                        "valign",
                        std("textVertAlignAttr"),
                        AttrKind::Choice(
                            vs.iter()
                                .map(|v| (text::valign_name(*v).to_string(), std(vkey(*v))))
                                .collect(),
                        ),
                        text::valign_name(a.valign).to_string(),
                        std(vkey(a.valign)),
                    ),
                ]
            }
            Kind::Opaque(a) => a
                .attrs
                .iter()
                .map(|(k, v)| spec(k, k.clone(), AttrKind::Fixed, v.clone(), v.clone()))
                .collect(),
            Kind::DotMatrix(a) => {
                let color_spec = |name: &str, label: String, c: Color| {
                    spec(
                        name,
                        label,
                        AttrKind::Text,
                        io::color_to_string(c),
                        io::color_to_string(c),
                    )
                };
                let yn = |b: bool| yes_no(b);
                let mut v = vec![
                    spec(
                        "inputtype",
                        std("ioMatrixInput"),
                        AttrKind::Choice(
                            dotmatrix::MatrixInput::ALL
                                .iter()
                                .map(|m| (m.name().to_string(), std(m.display_key())))
                                .collect(),
                        ),
                        a.input.name().to_string(),
                        std(a.input.display_key()),
                    ),
                    spec(
                        "matrixcols",
                        std("ioMatrixCols"),
                        AttrKind::Int { min: 1, max: 64 },
                        a.cols.to_string(),
                        a.cols.to_string(),
                    ),
                    spec(
                        "matrixrows",
                        std("ioMatrixRows"),
                        AttrKind::Int { min: 1, max: 64 },
                        a.rows.to_string(),
                        a.rows.to_string(),
                    ),
                    spec(
                        "selloc",
                        std("stdSelectLocAttr"),
                        AttrKind::Choice(vec![
                            ("bl".into(), std("stdSelectBottomLeftOption")),
                            ("tr".into(), std("stdSelectTopRightOption")),
                        ]),
                        (if a.select_top_right { "tr" } else { "bl" }).to_string(),
                        std(if a.select_top_right {
                            "stdSelectTopRightOption"
                        } else {
                            "stdSelectBottomLeftOption"
                        }),
                    ),
                    color_spec("color", std("ioOnColor"), a.on_color),
                    color_spec("offcolor", std("ioOffColor"), a.off_color),
                    spec(
                        "persist",
                        std("ioMatrixPersistenceAttr"),
                        AttrKind::Int {
                            min: 0,
                            max: i32::MAX,
                        },
                        a.persist.to_string(),
                        a.persist.to_string(),
                    ),
                    spec(
                        "dotshape",
                        std("ioMatrixShape"),
                        AttrKind::Choice(
                            dotmatrix::DotShape::ALL
                                .iter()
                                .map(|m| (m.name().to_string(), std(m.display_key())))
                                .collect(),
                        ),
                        a.shape.name().to_string(),
                        std(a.shape.display_key()),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    spec(
                        "labelloc",
                        std("stdLabelLocAttr"),
                        AttrKind::Choice(dirs()),
                        a.label_loc.name().to_string(),
                        direction_display(a.label_loc),
                    ),
                    font(),
                    spec(
                        "labelvisible",
                        std("stdLabelVisibility"),
                        AttrKind::Choice(vec![
                            ("true".into(), yn(true)),
                            ("false".into(), yn(false)),
                        ]),
                        a.label_visible.to_string(),
                        yn(a.label_visible),
                    ),
                ];
                if a.bar {
                    // LedBar: rows and dot shape are hidden, the input format has its own labels
                    v.retain(|sp| sp.name != "matrixrows" && sp.name != "dotshape");
                    for sp in v.iter_mut() {
                        if sp.name == "inputtype" {
                            sp.label = std("ioLedBarInput");
                            sp.kind = AttrKind::Choice(vec![
                                ("column".into(), std("ioLedBarInputSeparated")),
                                ("row".into(), std("ioLedBarInputOneWire")),
                            ]);
                            sp.display = std(if a.input == dotmatrix::MatrixInput::Row {
                                "ioLedBarInputOneWire"
                            } else {
                                "ioLedBarInputSeparated"
                            });
                        } else if sp.name == "matrixcols" {
                            sp.label = std("ioLedBarSegments");
                        }
                    }
                    v.insert(1, facing(a.facing));
                    v.insert(
                        2,
                        spec(
                            "height",
                            std("ioLedBarHeight"),
                            AttrKind::Int { min: 1, max: 8 },
                            a.height.to_string(),
                            a.height.to_string(),
                        ),
                    );
                }
                v
            }
            Kind::Joystick(a) => {
                let color_spec = |name: &str, label: String, c: Color| {
                    spec(
                        name,
                        label,
                        AttrKind::Text,
                        io::color_to_string(c),
                        io::color_to_string(c),
                    )
                };
                vec![
                    facing(a.facing),
                    spec(
                        "bits",
                        std("ioBitWidthAttr"),
                        AttrKind::Int { min: 2, max: 5 },
                        a.bits.to_string(),
                        a.bits.to_string(),
                    ),
                    color_spec("color", std("ioColorAttr"), a.color),
                    color_spec("bg", std("ioBackgroundColor"), a.background),
                ]
            }
            Kind::Buzzer(a) => vec![
                facing(a.facing),
                spec(
                    "selloc",
                    std("stdSelectLocAttr"),
                    AttrKind::Choice(vec![
                        ("bl".into(), std("stdSelectBottomLeftOption")),
                        ("tr".into(), std("stdSelectTopRightOption")),
                    ]),
                    (if a.select_top_right { "tr" } else { "bl" }).to_string(),
                    std(if a.select_top_right {
                        "stdSelectTopRightOption"
                    } else {
                        "stdSelectBottomLeftOption"
                    }),
                ),
                spec(
                    "freq_measure",
                    std("buzzerFrequecy"),
                    AttrKind::Choice(vec![
                        ("Hz".into(), std("Hz")),
                        ("dHz".into(), std("buzzerUnitDhz")),
                    ]),
                    (if a.dhz { "dHz" } else { "Hz" }).to_string(),
                    std(if a.dhz { "buzzerUnitDhz" } else { "Hz" }),
                ),
                spec(
                    "vol_width",
                    std("buzzerVolumeBitWidth"),
                    AttrKind::Int { min: 1, max: 64 },
                    a.vol_width.to_string(),
                    a.vol_width.to_string(),
                ),
                text("label", "stdLabelAttr", &a.label),
                font(),
                spec(
                    "waveform",
                    std("buzzerWaveform"),
                    AttrKind::Choice(
                        dotmatrix::Waveform::ALL
                            .iter()
                            .map(|w| (w.name().to_string(), std(w.display_key())))
                            .collect(),
                    ),
                    a.waveform.name().to_string(),
                    std(a.waveform.display_key()),
                ),
                spec(
                    "channel",
                    std("buzzerChannel"),
                    AttrKind::Choice(vec![
                        ("3".into(), std("buzzerChannelBoth")),
                        ("1".into(), std("buzzerChannelLeft")),
                        ("2".into(), std("buzzerChannelRight")),
                    ]),
                    a.channel.to_string(),
                    std(match a.channel {
                        1 => "buzzerChannelLeft",
                        2 => "buzzerChannelRight",
                        _ => "buzzerChannelBoth",
                    }),
                ),
                spec(
                    "smooth_level",
                    std("buzzerSmoothLevel"),
                    AttrKind::Int { min: 0, max: 10 },
                    a.smooth_level.to_string(),
                    a.smooth_level.to_string(),
                ),
                spec(
                    "smooth_width",
                    std("buzzerSmoothWidth"),
                    AttrKind::Int { min: 1, max: 10 },
                    a.smooth_width.to_string(),
                    a.smooth_width.to_string(),
                ),
            ],
            Kind::ShiftReg(a) => {
                let triggers = [Trigger::Rising, Trigger::Falling];
                vec![
                    width(a.width),
                    spec(
                        "length",
                        std("shiftRegLengthAttr"),
                        AttrKind::Int { min: 1, max: 64 },
                        a.length.to_string(),
                        a.length.to_string(),
                    ),
                    spec(
                        "parallel",
                        std("shiftRegParallelAttr"),
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        a.parallel.to_string(),
                        yes_no(a.parallel),
                    ),
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            triggers
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        a.trigger.name().to_string(),
                        std(a.trigger.display_key()),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    font(),
                    spec(
                        "appearance",
                        std("stdAppearanceAttr"),
                        AttrKind::Choice(vec![
                            ("classic".into(), std("stdClassicAppearance")),
                            (
                                "logisim_evolution".into(),
                                std("stdLogisimEvolutionAppearance"),
                            ),
                        ]),
                        (if a.classic {
                            "classic"
                        } else {
                            "logisim_evolution"
                        })
                        .to_string(),
                        std(if a.classic {
                            "stdClassicAppearance"
                        } else {
                            "stdLogisimEvolutionAppearance"
                        }),
                    ),
                ]
            }
            Kind::Telnet(a) => {
                let mode = a.mode.to_string();
                let locs = [
                    LabelLoc::Center,
                    LabelLoc::Dir(Direction::North),
                    LabelLoc::Dir(Direction::South),
                    LabelLoc::Dir(Direction::East),
                    LabelLoc::Dir(Direction::West),
                ];
                let loc_display = |l: LabelLoc| match l {
                    LabelLoc::Center => std("stdLabelCenter"),
                    LabelLoc::Dir(d) => direction_display(d),
                };
                let edge = if a.falling {
                    Trigger::Falling
                } else {
                    Trigger::Rising
                };
                vec![
                    spec(
                        "telnetMode",
                        std("telnetModeAttr"),
                        AttrKind::Choice(vec![
                            ("true".into(), "true".into()),
                            ("false".into(), "false".into()),
                        ]),
                        mode.clone(),
                        mode,
                    ),
                    spec(
                        "port",
                        std("telnetPortAttr"),
                        AttrKind::Int { min: 1, max: 65535 },
                        a.port.to_string(),
                        a.port.to_string(),
                    ),
                    spec(
                        "buflen",
                        std("keybBufferLengthAttr"),
                        AttrKind::Int {
                            min: 1,
                            max: telnet::MAX_BUFFER,
                        },
                        a.buflen.to_string(),
                        a.buflen.to_string(),
                    ),
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            [Trigger::Rising, Trigger::Falling]
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        edge.name().to_string(),
                        std(edge.display_key()),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    spec(
                        "labelloc",
                        std("stdLabelLocAttr"),
                        AttrKind::Choice(
                            locs.iter()
                                .map(|l| (l.name().to_string(), loc_display(*l)))
                                .collect(),
                        ),
                        a.label_loc.name().to_string(),
                        loc_display(a.label_loc),
                    ),
                    font(),
                ]
            }
            Kind::Rtc(a) => vec![
                facing(a.facing),
                spec(
                    "timeType",
                    std("realTimeClockTimeType"),
                    AttrKind::Choice(vec![
                        ("1".into(), std("realTimeClockEpochMilliseconds")),
                        ("2".into(), std("realTimeClockEpochSeconds")),
                    ]),
                    (if a.seconds { "2" } else { "1" }).to_string(),
                    std(if a.seconds {
                        "realTimeClockEpochSeconds"
                    } else {
                        "realTimeClockEpochMilliseconds"
                    }),
                ),
                spec(
                    "porsize",
                    std("PorSize"),
                    AttrKind::Choice(vec![
                        ("1".into(), std("porSizeMedium")),
                        ("2".into(), std("porSizeNarrow")),
                    ]),
                    (if a.narrow { "2" } else { "1" }).to_string(),
                    std(if a.narrow {
                        "porSizeNarrow"
                    } else {
                        "porSizeMedium"
                    }),
                ),
            ],
            Kind::Por(a) => vec![
                facing(a.facing),
                spec(
                    "porsize",
                    std("PorSize"),
                    AttrKind::Choice(
                        por::PorSize::ALL
                            .iter()
                            .map(|v| (v.id().to_string(), std(v.display_key())))
                            .collect(),
                    ),
                    a.size.id().to_string(),
                    std(a.size.display_key()),
                ),
                spec(
                    "porTransition",
                    std("porTransition"),
                    AttrKind::Choice(vec![
                        ("1".into(), std("porHighToLow")),
                        ("2".into(), std("porLowToHigh")),
                    ]),
                    por::transition_id(a.high_to_low).to_string(),
                    std(if a.high_to_low {
                        "porHighToLow"
                    } else {
                        "porLowToHigh"
                    }),
                ),
                spec(
                    "PorHighDuration",
                    std("porHighAttr"),
                    AttrKind::Text,
                    a.duration.to_string(),
                    if a.duration == 1 {
                        std("PORDurationOneValue")
                    } else {
                        STD.fmt("PORDurationValue", &[&a.duration])
                    },
                ),
            ],
            Kind::Pla(a) => {
                let locs = [
                    LabelLoc::Center,
                    LabelLoc::Dir(Direction::North),
                    LabelLoc::Dir(Direction::South),
                    LabelLoc::Dir(Direction::East),
                    LabelLoc::Dir(Direction::West),
                ];
                let loc_display = |l: LabelLoc| match l {
                    LabelLoc::Center => std("stdLabelCenter"),
                    LabelLoc::Dir(d) => direction_display(d),
                };
                let bw = |name: &str, key: &str, w: BitWidth| {
                    spec(
                        name,
                        std(key),
                        AttrKind::Int { min: 1, max: 32 },
                        w.to_string(),
                        w.to_string(),
                    )
                };
                vec![
                    facing(a.facing),
                    bw("in_width", "plaBitWidthIn", a.in_width),
                    bw("out_width", "plaBitWidthOut", a.out_width),
                    spec(
                        "table",
                        std("plaProgram"),
                        AttrKind::PlaTable,
                        a.table.to_standard_string(),
                        std("plaClickToEdit"),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    spec(
                        "labelloc",
                        std("stdLabelLocAttr"),
                        AttrKind::Choice(
                            locs.iter()
                                .map(|l| (l.name().to_string(), loc_display(*l)))
                                .collect(),
                        ),
                        a.label_loc.name().to_string(),
                        loc_display(a.label_loc),
                    ),
                    font(),
                ]
            }
            Kind::Random(a) => {
                let triggers = [Trigger::Rising, Trigger::Falling];
                vec![
                    width(a.width),
                    spec(
                        "seed",
                        std("randomSeedAttr"),
                        AttrKind::Int {
                            min: i32::MIN,
                            max: i32::MAX,
                        },
                        a.seed.to_string(),
                        a.seed.to_string(),
                    ),
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            triggers
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        a.trigger.name().to_string(),
                        std(a.trigger.display_key()),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    font(),
                    spec(
                        "appearance",
                        std("stdAppearanceAttr"),
                        AttrKind::Choice(vec![
                            ("classic".into(), std("stdClassicAppearance")),
                            (
                                "logisim_evolution".into(),
                                std("stdLogisimEvolutionAppearance"),
                            ),
                        ]),
                        (if a.classic {
                            "classic"
                        } else {
                            "logisim_evolution"
                        })
                        .to_string(),
                        std(if a.classic {
                            "stdClassicAppearance"
                        } else {
                            "stdLogisimEvolutionAppearance"
                        }),
                    ),
                ]
            }
            Kind::Probe(a) => vec![
                facing(a.facing),
                spec(
                    "radix",
                    CIRC.get("radixAttr"),
                    AttrKind::Choice(
                        wiring::Radix::ALL
                            .iter()
                            .map(|r| (r.save_name().to_string(), CIRC.get(r.display_key())))
                            .collect(),
                    ),
                    a.radix.save_name().to_string(),
                    CIRC.get(a.radix.display_key()),
                ),
                text("label", "stdLabelAttr", &a.label),
                spec(
                    "labelloc",
                    std("stdLabelLocAttr"),
                    AttrKind::Choice(dirs()),
                    a.label_loc.name().to_string(),
                    direction_display(a.label_loc),
                ),
                font(),
                spec(
                    "appearance",
                    std("stdAppearanceAttr"),
                    AttrKind::Choice(vec![
                        ("classic".into(), std("stdClassicAppearance")),
                        ("NewPins".into(), std("probeNewPin")),
                    ]),
                    (if a.new_appearance {
                        "NewPins"
                    } else {
                        "classic"
                    })
                    .to_string(),
                    std(if a.new_appearance {
                        "probeNewPin"
                    } else {
                        "stdClassicAppearance"
                    }),
                ),
            ],
            Kind::Video(a) => {
                // `VideoAttributes.getAttributes`: width/height only for a Custom resolution.
                let opts = |v: &[&str]| -> AttrKind {
                    AttrKind::Choice(v.iter().map(|s| (s.to_string(), s.to_string())).collect())
                };
                let choice = |name: &str, key: &str, kind: AttrKind, v: &str| {
                    spec(name, std(key), kind, v.to_string(), v.to_string())
                };
                let int = |name: &str, key: &str, min: i32, max: i32, v: i32| {
                    spec(
                        name,
                        std(key),
                        AttrKind::Int { min, max },
                        v.to_string(),
                        v.to_string(),
                    )
                };
                let models: Vec<&str> = video::ColorModel::ALL.iter().map(|m| m.name()).collect();
                let mut v = vec![
                    choice(
                        "cursor",
                        "rgbVideoCursor",
                        opts(&[video::BLINK_YES, video::BLINK_NO]),
                        if a.blink {
                            video::BLINK_YES
                        } else {
                            video::BLINK_NO
                        },
                    ),
                    choice(
                        "reset",
                        "rgbVideoReset",
                        opts(&[video::RESET_ASYNC, video::RESET_SYNC]),
                        if a.reset_sync {
                            video::RESET_SYNC
                        } else {
                            video::RESET_ASYNC
                        },
                    ),
                    choice("color", "rgbVideoColor", opts(&models), a.color.name()),
                    spec(
                        "resolution",
                        std("rgbVideoResolution"),
                        AttrKind::Choice(
                            (0..video::RESOLUTIONS.len())
                                .map(|i| (video::resolution_name(i), video::resolution_display(i)))
                                .collect(),
                        ),
                        video::resolution_name(a.resolution),
                        video::resolution_display(a.resolution),
                    ),
                ];
                if a.size_visible() {
                    v.push(int("width", "rgbVideoWidth", 2, 4096, a.width));
                    v.push(int("height", "rgbVideoHeight", 2, 4096, a.height));
                }
                v.push(int("scale", "rgbVideoScale", 1, 8, a.scale));
                if a.buffered {
                    // PORT EXTENSION (no Java string)
                    v.push(spec(
                        "buffers",
                        "Buffers".to_string(),
                        AttrKind::Int {
                            min: video::MIN_BUFFERS,
                            max: video::MAX_BUFFERS,
                        },
                        a.buffers.to_string(),
                        a.buffers.to_string(),
                    ));
                }
                v
            }
            Kind::Tty(a) => {
                let triggers = [Trigger::Rising, Trigger::Falling];
                let color_spec = |name: &str, label: String, c: Color| {
                    spec(
                        name,
                        label,
                        AttrKind::Text,
                        io::color_to_string(c),
                        io::color_to_string(c),
                    )
                };
                vec![
                    spec(
                        "rows",
                        std("ttyRowsAttr"),
                        AttrKind::Int { min: 1, max: 48 },
                        a.rows.to_string(),
                        a.rows.to_string(),
                    ),
                    spec(
                        "cols",
                        std("ttyColsAttr"),
                        AttrKind::Int { min: 1, max: 120 },
                        a.cols.to_string(),
                        a.cols.to_string(),
                    ),
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            triggers
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        a.trigger.name().to_string(),
                        std(a.trigger.display_key()),
                    ),
                    color_spec("color", std("ioColorAttr"), a.color),
                    color_spec("bg", std("ioBackgroundColor"), a.background),
                ]
            }
            Kind::Keyboard(a) => {
                let triggers = [Trigger::Rising, Trigger::Falling];
                vec![
                    spec(
                        "buflen",
                        std("keybBufferLengthAttr"),
                        AttrKind::Int { min: 1, max: 256 },
                        a.buflen.to_string(),
                        a.buflen.to_string(),
                    ),
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            triggers
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        a.trigger.name().to_string(),
                        std(a.trigger.display_key()),
                    ),
                ]
            }
            Kind::Extender(a) => vec![
                spec(
                    "in_width",
                    std("extenderInAttr"),
                    AttrKind::Int { min: 1, max: 64 },
                    a.in_width.to_string(),
                    a.in_width.to_string(),
                ),
                spec(
                    "out_width",
                    std("extenderOutAttr"),
                    AttrKind::Int { min: 1, max: 64 },
                    a.out_width.to_string(),
                    a.out_width.to_string(),
                ),
                spec(
                    "type",
                    std("extenderTypeAttr"),
                    AttrKind::Choice(
                        misc::ExtType::ALL
                            .iter()
                            .map(|t| (t.name().to_string(), std(t.display_key())))
                            .collect(),
                    ),
                    a.ty.name().to_string(),
                    std(a.ty.display_key()),
                ),
            ],
            Kind::BitSelector(a) => vec![
                facing(a.facing),
                spec(
                    "selloc",
                    std("plexerSelectLocAttr"),
                    AttrKind::Choice(vec![
                        ("bl".into(), std("plexerSelectLocBottomLeft")),
                        ("tr".into(), std("plexerSelectLocTopRight")),
                    ]),
                    (if a.select_top_right { "tr" } else { "bl" }).to_string(),
                    std(if a.select_top_right {
                        "plexerSelectLocTopRight"
                    } else {
                        "plexerSelectLocBottomLeft"
                    }),
                ),
                width(a.width),
                spec(
                    "group",
                    std("bitSelectorGroupAttr"),
                    AttrKind::Int { min: 1, max: 64 },
                    a.group.to_string(),
                    a.group.to_string(),
                ),
            ],
            Kind::Priority(a) => vec![
                facing(a.facing),
                spec(
                    "select",
                    std("plexerSelectBitsAttr"),
                    AttrKind::Int { min: 1, max: 5 },
                    a.select.to_string(),
                    a.select.to_string(),
                ),
                spec(
                    "disabled",
                    std("plexerDisabledAttr"),
                    AttrKind::Choice(vec![
                        ("0".into(), std("plexerDisabledZero")),
                        ("Z".into(), std("plexerDisabledFloating")),
                    ]),
                    (if a.disabled_zero { "0" } else { "Z" }).to_string(),
                    std(if a.disabled_zero {
                        "plexerDisabledZero"
                    } else {
                        "plexerDisabledFloating"
                    }),
                ),
            ],
            Kind::Counter(a) => {
                let triggers = [Trigger::Rising, Trigger::Falling];
                let locs = [
                    LabelLoc::Center,
                    LabelLoc::Dir(Direction::North),
                    LabelLoc::Dir(Direction::South),
                    LabelLoc::Dir(Direction::East),
                    LabelLoc::Dir(Direction::West),
                ];
                let loc_display = |l: LabelLoc| match l {
                    LabelLoc::Center => std("stdLabelCenter"),
                    LabelLoc::Dir(d) => direction_display(d),
                };
                vec![
                    width(a.width),
                    text("max", "counterMaxAttr", &format!("0x{:x}", a.max)),
                    spec(
                        "ongoal",
                        std("counterGoalAttr"),
                        AttrKind::Choice(
                            counter::OnGoal::ALL
                                .iter()
                                .map(|g| (g.name().to_string(), std(g.display_key())))
                                .collect(),
                        ),
                        a.on_goal.name().to_string(),
                        std(a.on_goal.display_key()),
                    ),
                    spec(
                        "trigger",
                        std("stdTriggerAttr"),
                        AttrKind::Choice(
                            triggers
                                .iter()
                                .map(|t| (t.name().to_string(), std(t.display_key())))
                                .collect(),
                        ),
                        a.trigger.name().to_string(),
                        std(a.trigger.display_key()),
                    ),
                    text("label", "stdLabelAttr", &a.label),
                    font(),
                    spec(
                        "labelloc",
                        std("stdLabelLocAttr"),
                        AttrKind::Choice(
                            locs.iter()
                                .map(|l| (l.name().to_string(), loc_display(*l)))
                                .collect(),
                        ),
                        a.label_loc.name().to_string(),
                        loc_display(a.label_loc),
                    ),
                    spec(
                        "showInTab",
                        std("registerShowInTab"),
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        a.show_in_tab.to_string(),
                        yes_no(a.show_in_tab),
                    ),
                    spec(
                        "appearance",
                        std("stdAppearanceAttr"),
                        AttrKind::Choice(vec![
                            ("classic".into(), std("stdClassicAppearance")),
                            (
                                "logisim_evolution".into(),
                                std("stdLogisimEvolutionAppearance"),
                            ),
                        ]),
                        (if a.classic {
                            "classic"
                        } else {
                            "logisim_evolution"
                        })
                        .to_string(),
                        std(if a.classic {
                            "stdClassicAppearance"
                        } else {
                            "stdLogisimEvolutionAppearance"
                        }),
                    ),
                ]
            }
            Kind::Fp(k, a) => {
                let fp = |name: &str, key: &str, w: BitWidth| {
                    spec(
                        name,
                        std(key),
                        AttrKind::Choice(
                            ["8", "16", "32", "64"]
                                .iter()
                                .map(|s| (s.to_string(), s.to_string()))
                                .collect(),
                        ),
                        w.to_string(),
                        w.to_string(),
                    )
                };
                let mut v = Vec::new();
                if k.has_int_width() {
                    v.push(width(a.int_width));
                }
                if k.has_fp_width() {
                    v.push(fp("fpwidth", "stdFPDataWidthAttr", a.fp_width));
                } else {
                    v.push(fp("fpwidthin", "fpToFpDataWidthIn", a.width_in));
                    v.push(fp("fpwidthout", "fpToFpDataWidthOut", a.width_out));
                }
                if let Some((name, label, choices)) = k.mode_attr() {
                    v.push(spec(
                        name,
                        std(label),
                        AttrKind::Choice(
                            choices
                                .iter()
                                .map(|(s, key)| (s.to_string(), std(key)))
                                .collect(),
                        ),
                        choices[a.mode].0.to_string(),
                        std(choices[a.mode].1),
                    ));
                }
                if *k == fparith::FpKind::Constant {
                    let t = crate::java::double_to_string(a.value);
                    v.push(spec(
                        "value",
                        std("constantValueAttr"),
                        AttrKind::Text,
                        t.clone(),
                        t,
                    ));
                }
                v
            }
            Kind::Arith(k, a) => {
                let mut v = vec![width(a.width)];
                if k.has_mode() {
                    let modes: Vec<(String, String)> = if *k == ArithKind::Multiplier {
                        vec![
                            ("twosComplement".into(), std("twosComplementOption")),
                            (
                                "signedUnsigned".into(),
                                std("multiplierSignedUnsignedOption"),
                            ),
                            ("unsigned".into(), std("unsignedOption")),
                        ]
                    } else {
                        vec![
                            ("twosComplement".into(), std("twosComplementOption")),
                            ("unsigned".into(), std("unsignedOption")),
                        ]
                    };
                    v.push(spec(
                        "mode",
                        std("comparatorType"),
                        AttrKind::Choice(modes),
                        a.mode.name().to_string(),
                        std(match a.mode {
                            arith::Mode::Signed => "twosComplementOption",
                            arith::Mode::SignedUnsigned => "multiplierSignedUnsignedOption",
                            arith::Mode::Unsigned => "unsignedOption",
                        }),
                    ));
                }
                if *k == ArithKind::Shifter {
                    let shifts = [
                        arith::Shift::LogicalLeft,
                        arith::Shift::LogicalRight,
                        arith::Shift::ArithmeticRight,
                        arith::Shift::RollLeft,
                        arith::Shift::RollRight,
                    ];
                    v.push(spec(
                        "shift",
                        std("shifterShiftAttr"),
                        AttrKind::Choice(
                            shifts
                                .iter()
                                .map(|s| (s.name().to_string(), std(s.display_key())))
                                .collect(),
                        ),
                        a.shift.name().to_string(),
                        std(a.shift.display_key()),
                    ));
                }
                v
            }
            Kind::BitAdder(a) => vec![
                width(a.width),
                spec(
                    "inputs",
                    std("gateInputsAttr"),
                    AttrKind::Int { min: 1, max: 64 },
                    a.inputs.to_string(),
                    a.inputs.to_string(),
                ),
            ],
            Kind::BitFinder(a) => vec![
                width(a.width),
                spec(
                    "type",
                    std("bitFinderTypeAttr"),
                    AttrKind::Choice(
                        arith::FinderType::ALL
                            .iter()
                            .map(|t| {
                                let (k, z) = t.display();
                                (t.name().to_string(), format!("{} {}", std(k), z))
                            })
                            .collect(),
                    ),
                    a.ty.name().to_string(),
                    {
                        let (k, z) = a.ty.display();
                        format!("{} {}", std(k), z)
                    },
                ),
            ],
            Kind::SevenSeg(a) | Kind::HexDigit(a) => {
                let hex = matches!(self.kind, Kind::HexDigit(_));
                let color_spec = |name: &str, label: String, c: Color| {
                    spec(
                        name,
                        label,
                        AttrKind::Text,
                        io::color_to_string(c),
                        io::color_to_string(c),
                    )
                };
                let yn = |name: &str, label: String, b: bool| {
                    spec(
                        name,
                        label,
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        b.to_string(),
                        yes_no(b),
                    )
                };
                let locs = [
                    LabelLoc::Center,
                    LabelLoc::Dir(Direction::North),
                    LabelLoc::Dir(Direction::South),
                    LabelLoc::Dir(Direction::East),
                    LabelLoc::Dir(Direction::West),
                ];
                let loc_display = |l: LabelLoc| match l {
                    LabelLoc::Center => std("stdLabelCenter"),
                    LabelLoc::Dir(d) => direction_display(d),
                };
                let mut v = vec![
                    color_spec("color", std("ioOnColor"), a.on_color),
                    color_spec("offcolor", std("ioOffColor"), a.off_color),
                    color_spec("bg", std("ioBackgroundColor"), a.background),
                ];
                if !hex {
                    v.push(yn("active", std("ioActiveAttr"), a.active_high));
                }
                v.push(yn("decimalPoint", std("SevenSegDP"), a.dp));
                if !hex {
                    v.push(spec(
                        "inputmode",
                        std("SevenSegInput"),
                        AttrKind::Choice(vec![
                            ("separate".into(), std("SevenSegInputSeparate")),
                            ("bus".into(), std("SevenSegInputBus")),
                        ]),
                        (if a.bus_input { "bus" } else { "separate" }).to_string(),
                        std(if a.bus_input {
                            "SevenSegInputBus"
                        } else {
                            "SevenSegInputSeparate"
                        }),
                    ));
                    v.push(spec(
                        "busside",
                        std("SevenSegBusSide"),
                        AttrKind::Choice(dirs()),
                        a.bus_side.name().to_string(),
                        direction_display(a.bus_side),
                    ));
                }
                v.push(text("label", "stdLabelAttr", &a.label));
                v.push(spec(
                    "labelloc",
                    std("stdLabelLocAttr"),
                    AttrKind::Choice(
                        locs.iter()
                            .map(|l| (l.name().to_string(), loc_display(*l)))
                            .collect(),
                    ),
                    a.label_loc.name().to_string(),
                    loc_display(a.label_loc),
                ));
                v.push(font());
                v.push(yn(
                    "labelvisible",
                    std("stdLabelVisibility"),
                    a.label_visible,
                ));
                v
            }
            Kind::Led(_) | Kind::Button(_) | Kind::Dip(_) => {
                let color_spec = |name: &str, label: String, c: Color| {
                    spec(
                        name,
                        label,
                        AttrKind::Text,
                        io::color_to_string(c),
                        io::color_to_string(c),
                    )
                };
                let loc_spec = |l: LabelLoc| {
                    let locs = [
                        LabelLoc::Center,
                        LabelLoc::Dir(Direction::North),
                        LabelLoc::Dir(Direction::South),
                        LabelLoc::Dir(Direction::East),
                        LabelLoc::Dir(Direction::West),
                    ];
                    let disp = |l: LabelLoc| match l {
                        LabelLoc::Center => std("stdLabelCenter"),
                        LabelLoc::Dir(d) => direction_display(d),
                    };
                    spec(
                        "labelloc",
                        std("stdLabelLocAttr"),
                        AttrKind::Choice(
                            locs.iter()
                                .map(|x| (x.name().to_string(), disp(*x)))
                                .collect(),
                        ),
                        l.name().to_string(),
                        disp(l),
                    )
                };
                let yn_spec = |name: &str, label: String, b: bool| {
                    spec(
                        name,
                        label,
                        AttrKind::Choice(vec![
                            ("true".into(), yes_no(true)),
                            ("false".into(), yes_no(false)),
                        ]),
                        b.to_string(),
                        yes_no(b),
                    )
                };
                match &self.kind {
                    Kind::Led(a) => vec![
                        facing(a.facing),
                        color_spec("color", std("ioOnColor"), a.on_color),
                        color_spec("offcolor", std("ioOffColor"), a.off_color),
                        yn_spec("active", std("ioActiveAttr"), a.active_high),
                        text("label", "stdLabelAttr", &a.label),
                        loc_spec(a.label_loc),
                        font(),
                        yn_spec("labelvisible", std("stdLabelVisibility"), a.label_visible),
                    ],
                    Kind::Button(a) => vec![
                        facing(a.facing),
                        color_spec("color", std("ioColor"), a.color),
                        spec(
                            "press",
                            std("buttonPressAttr"),
                            AttrKind::Choice(vec![
                                ("active".into(), std("buttonPressActive")),
                                ("passive".into(), std("buttonPressPassive")),
                            ]),
                            (if a.passive { "passive" } else { "active" }).to_string(),
                            std(if a.passive {
                                "buttonPressPassive"
                            } else {
                                "buttonPressActive"
                            }),
                        ),
                        text("label", "stdLabelAttr", &a.label),
                        loc_spec(a.label_loc),
                        font(),
                        yn_spec("labelvisible", std("stdLabelVisibility"), a.label_visible),
                    ],
                    Kind::Dip(a) => vec![
                        facing(a.facing),
                        text("label", "stdLabelAttr", &a.label),
                        loc_spec(a.label_loc),
                        font(),
                        yn_spec("labelvisible", std("stdLabelVisibility"), a.label_visible),
                        spec(
                            "number",
                            std("nrOfSwitch"),
                            AttrKind::Int { min: 1, max: 32 },
                            a.size.to_string(),
                            a.size.to_string(),
                        ),
                        spec(
                            "resetbehavior",
                            std("dipResetBehavior"),
                            AttrKind::Choice(vec![
                                ("open".into(), std("dipResetOpen")),
                                ("closed".into(), std("dipResetClosed")),
                                ("last".into(), std("dipResetLast")),
                            ]),
                            a.reset.name().to_string(),
                            std(match a.reset {
                                io::DipReset::Open => "dipResetOpen",
                                io::DipReset::Closed => "dipResetClosed",
                                io::DipReset::Last => "dipResetLast",
                            }),
                        ),
                        text("positions", "dipPositions", &format!("0x{:x}", a.positions)),
                    ],
                    _ => Vec::new(),
                }
            }
            Kind::Subcircuit(a) => vec![
                facing(a.facing),
                text("label", "stdLabelAttr", &a.label),
                spec(
                    "labelloc",
                    std("circuitLabelLocAttr"),
                    AttrKind::Choice(dirs()),
                    a.label_loc.name().to_string(),
                    direction_display(a.label_loc),
                ),
                font(),
            ],
            Kind::Tunnel(a) => vec![
                facing(a.facing),
                width(a.width),
                text("label", "stdLabelAttr", &a.label),
                font(),
            ],
            Kind::Transistor(a) | Kind::TransGate(a) => {
                let mut v = Vec::new();
                if matches!(self.kind, Kind::Transistor(_)) {
                    v.push(spec(
                        "type",
                        std("transistorTypeAttr"),
                        AttrKind::Choice(vec![
                            ("p".into(), std("transistorTypeP")),
                            ("n".into(), std("transistorTypeN")),
                        ]),
                        (if a.n_type { "n" } else { "p" }).to_string(),
                        std(if a.n_type {
                            "transistorTypeN"
                        } else {
                            "transistorTypeP"
                        }),
                    ));
                }
                v.push(facing(a.facing));
                v.push(spec(
                    "selloc",
                    std("stdSelectLocAttr"),
                    AttrKind::Choice(vec![
                        ("bl".into(), std("stdSelectBottomLeftOption")),
                        ("tr".into(), std("stdSelectTopRightOption")),
                    ]),
                    (if a.select_top_right { "tr" } else { "bl" }).to_string(),
                    std(if a.select_top_right {
                        "stdSelectTopRightOption"
                    } else {
                        "stdSelectBottomLeftOption"
                    }),
                ));
                v.push(width(a.width));
                v
            }
            Kind::Pull(a) => vec![
                facing(a.facing),
                spec(
                    "pull",
                    std("pullTypeAttr"),
                    AttrKind::Choice(vec![
                        ("0".into(), std("pullZeroType")),
                        ("1".into(), std("pullOneType")),
                        ("X".into(), std("pullErrorType")),
                    ]),
                    (if a.pull == Value::TRUE {
                        "1"
                    } else if a.pull == Value::ERROR {
                        "X"
                    } else {
                        "0"
                    })
                    .to_string(),
                    std(if a.pull == Value::TRUE {
                        "pullOneType"
                    } else if a.pull == Value::ERROR {
                        "pullErrorType"
                    } else {
                        "pullZeroType"
                    }),
                ),
            ],
            Kind::Power(a) | Kind::Ground(a) => vec![facing(a.facing), width(a.width)],
            Kind::NoConnect(w) => vec![width(*w)],
            Kind::Constant(a) => vec![
                facing(a.facing),
                width(a.width),
                spec(
                    "value",
                    std("constantValueAttr"),
                    AttrKind::Text,
                    format!("0x{:x}", a.value.to_long_value()),
                    format!("0x{:x}", a.value.to_long_value()),
                ),
            ],
            Kind::Clock(a) => vec![
                facing(a.facing),
                spec(
                    "highDuration",
                    std("clockHighAttr"),
                    AttrKind::Int {
                        min: 1,
                        max: i32::MAX,
                    },
                    a.high.to_string(),
                    a.high.to_string(),
                ),
                spec(
                    "lowDuration",
                    std("clockLowAttr"),
                    AttrKind::Int {
                        min: 1,
                        max: i32::MAX,
                    },
                    a.low.to_string(),
                    a.low.to_string(),
                ),
                spec(
                    "phaseOffset",
                    std("clockPhaseAttr"),
                    AttrKind::Int {
                        min: 0,
                        max: i32::MAX,
                    },
                    a.phase.to_string(),
                    a.phase.to_string(),
                ),
                text("label", "stdLabelAttr", &a.label),
                spec(
                    "labelloc",
                    std("stdLabelLocAttr"),
                    AttrKind::Fixed,
                    String::new(),
                    direction_display(Direction::West),
                ),
                font(),
            ],
            Kind::Pin(a) => {
                let mut v = vec![
                    facing(a.facing),
                    spec(
                        "type",
                        std("pinTypeAttr"),
                        AttrKind::Choice(vec![
                            ("input".into(), std("pinInputOption")),
                            ("output".into(), std("pinOutputOption")),
                        ]),
                        (if a.output { "output" } else { "input" }).to_string(),
                        std(if a.output {
                            "pinOutputOption"
                        } else {
                            "pinInputOption"
                        }),
                    ),
                    width(a.width),
                ];
                if !a.output {
                    v.push(spec(
                        "behavior",
                        std("pinBehaviorAttr"),
                        AttrKind::Choice(vec![
                            ("simple".into(), std("pinSimpleOption")),
                            ("tristate".into(), std("pinTristateOption")),
                            ("pulldown".into(), std("pinPullDownOption")),
                            ("pullup".into(), std("pinPullUpOption")),
                        ]),
                        pin_behavior_name(a).to_string(),
                        std(match pin_behavior_name(a) {
                            "tristate" => "pinTristateOption",
                            "pullup" => "pinPullUpOption",
                            "pulldown" => "pinPullDownOption",
                            _ => "pinSimpleOption",
                        }),
                    ));
                }
                v.push(text("label", "stdLabelAttr", &a.label));
                v.push(spec(
                    "labelloc",
                    std("stdLabelLocAttr"),
                    AttrKind::Fixed,
                    String::new(),
                    direction_display(Direction::West),
                ));
                v.push(font());
                v.push(spec(
                    "radix",
                    CIRC.get("radixAttr"),
                    AttrKind::Choice(
                        wiring::Radix::ALL
                            .iter()
                            .map(|r| (r.save_name().to_string(), CIRC.get(r.display_key())))
                            .collect(),
                    ),
                    a.radix.save_name().to_string(),
                    CIRC.get(a.radix.display_key()),
                ));
                v.push(spec(
                    "appearance",
                    std("stdAppearanceAttr"),
                    AttrKind::Choice(vec![
                        ("classic".into(), std("stdClassicAppearance")),
                        ("NewPins".into(), std("probeNewPin")),
                    ]),
                    (if a.new_appearance {
                        "NewPins"
                    } else {
                        "classic"
                    })
                    .to_string(),
                    std(if a.new_appearance {
                        "probeNewPin"
                    } else {
                        "stdClassicAppearance"
                    }),
                ));
                v
            }
        }
    }

    /// Applies an attribute edit, validating like the Java `Attribute.parse` implementations.
    /// Values are the stored strings (`AttrSpec::value` / choice values).
    pub fn set_attr(&mut self, name: &str, val: &str) -> Result<(), String> {
        let is_transistor = matches!(self.kind, Kind::Transistor(_));
        let int = |min: i32, max: i32| -> Result<i32, String> {
            let v: i64 = crate::java::parse_long(val)
                .map_err(|_| DATA.fmt("integerFormatError", &[&val]))?;
            if v < i64::from(min) {
                return Err(DATA.fmt("integerRangeAtLeastError", &[&min]));
            }
            if v > i64::from(max) {
                return Err(DATA.fmt("integerRangeAtMostError", &[&max]));
            }
            Ok(v as i32)
        };
        let dir = || Direction::parse(val).map_err(|e| e.to_string());
        let bad = || format!("unknown attribute {name}");
        match &mut self.kind {
            Kind::Gate(_, a) => match name {
                "facing" => a.facing = dir()?,
                "width" => {
                    a.set_width(BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?)
                }
                "size" => {
                    let v = int(0, i32::MAX)?;
                    if ![30, 50, 70].contains(&v) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.size = v;
                }
                "inputs" => a.inputs = int(2, gates::MAX_INPUTS)?,
                "out" => {
                    a.out = match val {
                        "01" => gates::OutputBehavior::Output01,
                        "0Z" => gates::OutputBehavior::Output0Z,
                        "Z1" => gates::OutputBehavior::OutputZ1,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "xor" if a.xor.is_some() => {
                    a.xor = Some(match val {
                        "1" => gates::XorBehavior::One,
                        "odd" => gates::XorBehavior::Odd,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    })
                }
                "label" => a.label = val.to_string(),
                n if n.starts_with("negate") => {
                    let i: i32 = n[6..].parse().map_err(|_| bad())?;
                    if i < 0 || i >= a.inputs {
                        return Err(bad());
                    }
                    a.set_negated(i, val == "true");
                }
                _ => return Err(bad()),
            },
            Kind::Not(a) => match name {
                "facing" => a.facing = dir()?,
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "size" => {
                    let v = int(0, i32::MAX)?;
                    if ![20, 30].contains(&v) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.size = v;
                }
                "out" => {
                    a.out = match val {
                        "01" => gates::OutputBehavior::Output01,
                        "0Z" => gates::OutputBehavior::Output0Z,
                        "Z1" => gates::OutputBehavior::OutputZ1,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "label" => a.label = val.to_string(),
                _ => return Err(bad()),
            },
            Kind::Ram(a) | Kind::Rom(a) => return a.set_attr(name, val),
            Kind::Buffer(a) => match name {
                "facing" => a.facing = dir()?,
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "out" => {
                    a.out = match val {
                        "01" => gates::OutputBehavior::Output01,
                        "0Z" => gates::OutputBehavior::Output0Z,
                        "Z1" => gates::OutputBehavior::OutputZ1,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "label" => a.label = val.to_string(),
                _ => return Err(bad()),
            },
            Kind::CtlBuffer(inv, a) => match name {
                "facing" => a.facing = dir()?,
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "size" if *inv => {
                    let v = int(0, i32::MAX)?;
                    if ![20, 30].contains(&v) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.size = v;
                }
                "control" => {
                    a.left_handed = match val {
                        "left" => true,
                        "right" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "label" => a.label = val.to_string(),
                _ => return Err(bad()),
            },
            Kind::Register(a) => match name {
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "trigger" => {
                    a.trigger =
                        Trigger::parse(val).ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "label" => a.label = val.to_string(),
                "labelloc" => {
                    a.label_loc = LabelLoc::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "showInTab" => {
                    a.show_in_tab = match val {
                        "true" => true,
                        "false" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "appearance" => a.classic = val == "classic",
                _ => return Err(bad()),
            },
            Kind::FlipFlop(k, a) => match name {
                "trigger" => {
                    let t = Trigger::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    if !k.allows_level_triggers() && matches!(t, Trigger::High | Trigger::Low) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.trigger = t;
                }
                "label" => a.label = val.to_string(),
                "appearance" => a.classic = val == "classic",
                _ => return Err(bad()),
            },
            Kind::Plexer(k, a) => {
                let boolean = || -> Result<bool, String> {
                    match val {
                        "true" => Ok(true),
                        "false" => Ok(false),
                        _ => Err(DATA.get("optionNotAmongChoicesError")),
                    }
                };
                match (name, *k) {
                    ("facing", _) => a.facing = dir()?,
                    ("size", PlexKind::Mux) => {
                        let v = int(0, i32::MAX)?;
                        if ![20, 40].contains(&v) {
                            return Err(DATA.get("optionNotAmongChoicesError"));
                        }
                        a.wide = v == 40;
                    }
                    ("selloc", _) => {
                        a.select_top_right = match val {
                            "bl" => false,
                            "tr" => true,
                            _ => return Err(DATA.get("optionNotAmongChoicesError")),
                        }
                    }
                    ("select", _) => {
                        a.select =
                            BitWidth::parse_attribute(val, 1, 8).map_err(|e| e.to_string())?
                    }
                    ("width", PlexKind::Mux | PlexKind::Demux) => {
                        a.width =
                            BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                    }
                    ("tristate", PlexKind::Demux | PlexKind::Decoder) => a.tristate = boolean()?,
                    ("disabled", _) => {
                        a.disabled_zero = match val {
                            "0" => true,
                            "Z" => false,
                            _ => return Err(DATA.get("optionNotAmongChoicesError")),
                        }
                    }
                    ("enable", _) => a.enable = boolean()?,
                    _ => return Err(bad()),
                }
            }
            Kind::Splitter(a) => match name {
                "facing" => a.facing = dir()?,
                "fanout" => a.set_fanout(int(1, 64)?),
                "incoming" => a.set_incoming(
                    BitWidth::parse_attribute(val, 1, 64)
                        .map_err(|e| e.to_string())?
                        .width(),
                ),
                "appear" => {
                    a.appear =
                        Appear::parse(val).ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "spacing" => a.spacing = int(1, 9)?,
                n if n.starts_with("bit") => {
                    let i: usize = n[3..].parse().map_err(|_| bad())?;
                    let v = if val == "none" {
                        0
                    } else {
                        1 + crate::java::parse_int(val).map_err(|e| e.to_string())?
                    };
                    a.set_bit(i, v);
                }
                _ => return Err(bad()),
            },
            Kind::Image(a) => match name {
                "image" => a.set_source(val),
                "width" | "height" => {
                    let v: i64 = crate::java::parse_long(val)
                        .map_err(|_| DATA.fmt("integerFormatError", &[&val]))?;
                    let v = v as i32;
                    if name == "width" {
                        a.set_width(v);
                    } else {
                        a.set_height(v);
                    }
                }
                "scale" => {
                    a.scale = image::ImageScale::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "license" => {
                    if !image::LICENSES.contains(&val) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.license = val.to_string();
                }
                "attribution" => a.attribution = val.to_string(),
                _ => return Err(bad()),
            },
            Kind::Text(a) => {
                match name {
                    "text" => a.text = val.to_string(),
                    "font" => a.font = val.to_string(),
                    "color" => a.color = io::color_from_string(val).ok_or_else(bad)?,
                    "halign" => {
                        a.halign = text::halign_parse(val)
                            .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                    }
                    "valign" => {
                        a.valign = text::valign_parse(val)
                            .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                    }
                    _ => return Err(bad()),
                }
                a.clear_bounds();
            }
            Kind::Opaque(_) => return Err(bad()),
            Kind::DotMatrix(a) => match name {
                "inputtype" => {
                    a.input = dotmatrix::MatrixInput::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "facing" if a.bar => a.facing = dir()?,
                "height" if a.bar => a.height = int(1, 8)?,
                "matrixcols" => {
                    a.cols = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "matrixrows" => {
                    a.rows = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "selloc" => {
                    a.select_top_right = match val {
                        "tr" => true,
                        "bl" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "color" => a.on_color = io::color_from_string(val).ok_or_else(bad)?,
                "offcolor" => a.off_color = io::color_from_string(val).ok_or_else(bad)?,
                "persist" => a.persist = int(0, i32::MAX)?,
                "dotshape" => {
                    a.shape = dotmatrix::DotShape::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = dir()?,
                "labelfont" => a.label_font = Some(val.to_string()),
                "labelcolor" => a.label_color = Some(val.to_string()),
                "labelvisible" => a.label_visible = val == "true",
                _ => return Err(bad()),
            },
            Kind::Joystick(a) => match name {
                "facing" => a.facing = dir()?,
                "bits" => {
                    a.bits = BitWidth::parse_attribute(val, 2, 5).map_err(|e| e.to_string())?
                }
                "color" => a.color = io::color_from_string(val).ok_or_else(bad)?,
                "bg" => a.background = io::color_from_string(val).ok_or_else(bad)?,
                _ => return Err(bad()),
            },
            Kind::Buzzer(a) => match name {
                "facing" => a.facing = dir()?,
                "selloc" => {
                    a.select_top_right = match val {
                        "tr" => true,
                        "bl" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "freq_measure" => {
                    a.dhz = match val {
                        "dHz" => true,
                        "Hz" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "vol_width" => {
                    a.vol_width =
                        BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "label" => a.label = val.to_string(),
                "labelfont" => a.label_font = Some(val.to_string()),
                "waveform" => {
                    a.waveform = dotmatrix::Waveform::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "channel" => {
                    a.channel = match val {
                        "3" => 3,
                        "1" => 1,
                        "2" => 2,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "smooth_level" => a.smooth_level = int(0, 10)?,
                "smooth_width" => a.smooth_width = int(1, 10)?,
                _ => return Err(bad()),
            },
            Kind::ShiftReg(a) => match name {
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "length" => a.length = int(1, 64)?,
                "parallel" => {
                    a.parallel = match val {
                        "true" => true,
                        "false" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "trigger" => {
                    let t = Trigger::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    if matches!(t, Trigger::High | Trigger::Low) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.trigger = t;
                }
                "label" => a.label = val.to_string(),
                "labelfont" => a.label_font = Some(val.to_string()),
                "appearance" => a.classic = val == "classic",
                _ => return Err(bad()),
            },
            Kind::Telnet(a) => match name {
                "telnetMode" => a.mode = val == "true",
                "port" => a.port = int(1, 65535)?,
                "buflen" => a.buflen = int(1, telnet::MAX_BUFFER)?,
                "trigger" => {
                    a.falling = match val {
                        "rising" => false,
                        "falling" => true,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = LabelLoc::parse(val).ok_or_else(bad)?,
                "labelfont" => a.label_font = Some(val.to_string()),
                _ => return Err(bad()),
            },
            Kind::Rtc(a) => match name {
                "facing" => a.facing = dir()?,
                "timeType" => {
                    a.seconds = match val {
                        "1" => false,
                        "2" => true,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "porsize" => {
                    a.narrow = match val {
                        "1" => false,
                        "2" => true,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                _ => return Err(bad()),
            },
            Kind::Por(a) => match name {
                "facing" => a.facing = dir()?,
                "porsize" => {
                    a.size = por::PorSize::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "porTransition" => {
                    a.high_to_low = match val {
                        "1" => true,
                        "2" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "PorHighDuration" => {
                    // `DurationAttribute.parse`
                    let bad_int = || STD.get("freqInvalidMessage");
                    let n = crate::java::parse_int(val).map_err(|_| bad_int())?;
                    if !(1..=10).contains(&n) {
                        return Err(bad_int());
                    }
                    a.duration = n;
                }
                _ => return Err(bad()),
            },
            Kind::Pla(a) => match name {
                "facing" => a.facing = dir()?,
                "in_width" => {
                    let w = BitWidth::parse_attribute(val, 1, 32).map_err(|e| e.to_string())?;
                    a.set_in_width(w);
                }
                "out_width" => {
                    let w = BitWidth::parse_attribute(val, 1, 32).map_err(|e| e.to_string())?;
                    a.set_out_width(w);
                }
                "table" => {
                    let (t, _errors) = pla::PlaTable::parse(val);
                    a.set_table(t);
                }
                "label" => a.label = val.to_string(),
                "labelloc" => {
                    a.label_loc = LabelLoc::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "labelfont" => a.label_font = Some(val.to_string()),
                _ => return Err(bad()),
            },
            Kind::Random(a) => match name {
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "seed" => a.seed = int(i32::MIN, i32::MAX)?,
                "trigger" => {
                    let t = Trigger::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    if matches!(t, Trigger::High | Trigger::Low) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.trigger = t;
                }
                "label" => a.label = val.to_string(),
                "labelfont" => a.label_font = Some(val.to_string()),
                "appearance" => a.classic = val == "classic",
                _ => return Err(bad()),
            },
            Kind::Probe(a) => match name {
                "facing" => a.facing = dir()?,
                "radix" => {
                    a.radix = wiring::Radix::ALL
                        .into_iter()
                        .find(|r| r.save_name() == val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = dir()?,
                "labelfont" => a.label_font = Some(val.to_string()),
                "appearance" => {
                    a.new_appearance = match val {
                        "classic" => false,
                        "NewPins" => true,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                _ => return Err(bad()),
            },
            Kind::Tty(a) => match name {
                "rows" => {
                    a.rows = int(1, 48)?;
                }
                "cols" => {
                    a.cols = int(1, 120)?;
                }
                "trigger" => {
                    let t = Trigger::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    if matches!(t, Trigger::High | Trigger::Low) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.trigger = t;
                }
                "color" => a.color = io::color_from_string(val).ok_or_else(bad)?,
                "bg" => a.background = io::color_from_string(val).ok_or_else(bad)?,
                _ => return Err(bad()),
            },
            Kind::Video(a) => {
                let choice = || DATA.get("optionNotAmongChoicesError");
                match name {
                    "cursor" => {
                        a.blink = match val {
                            video::BLINK_YES => true,
                            video::BLINK_NO => false,
                            _ => return Err(choice()),
                        }
                    }
                    "reset" => {
                        a.reset_sync = match val {
                            video::RESET_ASYNC => false,
                            video::RESET_SYNC => true,
                            _ => return Err(choice()),
                        }
                    }
                    "color" => a.color = video::ColorModel::parse(val).ok_or_else(choice)?,
                    "resolution" => {
                        a.set_resolution(video::resolution_parse(val).ok_or_else(choice)?)
                    }
                    "width" => a.set_width(int(2, 4096)?),
                    "height" => a.set_height(int(2, 4096)?),
                    "scale" => a.scale = int(1, 8)?,
                    "buffers" if a.buffered => {
                        a.buffers = int(video::MIN_BUFFERS, video::MAX_BUFFERS)?
                    }
                    _ => return Err(bad()),
                }
            }
            Kind::Keyboard(a) => match name {
                "buflen" => {
                    a.buflen = int(1, 256)?;
                }
                "trigger" => {
                    let t = Trigger::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    if matches!(t, Trigger::High | Trigger::Low) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.trigger = t;
                }
                _ => return Err(bad()),
            },
            Kind::Extender(a) => match name {
                "in_width" => {
                    a.in_width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "out_width" => {
                    a.out_width =
                        BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "type" => {
                    a.ty = misc::ExtType::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                _ => return Err(bad()),
            },
            Kind::BitSelector(a) => match name {
                "facing" => a.facing = dir()?,
                "selloc" => {
                    a.select_top_right = match val {
                        "tr" => true,
                        "bl" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "group" => {
                    a.group = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                _ => return Err(bad()),
            },
            Kind::Priority(a) => match name {
                "facing" => a.facing = dir()?,
                "select" => {
                    a.select = BitWidth::parse_attribute(val, 1, 5).map_err(|e| e.to_string())?
                }
                "disabled" => {
                    a.disabled_zero = match val {
                        "0" => true,
                        "Z" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                _ => return Err(bad()),
            },
            Kind::Counter(a) => match name {
                "width" => {
                    a.set_width(BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?)
                }
                "max" => {
                    let t = val.trim();
                    let v = match t.strip_prefix("0x") {
                        Some(h) => u64::from_str_radix(h, 16).map_err(|_| bad())?,
                        None => t.parse::<u64>().map_err(|_| bad())?,
                    };
                    a.set_max(v);
                }
                "ongoal" => {
                    a.on_goal = counter::OnGoal::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "trigger" => {
                    let t = Trigger::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    if matches!(t, Trigger::High | Trigger::Low) {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.trigger = t;
                }
                "label" => a.label = val.to_string(),
                "labelfont" => a.label_font = Some(val.to_string()),
                "labelloc" => {
                    a.label_loc = LabelLoc::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "showInTab" => a.show_in_tab = val == "true",
                "appearance" => a.classic = val == "classic",
                _ => return Err(bad()),
            },
            Kind::Fp(k, a) => set_fp_attr(*k, a, name, val)?,
            Kind::Arith(k, a) => match name {
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "mode" if k.has_mode() => {
                    let m = arith::Mode::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    if m == arith::Mode::SignedUnsigned && *k != ArithKind::Multiplier {
                        return Err(DATA.get("optionNotAmongChoicesError"));
                    }
                    a.mode = m;
                }
                "shift" if *k == ArithKind::Shifter => {
                    a.shift = arith::Shift::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                _ => return Err(bad()),
            },
            Kind::BitAdder(a) => match name {
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "inputs" => a.inputs = int(1, 64)?,
                _ => return Err(bad()),
            },
            Kind::BitFinder(a) => match name {
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "type" => {
                    a.ty = arith::FinderType::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                _ => return Err(bad()),
            },
            Kind::SevenSeg(a) | Kind::HexDigit(a) => match name {
                "color" => a.on_color = io::color_from_string(val).ok_or_else(bad)?,
                "offcolor" => a.off_color = io::color_from_string(val).ok_or_else(bad)?,
                "bg" => a.background = io::color_from_string(val).ok_or_else(bad)?,
                "active" => a.active_high = val == "true",
                "decimalPoint" => a.dp = val == "true",
                "inputmode" => a.bus_input = val == "bus",
                "busside" => a.bus_side = dir()?,
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = LabelLoc::parse(val).ok_or_else(bad)?,
                "labelfont" => a.label_font = Some(val.to_string()),
                "labelvisible" => a.label_visible = val == "true",
                _ => return Err(bad()),
            },
            Kind::Led(a) => match name {
                "facing" => a.facing = dir()?,
                "color" => a.on_color = io::color_from_string(val).ok_or_else(bad)?,
                "offcolor" => a.off_color = io::color_from_string(val).ok_or_else(bad)?,
                "active" => a.active_high = val == "true",
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = LabelLoc::parse(val).ok_or_else(bad)?,
                "labelfont" => a.label_font = Some(val.to_string()),
                "labelcolor" => a.label_color = Some(val.to_string()),
                "labelvisible" => a.label_visible = val == "true",
                _ => return Err(bad()),
            },
            Kind::Button(a) => match name {
                "facing" => a.facing = dir()?,
                "color" => a.color = io::color_from_string(val).ok_or_else(bad)?,
                "press" => a.passive = val == "passive",
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = LabelLoc::parse(val).ok_or_else(bad)?,
                "labelfont" => a.label_font = Some(val.to_string()),
                "labelcolor" => a.label_color = Some(val.to_string()),
                "labelvisible" => a.label_visible = val == "true",
                _ => return Err(bad()),
            },
            Kind::Dip(a) => match name {
                "facing" => a.facing = dir()?,
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = LabelLoc::parse(val).ok_or_else(bad)?,
                "labelfont" => a.label_font = Some(val.to_string()),
                "labelcolor" => a.label_color = Some(val.to_string()),
                "labelvisible" => a.label_visible = val == "true",
                "number" => {
                    a.size = BitWidth::parse_attribute(val, 1, 32).map_err(|e| e.to_string())?
                }
                "resetbehavior" => {
                    a.reset = io::DipReset::parse(val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?
                }
                "positions" => {
                    let t = val.trim();
                    a.positions = match t.strip_prefix("0x") {
                        Some(h) => i64::from_str_radix(h, 16).map_err(|_| bad())? as i32,
                        None => t.parse::<i64>().map_err(|_| bad())? as i32,
                    }
                }
                _ => return Err(bad()),
            },
            Kind::Subcircuit(a) => match name {
                "facing" => a.facing = dir()?,
                "label" => a.label = val.to_string(),
                "labelloc" => a.label_loc = dir()?,
                "labelfont" => a.label_font = Some(val.to_string()),
                "labelvisible" => a.label_visible = val == "true",
                _ => return Err(bad()),
            },
            Kind::Tunnel(a) => match name {
                "facing" => a.facing = dir()?,
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                "label" => a.label = val.to_string(),
                "labelfont" => a.label_font = Some(val.to_string()),
                _ => return Err(bad()),
            },
            Kind::Transistor(a) | Kind::TransGate(a) => match name {
                "type" if is_transistor => {
                    a.n_type = match val {
                        "p" => false,
                        "n" => true,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "facing" => a.facing = dir()?,
                "selloc" => {
                    a.select_top_right = match val {
                        "tr" => true,
                        "bl" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                _ => return Err(bad()),
            },
            Kind::Pull(a) => match name {
                "facing" => a.facing = dir()?,
                "pull" => {
                    a.pull = match val {
                        "0" => Value::FALSE,
                        "1" => Value::TRUE,
                        "X" => Value::ERROR,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                _ => return Err(bad()),
            },
            Kind::NoConnect(w) => match name {
                "width" => *w = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?,
                _ => return Err(bad()),
            },
            Kind::Power(a) | Kind::Ground(a) => match name {
                "facing" => a.facing = dir()?,
                "width" => {
                    a.width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
                }
                _ => return Err(bad()),
            },
            Kind::Constant(a) => match name {
                "facing" => a.facing = dir()?,
                "width" => {
                    a.set_width(BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?)
                }
                "value" => {
                    // `Attributes.forHexLong`: "0x" prefix hex or plain decimal.
                    let v = if let Some(h) =
                        val.strip_prefix("0x").or_else(|| val.strip_prefix("0X"))
                    {
                        i64::from_str_radix(h, 16)
                            .or_else(|_| u64::from_str_radix(h, 16).map(|u| u as i64))
                    } else {
                        val.parse::<i64>()
                    }
                    .map_err(|_| DATA.fmt("integerFormatError", &[&val]))?;
                    a.set_value(v);
                }
                _ => return Err(bad()),
            },
            Kind::Clock(a) => match name {
                "facing" => a.facing = dir()?,
                "highDuration" => a.high = int(1, i32::MAX)?,
                "lowDuration" => a.low = int(1, i32::MAX)?,
                "phaseOffset" => a.phase = int(0, i32::MAX)?,
                "label" => a.label = val.to_string(),
                _ => return Err(bad()),
            },
            Kind::Pin(a) => match name {
                "facing" => a.facing = dir()?,
                "type" => {
                    a.output = match val {
                        "output" => true,
                        "input" => false,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "width" => {
                    let w = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?;
                    if a.width != w {
                        a.width = w;
                        // PinAttributes.setValue
                        if w.width() > 8 && a.new_appearance {
                            a.radix = wiring::Radix::R16;
                        }
                    }
                }
                "radix" => {
                    let r = wiring::Radix::ALL
                        .into_iter()
                        .find(|r| r.save_name() == val)
                        .ok_or_else(|| DATA.get("optionNotAmongChoicesError"))?;
                    a.radix = if a.width.width() == 1 {
                        wiring::Radix::R2
                    } else {
                        r
                    };
                }
                "appearance" => {
                    a.new_appearance = match val {
                        "classic" => false,
                        "NewPins" => true,
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    }
                }
                "behavior" if !a.output => {
                    let (t, p) = match val {
                        "simple" => (false, None),
                        "tristate" => (true, None),
                        "pulldown" => (false, Some(false)),
                        "pullup" => (false, Some(true)),
                        _ => return Err(DATA.get("optionNotAmongChoicesError")),
                    };
                    a.tristate = t;
                    a.pull = p;
                }
                "initial" if !a.output && !a.tristate => {
                    let t = val.trim();
                    a.initial = match t.strip_prefix("0x") {
                        Some(h) => u64::from_str_radix(h, 16).map_err(|_| bad())?,
                        None => t.parse::<u64>().map_err(|_| bad())?,
                    };
                }
                "label" => a.label = val.to_string(),
                _ => return Err(bad()),
            },
        }
        Ok(())
    }
}

/// How an attribute is edited in the attribute table.
#[derive(Clone, Debug, PartialEq)]
pub enum AttrKind {
    /// Dropdown of (stored value, display text).
    Choice(Vec<(String, String)>),
    Int {
        min: i32,
        max: i32,
    },
    Text,
    /// `ImageSourceAttribute`: edited with a file chooser.
    ImageSource,
    /// `Pla.TruthTableAttribute`: the program text, edited in a dialog.
    PlaTable,
    /// Shown but not editable here yet.
    Fixed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttrSpec {
    pub name: String,
    pub label: String,
    pub kind: AttrKind,
    /// Stored value (what `set_attr` accepts).
    pub value: String,
    pub display: String,
}

fn gate_display_key(k: GateKind) -> &'static str {
    match k {
        GateKind::And => "andGateComponent",
        GateKind::Or => "orGateComponent",
        GateKind::Nand => "nandGateComponent",
        GateKind::Nor => "norGateComponent",
        GateKind::Xor => "xorGateComponent",
        GateKind::Xnor => "xnorGateComponent",
        GateKind::OddParity => "oddParityComponent",
        GateKind::EvenParity => "evenParityComponent",
    }
}

/// `AttributeSet.setValue` of the floating-point components, from the stored text.
pub fn set_fp_attr(k: FpKind, a: &mut FpAttributes, name: &str, val: &str) -> Result<(), String> {
    let choice = || DATA.get("optionNotAmongChoicesError");
    let fp = || match val {
        "8" => Ok(BitWidth::create(8)),
        "16" => Ok(BitWidth::create(16)),
        "32" => Ok(BitWidth::create(32)),
        "64" => Ok(BitWidth::create(64)),
        _ => Err(choice()),
    };
    match (name, k.mode_attr()) {
        ("fpwidth", _) if k.has_fp_width() => a.fp_width = fp()?,
        ("fpwidthin", _) if !k.has_fp_width() => a.width_in = fp()?,
        ("fpwidthout", _) if !k.has_fp_width() => a.width_out = fp()?,
        ("width", _) if k.has_int_width() => {
            a.int_width = BitWidth::parse_attribute(val, 1, 64).map_err(|e| e.to_string())?
        }
        ("value", _) if k == FpKind::Constant => {
            // `Double.valueOf`
            a.value = crate::java::trim(val)
                .parse()
                .map_err(|_| format!("For input string: \"{val}\""))?
        }
        (n, Some((attr, _, choices))) if n == attr => {
            a.mode = choices.iter().position(|c| c.0 == val).ok_or_else(choice)?
        }
        // the other attributes of the loader's list do not apply to this component
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::std::gates::GateAttributes;

    fn loc(x: i32, y: i32) -> Location {
        Location::create(x, y, false)
    }

    /// Two input pins -> gate -> output pin, wired up; returns (circuit, pin ids, out id).
    fn rig(kind: GateKind) -> (Circuit, u32, u32, u32) {
        let mut c = Circuit::new("t");
        let a = c.add_component(loc(100, 100), Kind::Pin(PinAttributes::new(false)));
        let b = c.add_component(loc(100, 140), Kind::Pin(PinAttributes::new(false)));
        c.add_component(
            loc(220, 120),
            Kind::Gate(kind, GateAttributes::new(kind.is_xor())),
        );
        let out = c.add_component(loc(300, 120), Kind::Pin(PinAttributes::new(true)));
        // gate (size 50, 2 inputs, facing east): inputs at (170,100) and (170,140)
        c.add_wire(loc(100, 100), loc(170, 100));
        c.add_wire(loc(100, 140), loc(170, 140));
        c.add_wire(loc(220, 120), loc(300, 120));
        (c, a, b, out)
    }

    fn out_value(c: &Circuit, a: u32, b: u32, va: Value, vb: Value, out: u32) -> Value {
        let mut sim = Simulation::new();
        sim.propagate(c);
        sim.poke_pin(c, a, va);
        sim.poke_pin(c, b, vb);
        sim.propagate(c);
        sim.pin_state(out).unwrap().found
    }

    #[test]
    fn truth_tables() {
        for (kind, table) in [
            (GateKind::And, [0, 0, 0, 1]),
            (GateKind::Or, [0, 1, 1, 1]),
            (GateKind::Nand, [1, 1, 1, 0]),
            (GateKind::Nor, [1, 0, 0, 0]),
            (GateKind::Xor, [0, 1, 1, 0]),
            (GateKind::Xnor, [1, 0, 0, 1]),
        ] {
            let (c, a, b, out) = rig(kind);
            for (i, expect) in table.iter().enumerate() {
                let (va, vb) = (i & 1 == 1, i & 2 == 2);
                let v = |x| if x { Value::TRUE } else { Value::FALSE };
                let got = out_value(&c, a, b, v(va), v(vb), out);
                assert_eq!(got, v(*expect == 1), "{kind:?} {va} {vb}");
            }
        }
    }

    #[test]
    fn floating_gate_inputs_are_error() {
        let mut c = Circuit::new("t");
        c.add_component(
            loc(220, 120),
            Kind::Gate(GateKind::And, GateAttributes::new(false)),
        );
        let mut sim = Simulation::new();
        sim.propagate(&c);
        assert_eq!(sim.value_at(loc(220, 120)), Value::ERROR);
    }

    #[test]
    fn set_attr_validates_and_applies() {
        let mut c = Circuit::new("t");
        let id = c.add_component(
            loc(100, 100),
            Kind::Gate(GateKind::And, GateAttributes::new(false)),
        );
        c.set_attr(id, "inputs", "4").unwrap();
        assert_eq!(c.component(id).unwrap().ports().len(), 5);
        assert!(c
            .set_attr(id, "inputs", "1")
            .unwrap_err()
            .contains("at least 2"));
        assert!(c
            .set_attr(id, "inputs", "x")
            .unwrap_err()
            .contains("Expected integer"));
        c.set_attr(id, "facing", "north").unwrap();
        c.set_attr(id, "negate1", "true").unwrap();
        let specs = c.component(id).unwrap().attr_specs();
        assert_eq!(
            specs.iter().find(|s| s.name == "negate1").unwrap().display,
            "Yes"
        );
        assert!(c.set_attr(id, "size", "40").is_err());
        let pin = c.add_component(loc(10, 10), Kind::Pin(PinAttributes::new(false)));
        c.set_attr(pin, "type", "output").unwrap();
        assert_eq!(
            c.component(pin).unwrap().port_offsets(),
            vec![PortType::Input]
        );
    }

    #[test]
    fn t_junction_splits_wire() {
        let mut c = Circuit::new("t");
        c.add_wire(loc(0, 0), loc(100, 0));
        c.add_wire(loc(50, 0), loc(50, 40));
        assert_eq!(c.wires.len(), 3);
    }

    #[test]
    fn attr_rows_match_java_order() {
        let mut c = Circuit::new("t");
        let id = c.add_component(
            loc(10, 10),
            Kind::Gate(GateKind::Xor, GateAttributes::new(true)),
        );
        let rows = c.component(id).unwrap().attr_rows();
        let names: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(
            &names[..8],
            [
                "Facing",
                "Data Bits",
                "Gate Size",
                "Number Of Inputs",
                "Output Value",
                "Label",
                "Label Font",
                "Multiple-Input Behavior"
            ]
            .as_slice()
        );
        assert_eq!(names[8], "Negate 1");
        assert_eq!(c.component(id).unwrap().attr_title(), "XOR Gate (10,10)");
    }
}
