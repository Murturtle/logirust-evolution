//! Fast simulation mode (`fastsim.rs`) against the accurate engine (`sim.rs`): both start from
//! the same settled state and must agree on every settled value after each half tick (net values
//! at every port and wire end of every instance, register/flip-flop/counter state, RAM contents,
//! TTY text). Real-Time Clocks are removed for the exact comparison (their value depends on the
//! wall clock); `rtc_*` tests check them separately.
//!
//! `FASTSIM_REPORT=1 cargo test --release -p logisim-core --test fastsim_compare -- --nocapture`
//! prints one line per circuit.
//!
//! The `native_*` tests run the same comparisons with native compiled mode
//! (`FastSim::enable_native`); they skip when no C compiler is available.

use logisim_core::circuit::{Circuit, Kind};
use logisim_core::data::{Location, Value};
use logisim_core::fastsim::FastSim;
use logisim_core::file;
use logisim_core::sim::Simulation;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn repo(p: &str) -> PathBuf {
    Path::new(ROOT).join("../..").join(p)
}

/// Every observable value of a state tree, as (description, value) lines.
fn observe(sim: &Simulation, c: &Circuit, lib: &[&Circuit], path: &str, out: &mut Vec<String>) {
    macro_rules! push {
        ($w:expr, $v:expr $(,)?) => {
            out.push(format!("{path}/{}={}", $w, $v))
        };
    }
    for k in &c.components {
        for (i, p) in c.comp_ports(k).iter().enumerate() {
            push!(
                format!("{}@{}#{}", k.name(), k.loc, i),
                sim.value_at(p.loc).to_string(),
            );
        }
        match &k.kind {
            Kind::Register(_) | Kind::Counter(_) | Kind::FlipFlop(..) => push!(
                format!("state {}@{}", k.name(), k.loc),
                format!("{:?}", sim.ff_value(k.id)),
            ),
            Kind::Ram(_) => {
                let digest = sim.ram_contents(k.id).map(|m| {
                    let mut h = 0xcbf29ce484222325u64;
                    for a in 0..=m.last_offset() {
                        let v = m.get(a);
                        if v != 0 {
                            h = (h ^ a as u64).wrapping_mul(0x100000001b3);
                            h = (h ^ v as u64).wrapping_mul(0x100000001b3);
                        }
                    }
                    h
                });
                push!(format!("ram {}", k.loc), format!("{digest:?}"));
            }
            Kind::Video(_) => {
                // image digest (screen and, for Buffered RGB Video, every buffer) and cursor state
                let d = sim.video_state(k.id).map(|v| {
                    let mut h = 0xcbf29ce484222325u64;
                    for img in std::iter::once(&v.img).chain(&v.buffers) {
                        for y in 0..img.height() {
                            for x in 0..img.width() {
                                h = (h ^ u64::from(img.get(x, y))).wrapping_mul(0x100000001b3);
                            }
                        }
                    }
                    format!(
                        "{}x{} {h:x} {:?} {},{},{}",
                        v.img.width(),
                        v.img.height(),
                        v.last_clock,
                        v.last_x,
                        v.last_y,
                        v.color
                    )
                });
                push!(format!("state video {}", k.loc), format!("{d:?}"));
            }
            Kind::Tty(_) => {
                let text = sim.tty_state(k.id).map(|t| {
                    let rows: Vec<String> = (0..t.nr_rows()).map(|r| t.row_string(r)).collect();
                    format!("{rows:?} cursor {},{}", t.cursor_row(), t.cursor_column())
                });
                push!(format!("tty {}", k.loc), format!("{text:?}"));
            }
            Kind::Pin(_) => push!(
                format!("pin {}", k.loc),
                format!("{:?}", sim.pin_state(k.id).map(|p| (p.found, p.intended))),
            ),
            Kind::Subcircuit(a) => {
                if let (Some(cc), Some(ch)) =
                    (lib.iter().find(|x| x.is_target_of(a)), sim.child(k.id))
                {
                    observe(ch, cc, lib, &format!("{path}/{}@{}", a.name, k.loc), out);
                }
            }
            _ => {}
        }
    }
    for w in &c.wires {
        push!(format!("wire {}", w.e0), sim.value_at(w.e0).to_string());
    }
}

