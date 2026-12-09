#!/bin/bash
# Standard checks between major changes. See TESTING.md.
#   tools/check.sh            tests, clippy, value traces
#   tools/check.sh full       ... plus Java render comparison and benchmarks
#   tools/check.sh baseline   accept the current values as the new trace baseline
cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD
export PATH="$HOME/.cargo/bin:$PATH"
W=$ROOT/target/check
BASE=$ROOT/tools/trace-baseline.txt
mkdir -p "$W/bench" "$W/java" "$W/rust" "$W/cls"
fail=0
step() { echo "== $1"; }
bad() { echo "FAIL: $1"; fail=1; }

step "build"; cargo build --release >"$W/build.log" 2>&1 || { bad "build ($W/build.log)"; exit 1; }

trace() {
    BENCH_DIR=$W/bench cargo test --release -p logisim-core --test bench_ticks bench_ticks -- --ignored >/dev/null 2>&1
    # Real-Time Clocks follow the wall clock, so the traced copy has none.
    [ -f cpu.circ ] && python3 -I -c 'import re,sys
s=open(sys.argv[1]).read()
open(sys.argv[2],"w").write(re.sub(r"<comp [^>]*name=\"RealTimeClock\"\s*(/>|>.*?</comp>)","",s,flags=re.S))' cpu.circ "$W/cpu_nortc.circ"
    {
        [ -f cpu.circ ] && echo "$W/cpu_nortc.circ"
        ls "$ROOT"/samples/*.circ "$W"/bench/*.circ | grep -vE 'tty|bench_1000'
        for d in arith bus counter mix mix2 mix3 mixmem plex ram reg; do
            ls "$ROOT/crates/logisim-core/tests/golden/$d"/*.circ 2>/dev/null | head -8
        done
    } >"$W/files.txt"
    TRACE_FILES=$W/files.txt TRACE_OUT=$W/trace.raw cargo test --release -p logisim-core --test trace -- --ignored >"$W/trace.log" 2>&1 || return 1
    sed "s|^$ROOT/||" "$W/trace.raw" >"$W/trace.txt"
}

if [ "$1" = baseline ]; then
    trace && cp "$W/trace.txt" "$BASE" && echo "baseline saved: $(wc -l <"$BASE") points"
    exit
fi

step "unit and golden tests"
cargo test --release --workspace >"$W/test.log" 2>&1 || bad "tests ($W/test.log)"
step "clippy"
cargo clippy --workspace --all-targets -- -D warnings >"$W/clippy.log" 2>&1 || bad "clippy ($W/clippy.log)"
step "value traces"
if ! trace; then bad "trace run ($W/trace.log)"
elif [ ! -f "$BASE" ]; then bad "no baseline (run: tools/check.sh baseline)"
elif ! cmp -s "$BASE" "$W/trace.txt"; then
    bad "values changed in:"; diff "$BASE" "$W/trace.txt" | awk '/^[<>]/{print $2}' | sort -u | head
fi

if [ "$1" = full ]; then
    step "render comparison with Java (flags over 1% of pixels)"
    JAR=$(ls "$ROOT"/src/build/libs/*-all.jar)
    javac -cp "$JAR" -d "$W/cls" tools/golden/GoldenPng.java || bad javac
    for c in $( [ -f cpu.circ ] && grep -o '<circuit name="[^"]*"' cpu.circ | cut -d'"' -f2); do
        java -Djava.awt.headless=true -cp "$JAR:$W/cls" GoldenPng cpu.circ "$W/java/$c.png" "$c" >/dev/null
        LOGI_TEXT_AA=0 target/release/logisim --export-png cpu.circ "$W/rust/$c.png" "$c" >/dev/null
        python3 -I -c 'import sys
from PIL import Image,ImageChops
a,b=(Image.open(p).convert("RGB") for p in sys.argv[1:3])
if a.size!=b.size: sys.exit(f"size {a.size} vs {b.size}")
d=ImageChops.difference(a,b).convert("L").point(lambda v:255 if v>40 else 0)
r=100*d.histogram()[255]/(a.width*a.height)
print(f"  {sys.argv[3]}: {r:.2f}%")
sys.exit(r>1)' "$W/java/$c.png" "$W/rust/$c.png" "$c" || bad "render $c"
    done
    step "benchmarks (kHz; reference in TESTING.md)"
    cargo test --release -p logisim-core --test bench_ticks bench_ticks -- --ignored --nocapture 2>/dev/null | grep BENCH
    [ -f cpu.circ ] && CPU_FILE=$ROOT/cpu.circ cargo test --release -p logisim-core --test bench_cpu bench_cpu -- --ignored --nocapture 2>/dev/null | grep RUST
    cargo test --release -p logisim-core --test bench_pong -- --ignored --nocapture 2>/dev/null | grep RUST
fi

[ $fail = 0 ] && echo "ALL CHECKS PASSED" || echo "CHECKS FAILED"
exit $fail
