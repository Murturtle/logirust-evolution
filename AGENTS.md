# AGENTS.md: logirust-evolution

Port of **Logisim Evolution** (Java/Swing) to **Rust**, targeting Linux/Ubuntu.
The original source lives in `src/` (shallow clone, read-only reference, git-ignored).
Design decisions and the UI plan are in `PLAN-UI.md` (section 8 = locked decisions).

## Prime directive: full parity

The Rust app must behave **exactly** like the Java app, **quirks and bugs included**.
- Port logic line by line. Do not "fix", simplify, modernise or reorder anything, even if it
  looks like a bug. Preserve evaluation order, integer widths, rounding, and error messages.
- If Java code looks wrong, port it faithfully and add a comment `QUIRK (kept): ...` at the
  site, plus an entry in `QUIRKS.md` (what, why it matters, Java file:line).
- Never invent behaviour. If unsure what Java does, read the Java source or run the reference
  app/jar and observe. Do not guess from memory.
- Deviations are allowed only for what cannot exist in Rust (Swing itself, Java class loading,
  JavaHelp). Those are listed in `PLAN-UI.md` section 8 and must be documented, not silent.

## Locked decisions (do not relitigate without asking the user)

- UI: **GTK4 (gtk-rs)** for windows/menus/dialogs/trees/tables/file chooser/printing; the circuit
  canvas is drawn through our own **Graphics2D-like layer on Cairo**.
- Look: approximate **FlatLaf IntelliJ** with GTK CSS (light, dark, follow-system). No other themes.
- Rendering parity: **geometry exact** (coordinates, bounds, pins); pixels near-identical.
- Order: core model + gfx layer first, then UI on real data. Never build UI on stubs.
- `.circ` files: **byte-compatible XML** read and write. Preferences may use a native format.
- Dropped: JAR component libraries, JavaHelp, Java plugin loading. English only first.
- Scope: core (circuit, simulation, std libs, file I/O), Analyze, FPGA/Vivado/board flow.
  VHDL/Verilog is a future update. SoC and TCL/TTY are undecided (ask before starting).

## Repo layout

```
Cargo.toml                workspace (overflow-checks disabled on purpose, see below)
crates/logisim-core/      model + simulation, NO UI deps. Port of data, circuit, comp, file, ...
crates/logisim-gfx/       Graphics2D-compatible drawing layer (cairo-rs)
crates/logisim-ui/        GTK4 widgets/panels. Port of com.cburch.logisim.gui.*
crates/logisim/           binary (`--open`, `--demo`, `--screenshot` dev flags)
samples/                  hand-written .circ files for manual checks
tools/golden/             Java programs that emit golden test vectors from the ORIGINAL code
src/                      original Java repo + built jar (src/build/libs/*-all.jar). Read-only.
```

Module mapping: Java package `com.cburch.logisim.X` -> Rust module `X` in the matching crate.
Java class `FooBar` -> Rust type `FooBar`; methods snake_case (`getWidth` -> `width`,
`toString` -> `Display`). Overloads become suffixed names (`add_bounds`, `add_point`).

## Current state

See `STATUS.md` for what is ported, verified, interim, or missing. Interim code is marked
`NOTE:`/`interim` in its module docs; do not extend it, replace it with a faithful port.

## Parity conventions (important)

- **Integer overflow wraps** like Java. `overflow-checks = false` is set for dev and release.
  Do not turn it on. Use `wrapping_shl/shr` where Java's shift-count masking matters.
  Java `int`=`i32`, `long`=`i64`, `char`=UTF-16 unit (use `Vec<u16>` when indexing strings).
- **Division/rounding**: Java `/` truncates toward zero (same as Rust); `Math.round(float)`
  semantics differ from `f32::round`, so check before using.
- **Strings**: use `java::trim`, `java::parse_int/parse_long`, `java::float_to_string`,
  `java::double_to_string` (JDK 19+ shortest-repr rules) instead of Rust equivalents.
