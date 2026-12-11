//! `gui.menu.AssemblyWindow` (Simulate > Assembly viewer): shows a `.lss` disassembly listing and
//! highlights the line whose address is the value of a chosen labeled register or counter.
//!
//! Not ported: "Set on top" (GTK 4 has no way to ask for it) and the remembered window position.

use crate::state::{self, EditorState, Shared};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::circuit::Kind;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// `fillCombo`: the labeled components with the `showInTab` attribute of the shown circuit,
/// sorted by label (a repeated label keeps the last one, as Java's map does).
fn labeled(s: &EditorState) -> Vec<(String, u32)> {
    let Some((circuit, _)) = s.view_target() else {
        return Vec::new();
    };
    let mut entry = std::collections::BTreeMap::new();
    for c in &circuit.components {
        let label = match &c.kind {
            Kind::Register(a) => &a.label,
            Kind::Counter(a) => &a.label,
            _ => continue,
        };
        if !label.is_empty() {
            entry.insert(label.clone(), c.id);
        }
    }
    entry.into_iter().collect()
}

/// The value of component `id` as the listing writes addresses (hex without leading zeros);
/// `None` while it is not fully defined.
fn address(s: &EditorState, id: u32) -> Option<String> {
    let (circuit, sim) = s.view_target()?;
    let comp = circuit.component(id)?;
    // `Register.OUT` is port 0 (also the counter's output)
    let loc = circuit.comp_ports(comp).first()?.loc;
    let v = sim.value_at(loc);
    if !v.is_fully_defined() {
        return None;
    }
    let hex = v.to_hex_string();
    let hex = hex.trim_start_matches('0');
    Some(if hex.is_empty() { "0" } else { hex }.to_string())
}

/// The first match of `^ +<where>:` (case-insensitive, multiline) as character offsets.
fn find_line(text: &str, wanted: &str) -> Option<(i32, i32)> {
    let key = format!("{}:", wanted.to_ascii_lowercase());
    let mut start = 0;
    for line in text.split('\n') {
        let rest = line.trim_start_matches(' ');
        let spaces = line.len() - rest.len();
        if spaces > 0 && rest.to_ascii_lowercase().starts_with(&key) {
            return Some((start, start + (spaces + key.len()) as i32));
        }
        start += line.chars().count() as i32 + 1;
    }
    None
}

