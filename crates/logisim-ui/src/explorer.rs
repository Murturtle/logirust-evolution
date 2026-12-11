//! Port of `gui.main.Toolbox` / project explorer: circuits and libraries with their tools.

use crate::state::{self, Shared};
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::library::DEFAULT_LIBRARIES;
use std::cell::RefCell;
use std::rc::Rc;

/// Names of the circuit rows currently in the store.
fn circuit_rows(store: &gtk::TreeStore) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(it) = store.iter_first() {
        loop {
            let tool: String = store.get(&it, 1);
            if let Some(n) = tool.strip_prefix("circuit:") {
                v.push(n.to_string());
            }
            if !store.iter_next(&it) {
                break;
            }
        }
    }
    v
}

fn cur_marker(store: &gtk::TreeStore) -> String {
    if let Some(it) = store.iter_first() {
        loop {
            let tool: String = store.get(&it, 1);
            let disp: String = store.get(&it, 0);
            if tool.starts_with("circuit:") && disp.ends_with(" *") {
                return tool["circuit:".len()..].to_string();
            }
            if !store.iter_next(&it) {
                break;
            }
        }
    }
    String::new()
}

/// Replaces the circuit rows at the top of the tree (the edited circuit is marked with `*`).
fn rebuild_circuits(
    store: &gtk::TreeStore,
    circuits: &[logisim_core::circuit::Circuit],
    cur: &str,
) {
    // remove the old circuit rows
    while let Some(it) = store.iter_first() {
        let tool: String = store.get(&it, 1);
        if !tool.starts_with("circuit:") {
            break;
        }
        store.remove(&it);
    }
    for (i, c) in circuits.iter().enumerate() {
        let it = store.insert(None, i as i32);
        let disp = if c.name == cur {
            format!("{} *", c.name)
        } else {
            c.name.clone()
        };
        store.set(&it, &[(0, &disp), (1, &format!("circuit:{}", c.name))]);
    }
}

/// The rows of the external `.circ` libraries (tool column `extlib`, their circuits
/// `ext:<key>\u{1}<name>`).
fn rebuild_ext_libs(store: &gtk::TreeStore, libs: &[(String, String, Vec<String>)]) {
    // remove the old rows
    let mut it = store.iter_first();
    while let Some(i) = it {
        let tool: String = store.get(&i, 1);
        if tool.starts_with("extlib") {
            if !store.remove(&i) {
                break;
            }
            it = Some(i);
        } else {
            let next = store.clone().iter_next(&i);
            if !next {
                break;
            }
            it = Some(i);
        }
    }
    for (disp, key, names) in libs {
        let it = store.append(None);
        store.set(&it, &[(0, disp), (1, &format!("extlib\u{1}{key}"))]);
        for n in names {
            let child = store.append(Some(&it));
            store.set(&child, &[(0, n), (1, &format!("ext:{key}\u{1}{n}"))]);
        }
    }
}

/// The external library rows currently in the store.
fn ext_shown(store: &gtk::TreeStore) -> Vec<(String, Vec<String>)> {
    let mut v = Vec::new();
    let Some(it) = store.iter_first() else {
        return v;
    };
    loop {
        let tool: String = store.get(&it, 1);
        if tool.starts_with("extlib") {
            let disp: String = store.get(&it, 0);
            let mut names = Vec::new();
            if let Some(ch) = store.iter_children(Some(&it)) {
                loop {
                    let t: String = store.get(&ch, 1);
                    if let Some(rest) = t.strip_prefix("ext:") {
                        if let Some((_, n)) = rest.split_once('\u{1}') {
                            names.push(n.to_string());
                        }
                    }
                    if !store.iter_next(&ch) {
                        break;
                    }
                }
            }
            v.push((disp, names));
        }
        if !store.iter_next(&it) {
            break;
        }
    }
    v
}

fn ext_lib_list(s: &crate::state::EditorState) -> Vec<(String, String, Vec<String>)> {
    s.libraries
        .iter()
        .map(|l| {
            let stem = std::path::Path::new(&l.key)
                .file_stem()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| l.desc.clone());
            let names = s
                .lib_circuits
                .iter()
                .filter(|c| c.lib_key.as_deref() == Some(l.key.as_str()))
                .map(|c| c.name.clone())
                .collect();
            (stem, l.key.clone(), names)
        })
        .collect()
}