/// Removes every Real-Time Clock (for the exact comparison only).
fn strip_rtc(c: &mut Circuit) -> usize {
    let ids: Vec<u32> = c
        .components
        .iter()
        .filter(|k| matches!(k.kind, Kind::Rtc(_)))
        .map(|k| k.id)
        .collect();
    for id in &ids {
        c.remove_component(*id);
    }
    ids.len()
}

/// A fast engine for `sim`, switched to native code when `native` is set.
fn engine(
    root: &Circuit,
    lib: &[&Circuit],
    sim: &Simulation,
    native: bool,
) -> Result<FastSim, String> {
    let mut f = FastSim::new(root, lib, sim).map_err(|e| e.0)?;
    if native {
        f.enable_native().map_err(|e| e.0)?;
    }
    Ok(f)
}

/// Whether native mode can be tested here (a C compiler is installed).
fn native_available() -> bool {
    let c = Circuit::new("main");
    let lib = [&c];
    let mut sim = Simulation::new();
    sim.propagate_lib(&c, &lib);
    match engine(&c, &lib, &sim, true) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("skipping native mode: {e}");
            false
        }
    }
}

#[derive(Debug, Default)]
struct Outcome {
    unsupported: Option<String>,
    steps: usize,
    /// (step, first differing lines)
    mismatch: Option<(usize, Vec<String>)>,
    accurate_osc: usize,
    fast_osc: usize,
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

/// Runs both engines side by side for `steps` half ticks (each step pokes one random root input
/// pin when `poke` is set, then toggles the clocks) and compares after every step.
fn compare(path: &Path, steps: usize, poke: bool) -> Outcome {
    compare_mode(path, steps, poke, false)
}

fn compare_mode(path: &Path, steps: usize, poke: bool, native: bool) -> Outcome {
    let mut project = file::read_file(path).unwrap();
    for c in project
        .circuits
        .iter_mut()
        .chain(project.lib_circuits.iter_mut())
    {
        strip_rtc(c);
    }
    let main = project.main.clone();
    let lib = project.all_circuits();
    let root = *lib.iter().find(|c| c.name == main).unwrap_or(&lib[0]);
    let mut a = Simulation::new();
    a.set_options(project.options);
    a.propagate_lib(root, &lib);
    let mut out = Outcome::default();
    if a.is_oscillating() {
        out.accurate_osc += 1;
        return out;
    }
    let mut b = a.snapshot();
    let mut f = match engine(root, &lib, &b, native) {
        Ok(f) => f,
        Err(e) => {
            out.unsupported = Some(e);
            return out;
        }
    };
    let inputs: Vec<(u32, i32)> = root
        .components
        .iter()
        .filter_map(|k| match &k.kind {
            Kind::Pin(p) if !p.output => Some((k.id, p.width.width())),
            _ => None,
        })
        .collect();
    // The seed must not depend on where the repository lives: use the path length below the
    // crate directory (plus 55, the crate path length of the original checkout, so the poke
    // sequences are the ones the known-difference list was made with).
    let full = path.to_string_lossy();
    let below = full.strip_prefix(ROOT).map_or(full.len(), |r| r.len() + 55);
    let mut rng = Lcg(0x5eed ^ below as u64);
    for step in 0..steps {
        if poke && !inputs.is_empty() && rng.next().is_multiple_of(2) {
            let (id, w) = inputs[(rng.next() as usize) % inputs.len()];
            let r = rng.next();
            let v = if r.is_multiple_of(7) {
                Value::create_unknown(logisim_core::data::BitWidth::create(w))
            } else {
                Value::create_known_width(w, (r as i64) ^ ((rng.next() as i64) << 31))
            };
            a.poke_pin(root, id, v);
            if step.is_multiple_of(3) {
                // the UI path: write the state back, poke the `Simulation`, re-import
                f.store(&mut b);
                b.poke_pin(root, id, v);
                f.load(&b);
            } else {
                f.poke_pin(id, v);
            }
        }
        a.toggle_clocks_lib(root, &lib);
        a.propagate_lib(root, &lib);
        f.toggle_clocks();
        f.propagate();
        out.steps = step + 1;
        if a.is_oscillating() {
            out.accurate_osc += 1;
        }
        if f.is_oscillating() {
            out.fast_osc += 1;
        }
        if a.is_oscillating() || f.is_oscillating() {
            // the two engines stop a loop at different points: resynchronize
            f.store(&mut b);
            b = a.snapshot();
            if a.is_oscillating() {
                // the accurate state is mid-propagation; compare again later from scratch
                return out;
            }
            f = engine(root, &lib, &b, native).unwrap();
            continue;
        }
        f.store(&mut b);
        let (mut va, mut vb) = (Vec::new(), Vec::new());
        observe(&a, root, &lib, "", &mut va);
        observe(&b, root, &lib, "", &mut vb);
        if va != vb {
            let diff: Vec<String> = va
                .iter()
                .zip(&vb)
                .filter(|(x, y)| x != y)
                .take(
                    std::env::var("DIFFS")
                        .ok()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(6),
                )
                .map(|(x, y)| format!("accurate {x} | fast {y}"))
                .collect();
            out.mismatch = Some((step + 1, diff));
            return out;
        }
    }
    out
}

fn report(name: &str, o: &Outcome) -> String {
    if let Some(u) = &o.unsupported {
        return format!("{name}: UNSUPPORTED ({u})");
    }
    match &o.mismatch {
        Some((s, d)) => format!("{name}: DIFFER at half tick {s}: {}", d.join("; ")),
        None => format!(
            "{name}: agree over {} half ticks (oscillating: accurate {}, fast {})",
            o.steps, o.accurate_osc, o.fast_osc
        ),
    }
}

fn verbose() -> bool {
    std::env::var("FASTSIM_REPORT").is_ok()
}

#[test]
fn fast_matches_accurate_on_cpu() {
    let p = repo("cpu.circ");
    if !p.exists() {
        return;
    }
    let steps = if cfg!(debug_assertions) { 300 } else { 6000 };
    let o = compare(&p, steps, false);
    println!("{}", report("cpu.circ", &o));
    assert!(o.unsupported.is_none(), "{}", report("cpu.circ", &o));
    assert!(o.mismatch.is_none(), "{}", report("cpu.circ", &o));
}

#[test]
fn native_matches_accurate_on_cpu() {
    let p = repo("cpu.circ");
    if !p.exists() || !native_available() {
        return;
    }
    let steps = if cfg!(debug_assertions) { 300 } else { 6000 };
    let o = compare_mode(&p, steps, false, true);
    println!("{}", report("cpu.circ (native)", &o));
    assert!(o.unsupported.is_none(), "{}", report("cpu.circ", &o));
    assert!(o.mismatch.is_none(), "{}", report("cpu.circ", &o));
}

#[test]
fn native_matches_accurate_on_pong() {
    let p = Path::new(ROOT).join("tests/golden/pong/pong.circ");
    if !p.exists() || !native_available() {
        return;
    }
    let steps = if cfg!(debug_assertions) { 200 } else { 3000 };
    let o = compare_mode(&p, steps, false, true);
    println!("{}", report("pong.circ (native)", &o));
    assert!(
        o.unsupported.is_none() && o.mismatch.is_none(),
        "{}",
        report("pong.circ", &o)
    );
}

#[test]
fn fast_matches_accurate_on_pong() {
    let p = Path::new(ROOT).join("tests/golden/pong/pong.circ");
    if !p.exists() {
        return;
    }
    let steps = if cfg!(debug_assertions) { 200 } else { 3000 };
    let o = compare(&p, steps, false);
    println!("{}", report("pong.circ", &o));
    assert!(
        o.unsupported.is_none() && o.mismatch.is_none(),
        "{}",
        report("pong.circ", &o)
    );
}

/// Circuits where the fast engine is known to differ (timing-dependent behaviour); each entry
/// is explained in QUIRKS.md "Fast simulation mode".
const KNOWN_DIFFERENT: &[&str] = &[
    // An input pin drives a Register's clock and (through a contended net) its enable: both
    // change in the same instant. The accurate engine evaluates the clock edge before the
    // enable turns E and does not load; fast mode samples the settled enable (E) and loads.
    "mix2/x118.circ",
    // An input pin, a Counter's output, its carry and its own data input share one net (three
    // drivers in contention, fed back into the counter): the result depends on the order in
    // which the drivers update.
    "mixmem/x43.circ",
    // A D flip-flop's inverted output drives its own clock net, in contention with an input
    // pin: the flip-flop clocks itself through its own output delay (5 in Java, none here).
    "rng/x92.circ",
];

fn run_dir(
    dir: &Path,
    steps: usize,
    poke: bool,
    native: bool,
    totals: &mut [usize; 4],
    bad: &mut Vec<String>,
) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "circ"))
        .collect();
    files.sort();
    for p in files {
        let name = format!(
            "{}/{}",
            dir.file_name().unwrap().to_string_lossy(),
            p.file_name().unwrap().to_string_lossy()
        );
        let o = compare_mode(&p, steps, poke, native);
        let line = report(&name, &o);
        if verbose() {
            println!("{line}");
        }
        if let Some(why) = &o.unsupported {
            totals[1] += 1;
            if native && !why.contains("not supported by fast") {
                // native mode must accept every circuit fast mode accepts
                let fast = compare_mode(&p, 1, false, false);
                if fast.unsupported.is_none() {
                    bad.push(line.clone());
                }
            }
        } else if o.mismatch.is_some() {
            totals[2] += 1;
            if !KNOWN_DIFFERENT.contains(&name.as_str()) {
                bad.push(line);
            }
        } else if o.accurate_osc > 0 {
            totals[3] += 1;
        } else {
            totals[0] += 1;
        }
    }
}

