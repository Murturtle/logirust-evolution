# Logisim Evolution -> Rust port: UI plan (draft 1)

Source: `src/` (shallow clone of logisim-evolution, master). Target: Linux/Ubuntu.

## 1. What the source looks like

- 1,276 Java files, ~242k lines. 670 files touch Swing/AWT.
- `gui/` is ~46k lines (the UI proper): main 9.7k, generic 6.7k, log 5.4k, menu 4.5k,
  icons 3.1k, opts 1.4k, prefs 2.5k, hex 2.6k, appear 2.6k, start 2.6k, chrono 1.8k,
  search 1.6k, test 1.4k. `analyze/` (12.9k, Karnaugh/truth-table UI), `fpga/` (21.7k)
  and `std/` (71.8k, component libs that also paint via Graphics2D) have UI too.
- Default look & feel is **FlatLaf IntelliJ** (not Swing Metal). Other themes: Metal, Nimbus,
  Nimrod, FlatLaf dark/light variants, follow-system-theme. Theme colours are stored per theme.
- Most used widgets: JPanel, JLabel, JButton, JScrollPane, JFrame, JFileChooser, JMenuItem,
  JTextField, JPopupMenu, JComboBox, JDialog, JCheckBox, JList, JTextArea, JTable, JOptionPane,
  JTabbedPane, JTree, JSlider, JProgressBar, split panes, RSyntaxTextArea (HDL editor).
- Drawing: 189 files use `Graphics2D` directly; also `TextLayout`, `Path2D`, `AffineTransform`,
  `BufferedImage`, plus printing (`java.awt.print`), DnD/clipboard (`datatransfer`).
- Main window layout (`gui/main/Frame.java`): left column = toolbox/explorer tree (top) +
  attribute table & zoom (bottom); right = canvas, optional HDL editor, optional VHDL console;
  nested split panes with persisted fractions; unified header bar; toolbars; menu bar.

## 2. The core parity problem

"Same logic, even quirks" has two layers:

1. **Model/logic** (circuit, data, comp, std, file format, simulation): UI-independent, can be
   ported 1:1. Needs to come first or in parallel since the UI is a view onto it.
2. **Rendering of the canvas**: components paint themselves with Graphics2D in `std/`. Pixel-level
   quirks (stroke joins, anti-aliasing, text metrics, font fallback) live here. The Rust side needs
   a **Graphics2D-compatible drawing abstraction** that every component paints through, so that
   component ports stay line-by-line translations.

So the UI port is really: (a) a `Graphics2D`-like trait + a software/GPU backend, (b) a
widget layer replacing Swing, (c) the Logisim-specific panels built on top.

## 3. Toolkit options (decision needed)

| Option | Pros | Cons |
|---|---|---|
| **egui** (immediate mode) | Pure Rust, easy custom painting, quick progress, cross-platform | Not Swing-like; trees/tables/docking/menus need extra work; text input quirks |
| **iced** | Elm-style, pure Rust, good theming | Younger widget set, custom canvas ok, no native menus/dialogs |
| **GTK4 (gtk-rs)** | Real native Ubuntu widgets, menus, file chooser, tree/table, printing, DnD, clipboard, accessibility | Needs system libs; look differs from FlatLaf unless themed with CSS; C dependency |
| **Slint** | Declarative, themable, small | Licensing (GPL/commercial/royalty-free), custom canvas more limited |
| **Custom widget layer on wgpu/tiny-skia + winit** | Exact control, FlatLaf look reproducible, Graphics2D semantics owned by us | Largest effort: text input, IME, a11y, file dialogs all hand-built |

Recommendation: **GTK4 for windows/menus/dialogs/trees/tables/file choosers, with a custom canvas
drawn via a `Graphics2D`-compatible layer on top of `tiny-skia` (CPU) or Cairo.** Reasons: Linux-only
target removes the portability argument against GTK; Logisim's UI is widget-heavy (menus, trees,
tables, dialogs, printing, DnD) so reimplementing those is the biggest risk; and the canvas is the
only part where pixel parity matters. Style with CSS to approximate FlatLaf IntelliJ (light/dark).
Alternative if you want zero system C libs: egui + custom Graphics2D layer.

## 4. Proposed UI porting order (feature by feature)

0. Workspace + crates: `logisim-core` (model, no UI), `logisim-gfx` (Graphics2D-like API),
   `logisim-ui` (widgets/panels), `logisim` (bin). Golden-test harness (see §6).
1. Graphics layer: stroke/fill/clip/transform/text, `GraphicsUtil`, colours, fonts, `TextLayout`.
2. App shell: startup, splash, command line (`Startup`, `Main`), preferences storage, i18n
   (`strings/*.properties`, ~1,000 keys in gui alone), icons (27 + per-component), look & feel.
3. Main frame: menus, toolbars, split panes, header bar, tab areas, window state persistence.
4. Canvas: grid, zoom, scroll pane, painter, selection, tool handling (mouse/keyboard parity).
5. Explorer/toolbox tree, attribute table, simulation tree, circuit list.
6. Dialogs: preferences, options, library/project dialogs, export image, print, statistics.
7. Secondary windows: hex editor, log, chronogram, appearance editor, analyze, test vector,
   search, FPGA, HDL editor (syntax highlight replacement for RSyntaxTextArea).

## 5. Open questions for you

