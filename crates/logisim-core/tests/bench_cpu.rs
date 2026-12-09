//! Speed of a big user circuit: `CPU_FILE=cpu.circ cargo test --release -p logisim-core --test bench_cpu -- --ignored --nocapture`
use std::time::Instant;

#[test]
#[ignore]
fn bench_cpu() {
    let Ok(path) = std::env::var("CPU_FILE") else {
        return;
    };
    let p = logisim_core::file::read_file(std::path::Path::new(&path)).unwrap();
    let c = p
        .circuits
        .iter()
        .find(|c| c.name == p.main)
        .unwrap_or(&p.circuits[0]);
    let lib = p.all_circuits();
    let mut s = logisim_core::sim::Simulation::new();
    s.set_options(p.options);
    s.propagate_lib(c, &lib);
    for _ in 0..2000 {
        s.toggle_clocks_lib(c, &lib);
        s.propagate_lib(c, &lib);
    }
    let t = Instant::now();
    let mut n = 0u64;
    while t.elapsed().as_secs_f64() < 6.0 {
        for _ in 0..200 {
            s.toggle_clocks_lib(c, &lib);
            s.propagate_lib(c, &lib);
            n += 1;
        }
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "RUST {}: main={} {:.0} half-ticks/s = {:.2} kHz",
        path,
        c.name,
        n as f64 / secs,
        n as f64 / secs / 2000.0
    );
}

/// Prints pin/probe/LED/register/RAM port values after N half-ticks in the format of
/// `/tmp/claude-1000/probe/CpuDump.java` (compare with `diff`).
#[test]
#[ignore]
fn dump_cpu() {
    let (Ok(path), Ok(n)) = (std::env::var("CPU_FILE"), std::env::var("CPU_TICKS")) else {
        return;
    };
    let p = logisim_core::file::read_file(std::path::Path::new(&path)).unwrap();
    let c = p
        .circuits
        .iter()
        .find(|c| c.name == p.main)
        .unwrap_or(&p.circuits[0]);
    let lib = p.all_circuits();
    let mut s = logisim_core::sim::Simulation::new();
    s.set_options(p.options);
    s.propagate_lib(c, &lib);
    for _ in 0..n.parse::<u32>().unwrap() {
        s.toggle_clocks_lib(c, &lib);
        s.propagate_lib(c, &lib);
    }
    let mut out = Vec::new();
    for k in &c.components {
        let nm = k.name();
        if ["Pin", "Probe", "LED", "Register", "RAM"].contains(&nm) {
            for p in k.ports() {
                out.push(format!(
                    "{}@{},{}={}",
                    nm,
                    p.loc.x(),
                    p.loc.y(),
                    s.value_at(p.loc)
                ));
            }
        }
    }
    out.sort();
    std::fs::write("/tmp/claude-1000/cpu_rust.txt", out.join("\n") + "\n").unwrap();
}

/// Fast mode (`fastsim.rs`) on the same file, measured the same way:
/// `CPU_FILE=$PWD/cpu.circ cargo test --release -p logisim-core --test bench_cpu bench_cpu_fast -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_cpu_fast() {
    let Ok(path) = std::env::var("CPU_FILE") else {
        return;
    };
    let p = logisim_core::file::read_file(std::path::Path::new(&path)).unwrap();
    let c = p
        .circuits
        .iter()
        .find(|c| c.name == p.main)
        .unwrap_or(&p.circuits[0]);
    let lib = p.all_circuits();
    let mut s = logisim_core::sim::Simulation::new();
    s.set_options(p.options);
    s.propagate_lib(c, &lib);
    let t0 = Instant::now();
    let mut f = logisim_core::fastsim::FastSim::new(c, &lib, &s).unwrap();
    let (nets, ops, comb, cyclic, _) = f.stats();
    println!(
        "fast compile {:.1} ms: {nets} nets, {ops} ops ({comb} combinational, {cyclic} in loops)",
        t0.elapsed().as_secs_f64() * 1000.0
    );
    for _ in 0..2000 {
        f.toggle_clocks();
        f.propagate();
    }
    let e0 = f.stats().4;
    let t = Instant::now();
    let mut n = 0u64;
    while t.elapsed().as_secs_f64() < 6.0 {
        for _ in 0..200 {
            f.toggle_clocks();
            f.propagate();
            n += 1;
        }
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "RUST FAST {}: main={} {:.0} half-ticks/s = {:.2} kHz ({:.1} op evaluations per half tick)",
        path,
        c.name,
        n as f64 / secs,
        n as f64 / secs / 2000.0,
        (f.stats().4 - e0) as f64 / n as f64
    );
    f.store(&mut s);
}