- **Exceptions**: recoverable ones that Java callers catch become `Result<_, JavaException>`
  with the *exact* Java message. Programming errors (IllegalArgument, RuntimeException) that
  are not caught in Java become `panic!` with the same message.
- **Null**: `Option<T>`. Keep Java's null-tolerant overloads as `*_opt` where behaviour differs.
- **Identity vs equality**: Java `==` on interned/singleton objects is replaced by structural
  equality *unless the identity is observable*; if so, model it (see `Bounds::EMPTY_BOUNDS`).
- **hashCode / iteration order**: Java `HashMap`/`HashSet` order depends on `hashCode`. Where
  order is observable (saved files, UI lists, simulation order), do not use Rust `HashMap`;
  emulate Java's hashing/ordering. Expose `java_hash_code()` on ported types.
- **Static mutable state** (e.g. `ValueChars` from AppPreferences) becomes explicit global state
  with the same defaults as Java.
- **i18n**: user-visible strings come from the original `.properties` files (keys unchanged).
  Until the i18n layer exists, English text is inlined with a comment naming the key.

## Verification (required for every ported unit)

1. **Golden tests from the real Java code.** Extend `tools/golden/GoldenData.java` (or add a
   sibling) to emit `tag|inputs...|expected` lines using the original classes from the jar,
   store them under `crates/<crate>/tests/golden/`, and add a Rust test that recomputes each
   line. Prefer exhaustive small domains plus seeded random wide domains.
2. Regenerate goldens only when the Java reference changes; never hand-edit golden files.
3. Unit tests for anything the Java side cannot easily exercise.
4. `cargo test --workspace` and `cargo clippy --workspace --all-targets` must be clean
   (clippy lints that would force a behaviour change are silenced locally with a comment).
5. For UI/canvas work: compare against the Java app (geometry dumps, then screenshots).

Reference tooling:
```bash
# build the Java reference (once)         cd src && ./gradlew --no-daemon shadowJar -x test
# run the Java reference app              java -jar src/build/libs/logisim-evolution-5.1.0dev-all.jar
# regenerate simulation goldens: tools/golden/GoldenSim.java <outdir> (writes c*.circ + sim.txt)
# regenerate gate goldens:       tools/golden/GoldenGates.java > tests/golden/gates.txt
# regenerate golden vectors (from repo root)
#   javac -cp src/build/libs/*-all.jar -d /tmp/claude-1000/golden-classes tools/golden/GoldenData.java
#   java -Djava.awt.headless=true -cp src/build/libs/*-all.jar:/tmp/claude-1000/golden-classes GoldenData \
#        > crates/logisim-core/tests/golden/data.txt
```

## Working rules

- Port feature by feature, in dependency order; finish a unit (code + goldens + docs) before
  moving on. Keep the Cargo workspace building at all times.
- Do not edit anything under `src/` (original sources). Treat it as the spec.
- Read the Java file fully before porting it; port the whole file, including odd branches.
- Keep `PLAN-UI.md` section 8 and `QUIRKS.md` current. Record new decisions the user makes.
- Prefer small crates-internal modules mirroring Java packages; no premature abstractions or
  "improvements" to the architecture. Parity first, idiom second.
- Rust style: edition 2021, `rustfmt` defaults, doc comments reference the Java origin.
- Don't add dependencies without need (GTK/Cairo for UI/gfx are the only big ones). Pure-logic
  crates (`logisim-core`) stay free of UI and platform dependencies.
- Commit/push only when the user asks. This directory is not currently a git repo.

## Toolchain

Rust 1.100 (rustup), JDK 21, GTK 4.22, cairo 1.18, pango 1.57 (Ubuntu). Java is only for the
reference build and golden generation, never a runtime dependency of the port.
- Between major changes, follow `TESTING.md` (`tools/check.sh`).
