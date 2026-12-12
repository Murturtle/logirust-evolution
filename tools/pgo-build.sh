#!/bin/bash
# Profile-guided release build (Linux). Trains on headless simulation runs and renders.
# Needs llvm-profdata of rustc's LLVM major version (rustup component llvm-tools, or LLVM_PROFDATA=).
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
PROFDATA=${LLVM_PROFDATA:-$(find "$(rustc --print sysroot)" -name llvm-profdata | head -1)}
[ -n "$PROFDATA" ] || PROFDATA=$(ls "$HOME"/win-cross/llvm-mingw-*/bin/llvm-profdata | head -1)
P=$PWD/target/pgo
mkdir -p "$P/raw"
rm -f "$P"/raw/*.profraw "$P/merged.profdata"
export CARGO_TARGET_DIR=$P/build
train() { cargo test --release -p logisim-core --test "$1" "${@:2}" -- --ignored >/dev/null; }
(
    export RUSTFLAGS="-Cprofile-generate=$P/raw"
    train bench_ticks bench_ticks
    train bench_pong
    [ -f cpu.circ ] && CPU_FILE=$PWD/cpu.circ train bench_cpu bench_cpu
    # fast mode (and the Rust side of native mode: the components it calls back into)
    [ -f cpu.circ ] && CPU_FILE=$PWD/cpu.circ train bench_cpu bench_cpu_fast
    [ -f cpu.circ ] && CPU_FILE=$PWD/cpu.circ train bench_cpu bench_cpu_native
    cargo build --release
    for f in samples/*.circ; do
        case $f in *tty*) continue ;; esac
        "$P/build/release/logisim" --export-png "$f" "$P/train.png" >/dev/null
    done
    [ -f cpu.circ ] && "$P/build/release/logisim" --export-png cpu.circ "$P/train.png" >/dev/null
)
"$PROFDATA" merge -o "$P/merged.profdata" "$P"/raw/*.profraw
export RUSTFLAGS="-Cprofile-use=$P/merged.profdata"
if [ "$1" = bench ]; then
    cargo test --release -p logisim-core --test bench_ticks bench_ticks -- --ignored --nocapture | grep BENCH
    [ -f cpu.circ ] && CPU_FILE=$PWD/cpu.circ cargo test --release -p logisim-core --test bench_cpu bench_cpu -- --ignored --nocapture | grep RUST
    cargo test --release -p logisim-core --test bench_pong -- --ignored --nocapture | grep RUST
    cargo test --release --workspace 2>&1 | grep -E "FAILED|panicked|^error" || echo ALL-TESTS-PASS
    TRACE_FILES=$TRACE_FILES TRACE_OUT=$P/trace.txt cargo test --release -p logisim-core --test trace -- --ignored >/dev/null
fi
cargo build --release
echo "built $P/build/release/logisim"
