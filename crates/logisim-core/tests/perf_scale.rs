//! Scale check (run with `--ignored --nocapture`): big generated `.circ` files, loaded and
//! propagated, timed. Not a correctness test.

use logisim_core::data::Value;
use logisim_core::file;
use logisim_core::sim::Simulation;
use std::time::Instant;

const HEAD: &str = "<?xml version=\"1.0\"?><project source=\"5.1.0dev\"><lib desc=\"#Wiring\" name=\"0\"/><lib desc=\"#Gates\" name=\"1\"/><main name=\"main\"/><circuit name=\"main\">\n";

fn chain_xml(n: usize) -> String {
    let mut s = String::from(HEAD);
    s.push_str("<comp lib=\"0\" loc=\"(100,100)\" name=\"Pin\"/>\n");
    let mut x = 100;
    for _ in 0..n {
        s.push_str(&format!(
            "<comp lib=\"1\" loc=\"({},100)\" name=\"NOT Gate\"><a name=\"size\" val=\"20\"/></comp>\n",
            x + 40
        ));
        s.push_str(&format!(
            "<wire from=\"({x},100)\" to=\"({},100)\"/>\n",
            x + 20
        ));
        x += 40;
    }
    s.push_str("</circuit></project>");
    s
}

fn grid_xml(rows: usize, cols: usize) -> String {
    let mut s = String::from(HEAD);
    s.push_str("<comp lib=\"0\" loc=\"(100,100)\" name=\"Pin\"/>\n");
    for r in 0..rows {
        for c in 0..cols {
            let x = 200 + 80 * c;
            let y = 200 + 60 * r;
            s.push_str(&format!(
                "<comp lib=\"1\" loc=\"({x},{y})\" name=\"AND Gate\"><a name=\"size\" val=\"30\"/></comp>\n"
            ));
            s.push_str(&format!(
                "<wire from=\"({},{})\" to=\"({},{})\"/>\n",
                x - 30,
                y - 10,
                x - 40,
                y - 10
            ));
        }
    }
    s.push_str("</circuit></project>");
    s
}

fn time_it(label: &str, xml: String) {
    let t0 = Instant::now();
    let p = file::read(&xml).unwrap();
    let t_load = t0.elapsed();
    let c = &p.circuits[0];
    let mut sim = Simulation::new();
    let t1 = Instant::now();
    sim.propagate(c);
    let t_first = t1.elapsed();
    let pin = c
        .components
        .iter()
        .find(|k| matches!(k.kind, logisim_core::circuit::Kind::Pin(_)))
        .unwrap()
        .id;
    let t2 = Instant::now();
    sim.poke_pin(c, pin, Value::TRUE);
    sim.propagate(c);
    let t_poke = t2.elapsed();
    println!(
        "{label}: {} comps, load {t_load:?}, first propagate {t_first:?}, poke+propagate {t_poke:?}",
        c.components.len()
    );
}

#[test]
#[ignore]
fn scale() {
    for n in [1600, 6400] {
        time_it(&format!("chain {n}"), chain_xml(n));
    }
    for (r, c) in [(40, 50), (100, 100), (150, 200)] {
        time_it(&format!("grid {r}x{c}"), grid_xml(r, c));
    }
}