#[test]
fn fast_matches_accurate_on_samples_and_goldens() {
    samples_and_goldens(false);
}

#[test]
fn native_matches_accurate_on_samples_and_goldens() {
    if native_available() {
        samples_and_goldens(true);
    }
}

fn samples_and_goldens(native: bool) {
    let steps = if cfg!(debug_assertions) { 12 } else { 40 };
    let mut totals = [0usize; 4];
    let mut bad = Vec::new();
    run_dir(
        &repo("samples"),
        steps * 4,
        true,
        native,
        &mut totals,
        &mut bad,
    );
    let gdir = Path::new(ROOT).join("tests/golden");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&gdir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for d in dirs {
        run_dir(&d, steps, true, native, &mut totals, &mut bad);
    }
    println!(
        "{}: {} agree, {} unsupported, {} differ, {} accurate engine oscillates",
        if native { "native" } else { "fastsim" },
        totals[0],
        totals[1],
        totals[2],
        totals[3]
    );
    for b in &bad {
        println!("{b}");
    }
    assert!(bad.is_empty(), "{} unexpected disagreements", bad.len());
}

fn rtc_value(f: &FastSim, path: &[u32], loc: Location) -> i64 {
    let v = f.value_at(path, loc);
    assert!(v.is_fully_defined(), "RTC output {v}");
    v.to_long_value()
}

