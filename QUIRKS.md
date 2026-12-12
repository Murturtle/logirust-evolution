# QUIRKS.md: behaviours of the Java original that the port preserves on purpose

Each entry: what Java does, why it matters, where (Java file) and where it lives in Rust.
All entries below are covered by golden tests (`crates/logisim-core/tests/golden_data.rs`).

## data/Value

- **`combine` with different widths uses a 32-bit mask.** Java writes
  `(width == 64 ? -1 : ~(-1 << width))` with `int` literals: the shift count is masked to
  5 bits and the result is at most 31 bits wide (width 32 -> 0, 33 -> 1, 63 -> 0x7fffffff).
  Upper bits of wide operands are treated as unknown. (`Value.java` `combine`;
  Rust: `int_width_mask` in `value.rs`.)
- **`fromLogString` for width 64** clears the unknown mask: `(1L << 64) - 1` is `0` because Java
  masks long shift counts to 6 bits. Decimal range checks and the "did you mean [n]?" hints are
  reproduced verbatim, including their odd suggestions.
- **`toDisplayString(radix)`** for radices other than 2/8/16 prints `Long.toString(long, radix)`
  (signed, radix outside 2..36 falls back to 10). `toHexString`/`toOctalString` print an
  error/unknown *character* for a digit containing such a bit instead of a digit.
- **Display characters** default to `1`, `0`, `U`, `E`, `-` (first char of the preference
  strings `"1 "`, `"0 "`, `"U "`, `"E "`, `"- "`). Note unknown is `U`, not `x`.
- **Identity checks** against the 1-bit singletons become structural equality. Only
  `createUnsafe` could create a non-singleton 1-bit value in Java; not reproduced.

## Float helpers (Value float conversions, MiniFloat)

- **Float16 NaN payloads match HotSpot's x86-64 F16C intrinsics**, not the JDK software
  fallback: `floatToFloat16(NaN)` keeps only the top 10 payload bits and forces the quiet bit;
  `float16ToFloat(NaN)` forces the quiet bit. Verified against the reference JVM (JDK 21).
  Non-NaN conversions are identical either way. (`data/mini_float.rs`.)
- **`Float.toString` / `Double.toString`** follow the JDK 19+ algorithm: shortest decimal that
  round-trips, at least two digits when the shortest has one (closest 2-digit decimal), ties to
  the even digit, scientific notation outside [1e-3, 1e7). Rust's printer differs on all three,
  so `java::float_to_string` / `double_to_string` correct for them.

## data/Location

- **Snapping truncates.** `Math.round(x / 5) * 5` uses *integer* division, so coordinates snap
  toward zero to a multiple of 5 instead of to the nearest one: `(7,8)` -> `(5,5)`,
  `(-5,-7)` -> `(-5,-5)`. The int->float->int detour is kept (loses precision above 2^24).
- `hasToSnap` is part of the object but ignored by `equals`/`hashCode`; it is inherited by
  `translate`/`rotate` results.
- `parse` always snaps; `"3  4"` parses (split on the first space) and snaps to `(0,0)`;
  an empty string throws `StringIndexOutOfBoundsException`, not `NumberFormatException`.

## data/Bounds

- **Negative width/height are stored unchanged.** The constructor "clamps" only its local
  parameters, never the fields.
- **`EMPTY_BOUNDS` is compared by identity.** `Bounds.create(0,0,0,0)` is *not* treated as
  empty by `add`, `expand`, `translate`. Modelled with a private `empty` flag ignored by `==`.
- **`borderContains` has inverted comparisons** (`y - fudge >= py && py <= y1 + fudge`),
  reproduced verbatim.

## java.lang emulation

- Java integer arithmetic wraps; the workspace disables `overflow-checks` in all profiles.
- `Integer.parseInt` here accepts only ASCII digits (Java also accepts other Unicode digits);
  not yet reproduced because no input path needs it. Revisit if a file/UI parser does.

## std/gates (golden-verified: tests/golden_gates.rs)

