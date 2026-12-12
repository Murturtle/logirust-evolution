//! Static description of the built-in libraries (names, order, display-name keys).
//! Ports the tool lists of `std.wiring.WiringLibrary`, `std.gates.GatesLibrary`, ...
//! Real tool objects replace these descriptors as the model is ported.

use crate::i18n::Strings;

/// `std/std.properties`
pub const STD: Strings = Strings::new("std/std");
/// `tools/tools.properties`
pub const TOOLS: Strings = Strings::new("tools/tools");

#[derive(Clone, Copy, Debug)]
pub struct ToolInfo {
    /// Internal name (what `.circ` files use for `<tool name=..>`).
    pub name: &'static str,
    /// i18n key in `std/std` (or `tools/tools` for base tools) for the display name.
    pub display_key: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct LibraryInfo {
    /// `_ID` used by `<lib desc="#Id">`.
    pub id: &'static str,
    pub display_key: &'static str,
    pub tools: &'static [ToolInfo],
}

const fn t(name: &'static str, display_key: &'static str) -> ToolInfo {
    ToolInfo { name, display_key }
}

pub static WIRING: LibraryInfo = LibraryInfo {
    id: "Wiring",
    display_key: "wiringLibrary",
    tools: &[
        t("Splitter", "splitterComponent"),
        t("Pin", "pinComponent"),
        t("Probe", "probeComponent"),
        t("Tunnel", "tunnelComponent"),
        t("Pull Resistor", "pullComponent"),
        t("Clock", "clockComponent"),
        t("POR", "PowerOnResetComponent"),
        t("Constant", "constantComponent"),
        t("Power", "powerComponent"),
        t("Ground", "groundComponent"),
        t("NoConnect", "noConnectionComponent"),
        t("Transistor", "transistorComponent"),
        t("Transmission Gate", "transmissionGateComponent"),
        t("Bit Extender", "extenderComponent"),
    ],
};

pub static GATES: LibraryInfo = LibraryInfo {
    id: "Gates",
    display_key: "gatesLibrary",
    tools: &[
        t("NOT Gate", "notGateComponent"),
        t("Buffer", "bufferComponent"),
        t("AND Gate", "andGateComponent"),
        t("OR Gate", "orGateComponent"),
        t("NAND Gate", "nandGateComponent"),
        t("NOR Gate", "norGateComponent"),
        t("XOR Gate", "xorGateComponent"),
        t("XNOR Gate", "xnorGateComponent"),
        t("Odd Parity", "oddParityComponent"),
        t("Even Parity", "evenParityComponent"),
        t("Controlled Buffer", "controlledBufferComponent"),
        t("Controlled Inverter", "controlledInverterComponent"),
        t("PLA", "PLA"),
    ],
};

pub static MEMORY: LibraryInfo = LibraryInfo {
    id: "Memory",
    display_key: "memoryLibrary",
    tools: &[
        t("D Flip-Flop", "dFlipFlopComponent"),
        t("T Flip-Flop", "tFlipFlopComponent"),
        t("J-K Flip-Flop", "jkFlipFlopComponent"),
        t("S-R Flip-Flop", "srFlipFlopComponent"),
        t("Register", "registerComponent"),
        t("Counter", "counterComponent"),
        t("Shift Register", "shiftRegisterComponent"),
        t("Random", "randomComponent"),
        t("RAM", "ramComponent"),
        t("ROM", "romComponent"),
    ],
};

pub static ARITHMETIC: LibraryInfo = LibraryInfo {
    id: "Arithmetic",
    display_key: "arithmeticLibrary",
    tools: &[
        t("Adder", "adderComponent"),
        t("Subtractor", "subtractorComponent"),
        t("Multiplier", "multiplierComponent"),
        t("Divider", "dividerComponent"),
        t("Negator", "negatorComponent"),
        t("Exponentiator", "exponentiatorComponent"),
        t("SquareRoot", "squareRootComponent"),
        t("Absolute", "absoluteComponent"),
        t("Comparator", "comparatorComponent"),
        t("MinMax", "minMaxComponent"),
        t("Shifter", "shifterComponent"),
        t("BitAdder", "bitAdderComponent"),
        t("BitFinder", "bitFinderComponent"),
    ],
};

pub static FP_ARITHMETIC: LibraryInfo = LibraryInfo {
    id: "FPArithmetic",
    display_key: "fpArithmeticLibrary",
    tools: &[
        t("FPConstant", "fpConstantComponent"),
        t("FPAdder", "fpAdderComponent"),
        t("FPSubtractor", "fpSubtractorComponent"),
        t("FPMultiplier", "fpMultiplierComponent"),
        t("FPDivider", "fpDividerComponent"),
        t("FPNegator", "fpNegatorComponent"),
        t("FPExponentiator", "fpExponentiatorComponent"),
        t("FPLogarithm", "fpLogarithmComponent"),
        t("FPSquareRoot", "fpSquareRootComponent"),
        t("FPAbsolute", "fpAbsoluteComponent"),
        t("FPComparator", "fpComparatorComponent"),
        t("FPMinMax", "fpMinMaxComponent"),
        t("FPRound", "fpRoundComponent"),
        t("FPTrigonometry", "fpTrigonometryComponent"),
        t("FPClassificator", "fpClassificatorComponent"),
        t("FPToFP", "fpToFpComponent"),
        t("FPToInt", "fpToIntComponent"),
        t("IntToFP", "intToFPComponent"),
    ],
};

pub static IO: LibraryInfo = LibraryInfo {
    id: "I/O",
    display_key: "ioLibrary",
    tools: &[
        t("Button", "buttonComponent"),
        t("DipSwitch", "dipswitchComponent"),
        t("Joystick", "joystickComponent"),
        t("Keyboard", "keyboardComponent"),
        t("LED", "ledComponent"),
        t("LedBar", "ioLedBarComponent"),
        t("7-Segment Display", "sevenSegmentComponent"),
        t("Hex Digit Display", "hexDigitComponent"),
        t("DotMatrix", "dotMatrixComponent"),
        t("TTY", "ttyComponent"),
        t("Telnet", "telnetComponent"),
        t("RealTimeClock", "realTimeClockComponent"),
        // `IoLibrary.getTools` appends `Video.factory` after the descriptions
        t("RGB Video", "rgbVideoComponent"),
        // PORT EXTENSION (not in Logisim Evolution): no Java string, the key is the name
        t("Buffered RGB Video", "Buffered RGB Video"),
    ],
};

pub static IO_EXTRA: LibraryInfo = LibraryInfo {
    id: "Input/Output-Extra",
    display_key: "input.output.extra",
    tools: &[t("Buzzer", "buzzerComponent")],
};

pub static PLEXERS: LibraryInfo = LibraryInfo {
    id: "Plexers",
    display_key: "plexerLibrary",
    tools: &[
        t("Multiplexer", "multiplexerComponent"),
        t("Demultiplexer", "demultiplexerComponent"),
        t("Decoder", "decoderComponent"),
        t("Priority Encoder", "priorityEncoderComponent"),
        t("BitSelector", "bitSelectorComponent"),
    ],
};

/// Libraries shown by default in a new project, in `default.templ` order (only those ported).
pub static DEFAULT_LIBRARIES: &[&LibraryInfo] = &[
    &WIRING,
    &GATES,
    &PLEXERS,
    &ARITHMETIC,
    &FP_ARITHMETIC,
    &MEMORY,
    &IO,
    &IO_EXTRA,
];

const CIRCUIT: Strings = Strings::new("circuit/circuit");

/// `circuit/circuit` strings (subcircuit menu items).
pub fn circuit_strings() -> Strings {
    CIRCUIT
}

impl ToolInfo {
    /// Display name: looked up in `std/std`, then `circuit/circuit`, then `tools/tools`.
    pub fn display_name(&self) -> String {
        for s in [STD, CIRCUIT, TOOLS] {
            let v = s.get(self.display_key);
            if v != self.display_key {
                return v;
            }
        }
        self.display_key.to_string()
    }
}

impl LibraryInfo {
    pub fn display_name(&self) -> String {
        STD.get(self.display_key)
    }
}