1. **Toolkit:** GTK4 hybrid (recommended), or pure-Rust egui/iced/custom?
2. **Look:** match FlatLaf IntelliJ (default) closely, or follow native GTK/Adwaita? Port all other
   themes (Metal, Nimbus, Nimrod) or only FlatLaf light/dark + system?
3. **Scope order:** logic and UI in parallel, or UI shell first against stubs? (UI needs the model
   for anything real; I'd suggest model + canvas painting first slice together.)
4. **Parity definition for rendering:** pixel-identical screenshots vs Java, or visually equivalent
   with identical geometry/coordinates? Pixel-identical needs a Java reference run (JDK install).
5. **File format:** must `.circ` files and preferences (Java Preferences XML) stay compatible?
   (I assume yes for `.circ`; prefs location could change.)
6. **Scripting/Help/Plugins:** JavaHelp, jar library loading (Java-class component libraries) cannot
   exist in Rust. Drop, replace (e.g. WASM/dynamic libs), or stub?
7. **Subsystems in scope:** FPGA/Vivado flow, VHDL/Verilog simulator integration, SoC (RISC-V),
   TCL/TTY mode, printing, i18n languages (all?).
8. **Platform extras:** AppImage/deb packaging, HiDPI/Wayland, accessibility.

## 6. Verification strategy for "full parity"

- Install a JDK and build the original; run both on the same `.circ` files.
- Golden tests: headless render of each component/circuit to an image + a geometry dump
  (bounds, pin locations) compared against Java output.
- Behaviour tests: replay recorded mouse/key event scripts against both, diff resulting circuit XML.
- Simulation tests: reuse the repo's own test circuits (`src/test`, `src/main/resources/.../test`).
- Quirk log: every deliberately preserved quirk is recorded in `QUIRKS.md` with a source reference.

## 7. Environment prep (needed before coding)

Install Rust (rustup), JDK 21+ (reference build), and for GTK4 `libgtk-4-dev`, `libcairo2-dev`,
`libpango1.0-dev`. Not installed currently.

---

## 8. Decisions (locked in)

| Topic | Decision |
|---|---|
| Toolkit | GTK4 (gtk-rs) for windows/menus/dialogs/trees/tables/file chooser/printing; custom canvas via a Graphics2D-like layer on Cairo |
| Look | Approximate FlatLaf IntelliJ via GTK CSS; light + dark + follow-system. Metal/Nimbus/Nimrod themes dropped |
| Rendering parity | Identical geometry (coordinates, bounds, pin positions) verified against Java dumps; pixels near-identical within tolerance |
| Order | Model + gfx layer first, then UI built on real data |
| File format | Byte-compatible `.circ` XML read/write, quirks included. Preferences may use a native config file |
| Java-only features | JAR component libraries, JavaHelp, Java plugin loading dropped and documented |
| Languages | English only first; other `.properties` locales later |
| In scope | Core (circuit, simulation, std libs, .circ I/O), Analyze, FPGA/Vivado/board flow |
| Future update | VHDL/Verilog simulator integration. SoC (RISC-V) and TCL/TTY mode were not selected; treat as undecided/later |

Toolchain verified: rustc 1.100.0, JDK 21.0.13, GTK 4.22.4, cairo 1.18.4, pango 1.57.0.

- Approved deviation (user request, 2026-12-08): an optional **fast simulation mode**
  (`logisim-core/src/fastsim.rs`), off by default, that may differ from Java in timing: no gate
  delays, levelized evaluation, edge-triggered parts all sample before any updates. The faithful
  engine (`sim.rs`) stays the reference and is unchanged; circuits fast mode cannot simulate are
  refused with a reason (fall back to the accurate engine). Known differences: QUIRKS.md
  "Fast simulation mode".
- Port extension (user request, 2026-12-11): Simulate > **Native compiled mode** runs fast mode with
  its inner loop in C compiled at run time by the system C compiler (no new crates; `dlopen` through
  libc). Falls back to fast mode with a reason when no compiler is found. QUIRKS.md "Fast simulation
  mode".
- Port extension (user request, not in Logisim): Simulate > Auto-Tick Frequency > "Custom..." accepts any positive tick frequency in Hz; it is stored in the circuit's `simulationFrequency` like the preset values.
- Port extension (user request, 2026-12-11): **Buffered RGB Video** (Input/Output, `std/video.rs`, file name
  "Buffered RGB Video"): RGB Video with 2 to 256 buffers (attribute `buffers`, default 2). DRAW bus at (30,0)
  picks the buffer written on the rising CLK edge; SHOW bus at (70,0) picks the buffer on screen at once, no clock.
  Undefined/unconnected means buffer 0; a number past the last buffer writes nowhere / shows black. RST clears all
  (synchronous/asynchronous as in Video). `.circ` files that use it do not open in Logisim Evolution.
  (2026-12-12, user request: replaced the earlier two-buffer 1-bit SWAP design; old SWAP wiring now lands on DRAW.)
  Canvas tool tips are port text (`video::tool_tip`).

## 9. Still open

- Printing (java.awt.print -> GTK print) and Export Image formats: assumed in scope as part of main UI.
- HDL editor syntax highlighting (RSyntaxTextArea replacement, likely GtkSourceView): decide when we reach it.
- SoC and TCL/TTY: confirm in or out.
