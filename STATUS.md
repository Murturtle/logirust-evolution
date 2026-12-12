# STATUS: what runs today (read this before assuming parity)

## Quick start for running a a user's circuit (updated 2026-11-20)
- Build/run with `cargo run --release -p logisim -- --open path/to/the large CPU benchmark circuit (not included)` (debug builds are ~20x slower).
- Supported libraries: Wiring (Pin incl. pull-up/down/tristate/initial, Clock, Splitter, Tunnel, Constant, Pull,
  Power/Ground, Bit Extender), Gates (all gates, parity, Buffer, Controlled Buffer/Inverter), Plexers (Mux, Demux,
  Decoder, Priority Encoder, Bit Selector), Arithmetic (adder, subtractor, multiplier, divider, negator, comparator,
  shifter), Memory (flip-flops, Register, Counter, RAM, ROM), Input/Output (LED, Button, DIP switch, 7-segment, hex digit), subcircuits
  (any depth; explorer: click = add, double-click = edit, Poke on an instance = view its state, Simulate > Go Out/Into
  State). Everything else is loaded as an inert gray box and written back unchanged (it does not simulate).
- Closing, quitting, New and Open ask Save / Discard / Cancel when there are unsaved changes (`files::confirm_close`, `Frame.confirmClose`).
- RAM/ROM images: Simulate > Load Image... / Save Image... (`v2.0 raw`, `v3.0 hex words plain|addressed`);
  ROM `contents` stored in the file are honoured. Clock: Simulate > Tick Half/Full or auto-tick.
- Project options `simlimit` / `gateUndefined` are honoured. Not honoured: `simrand`, custom-shape circuit
  appearances beyond anchor/port positions (the ports are right, the drawing is simplified).
- Known divergence: nets with drivers of different widths (QUIRKS.md "Bus driver widths").
- Safety: saving rewrites the file in this program's own XML layout (toolbar/mappings/options layout is not
  preserved); work on a copy of the a user's file.

Launch: `cargo run -p logisim` (options: `--open file.circ`, `--demo`, `--screenshot out.png`,
`--export-png in.circ out.png` for headless rendering).

## Ported and verified against the Java original (golden tests)
- `data`: Value, BitWidth, Location, Bounds, Direction, float helpers (245,891 vectors).
- `std.gates` geometry and logic: input offsets, bounds, `contains`, input-line lengths,
  truth functions for AND/OR/NAND/NOR/XOR/XNOR/NOT (38,888 geometry vectors).
- `GridPainter` tile algorithm, zoom steps, string tables (`.properties`, English).
- **Propagation engine** (`sim.rs`): `Propagator` event queue and timing, `CircuitState` dirty
  points/components, `CircuitWires` buses/connections/driven values, Pin state. 848 recorded
  steps over 80 random circuits (values, clock, oscillation flag) match Java.
- **`WireRepair`** (merge collinear wires, resolve overlaps, split at touching ends/ports,
  `Wire.contains` +-2 quirk), run after every wire add and after loading a `.circ`.

- **Clock** (tick state, geometry, `toggleClocks`): 139 tick steps over 44 circuits match Java.
- **Power, Ground, Constant** (geometry, painting, propagation, loader attribute-order quirk):
  covered by the same random-circuit goldens (Constants of mismatched widths exercise the
  width-validity logic) and by render conformance (`supplies`).
- **Splitter and engine threads** (`WireThread`/`ValuedThread`, dependent buses, pull values per
  thread, splitter end bundles/widths, loader default-bit quirk): 1,065 steps over 120 random
  bus circuits (multi-bit pins, split/merge splitters, pulls, width mismatches) match Java.
  Splitter painting (all appearances/facings/spacings) and multi-bit Pin painting/poking
  (`paintOldStyleValue`, round-rect output) match Java within ~0.5% of pixels.
- **D / T / J-K / S-R flip-flops** (edge/level triggers, reset/preset, both appearances, state
  poker): 50 random circuits match Java (values and timing); rendering within ~4% of pixels.
- **Pull resistor** (pull values combine in the bundle, `pullEachBitTowards`): matched in the sim goldens.
- **Labels** on Pin, Clock, gates and NOT (position rules, blue label colour) and unconnected-input
  `NIL` ports: render conformance (`labels`).
- **Rendering conformance** (`logisim-gfx/tests/render_conformance.rs`): shapes drawn by the
  Cairo backend vs PNGs from the original painters. Java2D's non-AA normalization
  (`floor(p+0.25)+0.25`), cubic ellipse/arc construction and `GraphicsUtil` text layout are
  reproduced; about 1% of ink pixels differ on large circuits (curve edges, wide-stroke fills).
  `tools/golden/{GoldenPrims,GoldenPng,ImgDiff,Zoom,PrimReport}.java` are the tooling.
- `std/plexers`: Multiplexer, Demultiplexer, Decoder (geometry, ports, propagate, painting,
  file attributes incl. the version-dependent `enable` default, `LogisimVersion`). Sim goldens:
  `tests/golden/plex` (160 circuits, 2400 steps, random attributes/versions/unknown+error inputs);
  render conformance `plexers` (~4% edge pixels). Not yet: PriorityEncoder, BitSelector.