fn now(seconds: bool) -> i64 {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    if seconds {
        d.as_secs() as i64
    } else {
        d.as_millis() as i64
    }
}

/// Both RTC variants (milliseconds, seconds) keep advancing while fast mode runs.
#[test]
fn rtc_runs_in_fast_mode() {
    use logisim_core::std::rtc::RtcAttributes;
    let mut c = Circuit::new("main");
    let ms = Location::create(100, 100, true);
    let secs = Location::create(100, 200, true);
    c.add_component(ms, Kind::Rtc(RtcAttributes::default()));
    c.add_component(
        secs,
        Kind::Rtc(RtcAttributes {
            seconds: true,
            ..RtcAttributes::default()
        }),
    );
    let lib = [&c];
    let mut sim = Simulation::new();
    sim.propagate_lib(&c, &lib);
    let mut f = FastSim::new(&c, &lib, &sim).unwrap();
    assert!(f.rtc_pending());
    f.propagate();
    let m0 = rtc_value(&f, &[], ms);
    assert!((m0 - now(false)).abs() < 1000, "ms value {m0}");
    assert!((rtc_value(&f, &[], secs) - now(true)).abs() <= 1);
    std::thread::sleep(std::time::Duration::from_millis(30));
    f.propagate();
    let m1 = rtc_value(&f, &[], ms);
    assert!(m1 >= m0 + 25, "RTC did not advance: {m0} -> {m1}");
    assert!((m1 - now(false)).abs() < 20, "{m1}");
    // within 10 ms of the last refresh it keeps its value (Simulation::rtc_poll's period)
    f.propagate();
    assert!(rtc_value(&f, &[], ms) - m1 < 10);
    // seconds variant: wait for the next second
    let s0 = rtc_value(&f, &[], secs);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(2500);
    while rtc_value(&f, &[], secs) == s0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
        f.propagate();
    }
    assert_eq!(rtc_value(&f, &[], secs), s0 + 1);
    // stored back, the accurate engine shows the same value
    f.store(&mut sim);
    assert_eq!(sim.value_at(ms), f.value_at(&[], ms));
}

