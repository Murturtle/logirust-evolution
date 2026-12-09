//! Geometry of std.gates compared with the ORIGINAL classes (tools/golden/GoldenGates.java).
//! Lines are replayed in file order: PainterShaped's input-length cache is process-global
//! state in Java (and thread-local here), and its first-caller quirk is part of the contract.

use logisim_core::data::{BitWidth, Direction, Location};
use logisim_core::std::gates::*;

fn kind(s: &str) -> GateKind {
    match s {
        "And" => GateKind::And,
        "Or" => GateKind::Or,
        "Nand" => GateKind::Nand,
        "Nor" => GateKind::Nor,
        "Xor" => GateKind::Xor,
        "Xnor" => GateKind::Xnor,
        _ => panic!("kind {s}"),
    }
}

fn attrs(k: GateKind, f: &[&str]) -> GateAttributes {
    // f = facing, size, inputs, mask
    let mut a = GateAttributes::new(k.is_xor());
    a.facing = Direction::parse(f[0]).unwrap();
    a.size = f[1].parse().unwrap();
    a.inputs = f[2].parse().unwrap();
    a.width = BitWidth::ONE;
    let mask: i64 = f[3].parse().unwrap();
    for idx in 0..a.inputs {
        a.set_negated(idx, (mask >> idx) & 1 == 1);
    }
    a
}

#[test]
fn golden_gates() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/gates.txt"
    ))
    .unwrap();
    let mut fails = Vec::new();
    let mut n = 0;
    for line in text.lines() {
        let p: Vec<&str> = line.split('|').collect();
        n += 1;
        let ok = match p[0] {
            "g.geom" => {
                let k = kind(p[1]);
                let a = attrs(k, &p[2..6]);
                let b = offset_bounds(k, &a);
                let offs: Vec<String> = (0..a.inputs)
                    .map(|i| input_offset(k, &a, i))
                    .map(|l| format!("{},{}", l.x, l.y))
                    .collect();
                let lens: Vec<String> = input_line_lengths(&a)
                    .iter()
                    .map(|v| v.to_string())
                    .collect();
                let got = format!(
                    "{},{},{},{}|{}|{}",
                    b.x(),
                    b.y(),
                    b.width(),
                    b.height(),
                    offs.join(";"),
                    lens.join(",")
                );
                got == p[6..].join("|")
            }
            "g.contains" => {
                let k = kind(p[1]);
                let a = attrs(k, &p[2..6]);
                let xy: Vec<i32> = p[6].split(',').map(|v| v.parse().unwrap()).collect();
                contains(k, &a, Location::create(xy[0], xy[1], false)).to_string() == p[7]
            }
            "not.bounds" => {
                let a = NotAttributes {
                    facing: Direction::parse(p[1]).unwrap(),
                    size: p[2].parse().unwrap(),
                    ..NotAttributes::default()
                };
                let b = not_offset_bounds(&a);
                format!("{},{},{},{}", b.x(), b.y(), b.width(), b.height()) == p[3]
            }
            other => panic!("unknown tag {other}"),
        };
        if !ok && fails.len() < 12 {
            fails.push(line.to_string());
        } else if !ok {
            fails.push(String::new());
        }
    }
    let bad = fails.len();
    assert!(
        bad == 0,
        "{bad}/{n} gate golden lines differ; first:\n{}",
        fails
            .iter()
            .filter(|s| !s.is_empty())
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
