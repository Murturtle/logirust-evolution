//! Component tool tips on the canvas: port of `gui.main.Canvas.getToolTipText` (the model part),
//! `tools.ToolTipMaker` and its implementations:
//!
//! * `instance.InstanceComponent.getToolTip` / `getFeature(ToolTipMaker.class)`: the first end
//!   (in port order) within Manhattan distance < 10 gives that `Port`'s tool tip (which may be
//!   null), otherwise the factory's default tool tip. The feature exists only when some port has
//!   a tool tip or the factory has a default one (`hasToolTips || defaultTip != null`).
//! * `circuit.Splitter.getToolTip` and `std.io.Video.getToolTip` (`ManagedComponent`s: the last
//!   end within distance < 10; the feature always exists).
//! * Every `Port.setToolTip` / `InstanceFactory.setDefaultToolTip` of the ported factories
//!   ([`port_tool_tips`], [`default_tool_tip`]), in the same port order as `Component::ports`.
//!
//! Strings come from the original `.properties` tables (`std`, `circuit`).

use crate::circuit::{Circuit, Component, Kind};
use crate::data::Location;
use crate::library::STD;
use crate::std::arith::{ArithKind, FinderType};
use crate::std::fparith::FpKind;
use crate::std::plexers::PlexKind;
use crate::std::{shiftreg, video};

const CIRCUIT: crate::i18n::Strings = crate::i18n::Strings::new("circuit/circuit");

/// `Canvas.snapXToGrid` / `snapYToGrid`.
pub fn snap_to_grid(v: i32) -> i32 {
    if v < 0 {
        -((-v + 5) / 10) * 10
    } else {
        ((v + 5) / 10) * 10
    }
}

fn s(key: &str) -> Option<String> {
    Some(STD.get(key))
}

/// `S.getter(key, arg)` with one `%s` argument.
fn s1(key: &str, arg: &str) -> Option<String> {
    Some(STD.fmt(key, &[&arg]))
}

