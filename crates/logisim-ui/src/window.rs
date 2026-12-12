//! Port of `gui.main.Frame`: the project window and its split-pane layout.
//!
//! Layout (Frame constructor): vertical split — left region (explorer tab over attribute
//! table + zoom) | right region (canvas). Defaults from `AppPreferences`: main split 0.25,
//! left split 0.5, window = half screen width x full screen height.

use crate::{attr_table::AttrTable, canvas::Canvas, explorer, menu, state, toolbar, zoom, Options};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::i18n::Strings;

const S: Strings = Strings::new("gui/gui");

pub struct MainWindow;

impl MainWindow {
    pub fn build(app: &gtk::Application, options: &Options) {
        let win = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Logirust-evolution")
            .show_menubar(true)
            .build();

        // AppPreferences defaults: half the screen width, the full screen height.
        let (sw, sh) = screen_size();
        win.set_default_size((sw / 2).max(640), sh.max(480));

        app.set_menubar(Some(&menu::build_menubar(app)));
        let editor = state::EditorState::new();
        if options.demo {
            state::load_demo(&editor);
        }
        if let Some(path) = &options.open {
            if let Err(e) = crate::files::open_path(&editor, std::path::Path::new(path)) {
                eprintln!("could not open {path}: {e}");
            }
        }
        install_actions(app, &win, &editor);

        let zoom_model = zoom::ZoomModel::new(1.0, true);
        let canvas = Canvas::new(&zoom_model, &editor);

        // Left: [explorer / simulation tabs] over [attribute table + zoom control].
        let top_tabs = gtk::Notebook::new();
        top_tabs.append_page(
            &explorer::build_explorer(&editor),
            Some(&gtk::Label::new(Some(&S.get("designTab")))),
        );
        top_tabs.append_page(
            &gtk::Box::new(gtk::Orientation::Vertical, 0),
            Some(&gtk::Label::new(Some(&S.get("simulateTab")))),
        );

        let attr = std::rc::Rc::new(AttrTable::new("main"));
        {
            let attr = attr.clone();
            let ed = editor.clone();
            editor.borrow_mut().connect_changed(move || {
                let s = ed.borrow();
                let one = if s.selection.len() == 1 {
                    s.selection.iter().next().copied()
                } else {
                    None
                };
                match one {
                    Some(state::Item::Comp(id)) => {
                        if let Some(c) = s.circuit.component(id) {
                            let (title, specs) = (c.attr_title(), c.attr_specs());
                            // Rebuild outside the signal handler that may have caused this.
                            let (attr, ed) = (attr.clone(), ed.clone());
                            gtk::glib::idle_add_local_once(move || {
                                attr.set_component(&ed, id, &title, &specs);
                            });
                        }
                    }
                    _ => attr.set_circuit(&s.circuit.name),
                }
            });
        }
        let bottom_tabs = gtk::Notebook::new();
        bottom_tabs.append_page(
            &attr.widget,
            Some(&gtk::Label::new(Some(&S.get("propertiesTab")))),
        );
        bottom_tabs.append_page(
            &gtk::Box::new(gtk::Orientation::Vertical, 0),
            Some(&gtk::Label::new(Some(&S.get("stateTab")))),
        );
        let bottom = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bottom_tabs.set_vexpand(true);
        bottom.append(&bottom_tabs);
        bottom.append(&zoom::build_zoom_control(&zoom_model));

        let left = paned(gtk::Orientation::Vertical, &top_tabs, &bottom, 0.5);

        let scroller = gtk::ScrolledWindow::new();
        scroller.set_child(Some(&canvas.widget));
        scroller.set_hexpand(true);
        scroller.set_vexpand(true);
        // grabbing focus on a click must not scroll the canvas back to its top-left
        if let Some(vp) = scroller
            .child()
            .and_then(|c| c.downcast::<gtk::Viewport>().ok())
        {
            vp.set_scroll_to_focus(false);
        }

        let main_split = paned(gtk::Orientation::Horizontal, &left, &scroller, 0.25);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&toolbar::build_toolbar(&editor));
        root.append(&main_split);
        win.set_child(Some(&root));
        state::notify(&editor);
        win.set_title(Some(&crate::files::window_title(&editor)));
        win.present();

