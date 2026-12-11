//! File menu actions (`ProjectActions`): New, Open, Save, Save As.

use crate::state::{self, Shared};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::circuit::Circuit;
use logisim_core::file::{self, Project};
use std::path::{Path, PathBuf};

pub fn window_title(editor: &Shared) -> String {
    title_for(editor)
}

fn title_for(editor: &Shared) -> String {
    let s = editor.borrow();
    let name = s
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| s.circuit.name.clone());
    let mut t = format!("Logirust-evolution: {name}");
    if !s.view.is_empty() {
        // breadcrumb of the viewed substate
        let mut circ: Option<&Circuit> = Some(&s.circuit);
        let mut parts = vec![s.circuit.name.clone()];
        for id in &s.view {
            let Some(k) = circ.and_then(|c| c.component(*id)) else {
                break;
            };
            parts.push(k.name().to_string());
            circ = match &k.kind {
                logisim_core::circuit::Kind::Subcircuit(a) => s
                    .others
                    .iter()
                    .chain(std::iter::once(&s.circuit))
                    .chain(s.lib_circuits.iter())
                    .find(|c| c.is_target_of(a)),
                _ => None,
            };
        }
        t.push_str(&format!(" [{}]", parts.join(" > ")));
    }
    t
}

pub fn open_path(editor: &Shared, path: &Path) -> Result<Vec<String>, String> {
    let project = file::read_file(path)?;
    let mut circuits = project.circuits.clone();
    let main_idx = circuits
        .iter()
        .position(|c| c.name == project.main)
        .unwrap_or(0);
    let main = circuits.remove(main_idx);
    {
        let mut s = editor.borrow_mut();
        s.circuit = main;
        s.others = circuits;
        s.libraries = project.libraries.clone();
        s.lib_circuits = project.lib_circuits.clone();
        s.cur_index = main_idx;
        s.main = project.main.clone();
        if !s.project_circuits().iter().any(|c| c.name == s.main) {
            s.main = s.project_circuits()[0].name.clone();
        }
        s.options = project.options;
        s.view.clear();
        s.undo.clear();
        s.redo.clear();
        s.reclaim_sim();
        s.sim = logisim_core::sim::Simulation::new();
        s.states.clear();
        s.sim_reset();
        s.selection.clear();
        s.path = Some(path.to_path_buf());
        s.dirty = false;
    }
    state::notify(editor);
    Ok(project.skipped)
}

fn save_to(editor: &Shared, path: PathBuf) -> Result<(), String> {
    let project = {
        let s = editor.borrow();
        Project {
            circuits: s.project_circuits(),
            libraries: s.libraries.clone(),
            lib_circuits: s.lib_circuits.clone(),
            main: s.main.clone(),
            skipped: vec![],
            options: s.options,
        }
    };
    let mut project = project;
    if let Some(dir) = path.parent() {
        project.relocate_libraries(if dir.as_os_str().is_empty() {
            std::path::Path::new(".")
        } else {
            dir
        });
    }
    std::fs::write(&path, file::write(&project)).map_err(|e| e.to_string())?;
    {
        // the descriptors changed with the directory
        let mut s = editor.borrow_mut();
        s.libraries = project.libraries.clone();
    }
    {
        let mut s = editor.borrow_mut();
        s.path = Some(path);
        s.dirty = false;
    }
    state::notify(editor);
    Ok(())
}

fn alert(win: &gtk::ApplicationWindow, message: &str, detail: &str) {
    gtk::AlertDialog::builder()
        .message(message)
        .detail(detail)
        .build()
        .show(Some(win));
}

fn circ_filter() -> gtk::FileFilter {
    let f = gtk::FileFilter::new();
    f.set_name(Some("Logisim circuit (*.circ)"));
    f.add_pattern("*.circ");
    f
}

fn filters() -> gio::ListStore {
    let l = gio::ListStore::new::<gtk::FileFilter>();
    l.append(&circ_filter());
    l
}