- `std/register` (Register): sim goldens `tests/golden/reg` (4960 steps, `GoldenPlex.java ... reg`), render conformance `registers` (~1.4%). Poker/logger not ported.

- `std/ram` + `std/memcontents` (RAM, ROM, MemContents pages, `v2.0 raw` hex load/save, dynamic
  RamAttributes list refetched by the loader): sim goldens `tests/golden/ram` (220 circuits, 13,420
  steps: byte/line enables, trigger kinds, bus styles, clear pin, async/raw/war reads, misalignment)
  and `tests/golden/rom` (90 circuits, 1,350 steps), `golden_rom_contents_string` (load + save of the
  `contents` attribute, RLE tokens, oversize images); render conformance `memory` (~0.6%).
  Not ported: hex editor window, poker, logger, `Memory_Startup_Unknown` randomisation (pref false).
  Interim: label font is kept as a raw string, and the memory contents text uses the Cairo font
  (Java `FontMetrics.getHeight` = ceil(ascent)+ceil(descent), reproduced in `font_height`).

- `std/buffers` (Buffer, Controlled Buffer, Controlled Inverter), Odd/Even Parity gates (GateKind), Tunnel
  (label-united bundles in `WireState::new`, paint): sim goldens `tests/golden/buf` (120 circuits, buffers
  + parity), `tests/golden/tun` (120 circuits, trimmed/empty labels, width conflicts); render conformance
  `buffers`, `parity`, `tunnels`. Interim: Tunnel bounds use the pre-paint estimate (Java caches the
  font-metrics bounds after the first paint); rectangular (IEC) gate shapes still not ported.

- **Subcircuits / hierarchy** (`appearance.rs`, `subcircuit.rs`, `sim.rs`): `CircuitState` hierarchy (substates per
  subcircuit instance sharing one `Propagator`: events carry their state, `processDirty*` recurse,
  `Pin` propagation notifies the parent, `SubcircuitFactory.propagate` drives input pins / reads output pins),
  default classic and Evolution appearances (port order, rotation, bounds), custom `<appear>` anchor/ports,
  multi-circuit `.circ` read/write, explorer circuit rows (click = add-instance tool, double-click = edit,
  Project > Add Circuit). Goldens: `tests/golden/sub` (90 three-level projects, ~1,250 steps incl. 270 clock ticks, clocks and
  flip-flops/registers inside the children, random facings and appearances) + `golden_subcircuit_geometry` (142 instance bounds/port lists); render conformance
  `hierarchy`. Not ported: FPGA ("holy cross") appearance, custom-shape painting, circuit labels
  (`clabel`) drawing, viewing a substate in the UI (the explorer edits a circuit with a fresh root state),
  removing/renaming circuits, `Project.refresh` after pin edits is done on circuit switch only.

- `std/io` (LED, Button, DIP switch; the explorer gets an Input/Output library): sim goldens `tests/golden/io`
  (100 circuits, 1,500 steps: press/reset/positions/size/facing), render conformance `io_components`;
  Poke: Button press/release and DIP bit toggling (`Simulation::set_button`/`toggle_dip`).
  7-segment (separate and bus input) and hex digit displays are ported (render conformance `segment_displays`).
  TTY and Keyboard (`std/tty.rs`, incl. the Keyboard poker: typing, Delete/arrows/Home/End; sim goldens
  `tests/golden/tty`, 150 circuits, TTY rows/cursor compared through `tty=` entries; `tty_sample` test and
  `samples/tty.circ`). Not ported: TTY-to-stdout/TCL hooks, dynamic `TtyShape`, LED bar, RGB LED, matrix keypad, port IO, real-time clock, Telnet; the base-library Text component.

- `std/arith` (Adder, Subtractor, Multiplier, Divider, Negator, Comparator, Shifter): sim goldens
  `tests/golden/arith` (260 circuits, 3,900 steps, widths up to 64 including the BigInteger paths and
  unknown/error inputs); render conformance `arithmetic`. Not ported: BitAdder, BitFinder, Absolute,
  MinMax, Exponentiator, SquareRoot.

- `std/counter` (Counter, both appearances): sim goldens `tests/golden/counter` (200 circuits, 10,200 steps: widths up to
  64, max/ongoal/trigger, the NPE-on-undefined-value quirk); render conformance `counters`. Poker/logger not ported.

- Pin `behavior` (simple/tristate/pulldown/pullup) and `initial`, Bit Extender, Bit Selector, Priority Encoder:
  sim goldens `tests/golden/pin` (1,800 steps) and `tests/golden/misc` (240 circuits, 3,366 steps); render
  conformance `misc_components`.
- "Simulate > Load Image..." loads `v2.0 raw` and `v3.0 hex words [plain|addressed]` files into the selected
  (or only) RAM/ROM (`HexFile.open`); bytes/binary/ASCII formats and the hex editor window are not ported.

- Components of libraries that are not ported yet (Text, Joystick, LED bar, ...) are kept as inert gray boxes
  (`Kind::Opaque`, no ports) and written back verbatim (their libraries are re-declared), so opening and
  saving a project does not drop them; they do not take part in the simulation. `Project::skipped` still
  lists them so the UI can warn.

