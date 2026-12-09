//! Replays vectors produced by the ORIGINAL Java classes (tools/golden/GoldenData.java)
//! and checks that the Rust port yields identical output, line by line.

use logisim_core::data::{BitWidth, Bounds, Direction, Location, Value};
use logisim_core::java;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn ser(v: Value) -> String {
    let mut s = format!("{}:", v.width());
    for i in (0..v.width()).rev() {
        s.push(match v.get(i) {
            x if x == Value::TRUE => '1',
            x if x == Value::FALSE => '0',
            x if x == Value::UNKNOWN => 'u',
            _ => 'e',
        });
    }
    s
}

fn de(s: &str) -> Value {
    let (w, bits) = s.split_once(':').unwrap();
    let w: usize = w.parse().unwrap();
    assert_eq!(bits.len(), w);
    let vals: Vec<Value> = bits
        .chars()
        .rev()
        .map(|c| match c {
            '1' => Value::TRUE,
            '0' => Value::FALSE,
            'u' => Value::UNKNOWN,
            _ => Value::ERROR,
        })
        .collect();
    Value::from_bits(&vals)
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('p') => out.push('|'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn dir(s: &str) -> Direction {
    Direction::parse(s).unwrap()
}

fn bnd(s: &str) -> Bounds {
    let p: Vec<i32> = s.split(',').map(|x| x.parse().unwrap()).collect();
    if p[4] == 1 {
        Bounds::EMPTY_BOUNDS
    } else {
        Bounds::create(p[0], p[1], p[2], p[3])
    }
}

fn bs(b: Bounds) -> String {
    format!(
        "{},{},{},{},{}",
        b.x(),
        b.y(),
        b.width(),
        b.height(),
        i32::from(b.is_empty_bounds())
    )
}

fn locs(l: Location) -> String {
    format!("{},{}", l.x, l.y)
}

fn loc_in(s: &str) -> Location {
    let p: Vec<i32> = s.split(',').map(|x| x.parse().unwrap()).collect();
    Location::create(p[0], p[1], p.get(2).is_none_or(|f| *f == 1))
}

/// Runs `f`, mapping panics and Err to the Java `EXC:<class>:<msg>` shape (class dropped).
fn guard<F: FnOnce() -> Result<String, String>>(f: F) -> String {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(s)) => s,
        Ok(Err(m)) => format!("EXC:{m}"),
        Err(p) => {
            let m = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            format!("EXC:{m}")
        }
    }
}

fn norm_expected(e: &str) -> String {
    if let Some(rest) = e.strip_prefix("EXC:") {
        let msg = rest.split_once(':').map_or("", |x| x.1);
        format!("EXC:{msg}")
    } else {
        e.to_string()
    }
}

fn jex<T>(r: Result<T, java::JavaException>) -> Result<T, String> {
    r.map_err(|e| e.message().to_string())
}

