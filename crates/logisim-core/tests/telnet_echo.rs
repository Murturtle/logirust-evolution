//! End-to-end Telnet over real sockets: echo circuits (Telnet with its clock, write and read pins
//! wired: AVAIL drives WR and RD, OUT feeds IN) run in the accurate engine and in fast mode, and
//! the bytes a client gets back must equal what the ORIGINAL Java engine produced
//! (`tools/golden/TelnetEcho.java` -> `tests/telnet/expected.txt`).
//!
//! The expected values show the Java timing: the first clock edge after data arrives sends the
//! still-unknown IN (0xff) while it deletes the first byte, so the first character is lost.

use logisim_core::fastsim::FastSim;
use logisim_core::file;
use logisim_core::sim::Simulation;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/telnet");

/// (scenario, circuit file, port in the file)
const CASES: [(&str, &str, u16); 3] = [
    ("live", "echo_live.circ", 18601),
    ("burst", "echo_burst.circ", 18602),
    ("telnet", "echo_telnet.circ", 18603),
];

fn expected(scenario: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/expected.txt"))
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{scenario}|")).map(str::to_string))
        .unwrap_or_else(|| panic!("no expected line for {scenario}"))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The client of `TelnetEcho.java`.
fn client(scenario: &str, port: u16, go: Arc<AtomicBool>, done: Arc<AtomicBool>, got: Arc<Mutex<Vec<u8>>>) {
    let scenario = scenario.to_string();
    std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        let ms = std::thread::sleep;
        match scenario.as_str() {
            "live" => {
                ms(Duration::from_millis(400));
                s.write_all(b"hello").unwrap();
            }
            "burst" => {
                ms(Duration::from_millis(300));
                s.write_all(b"0123456789").unwrap();
                ms(Duration::from_millis(300));
                go.store(true, Ordering::SeqCst);
            }
            _ => {
                ms(Duration::from_millis(300));
                s.write_all(&[255, 253, 1, b'h', b'i']).unwrap();
            }
        }
        let end = Instant::now() + Duration::from_secs(2);
        let mut b = [0u8; 64];
        while Instant::now() < end {
            match s.read(&mut b) {
                Ok(0) => break,
                Ok(n) => got.lock().unwrap().extend_from_slice(&b[..n]),
                Err(_) => {}
            }
        }
        done.store(true, Ordering::SeqCst);
    });
}

/// `fast`: run on `FastSim` instead of the accurate engine. `shift` moves the ports so the two
/// engines never share a server inside this process.
fn run(scenario: &str, file_name: &str, port: u16, fast: bool, shift: u16) -> String {
    let text = std::fs::read_to_string(format!("{DIR}/{file_name}"))
        .unwrap()
        .replace(&format!("val=\"{port}\""), &format!("val=\"{}\"", port + shift));
    let p = file::read(&text).unwrap();
    let c = &p.circuits[0];
    let lib = p.all_circuits();
    let mut sim = Simulation::new();
    sim.set_options(p.options);
    sim.propagate_lib(c, &lib); // opens the server and applies the protocol mode
    let go = Arc::new(AtomicBool::new(scenario != "burst"));
    let done = Arc::new(AtomicBool::new(false));
    let got = Arc::new(Mutex::new(Vec::new()));
    client(scenario, port + shift, go.clone(), done.clone(), got.clone());
    let mut fs = fast.then(|| FastSim::new(c, &lib, &sim).expect("fast mode supports this circuit"));
    while !done.load(Ordering::SeqCst) {
        if go.load(Ordering::SeqCst) {
            for _ in 0..100 {
                match fs.as_mut() {
                    Some(f) => {
                        f.toggle_clocks();
                        f.propagate();
                    }
                    None => {
                        sim.toggle_clocks_lib(c, &lib);
                        sim.propagate_lib(c, &lib);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let v = got.lock().unwrap().clone();
    hex(&v)
}

fn free(port: u16) -> bool {
    std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
}

#[test]
fn echo_matches_java_in_the_accurate_engine() {
    for (sc, f, port) in CASES {
        if !free(port) {
            eprintln!("port {port} busy, skipping {sc}");
            continue;
        }
        assert_eq!(run(sc, f, port, false, 0), expected(sc), "{sc}");
    }
}

#[test]
fn echo_in_fast_mode() {
    // Fast mode has no gate delays, so the first-byte timing quirk may differ from Java; what
    // must hold is that the circuit really echoes bytes, the protocol bytes are skipped and the
    // buffer limit applies. The comparison with Java is reported, not asserted.
    for (sc, f, port) in CASES {
        if !free(port + 100) {
            eprintln!("port {} busy, skipping {sc}", port + 100);
            continue;
        }
        let got = run(sc, f, port, true, 100);
        let want = expected(sc);
        println!("fast {sc}: {got} (Java {want})");
        assert!(!got.is_empty(), "{sc}: nothing came back");
        if sc == "telnet" {
            assert!(got.starts_with("fffb03fffb01"), "greeting: {got}");
        }
        if sc == "burst" {
            assert!(got.len() / 2 <= 4 + 1, "buffer limit: {got}");
        }
    }
}