- Project options `simlimit` and `gateUndefined` (and `simrand`, preserved only) are read from `<options>`, applied
  to the simulation and written back; golden `tests/golden/gu` (200 circuits, 3,000 steps with `gateUndefined=error`).

- **Integration goldens** (`tools/golden/GoldenMix.java`): random circuits mixing gates, buffers, flip-flops, registers,
  counters, plexers, arithmetic, RAM/ROM, bit extenders, splitters, tunnels and LEDs wired at random:
  `tests/golden/mix` (160 circuits), `mix2` (300), `mix3` (200 circuits of 8-12 components): ~24,000 steps; all
  match Java except one net with drivers of different widths (see QUIRKS.md "Bus driver widths").

## Ported from the Java source but NOT golden-verified yet
- Attribute table: names/order/titles per Java; editing via dropdowns/entries with the Java
  validation messages (`Circuit::set_attr`); undo/redo are circuit snapshots, not Java actions.
- Text uses Cairo toy fonts mapped from Java logical fonts ("monospace"/"sans-serif"); glyph
  shapes match closely for the Pin value glyph, label text fields are not drawn yet.
- Menu bar structure/labels/accelerators; window layout and split defaults (screenshot-checked only).
- `.circ` reader (supported components only) and writer (simplified; not byte-exact yet).

## Interim implementations (deviate from Java, must be replaced)
- Engine scope: random-noise option (`simrand`) not ported; gate-undefined option fixed to "ignore".
- Hash-set iteration order in Java (component dirty order) is identity-hash dependent; the port
  iterates by id. Only matters for race conditions, which are order-dependent in Java too.
- Tools: Poke (1-bit input pins only), Edit (select/move/rubber-band/start wire), Wiring (`WiringTool`: L-shaped drag, wire shortening by dragging back, stub repair next to Or/Nor/Xor/Xnor/Splitter/controlled-buffer pins), Add (single placement, then back to Edit). Not ported: SelectTool details,
  Text/Menu tools, keyboard modifiers, clipboard.
- Auto-tick: Simulate > Auto-Tick Frequency (0.25 Hz .. 2048 kHz plus a port-only "Custom...", stored per circuit as `simulationFrequency`, round-trips in `.circ`). Ticking runs on a simulation thread (`ui/ticker.rs`, like `Simulator.SimThread`: sub-ms waits spin, a backlog >50 ms is dropped); the UI shows deep snapshots (`Simulation::snapshot`) at <=60 fps from an idle-priority timer, and any action that needs the live state stops the thread, takes the simulation back and lets the timer restart it. About 657 kHz on the two-counter demo (release build, 2048 kHz requested); Java reaches ~640 kHz. Engine speed-ups: cached component ports (`Circuit::comp_ports`), O(1) `sync_components` fast path, no per-step clones.
- Preferences (File > Preferences): every tab/option of `PreferencesFrame` is listed with the Java labels; stored natively in `~/.config/logisim-evolution-rust/prefs.conf`. Options that take effect look normal (After adding component, Show ghosts, canvas background colour, the five value symbols); all others are disabled with an orange font until implemented. Software/FPGA tabs and the hotkey editor are not built.
- Tick rate display (`TickCounter`): Preferences > Window > Show tick rate draws the measured full cycles per second (Hz/kHz/MHz, 3 significant digits, `.500`-style DecimalFormat quirk kept) in the canvas corner while auto-ticking, in pink 28pt monospaced.
- Speed (release, half-ticks/s -> kHz of clock cycles; `crates/logisim-core/tests/bench_ticks.rs` vs `tools/golden/BenchTicks.java` on the same generated files): 3 comps 630-1190 vs Java 244; 50 counters 65.6 vs 32.1; 200 counters+gates (800 comps) 15.2 vs 6.8; 1000 counters+gates (4000 comps) 2.2 vs 0.7. Engine uses a cached port table, a fast Fx hasher for lookup maps that are never iterated (`fxmap.rs`) and no per-step clones.
- Real auto-tick comparison (`tools/golden/BenchAuto.java`: Java's own Simulator thread at 2048 kHz, rate from `TickCounter`, vs the port's simulation thread, same generated files, headless, 6 s after 2 s warm-up): 3 comps 620 vs 1025 kHz; 50 counters 26.4 vs 68.2; 800 comps 6.26 vs 15.6; 4,000 comps 0.63 vs 2.23.
- Register poker: with the Poke tool click a Register, type hex digits or use Up/Down (red box). Counter poker is ported (round 2); the RAM poker is not.
- Tool icons: ported painters for gates, plexers, arithmetic, flip-flops/register, RAM/ROM, LED, Button, DIP, 7-segment, hex digit, pull resistor, plus the shipped GIF/PNG icons (wiring). Round 2/3 added icons for Transistor, Transmission Gate, Image, Counter, and the circuit toolbar (add/up/down/appearance/remove); toolbar icons are drawn 3x and shown at 24 px with 2 px padding. Check `icons.rs` for the current list; a tool without an icon shows a text label.
- Base `Text` label (`std/text.rs`): real component (text, font, color, halign, valign; estimated bounds until the first paint, measured bounds after, selectable). Not ported: `FormulaText` (`$..$` formulas draw as plain text), in-canvas text editing (edit via the attribute table), theme-inverted text colour.

