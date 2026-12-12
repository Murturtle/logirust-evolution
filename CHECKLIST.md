# Logisim Evolution: user-visible feature checklist

Source: `src/src/main/java/com/cburch/logisim/` and `com/cburch/draw/`; display strings from
`src/src/main/resources/resources/logisim/strings/`. Items marked (SoC) or (HDL) are undecided or future scope per AGENTS.md.

Legend: `[x]` done (ported and compared with Java or documented in STATUS.md), `[~]` partly ported (see STATUS.md "Known differences"), `[ ]` not done.
Updated 2026-11-20 by checking STATUS.md and the code; progress: 85 of 302 done, 22 partial.

## Components: Wiring library

- [x] Wire (direction, length, bus width display position)
- [x] Splitter (bit widths, fan out, spacing, appearance left/center/right/legacy, bit distribution)
- [x] Pin (input/output, bit width, tristate, pull behavior)
- [x] Probe (shows value of connected wire)
- [x] Tunnel (named wire connection, label, facing, font)
- [x] Pull Resistor
- [x] Clock (high and low duration)
- [x] Power On Reset
- [x] Constant (value, bit width, appearance)
- [x] Power
- [x] Ground
- [x] Do not connect
- [x] Transistor
- [x] Transmission Gate
- [x] Bit Extender

## Components: Gates library

- [x] NOT Gate
- [x] Buffer
- [x] AND, OR, NAND, NOR Gates
- [x] XOR and XNOR Gates (multiple-input behavior: odd count or exactly one input on)
- [x] Odd Parity and Even Parity gates
- [x] Controlled Buffer and Controlled Inverter (control line left or right-handed)
- [x] PLA (AND/OR program, bit width in and out, editor)
- [ ] Gate attributes: number of inputs, gate size (narrow/medium/wide), output value, negated pins

## Components: Plexers library

- [x] Multiplexer and Demultiplexer
- [x] Decoder
- [x] Priority Encoder
- [x] Bit Selector
- [x] Plexer attributes: select bits, include enable, three-state, disabled output (floating/zero)

## Components: Arithmetic library

