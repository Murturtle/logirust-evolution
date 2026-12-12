//! Project/editor state shared by the window, canvas, explorer and toolbar
//! (the role of `proj.Project` + the current `Tool` + `Selection`).

use logisim_core::circuit::{Circuit, Kind, PinAttributes};
use logisim_core::data::{Location, Value};
use logisim_core::sim::Simulation;
use logisim_core::std::gates::{GateAttributes, GateKind, NotAttributes};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

/// `AddTool` payload: which component to place and with which attributes.
#[derive(Clone, Debug)]
pub struct AddSpec {
    pub name: &'static str,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Tool {
    Poke,
    Edit,
    Wiring,
    Add(AddSpec),
}

impl Tool {
    pub fn is_same(&self, other: &Tool) -> bool {
        match (self, other) {
            (Tool::Add(a), Tool::Add(b)) => a.name == b.name && a.kind == b.kind,
            (Tool::Poke, Tool::Poke) | (Tool::Edit, Tool::Edit) | (Tool::Wiring, Tool::Wiring) => {
                true
            }
            _ => false,
        }
    }
}

/// Resolves a library tool (id, internal name) to a tool, if it is ported.
pub fn tool_for(name: &str) -> Option<Tool> {
    let add = |name: &'static str, kind: Kind| Some(Tool::Add(AddSpec { name, kind }));
    match name {
        "Poke Tool" => Some(Tool::Poke),
        "Edit Tool" => Some(Tool::Edit),
        "Wiring Tool" => Some(Tool::Wiring),
        "Pin" => add("Pin", Kind::Pin(PinAttributes::new(false))),
        "Power" => add(
            "Power",
            Kind::Power(logisim_core::std::wiring::SupplyAttributes::power()),
        ),
        "NoConnect" => add(
            "NoConnect",
            Kind::NoConnect(logisim_core::data::BitWidth::ONE),
        ),
        "Ground" => add(
            "Ground",
            Kind::Ground(logisim_core::std::wiring::SupplyAttributes::ground()),
        ),
        "Constant" => add(
            "Constant",
            Kind::Constant(logisim_core::std::wiring::ConstantAttributes::default()),
        ),
        "D Flip-Flop" | "T Flip-Flop" | "J-K Flip-Flop" | "S-R Flip-Flop" => {
            let k = logisim_core::std::memory::FfKind::ALL
                .into_iter()
                .find(|k| k.name() == name)?;
            add(
                k.name(),
                Kind::FlipFlop(k, logisim_core::std::memory::FlipFlopAttributes::default()),
            )
        }
        "Tunnel" => add(
            "Tunnel",
            Kind::Tunnel(logisim_core::std::wiring::TunnelAttributes::default()),
        ),
        "7-Segment Display" => add(
            "7-Segment Display",
            Kind::SevenSeg(logisim_core::std::io::SegmentAttributes::default()),
        ),
        "Hex Digit Display" => add(
            "Hex Digit Display",
            Kind::HexDigit(logisim_core::std::io::SegmentAttributes::default()),
        ),
        "LED" => add(
            "LED",
            Kind::Led(logisim_core::std::io::LedAttributes::default()),
        ),
        "Shift Register" => add(
            "Shift Register",
            Kind::ShiftReg(logisim_core::std::shiftreg::ShiftAttributes::default()),
        ),
        "Text Tool" => add(
            "Text",
            Kind::Text(logisim_core::std::text::TextAttributes::default()),
        ),
        "Image" => add(
            "Image",
            Kind::Image(logisim_core::std::image::ImageAttributes::default()),
        ),
        "POR" => add(
            "POR",
            Kind::Por(logisim_core::std::por::PorAttributes::default()),
        ),
        "PLA" => add(
            "PLA",
            Kind::Pla(logisim_core::std::pla::PlaAttributes::default()),
        ),
        "Random" => add(
            "Random",
            Kind::Random(logisim_core::std::random::RandomAttributes::default()),
        ),
        "DotMatrix" => add(
            "DotMatrix",
            Kind::DotMatrix(logisim_core::std::dotmatrix::DotMatrixAttributes::default()),
        ),
        "LedBar" => add(
            "LedBar",
            Kind::DotMatrix(logisim_core::std::dotmatrix::DotMatrixAttributes::led_bar()),
        ),
        _ if logisim_core::std::fparith::FpKind::ALL
            .iter()
            .any(|k| k.name() == name) =>
        {
            let k = logisim_core::std::fparith::FpKind::ALL
                .into_iter()
                .find(|k| k.name() == name)?;
            add(
                k.name(),
                Kind::Fp(k, logisim_core::std::fparith::FpAttributes::new(k)),
            )
        }
        "RGB Video" => add(
            "RGB Video",
            Kind::Video(logisim_core::std::video::VideoAttributes::new(false)),
        ),
        "Buffered RGB Video" => add(
            "Buffered RGB Video",
            Kind::Video(logisim_core::std::video::VideoAttributes::new(true)),
        ),
        "Telnet" => add(
            "Telnet",
            Kind::Telnet(logisim_core::std::telnet::TelnetAttributes::default()),
        ),
        "RealTimeClock" => add(
            "RealTimeClock",
            Kind::Rtc(logisim_core::std::rtc::RtcAttributes::default()),
        ),
        "Joystick" => add(
            "Joystick",
            Kind::Joystick(logisim_core::std::dotmatrix::JoystickAttributes::default()),
        ),
        "Buzzer" => add(
            "Buzzer",
            Kind::Buzzer(logisim_core::std::dotmatrix::BuzzerAttributes::default()),
        ),
        "Bit Extender" => add(
            "Bit Extender",
            Kind::Extender(logisim_core::std::misc::ExtenderAttributes::default()),
        ),
        "BitSelector" => add(
            "BitSelector",
            Kind::BitSelector(logisim_core::std::misc::BitSelAttributes::default()),
        ),
        "Priority Encoder" => add(
            "Priority Encoder",
            Kind::Priority(logisim_core::std::misc::PriorityAttributes::default()),
        ),
        "Probe" => add(
            "Probe",
            Kind::Probe(logisim_core::std::wiring::ProbeAttributes::default()),
        ),
        "TTY" => add(
            "TTY",
            Kind::Tty(logisim_core::std::tty::TtyAttributes::default()),
        ),
        "Keyboard" => add(
            "Keyboard",
            Kind::Keyboard(logisim_core::std::tty::KeyboardAttributes::default()),
        ),
        "Button" => add(
            "Button",
            Kind::Button(logisim_core::std::io::ButtonAttributes::default()),
        ),
        "DipSwitch" => add(
            "DipSwitch",
            Kind::Dip(logisim_core::std::io::DipAttributes::default()),
        ),
        "Buffer" => add(
            "Buffer",
            Kind::Buffer(logisim_core::std::buffers::BufferAttributes::default()),
        ),
        "Controlled Buffer" | "Controlled Inverter" => {
            let inv = name == "Controlled Inverter";
            add(
                if inv {
                    "Controlled Inverter"
                } else {
                    "Controlled Buffer"
                },
                Kind::CtlBuffer(
                    inv,
                    logisim_core::std::buffers::CtlBufferAttributes::default(),
                ),
            )
        }
        "RAM" => add(
            "RAM",
            Kind::Ram(logisim_core::std::ram::MemAttributes::new_ram()),
        ),
        "ROM" => add(
            "ROM",
            Kind::Rom(logisim_core::std::ram::MemAttributes::new_rom()),
        ),
        "Register" => add(
            "Register",
            Kind::Register(logisim_core::std::register::RegisterAttributes::default()),
        ),
        "Multiplexer" | "Demultiplexer" | "Decoder" => {
            let k = logisim_core::std::plexers::PlexKind::ALL
                .into_iter()
                .find(|k| k.name() == name)?;
            add(
                k.name(),
                Kind::Plexer(k, logisim_core::std::plexers::PlexerAttributes::new(k)),
            )
        }
        "Splitter" => add(
            "Splitter",
            Kind::Splitter(logisim_core::splitter::SplitterAttributes::new()),
        ),
        "Pull Resistor" => add(
            "Pull Resistor",
            Kind::Pull(logisim_core::std::wiring::PullAttributes::default()),
        ),
        "Transistor" => add(
            "Transistor",
            Kind::Transistor(logisim_core::std::transistor::TransAttributes::default()),
        ),
        "Transmission Gate" => add(
            "Transmission Gate",
            Kind::TransGate(logisim_core::std::transistor::TransAttributes::default()),
        ),
        "Clock" => add(
            "Clock",
            Kind::Clock(logisim_core::std::wiring::ClockAttributes::default()),
        ),
        "NOT Gate" => add("NOT Gate", Kind::Not(NotAttributes::default())),
        "Counter" => add(
            "Counter",
            Kind::Counter(logisim_core::std::counter::CounterAttributes::default()),
        ),
        "BitAdder" => add(
            "BitAdder",
            Kind::BitAdder(logisim_core::std::arith::BitAdderAttributes::default()),
        ),
        "BitFinder" => add(
            "BitFinder",
            Kind::BitFinder(logisim_core::std::arith::BitFinderAttributes::default()),
        ),
        _ if logisim_core::std::arith::ArithKind::ALL
            .iter()
            .any(|k| k.name() == name) =>
        {
            let k = logisim_core::std::arith::ArithKind::ALL
                .into_iter()
                .find(|k| k.name() == name)?;
            add(
                k.name(),
                Kind::Arith(k, logisim_core::std::arith::ArithAttributes::new(k)),
            )
        }
        _ => GateKind::ALL
            .into_iter()
            .find(|k| k.name() == name)
            .and_then(|k| add(k.name(), Kind::Gate(k, GateAttributes::new(k.is_xor())))),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    Comp(u32),
    Wire(u32),
}

#[derive(Clone, Debug)]
pub enum Drag {
    /// Moving the selection; `applied` is the offset already applied to the circuit.
    Move {
        start: Location,
        applied: (i32, i32),
    },
    /// `WiringTool`: `dir` is 0 (none yet), 1 (horizontal first) or 2 (vertical first);
    /// `cur` is the snapped pointer location.
    Wire {
        start: Location,
        cur: Location,
        dir: u8,
        /// `WiringTool.hasDragged`
        has_dragged: bool,
        /// `WiringTool.startShortening`
        start_shortening: bool,
        /// `WiringTool.shortening` (a wire id)
        shortening: Option<u32>,
    },
    Rubber {
        start: (i32, i32),
    },
    /// A Button being held down (`Button.Poker.mouseReleased` ends it).
    Button {
        id: u32,
    },
    /// A Joystick being dragged (`Joystick.Poker`).
    Joystick {
        id: u32,
    },
}

pub struct EditorState {
    pub circuit: Circuit,
    /// The other circuits of the project (the project is `others` with `circuit` re-inserted
    /// at `cur_index`), the ones subcircuit components refer to.
    pub others: Vec<Circuit>,
    /// External `.circ` libraries of the project and their circuits (read-only here).
    pub libraries: Vec<logisim_core::file::LibRef>,
    pub lib_circuits: Vec<Circuit>,
    pub cur_index: usize,
    /// `LogisimFile.getMainCircuit` (by name).
    pub main: String,
    /// The subcircuit instances (component ids, outermost first) whose state is being viewed
    /// (`Simulate > Go Into State`); empty = the root state.
    pub view: Vec<u32>,
    /// The project's `<options>` (simulation limit, gate-undefined behaviour).
    pub options: logisim_core::sim::SimOptions,
    pub sim: Simulation,
    /// `Project.stateMap`: the simulation state of every circuit that was edited before, so
    /// RAM, registers and the rest are still there after switching circuits.
    pub states: std::collections::HashMap<String, Simulation>,
    pub tool: Tool,
    pub selection: HashSet<Item>,
    pub mouse: Option<Location>,
    pub drag: Option<Drag>,
    /// The Register being poked (`RegisterPoker`): component id and the typed value.
    pub poker: Option<(u32, u64)>,
    /// The RAM/ROM being poked (`MemPoker`).
    pub mem_poker: Option<crate::memory_ui::MemPoker>,
    /// `Simulator.isAutoTicking` and the measured tick rate (`TickCounter`).
    pub auto_ticking: bool,
    /// Port extension: auto-tick with the precompiled `FastSim` engine (see `ticker`).
    pub fast_mode: bool,
    /// Port extension: auto-tick with fast mode compiled to native code (`FastSim::enable_native`).
    pub native_mode: bool,
    /// Why fast mode is not being used (shown on the canvas), if it was asked for; a first line
    /// ending in a newline replaces the default heading.
    pub fast_note: Option<String>,
    /// `Canvas.setErrorMessage`: why the last click or paste was refused.
    pub canvas_error: Option<String>,
    /// The simulation thread while auto-ticking (`ticker`).
    pub worker: Option<crate::ticker::Worker>,
    pub tick_counter: crate::tick_counter::TickCounter,
    pub drag_now: Option<(i32, i32)>,
    /// The connection wires `MoveGesture` would add for the move in progress: (dx, dy, result).
    pub move_preview: Option<(i32, i32, logisim_core::connector::MoveResult)>,
    /// Whether Shift is held (`SelectTool.shouldConnect` inverts `moveKeepConnect` then).
    pub shift_down: bool,
    /// File the project was opened from / saved to.
    pub path: Option<std::path::PathBuf>,
    /// `Project.forcedDirty`: a change that undo cannot take back.
    pub dirty: bool,
    /// `Project.undoMods`: modifications done minus undone since the last save.
    pub undo_mods: i32,
    /// Undo/redo as circuit snapshots taken before each action (name, circuit).
    pub undo: Vec<(String, Circuit)>,
    pub redo: Vec<(String, Circuit)>,
    /// Internal clipboard (`gui.main.Clipboard`): copied components and wires.
    pub clipboard: Option<Clipboard>,
    /// The timing diagram's model (`gui.log.Model`), shared with the simulation thread.
    pub log: crate::logwin::LogShared,
    listeners: Vec<Box<dyn Fn()>>,
}

pub type Shared = Rc<RefCell<EditorState>>;

impl EditorState {
    pub fn new() -> Shared {
        Rc::new(RefCell::new(EditorState {
            circuit: Circuit::new("main"),
            others: Vec::new(),
            libraries: Vec::new(),
            lib_circuits: Vec::new(),
            cur_index: 0,
            main: "main".into(),
            view: Vec::new(),
            options: Default::default(),
            sim: Simulation::new(),
            states: Default::default(),
            tool: Tool::Edit,
            selection: HashSet::new(),
            mouse: None,
            drag: None,
            poker: None,
            mem_poker: None,
            auto_ticking: false,
            fast_mode: false,
            native_mode: false,
            fast_note: None,
            canvas_error: None,
            worker: None,
            tick_counter: Default::default(),
            drag_now: None,
            move_preview: None,
            shift_down: false,
            path: None,
            dirty: false,
            undo_mods: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            clipboard: None,
            log: crate::logwin::new_shared(),
            listeners: Vec::new(),
        }))
    }

    pub fn connect_changed(&mut self, f: impl Fn() + 'static) {
        self.listeners.push(Box::new(f));
    }

    /// The circuit and state shown by the canvas: the root, or the viewed substate.
    pub fn view_target(&self) -> Option<(&Circuit, &Simulation)> {
        let mut circ: &Circuit = &self.circuit;
        let mut sim: &Simulation = &self.sim;
        for id in &self.view {
            let comp = circ.component(*id)?;
            let Kind::Subcircuit(a) = &comp.kind else {
                return None;
            };
            circ = self
                .others
                .iter()
                .chain(std::iter::once(&self.circuit))
                .chain(self.lib_circuits.iter())
                .find(|c| c.is_target_of(a))?;
            sim = sim.child(*id)?;
        }
        Some((circ, sim))
    }

    /// The circuit shown on the canvas (the root one, or that of the viewed substate).
    pub fn vc(&self) -> &Circuit {
        self.view_target().map_or(&self.circuit, |t| t.0)
    }

    /// The state shown on the canvas.
    pub fn vsim(&self) -> &Simulation {
        self.view_target().map_or(&self.sim, |t| t.1)
    }

    /// `vc` and a mutable `vsim`: pokes act on the instance that is being viewed.
    /// Propagate with `sim_propagate`, which starts at the root.
    pub fn view_parts(&mut self) -> (&Circuit, &mut Simulation) {
        // a view whose instance is gone falls back to the root, as in `vc`
        let path: &[u32] = if self.view_target().is_some() {
            &self.view
        } else {
            &[]
        };
        let mut circ: &Circuit = &self.circuit;
        let mut sim: &mut Simulation = &mut self.sim;
        for id in path {
            let Some(Kind::Subcircuit(a)) = circ.component(*id).map(|k| &k.kind) else {
                unreachable!("checked by view_target");
            };
            circ = self
                .others
                .iter()
                .chain(std::iter::once(&self.circuit))
                .chain(self.lib_circuits.iter())
                .find(|c| c.is_target_of(a))
                .expect("checked by view_target");
            sim = sim.child_mut(*id).expect("checked by view_target");
        }
        (circ, sim)
    }

    /// `Simulate > Go Into State` for the subcircuit instance `id` of the viewed circuit.
    pub fn state_down(&mut self, id: u32) -> bool {
        let ok = match self.view_target() {
            Some((c, sim)) => {
                matches!(c.component(id).map(|k| &k.kind), Some(Kind::Subcircuit(_)))
                    && sim.child(id).is_some()
            }
            None => false,
        };
        if ok {
            crate::memory_ui::poke_stop(self);
            self.poker = None;
            self.selection.clear();
            self.view.push(id);
        }
        ok
    }

    /// `Dependencies.canAdd`: false when `kind` is an instance of the edited circuit or of one
    /// that contains it, which would make the circuit contain itself.
    pub fn can_add(&self, kind: &Kind) -> bool {
        let Kind::Subcircuit(a) = kind else {
            return true;
        };
        // library circuits cannot refer back to this project
        if a.lib.is_some() {
            return true;
        }
        let mut seen = std::collections::HashSet::new();
        let mut todo = vec![a.name.as_str()];
        while let Some(name) = todo.pop() {
            if name == self.circuit.name {
                return false;
            }
            let child = self.others.iter().find(|c| c.name == name);
            for k in child.into_iter().flat_map(|c| &c.components) {
                match &k.kind {
                    Kind::Subcircuit(b) if b.lib.is_none() && seen.insert(b.name.as_str()) => {
                        todo.push(&b.name)
                    }
                    _ => {}
                }
            }
        }
        true
    }

    /// Every circuit of the project, in file order.
    pub fn project_circuits(&self) -> Vec<Circuit> {
        let mut v = self.others.clone();
        let at = self.cur_index.min(v.len());
        v.insert(at, self.circuit.clone());
        v
    }

    /// `Simulation.propagate` with the other circuits available to subcircuit components.
    pub fn sim_propagate(&mut self) -> bool {
        self.reclaim_sim();
        let EditorState {
            circuit,
            others,
            lib_circuits,
            sim,
            options,
            log,
            ..
        } = self;
        sim.set_options(*options);
        let c: &Circuit = circuit;
        let lib: Vec<&Circuit> = others
            .iter()
            .chain(std::iter::once(c))
            .chain(lib_circuits.iter())
            .collect();
        let r = sim.propagate_lib(c, &lib);
        crate::logwin::record(log, sim, c, &lib, false);
        r
    }

    pub fn sim_toggle_clocks(&mut self) -> bool {
        self.reclaim_sim();
        let EditorState {
            circuit,
            others,
            lib_circuits,
            sim,
            options,
            ..
        } = self;
        sim.set_options(*options);
        let c: &Circuit = circuit;
        let lib: Vec<&Circuit> = others
            .iter()
            .chain(std::iter::once(c))
            .chain(lib_circuits.iter())
            .collect();
        sim.toggle_clocks_lib(c, &lib)
    }

    pub fn sim_reset(&mut self) {
        self.reclaim_sim();
        let EditorState {
            circuit,
            others,
            lib_circuits,
            sim,
            options,
            log,
            ..
        } = self;
        sim.set_options(*options);
        let c: &Circuit = circuit;
        let lib: Vec<&Circuit> = others
            .iter()
            .chain(std::iter::once(c))
            .chain(lib_circuits.iter())
            .collect();
        sim.reset_lib(c, &lib);
        crate::logwin::record(log, sim, c, &lib, true);
        self.clear_tick_counter();
    }

    /// `TickCounter.clear(simulator)`
    pub fn clear_tick_counter(&mut self) {
        let f = self.circuit.attrs.sim_freq;
        let f = if f > 0.0 { f } else { 1.0 };
        self.tick_counter.clear(self.auto_ticking, f);
    }

    /// `Project.Menu > Load Library > Logisim-evolution Library`: adds the `.circ` file's circuits.
    /// Returns what could not be loaded.
    pub fn load_library(&mut self, path: &std::path::Path) -> Result<Vec<String>, String> {
        let dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let (lib, circuits, skipped) = logisim_core::file::load_library_file(path, dir.as_deref())?;
        if self.libraries.iter().any(|l| l.key == lib.key) {
            return Ok(skipped); // already loaded (`LibraryManager.findKnown`)
        }
        for c in circuits {
            if !self
                .lib_circuits
                .iter()
                .any(|x| x.lib_key == c.lib_key && x.name == c.name)
            {
                self.lib_circuits.push(c);
            }
        }
        self.libraries.push(lib);
        self.dirty = true;
        Ok(skipped)
    }

    /// `LogisimFile.getUnloadLibraryMessage` (the toolbar and mouse mappings only hold built-in
    /// tools here, so only the circuits can use a library).
    pub fn unload_message(&self, key: &str) -> Option<String> {
        const FILE: logisim_core::i18n::Strings = logisim_core::i18n::Strings::new("file/file");
        for c in self.project_circuits() {
            let uses = c
                .components
                .iter()
                .any(|k| matches!(&k.kind, Kind::Subcircuit(a) if a.lib.as_deref() == Some(key)));
            if uses {
                return Some(FILE.fmt("unloadUsedError", &[&c.name]));
            }
        }
        None
    }

    /// `LogisimFileActions.unloadLibraries` (not undoable here: the undo stack only snapshots
    /// the edited circuit).
    pub fn unload_libraries(&mut self, keys: &[String]) {
        self.libraries.retain(|l| !keys.contains(&l.key));
        self.prune_lib_circuits();
        self.dirty = true;
    }

    /// Drops the library circuits no remaining library or circuit can reach.
    fn prune_lib_circuits(&mut self) {
        let mut keep: std::collections::HashSet<(Option<String>, String)> = Default::default();
        let mut work: Vec<(Option<String>, String)> = Vec::new();
        for c in self.project_circuits() {
            work.push((None, c.name.clone()));
        }
        for c in &self.lib_circuits {
            if self
                .libraries
                .iter()
                .any(|l| Some(&l.key) == c.lib_key.as_ref())
            {
                work.push((c.lib_key.clone(), c.name.clone()));
            }
        }
        while let Some(k) = work.pop() {
            if !keep.insert(k.clone()) {
                continue;
            }
            let comps: Vec<&logisim_core::circuit::Component> = if k.0.is_none() {
                self.project_circuits_ref(&k.1)
            } else {
                self.lib_circuits
                    .iter()
                    .filter(|c| c.lib_key == k.0 && c.name == k.1)
                    .flat_map(|c| c.components.iter())
                    .collect()
            };
            for comp in comps {
                if let Kind::Subcircuit(a) = &comp.kind {
                    work.push((a.lib.clone(), a.name.clone()));
                }
            }
        }
        self.lib_circuits
            .retain(|c| keep.contains(&(c.lib_key.clone(), c.name.clone())));
    }

    fn project_circuits_ref(&self, name: &str) -> Vec<&logisim_core::circuit::Component> {
        std::iter::once(&self.circuit)
            .chain(self.others.iter())
            .filter(|c| c.name == name)
            .flat_map(|c| c.components.iter())
            .collect()
    }

    /// `Loader.reload(LoadedLibrary)`: reads the library's file again.
    pub fn reload_library(&mut self, key: &str) -> Result<Vec<String>, String> {
        let dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let (_, circuits, skipped) =
            logisim_core::file::load_library_file(std::path::Path::new(key), dir.as_deref())?;
        let new_names: Vec<(Option<String>, String)> = circuits
            .iter()
            .map(|c| (c.lib_key.clone(), c.name.clone()))
            .collect();
        self.lib_circuits.retain(|c| {
            let k = (c.lib_key.clone(), c.name.clone());
            !(c.lib_key.as_deref() == Some(key) || new_names.contains(&k))
        });
        self.lib_circuits.extend(circuits);
        self.refresh_subcircuits();
        self.dirty = true;
        Ok(skipped)
    }

    /// Recomputes every subcircuit instance's ports from the circuits' appearances.
    pub fn refresh_subcircuits(&mut self) {
        let mut p = logisim_core::file::Project {
            circuits: self.project_circuits(),
            libraries: self.libraries.clone(),
            lib_circuits: self.lib_circuits.clone(),
            main: self.main.clone(),
            skipped: vec![],
            options: self.options,
        };
        let before = p.circuits.clone();
        p.refresh_subcircuits();
        for (b, c) in before.iter().zip(p.circuits.iter_mut()) {
            if b.components != c.components {
                c.repair_wires();
            }
        }
        self.lib_circuits = p.lib_circuits;
        let mut cs = p.circuits;
        self.circuit = cs.remove(self.cur_index.min(cs.len() - 1));
        self.others = cs;
    }

    /// `Project.setCurrentCircuit`: puts away the state of the circuit `old` and takes up the one
    /// of the circuit now edited.
    fn swap_state(&mut self, old: String) {
        self.reclaim_sim();
        let new = self.states.remove(&self.circuit.name).unwrap_or_default();
        let prev = std::mem::replace(&mut self.sim, new);
        self.states.insert(old, prev);
    }

    /// Edits the circuit called `name` (`Project.setCurrentCircuit`).
    pub fn switch_circuit(&mut self, name: &str) -> bool {
        if self.circuit.name == name {
            return true;
        }
        self.refresh_subcircuits();
        let mut all = self.project_circuits();
        let Some(i) = all.iter().position(|c| c.name == name) else {
            return false;
        };
        let old = self.circuit.name.clone();
        self.circuit = all.remove(i);
        self.others = all;
        self.cur_index = i;
        self.selection.clear();
        self.view.clear();
        self.undo.clear();
        self.redo.clear();
        self.swap_state(old);
        self.clear_tick_counter();
        true
    }

    /// `LogisimFileActions.moveCircuit`: moves the viewed circuit up/down the list.
    pub fn move_circuit(&mut self, delta: i32) -> bool {
        let n = self.others.len() + 1;
        let to = self.cur_index as i32 + delta;
        if to < 0 || to as usize >= n {
            return false;
        }
        let mut all = self.project_circuits();
        let c = all.remove(self.cur_index);
        all.insert(to as usize, c);
        self.circuit = all.remove(to as usize);
        self.others = all;
        self.cur_index = to as usize;
        self.dirty = true;
        true
    }

    /// `LogisimFileActions.setMainCircuit` for the viewed circuit.
    pub fn set_main(&mut self) -> bool {
        if self.main == self.circuit.name {
            return false;
        }
        self.main = self.circuit.name.clone();
        self.dirty = true;
        true
    }

    /// Whether another circuit contains an instance of the viewed circuit
    /// (`Dependencies.canRemove`).
    pub fn circuit_is_used(&self) -> bool {
        let name = &self.circuit.name;
        self.others.iter().any(|c| {
            c.components
                .iter()
                .any(|k| matches!(&k.kind, Kind::Subcircuit(a) if &a.name == name))
        })
    }

    /// `LogisimFileActions.removeCircuit` of the viewed circuit; the next one becomes viewed.
    pub fn remove_circuit(&mut self) -> bool {
        if self.others.is_empty() {
            return false;
        }
        let at = self.cur_index;
        let removed = self.circuit.name.clone();
        let mut all = self.project_circuits();
        all.remove(at);
        if removed == self.main {
            // LogisimFile.removeCircuit: the first remaining circuit becomes main
            self.main = all[0].name.clone();
        }
        let to = at.min(all.len() - 1);
        self.circuit = all.remove(to);
        self.others = all;
        self.cur_index = to;
        self.selection.clear();
        self.view.clear();
        self.undo.clear();
        self.redo.clear();
        self.reclaim_sim();
        self.states.remove(&removed);
        self.sim = self.states.remove(&self.circuit.name).unwrap_or_default();
        self.dirty = true;
        true
    }

    /// `ProjectCircuitActions.doAddCircuit`: a new empty circuit becomes the edited one.
    pub fn add_circuit(&mut self, name: &str) -> bool {
        if self.project_circuits().iter().any(|c| c.name == name) {
            return false;
        }
        self.refresh_subcircuits();
        let mut all = self.project_circuits();
        let mut c = Circuit::new(name);
        c.attrs.appearance = logisim_core::appearance::AppearStyle::Evolution;
        c.attrs.fixed_size = true;
        all.push(c);
        let i = all.len() - 1;
        let old = self.circuit.name.clone();
        self.circuit = all.remove(i);
        self.others = all;
        self.cur_index = i;
        self.selection.clear();
        self.view.clear();
        self.undo.clear();
        self.redo.clear();
        self.swap_state(old);
        self.dirty = true;
        true
    }
}

/// Notifies listeners; call after releasing any `borrow_mut`.
pub fn notify(state: &Shared) {
    {
        // The simulator runs after every change (Simulator thread equivalent).
        let mut s = state.borrow_mut();
        // while the simulation thread runs, the UI only shows its snapshots
        if s.worker.is_none() {
            s.sim_propagate();
        }
        if !s.view.is_empty() && s.view_target().is_none() {
            s.view.clear(); // the viewed instance is gone
        }
    }
    let ls: Vec<*const dyn Fn()> = state
        .borrow()
        .listeners
        .iter()
        .map(|b| &**b as *const dyn Fn())
        .collect();
    for l in ls {
        // SAFETY: listeners are only appended, never removed, and live as long as `state`.
        unsafe { (*l)() };
    }
}

pub fn set_tool(state: &Shared, tool: Tool) {
    state.borrow_mut().tool = tool;
    notify(state);
}

/// `Canvas.snapXToGrid` / `snapYToGrid`.
pub fn snap(v: i32) -> i32 {
    if v < 0 {
        -((-v + 5) / 10) * 10
    } else {
        ((v + 5) / 10) * 10
    }
}

pub fn delete_selection(state: &Shared) {
    {
        let mut s = state.borrow_mut();
        if s.selection.is_empty() {
            return;
        }
        s.begin_action(delete_action_name());
        let sel: Vec<Item> = s.selection.drain().collect();
        for it in sel {
            match it {
                Item::Comp(id) => s.circuit.remove_component(id),
                Item::Wire(id) => s.circuit.remove_wire(id),
            }
        }
    }
    notify(state);
}

/// `Simulate > Go Out To State`
pub fn state_up(state: &Shared) {
    {
        let mut s = state.borrow_mut();
        crate::memory_ui::poke_stop(&mut s);
        s.poker = None;
        s.selection.clear();
        s.view.pop();
    }
    notify(state);
}

/// `Simulate > Go Into State`: the selected subcircuit instance.
pub fn state_down_selected(state: &Shared) {
    {
        let mut s = state.borrow_mut();
        if !s.view.is_empty() {
            return;
        }
        let sel: Vec<u32> = s
            .selection
            .iter()
            .filter_map(|it| match it {
                Item::Comp(id) => Some(*id),
                _ => None,
            })
            .collect();
        for id in sel {
            if s.state_down(id) {
                break;
            }
        }
    }
    notify(state);
}

/// Poke tool: toggles the bit of an input pin under the cursor (`Pin.PinPoker`, classic
/// appearance, binary radix).
pub fn poke(state: &Shared, at: Location) {
    {
        let mut s = state.borrow_mut();
        // clicking a subcircuit instance opens its state (`SubcircuitPoker`)
        let sub = s
            .vc()
            .component_at(at)
            .and_then(|c| matches!(c.kind, Kind::Subcircuit(_)).then_some(c.id));
        if let Some(id) = sub {
            if s.state_down(id) {
                drop(s);
                notify(state);
                return;
            }
        }
        let hit = s
            .vc()
            .component_at(at)
            .map(|c| (c.id, c.kind.clone(), c.bounds()));
        s.poker = None;
        crate::memory_ui::poke_stop(&mut s);
        if let Some((id, Kind::Ram(_) | Kind::Rom(_), _)) = &hit {
            crate::memory_ui::poke_init(&mut s, *id, at);
        }
        if let Some((id, Kind::Register(_) | Kind::Counter(_), _)) = &hit {
            // `RegisterPoker.init`
            s.sim_propagate();
            let cur = s.vsim().register_value(*id);
            let init = match cur {
                Some(v) if v.is_fully_defined() => v.to_long_value() as u64,
                _ => 0,
            };
            s.poker = Some((*id, init));
        }
        if let Some((id, Kind::Por(_), _)) = &hit {
            // `PowerOnReset.Poker.mouseReleased`
            s.sim_propagate();
            let (circuit, sim) = s.view_parts();
            sim.por_reset(circuit, *id);
        }
        if let Some((id, Kind::Keyboard(_), _)) = &hit {
            // `Keyboard.Poker` (the cursor lives in the component's `KeyboardData`)
            s.poker = Some((*id, 0));
        }
        if let Some((id, Kind::Joystick(_), _)) = &hit {
            s.sim_propagate();
            s.drag = Some(Drag::Joystick { id: *id });
            joystick_to(&mut s, *id, at.x(), at.y());
        }
        if let Some((id, Kind::Button(_), _)) = &hit {
            s.sim_propagate();
            let (circuit, sim) = s.view_parts();
            sim.set_button(circuit, *id, true);
            s.drag = Some(Drag::Button { id: *id });
        }
        if let Some((id, Kind::Dip(a), bds)) = &hit {
            // `DipSwitch.Poker.mousePressed`
            let n = a.size.width();
            let loc = s.vc().component(*id).map(|c| c.loc);
            if let Some(loc) = loc {
                let i = match a.facing {
                    logisim_core::data::Direction::South => n + (at.x() - loc.x() - 5) / 10,
                    logisim_core::data::Direction::East => (at.y() - loc.y() - 5) / 10,
                    logisim_core::data::Direction::West => (loc.y() - at.y() - 5) / 10,
                    logisim_core::data::Direction::North => (at.x() - loc.x() - 5) / 10,
                };
                let _ = bds;
                s.sim_propagate();
                let (circuit, sim) = s.view_parts();
                sim.toggle_dip(circuit, *id, i);
            }
        }
        if let Some((id, Kind::Pin(a), bds)) = hit {
            if !a.output {
                // `PinPoker.mousePressed/mouseReleased` (toggling on press)
                let bit = logisim_core::circuit::pin_bit_at(&a, bds, at.x(), at.y());
                s.sim_propagate();
                let r = logisim_core::circuit::pin_radix_bits(a.radix);
                if let (Some(_), Some(bit)) = (r, bit) {
                    pin_handle_bit(&mut s, id, bit, None);
                    s.poker = Some((id, bit as u64));
                } else if let Some(r) = r {
                    s.poker = Some((id, (((a.width.width() - 1) / r) * r) as u64));
                }
            }
        }
    }
    notify(state);
}

/// `Pin.PinPoker.handleBitPress`: `ch == None` toggles (click), otherwise a typed character.
fn pin_handle_bit(s: &mut EditorState, id: u32, bit: i32, ch: Option<char>) -> bool {
    let Some(Kind::Pin(a)) = s.vc().component(id).map(|c| c.kind.clone()) else {
        return false;
    };
    if a.output {
        return false;
    }
    let mut cur = s
        .vsim()
        .pin_state(id)
        .map_or(Value::create_known(a.width, 0), |p| p.intended);
    if cur.width() != a.width.width() {
        // `Pin.getState`: extended to the new width with the default bit
        let dflt = if a.pull == Some(true) {
            Value::TRUE
        } else {
            Value::FALSE
        };
        cur = cur.extend_width(a.width.width(), dflt);
    }
    let Some(new) = logisim_core::circuit::pin_handle_bit(&a, cur, bit, ch) else {
        return false;
    };
    let (circuit, sim) = s.view_parts();
    sim.poke_pin(circuit, id, new);
    true
}

/// `PinPoker.keyTyped`: a character typed while a Pin is being poked.
pub fn pin_poker_key(state: &Shared, ch: char) -> bool {
    let used = {
        let mut s = state.borrow_mut();
        let Some((id, caret)) = s.poker else {
            return false;
        };
        let Some(Kind::Pin(a)) = s.vc().component(id).map(|c| c.kind.clone()) else {
            return false;
        };
        let Some(r) = logisim_core::circuit::pin_radix_bits(a.radix) else {
            return false;
        };
        s.sim_propagate();
        let mut caret = caret as i32;
        if pin_handle_bit(&mut s, id, caret, Some(ch)) {
            caret -= r;
            if caret < 0 {
                caret = ((a.width.width() - 1) / r) * r;
            }
            s.poker = Some((id, caret as u64));
            s.sim_propagate();
            true
        } else {
            false
        }
    };
    if used {
        notify(state);
    }
    used
}

/// Keys while a Register is being poked: hex digits shift in, Up/Down count
/// (`RegisterPoker.keyTyped` / `keyPressed`). Returns true when the key was used.
pub fn poker_key(state: &Shared, digit: Option<u32>, delta: i32) -> bool {
    {
        let mut s = state.borrow_mut();
        let Some((id, cur)) = s.poker else {
            return false;
        };
        let reg_width = match s.vc().component(id).map(|c| c.kind.clone()) {
            Some(Kind::Register(a)) => Some(a.width),
            Some(Kind::Counter(a)) => Some(a.width),
            _ => None,
        };
        let Some(width) = reg_width else {
            if !matches!(
                s.vc().component(id).map(|c| &c.kind),
                Some(Kind::Keyboard(_))
            ) {
                s.poker = None;
            }
            return false;
        };
        let mask = width.mask() as u64;
        let new = if let Some(d) = digit {
            cur.wrapping_mul(16).wrapping_add(u64::from(d)) & mask
        } else if delta > 0 {
            if cur == mask {
                return true;
            }
            cur + 1
        } else {
            if cur == 0 {
                return true;
            }
            cur - 1
        };
        s.poker = Some((id, new));
        s.sim_propagate();
        let (circuit, sim) = s.view_parts();
        sim.poke_register(circuit, id, Value::create_known(width, new as i64));
        s.sim_propagate();
    }
    notify(state);
    true
}

/// `Joystick.Poker.mouseDragged`: the stick follows the pointer (relative to the joystick's
/// centre, `loc - (15, -5)`); (0, 0) on release.
pub fn joystick_to(s: &mut EditorState, id: u32, x: i32, y: i32) {
    let Some(loc) = s.vc().component(id).map(|c| c.loc) else {
        return;
    };
    let (cx, cy) = (loc.x() - 15, loc.y() + 5);
    let (circuit, sim) = s.view_parts();
    sim.set_stick(circuit, id, x - cx, y - cy);
}

/// The selected components and wires of `circuit` as `Selected`.
fn selected_of(s: &EditorState, circuit: &Circuit) -> logisim_core::connector::Selected {
    use logisim_core::connector::{Selected, WireKey};
    let mut sel = Selected::default();
    for it in &s.selection {
        match it {
            Item::Comp(id) => {
                sel.comps.insert(*id);
            }
            Item::Wire(id) => {
                if let Some(w) = circuit.wires.iter().find(|w| w.id == *id) {
                    sel.wires.insert(WireKey::of(w.e0, w.e1));
                }
            }
        }
    }
    sel
}

/// While dragging with the Edit tool: computes the connection wires for the move so far
/// (`MoveGesture.enqueueRequest`; the pre-move circuit is the top of the undo stack).
/// `SelectTool.shouldConnect`
pub fn should_connect(s: &EditorState) -> bool {
    let default = crate::prefs::get_bool("moveKeepConnect", true);
    if s.shift_down {
        !default
    } else {
        default
    }
}

pub fn update_move_preview(s: &mut EditorState, dx: i32, dy: i32) {
    s.move_preview = None;
    if !should_connect(s) || (dx == 0 && dy == 0) {
        return;
    }
    let Some((_, base)) = s.undo.last() else {
        return;
    };
    let sel = selected_of(s, base);
    let result = logisim_core::connector::compute_move(base, &sel, dx, dy);
    s.move_preview = Some((dx, dy, result));
}

/// `SelectTool.mouseReleased` for MOVING with connections kept: the circuit goes back to its
/// state before the drag, and the selection is translated together with the wire changes
/// (`SelectionActions.translate(sel, dx, dy, replacements)`).
pub fn finish_connected_move(s: &mut EditorState, dx: i32, dy: i32) {
    s.move_preview = None;
    let Some((_, base)) = s.undo.last() else {
        return;
    };
    let mut base = base.clone();
    let sel = selected_of(s, &base);
    let result = logisim_core::connector::compute_move(&base, &sel, dx, dy);
    let ids: Vec<u32> = s
        .selection
        .iter()
        .filter_map(|it| {
            if let Item::Wire(id) = it {
                Some(*id)
            } else {
                None
            }
        })
        .collect();
    for it in s.selection.clone() {
        match it {
            Item::Comp(id) => base.move_component(id, dx, dy),
            Item::Wire(id) => base.move_wire(id, dx, dy),
        }
    }
    let _ = ids;
    base.apply_wire_replacements(&result.replacements);
    let v = s.circuit.version() + 1;
    base.set_version(v);
    s.circuit = base;
    // wires that were merged or replaced are no longer selected
    let alive: std::collections::HashSet<u32> = s.circuit.wires.iter().map(|w| w.id).collect();
    s.selection.retain(|it| match it {
        Item::Wire(id) => alive.contains(id),
        Item::Comp(_) => true,
    });
}

/// What the Keyboard poker receives (`Keyboard.Poker.keyPressed` / `keyTyped`).
pub enum KeyboardInput {
    Key(logisim_core::sim::KeyboardKey),
    Typed(u16),
}

/// Keys while a Keyboard is being poked. Returns true when the key was used.
pub fn keyboard_input(state: &Shared, input: KeyboardInput) -> bool {
    {
        let mut s = state.borrow_mut();
        let Some((id, _)) = s.poker else {
            return false;
        };
        if !matches!(
            s.vc().component(id).map(|c| &c.kind),
            Some(Kind::Keyboard(_))
        ) {
            return false;
        }
        s.sim_propagate();
        let (circuit, sim) = s.view_parts();
        let used = match input {
            KeyboardInput::Key(k) => sim.keyboard_key(circuit, id, k),
            KeyboardInput::Typed(ch) => {
                // `keyTyped`: ISO control characters are only taken for \b, \n and form feed
                let c = u32::from(ch);
                let control = c <= 0x1f || (0x7f..=0x9f).contains(&c);
                if control && ch != 8 && ch != 10 && ch != 12 {
                    return false;
                }
                sim.keyboard_type(circuit, id, ch);
                true
            }
        };
        s.sim_propagate();
        if !used {
            return false;
        }
    }
    notify(state);
    true
}

/// The tool that adds instances of circuit `name` (a `SubcircuitFactory` in the toolbox).
pub fn subcircuit_tool(s: &mut EditorState, name: &str) -> Option<Tool> {
    subcircuit_tool_in(s, None, name)
}

/// Like `subcircuit_tool`, for a circuit of the external library file `lib` (its key).
pub fn subcircuit_tool_in(s: &mut EditorState, lib: Option<&str>, name: &str) -> Option<Tool> {
    use logisim_core::appearance::sub_info;
    use logisim_core::data::Direction;
    s.refresh_subcircuits();
    if lib.is_none() && s.circuit.name == name {
        return None; // a circuit cannot contain itself
    }
    let all = s.project_circuits();
    let child = match lib {
        None => all.iter().find(|c| c.name == name)?,
        Some(k) => s
            .lib_circuits
            .iter()
            .find(|c| c.name == name && c.lib_key.as_deref() == Some(k))?,
    };
    let facing = sub_info(child, Direction::East)
        .default_facing
        .unwrap_or(Direction::East);
    let info = sub_info(child, facing);
    let label: &'static str = Box::leak(name.to_string().into_boxed_str());
    let mut attrs = logisim_core::subcircuit::SubAttributes::new(name, info);
    attrs.lib = lib.map(str::to_string);
    Some(Tool::Add(AddSpec {
        name: label,
        kind: Kind::Subcircuit(attrs),
    }))
}

/// Dev aid (`--demo`): two input pins feeding AND and XOR gates, with outputs.
pub fn load_demo(state: &Shared) {
    use logisim_core::std::gates::{GateAttributes, GateKind};
    let mut s = state.borrow_mut();
    let EditorState {
        circuit: c, sim, ..
    } = &mut *s;
    let loc = |x, y| Location::create(x, y, false);
    let a = c.add_component(loc(100, 100), Kind::Pin(PinAttributes::new(false)));
    let b = c.add_component(loc(100, 160), Kind::Pin(PinAttributes::new(false)));
    let and = c.add_component(
        loc(220, 120),
        Kind::Gate(GateKind::And, GateAttributes::new(false)),
    );
    let _xor = c.add_component(
        loc(220, 220),
        Kind::Gate(GateKind::Xor, GateAttributes::new(true)),
    );
    let _not = c.add_component(loc(340, 120), Kind::Not(NotAttributes::default()));
    let _out = c.add_component(loc(430, 120), Kind::Pin(PinAttributes::new(true)));
    let _out2 = c.add_component(loc(340, 220), Kind::Pin(PinAttributes::new(true)));
    // Wires: pins -> AND inputs (170,100)/(170,140); AND -> NOT -> out; XOR left floating.
    c.add_wire(loc(100, 100), loc(170, 100));
    c.add_wire(loc(100, 160), loc(150, 160));
    c.add_wire(loc(150, 160), loc(150, 140));
    c.add_wire(loc(150, 140), loc(170, 140));
    c.add_wire(loc(220, 120), loc(310, 120));
    c.add_wire(loc(340, 120), loc(430, 120));
    c.add_wire(loc(220, 220), loc(340, 220));
    sim.propagate(c);
    sim.poke_pin(c, a, Value::TRUE);
    sim.poke_pin(c, b, Value::TRUE);
    sim.propagate(c);
    s.selection.insert(Item::Comp(and));
}

/// Edit > Select All.
pub fn select_all(state: &Shared) {
    {
        let mut s = state.borrow_mut();
        let items: Vec<Item> = s
            .circuit
            .components
            .iter()
            .map(|c| Item::Comp(c.id))
            .chain(s.circuit.wires.iter().map(|w| Item::Wire(w.id)))
            .collect();
        s.selection = items.into_iter().collect();
    }
    notify(state);
}

/// Simulate > Reset.
pub fn reset_simulation(state: &Shared) {
    {
        let mut s = state.borrow_mut();
        s.sim_reset();
    }
    notify(state);
}

/// One half clock cycle: `Propagator.toggleClocks()` then propagate. Returns false when the
/// circuit has no clocks (Java then opens the clock-driver dialog, not ported yet).
pub fn tick_half(state: &Shared) -> bool {
    let has = {
        let mut s = state.borrow_mut();
        s.sim_propagate();
        let has = s.sim_toggle_clocks();
        s.sim_propagate();
        has
    };
    notify(state);
    has
}

/// Monotonic nanoseconds (`System.nanoTime`).
pub fn now_nanos() -> i64 {
    use std::sync::OnceLock;
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    let t0 = T0.get_or_init(std::time::Instant::now);
    // +1 s so the first value is never 0 (`HistoryData` treats 0 as unset)
    t0.elapsed().as_nanos() as i64 + 1_000_000_000
}

/// The tick frequency of the simulation: the root circuit's `simulationFrequency` when it is
/// positive (`Simulator.setCircuitState`), else the preference default of 1 Hz.
pub fn tick_frequency(state: &Shared) -> f64 {
    tick_frequency_of(&state.borrow())
}

pub fn tick_frequency_of(s: &EditorState) -> f64 {
    let f = s.circuit.attrs.sim_freq;
    if f > 0.0 {
        f
    } else {
        1.0
    }
}

/// `Simulator.setTickFrequency`: stored in the circuit (marks the project dirty when the
/// value changes, as `Circuit.setTickFrequency` does through `setForcedDirty`).
pub fn set_tick_frequency(state: &Shared, freq: f64) {
    let mut s = state.borrow_mut();
    if s.circuit.attrs.sim_freq != freq {
        s.circuit.attrs.sim_freq = freq;
        s.dirty = true;
    }
    // `Simulator.setTickFrequency` fires simulatorStateChanged -> `TickCounter.clear`
    let ticking = s.auto_ticking;
    s.tick_counter.clear(ticking, freq);
}

const S_TOOLS: logisim_core::i18n::Strings = logisim_core::i18n::Strings::new("tools/tools");
pub(crate) const S_GUI: logisim_core::i18n::Strings = logisim_core::i18n::Strings::new("gui/gui");

impl EditorState {
    /// Snapshots the circuit before an action so it can be undone (`Project.doAction`).
    pub fn begin_action(&mut self, name: String) {
        self.reclaim_sim();
        self.undo.push((name, self.circuit.clone()));
        self.redo.clear();
        self.undo_mods += 1;
    }

    /// Drops the snapshot of an action that turned out to change nothing.
    pub fn cancel_action(&mut self) {
        self.undo.pop();
        self.undo_mods -= 1;
    }

    fn swap_with(&mut self, snapshot: Circuit) -> Circuit {
        // The engine resyncs when the structural version changes, so it must keep increasing.
        let v = self.circuit.version() + 1;
        let mut restored = snapshot;
        restored.set_version(v);
        self.selection.clear();
        std::mem::replace(&mut self.circuit, restored)
    }

    pub fn do_undo(&mut self) {
        if let Some((name, snap)) = self.undo.pop() {
            let current = self.swap_with(snap);
            self.redo.push((name, current));
            // QUIRK (kept): undoing past a save leaves this negative, which counts as clean
            self.undo_mods -= 1;
        }
    }

    pub fn do_redo(&mut self) {
        if let Some((name, snap)) = self.redo.pop() {
            let current = self.swap_with(snap);
            self.undo.push((name, current));
            self.undo_mods += 1;
        }
    }

    /// `Project.isFileDirty`.
    pub fn is_file_dirty(&self) -> bool {
        self.undo_mods > 0 || self.dirty
    }

    /// `Project.setFileAsClean` (also for a newly loaded or created file).
    pub fn set_file_as_clean(&mut self) {
        self.undo_mods = 0;
        self.dirty = false;
    }

    /// Edit menu labels: "Undo <action>" / "Can't Undo".
    pub fn undo_label(&self) -> String {
        match self.undo.last() {
            Some((n, _)) => S_GUI.fmt("editUndoItem", &[n]),
            None => S_GUI.get("editCantUndoItem"),
        }
    }
    pub fn redo_label(&self) -> String {
        match self.redo.last() {
            Some((n, _)) => S_GUI.fmt("editRedoItem", &[n]),
            None => S_GUI.get("editCantRedoItem"),
        }
    }
}

pub fn undo(state: &Shared) {
    state.borrow_mut().do_undo();
    notify(state);
}

pub fn redo(state: &Shared) {
    state.borrow_mut().do_redo();
    notify(state);
}

/// Name for the undo history entry of placing a component (`tools.addComponentAction`).
pub fn add_action_name(display: &str) -> String {
    S_TOOLS.fmt("addComponentAction", &[&display])
}

pub fn delete_action_name() -> String {
    S_GUI.get("deleteSelectionAction")
}

pub fn move_action_name() -> String {
    S_GUI.get("moveSelectionAction")
}

/// Applies an attribute edit from the attribute table as one undoable action.
pub fn set_attr(state: &Shared, id: u32, name: &str, value: &str) -> Result<(), String> {
    let res = {
        let mut s = state.borrow_mut();
        s.begin_action(S_GUI.get("changeAttributeAction"));
        let r = s.circuit.set_attr(id, name, value);
        if r.is_err() {
            s.cancel_action();
        }
        r
    };
    notify(state);
    res
}

/// Copied selection: component kinds with locations, and wire segments.
#[derive(Clone, Debug, Default)]
pub struct Clipboard {
    pub components: Vec<(Location, Kind)>,
    pub wires: Vec<(Location, Location)>,
}

/// Edit > Copy.
pub fn copy_selection(state: &Shared) {
    {
        let mut s = state.borrow_mut();
        if s.selection.is_empty() {
            return;
        }
        let mut cb = Clipboard::default();
        for it in &s.selection {
            match it {
                Item::Comp(id) => {
                    if let Some(c) = s.circuit.component(*id) {
                        cb.components.push((c.loc, c.kind.clone()));
                    }
                }
                Item::Wire(id) => {
                    if let Some(w) = s.circuit.wires.iter().find(|w| w.id == *id) {
                        cb.wires.push((w.e0, w.e1));
                    }
                }
            }
        }
        s.clipboard = Some(cb);
    }
    notify(state);
}

/// Edit > Cut.
pub fn cut_selection(state: &Shared) {
    copy_selection(state);
    delete_selection(state);
}

/// Edit > Paste: places the clipboard offset by one grid step from the original position and
/// selects the pasted items (Java lets the user position a ghost first; not ported yet).
pub fn paste(state: &Shared) {
    {
        let mut s = state.borrow_mut();
        let Some(cb) = s.clipboard.clone() else {
            return;
        };
        if cb.components.is_empty() && cb.wires.is_empty() {
            return;
        }
        if !cb.components.iter().all(|(_, kind)| s.can_add(kind)) {
            s.canvas_error = Some(S_GUI.get("circularError"));
            drop(s);
            notify(state);
            return;
        }
        s.begin_action(S_GUI.get("pasteClipboardAction"));
        s.selection.clear();
        let (dx, dy) = (10, 10);
        let mut picked = Vec::new();
        for (loc, kind) in &cb.components {
            let id = s.circuit.add_component(loc.translate(dx, dy), kind.clone());
            picked.push(Item::Comp(id));
        }
        for (a, b) in &cb.wires {
            s.circuit
                .add_wire_raw(a.translate(dx, dy), b.translate(dx, dy));
        }
        s.circuit.repair_wires();
        // Select the wires that now lie within the pasted area.
        let pasted: Vec<(Location, Location)> = cb
            .wires
            .iter()
            .map(|(a, b)| (a.translate(dx, dy), b.translate(dx, dy)))
            .collect();
        for w in &s.circuit.wires {
            if pasted
                .iter()
                .any(|(a, b)| w.contains(*a) && w.contains(*b) || (*a == w.e0 && *b == w.e1))
            {
                picked.push(Item::Wire(w.id));
            }
        }
        s.selection.extend(picked);
    }
    notify(state);
}

/// Edit > Duplicate: copy then paste (the clipboard is left untouched).
pub fn duplicate(state: &Shared) {
    let saved = state.borrow().clipboard.clone();
    copy_selection(state);
    paste(state);
    state.borrow_mut().clipboard = saved;
}

#[cfg(test)]
mod main_circuit_tests {
    use super::*;

    #[test]
    fn set_main_follows_the_viewed_circuit() {
        let ed = EditorState::new();
        let mut s = ed.borrow_mut();
        assert!(s.add_circuit("second"));
        assert_eq!(s.main, "main");
        assert!(s.set_main());
        assert_eq!(s.main, "second");
        assert!(!s.set_main());
        assert!(s.remove_circuit()); // removing the main one: the first remaining takes over
        assert_eq!(s.main, "main");
    }
}

#[cfg(test)]
mod dirty_tests {
    use super::*;

    #[test]
    fn unsaved_changes_are_tracked_as_java_counts_them() {
        let state = EditorState::new();
        let mut s = state.borrow_mut();
        assert!(!s.is_file_dirty());
        s.begin_action("a".into());
        assert!(s.is_file_dirty());
        s.do_undo();
        assert!(!s.is_file_dirty());
        s.do_redo();
        assert!(s.is_file_dirty());
        // QUIRK (kept): undoing past the save point counts as clean
        s.set_file_as_clean();
        s.do_undo();
        assert!(!s.is_file_dirty());
    }
}

#[cfg(test)]
mod tool_tests {
    use super::*;

    #[test]
    fn every_listed_tool_can_be_placed() {
        use logisim_core::library as lib;
        for l in lib::DEFAULT_LIBRARIES {
            for t in l.tools {
                assert!(tool_for(t.name).is_some(), "{} cannot be placed", t.name);
            }
        }
    }
}