pub fn install(win: &gtk::ApplicationWindow, editor: &Shared) {
    // Keep the window title in sync with the file name.
    {
        let win = win.clone();
        let ed = editor.clone();
        editor
            .borrow_mut()
            .connect_changed(move || win.set_title(Some(&title_for(&ed))));
    }

    let add_circuit = gio::SimpleAction::new("add-circuit", None);
    {
        let ed = editor.clone();
        let win = win.clone();
        add_circuit.connect_activate(move |_, _| {
            let dlg = gtk::Window::builder()
                .title("Circuit Name")
                .transient_for(&win)
                .modal(true)
                .default_width(320)
                .build();
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 8);
            bx.set_margin_top(12);
            bx.set_margin_bottom(12);
            bx.set_margin_start(12);
            bx.set_margin_end(12);
            let entry = gtk::Entry::new();
            entry.set_placeholder_text(Some("Circuit name"));
            bx.append(&entry);
            let ok = gtk::Button::with_label("OK");
            bx.append(&ok);
            dlg.set_child(Some(&bx));
            let (ed2, dlg2, entry2) = (ed.clone(), dlg.clone(), entry.clone());
            let accept = move || {
                let name = entry2.text().trim().to_string();
                if !name.is_empty() && ed2.borrow_mut().add_circuit(&name) {
                    state::notify(&ed2);
                }
                dlg2.close();
            };
            let accept2 = accept.clone();
            ok.connect_clicked(move |_| accept());
            entry.connect_activate(move |_| accept2());
            dlg.present();
        });
    }
    win.add_action(&add_circuit);

    for (name, delta) in [("move-circuit-up", -1), ("move-circuit-down", 1)] {
        let act = gio::SimpleAction::new(name, None);
        let ed = editor.clone();
        act.connect_activate(move |_, _| {
            if ed.borrow_mut().move_circuit(delta) {
                state::notify(&ed);
            }
        });
        win.add_action(&act);
    }
    let set_main = gio::SimpleAction::new("set-main", None);
    {
        let ed = editor.clone();
        set_main.connect_activate(move |_, _| {
            if ed.borrow_mut().set_main() {
                state::notify(&ed);
            }
        });
    }
    win.add_action(&set_main);
    // popup: Show Attributes (the attribute table already follows the selection) and View <circuit>
    let show_attrs = gio::SimpleAction::new("show-attributes", None);
    show_attrs.connect_activate(|_, _| {});
    win.add_action(&show_attrs);
    let view_sub = gio::SimpleAction::new("view-subcircuit", Some(&String::static_variant_type()));
    {
        let ed = editor.clone();
        view_sub.connect_activate(move |_, p| {
            if let Some(name) = p.and_then(|v| v.get::<String>()) {
                if ed.borrow_mut().switch_circuit(&name) {
                    state::notify(&ed);
                }
            }
        });
    }
    win.add_action(&view_sub);
    let remove_circuit = gio::SimpleAction::new("remove-circuit", None);
    {
        let ed = editor.clone();
        let win = win.clone();
        remove_circuit.connect_activate(move |_, _| {
            // ProjectCircuitActions.doRemoveCircuit
            let name = ed.borrow().circuit.name.clone();
            let title = state::S_GUI.get("circuitRemoveErrorTitle");
            let error = if ed.borrow().others.is_empty() {
                Some(state::S_GUI.get("circuitRemoveLastError"))
            } else if ed.borrow().circuit_is_used() {
                Some(
                    state::S_GUI
                        .get("circuitRemoveUsedError")
                        .replace("%s", &name),
                )
            } else {
                None
            };
            if let Some(msg) = error {
                gtk::AlertDialog::builder()
                    .modal(true)
                    .message(title)
                    .detail(msg)
                    .build()
                    .show(Some(&win));
                return;
            }
            let ed2 = ed.clone();
            gtk::AlertDialog::builder()
                .modal(true)
                .message(state::S_GUI.get("circuitRemoveConfirmTitle"))
                .detail(
                    state::S_GUI
                        .get("circuitRemoveConfirm")
                        .replace("%s", &name),
                )
                .buttons(["No", "Yes"])
                .cancel_button(0)
                .default_button(0)
                .build()
                .choose(Some(&win), gio::Cancellable::NONE, move |r| {
                    if r == Ok(1) && ed2.borrow_mut().remove_circuit() {
                        state::notify(&ed2);
                    }
                });
        });
    }
    win.add_action(&remove_circuit);

    let state_up = gio::SimpleAction::new("state-up", None);
    {
        let ed = editor.clone();
        state_up.connect_activate(move |_, _| state::state_up(&ed));
    }
    win.add_action(&state_up);
    let state_down = gio::SimpleAction::new("state-down", None);
    {
        let ed = editor.clone();
        state_down.connect_activate(move |_, _| state::state_down_selected(&ed));
    }
    win.add_action(&state_down);

    // Simulate > Edit Contents / Clear Contents / Load Image / Save Image (`MemMenu`) act on
    // the selected RAM/ROM, else the only one of the circuit.
    type MemAction = fn(&gtk::ApplicationWindow, &Shared, u32);
    for (name, label, f) in [
        (
            "edit-contents",
            "Edit Contents",
            crate::memory_ui::edit_contents as MemAction,
        ),
        (
            "clear-contents",
            "Clear Contents",
            crate::memory_ui::clear_contents as MemAction,
        ),
        (
            "load-image",
            "Load Image",
            crate::memory_ui::load_image as MemAction,
        ),
        (
            "save-image",
            "Save Image",
            crate::memory_ui::save_image as MemAction,
        ),
    ] {
        let action = gio::SimpleAction::new(name, None);
        let (ed, w) = (editor.clone(), win.clone());
        action.connect_activate(move |_, _| match crate::memory_ui::selected_memory(&ed) {
            Some(id) => f(&w, &ed, id),
            None => alert(
                &w,
                label,
                "Select a RAM or ROM component first (or have exactly one in the circuit).",
            ),
        });
        win.add_action(&action);
    }

    let new = gio::SimpleAction::new("new", None);
    {
        let ed = editor.clone();
        new.connect_activate(move |_, _| {
            {
                let mut s = ed.borrow_mut();
                s.circuit = Circuit::new("main");
                s.others.clear();
                s.cur_index = 0;
                s.options = Default::default();
                s.view.clear();
                s.reclaim_sim();
                s.sim = logisim_core::sim::Simulation::new();
                s.states.clear();
                s.sim_reset();
                s.selection.clear();
                s.path = None;
            }
            state::notify(&ed);
        });
    }
    win.add_action(&new);

    let open = gio::SimpleAction::new("open", None);
    {
        let ed = editor.clone();
        let win = win.clone();
        open.connect_activate(move |_, _| {
            let dialog = gtk::FileDialog::builder()
                .title("Open")
                .filters(&filters())
                .build();
            let (ed, win2) = (ed.clone(), win.clone());
            dialog.open(Some(&win), gio::Cancellable::NONE, move |res| {
                if let Ok(f) = res {
                    if let Some(p) = f.path() {
                        match open_path(&ed, &p) {
                            Ok(skipped) if !skipped.is_empty() => alert(
                                &win2,
                                "Some components are not supported yet",
                                &format!(
                                    "Skipped {} component(s):\n{}",
                                    skipped.len(),
                                    skipped.join("\n")
                                ),
                            ),
                            Ok(_) => {}
                            Err(e) => alert(&win2, "Could not open file", &e),
                        }
                    }
                }
            });
        });
    }
    win.add_action(&open);

    // Project > Load Library > Logisim-evolution Library...
    let load_lib = gio::SimpleAction::new("load-logisim", None);
    {
        let ed = editor.clone();
        let win = win.clone();
        load_lib.connect_activate(move |_, _| {
            let dialog = gtk::FileDialog::builder()
                .title("Load Library")
                .filters(&filters())
                .build();
            let (ed, win2) = (ed.clone(), win.clone());
            dialog.open(Some(&win), gio::Cancellable::NONE, move |res| {
                if let Ok(f) = res {
                    if let Some(p) = f.path() {
                        let r = ed.borrow_mut().load_library(&p);
                        match r {
                            Ok(skipped) if !skipped.is_empty() => alert(
                                &win2,
                                "Some components are not supported yet",
                                &skipped.join("\n"),
                            ),
                            Ok(_) => {}
                            Err(e) => alert(&win2, "Could not load library", &e),
                        }
                        state::notify(&ed);
                    }
                }
            });
        });
    }
    win.add_action(&load_lib);

    // Project > Unload Libraries... (`ProjectLibraryActions.doUnloadLibraries`)
    let unload = gio::SimpleAction::new("unload-libraries", None);
    {
        let ed = editor.clone();
        let win = win.clone();
        unload.connect_activate(move |_, _| {
            let libs: Vec<(String, String)> = {
                let s = ed.borrow();
                s.libraries
                    .iter()
                    .filter(|l| s.unload_message(&l.key).is_none())
                    .map(|l| {
                        let stem = std::path::Path::new(&l.key)
                            .file_stem()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_else(|| l.desc.clone());
                        (l.key.clone(), stem)
                    })
                    .collect()
            };
            if libs.is_empty() {
                // `unloadErrorTitle` / `unloadNoneError`
                alert(
                    &win,
                    "Cannot Remove Library",
                    "All open libraries are in use.",
                );
                return;
            }
            let dlg = gtk::Window::builder()
                .title("Select Libraries To Unload") // unloadLibrariesDialogTitle
                .transient_for(&win)
                .modal(true)
                .build();
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 6);
            bx.set_margin_top(12);
            bx.set_margin_bottom(12);
            bx.set_margin_start(12);
            bx.set_margin_end(12);
            let checks: Vec<(String, gtk::CheckButton)> = libs
                .iter()
                .map(|(k, n)| {
                    let c = gtk::CheckButton::with_label(n);
                    bx.append(&c);
                    (k.clone(), c)
                })
                .collect();
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.set_halign(gtk::Align::End);
            let cancel = gtk::Button::with_label("Cancel");
            let ok = gtk::Button::with_label("OK");
            row.append(&cancel);
            row.append(&ok);
            bx.append(&row);
            dlg.set_child(Some(&bx));
            {
                let dlg = dlg.clone();
                cancel.connect_clicked(move |_| dlg.close());
            }
            {
                let (dlg, ed) = (dlg.clone(), ed.clone());
                ok.connect_clicked(move |_| {
                    let keys: Vec<String> = checks
                        .iter()
                        .filter(|(_, c)| c.is_active())
                        .map(|(k, _)| k.clone())
                        .collect();
                    if !keys.is_empty() {
                        ed.borrow_mut().unload_libraries(&keys);
                        state::notify(&ed);
                    }
                    dlg.close();
                });
            }
            dlg.present();
        });
    }
    win.add_action(&unload);

    let save_as = {
        let ed = editor.clone();
        let win = win.clone();
        move || {
            let dialog = gtk::FileDialog::builder()
                .title("Save")
                .filters(&filters())
                .build();
            let (ed, win2) = (ed.clone(), win.clone());
            dialog.save(Some(&win), gio::Cancellable::NONE, move |res| {
                if let Ok(f) = res {
                    if let Some(mut p) = f.path() {
                        if p.extension().is_none() {
                            p.set_extension("circ");
                        }
                        if let Err(e) = save_to(&ed, p) {
                            alert(&win2, "Could not save file", &e);
                        }
                    }
                }
            });
        }
    };
    let sa = gio::SimpleAction::new("save-as", None);
    {
        let save_as = save_as.clone();
        sa.connect_activate(move |_, _| save_as());
    }
    win.add_action(&sa);

    let save = gio::SimpleAction::new("save", None);
    {
        let ed = editor.clone();
        let win = win.clone();
        save.connect_activate(move |_, _| {
            let path = ed.borrow().path.clone();
            match path {
                Some(p) => {
                    if let Err(e) = save_to(&ed, p) {
                        alert(&win, "Could not save file", &e);
                    }
                }
                None => save_as(),
            }
        });
    }
    win.add_action(&save);
    let _ = glib::MainContext::default();
}