fn compute(tag: &str, f: &[&str]) -> Option<(String, usize)> {
    // returns (actual, index of first expected field); expected = f[idx..].join("|")
    let v = |i: usize| de(f[i]);
    let r: (String, usize) = match tag {
        "v.str" => (v(0).to_string(), 1),
        "v.bin" => (v(0).to_binary_string(), 1),
        "v.hex" => (v(0).to_hex_string(), 1),
        "v.oct" => (v(0).to_octal_string(), 1),
        "v.disp" => (v(0).to_display_string(), 1),
        "v.dispr" => (
            guard(|| Ok(v(0).to_display_string_radix(f[1].parse().unwrap()))),
            2,
        ),
        "v.dec_s" => (guard(|| Ok(v(0).to_decimal_string(true))), 1),
        "v.dec_u" => (guard(|| Ok(v(0).to_decimal_string(false))), 1),
        "v.long" => (v(0).to_long_value().to_string(), 1),
        "v.sext" => (
            guard(|| Ok(v(0).to_sign_extended_long_value().to_string())),
            1,
        ),
        "v.isunknown" => (v(0).is_unknown().to_string(), 1),
        "v.isfull" => (v(0).is_fully_defined().to_string(), 1),
        "v.iserr" => (v(0).is_error_value().to_string(), 1),
        "v.hash" => (v(0).java_hash_code().to_string(), 1),
        "v.not" => (ser(v(0).not()), 1),
        "v.big_u" => (guard(|| Ok(v(0).to_big_integer(true).to_string())), 1),
        "v.big_s" => (guard(|| Ok(v(0).to_big_integer(false).to_string())), 1),
        "v.f32" => ((v(0).to_float_value().to_bits() as i32).to_string(), 1),
        "v.f64" => ((v(0).to_double_value().to_bits() as i64).to_string(), 1),
        "v.fp16" => (
            (v(0).to_float_value_from_fp16().to_bits() as i32).to_string(),
            1,
        ),
        "v.fp8" => (
            (v(0).to_float_value_from_fp8().to_bits() as i32).to_string(),
            1,
        ),
        "v.floatstr" => (v(0).to_string_from_float_value(), 1),
        "v.anyfloat" => (
            (v(0).to_double_value_from_any_float().to_bits() as i64).to_string(),
            1,
        ),
        "v.get" => (ser(v(0).get(f[1].parse().unwrap())), 2),
        "v.extend" => (
            guard(|| Ok(ser(v(0).extend_width(f[1].parse().unwrap(), de(f[2]))))),
            3,
        ),
        "v.pulleach" => (guard(|| Ok(ser(v(0).pull_each_bit_towards(de(f[1]))))), 2),
        "v.set" => (
            guard(|| Ok(ser(v(0).set(f[1].parse().unwrap(), de(f[2]))))),
            3,
        ),
        "v.rep" => (guard(|| Ok(ser(Value::repeat(v(0), 5)))), 1),
        "v.and" => (ser(v(0).and(v(1))), 2),
        "v.or" => (ser(v(0).or(v(1))), 2),
        "v.xor" => (ser(v(0).xor(v(1))), 2),
        "v.combine" => (ser(v(0).combine(v(1))), 2),
        "v.controls" => (ser(v(0).controls(v(1))), 2),
        "v.compat" => (v(0).compatible(&v(1)).to_string(), 2),
        "v.pulltow" => (ser(v(0).pull_towards_bits(v(1))), 2),
        "v.equal" => (Value::equal(Some(v(0)), Some(v(1))).to_string(), 2),
        "v.eq" => ((v(0) == v(1)).to_string(), 2),
        "v.cllw" => {
            let ds: Vec<Option<Value>> = if f[1].is_empty() {
                vec![]
            } else {
                f[1].split(',')
                    .map(|s| if s == "null" { None } else { Some(de(s)) })
                    .collect()
            };
            (
                guard(|| Ok(ser(Value::combine_like_widths(f[0].parse().unwrap(), &ds)))),
                2,
            )
        }
        "v.fromlog" => (
            guard(|| {
                jex(Value::from_log_string(
                    BitWidth::create(f[0].parse().unwrap()),
                    &unesc(f[1]),
                ))
                .map(ser)
            }),
            2,
        ),
        "v.known" => {
            let d = f64::from_bits(f[0].parse::<i64>().unwrap() as u64);
            let val = Value::create_known_float(f[1].parse().unwrap(), d);
            (
                format!("{}|{}", ser(val), val.to_string_from_float_value()),
                2,
            )
        }
        "v.fp8all" | "v.fp16all" => {
            let k: i64 = f[0].parse().unwrap();
            let w = if tag == "v.fp8all" { 8 } else { 16 };
            let val = Value::create_known_width(w, k);
            let fl = if w == 8 {
                val.to_float_value_from_fp8()
            } else {
                val.to_float_value_from_fp16()
            };
            (
                format!(
                    "{}|{}",
                    fl.to_bits() as i32,
                    val.to_string_from_float_value()
                ),
                1,
            )
        }
        "v.f32str" => {
            let bits: i32 = f[0].parse().unwrap();
            let val = Value::create_known_width(32, i64::from(bits));
            let fv = f64::from(f32::from_bits(bits as u32));
            (
                format!(
                    "{}|{}|{}",
                    val.to_string_from_float_value(),
                    ser(Value::create_known_float(16, fv)),
                    ser(Value::create_known_float(8, fv))
                ),
                1,
            )
        }
        "v.f64str" => {
            let val = Value::create_known_width(64, f[0].parse::<i64>().unwrap());
            (val.to_string_from_float_value(), 1)
        }
        "loc.create" => {
            let l = Location::create(f[0].parse().unwrap(), f[1].parse().unwrap(), f[2] == "true");
            (format!("{}|{}|{}", locs(l), l.java_hash_code(), l), 3)
        }
        "loc.parse" => (guard(|| jex(Location::parse(&unesc(f[0]))).map(locs)), 1),
        "loc.rotate" => (
            locs(loc_in(f[0]).rotate(
                dir(f[1]),
                dir(f[2]),
                f[3].parse().unwrap(),
                f[4].parse().unwrap(),
            )),
            5,
        ),
        "loc.trdir" => {
            let l = loc_in(f[0]);
            let (d, rt) = (f[2].parse().unwrap(), f[3].parse().unwrap());
            (
                format!(
                    "{}|{}",
                    locs(l.translate_dir_right(dir(f[1]), d, rt)),
                    locs(l.translate_dir(dir(f[1]), d))
                ),
                4,
            )
        }
        "loc.tr" => (
            locs(loc_in(f[0]).translate(f[1].parse().unwrap(), f[2].parse().unwrap())),
            3,
        ),
        "loc.md" => {
            let (l, o) = (loc_in(f[0]), loc_in(f[1]));
            // Java compareTo returns the raw difference; only its sign is meaningful.
            let want = f[4].parse::<i32>().unwrap().signum();
            let got = match l.cmp(&o) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            };
            (
                format!(
                    "{}|{}|{}|{}",
                    l.manhattan_distance_to(o),
                    l.manhattan_distance_to_xy(o.x, o.y),
                    if want == got { f[4] } else { "CMP-MISMATCH" },
                    l == o
                ),
                2,
            )
        }
        "b.basic" => {
            let b = bnd(f[0]);
            (
                format!(
                    "{}|{}|{}|{}",
                    b,
                    b.java_hash_code(),
                    b.center_x(),
                    b.center_y()
                ),
                1,
            )
        }
        "b.expand" => {
            let b = bnd(f[0]);
            (
                format!(
                    "{}|{}|{}",
                    bs(b.expand(3)),
                    bs(b.expand(-2)),
                    bs(b.expand(0))
                ),
                2,
            )
        }
        "b.trans" => {
            let b = bnd(f[0]);
            (
                format!("{}|{}", bs(b.translate(5, -7)), bs(b.translate(0, 0))),
                1,
            )
        }
        "b.rot" => (bs(bnd(f[0]).rotate(dir(f[1]), dir(f[2]), 7, -3)), 5),
        "b.pt" => {
            let b = bnd(f[0]);
            let (px, py, fz): (i32, i32, i32) = (
                f[1].parse().unwrap(),
                f[2].parse().unwrap(),
                f[3].parse().unwrap(),
            );
            let (w2, h2): (i32, i32) = (f[8].parse().unwrap(), f[9].parse().unwrap());
            (
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}",
                    b.contains_xy(px, py),
                    b.contains_xy_err(px, py, fz),
                    b.border_contains_xy(px, py, fz),
                    b.contains_rect(px, py, w2, h2),
                    w2,
                    h2,
                    bs(b.add_point(px, py)),
                    bs(b.add_rect(px, py, w2, h2)),
                ),
                4,
            )
        }
        "b.bin" => {
            let (b, o) = (bnd(f[0]), bnd(f[1]));
            (
                format!(
                    "{}|{}|{}|{}",
                    bs(b.add_bounds(o)),
                    bs(b.intersect(&o)),
                    b.contains_bounds(&o),
                    b == o
                ),
                2,
            )
        }
        "bw.parse" => (
            guard(|| jex(BitWidth::parse(&unesc(f[0]))).map(|b| b.width().to_string())),
            1,
        ),
        "bw.create" => (
            guard(|| {
                let w: i32 = f[0].parse().unwrap();
                jex(BitWidth::try_create(w)).map(|b| format!("{},{}", b.width(), b.mask()))
            }),
            1,
        ),
        "dir.parse" => (
            guard(|| jex(Direction::parse(f[0])).map(|d| d.to_string())),
            1,
        ),
        "dir.ops" => {
            let d = dir(f[0]);
            (
                format!(
                    "{}|{}|{}|{}|{}|{}",
                    d.left(),
                    d.right(),
                    d.reverse(),
                    d.to_degrees(),
                    java::double_to_string(d.to_radians()),
                    d.java_hash_code()
                ),
                1,
            )
        }
        _ => return None,
    };
    Some(r)
}

