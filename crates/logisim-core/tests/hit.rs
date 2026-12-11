//! Subcircuit hit areas against the original Java (`tools/golden/GoldenHit.java`).
//! `HIT_FILE=x.circ HIT_EXPECT=y.txt` checks another file the same way.

use logisim_core::circuit::Kind;
use logisim_core::data::Location;
use logisim_core::file;

#[test]
fn subcircuit_hit_areas_match_java() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
    let circ = std::env::var("HIT_FILE").unwrap_or(format!("{dir}/hit.circ"));
    let expect = std::env::var("HIT_EXPECT").unwrap_or(format!("{dir}/hit.txt"));
    let p = file::read(&std::fs::read_to_string(circ).unwrap()).unwrap();
    let all = p.all_circuits();
    let main = *all.iter().find(|c| c.name == p.main).unwrap();
    let (mut total, mut wrong) = (0, 0);
    for line in std::fs::read_to_string(expect).unwrap().lines() {
        let Some((at, bits)) = line.split_once('|') else {
            continue;
        };
        let (x, y) = at.split_once(',').unwrap();
        let loc = Location::create(x.parse().unwrap(), y.parse().unwrap(), false);
        let c = main
            .components
            .iter()
            .find(|c| c.loc == loc && matches!(c.kind, Kind::Subcircuit(_)))
            .expect("instance");
        let b = c.bounds();
        let mut got = String::new();
        let mut y = b.y() - 3;
        while y <= b.y() + b.height() + 3 {
            let mut x = b.x() - 3;
            while x <= b.x() + b.width() + 3 {
                let hit = c.contains(Location::create(x, y, false));
                got.push(if hit { '1' } else { '0' });
                x += 3;
            }
            y += 3;
        }
        assert_eq!(got.len(), bits.len(), "bounds of {at}: {b:?}");
        let w = got
            .bytes()
            .zip(bits.bytes())
            .filter(|(a, b)| a != b)
            .count();
        println!(
            "{at}: {w} of {} points differ, {} hit",
            bits.len(),
            bits.matches('1').count()
        );
        total += bits.len();
        wrong += w;
    }
    assert!(total > 0);
    // text shapes use estimated metrics, so a few points on their edges may differ
    assert!(wrong * 500 <= total, "{wrong} of {total} points differ");
}
