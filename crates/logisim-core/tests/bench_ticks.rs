//! Speed test (ignored): one clock driving N 16-bit counters, each feeding a NOT-gate chain;
//! times half-ticks. `cargo test --release -p logisim-core --test bench_ticks -- --ignored --nocapture`
use logisim_core::file;
use logisim_core::sim::Simulation;
use std::time::Instant;

const HEAD: &str = "<?xml version=\"1.0\"?><project source=\"3.8.0\" version=\"1.0\"><lib desc=\"#Wiring\" name=\"0\"/><lib desc=\"#Gates\" name=\"1\"/><lib desc=\"#Memory\" name=\"2\"/><main name=\"main\"/><circuit name=\"main\"><a name=\"circuit\" val=\"main\"/>\n";

fn circuit(n: usize, gates_per: usize) -> String {
    // Counter ports (see samples/autotick.circ): CK at (+0,+80), OUT at (+190,+110)
    let mut s = String::from(HEAD);
    s.push_str("<comp lib=\"0\" loc=\"(100,100)\" name=\"Clock\"/>\n");
    for i in 0..n {
        let x = 300 + 260 * i;
        s.push_str(&format!(
            "<comp lib=\"2\" loc=\"({x},300)\" name=\"Counter\"><a name=\"width\" val=\"16\"/></comp>\n"
        ));
        s.push_str(&format!("<wire from=\"({x},380)\" to=\"({x},100)\"/>\n"));
        // OUT (16 bits) -> a chain of NOT gates (size 20: input at x-20... output at x)
        let mut gx = x + 190;
        s.push_str(&format!(
            "<wire from=\"({gx},410)\" to=\"({},410)\"/>\n",
            gx + 20
        ));
        gx += 20;
        for _ in 0..gates_per {
            s.push_str(&format!(
                "<comp lib=\"1\" loc=\"({},410)\" name=\"NOT Gate\"><a name=\"size\" val=\"20\"/><a name=\"width\" val=\"16\"/></comp>\n",
                gx + 20
            ));
            s.push_str(&format!(
                "<wire from=\"({},410)\" to=\"({},410)\"/>\n",
                gx + 20,
                gx + 40
            ));
            gx += 40;
        }
    }
    s.push_str(&format!(
        "<wire from=\"(100,100)\" to=\"({},100)\"/>\n",
        300 + 260 * (n - 1)
    ));
    s.push_str("</circuit></project>");
    s
}

fn bench(label: &str, n: usize, gates: usize) {
    let xml = circuit(n, gates);
    if let Ok(dir) = std::env::var("BENCH_DIR") {
        std::fs::write(format!("{dir}/bench_{n}_{gates}.circ"), &xml).unwrap();
    }
    let p = file::read(&xml).unwrap();
    let c = &p.circuits[0];
    let mut sim = Simulation::new();
    sim.propagate(c);
    let ticks = if n * (gates + 1) > 500 { 2000 } else { 20000 };
    let t = Instant::now();
    for _ in 0..ticks {
        sim.toggle_clocks(c);
        sim.propagate(c);
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "BENCH {label}: {} comps, {:.0} ticks/s = {:.1} kHz",
        c.components.len(),
        f64::from(ticks) / secs,
        f64::from(ticks) / secs / 2000.0
    );
}

#[test]
#[ignore]
fn bench_ticks() {
    bench("small", 2, 0);
    bench("50 counters", 50, 0);
    bench("200 counters+gates", 200, 3);
    bench("1000 counters+gates", 1000, 3);
}

#[test]
#[ignore]
fn profile_run() {
    let p = file::read(&circuit(200, 3)).unwrap();
    let c = &p.circuits[0];
    let mut sim = Simulation::new();
    sim.propagate(c);
    let t = Instant::now();
    while t.elapsed().as_secs() < 25 {
        for _ in 0..100 {
            sim.toggle_clocks(c);
            sim.propagate(c);
        }
    }
}
