//! Pin poker (`getBit`, `handleBitPress`) against the original code (`tools/golden/GoldenPoke.java`).
use logisim_core::circuit::{pin_bit_at, pin_handle_bit, Kind};
use logisim_core::data::Value;
use logisim_core::file;

fn parse(s: &str) -> Value {
    let (_, bits) = s.split_once(':').unwrap();
    let v: Vec<Value> = bits
        .chars()
        .rev()
        .map(|c| match c {
            '1' => Value::TRUE,
            '0' => Value::FALSE,
            'u' => Value::UNKNOWN,
            _ => Value::ERROR,
        })
        .collect();
    Value::from_bits(&v)
}

fn ser(v: Value) -> String {
    let mut s = format!("{}:", v.width());
    for i in (0..v.width()).rev() {
        let x = v.get(i);
        s.push(if x == Value::TRUE {
            '1'
        } else if x == Value::FALSE {
            '0'
        } else if x == Value::UNKNOWN {
            'u'
        } else {
            'e'
        });
    }
    s
}

#[test]
fn golden_pin_poker() {
    let dir = format!("{}/tests/golden/poke", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{dir}/poke.txt")).unwrap();
    let mut fails = Vec::new();
    let mut n = 0;
    for line in text.lines() {
        let p: Vec<&str> = line.split('|').collect();
        let project =
            file::read_file(std::path::Path::new(&format!("{dir}/{}.circ", p[1]))).unwrap();
        let c = project.circuits[0]
            .components
            .iter()
            .find(|c| matches!(c.kind, Kind::Pin(_)))
            .unwrap();
        let Kind::Pin(a) = &c.kind else {
            unreachable!()
        };
        n += 1;
        if p[0] == "bit" {
            let b = c.bounds();
            let got = pin_bit_at(
                a,
                b,
                b.x() + p[2].parse::<i32>().unwrap(),
                b.y() + p[3].parse::<i32>().unwrap(),
            )
            .unwrap_or(-1);
            if got != p[4].parse::<i32>().unwrap() {
                fails.push(format!("{line} -> {got}"));
            }
        } else {
            let ch = p[4].parse::<u32>().unwrap();
            let ch = if ch == 0 { None } else { char::from_u32(ch) };
            let got = pin_handle_bit(a, parse(p[2]), p[3].parse().unwrap(), ch);
            let ok = got.is_some();
            let res = got.map_or_else(|| p[2].to_string(), ser);
            // on a rejected press Java leaves the intended value untouched
            let want_ok: bool = p[5].parse().unwrap();
            if ok != want_ok || (ok && res != p[6]) {
                fails.push(format!("{line} -> {ok} {res}"));
            }
        }
    }
    assert!(
        fails.is_empty(),
        "{} of {n} differ, e.g. {:?}",
        fails.len(),
        &fails[..fails.len().min(6)]
    );
}
