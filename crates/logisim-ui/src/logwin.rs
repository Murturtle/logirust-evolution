//! Port of `gui.log` (the timing diagram): `LogFrame` with its Signals / Table / Chronogram /
//! Options / File tabs, on top of `logisim_core::log::Model`.
//!
//! DEVIATIONS: one window with a notebook instead of the Frame's side panels; the Signals tab
//! uses two lists with buttons instead of drag and drop; the Table shows one row per value
//! change; the clock-source choice dialogs are replaced by the first clock.

use crate::state::Shared;
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::circuit::Circuit;
use logisim_core::i18n::Strings;
use logisim_core::log::{self, Ctx, LogWriter, Model};
use logisim_core::sim::Simulation;
use logisim_core::std::wiring::Radix;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const S: Strings = Strings::new("gui/gui");

pub struct LogState {
    pub model: Model,
    /// Name of the circuit the model was built for.
    pub root: String,
    pub writer: LogWriter,
}

pub type LogShared = Arc<Mutex<Option<LogState>>>;

pub fn new_shared() -> LogShared {
    Arc::new(Mutex::new(None))
}

/// `Model.propagationCompleted` / `simulatorReset` for a simulation that just changed.
pub fn record(log: &LogShared, sim: &Simulation, root: &Circuit, lib: &[&Circuit], reset: bool) {
    let mut g = log.lock().unwrap();
    let Some(st) = g.as_mut() else {
        return;
    };
    if st.root != root.name {
        return;
    }
    let ctx = Ctx { sim, root, lib };
    if reset {
        st.model.simulator_reset(&ctx);
    } else {
        st.model.propagation_completed(&ctx, false, false, true);
    }
    st.writer.update(&st.model, reset);
}

/// Runs `f` with a `Ctx` of the editor's root circuit and simulation.
fn with_ctx<R>(editor: &Shared, f: impl FnOnce(&Ctx) -> R) -> R {
    let s = editor.borrow();
    let lib: Vec<&Circuit> = s
        .others
        .iter()
        .chain(std::iter::once(&s.circuit))
        .chain(s.lib_circuits.iter())
        .collect();
    let ctx = Ctx {
        sim: &s.sim,
        root: &s.circuit,
        lib: &lib,
    };
    f(&ctx)
}

/// `Simulate > Timing diagram`: creates (or rebuilds) the model for the current circuit and shows
/// the window.
pub fn open(editor: &Shared, parent: &gtk::Window) {
    let log = editor.borrow().log.clone();
    let name = editor.borrow().circuit.name.clone();
    {
        let needs = log.lock().unwrap().as_ref().is_none_or(|s| s.root != name);
        if needs {
            let model = with_ctx(editor, Model::new);
            *log.lock().unwrap() = Some(LogState {
                model,
                root: name.clone(),
                writer: LogWriter::new(),
            });
        }
    }
    let win = gtk::Window::builder()
        .title(S.fmt("logFrameTitle", &[&name, &project_name(editor)]))
        .default_width(900)
        .default_height(560)
        .transient_for(parent)
        .build();
    let nb = gtk::Notebook::new();
    let chrono = build_chrono(&log);
    nb.append_page(
        &chrono.widget,
        Some(&gtk::Label::new(Some(&S.get("ChronoTitle")))),
    );
    let table = build_table(&log);
    nb.append_page(
        &table.widget,
        Some(&gtk::Label::new(Some(&S.get("tableTab")))),
    );
    let sel = build_selection(editor, &log);
    nb.append_page(
        &sel.widget,
        Some(&gtk::Label::new(Some(&S.get("selectionTab")))),
    );
    let opts = build_options(editor, &log);
    nb.append_page(&opts, Some(&gtk::Label::new(Some(&S.get("optionsTab")))));
    let file = build_file(&log);
    nb.append_page(&file, Some(&gtk::Label::new(Some(&S.get("fileTab")))));
    win.set_child(Some(&nb));

    // refresh whenever the model changed
    let seen = Cell::new((u64::MAX, u64::MAX));
    let editor2 = editor.clone();
    let log2 = log.clone();
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        if !win.is_visible() {
            return gtk::glib::ControlFlow::Break;
        }
        let (v, sv) = {
            let g = log2.lock().unwrap();
            match g.as_ref() {
                Some(s) => (s.model.version, s.model.structure_version),
                None => (0, 0),
            }
        };
        if seen.get() != (v, sv) {
            let structure_changed = seen.get().1 != sv;
            seen.set((v, sv));
            chrono.refresh();
            table.refresh(structure_changed);
            if structure_changed {
                sel.refresh(&editor2);
            }
        }
        gtk::glib::ControlFlow::Continue
    });
    win_present(&nb);
}

