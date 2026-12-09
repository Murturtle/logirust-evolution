//! Memory image formats: bytes written by the original `HexFile.save` equal ours, and decoding
//! them gives the same memory as the original `HexFile.open`.
use logisim_core::std::hexfile::{decode, encode};
use logisim_core::std::memcontents::MemContents;
use std::collections::HashMap;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn words(s: &str) -> Vec<i64> {
    s.split(',')
        .map(|w| u64::from_str_radix(w, 16).unwrap() as i64)
        .collect()
}

#[test]
fn golden_hex_formats() {
    let text = std::fs::read_to_string(format!(
        "{}/tests/golden/hex/hex.txt",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut orig: HashMap<String, (i32, i32, Vec<i64>)> = HashMap::new();
    for l in text.lines().filter(|l| l.starts_with("orig|")) {
        let p: Vec<&str> = l.split('|').collect();
        orig.insert(
            p[1].to_string(),
            (p[2].parse().unwrap(), p[3].parse().unwrap(), words(p[4])),
        );
    }
    let mut bad = Vec::new();
    let mut n = 0;
    for l in text.lines().filter(|l| l.starts_with("hex|")) {
        let p: Vec<&str> = l.split('|').collect();
        let (addr, width, vals) = &orig[p[1]];
        let desc = p[2];
        let mut m = MemContents::create(*addr, *width);
        m.clear();
        for (i, v) in vals.iter().enumerate() {
            if *v != 0 {
                m.set(i as i64, *v);
            }
        }
        let want_bytes = unhex(p[5]);
        let want_back = words(p[6]);
        n += 1;
        let got = encode(&m, desc).unwrap();
        if got != want_bytes {
            bad.push(format!(
                "{} {desc} {addr}x{width}: written bytes differ",
                p[1]
            ));
            continue;
        }
        let raw_fmt = desc.starts_with("Binary") || desc.starts_with("ASCII");
        match decode(&want_bytes, *addr, *width, raw_fmt.then_some(desc)) {
            Ok(d) => {
                let back: Vec<i64> = (0..1i64 << addr).map(|a| d.mem.get(a)).collect();
                if back != want_back {
                    bad.push(format!(
                        "{} {desc} {addr}x{width}: decoded memory differs",
                        p[1]
                    ));
                }
            }
            Err(e) => bad.push(format!("{} {desc}: {e}", p[1])),
        }
    }
    assert!(
        bad.is_empty(),
        "{}/{} differ; first: {:#?}",
        bad.len(),
        n,
        &bad[..bad.len().min(6)]
    );
}