- **`PainterShaped.INPUT_LENGTHS` cache key ignores everything but `inputs * 31 + size`**, so the
  first gate configured with a given (inputs, size) fixes the input-line lengths for all later
  ones, whatever their negation pattern. Reproduced with a thread-local map (`input_line_lengths`).
- Lengths are always computed from `OrGate`'s input offsets on an east-facing copy, for every gate
  type.
- **`negated |= 1 << index` is an `int` shift** (index masked to 5 bits; index 31 sign-extends),
  so negation bits 32+ alias bits 0..31. `GateAttributes.setValue(WIDTH)` masks `negated` with
  `(1 << inputs) - 1`, i.e. by the *input count*, not the width. Both reproduced.
- `AbstractGate.getInputOffset` uses size < 40 / < 60 / else skip tables (`skipStart`, `skipDist`,
  `skipLowerEven`): a size-50 two-input gate has inputs at y = -20 and +20, not +-10.
- `ComponentDrawContext.drawDongle` only strokes the circle (no white fill).
- `Wire.DOT_MULTIPLY_FACTOR` (1.35) is applied twice to junction-dot radii in the non-hidden path.

## circuit / WireRepair / engine (golden-verified: tests/golden_sim.rs)

- **Components do not create bundles for pure inputs, wires connect only at endpoints, but
  `WireRepair` (run after every transaction, including load) splits a wire at every wire end or
  component end that touches it** and merges collinear wires meeting at a 2-way point. So a
  stub that passes over a gate's own output port becomes connected to it.
- `Wire.contains(Location)` tolerates +-2 in the cross axis; wires iterate in steps of 10.
- Events with equal time are processed together; component dirty order follows the dirty-bus
  array (`State.markDirty` swaps), which the port reproduces.
- An unconnected port reads `NIL` (not unknown): `CircuitState.getValue` falls back to
  `getBusValue`, which returns `NIL` when there is no bus value yet.
- Oscillation is declared after `simLimit` (1000) iterations; values at that point are order
  dependent, so goldens compare only the oscillation flag.

## Clock / file loading

- A `<comp name="Clock">` without an `appearance` attribute loads as the **classic** 20x20
  shape (`getDefaultAttributeValue` -> `ProbeAttributes.getDefaultProbeAppearance()`), whereas a
  Clock created from the toolbox gets "NewPins" (40x20). The writer emits `appearance=NewPins`
  only for the latter.

## file loading: attribute defaults

- The loader sets every attribute of a component in list order, using the factory default for
  attributes absent from the file. Order matters for interdependent attributes: a `Constant`
  with `width=2` and no `value` loads as value 1 (`0b01`), because the default value is applied
  after the width; the sign-extension in `ConstantAttributes.setValue(WIDTH)` only applies to
  edits made after loading. (golden-verified: tests/golden_sim.rs)

## Labels and unconnected ports

- Label text fields use `StdAttr.DEFAULT_LABEL_COLOR` = **blue** (light theme), SansSerif bold 16.
- `connectComponents` skips `INPUT_ONLY` ends: an input port that no wire touches has no bundle,
  so `getValue` there is `NIL` (gray dot), not unknown (blue). Outputs and wire ends always get one.
- `Pin.paintInstance` passes `(x+1, y+1, w-1, h-1)` to `drawInputShape`/`drawOutputShape`, which
  add another +1/-1 before `drawRect`/`drawOval`.

## Plexers

- `Multiplexer.drawSelectCircle` calls `loc.translate(-4, 0)` / `translate(4, 0)` etc. but
  discards the result (`Location` is immutable), so those adjustments are dead code. Kept as
  no-ops (`std/plexers.rs`, Java `Multiplexer.java:drawSelectCircle`).
- `enable` defaults depend on the file's `source` version: Multiplexer/Demultiplexer `true` for
  files written by <= 3.6.1 (new components default `false`); Decoder `true` for >= 2.6.4.
  `LogisimVersion.compareTo` treats "no suffix" as newer than any suffix (`3.6.1dev` < `3.6.1`).