        {
            let win = win.clone();
            glib::idle_add_local_once(move || {
                // dev aid: LOGISIM_AUTOTICK=<Hz> starts auto-tick at that frequency
                if let Some(f) = std::env::var("LOGISIM_AUTOTICK")
                    .ok()
                    .and_then(|v| v.parse::<f64>().ok())
                {
                    gtk::prelude::ActionGroupExt::activate_action(
                        &win,
                        "tick-freq",
                        Some(&crate::menu::freq_key(f).to_variant()),
                    );
                    if std::env::var_os("LOGISIM_FAST").is_some() {
                        // dev aid: LOGISIM_FAST=1 turns fast mode on first
                        gtk::prelude::ActionGroupExt::activate_action(&win, "fast-mode", None);
                    }
                    if std::env::var_os("LOGISIM_NATIVE").is_some() {
                        // dev aid: LOGISIM_NATIVE=1 turns native compiled mode on first
                        gtk::prelude::ActionGroupExt::activate_action(&win, "native-mode", None);
                    }
                    gtk::prelude::ActionGroupExt::activate_action(&win, "tick-enable", None);
                }
            });
        }
        if let Some(path) = options.screenshot.clone() {
            schedule_screenshot(&win, path);
        }
    }
}

/// A `Paned` whose divider sits at `fraction` of the allocated size (HorizontalSplitPane/...).
fn paned(
    orientation: gtk::Orientation,
    a: &impl IsA<gtk::Widget>,
    b: &impl IsA<gtk::Widget>,
    fraction: f64,
) -> gtk::Paned {
    let p = gtk::Paned::new(orientation);
    p.set_start_child(Some(a));
    p.set_end_child(Some(b));
    p.set_resize_start_child(true);
    p.set_resize_end_child(true);
    p.set_shrink_start_child(false);
    p.set_shrink_end_child(false);
    let done = std::cell::Cell::new(false);
    p.connect_map(move |p| {
        if !done.replace(true) {
            let p = p.clone();
            glib::idle_add_local_once(move || {
                let total = if p.orientation() == gtk::Orientation::Horizontal {
                    p.width()
                } else {
                    p.height()
                };
                p.set_position((f64::from(total) * fraction) as i32);
            });
        }
    });
    p
}

fn screen_size() -> (i32, i32) {
    gtk::gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_then(|m| m.downcast::<gtk::gdk::Monitor>().ok())
        .map_or((1280, 800), |m| {
            let g = m.geometry();
            (g.width(), g.height())
        })
}