/// `Port.getToolTip()` of every port of an `InstanceComponent`, in `getPorts()` order (the order
/// of [`Component::ports`]). Empty for components that are not `InstanceComponent`s or have no
/// ports.
pub fn port_tool_tips(comp: &Component) -> Vec<Option<String>> {
    let n = comp.port_offsets().len();
    let mut v: Vec<Option<String>> = vec![None; n];
    let mut set = |i: usize, t: Option<String>| {
        if i < v.len() {
            v[i] = t;
        }
    };
    match &comp.kind {
        // `Pin.configurePorts`
        Kind::Pin(a) => set(
            0,
            if a.output {
                s("pinOutputToolTip")
            } else {
                s("pinInputToolTip")
            },
        ),
        // `SubcircuitFactory.computePorts`: the pin label when it is not empty
        Kind::Subcircuit(a) => {
            for (i, t) in a.info.tips.iter().enumerate() {
                set(i, t.clone());
            }
        }
        Kind::Arith(k, _) => {
            let keys: &[&str] = match k {
                // IN0, IN1, OUT, C_IN, C_OUT
                ArithKind::Adder => &[
                    "adderInputTip",
                    "adderInputTip",
                    "adderOutputTip",
                    "adderCarryInTip",
                    "adderCarryOutTip",
                ],
                ArithKind::Subtractor => &[
                    "subtractorMinuendTip",
                    "subtractorSubtrahendTip",
                    "subtractorOutputTip",
                    "subtractorBorrowInTip",
                    "subtractorBorrowOutTip",
                ],
                ArithKind::Multiplier => &[
                    "multiplierInputTip",
                    "multiplierInputTip",
                    "multiplierOutputTip",
                    "multiplierCarryInTip",
                    "multiplierCarryOutTip",
                ],
                // IN0, IN1, OUT, UPPER, REM
                ArithKind::Divider => &[
                    "dividerDividendLowerTip",
                    "dividerDivisorTip",
                    "dividerOutputTip",
                    "dividerDividendUpperTip",
                    "dividerRemainderTip",
                ],
                ArithKind::Negator => &["negatorInputTip", "negatorOutputTip"],
                // IN0, IN1, GT, EQ, LT
                ArithKind::Comparator => &[
                    "comparatorInputATip",
                    "comparatorInputBTip",
                    "comparatorGreaterTip",
                    "comparatorEqualTip",
                    "comparatorLessTip",
                ],
                ArithKind::Shifter => {
                    &["shifterInputTip", "shifterDistanceTip", "shifterOutputTip"]
                }
                // IN, OUT, OVERFLOW
                ArithKind::Absolute => &[
                    "absoluteInputTip",
                    "absoluteOutputTip",
                    "absoluteOverflowTip",
                ],
                // IN0, IN1, MIN, MAX
                ArithKind::MinMax => &[
                    "minMaxInputTip",
                    "minMaxInputTip",
                    "minMaxMinimumTip",
                    "minMaxMaximumTip",
                ],
                // IN, OUT, UPPER, REM
                ArithKind::SquareRoot => &[
                    "squareRootRadicandLowerTip",
                    "squareRootOutputTip",
                    "squareRootRadicandUpperTip",
                    "squareRootRemainderTip",
                ],
                // BASE, EXP, LOW_OUT, UPP_OUT
                ArithKind::Exponentiator => &[
                    "exponentiatorBaseTip",
                    "exponentiatorExponentTip",
                    "exponentiatorLowerOutputTip",
                    "exponentiatorUpperOutputTip",
                ],
            };
            for (i, k) in keys.iter().enumerate() {
                set(i, s(k));
            }
        }
        // `BitAdder.configurePorts`
        Kind::BitAdder(_) => {
            set(0, s("bitAdderOutputManyTip"));
            for i in 1..n {
                set(i, s("bitAdderInputTip"));
            }
        }
        // `BitFinder.configurePorts`: PRESENT, INDEX, INPUT
        Kind::BitFinder(a) => {
            let (bit, high) = match a.ty {
                FinderType::HighZero => ("0", true),
                FinderType::LowZero => ("0", false),
                FinderType::HighOne => ("1", true),
                FinderType::LowOne => ("1", false),
            };
            set(0, s1("bitFinderPresentTip", bit));
            set(
                1,
                s1(
                    if high {
                        "bitFinderIndexHighTip"
                    } else {
                        "bitFinderIndexLowTip"
                    },
                    bit,
                ),
            );
            set(2, s("bitFinderInputTip"));
        }
        Kind::Fp(k, _) => {
            let keys: &[&str] = match k {
                FpKind::Constant => &["fpConstantOutputTip"],
                FpKind::Adder => &[
                    "adderInputTip",
                    "adderInputTip",
                    "fpAdderOutputTip",
                    "fpErrorTip",
                ],
                FpKind::Subtractor => &[
                    "subtractorMinuendTip",
                    "subtractorSubtrahendTip",
                    "subtractorOutputTip",
                    "fpErrorTip",
                ],
                // IN0, IN1, OUT, ERR, (IN2 in FMA mode)
                FpKind::Multiplier => &[
                    "multiplierInputTip",
                    "multiplierInputTip",
                    "fpMultiplierOutputTip",
                    "fpErrorTip",
                    "multiplierCarryInTip",
                ],
                // IN0, IN1, OUT1, OUT2, ERR
                FpKind::Divider => &[
                    "fpDividerDividendTip",
                    "dividerDivisorTip",
                    "dividerOutputTip",
                    "dividerRemainderTip",
                    "fpErrorTip",
                ],
                FpKind::Negator => &["negatorInputTip", "fpNegatorOutputTip", "fpErrorTip"],
                FpKind::Absolute => &["absoluteInputTip", "absoluteOutputTip", "fpErrorTip"],
                FpKind::SquareRoot => {
                    &["fpSquareRootInputTip", "squareRootOutputTip", "fpErrorTip"]
                }
                FpKind::Round => &["fpRoundInputTip", "fpRoundOutputTip", "fpErrorTip"],
                // EXPO, OUT, ERR, (BASE in ARB mode)
                FpKind::Exponentiator => &[
                    "exponentiatorExponentTip",
                    "fpExponentiatorOutputTip",
                    "fpErrorTip",
                    "exponentiatorBaseTip",
                ],
                // ALOG, OUT, ERR, (BASE in LOGXY mode)
                FpKind::Logarithm => &[
                    "logarithmAntiLogarithmTip",
                    "logarithmOutputTip",
                    "fpErrorTip",
                    "logarithmBaseTip",
                ],
                FpKind::Comparator => &[
                    "comparatorInputATip",
                    "comparatorInputBTip",
                    "comparatorGreaterTip",
                    "comparatorEqualTip",
                    "comparatorLessTip",
                    "fpErrorTip",
                ],
                // IN0, IN1, MIN, MAX, ERR
                FpKind::MinMax => &[
                    "minMaxInputTip",
                    "minMaxInputTip",
                    "minMaxMinimumTip",
                    "minMaxMaximumTip",
                    "fpErrorTip",
                ],
                // IN, SIN, TAN, COS, ERR
                FpKind::Trigonometry => &[
                    "fpTrigonometryInputTip",
                    "fpTrigonometrySinTip",
                    "fpTrigonometryTanTip",
                    "fpTrigonometryCosTip",
                    "fpErrorTip",
                ],
                // IN, NEGATIVE, ZERO, SUBNORMAL, NORMAL, INFINITE, QUIET_NAN
                FpKind::Classificator => &[
                    "fpClassificatorInputTip",
                    "fpClassificatorNegativeTip",
                    "fpClassificatorZeroTip",
                    "fpClassificatorSubnormalTip",
                    "fpClassificatorNormalTip",
                    "fpClassificatorInfiniteTip",
                    "fpClassificatorNaNTip",
                ],
                FpKind::ToFp => &["fpToFpInputTip", "fpToFpOutputTip", "fpErrorTip"],
                FpKind::ToInt => &["fpToIntInputTip", "fpToIntOutputTip", "fpErrorTip"],
                FpKind::IntToFp => &["intToFPInputTip", "intToFPOutputTip", "fpErrorTip"],
            };
            for (i, k) in keys.iter().enumerate() {
                set(i, s(k));
            }
        }
        // `Transistor.updatePorts`: OUTPUT, INPUT, GATE
        Kind::Transistor(a) => {
            if !a.n_type {
                set(2, s("transistorPGate"));
                set(1, s("transistorPSource"));
                set(0, s("transistorPDrain"));
            } else {
                set(2, s("transistorNGate"));
                set(1, s("transistorNSource"));
                set(0, s("transistorNDrain"));
            }
        }
        // `TransmissionGate.updatePorts`: OUTPUT, INPUT, GATE0, GATE1
        Kind::TransGate(_) => {
            set(1, s("transmissionGateSource"));
            set(0, s("transmissionGateDrain"));
            set(2, s("transmissionGatePGate"));
            set(3, s("transmissionGateNGate"));
        }
        // `Counter.configurePorts`: OUT, IN, CK, CLR, LD, UD, EN, CARRY
        Kind::Counter(_) => {
            for (i, k) in [
                "counterQTip",
                "counterDataTip",
                "counterClockTip",
                "counterResetTip",
                "counterLoadTip",
                "counterUpDownTip",
                "counterEnableTip",
                "counterCarryTip",
            ]
            .iter()
            .enumerate()
            {
                set(i, s(k));
            }
        }
        // `Joystick.configurePorts`
        Kind::Joystick(_) => {
            set(0, s("joystickCoordinateX"));
            set(1, s("joystickCoordinateY"));
        }
        // `Buzzer.updateports`: FREQ, ENABLE, VOL, PW
        Kind::Buzzer(_) => {
            set(0, s("buzzerFrequecy"));
            set(2, s("buzzerVolume"));
            set(1, s("enableSound"));
            set(3, s("buzzerDutyCycle"));
        }
        // `Tty`: CLR, CK, WE, IN
        Kind::Tty(_) => {
            set(0, s("ttyClearTip"));
            set(1, s("ttyClockTip"));
            set(2, s("ttyEnableTip"));
            set(3, s("ttyInputTip"));
        }
        // `Keyboard`: CLR, CK, RE, AVL, OUT
        Kind::Keyboard(_) => {
            set(0, s("keybClearTip"));
            set(1, s("keybClockTip"));
            set(2, s("keybEnableTip"));
            set(3, s("keybAvailTip"));
            set(4, s("keybOutputTip"));
        }
        // `Telnet`: IN, OUT, CLK, WR, RD, AVAIL
        Kind::Telnet(_) => {
            set(0, s("telnetInTip"));
            set(1, s("telnetOutTip"));
            set(2, s("telnetClkTip"));
            set(3, s("telnetWriteTip"));
            set(4, s("telnetReadTip"));
            set(5, s("telnetAvailableTip"));
        }
        // `RealTimeClock.configureNewInstance` / `instanceAttributeChanged`
        Kind::Rtc(a) => set(
            0,
            if !a.seconds {
                s("realTimeClockMilliseconds")
            } else {
                s("realTimeClockSeconds")
            },
        ),
        // `BitSelector.updatePorts`: output, data, select
        Kind::BitSelector(_) => {
            set(0, s("bitSelectorOutputTip"));
            set(1, s("bitSelectorDataTip"));
            set(2, s("bitSelectorSelectTip"));
        }
        // `PriorityEncoder.updatePorts`: n inputs, then OUT, EN_IN, EN_OUT, GS
        Kind::Priority(_) => {
            let ni = n.saturating_sub(4);
            for i in 0..ni {
                set(i, s1("priorityEncoderInTip", &i.to_string()));
            }
            set(ni, s("priorityEncoderOutTip"));
            set(ni + 1, s("priorityEncoderEnableInTip"));
            set(ni + 2, s("priorityEncoderEnableOutTip"));
            set(ni + 3, s("priorityEncoderGroupSignalTip"));
        }
        Kind::Plexer(k, a) => {
            let extra = |base: usize| base + usize::from(a.enable);
            match k {
                // `Multiplexer.updatePorts`: inputs, select, (enable), output
                PlexKind::Mux => {
                    let ni = n.saturating_sub(extra(2));
                    for i in 0..ni {
                        set(i, s1("multiplexerInTip", &i.to_string()));
                    }
                    set(ni, s("multiplexerSelectTip"));
                    if a.enable {
                        set(ni + 1, s("multiplexerEnableTip"));
                    }
                    set(n - 1, s("multiplexerOutTip"));
                }
                // `Demultiplexer.updatePorts`: outputs, select, (enable), input
                PlexKind::Demux => {
                    let no = n.saturating_sub(extra(2));
                    for i in 0..no {
                        set(i, s1("demultiplexerOutTip", &i.to_string()));
                    }
                    set(no, s("demultiplexerSelectTip"));
                    if a.enable {
                        set(no + 1, s("demultiplexerEnableTip"));
                    }
                    set(n - 1, s("demultiplexerInTip"));
                }
                // `Decoder.updatePorts`: outputs, select, (enable)
                PlexKind::Decoder => {
                    let no = n.saturating_sub(extra(1));
                    for i in 0..no {
                        set(i, s1("decoderOutTip", &i.to_string()));
                    }
                    set(no, s("decoderSelectTip"));
                    if a.enable {
                        set(no + 1, s("decoderEnableTip"));
                    }
                }
            }
        }
        // `Pla.updatePorts`
        Kind::Pla(_) => {
            set(0, s("input"));
            set(1, s("output"));
        }
        // `AbstractFlipFlop.configurePorts`: the data inputs have no tool tip
        Kind::FlipFlop(k, _) => {
            let ni = k.num_inputs();
            set(ni, s("flipFlopClockTip"));
            set(ni + 1, s("flipFlopQTip"));
            set(ni + 2, s("flipFlopNotQTip"));
            set(ni + 3, s("flipFlopResetTip"));
            set(ni + 4, s("flipFlopPresetTip"));
        }
        // `Register.configurePorts`: OUT, IN, CK, CLR, EN
        Kind::Register(_) => {
            set(0, s("registerQTip"));
            set(1, s("registerDTip"));
            set(2, s("registerClkTip"));
            set(3, s("registerClrTip"));
            set(4, s("registerEnableTip"));
        }
        // `Random.configurePorts`: OUT, CK, NXT, RST
        Kind::Random(_) => {
            set(0, s("randomQTip"));
            set(1, s("randomClockTip"));
            set(2, s("randomNextTip"));
            set(3, s("randomResetTip"));
        }
        // `ShiftRegister.configurePorts`: the parallel data ports have no tool tip
        Kind::ShiftReg(a) => {
            if a.parallel {
                set(shiftreg::LD, s("shiftRegLoadTip"));
            }
            set(shiftreg::OUT, s("shiftRegOutTip"));
            set(1, s("shiftRegShiftTip")); // SH
            set(0, s("shiftRegInTip")); // IN
            set(shiftreg::CK, s("shiftRegClockTip"));
            set(3, s("shiftRegClearTip")); // CLR
        }
        // `RamAppearance.configurePorts` (RAM and ROM)
        Kind::Ram(a) | Kind::Rom(a) => {
            let idx = |i: i32| i as usize;
            for i in 0..a.nr_addr_ports() {
                set(idx(a.addr_index(i)), s("memAddrTip"));
            }
            let nd = a.nr_data_in_ports();
            for i in 0..nd {
                let k = match i {
                    0 if nd == 1 => "ramInTip",
                    0 => "ramInTip0",
                    1 => "ramInTip1",
                    2 => "ramInTip2",
                    3 => "ramInTip3",
                    _ => continue,
                };
                set(idx(a.data_in_index(i)), s(k));
            }
            let nd = a.nr_data_out_ports();
            for i in 0..nd {
                let k = match i {
                    0 if nd == 1 => "memDataTip",
                    0 => "memDataTip0",
                    1 => "memDataTip1",
                    2 => "memDataTip2",
                    3 => "memDataTip3",
                    _ => continue,
                };
                set(idx(a.data_out_index(i)), s(k));
            }
            for i in 0..a.nr_oe_ports() {
                set(idx(a.oe_index(i)), s("ramOETip"));
            }
            for i in 0..a.nr_we_ports() {
                set(idx(a.we_index(i)), s("ramWETip"));
            }
            for i in 0..a.nr_clk_ports() {
                set(idx(a.clk_index(i)), s("ramClkTip"));
            }
            for i in 0..a.nr_le_ports() {
                let k = match i {
                    0 => "ramLETip0",
                    1 => "ramLETip1",
                    2 => "ramLETip2",
                    3 => "ramLETip3",
                    _ => continue,
                };
                set(idx(a.le_index(i)), s(k));
            }
            for i in 0..a.nr_be_ports() {
                let k = match i {
                    0 => "ramByteEnableTip0",
                    1 => "ramByteEnableTip1",
                    2 => "ramByteEnableTip2",
                    3 => "ramByteEnableTip3",
                    _ => continue,
                };
                set(idx(a.be_index(i)), s(k));
            }
            // `getClrPort`: only port index 0
            if a.nr_clr_ports() > 0 {
                set(idx(a.clr_index(0)), s("ramClrPin"));
            }
        }
        // `DipSwitch.configurePorts`: "DIP" + (i + 1) (no such keys: the key itself is shown)
        Kind::Dip(_) => {
            for i in 0..n {
                set(i, s(&format!("DIP{}", i + 1)));
            }
        }
        // `HexDigit.updatePorts`: HEX, DP
        Kind::HexDigit(_) => {
            set(0, s("hexDigitDataTip"));
            set(1, s("hexDigitDPTip"));
        }
        // `SevenSegment.updateSeparatePorts` / `updateBusPort`
        Kind::SevenSeg(a) => {
            if a.bus_input {
                set(0, s("SevenSegBusTip"));
            } else {
                for (i, k) in [
                    "Segment_A",
                    "Segment_B",
                    "Segment_C",
                    "Segment_D",
                    "Segment_E",
                    "Segment_F",
                    "Segment_G",
                    "DecimalPoint",
                ]
                .iter()
                .enumerate()
                {
                    set(i, s(k));
                }
            }
        }
        _ => {}
    }
    v
}