- A select value wider than the select attribute makes Java's `Multiplexer.propagate` index past
  the port array (ArrayIndexOutOfBounds); the port version emits an error value instead.

## Memory (RAM/ROM)

- `MemContentsSub.ShortPage.load` (9..16-bit data) starts its loop at `start` instead of 0
  ("bugfix by Roy77"), so a bulk `set(start, values)` with a non-zero page offset skips values and
  writes them shifted. Kept (`std/memcontents.rs`, Java `MemContentsSub.java` ShortPage.load).
- `MemContents.set(start, values[])`: for middle and last pages `matches(vals, startOffs, mask)` is
  called with the *start* offset of the first page, not 0. Only decides whether the page is rewritten.
- `HexFile.HexReader.rleNextVals`: a leftover run of exactly one value is stored as `(int) rleValue`,
  truncating values wider than 32 bits (`std/memcontents.rs`, `HexFile.java:~1195`).
- `Ram.propagateByteEnables` reads the old value at the *current* address (`curAddr`, initially -1),
  not the new one, so with an undefined address the stale address is read.
- `RamAttributes.setValue(ATTR_ByteEnables)` forces "no byte enables" for data widths < 9, but
  only when the value changes, and the stored value of an attribute that is not in the (dynamic)
  list is still used by `RamAppearance` (e.g. `byteenables` after shrinking the data width).
- `CircuitState.reset`: a RAM keeps its state (volatile contents cleared); a ROM's state is dropped.
- Loading a ROM whose `contents` does not parse leaves the Java attribute `null` (later NPE); the
  port keeps the default empty contents instead (cannot represent null attribute values).

## Buffers and tunnels

- `ControlledBuffer.paintInstance` computes the control wire as `portLocation.translate(face, 0, +-6)`;
  `Location.create` snaps to the 10 px grid, so the wire is really 10 px long (`std/buffers.rs`).
- A `Tunnel`'s label is drawn only by `paintGhost` (black); the text field registered by
  `configureLabel` does not appear in the reference render, so no blue label overlay is drawn.
- Tunnels are not in `CircuitWires.components` (no bundle is created at an unlabelled, unwired tunnel), but
  `CircuitPoints` knows them: their width constrains the bundle they sit on and a lone labelled tunnel gets
  a bundle of its own width (golden-verified, `golden_mixed`).

## Subcircuits

- `getPortOffsets` returns a `TreeMap<Location, Instance>`: ports are ordered by `Location.compareTo`
  (x, then y) and two pins at the same appearance location collapse into one port.
- `CircuitState.processDirtyComponents` snapshots the substate set when the pass starts: a substate
  created during the pass (first propagate of its instance) is processed from the next step on.
- A circuit's `circuitnamedboxfixedsize` defaults to `false` when absent from the file
  (`CircuitAttributes.STATIC_DEFAULTS`), unlike the "fixed size" new circuits get from the toolbox.
- The substate order used by `processDirty*` is a Java `HashSet` iteration order; the port uses the
  instance's component id order (only observable through event serial numbers).

## Loader defaults (Counter)

