//! The simulation thread of auto-tick (`Simulator.SimThread`): while auto-ticking, the
//! `Simulation` lives on a worker thread that ticks at the requested frequency; the UI shows
//! periodic snapshots. Any UI action that needs the real state first stops the worker and takes
//! the simulation back (`EditorState::reclaim_sim`); the frame timer restarts it afterwards.

use crate::state::{self, EditorState, Shared};
use logisim_core::circuit::Circuit;
use logisim_core::sim::Simulation;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Moves values that contain `Rc`s between threads. Sound here because every `Rc` inside a
/// `Simulation` belongs to that one hierarchy, which moves as a whole (the original is replaced
/// by a deep snapshot before the move).
struct Sendable<T>(T);
unsafe impl<T> Send for Sendable<T> {}

struct Shared_ {
    stop: AtomicBool,
    want_snapshot: AtomicBool,
    /// f64 bits
    freq: AtomicU64,
    ticks: AtomicU64,
    last_tick_ns: AtomicI64,
    /// the circuit has no clock any more (`hasClocks` false)
    died: AtomicBool,
    snapshot: Mutex<Option<Sendable<Simulation>>>,
    /// Set when fast mode was requested but the circuit cannot use it.
    fast_note: Mutex<Option<String>>,
}

pub struct Worker {
    shared: Arc<Shared_>,
    handle: std::thread::JoinHandle<Sendable<Simulation>>,
    fingerprint: u64,
    seen_ticks: u64,
}

/// Identifies the circuits/history the worker was started with; a change means the worker's
/// copy of the circuits is stale.
fn fingerprint(s: &EditorState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.circuit.version().hash(&mut h);
    s.circuit.name.hash(&mut h);
    s.circuit.components.len().hash(&mut h);
    for o in &s.others {
        o.version().hash(&mut h);
        o.name.hash(&mut h);
    }
    s.fast_mode.hash(&mut h);
    s.native_mode.hash(&mut h);
    s.cur_index.hash(&mut h);
    s.undo.len().hash(&mut h);
    s.redo.len().hash(&mut h);
    h.finish()
}