## Not started
Copy/paste, Splitter/Probe/Tunnel/Pull Resistor and all other
libraries (Arithmetic, rest of Memory, I/O, ...), Project/Options dialogs, preferences, printing/export, chronogram/log,
hex editor, Analyze, FPGA, VHDL/Verilog, i18n beyond English, dark theme switching.

## Next steps (in order; update as work lands)
1. Probe.
3. Rest of `std/memory` (Shift Register, Random), Arithmetic rest, I/O rest:
   each with golden sim vectors + render conformance, same recipe as the flip-flops.
4. Move gesture that drags attached wires (`MoveGesture`), Text tool, Select tool details.
5. Faithful undo/redo actions, Project/Options dialogs, preferences (theme, tick frequency).
6. Dark theme (`Theme::DARK`), HiDPI, printing/export image dialog.

Dev loop: `cargo test --workspace`; regenerate goldens with the tools in `tools/golden/`
(needs `src/build/libs/*-all.jar`: `cd src && ./gradlew shadowJar -x test`).

## Priority list for the RISC-V CPU use case (set by the user)
Target: run a a user's RISC-V CPU `.circ` (not built from the default template). Expected parts:
RAM/ROM (+ memory contents format, load image, hex editor), registers/counters, flip-flops, gates,
plexers (mux/demux/decoder), arithmetic (adder/comparator/shifter), tunnels/probes, tri-state
buffers, **subcircuits**, some I/O. Order: 1 RAM/ROM+MemContents, 2 Register/Counter,
3 Plexers (done: Mux/Demux/Decoder), 4 Arithmetic, 5 Tunnel/Probe, 6 Subcircuits, 7 Buffers/parity, 8 basic I/O,
9 engine indexing (DONE for load/propagate: version-keyed lookup tables for `Circuit::component` /
`is_connected`, indexed `WireRepair` steps; `tests/perf_scale.rs --ignored`: 30,000 components load in
0.26 s and first-propagate in 0.12 s in release builds; use `cargo run --release`).
Ask the user for the actual `.circ` to see which libraries it really loads.

- `Probe` (`std/wiring.rs`, with `Radix` = `RadixOption`): all radixes, classic and NewPins appearance, label/labelloc/facing,
  width follows the last value seen (shared `Cell`, like the Java attribute); sim goldens in `tests/golden/tty`
  (`probe=` entries compare bounds and value, ~660 steps); `samples/probe.circ`. Not ported: `ProbeShape` (dynamic
  appearance), the logger.