fn project_name(editor: &Shared) -> String {
    editor
        .borrow()
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .map_or_else(
            || "Untitled".to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
}

fn win_present(nb: &gtk::Notebook) {
    if let Some(w) = nb.root().and_then(|r| r.downcast::<gtk::Window>().ok()) {
        w.present();
    }
}

// ---------------------------------------------------------------------------------------------
// Chronogram

struct Chrono {
    widget: gtk::Box,
    area: gtk::DrawingArea,
}

impl Chrono {
    fn refresh(&self) {
        self.area.queue_draw();
    }
}

const NAME_W: f64 = 170.0;
const ROW_H: f64 = 28.0;
const HEAD_H: f64 = 22.0;

fn build_chrono(log: &LogShared) -> Chrono {
    let area = gtk::DrawingArea::new();
    let px_per_scale = Rc::new(Cell::new(40.0f64)); // pixels per `time_scale`
    {
        let log = log.clone();
        let zoom = px_per_scale.clone();
        area.set_draw_func(move |a, cr, w, h| {
            let g = log.lock().unwrap();
            let Some(st) = g.as_ref() else {
                return;
            };
            let m = &st.model;
            cr.set_source_rgb(1.0, 1.0, 1.0);
            let _ = cr.paint();
            let ts = m.time_scale().max(1) as f64;
            let t0 = m.start_time();
            let scale = zoom.get() / ts;
            let wave_w = ((m.time_end() - t0) as f64 * scale).max(1.0);
            let need_w = NAME_W + wave_w + 20.0;
            let need_h = HEAD_H + ROW_H * m.signals().len() as f64 + 10.0;
            a.set_content_width(need_w as i32);
            a.set_content_height(need_h as i32);
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
            cr.set_font_size(11.0);
            // time axis
            cr.set_source_rgb(0.4, 0.4, 0.4);
            let tick = ts * 2.0_f64.powi(((60.0 / zoom.get()).log2().ceil()).max(0.0) as i32);
            let mut t = (t0 as f64 / tick).ceil() * tick;
            while t <= m.time_end() as f64 {
                let x = NAME_W + (t - t0 as f64) * scale;
                cr.move_to(x, HEAD_H - 4.0);
                cr.line_to(x, h as f64);
                cr.set_source_rgba(0.8, 0.8, 0.8, 1.0);
                cr.set_line_width(0.5);
                let _ = cr.stroke();
                cr.set_source_rgb(0.3, 0.3, 0.3);
                cr.move_to(x + 2.0, 12.0);
                let _ = cr.show_text(&log::format_duration(t as i64));
                t += tick;
            }
            for (i, s) in m.signals().iter().enumerate() {
                let y0 = HEAD_H + ROW_H * i as f64;
                // name
                cr.set_source_rgb(0.0, 0.0, 0.0);
                cr.move_to(4.0, y0 + ROW_H / 2.0 + 4.0);
                let _ = cr.show_text(s.info.display_name());
                cr.set_source_rgba(0.8, 0.8, 0.8, 1.0);
                cr.set_line_width(0.5);
                cr.move_to(0.0, y0 + ROW_H);
                cr.line_to(w as f64, y0 + ROW_H);
                let _ = cr.stroke();
                let (top, bot) = (y0 + 5.0, y0 + ROW_H - 5.0);
                let bus = s.info.width() > 1;
                let segs = s.segments();
                for (k, (start, dur, v)) in segs.iter().enumerate() {
                    let x1 = NAME_W + (*start - t0) as f64 * scale;
                    let x2 = NAME_W + (*start + *dur - t0) as f64 * scale;
                    if bus {
                        let col = v.color();
                        cr.set_source_rgb(
                            f64::from(col.r()) / 255.0,
                            f64::from(col.g()) / 255.0,
                            f64::from(col.b()) / 255.0,
                        );
                        cr.set_line_width(1.5);
                        let k2 = 3.0f64.min((x2 - x1) / 2.0);
                        cr.move_to(x1 + k2, top);
                        cr.line_to(x2 - k2, top);
                        cr.line_to(x2, (top + bot) / 2.0);
                        cr.line_to(x2 - k2, bot);
                        cr.line_to(x1 + k2, bot);
                        cr.line_to(x1, (top + bot) / 2.0);
                        cr.close_path();
                        let _ = cr.stroke();
                        cr.set_source_rgb(0.0, 0.0, 0.0);
                        if x2 - x1 > 12.0 {
                            let _ = cr.save();
                            cr.rectangle(x1 + 3.0, top, (x2 - x1 - 6.0).max(0.0), bot - top);
                            cr.clip();
                            cr.move_to(x1 + 5.0, (top + bot) / 2.0 + 4.0);
                            let _ = cr.show_text(&s.info.format(*v));
                            let _ = cr.restore();
                        }
                    } else {
                        let col = v.color();
                        cr.set_source_rgb(
                            f64::from(col.r()) / 255.0,
                            f64::from(col.g()) / 255.0,
                            f64::from(col.b()) / 255.0,
                        );
                        cr.set_line_width(1.5);
                        let y = if *v == logisim_core::data::Value::TRUE {
                            top
                        } else if *v == logisim_core::data::Value::FALSE {
                            bot
                        } else {
                            (top + bot) / 2.0
                        };
                        if k > 0 {
                            let py = match segs[k - 1].2 {
                                p if p == logisim_core::data::Value::TRUE => top,
                                p if p == logisim_core::data::Value::FALSE => bot,
                                _ => (top + bot) / 2.0,
                            };
                            cr.move_to(x1, py);
                            cr.line_to(x1, y);
                        }
                        cr.move_to(x1, y);
                        cr.line_to(x2, y);
                        let _ = cr.stroke();
                    }
                }
            }
            // name column separator
            cr.set_source_rgb(0.5, 0.5, 0.5);
            cr.move_to(NAME_W, 0.0);
            cr.line_to(NAME_W, h as f64);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        });
    }
    let sw = gtk::ScrolledWindow::new();
    sw.set_child(Some(&area));
    sw.set_vexpand(true);
    sw.set_hexpand(true);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_start(6);
    bar.set_margin_top(4);
    let zin = gtk::Button::with_label("Zoom +");
    let zout = gtk::Button::with_label("Zoom −");
    {
        let (z, a) = (px_per_scale.clone(), area.clone());
        zin.connect_clicked(move |_| {
            z.set((z.get() * 1.5).min(2000.0));
            a.queue_draw();
        });
    }
    {
        let (z, a) = (px_per_scale, area.clone());
        zout.connect_clicked(move |_| {
            z.set((z.get() / 1.5).max(2.0));
            a.queue_draw();
        });
    }
    bar.append(&zin);
    bar.append(&zout);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&bar);
    root.append(&sw);
    Chrono { widget: root, area }
}

