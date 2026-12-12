# Testing between major changes

A "major change" is anything touching the simulator, file format, drawing or a component.

## 1. Before starting
`tools/check.sh` must pass. There is no git, so copy `crates/ Cargo.*` somewhere first.

## 2. After the change
- `tools/check.sh` (tests, clippy, value traces against `tools/trace-baseline.txt`).
- `tools/check.sh full` for engine or drawing changes, and before sending a binary.
- A trace difference is a bug unless the change was meant to alter values. Only then, after
  checking against Java, run `tools/check.sh baseline` and say why.

## 3. New or changed component
- [ ] Java golden test for logic (`tools/golden/`), never hand-edited
- [ ] Every attribute: default, changed value, save and reload gives the same XML
- [ ] Edge inputs: floating, error, 1-bit and 64-bit widths, both clock edges
- [ ] Reset clears or keeps state as Java does
- [ ] Works inside a subcircuit (two instances keep separate state)
- [ ] Render compared with Java in each facing
- [ ] Poke, keyboard and popup menu if it has them
- [ ] Fast mode (if present): same settled values, or refuses the circuit with a reason

## 4. Real-Time Clock (matters for the CPU; excluded from traces)
- [ ] Advances while the simulation runs, at top level and inside a subcircuit
- [ ] Milliseconds and seconds variants match the system time
- [ ] Same in accurate, fast and native compiled mode

## 5. Manual smoke test (GUI)
Open `the large CPU benchmark circuit (not included)`, auto-tick, poke an input, type into the TTY/keyboard, reset, save to a copy.

## 6. Before sending a build
`tools/pgo-build.sh`, copy to `dist/logisim`; rebuild the Windows zip (`~/win-cross/scripts/`).
Say that Windows is untested unless someone has run it.

## Reference speeds (plain release, i9-14900K, 8 December 2026)
cpu 61 kHz, pong 97 kHz, 3 parts 1961, 50 counters 128, 801 parts 27, 4001 parts 3.6.
A drop of more than 10% needs an explanation.

Fast/native CPU benches (`tests/bench_cpu.rs`, `--ignored`, need the private CPU circuits):
`CPU_IMG=<program file>` loads a byte-per-line program into the 24-bit RAM first; without it the CPU idles.
`tests/fastsim_components.rs` runs every component case in fast and native mode
(`fastsim_components_native` skips without a C compiler).

## Telnet end to end
`crates/logisim-core/tests/telnet_echo.rs` runs three wired echo circuits (`tests/telnet/`) over real sockets and compares the accurate engine byte for byte with Java (`tests/telnet/expected.txt`, from `tools/golden/TelnetEcho.java`). Fast mode and native compiled mode must give the same bytes.