- [x] Adder (carry in and out)
- [x] Subtractor (borrow in and out)
- [x] Multiplier (signed/unsigned, carry in, upper product bits)
- [x] Divider (dividend upper/lower, remainder)
- [x] Negator (two's complement)
- [x] Exponentiator
- [x] Square Root (radicand upper/lower, remainder)
- [x] Absolute (overflow at minimum value)
- [x] Comparator (two's complement or unsigned; equal, greater, less)
- [x] Minimum and Maximum
- [x] Shifter (logical left/right, arithmetic right, rotate left/right)
- [x] Bit Adder (counts 1 bits)
- [x] Bit Finder (highest/lowest-order bit; present and index outputs)

## Components: Floating Point Arithmetic library

- [ ] Floating Point Constant
- [ ] Floating Point Adder, Subtractor, Multiplier (multiply or fused multiply-add), Divider
- [ ] Floating Point Negator, Absolute, Square Root, Comparator, Minimum and Maximum
- [ ] Floating Point Exponentiator (arbitrary base, exponential, exponential minus one)
- [ ] Floating Point Logarithm (natural, log10, natural of input+1, arbitrary base)
- [ ] Floating Point Round
- [ ] Floating Point Trigonometry (standard, inverse, hyperbolic)
- [ ] Floating Point Classificator (zero, subnormal, normal, infinite, NaN, negative)
- [ ] Floating Point Converter (input and output sizes)
- [ ] Floating Point to Integer (truncate, round up/down, nearest, ties to even)
- [ ] Integer to Floating Point

## Components: Memory library

- [x] D, T, J-K and S-R Flip-Flops
- [x] Register
- [x] Counter (action on overflow)
- [x] Shift Register
- [x] Random Generator
- [~] RAM, ROM (Poke tool edits cells in place: `MemPoker`), Dual Port RAM not ported
- [~] Memory contents editor, clear contents, load and save memory image
- [ ] Memory startup option: unknown/random state instead of 0
- [ ] Memory chip select input (0 disables component)

## Components: Input/Output library

- [x] Button (active on press or passive on press)
- [x] DIP Switch
- [x] Joystick
- [x] Keyboard (buffer length, available/clear/clock/read-enable pins)
- [x] LED and LED Bar
- [ ] RGB LED
- [x] 7-Segment Display and Hex Digit Display
- [x] LED Matrix (rows, columns, driving mode)
- [ ] Matrix Keypad (raw or Pmod KYPD mode, normal or large)
- [ ] TTY (rows, columns, clear/clock/write-enable pins)
- [ ] Port I/O (number of pins; inputs, outputs, or I/O with single or per-bit enable)
- [ ] Reptar Local Bus
- [x] Telnet (protocol mode, port)
- [x] Real-Time Clock (seconds or milliseconds; epoch types)
- [x] RGB Video (resolution, color model, reset behavior, custom)
- [x] Video component (RGB Video tool)
- [ ] IO colors (on, off, background) and Active On High? attribute

## Components: Input/Output Extra library

- [ ] Switch and Two-Way Switch
- [ ] Buzzer
- [ ] Slider
- [ ] Digital oscilloscope
- [ ] PLA ROM (contents editor)
- [ ] 2-Pin LED
- [ ] NE555 timer (astable or monostable)
- [ ] Programmable generator (commented out in source: not available)

## Components: Base library (labels and images)

- [x] Label (text, font, color, horizontal and vertical alignment)
- [~] Image (source file, location, width, height, scale mode fit/stretch/crop)
- [ ] Image license and source/author attributes
- [~] Image: optimize size, reset to original size, make outer background transparent

## Components: TTL 74xx chips (85 chips, grouped by function)

- [ ] Gates and inverters (31): 7400, 7402, 7404, 7405, 7408, 7410, 7411, 7413, 7414, 7418, 7419, 7420, 7421, 7424, 7427, 7430, 7432, 7434, 7436, 7438, 7451, 7454, 7458, 7464, 7486, 744075, 747266, 74266, 74132
- [ ] Flip-flops and latches (8): 7474, 7476, 74107, 74175, 74273, 74374, 74377, 74259
- [ ] Shift registers and register files (10): 74164, 74165, 74166, 74173, 74194, 74299, 74594, 74595, 744094, 74670
- [ ] Counters and timers (11): 7493, 74123, 74161, 74163, 74190, 74192, 74193, 74390, 74393, 744017, 744060
- [ ] Decoders, multiplexers, encoders (12): 7442, 7443, 7444, 7447, 74138, 74139, 74148, 74151, 74153, 74157, 74158, 74257
- [ ] Bus buffers and transceivers (8): 74125, 74240, 74241, 74244, 74245, 74365, 74541, 74640
- [ ] Arithmetic and comparators (7): 7485, 7487, 74181, 74182, 74283, 74381, 74688
- [ ] TTL attributes: Enable Vcc and Gnd ports, show internal structure

## Components: BFH, HDL-IP, TCL libraries

- [ ] Binary to BCD converter
- [ ] BCD to seven segment decoder
- [ ] VHDL Entity component (content, import and export VHDL) (HDL)
- [ ] BLIF Component (HDL)
- [ ] TCL REDS console
- [ ] TCL generic component (content file, VHDL interface)

## Components: System On a Chip library (SoC, scope undecided)

- [ ] Risc V IM and Nios2 CPU simulators
- [ ] SoC bus, memory simulator, parallel I/O expander, VGA screen, DMA engine, JTAG UART
- [ ] Show memory map and bus transaction trace windows
- [ ] Insert bus transaction manually
- [ ] Read ELF file, show loaded program, open assembler and disassembler
- [ ] Show CPU state and breakpoints

## Tools

- [x] Select Tool (click, drag to move, rubber-band selection)
- [x] Edit Tool (edit selection and add wires)
- [x] Wiring Tool (add wires, auto-route)
- [x] Poke Tool (change values within circuit)
- [x] Menu Tool (open component menus)
- [x] Text Tool (add or edit text)
- [x] Add Tool (place any library component)
- [ ] Matrix placer (place a labeled matrix of components)
- [ ] Move with connection avoidance (keep connections while moving)
- [ ] Wire repair (add wire, add wires, shorten wire)
- [ ] Keyboard attribute entry while placing (bit width, numeric, direction)
- [ ] Rotate Left, Rotate Right, Change Selection Facing
- [ ] Show Attributes and Delete on a component
- [~] Copy, cut, paste, duplicate, delete selection
- [ ] Auto-label hotkeys (edit label, toggle/set/reset visibility, self-numbered sequence)
- [ ] Toolbar editing: add tool, separators, move, remove

## Canvas and view

- [~] Zoom in, zoom out, fit to screen, 100% (reset), zoom slider
- [ ] Zoom on circuit open (fit or last used)
- [x] Grid display toggle and grid colors
- [ ] Canvas, component, and icon colors
- [ ] Recenter viewport on middle-mouse double-click
- [ ] Component tips and tool tips (Ctrl+F1)
- [ ] Attribute halo, anti-aliasing, ghost preview while adding
- [~] Pin appearance (small, medium, big, bigger dot)
- [~] Gate shape (DIN 40700, rectangular, shaped)
- [~] Fixed-size named circuit boxes
- [x] Attribute table for selected component or circuit
- [x] Toolbox with filter field
- [x] Project explorer (library and circuit tree)
- [ ] Unified header bar and sidebar toggle

## Appearance editor

- [~] Edit Circuit Appearance and switch layout/appearance views
- [ ] Shapes: line, oval, polygon, polyline, rectangle, rounded rectangle, text, image, curve
- [ ] Paint type (border and fill, fill only, border only), pen color and width, fill color
- [ ] Font, horizontal and vertical alignment, corner radius
- [ ] Add, move, and delete handles on shapes
- [ ] Align (left, center, right, top, middle, bottom, baseline)
- [ ] Raise, lower, reorder shapes; inline text editing
- [ ] Cut, copy, paste, duplicate in appearance editor
- [ ] Show State tool
- [~] Revert appearance and reset to default appearance
- [ ] Default appearance source setting and layout thumbnails

## Edit menu

- [x] Undo and Redo (with action name)
- [ ] Undo History and Redo History submenus, Clear History
- [~] Cut, Copy, Paste, Delete, Duplicate, Select All
- [ ] Raise Selection, Lower Selection, Raise To Top, Lower To Bottom
- [ ] Add Vertex and Remove Vertex (curve control points)

## File menu

- [~] New, Open, Open Recent, Close, Save, Save As
- [ ] Merge (merge a circuit file into the project)
- [ ] Export Image, Print
- [ ] Export project bundle and extract and run project
- [x] Preferences
- [x] Exit

## Project menu

- [x] Add Circuit, Remove Circuit, Move Circuit Up/Down, Set As Main Circuit
- [ ] Add VHDL Entity, Import VHDL Entity, Import Verilog, Edit VHDL Code (HDL)
- [ ] Edit Layout, Edit Appearance, toggle views, revert appearance
- [ ] Analyze Circuit and Get Circuit Statistics
- [ ] Export Circuit
- [~] Project Options
- [ ] Load Libraries: Built-in, JAR, and Logisim-evolution library file
- [ ] Load, Reload, Unload Library and Unload Libraries

## Simulate menu

- [~] Auto-Propagate and Single-Step Propagation
- [x] Reset Simulation
- [x] Auto-Tick Enabled and Auto-Tick Frequency submenu
- [x] Manual Tick Half Cycle and Manual Tick Full Cycle
- [x] Go In To State and Go Out To State
- [ ] Test Vector window
- [x] Timing diagram window
- [ ] Assembly viewer
- [ ] VHDL Simulation Enabled and Restart VHDL simulator (HDL)

## FPGA menu and windows

- [ ] FPGA Board Editor (create, load, save board definitions)
- [ ] FPGA Commander: synthesize and download, generate HDL only, download only
- [ ] Select target board, toplevel circuit, and design suite (Vivado, Intel/Altera, OpenFPGALoader)
- [ ] Map components to board I/O and relabel or annotate components
- [ ] Clock settings (frequency, pre-divider, pre-multiplier, divider)
- [ ] Design rule check and reports
- [ ] LED/RGB array and seven-segment scanning definitions
- [ ] 31 built-in board definitions and external board XML loading
- [ ] Download progress, abort, JTAG cable selection, flash write

## Window menu

- [ ] List of open project windows
- [~] Preferences, Project Options, Hex Editor windows
- [ ] Timing diagram, Test Vector, and Assembly windows per project

## Help menu

- [ ] About, User's Guide, Library Reference, Tutorial
- [ ] Find Action (search menus and actions)
- [ ] Project website

## Context menus

- [~] Canvas context menu with edit actions
- [~] Component context menu (show attributes, rotate, delete, view subcircuit)
- [ ] Project explorer context menu (circuit and library actions)

## Analyze (combinational analysis)

- [ ] Inputs and Outputs tab (choose variables)
- [ ] Table tab: truth table, collapse duplicate rows, show all rows, zoom
- [ ] Import and export truth table (CSV or TXT, separator and quote selection)
- [ ] Expression tab (notations: logical, alternative logical, mathematical, programming bits or booleans)
- [ ] Minimized tab (sum of products or product of sums)
- [ ] Optimize minterms and maxterms (progress and long-run warning)
- [ ] Set As Expression
- [ ] Karnaugh map view (lined or numbered style, group selection)
- [ ] Build Circuit (NAND-only and two-input-only options, destination project, replace circuit)
- [ ] Export TeX document

## Statistics, print, export

- [ ] Circuit statistics dialog (simple, unique, recursive counts per library)
- [ ] Print circuits (scale, rotate to fit, header, printer view)
- [ ] Export image to PNG, JPEG, GIF, SVG
- [ ] Export to TikZ (.tex) and WaveDrom (.json)
- [ ] Export Subcircuit dialog (exported name, dependencies)

## Test vector window

- [ ] Load vector file, run, stop, reset
- [ ] Per-row pass/fail with expected values
- [ ] Combinational and sequential test steps
- [ ] Errors with file, line, set, and sequence location

## Hex editor

- [x] Open and save memory image
- [x] Formats: v2.0 raw, v3.0 hex, plain, addressed, ASCII with escapes, binary big/little-endian
- [ ] Format dialog with Decoded, Original, and Preview tabs
- [x] Address field and Go to address
- [x] Cell editing, selection, copy, cut, paste with size checks

## Timing diagram (log window)

- [~] Signal selection: add or remove, expand buses, display format per bus
- [ ] Clock and time selection (frequency)
- [x] Table view of recent values with radix
- [x] Time scale and gate delay
- [x] Logging mode: stop-motion, real-time, clocked
- [ ] Coarse or fine-grained capture, clock discipline (rising, falling, both, high, low)
- [x] History limit
- [x] File output: enable, overwrite or append, header line
- [ ] Export as image and print

## Chronogram (timing diagram from file)

- [ ] Load input file with sysclk and signal values
- [ ] Left panel signal list and formats
- [ ] Real-time status and export

## Simulation

- [x] Signal propagation through circuit
- [x] Manual tick and auto-tick with selectable frequency
- [ ] Single-step propagation with changed-signal count message
- [x] Reset simulation (memory and component state)
- [x] Oscillation detection with iteration limit
- [x] Gate output when undefined (ignore or error)
- [ ] Noise on component delays
- [x] Bus width error highlighting
- [~] Pokes on pins, registers, memory, counters, flip-flops, buttons, DIP switches
- [ ] Simulation halted message on internal error
- [ ] Simulation state tree (active simulations, go in and out, show state dialog)
- [~] Toolbar status: running, paused, oscillating; tick rate display
- [ ] Simulation event queue choice (experimental)
- [ ] VHDL simulation (external simulator) (HDL)

## Preferences dialog (tabs)

- [ ] Template: plain, empty, or user template; remove unused libraries on save
- [ ] International: language and gate shape
- [ ] Window: fonts, system light/dark theme, editor theme, toolbar location, zoom factor
- [ ] Window: tick rate, unified header bar, circuit open zoom, double-Shift Find Action
- [ ] Layout: behavior after adding component, ghosts, tips, halo, anti-aliasing
- [ ] Layout: keep connections while moving, fixed-size boxes, pin appearance, IO shapes
- [ ] Simulation: true, false, error, unknown, bus, stroke colors; color blind palette
- [ ] Simulation: value characters, Karnaugh map colors, clock frequency color
- [ ] Experimental: graphics acceleration, simulation event queue
- [ ] Software: FPGA design suite paths
- [ ] FPGA: external board list
- [ ] Hotkeys: menu and context hotkeys, orientation keys, reset to defaults
- [ ] Autosave: enable and interval

## Project Options dialog (tabs)

- [ ] Simulation: gate output when undefined, memory startup, oscillation limit, randomness
- [ ] Toolbar: toolbar tools and separators
- [ ] Mouse: mouse button and modifier mappings
- [ ] Reset all settings to template defaults

## Find Action

- [ ] Omni search dialog over menus, tools, and actions
- [ ] Fuzzy matching

## Command-line options

- [ ] `--help`, `--version`, `--no-splash`
- [ ] `--load`, `--load-lib`, `--save`, `--toplevel-circuit`, `--substitute`
- [ ] `--geometry`, `--locale`, `--clear-prefs`, `--user-template`, `--new-file-format`, `--gates`
- [ ] `--tty` headless output: table, binary, hex, CSV, tabbed, speed, tty, halt, stats
- [ ] `--test-vector`, `--test-circuit`, `--test-fpga`, `--fpga-cable`

## File formats and file IO

- [~] Read and write .circ project files (XML, byte-compatible)
- [ ] Read older file formats on load
- [ ] Merge circuits from another file (replace, rename, or skip name conflicts)
- [ ] Save-with-extension prompt, overwrite confirmation
- [ ] Drag-and-drop open of non-project files (extension warning)
- [ ] Recent projects list
- [ ] Load built-in, JAR (class name entry), and Logisim library files
- [ ] Locate missing library file dialog
- [ ] Circular reference errors on libraries and subcircuits
- [ ] Autosave writing and autosave recovery prompt (load or discard)
- [ ] Project template loading
- [ ] PLA program import and export
- [~] Memory image load and save (RAM/ROM)
- [ ] Truth table import and export (CSV, TXT, TeX)
- [ ] TCL file loading (TCL generic)
- [ ] ELF and LSS file loading for SoC and assembler (SoC)
- [ ] Verilog import through Yosys (HDL)
- [ ] VHDL import and export (HDL)

## Project bundle

- [ ] Export project bundle (.lsebdl) with libraries and README.md
- [ ] README.md editor (name, author, keywords, description)
- [ ] Import project bundle and choose extraction directory

## Dialogs and messages

- [x] Unsaved-changes confirmation on close and quit (also New and Open)
- [ ] Open already-open file (cancel, lose changes, new window)
- [ ] Clear history and circuit removal confirmations
- [~] Circuit name dialog (duplicate name and keyword checks)
- [ ] Error dialogs for file load, save, print, invalid attribute values

## Localization

- [x] English UI strings
- [ ] Translated strings: German, Greek, Spanish, French, Italian, Japanese, Dutch, Polish, Portuguese, Russian, Turkish, Chinese
- [ ] Language selection in International preferences

## Startup, About

- [ ] Splash screen
- [ ] About dialog and credits