/// `InstanceFactory.getDefaultToolTip()` (only `SubcircuitFactory` sets one: its
/// `CircuitFeature`, whose `toString` is the circuit's name).
pub fn default_tool_tip(comp: &Component) -> Option<String> {
    match &comp.kind {
        Kind::Subcircuit(a) => Some(a.name.clone()),
        _ => None,
    }
}

/// `Splitter.getToolTip`: the last end within distance < 10; end 0 is the combined end, the
/// others list their bits (ranges written high-low, e.g. "3-0").
fn splitter_tool_tip(comp: &Component, x: i32, y: i32) -> Option<String> {
    let Kind::Splitter(attrs) = &comp.kind else {
        return None;
    };
    let ends = comp.ports();
    let end = (0..ends.len())
        .rev()
        .find(|&i| ends[i].loc.manhattan_distance_to_xy(x, y) < 10)
        .map_or(-1, |i| i as i32);
    if end == 0 {
        return Some(CIRCUIT.get("splitterCombinedTip"));
    }
    if end < 0 {
        return None;
    }
    // `appendBuf(buf, start, end)`
    fn append_buf(buf: &mut String, start: usize, end: usize) {
        if !buf.is_empty() {
            buf.push(',');
        }
        if start == end {
            buf.push_str(&start.to_string());
        } else {
            buf.push_str(&format!("{start}-{end}"));
        }
    }
    let mut bits = 0;
    let mut buffer = String::new();
    let bit_end = &attrs.bit_end;
    let mut in_string = false;
    let mut begin_string = 0;
    for (i, &be) in bit_end.iter().enumerate() {
        if be == end {
            bits += 1;
            if !in_string {
                in_string = true;
                begin_string = i;
            }
        } else if in_string {
            // QUIRK (kept): `appendBuf(buffer, i - 1, beginString)` writes ranges high-low.
            append_buf(&mut buffer, i - 1, begin_string);
            in_string = false;
        }
    }
    if in_string {
        append_buf(&mut buffer, bit_end.len() - 1, begin_string);
    }
    let base = match bits {
        0 => CIRCUIT.get("splitterSplit0Tip"),
        1 => CIRCUIT.get("splitterSplit1Tip"),
        _ => CIRCUIT.get("splitterSplitManyTip"),
    };
    Some(crate::i18n::java_format(&base, &[&buffer]))
}