/// The Telnet servers are process-wide (one per port): the two Telnet benches take turns.
static TELNET_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The CPU with two Telnet parts (input on 8000, output on 4000) driven over real sockets.
/// `CPU_FILE=cpuwithtelnet.circ cargo test --release -p logisim-core --test bench_cpu telnet_cpu -- --ignored --nocapture`
#[test]
#[ignore]
fn telnet_cpu() {
    let _one = TELNET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    use std::io::{Read, Write};
    let Ok(path) = std::env::var("CPU_FILE") else {
        return;
    };
    let secs: f64 = std::env::var("CPU_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10.0);
    let p = logisim_core::file::read_file(std::path::Path::new(&path)).unwrap();
    let c = p
        .circuits
        .iter()
        .find(|c| c.name == p.main)
        .unwrap_or(&p.circuits[0]);
    let lib = p.all_circuits();
    let mut s = logisim_core::sim::Simulation::new();
    s.set_options(p.options);
    s.propagate_lib(c, &lib); // opens the servers
    let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
    let r2 = received.clone();
    std::thread::spawn(move || {
        let mut out = std::net::TcpStream::connect(("127.0.0.1", 4000)).unwrap();
        let mut inp = std::net::TcpStream::connect(("127.0.0.1", 8000)).unwrap();
        let mut o2 = out.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut b = [0u8; 256];
            while let Ok(n) = o2.read(&mut b) {
                if n == 0 {
                    break;
                }
                r2.lock().unwrap().extend_from_slice(&b[..n]);
            }
        });
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let _ = inp.write_all(b"hello\r\n");
        let _ = out.flush();
        std::thread::sleep(std::time::Duration::from_secs(60));
    });
    let t = Instant::now();
    let mut n = 0u64;
    while t.elapsed().as_secs_f64() < secs {
        for _ in 0..200 {
            s.toggle_clocks_lib(c, &lib);
            s.propagate_lib(c, &lib);
            n += 1;
        }
    }
    for k in &c.components {
        if matches!(
            k.kind,
            logisim_core::circuit::Kind::Telnet(_) | logisim_core::circuit::Kind::Tty(_)
        ) {
            let ports: Vec<String> = k
                .ports()
                .iter()
                .map(|p| s.value_at(p.loc).to_string())
                .collect();
            println!("{} at {}: {:?}", k.name(), k.loc, ports);
            if let Some(t) = s.tty_state(k.id) {
                let rows: Vec<String> = (0..t.nr_rows()).map(|r| t.row_string(r)).collect();
                println!("  tty rows: {:?}", rows);
            }
        }
    }
    let rx = received.lock().unwrap().clone();
    println!(
        "TELNET {path}: {:.2} kHz, port 4000 received {} bytes: {:?}",
        n as f64 / t.elapsed().as_secs_f64() / 2000.0,
        rx.len(),
        String::from_utf8_lossy(&rx[..rx.len().min(200)])
    );
}

/// `telnet_cpu` in fast mode (`fastsim.rs`), with the same clients and input:
/// `CPU_FILE=$PWD/cpuwithtelnet.circ cargo test --release -p logisim-core --test bench_cpu telnet_cpu_fast -- --ignored --nocapture`
#[test]
#[ignore]
fn telnet_cpu_fast() {
    let _one = TELNET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    use std::io::{Read, Write};
    let Ok(path) = std::env::var("CPU_FILE") else {
        return;
    };
    let secs: f64 = std::env::var("CPU_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10.0);
    let p = logisim_core::file::read_file(std::path::Path::new(&path)).unwrap();
    let c = p
        .circuits
        .iter()
        .find(|c| c.name == p.main)
        .unwrap_or(&p.circuits[0]);
    let lib = p.all_circuits();
    let mut s = logisim_core::sim::Simulation::new();
    s.set_options(p.options);
    s.propagate_lib(c, &lib); // opens the servers
    let mut f = logisim_core::fastsim::FastSim::new(c, &lib, &s).unwrap();
    let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
    let r2 = received.clone();
    std::thread::spawn(move || {
        let mut out = std::net::TcpStream::connect(("127.0.0.1", 4000)).unwrap();
        let mut inp = std::net::TcpStream::connect(("127.0.0.1", 8000)).unwrap();
        let mut o2 = out.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut b = [0u8; 256];
            while let Ok(n) = o2.read(&mut b) {
                if n == 0 {
                    break;
                }
                r2.lock().unwrap().extend_from_slice(&b[..n]);
            }
        });
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let _ = inp.write_all(b"hello\r\n");
        let _ = out.flush();
        std::thread::sleep(std::time::Duration::from_secs(60));
    });
    let t = Instant::now();
    let mut n = 0u64;
    while t.elapsed().as_secs_f64() < secs {
        for _ in 0..200 {
            f.toggle_clocks();
            f.propagate();
            n += 1;
        }
    }
    let rate = n as f64 / t.elapsed().as_secs_f64() / 2000.0;
    f.store(&mut s);
    for k in &c.components {
        if matches!(
            k.kind,
            logisim_core::circuit::Kind::Telnet(_) | logisim_core::circuit::Kind::Tty(_)
        ) {
            let ports: Vec<String> = k
                .ports()
                .iter()
                .map(|p| s.value_at(p.loc).to_string())
                .collect();
            println!("{} at {}: {:?}", k.name(), k.loc, ports);
            if let Some(t) = s.tty_state(k.id) {
                let rows: Vec<String> = (0..t.nr_rows()).map(|r| t.row_string(r)).collect();
                println!("  tty rows: {:?}", rows);
            }
        }
    }
    let rx = received.lock().unwrap().clone();
    println!(
        "TELNET FAST {path}: {rate:.2} kHz, port 4000 received {} bytes: {:?}",
        rx.len(),
        String::from_utf8_lossy(&rx[..rx.len().min(200)])
    );
}