pub fn build_explorer(editor: &Shared) -> gtk::Box {
    // Columns: display name, internal tool name ("" for non-tool rows).
    let store = gtk::TreeStore::new(&[
        String::static_type(),
        String::static_type(),
        gtk::gdk::Texture::static_type(),
    ]);
    rebuild_circuits(
        &store,
        &editor.borrow().project_circuits(),
        &editor.borrow().circuit.name,
    );
    for lib in DEFAULT_LIBRARIES {
        let it = store.append(None);
        store.set(&it, &[(0, &lib.display_name()), (1, &"")]);
        for tool in lib.tools {
            let child = store.append(Some(&it));
            store.set(&child, &[(0, &tool.display_name()), (1, &tool.name)]);
            if let Some(tex) = crate::icons::texture(tool.name, false) {
                store.set(&child, &[(2, &tex)]);
            }
        }
    }
    rebuild_ext_libs(&store, &ext_lib_list(&editor.borrow()));
    // Component search (not in the Java original): rows whose name, or whose parent's or
    // child's name, contains the text stay visible.
    let query = Rc::new(RefCell::new(String::new()));
    let filter = gtk::TreeModelFilter::new(&store, None);
    {
        let query = query.clone();
        filter.set_visible_func(move |m, it| {
            let q = query.borrow().to_lowercase();
            if q.is_empty() {
                return true;
            }
            let matches = |i: &gtk::TreeIter| {
                let n: String = m.get(i, 0);
                n.to_lowercase().contains(&q)
            };
            if matches(it) {
                return true;
            }
            if let Some(p) = m.iter_parent(it) {
                if matches(&p) {
                    return true;
                }
            }
            if let Some(c) = m.iter_children(Some(it)) {
                loop {
                    if matches(&c) {
                        return true;
                    }
                    if !m.iter_next(&c) {
                        break;
                    }
                }
            }
            false
        });
    }
    let view = gtk::TreeView::with_model(&filter);
    view.set_headers_visible(false);
    let col = gtk::TreeViewColumn::new();
    let icon_cell = gtk::CellRendererPixbuf::new();
    col.pack_start(&icon_cell, false);
    col.add_attribute(&icon_cell, "texture", 2);
    let cell = gtk::CellRendererText::new();
    col.pack_start(&cell, true);
    col.add_attribute(&cell, "text", 0);
    view.append_column(&col);
    // dev aid for `--screenshot`: show every library's tools
    if std::env::var_os("LOGISIM_EXPAND_ALL").is_some() {
        view.expand_all();
    }

    // Selecting a tool row selects that tool (the Toolbox's `ToolboxManip`).
    {
        let editor = editor.clone();
        view.selection().connect_changed(move |sel| {
            if let Some((model, iter)) = sel.selected() {
                let name: String = model.get(&iter, 1);
                if let Some(circuit) = name.strip_prefix("circuit:") {
                    // a circuit row selects the tool that adds instances of that circuit
                    let tool = state::subcircuit_tool(&mut editor.borrow_mut(), circuit);
                    if let Some(tool) = tool {
                        state::set_tool(&editor, tool);
                    }
                } else if let Some(rest) = name.strip_prefix("ext:") {
                    if let Some((key, cname)) = rest.split_once('\u{1}') {
                        let tool =
                            state::subcircuit_tool_in(&mut editor.borrow_mut(), Some(key), cname);
                        if let Some(tool) = tool {
                            state::set_tool(&editor, tool);
                        }
                    }
                } else if let Some(tool) = state::tool_for(&name) {
                    if !name.is_empty() {
                        state::set_tool(&editor, tool);
                    }
                }
            }
        });
    }
    // `Popups.LibraryPopup`: right-click a loaded library for Unload / Reload.
    {
        let editor = editor.clone();
        let click = gtk::GestureClick::new();
        click.set_button(3);
        let view2 = view.clone();
        click.connect_pressed(move |_, _, x, y| {
            let Some((Some(path), ..)) = view2.path_at_pos(x as i32, y as i32) else {
                return;
            };
            let Some(model) = view2.model() else { return };
            let Some(iter) = model.iter(&path) else {
                return;
            };
            let tool: String = model.get(&iter, 1);
            let Some(key) = tool.strip_prefix("extlib\u{1}") else {
                return;
            };
            let key = key.to_string();
            let pop = gtk::Popover::new();
            pop.set_parent(&view2);
            pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let msg = editor.borrow().unload_message(&key);
            // projectUnloadLibraryItem / projectReloadLibraryItem
            let unload = gtk::Button::with_label("Unload Library");
            let reload = gtk::Button::with_label("Reload Library");
            bx.append(&unload);
            bx.append(&reload);
            pop.set_child(Some(&bx));
            {
                let (editor, pop, view3, key) =
                    (editor.clone(), pop.clone(), view2.clone(), key.clone());
                unload.connect_clicked(move |_| {
                    pop.popdown();
                    let win = view3.root().and_then(|r| r.downcast::<gtk::Window>().ok());
                    match &msg {
                        Some(m) => {
                            // `unloadErrorTitle`
                            let d = gtk::AlertDialog::builder()
                                .message("Cannot Remove Library")
                                .detail(m.as_str())
                                .build();
                            d.show(win.as_ref());
                        }
                        None => {
                            editor
                                .borrow_mut()
                                .unload_libraries(std::slice::from_ref(&key));
                            state::notify(&editor);
                        }
                    }
                });
            }
            {
                let (editor, pop, view3, key) =
                    (editor.clone(), pop.clone(), view2.clone(), key.clone());
                reload.connect_clicked(move |_| {
                    pop.popdown();
                    let r = editor.borrow_mut().reload_library(&key);
                    if let Err(e) = r {
                        let win = view3.root().and_then(|r| r.downcast::<gtk::Window>().ok());
                        gtk::AlertDialog::builder()
                            .message("Could not load library")
                            .detail(e.as_str())
                            .build()
                            .show(win.as_ref());
                    }
                    state::notify(&editor);
                });
            }
            pop.popup();
        });
        view.add_controller(click);
    }
    // Double-clicking a circuit edits it (`Project.setCurrentCircuit`).
    {
        let editor = editor.clone();
        view.connect_row_activated(move |view, path, _| {
            if let Some(model) = view.model() {
                if let Some(iter) = model.iter(path) {
                    let name: String = model.get(&iter, 1);
                    if let Some(circuit) = name.strip_prefix("circuit:") {
                        let ok = editor.borrow_mut().switch_circuit(circuit);
                        if ok {
                            state::notify(&editor);
                        }
                    }
                }
            }
        });
    }
    // Keep the circuit rows in sync with the project.
    {
        let store = store.clone();
        let ed = editor.clone();
        editor.borrow_mut().connect_changed(move || {
            let (names, cur) = {
                let s = ed.borrow();
                (s.project_circuits(), s.circuit.name.clone())
            };
            let current: Vec<String> = names.iter().map(|c| c.name.clone()).collect();
            let shown = circuit_rows(&store);
            if shown != current || cur_marker(&store) != cur {
                rebuild_circuits(&store, &names, &cur);
            }
            let libs = ext_lib_list(&ed.borrow());
            let want: Vec<(String, Vec<String>)> = libs
                .iter()
                .map(|(d, _, n)| (d.clone(), n.clone()))
                .collect();
            if want != ext_shown(&store) {
                rebuild_ext_libs(&store, &libs);
            }
        });
    }
    let sw = gtk::ScrolledWindow::new();
    sw.set_child(Some(&view));
    sw.set_vexpand(true);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search components"));
    search.set_margin_start(4);
    search.set_margin_end(4);
    search.set_margin_top(4);
    search.set_margin_bottom(4);
    {
        let (query, filter, view) = (query.clone(), filter.clone(), view.clone());
        search.connect_search_changed(move |e| {
            *query.borrow_mut() = e.text().to_string();
            filter.refilter();
            if query.borrow().is_empty() {
                view.collapse_all();
            } else {
                view.expand_all();
            }
        });
    }
    let bx = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bx.append(&circuit_toolbar(editor));
    bx.append(&search);
    bx.append(&sw);
    bx
}