pub fn show(win: &gtk::ApplicationWindow, ed: &Shared) {
    let w = gtk::Window::new();
    let name = ed
        .borrow()
        .path
        .as_ref()
        .and_then(|p| p.file_stem().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Untitled".into());
    w.set_title(Some(&format!("Assembly: {name}")));
    w.set_transient_for(Some(win));
    w.set_default_size(640, 520);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let open = gtk::Button::with_label("Open lss file");
    let reload = gtk::Button::with_label("Reload lss file");
    let combo = gtk::DropDown::from_strings(&[]);
    let refresh = gtk::Button::with_label("Get Registers");
    refresh.set_tooltip_text(Some("Get register list of current displayed circuit."));
    bar.append(&open);
    bar.append(&reload);
    bar.append(&gtk::Label::new(Some("Register:")));
    bar.append(&combo);
    bar.append(&refresh);

    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_monospace(true);
    let buffer = view.buffer();
    let mark = gtk::TextTag::new(Some("line"));
    mark.set_background(Some("#c0c0c0"));
    buffer.tag_table().add(&mark);
    let sw = gtk::ScrolledWindow::new();
    sw.set_vexpand(true);
    sw.set_child(Some(&view));
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_top(6);
    root.set_margin_bottom(6);
    root.set_margin_start(6);
    root.set_margin_end(6);
    root.append(&bar);
    root.append(&sw);
    root.append(&status);
    w.set_child(Some(&root));

    let entries: Rc<RefCell<Vec<(String, u32)>>> = Rc::default();
    let file: Rc<RefCell<Option<PathBuf>>> = Rc::default();

    // `updateHighlightLine`
    let update: Rc<dyn Fn()> = {
        let (ed, entries, combo, view, status) = (
            ed.clone(),
            entries.clone(),
            combo.clone(),
            view.clone(),
            status.clone(),
        );
        Rc::new(move || {
            let Some(id) = entries.borrow().get(combo.selected() as usize).map(|e| e.1) else {
                return;
            };
            let Ok(s) = ed.try_borrow() else { return };
            let Some(wanted) = address(&s, id) else {
                return;
            };
            let buffer = view.buffer();
            let (a, b) = buffer.bounds();
            let text = buffer.text(&a, &b, true);
            match find_line(&text, &wanted) {
                Some((from, to)) => {
                    let mut i = buffer.iter_at_offset(from);
                    let j = buffer.iter_at_offset(to);
                    buffer.remove_tag_by_name("line", &a, &b);
                    buffer.apply_tag_by_name("line", &i, &j);
                    buffer.place_cursor(&i);
                    view.scroll_to_iter(&mut i, 0.2, false, 0.0, 0.0);
                    status.set_text("");
                }
                None => status.set_text(&format!("Line ({wanted}) not found!")),
            }
        })
    };

    // `fillCombo`
    let fill: Rc<dyn Fn()> = {
        let (ed, entries, combo, status, update) = (
            ed.clone(),
            entries.clone(),
            combo.clone(),
            status.clone(),
            update.clone(),
        );
        Rc::new(move || {
            let list = labeled(&ed.borrow());
            let names: Vec<&str> = list.iter().map(|e| e.0.as_str()).collect();
            let model = gtk::StringList::new(&names);
            status.set_text(if list.is_empty() {
                "No labeled registers found."
            } else {
                ""
            });
            combo.set_sensitive(!list.is_empty());
            *entries.borrow_mut() = list;
            combo.set_model(Some(&model));
            update();
        })
    };

    let load: Rc<dyn Fn(PathBuf) -> bool> = {
        let (buffer, status, file) = (buffer.clone(), status.clone(), file.clone());
        Rc::new(move |path: PathBuf| match std::fs::read(&path) {
            Ok(bytes) => {
                buffer.set_text(&String::from_utf8_lossy(&bytes).replace(['\r', '\0'], ""));
                status.set_text("");
                *file.borrow_mut() = Some(path);
                true
            }
            Err(_) => {
                status.set_text("Cannot open file.");
                *file.borrow_mut() = None;
                false
            }
        })
    };

    {
        let (w, load, update, status) = (w.clone(), load.clone(), update.clone(), status.clone());
        open.connect_clicked(move |_| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(".lss disassembly file"));
            filter.add_pattern("*.[lL][sS][sS]");
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let dlg = gtk::FileDialog::builder().filters(&filters).build();
            let (load, update, status) = (load.clone(), update.clone(), status.clone());
            dlg.open(Some(&w), gio::Cancellable::NONE, move |r| {
                let Ok(Some(path)) = r.map(|f| f.path()) else {
                    return;
                };
                if !path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".lss")
                {
                    status.set_text("Wrong file selected.");
                } else if load(path) {
                    update();
                }
            });
        });
    }
    {
        let (load, update, status, file) =
            (load.clone(), update.clone(), status.clone(), file.clone());
        reload.connect_clicked(move |_| {
            let path = file.borrow().clone();
            if let Some(path) = path {
                if load(path) {
                    status.set_text("File reloaded.");
                    update();
                }
            }
        });
    }
    {
        let fill = fill.clone();
        refresh.connect_clicked(move |_| fill());
    }
    {
        let update = update.clone();
        combo.connect_selected_notify(move |_| update());
    }
    // F2 ticks a full cycle, like the Java window
    let keys = gtk::EventControllerKey::new();
    {
        let (ed, update) = (ed.clone(), update.clone());
        keys.connect_key_released(move |_, key, _, _| {
            if key == gtk::gdk::Key::F2 {
                state::tick_half(&ed);
                state::tick_half(&ed);
                update();
            }
        });
    }
    w.add_controller(keys);
    // `propagationCompleted`: follow along while auto-ticking
    {
        let (w, ed, update) = (w.clone(), ed.clone(), update.clone());
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            if !w.is_visible() {
                return glib::ControlFlow::Break;
            }
            if ed.try_borrow().is_ok_and(|s| s.auto_ticking) {
                update();
            }
            glib::ControlFlow::Continue
        });
    }
    w.present();
    fill();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_listing_line() {
        let text = "0000000000000000 <main>:\n   0:\t13 00\n  1a4:\tb7 00\n1a8: x\n  1A8:\tab\n";
        let line = |w| find_line(text, w).map(|(a, b)| &text[a as usize..b as usize]);
        assert_eq!(line("1a4"), Some("  1a4:"));
        assert_eq!(line("1a8"), Some("  1A8:")); // needs a leading space
        assert_eq!(line("0"), Some("   0:"));
        assert_eq!(line("4"), None);
    }
}