/// The RTCs of cpu.circ (inside the CPU subcircuit) advance in fast mode and agree with the
/// accurate engine within the refresh tolerance.
#[test]
fn rtc_runs_in_cpu_subcircuit() {
    let p = repo("cpu.circ");
    if !p.exists() {
        return;
    }
    let project = file::read_file(&p).unwrap();
    let lib = project.all_circuits();
    let root = *lib.iter().find(|c| c.name == project.main).unwrap();
    let mut a = Simulation::new();
    a.set_options(project.options);
    a.propagate_lib(root, &lib);
    let b = a.snapshot();
    let mut f = FastSim::new(root, &lib, &b).unwrap();
    assert!(f.rtc_pending());
    // every RTC of the instantiated hierarchy: (path, port location, seconds?)
    let mut rtcs = Vec::new();
    fn walk(
        c: &Circuit,
        lib: &[&Circuit],
        path: &mut Vec<u32>,
        out: &mut Vec<(Vec<u32>, Location, bool)>,
    ) {
        for k in &c.components {
            match &k.kind {
                Kind::Rtc(a) => out.push((path.clone(), c.comp_ports(k)[0].loc, a.seconds)),
                Kind::Subcircuit(a) => {
                    if let Some(cc) = lib.iter().find(|x| x.is_target_of(a)) {
                        path.push(k.id);
                        walk(cc, lib, path, out);
                        path.pop();
                    }
                }
                _ => {}
            }
        }
    }
    walk(root, &lib, &mut Vec::new(), &mut rtcs);
    assert!(!rtcs.is_empty());
    let read_a = |a: &Simulation, path: &[u32], loc: Location| {
        let mut s = a;
        for id in path {
            s = s.child(*id).unwrap();
        }
        s.value_at(loc).to_long_value()
    };
    let first: Vec<i64> = rtcs.iter().map(|(p, l, _)| rtc_value(&f, p, *l)).collect();
    let t = std::time::Instant::now();
    while t.elapsed() < std::time::Duration::from_millis(60) {
        for _ in 0..50 {
            a.toggle_clocks_lib(root, &lib);
            a.propagate_lib(root, &lib);
            f.toggle_clocks();
            f.propagate();
        }
    }
    for (i, (path, loc, seconds)) in rtcs.iter().enumerate() {
        let fv = rtc_value(&f, path, *loc);
        let av = read_a(&a, path, *loc);
        let tol = if *seconds { 1 } else { 30 };
        assert!((fv - now(*seconds)).abs() <= tol, "fast RTC {fv}");
        assert!((fv - av).abs() <= tol, "fast {fv} vs accurate {av}");
        if !seconds {
            assert!(
                fv >= first[i] + 40,
                "RTC did not advance: {} -> {fv}",
                first[i]
            );
        }
    }
}

/// Engine-side state of the Telnet servers, swapped in and out so both engines can run side by
/// side on the same (process-wide, per-port) servers.
type TelnetStates = Vec<logisim_core::std::telnet::ServerState>;

fn telnet_swap(servers: &[std::sync::Arc<logisim_core::std::telnet::Server>], to: &TelnetStates) {
    for (s, st) in servers.iter().zip(to) {
        s.restore_state(st);
    }
}

fn telnet_save(servers: &[std::sync::Arc<logisim_core::std::telnet::Server>]) -> TelnetStates {
    servers.iter().map(|s| s.save_state()).collect()
}

/// Runs one half tick of each engine on its own copy of the Telnet server state and, when
/// `inject` is given, first feeds the same bytes to the input server of both.
#[allow(clippy::too_many_arguments)]
fn telnet_step(
    servers: &[std::sync::Arc<logisim_core::std::telnet::Server>],
    inject: Option<(usize, &[u8])>,
    a: &mut Simulation,
    sa: &mut TelnetStates,
    f: &mut FastSim,
    sf: &mut TelnetStates,
    root: &Circuit,
    lib: &[&Circuit],
) {
    telnet_swap(servers, sa);
    if let Some((k, bytes)) = inject {
        servers[k].inject(bytes);
    }
    a.toggle_clocks_lib(root, lib);
    a.propagate_lib(root, lib);
    *sa = telnet_save(servers);
    telnet_swap(servers, sf);
    if let Some((k, bytes)) = inject {
        servers[k].inject(bytes);
    }
    f.toggle_clocks();
    f.propagate();
    *sf = telnet_save(servers);
}