- External `.circ` libraries (`<lib desc="file#...">`, `file.rs`): the library file is loaded relative to the project's
  directory (`Loader.getFileFor`, nested libraries resolve against the library's own directory), its circuits are
  kept in `Project::lib_circuits` tagged with `Circuit::lib_key` (canonical path = `LibraryManager.findKnown`);
  `SubAttributes::lib` says which file an instance's circuit lives in, so a library circuit and an own circuit with the
  same name do not clash. Simulation, saving (the descriptor is re-computed relative to the saving directory,
  `LibraryManager.toRelative`), the explorer (a node per library) and Project > Load Library > Logisim-evolution
  Library work. Sim goldens `tests/golden/lib` (60 projects, name clash included), `library_files` tests.
  Not ported: reloading/unloading libraries, JAR libraries, `removeUnusedLibraries`/base-library promotion on load,
  a missing library file is reported (and its components kept as placeholders) instead of asking for a replacement.
- `Shift Register` (`std/shiftreg.rs`): classic and Evolution shapes, parallel load, all attributes; sim goldens
  `tests/golden/shreg` (200 circuits, 14,000 steps); `samples/shiftreg.circ`. Not ported: poker, logger, HDL.

- `pong.circ` (a game from GitHub): needs the LED matrix (`DotMatrix`), `Joystick` (drag with the Poke tool) and the
  `Buzzer` (drawn and wired, **no sound**), all in `std/dotmatrix.rs`. Custom subcircuit appearances now draw their
  `<appear>` shapes (rect/round rect/line/ellipse/polyline/polygon/text with stroke and fill colours) and read the
  anchor/port positions the way `AppearanceSvgReader.getLocation` does (centre of the element's box). The game runs
  identically to Java for 600 steps (clock, tick count, matrix contents: `golden_pong`), the main circuit renders
  within 0.8% differing pixels of the original painter (`pong_game` conformance), subcircuits within 1-3% (text
  anti-aliasing). Not ported: `Text` shape bounds, `DotMatrixShape`.

- Moving with connections (`connector.rs`, port of `tools.move`: `MoveGesture`, `Connector`, `SearchNode`,
  `AvoidanceMap`, `ConnectionData`): dragging a selection with the Edit tool now shortens, extends or re-routes the
  attached wires (A* on the 10-px grid, `java.util.PriorityQueue` sift order), shows the new wires in gray and the
  unmatched connections as dots while dragging, and applies everything as one undoable action on release
  (pref `moveKeepConnect`, default on). Sim-free golden `tests/golden/move` (150 circuits, 444 moves): 442+ identical.
  Not ported: Shift inverting the preference, the 10 s budget / background thread.

- Speed on `pong.circ` (6 subcircuit instances, 24-wide demux, 31x24 LED matrix; `tests/bench_pong.rs` ignored test,
  `worker_speed`, `tools/golden/BenchAutoMax`): before 32.8 kHz (Java 40-43), now 63.7 kHz plain loop / 65.4 kHz through
  the auto-tick worker vs Java 41.6 kHz. What changed: idle substates are skipped by the passes that walk the state tree
  (`Simulation::has_work`), events are routed without cloning per substate and drained under one borrow, the passes
  reuse their buffers, nets with more than 8 points are not copied point by point into the read cache,
  lookup tables use the Fx hasher, DotMatrix updates skip unchanged cells and do not allocate. The generated
  circuits of `bench_ticks` also got 5-10% faster (73.0 / 16.7 / 2.4 kHz).


## Added for the RISC-V CPU (2026-11-20)
- Memory images (`std/hexfile.rs`, port of `HexFile`/`HexFile$Reader/Writer`): the 11 formats (auto, raw, hex bytes/words
  plain or addressed, binary, escaped ASCII ...), headers, RLE, clipboard parse; golden `golden_hex` (1760 cases).
  Hex editor window (`memory_ui.rs`, Simulate > Edit Contents / Clear Contents / Load / Save Image): `HexView` caret,
  selection, copy/cut/paste, goto, live sync with the RAM.
- Arithmetic: Absolute, MinMax, SquareRoot, Exponentiator, BitAdder, BitFinder (golden `golden_arith2`, 150 random circuits),
  the whole Arithmetic library in Java order with icons. Counter and the arithmetic parts can now be placed from the tree.
- Random (`std/random.rs`, Xoshiro256++/SplitMix64): golden `golden_random` (seeded; seed 0 uses the clock like Java).
- Wire editing: `WiringTool` shortening and `checkForRepairs` (above), Shift inverts `moveKeepConnect` while dragging
  (press/release Shift refreshes the preview).
- Libraries: Unload Libraries dialog and right-click Unload / Reload on a loaded library (`unload_message`, `reload_library`).
  Not undoable (the undo stack snapshots the edited circuit only). Built-in libraries cannot be unloaded.
- Buzzer sound (`sound.rs`): the Java one-second looped buffer (`buzzer_samples`) is played through `aplay` or `pw-play`;
  silent when neither is installed (DEVIATION from `javax.sound`).

## Components and debugging, round 2 (2026-11-20)
- Transistor, Transmission Gate (`std/transistor.rs`, golden `golden_transistor`, 80 random circuits incl. all facings/types).
- PLA (`std/pla.rs`, `PlaTable` parse/format; golden `golden_pla`). The table editor is a text editor of the program
  (DEVIATION from `PlaTable.EditorDialog`); HDL generation not ported. POR (`std/por.rs`): wall-clock timer instead of
  the Swing timer (`Simulation::por_poll` + a UI poll), clicking it with Poke restarts the timer.
- Image (`std/image.rs`): data-URI / file sources, fit/stretch/cover scaling, PNG/JPEG/GIF through gdk-pixbuf in the
  Cairo layer (`Graphics::draw_image`), file chooser in the attribute table. The context-menu entries (reset size,
  optimize, make white transparent) are not ported (no Menu tool yet).
- Pin: `radix` and `appearance` attributes (classic/NewPins shapes, value drawing for every radix), saved/loaded like
  Java (a missing `appearance` loads classic, QUIRK kept as for Probe/Clock). Poke on multi-bit pins: click toggles the
  bit/digit under the pointer, typing digits (and `U`/`u`, the unknown character, on tristate pins) edits the digit at the red caret, caret moves
  down the digits (`PinPoker`). Decimal/float radix editing dialogs (`EditDecimal`/`EditFloat`) are not ported.
- Counter poker (`CounterPoker`: typed hex value, red box).
- Timing diagram (`log.rs` core + `logwin.rs`, Simulate > Timing diagram): `Model` (step / real-time / all clocked modes,
  coarse and fine, history limit, `Signal` RLE storage), `SignalInfo` (path through subcircuits, options for RAM
  addresses and Shift Register stages, radix), file logging (`LogThread` format). Window with Chronogram, Table,
  Signals, Options and File tabs. Recording happens on every propagation, also from the auto-tick thread.
  DEVIATIONS: one window with tabs instead of the Frame side panels, button-based signal selection instead of drag and
  drop, no clock-source dialogs (the first clock is used), Table lists one row per value change.

## Speed notes (2026-11-20, `perf` works: paranoid=1; build with `RUSTFLAGS="-C force-frame-pointers=yes"` for `--call-graph fp`)
Done: subcircuit states boxed (`children: BTreeMap<u32, Box<Simulation>>`, removed a 15% memmove), release `lto="fat"` +
`codegen-units=1`, DotMatrix grid as bytes. pong.circ 65.2 -> 83.9 kHz (Java 41.6).
Not done yet (profile of pong: set_column 13%, process_dirty_points 13%, BinaryHeap::pop 9%, set_port/propagate_component 6% each):
1. Replace the event `BinaryHeap` by a time-bucketed queue (must keep Java's ordering of equal-time events).
2. Cheaper net resolution: skip nets whose drivers did not change, single-driver nets without allocation.
3. Index components by array position instead of hashing ids (`Circuit::component` ~5%).
4. Fast paths for 1-bit AND/OR/NOT gates.
5. `panic=abort` (breaks the test harness; only for the binary profile).

### Verification against Java (round 3)
- Pixel diffs of 80 transistor/TG circuits (Java `GoldenPngBatch` vs `--export-png`): only AA noise
  after fixing `Connectivity.isValid` (was graying every wire) and `WireBundle.isBus` thickness.
- Timing-diagram Model: 2 golden sets (step + clock modes) match; REAL mode is nondeterministic, not compared.
- Stress test: 180 more random circuits (transistor, arithmetic, PLA, memory modes) match Java renders (AA only).
- Classic appearance: a generated file with every component set to `appearance=classic` (Register, Counter, Shift
  Register, Random, RAM, ROM, D/T/JK/SR flip-flops, Probe, Clock, Pin) matches Java; the evolution look matches too.
  Found and fixed a ROM quirk (absent `contents` resets the table to 8x8, see QUIRKS.md) and `MemState.isValidAddr`
  using the contents' own address width.
- Not compared against Java: Image chooser / PLA editor dialogs, log tabs other than Chronogram, decimal/float pin dialogs.
- Rectangular (IEC) gate shapes (the `gateShape` preference), the RAM poker and `DualRam` classic look are not ported/verified.
- Image chooser filter is case-insensitive like Java; the log window's chrono tab is titled "Timing diagram".

### Circuit toolbar (Design tab)
- `ToolboxToolbarModel` buttons added above the component search: add circuit, move up/down, edit appearance
  (disabled: appearance editor not ported), remove circuit. Move/remove actions also drive the Project menu.
  The VHDL button is omitted (VHDL not ported). NOTE: Set As Main is implemented (`EditorState.main`).

### Known differences from Java (found by comparison, not yet ported)
- Timing diagram window: Java has two tabs (Options, Timing diagram) with a separate "Signal Selection" dialog; Rust has five tabs (Chronogram/Table/Signals/Options/File). Java's Options also has clock source/discipline, "Store unlimited history", combo presets for time scale and gate delay, and no Apply button.
- PLA editor: Java is a grid (bit toggles, per-row remove, comments, Import/Export); Rust is a text box.

### Round 4 (a user's CPU file)
- Added Real-Time Clock (`std/rtc.rs`; 10 ms refresh via `Simulation::rtc_poll`, DEVIATION from the Swing timer),
  Do Not Connect, LED Bar (`DotMatrixAttributes.bar`, facing/height). Absolute, Min/Max, Square Root, Exponentiator,
  Bit Adder, Bit Finder, Joystick were already ported (arith2 goldens); older notes saying otherwise are stale.
- A large user-supplied circuit (7 circuits) uses only supported components now (RealTimeClock was the only gray box).
- A `.lsebdl` project bundle (zip with circuit/ and library/) must be unzipped by hand; direct open is not ported.
- Right-click (MenuTool): component popup with Delete, Show Attributes, RAM/ROM Edit/Clear/Load/Save, View <subcircuit>, and Delete/Cut/Copy Selection for a multi-selection. Rotate Left/Right and the Project-explorer popups are not ported.
- Speed for big circuits (a user's CPU): `Circuit::paint_hiding` now skips wires/components outside the clip and counts
  junction points once per paint (was O(points x components): 3.1 s -> 0.9 s for RV64RCIcorepriv); mouse motion only
  repaints for tools that draw at the pointer (Add, Wiring, drags).
- Canvas scroll size follows the viewed substate's circuit (was the edited circuit's: a big subcircuit entered via Go Into State could only be scrolled part way).

## Telnet

`std.io.Telnet` ported (std/telnet.rs), socket test in tests/telnet.rs. Listens on all interfaces like Java. Not run side by side against Java's socket behaviour. Real-Time Clocks inside subcircuits now keep ticking.

## Windows build

Cross-compiled with ~/win-cross (llvm-mingw + MSYS2 clang64 GTK4): `bash ~/win-cross/scripts/build.sh`, then `scripts/bundle.py`. Output `dist/logisim-windows.zip`. Never run on Windows or Wine.

## Simulator speed work (8 December 2026)

Time-bucket event queue, id-indexed component tables, per-wire connection indexes, parent-chain event routing, removed duplicate value cache. Value traces over 89 circuits identical before/after (tests/trace.rs). `tools/pgo-build.sh` makes the profile-guided Linux binary. Pre-change sources: ~/logirust-backup-preopt.

## Fast simulation mode (2026-12-08, approved deviation, off by default)
- `logisim-core/src/fastsim.rs` (`FastSim`): flattens a settled `Simulation` (subcircuits, splitters, tunnels, pulls,
  reusing the faithful engine's bus/thread structure) into dense nets, compiles components to ops that call the `std`
  logic, evaluates without gate delays in topological order with dirty flags; combinational loops iterate up to
  `simlimit`; sequential parts sample together at the end of each settle round. `FastSim::new` refuses (with a reason)
  circuits that oscillate at start (Power-On Reset supported since 2026-12-12); everything else in the ported libraries is supported,
  Real-Time Clocks included (10 ms refresh). State moves through `load(&Simulation)` / `store(&mut Simulation)`.
- Verification `tests/fastsim_compare.rs`: settled values after every half tick (every port and wire end of every
  instance, register/flip-flop state, RAM, TTY), with random pin pokes, also through store/poke/load. 4,507 sample and
  golden circuits agree, 3 random golden circuits differ by timing (QUIRKS.md "Fast simulation mode"), 227 oscillate in
  the accurate engine at start (not compared); the private the large CPU benchmark circuit (not included) (RTCs removed) agrees over 6,000 half ticks,
  golden pong.circ over 3,000.
- Speed (release, `bench_cpu`/`bench_pong` `*_fast`): the large CPU benchmark circuit (not included) 57-60 -> 247-258 kHz (about 4.3x), golden pong.circ 91.9 -> 408 kHz (about 4.4x).
- Telnet (2026-12-09): supported in fast mode (shared per-port servers, `received` polling, `telnet_pending`,
  bookkeeping carried by `store`/`load`). Tests: `telnet_matches_accurate_tick_by_tick` (synthetic part, random
  pokes and received bytes, values + buffer + sent bytes every half tick), `telnet_socket_in_fast_mode` (real
  socket), ignored `telnet_cpu_fast_matches_accurate` (private the CPU-with-Telnet benchmark circuit (not included), same bytes injected into both
  engines, 60,000 half ticks, all agree). In that file the Telnet parts' CLK/WR/RD/IN are unconnected, so only AVAIL
  reacts and nothing is sent on 4000. Speed (`bench_cpu telnet_cpu*`, real sockets): 20.3 kHz accurate, 196 kHz fast.
- Not wired into the UI yet (`ticker.rs` integration is a few lines: build `FastSim` after the first propagate, tick it,
  `store` before each snapshot and when the worker stops).

## Fast mode (8 December 2026)

Simulate > Fast mode (approximate timing) runs auto-tick on `FastSim` (precompiled, same delays as Java, port extension, off by default; 2026-12-10: the large CPU benchmark circuit (not included) 58 kHz accurate, 333 kHz fast; CPU with Telnet 20 and 237 kHz). the large CPU benchmark circuit (not included) in the app: 54 kHz accurate, 252 kHz fast. Refuses circuits that oscillate at start (POR supported since 2026-12-12) (Telnet supported since 2026-12-09) (falls back, reason on stderr). Compared with the accurate engine in tests/fastsim_compare.rs and fastsim_components.rs (256 component configurations, no differences). No differences left in the compare suite. `tools/check.sh` is the standard check, see TESTING.md.

## Memory poker (8 December 2026)

Poke tool on RAM/ROM (`MemPoker`, memory_ui.rs): click a cell to edit it with hex digits, space/Enter/Backspace/arrows move, Delete clears the cell, R clears the memory; a click outside the cells scrolls the view (address poker). Red box like Java. Test `poke_tool_edits_ram_cells`. Not yet compared with Java's window pixel by pixel. Still missing: the format dialog's Decoded/Original/Preview tabs, Dual Port RAM, memory startup unknown/random, chip select.

Fast mode warning: when fast mode is ticked but the circuit has parts it cannot run (anything FastSim refuses), a two-line box on the canvas says so and names the part; the normal engine keeps running (ticker.rs fast_note, canvas.rs).

## 2026-12-10
- Clicking: subcircuits are hit only on the shapes of their appearance (`CircuitAppearance.contains`), and overlapping
  components resolve to the first added, as in Java (it used to be the last, so a large appearance swallowed clicks).
  A left click selects everything under the cursor. Checked point by point against Java (`tests/hit.rs`,
  `tools/golden/GoldenHit.java`). Text shapes use estimated font metrics (interim).
- Custom appearances now read and draw `path` curves (their bounds were missing before).
- Telnet checked end to end over real sockets against Java (`tests/telnet_echo.rs`).
- Fast mode now uses the accurate engine's component delays. With the CPU's program loaded it used to latch an error on the
  instruction bus and never read Telnet input; it now agrees with the accurate engine (lockstep check:
  `TELNET_IMG=<program> cargo test --release -p logisim-core --test fastsim_compare telnet_cpu -- --ignored`).
- Floating Point Arithmetic library (`#FPArithmetic`, 18 components, `std/fparith.rs`): values and delays match Java on
  10,904 vectors, pins and bounds and save/load too (`tests/fp.rs`, `tools/golden/GoldenFp.java`). No VHDL.
- 2026-12-10: each circuit keeps its simulation state (RAM, registers) while another one is edited. The hex editor draws
  only the visible rows, so large memories show their bytes; it closes when you switch circuits. Added Simulate >
  Assembly viewer (`gui.menu.AssemblyWindow`: `.lss` listing, highlights the line at a labeled register's value);
  "Set on top" is not ported.

## Native compiled mode (11 December 2026)

Simulate > Native compiled mode: fast mode with its propagate loop, nets, splitter threads, event
wheel and the common components (pins, ports, clocks, gates, NOT/buffers, controlled buffers,
muxes, decoders/demultiplexers, bit extenders, registers, flip-flops, adders, subtractors,
shifters, defined comparator cases) in C
(`fastsim/native.rs`, `native_rt.c`, `native_nets.c`, `native_ops.c`, `native_loop.c`); other
components call back into `eval_op`. Compiled once per process with the system C compiler
(~0.6 s), on the simulation worker thread; falls back to fast mode with the canvas note if that
fails. 2026-12-11 on this machine, idle (no program): CPU with Telnet ~220 kHz fast, ~410 kHz
native; the large CPU benchmark circuit (not included) ~330 kHz fast, ~570 kHz native. Running the test program (`CPU_IMG`, see
TESTING.md): ~63 kHz native with Telnet, ~166 kHz the large CPU benchmark circuit (not included). Tried and dropped (no gain): C
generated per circuit with constant tables, gcc PGO on the C, `-fstrict-aliasing`. Verified in tests/fastsim_compare.rs (`native_*`: samples and
goldens, pong, CPU, Telnet tick by tick and over a socket, CPU+Telnet lockstep with
`TELNET_IMG`) and tests/telnet_echo.rs (`echo_matches_java_in_native_mode`). Engine changes for
both modes: timing wheel instead of a BTreeMap, no allocation per gate/mux/adder evaluation.

## RGB Video and Buffered RGB Video (11 December 2026)

- **RGB Video** (`std.io.Video` -> `std/video.rs`) ported: all attributes (cursor, reset, 10 colour models,
  resolution presets/Custom, width, height, scale), ends RST/CLK/WE/X/Y/DATA, propagate (edge write, sync/async
  reset), drawing (scaled picture, cursor, pins, clock), tool tips, icon, load/save, toolbox, attribute table.
  Golden-verified from the jar (`tools/golden/GoldenVideo.java` -> `tests/golden/video/`): colour models over every
  pixel value, geometry/visible attributes/tool tips of 48 random videos, the Java writer's output, and 120 random
  circuits x 90 steps of simulation including attribute edits (`golden_sim.rs` `golden_video`). Render compared with
  Java (`render_conformance.rs` `video`, 0.04 % pixels differ).
- **Buffered RGB Video**: PORT EXTENSION (PLAN-UI.md section 8). `.circ` files that use it **do not open in Logisim
  Evolution**. Unit tests: `tests/buffered_video.rs`.
- Both run in fast mode and native mode (native calls back into the Rust kernel); `fastsim_components` has 42 Video
  cases and `fastsim_compare` covers the 120 golden circuits; all agree with the accurate engine.
- Drawing: the picture lives in `gfx::PixelImage` (copy-on-write 16-row bands), the Cairo backend keeps a surface
  per picture and re-uploads only changed bands. 1024x768 at scale 1 (`video_render.rs` bench, release): about
  125 us per redraw when unchanged or one pixel changed, 0.3-0.35 ms when every band changed, 1.5 ms on first
  paint; a simulation snapshot costs about 1 us.
- Engine fix found on the way: attribute edits keep the wire state like Java (QUIRKS.md "Engine: attribute edits keep
  the wire state").
- Samples: `samples/video_demo.circ`, `samples/buffered_video_demo.circ` (counters drive X/Y/DATA; the buffered one
  uses a T flip-flop to exchange its DRAW and SHOW buffers at the end of each frame).

## Canvas tool tips (11 December 2026)

- Hovering a component shows its tool tip like Java (`Canvas.getToolTipText`, preference "Show Component Tips",
  `componentTips`, default on): the pointer is unzoomed (`Math.round(x / zoom)`), snapped to the grid, and the
  first component containing it whose `ToolTipMaker` gives a non-null tip wins. Works under zoom/scroll and while
  viewing a substate (the viewed circuit is used). Model in `logisim-core/src/tooltip.rs` (`Circuit::tool_tip`,
  every `Port.setToolTip` of the ported factories, `SubcircuitFactory` pin labels and circuit-name default,
  `Splitter.getToolTip`, `Video.getToolTip`); UI in `canvas.rs` (`tool_tip_at`, `connect_query_tooltip`).
- Golden: `tools/golden/GoldenTips.java` -> `tests/golden/tips/` (1,745 circuits: every ported factory with each
  attribute varied alone over sampled values plus 6 random combinations each, splitter bit maps x 4 facings,
  subcircuits of both default appearances x 4 facings with labelled/unlabelled pins, overlapping pairs; 11,080
  queries at every end, every snapped end and the bounds centre); all match (`tests/tooltips.rs`).
  Buffered RGB Video tips (port extension texts) are unit-tested there.
- Fixes found on the way: Splitter and RGB Video hit tests now use `AbstractComponent.contains`'s 1-pixel margin;
  the Priority Encoder `select` attribute accepts 1..8 on load like Java (was 1..5, the key-configurator range).
- Not covered (not ported, so they load as inert boxes without tips): NE555 (its port tips are dead code in Java:
  `getInstanceFeature` returns a formula tip for the whole body), DualRAM, RGBLED, PortIO, ReptarLB, MatrixKeypad,
  TTL chips, BFH converters, Switch, TwoWaySwitch, TWOPINLED, PlaRom, Digital Oscilloscope.
- Known loader divergence seen while making the golden (not fixed here): Java's `XmlReader.ensureLogisimCompatibility`
  renames component/circuit labels that are not valid VHDL identifiers on load (e.g. "data in" ->
  "data_in_<random 8 hex>"); the Rust loader keeps them. The golden avoids such labels.
