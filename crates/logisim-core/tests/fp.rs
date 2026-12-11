//! The floating-point library against the original Java (`tools/golden/GoldenFp.java`):
//! `golden/fp.txt` (values and delays), `golden/fp_geom.txt` (pins and bounds of `fp.circ`).

use logisim_core::circuit::{set_fp_attr, Kind};
use logisim_core::data::{BitWidth, Value};
use logisim_core::file;
use logisim_core::std::fparith::{propagate, FpAttributes, FpKind};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");

/// The two things that depend on the Java VM rather than on the library:
/// the payload of `NaN + NaN` (operand order is up to the JIT), and the last bit of the 64-bit
/// results of HotSpot's own `sin cos tan exp log log10 log1p pow`.
fn tolerated(kind: FpKind, attrs: &str, inputs: &str, got: &[String], want: &str) -> bool {
    let want: Vec<&str> = want.split(' ').collect();
    if kind == FpKind::Adder && inputs.contains(":err") {
        return want[1..] == got[1..];
    }
    let intrinsic = matches!(
        kind,
        FpKind::Trigonometry | FpKind::Exponentiator | FpKind::Logarithm
    );
    intrinsic
        && attrs.contains("fpwidth=64")
        && got.len() == want.len()
        && got.iter().zip(&want).all(|(g, w)| {
            let bits = |s: &str| u64::from_str_radix(s.split(':').nth(1).unwrap(), 2).ok();
            match (bits(g), bits(w)) {
                (Some(a), Some(b)) => a.abs_diff(b) <= 1,
                _ => g == w,
            }
        })
}

#[test]
fn values_match_java() {
    let mut bad: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    let mut lines = 0;
    for line in std::fs::read_to_string(format!("{DIR}/fp.txt"))
        .unwrap()
        .lines()
    {
        let f: Vec<&str> = line.split('|').collect();
        if f.len() != 4 {
            continue;
        }
        lines += 1;
        let kind = FpKind::ALL.into_iter().find(|k| k.name() == f[0]).unwrap();
        let mut a = FpAttributes::new(kind);
        for kv in f[1].split(';').filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap();
            set_fp_attr(kind, &mut a, k, v).unwrap();
        }
        let mut inputs = std::collections::HashMap::new();
        for t in f[2].split_whitespace() {
            let p: Vec<&str> = t.split(':').collect();
            let w = BitWidth::create(p[1].parse().unwrap());
            let v = match p[2] {
                "unk" => Value::create_unknown(w),
                "err" => Value::create_error(w),
                h => Value::create_known(w, u64::from_str_radix(h, 16).unwrap() as i64),
            };
            inputs.insert(p[0].parse::<usize>().unwrap(), v);
        }
        let mut out = propagate(kind, &a, &|i| inputs[&i]);
        out.sort_by_key(|o| o.0);
        let got: Vec<String> = out
            .iter()
            .map(|(i, v, d)| format!("{i}:{}:{d}", v.to_string().replace(' ', "")))
            .collect();
        let want = f[3].trim();
        if got.join(" ") != want && !tolerated(kind, f[1], f[2], &got, want) {
            let key = format!("{} {}", f[0], f[1]);
            let e = bad
                .entry(key)
                .or_insert((0, format!("{}\n   got {}", line, got.join(" "))));
            e.0 += 1;
        }
    }
    for (k, (n, ex)) in &bad {
        println!("{k}: {n} differ, e.g. {ex}");
    }
    let total: usize = bad.values().map(|v| v.0).sum();
    assert!(lines > 1000);
    assert_eq!(total, 0, "of {lines} vectors");
}

fn geometry(text: &str) -> Vec<String> {
    let p = file::read(text).unwrap();
    let all = p.all_circuits();
    let main = *all.iter().find(|c| c.name == p.main).unwrap();
    let mut out: Vec<String> = main
        .components
        .iter()
        .map(|c| {
            assert!(matches!(c.kind, Kind::Fp(..)), "not loaded: {}", c.name());
            let b = c.bounds();
            let ends: Vec<String> = c
                .ports()
                .iter()
                .zip(c.port_widths())
                .map(|(p, w)| format!("({},{}):{}", p.loc.x(), p.loc.y(), w.width()))
                .collect();
            format!(
                "{}|({},{})|({},{}): {}x{}|{}",
                c.name(),
                c.loc.x(),
                c.loc.y(),
                b.x(),
                b.y(),
                b.width(),
                b.height(),
                ends.join(" ")
            )
        })
        .collect();
    out.sort();
    out
}

#[test]
fn geometry_and_file_round_trip_match_java() {
    let want: Vec<String> = std::fs::read_to_string(format!("{DIR}/fp_geom.txt"))
        .unwrap()
        .lines()
        .filter(|l| l.contains('|'))
        .map(str::to_string)
        .collect();
    let text = std::fs::read_to_string(format!("{DIR}/fp.circ")).unwrap();
    assert_eq!(geometry(&text), want);
    let saved = file::write(&file::read(&text).unwrap());
    assert_eq!(geometry(&saved), want, "after saving");
}