/// `comp.getFeature(ToolTipMaker.class)` then `maker.getToolTip(e)`: `None` when the component
/// has no `ToolTipMaker`, `Some(tip)` (tip possibly null) when it has one.
pub fn component_tool_tip(comp: &Component, x: i32, y: i32) -> Option<Option<String>> {
    match &comp.kind {
        Kind::Splitter(_) => Some(splitter_tool_tip(comp, x, y)),
        Kind::Video(a) => Some(video::tool_tip(a, comp.loc, x, y)),
        // Components of libraries that are not ported have no tool tips here.
        Kind::Opaque(_) => None,
        _ => {
            let tips = port_tool_tips(comp);
            let default = default_tool_tip(comp);
            // `getFeature`: `hasToolTips || defaultTip != null`
            if !tips.iter().any(Option::is_some) && default.is_none() {
                return None;
            }
            // `InstanceComponent.getToolTip`: the first end within distance < 10
            for (i, p) in comp.ports().iter().enumerate() {
                if p.loc.manhattan_distance_to_xy(x, y) < 10 {
                    return Some(tips.get(i).cloned().flatten());
                }
            }
            Some(default)
        }
    }
}

impl Circuit {
    /// `Canvas.getToolTipText` after `snapToGrid` (the caller checks `COMPONENT_TIPS`):
    /// `getAllContaining(loc)` in component order, the first non-null tool tip.
    pub fn tool_tip(&self, loc: Location) -> Option<String> {
        for comp in self.components.iter().filter(|c| c.contains(loc)) {
            if let Some(Some(tip)) = component_tool_tip(comp, loc.x(), loc.y()) {
                return Some(tip);
            }
        }
        None
    }
}
