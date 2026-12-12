//! Renders circuits with the Cairo backend and compares against PNGs produced by the ORIGINAL
//! Java painters (tools/golden/GoldenPng.java: same bounds rule, state shown, no antialiasing,
//! text antialiasing off for comparability). Differences are limited to a few edge pixels on
//! curves; the thresholds guard against regressions, not exactness.

use logisim_core::file;
use logisim_core::sim::Simulation;
use logisim_gfx::render::render_circuit_png;

fn load_pixels(path: &str) -> (i32, i32, Vec<u8>) {
    let mut f = std::fs::File::open(path).unwrap();
    let s = cairo::ImageSurface::create_from_png(&mut f).unwrap();
    let (w, h, stride) = (s.width(), s.height(), s.stride());
    let mut s = s;
    let data = s.data().unwrap();
    let mut out = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let o = (y * stride + x * 4) as usize;
            out.extend_from_slice(&[data[o + 2], data[o + 1], data[o]]); // BGRx -> RGB
        }
    }
    (w, h, out)
}

fn check(name: &str, max_percent: f64) {
    // Java's reference was rendered with non-antialiased text.
    std::env::set_var("LOGI_TEXT_AA", "0");
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/png");
    let xml = std::fs::read_to_string(format!("{dir}/{name}.circ")).unwrap();
    let project = file::read(&xml).unwrap();
    let root = project
        .circuits
        .iter()
        .position(|c| c.name == project.main)
        .unwrap_or(0);
    let circuit = &project.circuits[root];
    let lib = project.all_circuits();
    let mut sim = Simulation::new();
    sim.propagate_lib(circuit, &lib);
    let out = std::env::temp_dir().join(format!("logisim-conformance-{name}.png"));
    render_circuit_png(circuit, &sim, out.to_str().unwrap()).unwrap();
    let (w1, h1, a) = load_pixels(&format!("{dir}/{name}.png"));
    let (w2, h2, b) = load_pixels(out.to_str().unwrap());
    assert_eq!((w1, h1), (w2, h2), "{name}: image size differs from Java");
    let (mut ink, mut diff) = (0u32, 0u32);
    for (p, q) in a.chunks(3).zip(b.chunks(3)) {
        let inkp = p != [255, 255, 255];
        let inkq = q != [255, 255, 255];
        if inkp || inkq {
            ink += 1;
        }
        let d: i32 = p
            .iter()
            .zip(q)
            .map(|(x, y)| (i32::from(*x) - i32::from(*y)).abs())
            .sum();
        if d > 96 {
            diff += 1;
        }
    }
    let pct = 100.0 * f64::from(diff) / f64::from(ink.max(1));
    assert!(
        pct <= max_percent,
        "{name}: {diff}/{ink} ink pixels differ ({pct:.2}% > {max_percent}%)"
    );
}

#[test]
fn basic_gates() {
    check("basic_gates", 13.0);
}
#[test]
fn clock_demo() {
    check("clock_demo", 6.0);
}
#[test]
fn random_circuit_c0() {
    check("c0", 2.0);
}
#[test]
fn random_circuit_c3() {
    check("c3", 2.0);
}
#[test]
fn supplies_and_constants() {
    check("supplies", 4.0);
}
#[test]
fn labels() {
    check("labels", 11.0);
}
#[test]
fn pull_resistors() {
    check("pull", 4.0);
}
#[test]
fn splitters() {
    check("splitters", 2.0);
}
#[test]
fn bus_pins() {
    check("buspins", 2.0);
}
#[test]
fn flip_flops() {
    check("flipflops", 6.0);
}

#[test]
fn plexers() {
    check("plexers", 6.0);
}

#[test]
fn registers() {
    check("registers", 6.0);
}

#[test]
fn buffers() {
    check("buffers", 8.0);
}

#[test]
fn parity() {
    check("parity", 3.0);
}

#[test]
fn tunnels() {
    check("tunnels", 4.0);
}

#[test]
fn hierarchy() {
    check("hierarchy", 5.0);
}

#[test]
fn io_components() {
    check("io", 4.0);
}

#[test]
fn arithmetic() {
    check("arith", 4.0);
}

#[test]
fn counters() {
    check("counter", 5.0);
}

#[test]
fn misc_components() {
    check("misc", 5.0);
}

#[test]
fn segment_displays() {
    check("segments", 5.0);
}

/// RGB Video: every colour model, two sizes and scales, plus the default 128x128 (no cursor:
/// the blinking cursor follows the wall clock). One propagate only, so the screens are black in
/// both (the first propagate sees the constants still unknown and uses up the first edge).
#[test]
fn video() {
    check("video", 3.0);
}

#[test]
fn memory() {
    check("memory", 1.0);
}

/// A whole game: custom-appearance subcircuits (`<appear>` shapes), LED matrix, joysticks,
/// buzzer, comparators, adders, tunnels.
#[test]
fn pong_game() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/png/pong.circ");
    if !std::path::Path::new(fixture).exists() {
        return; // the fixture is not kept in the public repository
    }
    check("pong", 2.0);
}