fn install_actions(app: &gtk::Application, win: &gtk::ApplicationWindow, editor: &state::Shared) {
    crate::files::install(win, editor);
    let delete = gio::SimpleAction::new("delete", None);
    {
        let editor = editor.clone();
        delete.connect_activate(move |_, _| state::delete_selection(&editor));
    }
    win.add_action(&delete);

    let reset = gio::SimpleAction::new("sim-reset", None);
    {
        let editor = editor.clone();
        reset.connect_activate(move |_, _| state::reset_simulation(&editor));
    }
    win.add_action(&reset);

    let half = gio::SimpleAction::new("tick-half", None);
    {
        let editor = editor.clone();
        half.connect_activate(move |_, _| {
            state::tick_half(&editor);
        });
    }
    win.add_action(&half);

    let full = gio::SimpleAction::new("tick-full", None);
    {
        let editor = editor.clone();
        full.connect_activate(move |_, _| {
            if state::tick_half(&editor) {
                state::tick_half(&editor);
            }
        });
    }
    win.add_action(&full);

    // Port extension: Simulate > Fast mode. Auto-tick then runs on `FastSim` (precompiled)
    // whenever the circuit allows it; otherwise it stays on the accurate engine.
    let fast = gio::SimpleAction::new_stateful("fast-mode", None, &false.to_variant());
    {
        let editor = editor.clone();
        fast.connect_activate(move |a, _| {
            let on = !a.state().and_then(|v| v.get::<bool>()).unwrap_or(false);
            a.set_state(&on.to_variant());
            editor.borrow_mut().fast_mode = on;
        });
    }
    win.add_action(&fast);

    // Port extension: Simulate > Native compiled mode. Auto-tick then runs fast mode compiled to
    // machine code with the system C compiler (on the simulation thread, once per
    // process). Without a compiler it falls back to fast mode and says why.
    let native = gio::SimpleAction::new_stateful("native-mode", None, &false.to_variant());
    {
        let editor = editor.clone();
        native.connect_activate(move |a, _| {
            let on = !a.state().and_then(|v| v.get::<bool>()).unwrap_or(false);
            a.set_state(&on.to_variant());
            editor.borrow_mut().native_mode = on;
        });
    }
    win.add_action(&native);

    let assembly = gio::SimpleAction::new("assembly-viewer", None);
    {
        let (editor, win2) = (editor.clone(), win.clone());
        assembly.connect_activate(move |_, _| crate::assembly_ui::show(&win2, &editor));
    }
    win.add_action(&assembly);

    // Auto-tick (Simulate > Auto-Tick Enabled) at the circuit's tick frequency
    // (`Simulator.SimThread`: one half cycle per 1/f seconds; when the machine cannot keep up
    // it ticks as fast as it can, like the Java thread falling behind).
    let auto = gio::SimpleAction::new_stateful("tick-enable", None, &false.to_variant());
    {
        let editor = editor.clone();
        auto.connect_activate(move |a, _| {
            let on = !a.state().and_then(|v| v.get::<bool>()).unwrap_or(false);
            a.set_state(&on.to_variant());
            // `Simulator.setAutoTicking` -> simulatorStateChanged -> `TickCounter.clear`
            let mut s = editor.borrow_mut();
            s.auto_ticking = on;
            s.clear_tick_counter();
        });
    }
    {
        // The ticking itself runs on the simulation thread (`ticker`); this timer, at a priority
        // below GTK's redraw and input, starts/stops it, shows its snapshots and keeps the menu
        // state right when the clock dies.
        let editor = editor.clone();
        let auto = auto.clone();
        glib::timeout_add_local_full(
            std::time::Duration::from_millis(16),
            glib::Priority::DEFAULT_IDLE,
            move || {
                crate::ticker::frame(&editor);
                let on = editor.borrow().auto_ticking;
                if auto.state().and_then(|v| v.get::<bool>()) != Some(on) {
                    auto.set_state(&on.to_variant());
                }
                glib::ControlFlow::Continue
            },
        );
    }
    win.add_action(&auto);
    {
        // Buzzer sound follows the simulation (`Buzzer.Data` thread)
        let editor = editor.clone();
        let sound = std::cell::RefCell::new(crate::sound::Sound::default());
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            sound.borrow_mut().update(&editor);
            glib::ControlFlow::Continue
        });
    }

    {
        // POR timers (`PORState`'s Swing timer): keep propagating while one is running
        let editor = editor.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            let (pending, ticking) = {
                let e = editor.borrow();
                (
                    e.sim.por_pending() || e.sim.rtc_pending() || e.sim.telnet_pending(),
                    e.auto_ticking,
                )
            };
            if pending && !ticking {
                editor.borrow_mut().sim_propagate();
                state::notify(&editor);
            }
            glib::ControlFlow::Continue
        });
    }

    {
        // Simulate > Timing diagram (`LogFrame`)
        let log = gio::SimpleAction::new("log", None);
        let (editor, w) = (editor.clone(), win.clone());
        log.connect_activate(move |_, _| crate::logwin::open(&editor, w.upcast_ref()));
        win.add_action(&log);
    }

    // Simulate > Auto-Tick Frequency (radio group, `MenuSimulate.TickFrequencyChoice`)
    let freq = gio::SimpleAction::new_stateful(
        "tick-freq",
        Some(glib::VariantTy::STRING),
        &crate::menu::freq_key(state::tick_frequency(editor)).to_variant(),
    );
    {
        let editor = editor.clone();
        freq.connect_activate(move |a, p| {
            if let Some(key) = p.and_then(|v| v.get::<String>()) {
                if let Ok(f) = key.parse::<f64>() {
                    state::set_tick_frequency(&editor, f);
                    a.set_state(&key.to_variant());
                    state::notify(&editor);
                }
            }
        });
    }
    win.add_action(&freq);

    // Port extension: Simulate > Auto-Tick Frequency > Custom... (any positive Hz value)
    let custom = gio::SimpleAction::new("tick-freq-custom", None);
    {
        let editor = editor.clone();
        let parent = win.clone();
        custom.connect_activate(move |_, _| {
            let dlg = gtk::Window::new();
            dlg.set_title(Some("Custom tick frequency"));
            dlg.set_transient_for(Some(&parent));
            dlg.set_modal(true);
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 8);
            bx.set_margin_top(12);
            bx.set_margin_bottom(12);
            bx.set_margin_start(12);
            bx.set_margin_end(12);
            bx.append(&gtk::Label::new(Some("Tick frequency:")));
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let entry = gtk::Entry::new();
            entry.set_hexpand(true);
            entry.set_activates_default(true);
            let unit = gtk::DropDown::from_strings(&["Hz", "kHz", "MHz"]);
            let cur = state::tick_frequency(&editor);
            let (idx, div) = if cur >= 1e6 {
                (2, 1e6)
            } else if cur >= 1e3 {
                (1, 1e3)
            } else {
                (0, 1.0)
            };
            unit.set_selected(idx);
            entry.set_text(&crate::menu::freq_key(cur / div));
            row.append(&entry);
            row.append(&unit);
            bx.append(&row);
            let msg = gtk::Label::new(None);
            bx.append(&msg);
            let ok = gtk::Button::with_label("OK");
            ok.add_css_class("suggested-action");
            bx.append(&ok);
            dlg.set_child(Some(&bx));
            dlg.set_default_widget(Some(&ok));
            {
                let editor = editor.clone();
                let dlg = dlg.clone();
                let entry = entry.clone();
                let unit = unit.clone();
                ok.connect_clicked(move |_| match entry.text().trim().parse::<f64>() {
                    Ok(f) if f.is_finite() && f > 0.0 => {
                        let mult = [1.0, 1e3, 1e6][unit.selected().min(2) as usize];
                        state::set_tick_frequency(&editor, f * mult);
                        state::notify(&editor);
                        dlg.close();
                    }
                    _ => msg.set_text("Enter a positive number."),
                });
            }
            dlg.present();
        });
    }
    win.add_action(&custom);
    {
        // keep the radio group in step with the edited circuit's frequency
        let editor = editor.clone();
        let freq = freq.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
            let key = crate::menu::freq_key(state::tick_frequency(&editor));
            if freq.state().and_then(|v| v.get::<String>()).as_deref() != Some(key.as_str()) {
                freq.set_state(&key.to_variant());
            }
            glib::ControlFlow::Continue
        });
    }

    for (name, f) in [
        ("cut", state::cut_selection as fn(&state::Shared)),
        ("copy", state::copy_selection),
        ("paste", state::paste),
        ("duplicate", state::duplicate),
    ] {
        let a = gio::SimpleAction::new(name, None);
        let editor = editor.clone();
        a.connect_activate(move |_, _| f(&editor));
        win.add_action(&a);
    }

    let undo = gio::SimpleAction::new("undo", None);
    {
        let editor = editor.clone();
        undo.connect_activate(move |_, _| state::undo(&editor));
    }
    win.add_action(&undo);
    let redo = gio::SimpleAction::new("redo", None);
    {
        let editor = editor.clone();
        redo.connect_activate(move |_, _| state::redo(&editor));
    }
    win.add_action(&redo);
    // Keep the Edit menu's Undo/Redo labels and enabled state in sync with the history.
    {
        let ed = editor.clone();
        let (undo_c, redo_c) = (undo.clone(), redo.clone());
        editor.borrow_mut().connect_changed(move || {
            let s = ed.borrow();
            undo_c.set_enabled(!s.undo.is_empty());
            redo_c.set_enabled(!s.redo.is_empty());
            menu::set_undo_redo_labels(&s.undo_label(), &s.redo_label());
        });
        undo.set_enabled(false);
        redo.set_enabled(false);
    }

    let select_all = gio::SimpleAction::new("select-all", None);
    {
        let editor = editor.clone();
        select_all.connect_activate(move |_, _| state::select_all(&editor));
    }
    win.add_action(&select_all);

    let about = gio::SimpleAction::new("help-about", None);
    {
        let win = win.clone();
        about.connect_activate(move |_, _| {
            gtk::AlertDialog::builder()
                .message("Logirust-evolution")
                .detail("A port of Logisim-evolution to Rust and GTK4. Work in progress.\nLogisim-evolution is free software released under the GNU GPLv3.")
                .build()
                .show(Some(&win));
        });
    }
    win.add_action(&about);
    let prefs_action = gio::SimpleAction::new("preferences", None);
    {
        let editor = editor.clone();
        let win = win.clone();
        prefs_action.connect_activate(move |_, _| crate::prefs_window::show(&win, &editor));
    }
    win.add_action(&prefs_action);
    crate::prefs::apply_value_chars();
    let quit = gio::SimpleAction::new("quit", None);
    {
        // `ProjectActions.doQuit`
        let (app, ed, w) = (app.clone(), editor.clone(), win.clone());
        quit.connect_activate(move |_, _| {
            let app = app.clone();
            let title = logisim_core::i18n::Strings::new("proj/proj").get("confirmQuitTitle");
            crate::files::confirm_close(&w, &ed, &title, Box::new(move || app.quit()));
        });
    }
    win.add_action(&quit);
}