- `XmlReader.initAttributeSet` assigns the factory default to every attribute absent from the file
  (the instance factories' `isAllDefaultValues` is false), in attribute-list order. For a Counter with
  `width=32` and no `max`, the width setter first moves `max` to the new mask and the default
  assignment then puts it back to 0xff (masked by the width). Golden-verified (`golden_counter`).

## Bus driver widths

- `Value.combineLikeWidths` reads the *first* non-null driver's `error/unknown/value` fields without any
  width check, so a narrower value driven onto a wider bus reads as zero-extended (a Controlled
  Inverter with an unconnected data input drives a 1-bit error onto a 2-bit bus: `0e`). Only later
  drivers must match the width (Java throws `IllegalArgumentException`; the port skips such a driver).
  Golden-verified (`golden_gate_undefined_error`).
- With `gateUndefined=error`, `Buffer.repair` turns undefined/missing bits of NOT/buffer inputs into
  error bits and unconnected gate inputs make the gate output an error (`std/gates.rs`).
- KNOWN DIVERGENCE: when a bus has drivers of different widths the result depends on the order of its
  connections (the first non-null driver is read unchecked). Java orders them by hash-ordered point sets;
  the port orders by first appearance. Only width-mismatch nets are affected (`golden_mixed` skips x132).

## Tool icons
- `DipSwitchIcon` (gui/icons/DipSwitchIcon.java): `scale(2) + w >> 1` parses as `(scale(2) + w) >> 1`, so
  the grey "on" half of the top switch starts at x=5 instead of x=2. Kept in `icons::dip_icon`.
- Icons are only drawn for the default appearances (evolution flip-flops, shaped gates/pull resistor).

## TTY / Keyboard
- `Tty.getOffsetBounds` measures `charWidth('W')` of the Java `monospaced` 11 font. The port cannot ask Java
  for it and uses 7 px (`tty::COL_WIDTH`), the value on Linux/DejaVu Sans Mono. DEVIATION (font dependent).
- `TtyState.commit` with a one-row TTY (`rowData` empty) would index `rowData[-1]` in Java; the port ignores it.
- Keyboard poker caret is drawn in black (the poker does not set a colour in Java).

## RGB Video (std/io/Video.java; golden-verified: tests/golden_video.rs, golden_sim.rs `golden_video`)
- **Synchronous reset needs WE**: the sync reset test sits inside `if (rising && WE == 1)`, after the pixel write
  (Video.java `propagate`), so RST=1 without WE=1 on the edge does nothing. Buffered RGB Video does the same.
- **`lastClock == null` counts as a rising edge**: the first propagate after creation, and after every width/height
  change (`getState` makes a new State, keeping the old picture but resetting `lastClock`), writes a pixel when WE=1.
  On the very first propagate of a loaded file the inputs are usually still unknown, so the edge is used up with
  WE=U and nothing is written (seen in Java's own render, tests/golden/png/video.png).
- Undefined X/Y/DATA read as -1 (`(int) toLongValue()`); X/Y outside the screen write nothing (clipped `fillRect`).
- `resolution` is never saved (`isToSave` false). Loading a file that has it sets width/height to the preset, then the
  `width`/`height` attributes (or their defaults when absent) override it; the shown resolution is recomputed as the
  last preset matching width x height, else Custom. Width/height rows are shown only for Custom.
- The writer sorts `<a>` elements by name (`XmlWriter.sort`), so a Video saves color, cursor, height, reset, scale, width.
- Not compared with Java: an invalid attribute value in a file is skipped (the port's loader convention), and the
  wall-clock cursor blink (even seconds) is not pixel-compared.

## Engine: attribute edits keep the wire state
- Java builds a new `CircuitWires.State` only when the connectivity changed (ends added/removed/replaced, wires,
  tunnel labels, pull types, splitter bit maps; checked against the jar). Other attribute edits keep the bus values,
  pins' driven values included. The port now keeps its `WireState` the same way (`ends_fingerprint` in sim.rs; it
  used to rebuild on every edit, so a Video edited right after a clock change saw unknown inputs and used up its
  `lastClock == null` edge, golden v47). Still different: after any edit the port marks every component dirty
  (Java marks only the edited one); goldens compare the clock with a constant offset after an edit.

## External libraries
- `LibraryManager` shares one `LoadedLibrary` per file; the port keys libraries by canonical path and loads each file
  once per project (a nested library used by two libraries is kept once).
- When a project is saved in another directory the `file#` descriptors are re-computed relative to the new directory
  (`toRelative`); the Java algorithm is kept (`..` per differing directory level).

## DotMatrix / Joystick / Buzzer
- `Joystick`: `setOffsetBounds(-30, -10, 30, 30)` ignores the facing although the ports move with it (kept).
- `DotMatrix` persistence uses the propagator's tick count (`getTickCount`), so a lit dot stays on `persist` half
  ticks after it went low; with the default persist of 0 it is lit while the tick count is unchanged (kept).
- Custom appearances: a `circ-port`/`circ-anchor` with `width`/`height` is placed at the centre of that box, not at
  its `x`/`y` (`AppearanceSvgReader.getLocation`).

## Moving with connections
- `Connector` uses a `HashSet<ConnectionData>` (iteration order) and `Collections.shuffle` (3rd+ ordering); the port
  processes connections in location order and shuffles with a fixed seed, so equal-cost routes can differ in rare
  cases (2 of 444 golden moves).

## Random
- `Random.StateData.getRandomSeed`: a seed of 0 means "now" (`System.currentTimeMillis()`), so the sequence differs on every
  run, and a rising reset with a 0 seed starts a new sequence (kept in `random.rs`).

## Text
- `Text.getOffsetBounds` returns `StringUtil.estimateBounds` until the first paint; `paintGhost` then replaces it by the
  measured bounds (+4 margin), so the selection box of a label changes after it was drawn once (kept via a bounds cache).

## Wiring tool
- `Wire.contains` tolerates +-2 px across the wire, which `WiringTool` shortening inherits (dragging back within 2 px of the
  wire's axis still shortens it).

## Pin
- A `.circ` Pin without an `appearance` attribute loads with the classic shape (as Probe and Clock), while a Pin placed from the
  toolbox uses "NewPins"; and every saved NewPins Pin writes `appearance` (`pin.rs`/`file.rs`, `ProbeAttributes`).
- `PinAttributes.setValue(WIDTH)` switches the radix to hexadecimal for widths above 8 on NewPins pins; a radix attribute on a
  1-bit pin is forced back to binary.

## PLA
- `PlaTable` has no `equals`, so the `table` attribute is always saved, and loading a table with no rows (2x2) resets
  `in_width`/`out_width` to 2 even if the file says otherwise (`Pla.PLAAttributes.setValue(ATTR_TABLE)`).
- `PlaTable.Parser.parse` adds the row before validating its bits: a row with an invalid bit stays in the table as zeros
  and is reported (kept in `pla.rs`).

## Transmission Gate
- `TransmissionGate.drawInstance` colours both gate pins with the value of GATE0 (`gate1 = getPortValue(GATE0)`), kept.

## Image
- Loading an Image without `width`/`height` gives 64x64 even when the picture is larger: `XmlReader.initAttributeSet` sets every
  missing attribute to its default, which marks the size as user-set (`file.rs`). Only a freshly chosen image (attribute
  table) takes the picture's size.

## WireBundle.isBus / Connectivity.isValid (wire thickness)
- `WireBundle.isBus_` is set only by a *second* `setWidth` with the same width (the first call just
  records it) and survives a later width mismatch. Wire thickness and junction dots use it, not
  the width, so a width-error net can be drawn thick. The call order follows the bundle-point
  `HashMap` bucket order (`sim.rs`, `is_bus`). Java: `WireBundle.java:76-96`, `CircuitWires.java:617-650`.
- `Connectivity.isValid()` is only cleared by `invalidate()` while editing; a width error in one
  bundle does NOT turn the other wires NIL-gray. `Simulation::is_valid()` is always true.

## ROM without a `contents` attribute keeps an 8 x 8 table
`XmlReader.initAttributeSet` applies the factory default of every absent attribute after the present
ones, so a ROM loaded without `contents` has its table reset to 8 address bits / 8 data bits even
when `addrWidth`/`dataWidth` say otherwise (visible: a 3-bit ROM paints 6 rows of 8 values).
Java: `XmlReader.java` initAttributeSet, `RomAttributes.setValue`. Rust: `file.rs` `mem_attrs`.

- **Telnet ignores its trigger attribute**: `propagate` reads `StdAttr.TRIGGER` but the component declares `EDGE_TRIGGER`, so it always acts on the rising edge (std/io/Telnet.java, `propagate`). Servers are shared per port, including the last clock value.

## Fast simulation mode (port extension)

`fastsim.rs` is an optional, precompiled engine for auto-tick. It uses the same per-component
delays as the accurate engine (since 2026-12-10; it used to have none, which let two drivers of a
shared line overlap for an instant and latch an error into the CPU's feedback logic, so the
CPU never read its Telnet input). It agrees with the accurate engine on all compared circuits,
including the CPU with a program loaded. Differences left: it ignores `simrand`, refuses
Power-On Reset and circuits that oscillate at start, and where a circuit oscillates later the two
engines may stop at a different point.

**Native compiled mode** (Simulate > Native compiled mode, 2026-12-11, `fastsim/native.rs` and
`fastsim/native_*.c`): fast mode with its inner loop in C, built at run time with the system C
compiler (`$LOGISIM_CC`, `cc`, `gcc` or `clang`, `-O2 -fwrapv`) and loaded with `dlopen`. The C
source is fixed (the circuit is passed in as tables), so it is compiled once per process (about
0.6 s) and nothing from the circuit is written into it. It runs exactly the fast-mode algorithm:
same delays, same event order, same values (checked against the accurate engine on every sample
and golden circuit, pong, the CPU, and the Telnet tests). Components without a C kernel (memories,
TTY, keyboard, Telnet, counters, ...) are evaluated by the Rust fast-mode code through a callback,
and so is a Shifter roll by twice its width or more (Java and Rust throw there).
Without a C compiler, or on non-Unix systems, it falls back to fast mode and the canvas box says
why. Same differences from Java as fast mode.
- **Floating-point NaN and last bit**: 8/16-bit results keep Java's NaN bit patterns (including which operand's NaN comes
  through). Two cases depend on the Java VM: the payload of `NaN + NaN`, and the last bit of 64-bit
  `sin cos tan exp log log10 log1p pow` (HotSpot's own routines); these may differ.

## Unsaved changes and close confirmation

- Dirty tracking is `Project.undoMods > 0 || forcedDirty` (`Project.java:423`). Undoing past a
  save drives the count negative, so the file counts as clean and closes without asking (kept).
- DEVIATION: Java opens New/Open in another window; this port reuses the one window, so those two
  also ask (`Frame.confirmClose`) before replacing unsaved work.

## Canvas tool tips (`tooltip.rs`, golden `tests/golden/tips`, `tools/golden/GoldenTips.java`)

- **Ports on the right/bottom edge never show a tip.** `Canvas.getToolTipText` snaps the pointer to
  the 10-pixel grid and asks only the components that `contains` it; `InstanceFactory.contains` is
  `Bounds.contains(loc, 0)`, which excludes the right and bottom edges. So an east-facing pin, an
  Adder's output or carry-out, etc. give no tip, while west/north-facing ones do (Java
  `Canvas.java:541`, `InstanceFactory.java:125`, `Bounds.java:148`). `ManagedComponent`s (Splitter,
  RGB Video) use `AbstractComponent.contains` with a 1-pixel margin, so their edge ends work; the
  Rust hit tests of Splitter and Video now use that margin too.
- **A port without a tip hides the factory default.** `InstanceComponent.getToolTip` returns the
  tip of the first end within distance < 10 even when it is null (e.g. an unlabelled subcircuit pin,
  a flip-flop data input), and only falls back to `getDefaultToolTip` (the circuit name for
  subcircuits) away from the ends; Canvas then tries the next containing component.
- **Texts kept verbatim**: pin ports say "Add an input pin" / "Add an output pin" (`Pin.java:782`,
  reusing the tool's tip strings); DIP switch ports use keys `DIP1`... that do not exist, so the key
  itself is shown (`DipSwitch.java:247`); Splitter bit ranges are written high-low ("Bits 3-0 from
  combined end", `appendBuf(buffer, i - 1, beginString)`, `Splitter.java:247`).