/// A Telnet part (port `port`, buffer `buflen`) with input pins on IN/WR/RD, a clock on CLK
/// and output pins on OUT/AVAIL: (circuit, [IN, WR, RD] pin ids, Telnet port locations).
fn telnet_circuit(port: i32, buflen: i32) -> (Circuit, [u32; 3], Vec<Location>) {
    use logisim_core::circuit::PinAttributes;
    use logisim_core::data::BitWidth;
    use logisim_core::std::telnet::{self, TelnetAttributes};
    use logisim_core::std::wiring::ClockAttributes;
    let mut c = Circuit::new("main");
    let at = Location::create(200, 200, true);
    let tel = c.add_component(
        at,
        Kind::Telnet(TelnetAttributes {
            port,
            buflen,
            ..TelnetAttributes::default()
        }),
    );
    let ports: Vec<Location> = c
        .comp_ports(c.component(tel).unwrap())
        .iter()
        .map(|p| p.loc)
        .collect();
    let input = |w: i32| {
        Kind::Pin(PinAttributes {
            width: BitWidth::create(w),
            ..PinAttributes::new(false)
        })
    };
    let pin_in = c.add_component(ports[telnet::IN], input(8));
    let pin_wr = c.add_component(ports[telnet::WR], input(1));
    let pin_rd = c.add_component(ports[telnet::RD], input(1));
    c.add_component(ports[telnet::CLK], Kind::Clock(ClockAttributes::default()));
    c.add_component(
        ports[telnet::OUT],
        Kind::Pin(PinAttributes {
            width: BitWidth::create(8),
            ..PinAttributes::new(true)
        }),
    );
    c.add_component(ports[telnet::AVAIL], Kind::Pin(PinAttributes::new(true)));
    (c, [pin_in, pin_wr, pin_rd], ports)
}

/// A Telnet part on its own (clock, pins on IN/WR/RD, output pins on OUT/AVAIL, a 4-byte
/// buffer): both engines agree tick by tick on every value, on the buffer and on the bytes sent,
/// with random pokes and random received bytes. Skips when the port cannot be opened.
#[test]
fn telnet_matches_accurate_tick_by_tick() {
    telnet_tick_by_tick(47913, false);
}

#[test]
fn native_telnet_matches_accurate_tick_by_tick() {
    if native_available() {
        telnet_tick_by_tick(47915, true);
    }
}

#[allow(non_snake_case)]
fn telnet_tick_by_tick(PORT: i32, native: bool) {
    use logisim_core::std::telnet;
    let srv = match telnet::server(PORT, 4) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("skipping: port {PORT}: {e}");
            return;
        }
    };
    let (c, [pin_in, pin_wr, pin_rd], ports) = telnet_circuit(PORT, 4);
    let lib = [&c];
    let servers = [srv.clone()];
    srv.set_capture(true);
    let mut a = Simulation::new();
    a.propagate_lib(&c, &lib);
    let mut b = a.snapshot();
    let mut f = engine(&c, &lib, &b, native).unwrap();
    assert!(f.telnet_pending());
    let mut sa = telnet_save(&servers);
    let mut sf = sa.clone();
    let mut rng = Lcg(0x7e1e);
    let (mut sent, mut avail_seen) = (0usize, 0usize);
    for step in 0..600usize {
        let r = rng.next();
        let (id, v) = match r % 4 {
            0 => (
                pin_in,
                Value::create_known_width(8, (rng.next() & 0xff) as i64),
            ),
            1 => (
                pin_wr,
                Value::create_known_width(1, (rng.next() & 1) as i64),
            ),
            2 => (
                pin_rd,
                Value::create_known_width(1, (rng.next() & 1) as i64),
            ),
            _ => (u32::MAX, Value::NIL),
        };
        if id != u32::MAX {
            a.poke_pin(&c, id, v);
            if step.is_multiple_of(3) {
                f.store(&mut b);
                b.poke_pin(&c, id, v);
                f.load(&b);
            } else {
                f.poke_pin(id, v);
            }
        }
        let bytes: Vec<u8> = (0..rng.next() % 3).map(|_| rng.next() as u8).collect();
        let inject = rng.next().is_multiple_of(5).then_some((0usize, &bytes[..]));
        telnet_step(&servers, inject, &mut a, &mut sa, &mut f, &mut sf, &c, &lib);
        f.store(&mut b);
        let (mut va, mut vb) = (Vec::new(), Vec::new());
        observe(&a, &c, &lib, "", &mut va);
        observe(&b, &c, &lib, "", &mut vb);
        assert_eq!(va, vb, "half tick {}", step + 1);
        assert_eq!(sa, sf, "server state after half tick {}", step + 1);
        sent = sa[0].sent.as_ref().map_or(0, |s| s.len());
        if a.value_at(ports[telnet::AVAIL]) == Value::TRUE {
            avail_seen += 1;
        }
    }
    srv.set_capture(false);
    // the run exercised writing and reading
    assert!(sent > 10, "only {sent} bytes sent");
    assert!(avail_seen > 10, "AVAIL high only {avail_seen} times");
}

