//! Regression trace: `TRACE_FILES=a.circ,b.circ TRACE_OUT=t.txt cargo test --release --test trace -- --ignored`
use std::fmt::Write;

#[test]
#[ignore]
fn trace() {
    let (Ok(files), Ok(out)) = (std::env::var("TRACE_FILES"), std::env::var("TRACE_OUT")) else {
        return;
    };
    let mut text = String::new();
    for path in std::fs::read_to_string(&files).unwrap().lines() {
        let p = logisim_core::file::read_file(std::path::Path::new(path)).unwrap();
        let c = p
            .circuits
            .iter()
            .find(|c| c.name == p.main)
            .unwrap_or(&p.circuits[0]);
        let lib = p.all_circuits();
        let mut s = logisim_core::sim::Simulation::new();
        s.set_options(p.options);
        s.propagate_lib(c, &lib);
        for t in 0..3000 {
            s.toggle_clocks_lib(c, &lib);
            s.propagate_lib(c, &lib);
            if t < 200 || t % 50 == 0 {
                let mut h = 0xcbf2_9ce4_8422_2325u64;
                s.trace_digest(c, &lib, &mut h);
                writeln!(text, "{path} {t} {h:016x}").unwrap();
            }
        }
    }
    std::fs::write(out, text).unwrap();
}
