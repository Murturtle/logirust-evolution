//! Preference store (`AppPreferences`). Java uses `java.util.prefs`; the port keeps a native
//! `key=value` file (`~/.config/logisim-evolution-rust/prefs.conf`), which PLAN-UI.md allows.

use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    static STORE: RefCell<Option<BTreeMap<String, String>>> = const { RefCell::new(None) };
}

fn path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        // Windows has no HOME by default.
        .or_else(|| std::env::var_os("APPDATA"))
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")))?;
    Some(base.join("logisim-evolution-rust").join("prefs.conf"))
}

fn with<R>(f: impl FnOnce(&mut BTreeMap<String, String>) -> R) -> R {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        let map = s.get_or_insert_with(|| {
            let mut m = BTreeMap::new();
            if let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) {
                for line in text.lines() {
                    if let Some((k, v)) = line.split_once('=') {
                        m.insert(k.trim().to_string(), v.to_string());
                    }
                }
            }
            m
        });
        f(map)
    })
}

pub fn get(key: &str) -> Option<String> {
    with(|m| m.get(key).cloned())
}

pub fn get_or(key: &str, default: &str) -> String {
    get(key).unwrap_or_else(|| default.to_string())
}

pub fn get_bool(key: &str, default: bool) -> bool {
    match get(key).as_deref() {
        Some("true") => true,
        Some("false") => false,
        _ => default,
    }
}

pub fn set(key: &str, value: &str) {
    with(|m| {
        m.insert(key.to_string(), value.to_string());
    });
    save();
}

fn save() {
    let text = with(|m| {
        m.iter()
            .map(|(k, v)| format!("{k}={v}\n"))
            .collect::<String>()
    });
    if let Some(p) = path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, text);
    }
}

/// `AppPreferences.ADD_AFTER` ("edit" by default).
pub fn add_after_edit() -> bool {
    get_or("afterAdd", "edit") == "edit"
}

/// `AppPreferences.ADD_SHOW_GHOSTS` (true by default).
pub fn show_ghosts() -> bool {
    get_bool("addShowGhosts", true)
}

/// `AppPreferences.CANVAS_BG_COLOR` override (`#rrggbb`), if the user changed it.
pub fn canvas_bg() -> Option<(f64, f64, f64)> {
    let v = get("canvasBgColor")?;
    let h = v.strip_prefix('#')?;
    let n = u32::from_str_radix(h, 16).ok()?;
    Some((
        f64::from((n >> 16) & 0xFF) / 255.0,
        f64::from((n >> 8) & 0xFF) / 255.0,
        f64::from(n & 0xFF) / 255.0,
    ))
}

/// Applies the stored value symbols (`AppPreferences.TRUE_CHAR` & co.) to `ValueChars`.
pub fn apply_value_chars() {
    use logisim_core::data::ValueChars;
    let ch = |k: &str| get(k).and_then(|v| v.chars().next());
    if let Some(c) = ch("trueChar") {
        ValueChars::set_true_char(c);
    }
    if let Some(c) = ch("falseChar") {
        ValueChars::set_false_char(c);
    }
    if let Some(c) = ch("unknownChar") {
        ValueChars::set_unknown_char(c);
    }
    if let Some(c) = ch("errorChar") {
        ValueChars::set_error_char(c);
    }
    if let Some(c) = ch("dontCareChar") {
        ValueChars::set_dont_care_char(c);
    }
}