/// `ToolboxToolbarModel`: add / move up / move down / edit appearance / remove circuit.
/// (The VHDL button is not shown: VHDL is not ported yet.)
fn circuit_toolbar(editor: &Shared) -> gtk::Box {
    crate::icons::install_toolbar_css();
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("toolbar");
    bar.set_margin_start(4);
    bar.set_margin_top(2);
    let mut buttons: Vec<(gtk::Button, &str)> = Vec::new();
    for (icon, tip, action) in [
        ("ProjectAdd", "Add circuit", "win.add-circuit"),
        (
            "FatArrowNorth",
            "Move viewed circuit up list",
            "win.move-circuit-up",
        ),
        (
            "FatArrowSouth",
            "Move viewed circuit down list",
            "win.move-circuit-down",
        ),
        (
            "AppearEdit",
            "Edit viewed circuit\u{2019}s appearance",
            "win.edit-appearance",
        ),
        (
            "ProjectRemove",
            "Remove viewed circuit",
            "win.remove-circuit",
        ),
    ] {
        let b = gtk::Button::new();
        if let Some(img) = crate::icons::big_image(icon, false) {
            b.set_child(Some(&img));
        }
        b.set_tooltip_text(Some(tip));
        b.set_has_frame(false);
        b.add_css_class("tbtn");
        b.set_action_name(Some(action));
        bar.append(&b);
        buttons.push((b, action));
    }
    // enabled state follows the menu (`LogisimMenuBar` enable listeners)
    let ed = editor.clone();
    let update = move || {
        let s = ed.borrow();
        let n = s.others.len() + 1;
        for (b, action) in &buttons {
            let on = match *action {
                "win.move-circuit-up" => s.cur_index > 0,
                "win.move-circuit-down" => s.cur_index + 1 < n,
                "win.edit-appearance" => false, // appearance editor not ported yet
                _ => true,
            };
            b.set_sensitive(on);
        }
    };
    update();
    editor.borrow_mut().connect_changed(update);
    bar
}
