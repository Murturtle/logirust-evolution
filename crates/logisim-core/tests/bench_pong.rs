//! Speed of `tests/golden/pong/pong.circ` (many subcircuits): `cargo test --release -p logisim-core --test bench_pong -- --ignored --nocapture`
use std::time::Instant;

#[test]
#[ignore]
fn bench_pong() {
    let path = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/pong/pong.circ"
    ));
    if !path.exists() {
        return;
    }
    let p = logisim_core::file::read_file(path).unwrap();
    let c = &p.circuits[0];
    let lib = p.all_circuits();
    let mut s = logisim_core::sim::Simulation::new();
    s.set_options(p.options);
    s.propagate_lib(c, &lib);
    for _ in 0..5000 {
        s.toggle_clocks_lib(c, &lib);
        s.propagate_lib(c, &lib);
    }
    let n = 150000;
    let t = Instant::now();
    for _ in 0..n {
        s.toggle_clocks_lib(c, &lib);
        s.propagate_lib(c, &lib);
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "RUST pong.circ: {:.0} ticks/s = {:.1} kHz",
        n as f64 / secs,
        n as f64 / secs / 2000.0
    );
}

/// Fast mode (`fastsim.rs`) on the same file:
/// `cargo test --release -p logisim-core --test bench_pong bench_pong_fast -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_pong_fast() {
    let path = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/pong/pong.circ"
    ));
    if !path.exists() {
        return;
    }
    let p = logisim_core::file::read_file(path).unwrap();
    let c = &p.circuits[0];
    let lib = p.all_circuits();
    let mut s = logisim_core::sim::Simulation::new();
    s.set_options(p.options);
    s.propagate_lib(c, &lib);
    let mut f = logisim_core::fastsim::FastSim::new(c, &lib, &s).unwrap();
    for _ in 0..5000 {
        f.toggle_clocks();
        f.propagate();
    }
    let n = 600000;
    let t = Instant::now();
    for _ in 0..n {
        f.toggle_clocks();
        f.propagate();
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "RUST FAST pong.circ: {:.0} ticks/s = {:.1} kHz",
        n as f64 / secs,
        n as f64 / secs / 2000.0
    );
}
