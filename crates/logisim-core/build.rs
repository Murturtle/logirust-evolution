//! Embeds the original English `.properties` string tables (resources/strings/<domain>/*.properties).
use std::{env, fs, path::Path};

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("resources/strings");
    println!("cargo:rerun-if-changed=resources/strings");
    let mut entries = Vec::new();
    for dir in fs::read_dir(&root).unwrap().flatten() {
        if !dir.path().is_dir() {
            continue;
        }
        for f in fs::read_dir(dir.path()).unwrap().flatten() {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "properties") {
                let domain = format!(
                    "{}/{}",
                    dir.file_name().to_string_lossy(),
                    p.file_stem().unwrap().to_string_lossy()
                );
                entries.push((domain, p));
            }
        }
    }
    entries.sort();
    let mut out = String::from("pub static EMBEDDED: &[(&str, &str)] = &[\n");
    for (d, p) in entries {
        out.push_str(&format!(
            "    ({:?}, include_str!({:?})),\n",
            d,
            p.display().to_string()
        ));
    }
    out.push_str("];\n");
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("embedded_strings.rs"),
        out,
    )
    .unwrap();
}