/// Dev aid: render the window contents to a PNG after layout settles, then quit.
fn schedule_screenshot(win: &gtk::ApplicationWindow, path: String) {
    let win = win.clone();
    if std::env::var_os("LOGISIM_SHOW_PREFS").is_some() {
        gtk::prelude::ActionGroupExt::activate_action(&win, "preferences", None);
    }
    let show_log = std::env::var_os("LOGISIM_SHOW_LOG").is_some();
    if show_log {
        gtk::prelude::ActionGroupExt::activate_action(&win, "log", None);
    }
    let hex = std::env::var_os("LOGISIM_HEX_EDITOR").is_some();
    if hex {
        gtk::prelude::ActionGroupExt::activate_action(&win, "edit-contents", None);
    }
    let delay = std::env::var("LOGISIM_SHOT_DELAY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1500);
    glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || {
        let hex_win = hex
            .then(|| {
                gtk::Window::list_toplevels()
                    .into_iter()
                    .filter_map(|w| w.downcast::<gtk::Window>().ok())
                    .find(|w| w.title().as_deref() == Some("Hex Editor"))
            })
            .flatten();
        let log_win = show_log
            .then(|| {
                gtk::Window::list_toplevels()
                    .into_iter()
                    .filter_map(|w| w.downcast::<gtk::Window>().ok())
                    .find(|w| w.title().is_some_and(|t| t.starts_with("Timing diagram")))
            })
            .flatten();
        let target: gtk::Widget = hex_win
            .or(log_win)
            .map(|w| w.upcast())
            .or_else(|| crate::prefs_window::current().map(|w| w.upcast()))
            .unwrap_or_else(|| win.clone().upcast());
        let paintable = gtk::WidgetPaintable::new(Some(&target));
        let (w, h) = (target.width(), target.height());
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, f64::from(w), f64::from(h));
        if let (Some(node), Some(native)) = (snapshot.to_node(), target.native()) {
            if let Some(renderer) = native.renderer() {
                let texture = renderer.render_texture(&node, None);
                if let Err(e) = texture.save_to_png(&path) {
                    eprintln!("screenshot failed: {e}");
                }
            }
        }
        if let Some(app) = win.application() {
            app.quit();
        }
    });
}