// ---------------------------------------------------------------------------------------------
// Table

struct Table {
    widget: gtk::Box,
    grid: gtk::Grid,
    log: LogShared,
}

fn build_table(log: &LogShared) -> Table {
    let grid = gtk::Grid::new();
    grid.set_column_spacing(12);
    grid.set_margin_start(8);
    grid.set_margin_top(6);
    let sw = gtk::ScrolledWindow::new();
    sw.set_child(Some(&grid));
    sw.set_vexpand(true);
    sw.set_hexpand(true);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&sw);
    let t = Table {
        widget: root,
        grid,
        log: log.clone(),
    };
    t.refresh(true);
    t
}

impl Table {
    /// One row per value change, newest first (at most 300 rows).
    fn refresh(&self, _structure: bool) {
        while let Some(c) = self.grid.first_child() {
            self.grid.remove(&c);
        }
        let g = self.log.lock().unwrap();
        let Some(st) = g.as_ref() else {
            return;
        };
        let m = &st.model;
        if m.signals().is_empty() {
            self.grid.attach(
                &gtk::Label::new(Some(&S.get("tableEmptyMessage"))),
                0,
                0,
                1,
                1,
            );
            return;
        }
        let head = |text: &str| {
            let l = gtk::Label::new(None);
            l.set_markup(&format!("<b>{}</b>", gtk::glib::markup_escape_text(text)));
            l.set_xalign(0.0);
            l
        };
        self.grid.attach(&head("Time"), 0, 0, 1, 1);
        for (i, s) in m.signals().iter().enumerate() {
            self.grid
                .attach(&head(s.info.display_name()), i as i32 + 1, 0, 1, 1);
        }
        // change times
        let mut times: Vec<i64> = m
            .signals()
            .iter()
            .flat_map(|s| s.segments().into_iter().map(|(t, _, _)| t))
            .collect();
        times.sort_unstable();
        times.dedup();
        let shown: Vec<i64> = times.into_iter().rev().take(300).collect();
        for (r, t) in shown.iter().enumerate() {
            let l = gtk::Label::new(Some(&log::format_duration(*t)));
            l.set_xalign(0.0);
            self.grid.attach(&l, 0, r as i32 + 1, 1, 1);
            for (i, s) in m.signals().iter().enumerate() {
                let l = gtk::Label::new(Some(&s.formatted_value(*t)));
                l.set_xalign(0.0);
                l.add_css_class("monospace");
                self.grid.attach(&l, i as i32 + 1, r as i32 + 1, 1, 1);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Signals (selection)

struct Selection {
    widget: gtk::Box,
    avail: gtk::ListBox,
    chosen: gtk::ListBox,
    candidates: Rc<RefCell<Vec<log::SignalInfo>>>,
    log: LogShared,
}

fn build_selection(editor: &Shared, log: &LogShared) -> Selection {
    let avail = gtk::ListBox::new();
    let chosen = gtk::ListBox::new();
    avail.set_selection_mode(gtk::SelectionMode::Multiple);
    let candidates = Rc::new(RefCell::new(Vec::new()));
    let boxed = |title: &str, list: &gtk::ListBox| {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let l = gtk::Label::new(Some(title));
        l.set_xalign(0.0);
        b.append(&l);
        let sw = gtk::ScrolledWindow::new();
        sw.set_child(Some(list));
        sw.set_vexpand(true);
        sw.set_hexpand(true);
        b.append(&sw);
        b
    };
    let left = boxed(&S.get("exploreLabel"), &avail);
    let right = boxed(&S.get("listLabel"), &chosen);
    let add = gtk::Button::with_label("Add →");
    let remove = gtk::Button::with_label("← Remove");
    let up = gtk::Button::with_label("Up");
    let down = gtk::Button::with_label("Down");
    let radix =
        gtk::DropDown::from_strings(&["2", "8", "10 (signed)", "10 (unsigned)", "16", "float"]);
    let mid = gtk::Box::new(gtk::Orientation::Vertical, 6);
    mid.set_valign(gtk::Align::Center);
    for w in [&add, &remove, &up, &down] {
        mid.append(w);
    }
    mid.append(&gtk::Label::new(Some(&S.get("tableHeaderHelp"))));
    mid.append(&radix);
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    root.set_margin_start(8);
    root.set_margin_end(8);
    root.set_margin_top(8);
    root.set_margin_bottom(8);
    root.append(&left);
    root.append(&mid);
    root.append(&right);
    let sel = Selection {
        widget: root,
        avail: avail.clone(),
        chosen: chosen.clone(),
        candidates: candidates.clone(),
        log: log.clone(),
    };
    sel.refresh(editor);
    {
        let (editor, log, avail, cands) = (
            editor.clone(),
            log.clone(),
            avail.clone(),
            candidates.clone(),
        );
        add.connect_clicked(move |_| {
            let picked: Vec<usize> = avail
                .selected_rows()
                .iter()
                .map(|r| r.index() as usize)
                .collect();
            for i in picked {
                let info = cands.borrow().get(i).cloned();
                if let Some(info) = info {
                    with_ctx(&editor, |ctx| {
                        if let Some(st) = log.lock().unwrap().as_mut() {
                            st.model.add_signal(ctx, info);
                        }
                    });
                }
            }
        });
    }
    {
        let (log, chosen) = (log.clone(), chosen.clone());
        remove.connect_clicked(move |_| {
            let mut idx: Vec<usize> = chosen
                .selected_rows()
                .iter()
                .map(|r| r.index() as usize)
                .collect();
            idx.sort_unstable_by(|a, b| b.cmp(a));
            if let Some(st) = log.lock().unwrap().as_mut() {
                for i in idx {
                    st.model.remove_signal(i);
                }
            }
        });
    }
    for (btn, delta) in [(up, -1i32), (down, 1)] {
        let (log, chosen) = (log.clone(), chosen.clone());
        btn.connect_clicked(move |_| {
            let Some(r) = chosen.selected_row() else {
                return;
            };
            let i = r.index();
            let j = i + delta;
            if j < 0 {
                return;
            }
            if let Some(st) = log.lock().unwrap().as_mut() {
                st.model.move_signal(i as usize, j as usize);
            }
        });
    }
    {
        let (log, chosen) = (log.clone(), chosen.clone());
        radix.connect_selected_notify(move |d| {
            let Some(r) = chosen.selected_row() else {
                return;
            };
            let rx = Radix::ALL[(d.selected() as usize).min(5)];
            if let Some(st) = log.lock().unwrap().as_mut() {
                st.model.set_radix(r.index() as usize, rx);
            }
        });
    }
    sel
}

impl Selection {
    fn refresh(&self, editor: &Shared) {
        while let Some(c) = self.avail.first_child() {
            self.avail.remove(&c);
        }
        while let Some(c) = self.chosen.first_child() {
            self.chosen.remove(&c);
        }
        let cands = with_ctx(editor, log::candidates);
        for c in &cands {
            let l = gtk::Label::new(Some(c.display_name()));
            l.set_xalign(0.0);
            self.avail.append(&l);
        }
        *self.candidates.borrow_mut() = cands;
        if let Some(st) = self.log.lock().unwrap().as_ref() {
            for s in st.model.signals() {
                let l = gtk::Label::new(Some(s.info.display_name()));
                l.set_xalign(0.0);
                self.chosen.append(&l);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Options (mode, history)

fn build_options(editor: &Shared, log: &LogShared) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_start(12);
    root.set_margin_top(12);
    let mode =
        gtk::DropDown::from_strings(&[&S.get("stepTime"), &S.get("realTime"), &S.get("clockTime")]);
    let fine = gtk::CheckButton::with_label(&S.get("fineDetail"));
    let scale = gtk::Entry::new();
    let gate = gtk::Entry::new();
    let hist = gtk::Entry::new();
    {
        let g = log.lock().unwrap();
        if let Some(st) = g.as_ref() {
            let m = &st.model;
            mode.set_selected(match m.mode() {
                log::STEP => 0,
                log::REAL => 1,
                _ => 2,
            });
            fine.set_active(m.is_fine());
            scale.set_text(&m.time_scale().to_string());
            gate.set_text(&m.gate_delay().to_string());
            hist.set_text(&m.history_limit().to_string());
        }
    }
    let row = |label: &str, w: &gtk::Entry| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        b.append(&gtk::Label::new(Some(label)));
        b.append(w);
        b
    };
    root.append(&gtk::Label::new(Some(&S.get("modeLabel"))));
    root.append(&mode);
    root.append(&fine);
    root.append(&row("Time scale (ns per step/tick):", &scale));
    root.append(&row("Gate delay (ns):", &gate));
    root.append(&gtk::Label::new(Some(&S.get("historyLabel"))));
    root.append(&row(&S.get("historyLimit"), &hist));
    let apply = gtk::Button::with_label("Apply");
    apply.set_halign(gtk::Align::Start);
    root.append(&apply);
    let (editor, log) = (editor.clone(), log.clone());
    apply.connect_clicked(move |_| {
        let t = scale.text().parse::<i64>().unwrap_or(5000).max(1);
        let d = gate.text().parse::<i64>().unwrap_or(200).max(1);
        let h = hist.text().parse::<usize>().unwrap_or(400);
        let f = fine.is_active();
        let sel = mode.selected();
        with_ctx(&editor, |ctx| {
            if let Some(st) = log.lock().unwrap().as_mut() {
                st.model.set_history_limit(h);
                match sel {
                    0 => st.model.set_step_mode(ctx, f, t, d),
                    1 => st.model.set_real_mode(ctx, t, f),
                    _ => {
                        let disc = st.model.mode().max(log::CLOCK_DUAL);
                        let disc = if disc < log::CLOCK_DUAL {
                            log::CLOCK_DUAL
                        } else {
                            disc
                        };
                        if !st.model.set_clock_mode(ctx, f, disc, t, d) {
                            st.model.set_step_mode(ctx, f, t, d);
                        }
                    }
                }
                st.writer.update(&st.model, true);
            }
        });
    });
    root
}

// ---------------------------------------------------------------------------------------------
// File

fn build_file(log: &LogShared) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_start(12);
    root.set_margin_top(12);
    let label = gtk::Label::new(Some(&format!("{} –", S.get("fileLabel"))));
    label.set_xalign(0.0);
    let select = gtk::Button::with_label(&S.get("fileSelectButton"));
    select.set_halign(gtk::Align::Start);
    let header = gtk::CheckButton::with_label(&S.get("fileHeaderCheck"));
    header.set_active(true);
    let enable = gtk::CheckButton::with_label(&S.get("fileEnabled"));
    root.append(&label);
    root.append(&select);
    root.append(&header);
    root.append(&enable);
    {
        let (log, label) = (log.clone(), label.clone());
        let enable = enable.clone();
        select.connect_clicked(move |b| {
            let Some(win) = b.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else {
                return;
            };
            let dlg = gtk::FileDialog::builder()
                .title(S.get("fileSelectButton"))
                .build();
            let (log, label, enable) = (log.clone(), label.clone(), enable.clone());
            dlg.save(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                if let Ok(f) = res {
                    if let Some(p) = f.path() {
                        label.set_text(&format!("{} {}", S.get("fileLabel"), p.display()));
                        if let Some(st) = log.lock().unwrap().as_mut() {
                            st.model.file = Some(p);
                            st.writer.update(&st.model, false);
                        }
                        let _ = enable;
                    }
                }
            });
        });
    }
    {
        let log = log.clone();
        header.connect_toggled(move |c| {
            if let Some(st) = log.lock().unwrap().as_mut() {
                st.model.file_header = c.is_active();
            }
        });
    }
    {
        let log = log.clone();
        enable.connect_toggled(move |c| {
            if let Some(st) = log.lock().unwrap().as_mut() {
                st.model.file_enabled = c.is_active();
                st.writer.update(&st.model, false);
            }
        });
    }
    root
}