/// cpuwithtelnet.circ (private, skipped when missing): the CPU with a Telnet input on 8000 and
/// a Telnet output on 4000. Both engines get the same bytes on 8000 at the same half tick
/// (injected into the server, not over the network) and must agree on every value, the TTY text
/// and the bytes sent on 4000. Ignored: it opens ports 8000 and 4000.
/// `cargo test --release -p logisim-core --test fastsim_compare telnet_cpu -- --ignored --nocapture`
#[test]
#[ignore]
fn telnet_cpu_fast_matches_accurate() {
    telnet_cpu_compare([19200, 19201], false);
}

/// `telnet_cpu_fast_matches_accurate` with native compiled mode (ports 19202, 19203).
#[test]
#[ignore]
fn telnet_cpu_native_matches_accurate() {
    if native_available() {
        telnet_cpu_compare([19202, 19203], true);
    }
}

fn telnet_cpu_compare(ports: [i32; 2], native: bool) {
    let p = repo("cpuwithtelnet.circ");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return;
    }
    let mut servers = Vec::new();
    for port in ports {
        match logisim_core::std::telnet::server(port, 1024) {
            Ok(s) => servers.push(s),
            Err(e) => {
                eprintln!("skipping: port {port}: {e}");
                return;
            }
        }
    }
    let steps: usize = std::env::var("TELNET_STEPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(if cfg!(debug_assertions) { 2000 } else { 60000 });
    let every = std::env::var("EVERY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(50);
    let text = std::fs::read_to_string(&p)
        .unwrap()
        .replace(
            "name=\"Telnet\"/>",
            &format!(
                "name=\"Telnet\">\n<a name=\"port\" val=\"{}\"/>\n</comp>",
                ports[0]
            ),
        )
        .replace(
            "\"port\" val=\"4000\"",
            &format!("\"port\" val=\"{}\"", ports[1]),
        );
    let mut project = file::read(&text).unwrap();
    for c in project
        .circuits
        .iter_mut()
        .chain(project.lib_circuits.iter_mut())
    {
        strip_rtc(c);
    }
    let lib = project.all_circuits();
    let root = *lib.iter().find(|c| c.name == project.main).unwrap();
    for s in &servers {
        s.set_capture(true);
    }
    let mut a = Simulation::new();
    a.set_options(project.options);
    a.propagate_lib(root, &lib);
    // `TELNET_IMG`: a headerless byte-per-line program for the 24-bit RAM
    if let Ok(img) = std::env::var("TELNET_IMG") {
        let mut raw = b"v2.0 raw\n".to_vec();
        raw.extend(std::fs::read(img).unwrap());
        for k in &root.components {
            if let Kind::Ram(m) = &k.kind {
                if m.addr_bits.width() == 24 {
                    let d = logisim_core::std::hexfile::decode(&raw, 24, 8, None).unwrap();
                    assert!(a.load_mem_image(root, k.id, &d.mem));
                }
            }
        }
        a.propagate_lib(root, &lib);
    }
    let mut b = a.snapshot();
    let t0 = std::time::Instant::now();
    let mut f = engine(root, &lib, &b, native).unwrap();
    if native {
        println!(
            "native: {:?} (compiled ops, C bytes, compile ms) in {:.0} ms",
            f.native_info(),
            t0.elapsed().as_secs_f64() * 1000.0
        );
    }
    assert!(f.telnet_pending());
    let mut sa = telnet_save(&servers);
    let mut sf = sa.clone();
    let inputs: &[(usize, &[u8])] = &[
        (1000, b"help\r\n"),
        (steps / 4, b"abc"),
        (steps / 4 + 1, b"def\r\n"),
        (steps / 2, b"The quick brown fox\r\n"),
        (3 * steps / 4, b"x\r\ny\r\n"),
    ];
    let mut checks = 0;
    for step in 0..steps {
        let inject = inputs
            .iter()
            .find(|(s, _)| *s == step)
            .map(|(_, b)| (0usize, *b));
        telnet_step(
            &servers, inject, &mut a, &mut sa, &mut f, &mut sf, root, &lib,
        );
        if (step + 1) % every == 0 || step + 1 == steps {
            assert!(
                !a.is_oscillating() && !f.is_oscillating(),
                "oscillation at {step}"
            );
            f.store(&mut b);
            let (mut va, mut vb) = (Vec::new(), Vec::new());
            observe(&a, root, &lib, "", &mut va);
            observe(&b, root, &lib, "", &mut vb);
            if va != vb {
                let diff: Vec<String> = va
                    .iter()
                    .zip(&vb)
                    .filter(|(x, y)| x != y)
                    .take(
                        std::env::var("DIFFS")
                            .ok()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(6),
                    )
                    .map(|(x, y)| format!("accurate {x} | fast {y}"))
                    .collect();
                panic!("half tick {}: {}", step + 1, diff.join("; "));
            }
            assert_eq!(sa, sf, "Telnet server state after half tick {}", step + 1);
            checks += 1;
        }
    }
    for s in &servers {
        s.set_capture(false);
    }
    let out = sa[1].sent.clone().unwrap_or_default();
    let mut tty = Vec::new();
    for k in &root.components {
        if let Some(t) = a.tty_state(k.id) {
            tty.extend((0..t.nr_rows()).map(|r| t.row_string(r)));
        }
    }
    println!(
        "telnet cpu{}: {steps} half ticks, {checks} checks agree; 8000 buffer {:?}, 4000 sent {} \
         bytes {:?}; tty {:?}",
        if native { " (native)" } else { "" },
        sa[0].data,
        out.len(),
        String::from_utf8_lossy(&out[..out.len().min(200)]),
        tty.iter()
            .filter(|r| !r.trim().is_empty())
            .collect::<Vec<_>>()
    );
}

/// Over a real socket: bytes a client sends re-run the Telnet part in fast mode although no net
/// changed (`telnet_poll`), and a write on the clock edge reaches the client. Skips when the
/// port cannot be opened.
#[test]
fn telnet_socket_in_fast_mode() {
    telnet_socket(47914, false);
}

#[test]
fn telnet_socket_in_native_mode() {
    if native_available() {
        telnet_socket(47916, true);
    }
}

#[allow(non_snake_case)]
fn telnet_socket(PORT: i32, native: bool) {
    use logisim_core::std::telnet;
    use std::io::{Read, Write};
    let srv = match telnet::server(PORT, 16) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("skipping: port {PORT}: {e}");
            return;
        }
    };
    let (c, [pin_in, pin_wr, _], ports) = telnet_circuit(PORT, 16);
    let lib = [&c];
    let mut sim = Simulation::new();
    sim.propagate_lib(&c, &lib);
    let mut f = engine(&c, &lib, &sim, native).unwrap();
    assert_eq!(f.value_at(&[], ports[telnet::AVAIL]), Value::FALSE);
    let Ok(mut client) = std::net::TcpStream::connect(("127.0.0.1", PORT as u16)) else {
        eprintln!("skipping: cannot connect to port {PORT}");
        return;
    };
    client.write_all(b"hi").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while srv.received.load(std::sync::atomic::Ordering::SeqCst) < 2
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // no clock tick, no poke: only the received bytes make the part run again
    f.propagate();
    assert_eq!(f.value_at(&[], ports[telnet::AVAIL]), Value::TRUE);
    // write 'A' on the next rising edge
    f.poke_pin(pin_in, Value::create_known_width(8, 65));
    f.poke_pin(pin_wr, Value::TRUE);
    f.propagate();
    for _ in 0..2 {
        f.toggle_clocks();
        f.propagate();
    }
    client
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let mut b = [0u8; 1];
    client.read_exact(&mut b).unwrap();
    assert_eq!(b[0], b'A');
    // the bookkeeping survives a round trip through the `Simulation`
    f.store(&mut sim);
    assert!(sim.telnet_pending());
    f.load(&sim);
    assert!(f.telnet_pending());
}