#[allow(clippy::too_many_arguments)]
fn run(
    sh: Arc<Shared_>,
    mut sim: Simulation,
    circuit: Circuit,
    others: Vec<Circuit>,
    options: logisim_core::sim::SimOptions,
    log: crate::logwin::LogShared,
    fast: bool,
    native: bool,
) -> Sendable<Simulation> {
    let lib: Vec<&Circuit> = others.iter().chain(std::iter::once(&circuit)).collect();
    sim.set_options(options);
    sim.propagate_lib(&circuit, &lib); // settle before the first tick
                                       // Fast mode (port extension): precompiled engine; on `Err` the accurate engine carries on.
    let mut fast_sim = if fast || native {
        match logisim_core::fastsim::FastSim::new(&circuit, &lib, &sim) {
            Ok(mut f) => {
                // Native compiled mode: compiled here, on the simulation thread (once per process)
                if native {
                    match f.enable_native() {
                        Ok(()) => {
                            if let Some((ops, bytes, ms)) = f.native_info() {
                                if ms > 0.0 {
                                    eprintln!(
                                        "Native mode: {ops} components compiled ({} kB of C) \
                                         in {ms:.0} ms",
                                        bytes / 1024
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            eprintln!("Native mode not used: {}", e.0);
                            *sh.fast_note.lock().unwrap() = Some(format!(
                                "Native mode is NOT active: running fast mode\n{}",
                                e.0
                            ));
                        }
                    }
                }
                Some(f)
            }
            Err(e) => {
                eprintln!("Fast mode not used: {}", e.0);
                *sh.fast_note.lock().unwrap() = Some(e.0);
                None
            }
        }
    } else {
        None
    };
    let t0 = Instant::now();
    let ns = |t: Instant| t.duration_since(t0).as_nanos() as i64;
    let mut next = 0i64; // time of the next tick; the first one is immediate
    let mut ticks = 0u64;
    while !sh.stop.load(Acquire) {
        let freq = f64::from_bits(sh.freq.load(Relaxed));
        let period = if freq > 0.0 {
            (1.0e9 / freq) as i64
        } else {
            1_000_000_000
        }
        .max(1);
        let mut now = ns(Instant::now());
        if now >= next {
            // a burst of at most ~2 ms, so stop requests and snapshots are served promptly
            let burst_end = now + 2_000_000;
            let mut n = 0u32;
            while next <= now {
                let alive = match fast_sim.as_mut() {
                    Some(f) => {
                        let alive = f.toggle_clocks();
                        if alive {
                            f.propagate();
                            // the log reads the `Simulation`, so it only costs when it is open
                            if log.lock().unwrap().is_some() {
                                f.store(&mut sim);
                            }
                        }
                        alive
                    }
                    None => {
                        let alive = sim.toggle_clocks_lib(&circuit, &lib);
                        if alive {
                            sim.propagate_lib(&circuit, &lib);
                        }
                        alive
                    }
                };
                if !alive {
                    sh.died.store(true, Release);
                    sh.stop.store(true, Release);
                    break;
                }
                crate::logwin::record(&log, &sim, &circuit, &lib, false);
                ticks += 1;
                next += period;
                n += 1;
                if n.is_multiple_of(64) {
                    now = ns(Instant::now());
                    if now >= burst_end {
                        break;
                    }
                }
            }
            sh.ticks.store(ticks, Release);
            sh.last_tick_ns.store(state::now_nanos(), Release);
            // behind schedule: drop the backlog (Java only ticks when the circuit is stable)
            let now = ns(Instant::now());
            if now - next > 50_000_000 {
                next = now;
            }
        } else {
            let d = next - now;
            if d > 1_500_000 {
                std::thread::sleep(Duration::from_nanos((d - 1_000_000) as u64));
            } else {
                std::hint::spin_loop(); // sub-millisecond waits spin, like `SimThread`
            }
        }
        if sh.want_snapshot.swap(false, AcqRel) {
            if let Some(f) = fast_sim.as_ref() {
                f.store(&mut sim);
            }
            *sh.snapshot.lock().unwrap() = Some(Sendable(sim.snapshot()));
        }
    }
    if let Some(f) = fast_sim.as_ref() {
        f.store(&mut sim);
    }
    Sendable(sim)
}

impl EditorState {
    /// Stops the worker (if any) and takes the live simulation back into `self.sim`.
    pub fn reclaim_sim(&mut self) {
        if let Some(w) = self.worker.take() {
            w.shared.stop.store(true, Release);
            if let Ok(Sendable(sim)) = w.handle.join() {
                self.sim = sim;
            }
            if w.shared.died.load(Acquire) {
                self.auto_ticking = false;
            }
        }
    }
}

/// One UI frame of the ticker: starts/stops the worker as needed, publishes the snapshot, and
/// feeds the tick counter. Returns true when the view changed.
pub fn frame(state: &Shared) -> bool {
    let mut s = state.borrow_mut();
    if (!s.auto_ticking || !(s.fast_mode || s.native_mode)) && s.fast_note.is_some() {
        s.fast_note = None;
    }
    if !s.auto_ticking {
        if s.worker.is_some() {
            s.reclaim_sim();
            drop(s);
            state::notify(state);
            return false;
        }
        return false;
    }
    let fp = fingerprint(&s);
    let stale = s.worker.as_ref().is_some_and(|w| w.fingerprint != fp);
    let died = s
        .worker
        .as_ref()
        .is_some_and(|w| w.shared.died.load(Acquire));
    if stale || died {
        s.reclaim_sim();
        if died {
            drop(s);
            state::notify(state);
            return true;
        }
    }
    let freq = state::tick_frequency_of(&s);
    if s.worker.is_none() {
        // the UI keeps a deep copy to draw; the live simulation moves to the worker
        let snap = s.sim.snapshot();
        let sim = std::mem::replace(&mut s.sim, snap);
        let sh = Arc::new(Shared_ {
            stop: AtomicBool::new(false),
            want_snapshot: AtomicBool::new(true),
            freq: AtomicU64::new(freq.to_bits()),
            ticks: AtomicU64::new(0),
            last_tick_ns: AtomicI64::new(0),
            died: AtomicBool::new(false),
            snapshot: Mutex::new(None),
            fast_note: Mutex::new(None),
        });
        let mut others = s.others.clone();
        others.extend(s.lib_circuits.iter().cloned());
        let payload = Sendable((sim, s.circuit.clone(), others));
        let options = s.options;
        let log = s.log.clone();
        let fast = s.fast_mode;
        let native = s.native_mode;
        let sh2 = sh.clone();
        let handle = std::thread::Builder::new()
            .name("logisim-sim".into())
            .spawn(move || {
                let p = payload;
                let (sim, circuit, others) = p.0;
                run(sh2, sim, circuit, others, options, log, fast, native)
            })
            .expect("spawn simulation thread");
        s.worker = Some(Worker {
            shared: sh,
            handle,
            fingerprint: fp,
            seen_ticks: 0,
        });
        return false;
    }
    let mut changed = false;
    let note = if s.fast_mode || s.native_mode {
        s.worker
            .as_ref()
            .and_then(|w| w.shared.fast_note.lock().unwrap().clone())
    } else {
        None
    };
    if s.fast_note != note {
        s.fast_note = note;
        changed = true;
    }
    let mut add = 0u64;
    let mut last = 0i64;
    let mut snap = None;
    if let Some(w) = s.worker.as_mut() {
        w.shared.freq.store(freq.to_bits(), Relaxed);
        let t = w.shared.ticks.load(Acquire);
        if t != w.seen_ticks {
            add = t - w.seen_ticks;
            w.seen_ticks = t;
            last = w.shared.last_tick_ns.load(Acquire);
            w.shared.want_snapshot.store(true, Release);
        }
        if let Some(Sendable(sn)) = w.shared.snapshot.lock().unwrap().take() {
            snap = Some(sn);
        }
    }
    if add > 0 {
        s.tick_counter.add_ticks(add as i64, last);
    }
    if let Some(sn) = snap {
        s.sim = sn;
        changed = true;
    }
    drop(s);
    if changed {
        state::notify(state);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn worker_speed() {
        // BENCH_FILES: space-separated .circ paths (default: the two-counter sample)
        let files = std::env::var("BENCH_FILES")
            .unwrap_or_else(|_| "../../samples/autotick.circ".to_string());
        for f in files.split_whitespace() {
            let p = logisim_core::file::read_file(std::path::Path::new(f)).unwrap();
            let sh = Arc::new(Shared_ {
                stop: AtomicBool::new(false),
                want_snapshot: AtomicBool::new(false),
                freq: AtomicU64::new(2.048e6f64.to_bits()),
                ticks: AtomicU64::new(0),
                last_tick_ns: AtomicI64::new(0),
                died: AtomicBool::new(false),
                snapshot: Mutex::new(None),
                fast_note: Mutex::new(None),
            });
            let sh2 = sh.clone();
            let c = p.circuits[0].clone();
            let others: Vec<Circuit> = p.circuits[1..]
                .iter()
                .chain(p.lib_circuits.iter())
                .cloned()
                .collect();
            let opts = p.options;
            let h = std::thread::spawn(move || {
                let sim = Simulation::new();
                Sendable(
                    run(
                        sh2,
                        sim,
                        c,
                        others,
                        opts,
                        crate::logwin::new_shared(),
                        false,
                        false,
                    )
                    .0
                    .snapshot(),
                )
            });
            std::thread::sleep(Duration::from_secs(2)); // warm-up like the Java run
            let t0 = sh.ticks.load(Acquire);
            let w = Instant::now();
            std::thread::sleep(Duration::from_secs(6));
            let n = sh.ticks.load(Acquire) - t0;
            let secs = w.elapsed().as_secs_f64();
            sh.stop.store(true, Release);
            let _ = h.join();
            println!(
                "RUST-AUTO {}: {:.2} kHz",
                f.rsplit('/').next().unwrap(),
                n as f64 / secs / 2000.0
            );
        }
    }

    /// The worker must produce exactly what plain tick-by-tick simulation produces.
    #[test]
    fn worker_matches_sequential_ticks_on_pong() {
        let path = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../logisim-core/tests/golden/pong/pong.circ"
        ));
        if !path.exists() {
            eprintln!("skipping: {} not found", path.display());
            return;
        }
        let p = logisim_core::file::read_file(path).unwrap();
        let circuit = p.circuits[0].clone();
        let others: Vec<Circuit> = p.circuits[1..].to_vec();
        let sh = Arc::new(Shared_ {
            stop: AtomicBool::new(false),
            want_snapshot: AtomicBool::new(false),
            freq: AtomicU64::new(20000f64.to_bits()),
            ticks: AtomicU64::new(0),
            last_tick_ns: AtomicI64::new(0),
            died: AtomicBool::new(false),
            snapshot: Mutex::new(None),
            fast_note: Mutex::new(None),
        });
        let sh2 = sh.clone();
        let (c2, o2) = (circuit.clone(), others.clone());
        let opts = p.options;
        let h = std::thread::spawn(move || {
            run(
                sh2,
                Simulation::new(),
                c2,
                o2,
                opts,
                crate::logwin::new_shared(),
                false,
                false,
            )
        });
        std::thread::sleep(Duration::from_millis(1500));
        sh.stop.store(true, Release);
        let Sendable(live) = h.join().unwrap();
        let n = live.tick_count();
        assert!(n > 100);
        let mut seq = Simulation::new();
        seq.set_options(p.options);
        let lib: Vec<&Circuit> = others.iter().chain(std::iter::once(&circuit)).collect();
        seq.propagate_lib(&circuit, &lib);
        for _ in 0..n {
            seq.toggle_clocks_lib(&circuit, &lib);
            seq.propagate_lib(&circuit, &lib);
        }
        let mat = |s: &Simulation| {
            circuit
                .components
                .iter()
                .filter(|c| matches!(c.kind, logisim_core::circuit::Kind::DotMatrix(_)))
                .map(|c| s.matrix_state(c.id).map(|m| m.dump(s.tick_count().into())))
                .collect::<Vec<_>>()
        };
        eprintln!("ticks {n}");
        assert_eq!(mat(&live), mat(&seq), "after {n} ticks");
    }
}