#[test]
fn golden_data() {
    std::panic::set_hook(Box::new(|_| {}));
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/data.txt"
    ))
    .unwrap();
    let mut fails: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let mut passed = 0usize;
    let mut unknown = BTreeMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        let tag = parts[0];
        let args = &parts[1..];
        // Panics inside compute (e.g. bad golden parse) count as failures.
        let res = catch_unwind(AssertUnwindSafe(|| compute(tag, args)));
        let (actual, idx) = match res {
            Ok(Some(x)) => x,
            Ok(None) => {
                *unknown.entry(tag.to_string()).or_insert(0usize) += 1;
                continue;
            }
            Err(_) => ("<panic>".to_string(), args.len()),
        };
        let expected = norm_expected(&args[idx.min(args.len())..].join("|"));
        if actual == expected {
            passed += 1;
        } else {
            let e = fails.entry(tag.to_string()).or_insert((0, vec![]));
            e.0 += 1;
            if e.1.len() < 3 {
                e.1.push(format!("  {line}\n    rust: {actual}"));
            }
        }
    }
    let _ = std::panic::take_hook();
    assert!(
        unknown.is_empty(),
        "golden tags without a Rust handler: {unknown:?}"
    );
    if !fails.is_empty() {
        let mut msg = format!("{passed} passed; failures:\n");
        for (tag, (n, ex)) in &fails {
            msg.push_str(&format!("[{tag}] {n} failures\n{}\n", ex.join("\n")));
        }
        panic!("{msg}");
    }
}
