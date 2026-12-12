//! Memory images and the hex editor: ports of `MemMenu` (Edit/Clear/Load/Save), the file
//! dialogs of `HexFile` (`HexFormatDialog` reduced to a format chooser) and `gui.hex.HexFrame` /
//! `hex.HexEditor` / `hex.Caret` / `hex.Measures`.

use crate::state::{self, EditorState, Item, Shared};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::circuit::Kind;
use logisim_core::std::hexfile::{self, FORMAT_DESCRIPTIONS};
use logisim_core::std::memcontents::MemContents;
use std::cell::RefCell;
use std::rc::Rc;

fn alert(parent: &impl IsA<gtk::Window>, title: &str, detail: &str) {
    gtk::AlertDialog::builder()
        .message(title)
        .detail(detail)
        .build()
        .show(Some(parent));
}

/// The RAM/ROM the menu items act on: the selected one, else the only one of the circuit.
pub fn selected_memory(ed: &Shared) -> Option<u32> {
    let s = ed.borrow();
    let mems: Vec<u32> = s
        .vc()
        .components
        .iter()
        .filter(|c| matches!(c.kind, Kind::Ram(_) | Kind::Rom(_)))
        .map(|c| c.id)
        .collect();
    let sel = mems
        .iter()
        .copied()
        .find(|id| s.selection.contains(&Item::Comp(*id)));
    sel.or_else(|| (mems.len() == 1).then(|| mems[0]))
}

/// (is ROM, address bits, data bits) of memory `id`.
fn dims(s: &EditorState, id: u32) -> Option<(bool, i32, i32)> {
    match s.vc().component(id).map(|c| &c.kind) {
        Some(Kind::Ram(a)) => Some((false, a.addr_bits.width(), a.data_bits.width())),
        Some(Kind::Rom(a)) => Some((true, a.addr_bits.width(), a.data_bits.width())),
        _ => None,
    }
}

/// The current contents (`Mem.getContents`).
pub fn read_contents(ed: &Shared, id: u32) -> Option<MemContents> {
    let mut s = ed.borrow_mut();
    match s.vc().component(id).map(|c| &c.kind) {
        Some(Kind::Rom(a)) => Some(a.contents.clone()),
        Some(Kind::Ram(_)) => {
            s.sim_propagate();
            let (circuit, sim) = s.view_parts();
            sim.ram_contents_or_new(circuit, id)
        }
        _ => None,
    }
}

/// Changes the contents of memory `id` through `f`.
pub fn edit_contents_with(ed: &Shared, id: u32, f: impl FnOnce(&mut MemContents)) {
    {
        let mut s = ed.borrow_mut();
        let is_rom = matches!(s.vc().component(id).map(|c| &c.kind), Some(Kind::Rom(_)));
        if is_rom {
            s.dirty = true;
            let name = s.vc().name.clone();
            let EditorState {
                circuit, others, ..
            } = &mut *s;
            let target = std::iter::once(circuit)
                .chain(others.iter_mut())
                .find(|c| c.name == name);
            if let Some(c) = target.and_then(|t| t.components.iter_mut().find(|c| c.id == id)) {
                if let Kind::Rom(a) = &mut c.kind {
                    f(&mut a.contents);
                }
            }
        } else {
            s.sim_propagate();
            let (circuit, sim) = s.view_parts();
            sim.edit_ram(circuit, id, f);
        }
    }
    state::notify(ed);
}

// ---- Load / Save / Clear ----

/// A modal chooser for the image format (`HexFormatDialog`). `ok` receives the chosen
/// description, or nothing when cancelled.
fn format_dialog(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    message: &str,
    preselect: Option<&str>,
    auto: bool,
    ok: impl Fn(Option<String>) + 'static,
) {
    let dlg = gtk::Window::new();
    dlg.set_title(Some(title));
    dlg.set_transient_for(Some(parent));
    dlg.set_modal(true);
    let bx = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let m = bx.upcast_ref::<gtk::Widget>();
    m.set_margin_top(12);
    m.set_margin_bottom(12);
    m.set_margin_start(12);
    m.set_margin_end(12);
    let msg = gtk::Label::new(Some(message));
    msg.set_wrap(true);
    msg.set_max_width_chars(60);
    msg.set_xalign(0.0);
    bx.append(&msg);
    let mut names: Vec<&str> = Vec::new();
    if auto {
        names.push(hexfile::AUTO_FORMAT);
    }
    names.extend(FORMAT_DESCRIPTIONS);
    let dd = gtk::DropDown::from_strings(&names);
    if let Some(p) = preselect {
        if let Some(i) = names
            .iter()
            .position(|n| p.starts_with(n) || n.starts_with(p))
        {
            dd.set_selected(i as u32);
        }
    }
    bx.append(&dd);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let okb = gtk::Button::with_label("OK");
    okb.add_css_class("suggested-action");
    row.append(&cancel);
    row.append(&okb);
    bx.append(&row);
    dlg.set_child(Some(&bx));
    let ok = Rc::new(ok);
    {
        let (dlg, ok) = (dlg.clone(), ok.clone());
        cancel.connect_clicked(move |_| {
            dlg.close();
            ok(None);
        });
    }
    {
        let (dlg, ok, dd) = (dlg.clone(), ok.clone(), dd.clone());
        okb.connect_clicked(move |_| {
            let i = dd.selected() as usize;
            dlg.close();
            ok(names.get(i).map(|s| s.to_string()));
        });
    }
    dlg.present();
}

/// `HexFile.open`: a file dialog, the decoding (asking about the format when needed), and the
/// copy into the memory.
pub fn load_image(win: &gtk::ApplicationWindow, ed: &Shared, id: u32) {
    let Some((is_rom, addr, width)) = dims(&ed.borrow(), id) else {
        return;
    };
    let dialog = gtk::FileDialog::builder().title("Load Image").build();
    let (ed, win2) = (ed.clone(), win.clone());
    dialog.open(Some(win), gio::Cancellable::NONE, move |res| {
        let Ok(f) = res else { return };
        let Some(p) = f.path() else { return };
        let raw = match std::fs::read(&p) {
            Ok(r) => r,
            Err(e) => {
                alert(
                    &win2,
                    "Load Image",
                    &format!("Could not read the file: {e}"),
                );
                return;
            }
        };
        let raw = Rc::new(raw);
        let apply = {
            let (ed, win2) = (ed.clone(), win2.clone());
            Rc::new(move |loaded: MemContents| {
                let _ = &win2;
                edit_contents_with(&ed, id, |dst| {
                    dst.copy_from(0, &loaded, 0, (loaded.last_offset() + 1) as i32);
                });
                if is_rom {
                    ed.borrow_mut().dirty = true;
                }
            })
        };
        match hexfile::decode(&raw, addr, width, None) {
            Ok(d) if d.num_warnings == 0 => apply(d.mem),
            Ok(d) => {
                // warnings: show them and let the user pick another format or accept
                let msg = format!(
                    "Decoding with format '{}' produced {} warning(s):\\n{}",
                    d.format, d.num_warnings, d.warnings
                );
                let (raw, apply, win3) = (raw.clone(), apply.clone(), win2.clone());
                let fmt = d.format.clone();
                format_dialog(&win2, "Memory image", &msg, Some(&fmt), false, move |c| {
                    let Some(desc) = c else { return };
                    match hexfile::decode(&raw, addr, width, Some(&desc)) {
                        Ok(d) => apply(d.mem),
                        Err(e) => alert(&win3, "Load Image", &e),
                    }
                });
            }
            Err(e) => {
                let (raw, apply, win3) = (raw.clone(), apply.clone(), win2.clone());
                format_dialog(&win2, "Memory image", &e, None, false, move |c| {
                    let Some(desc) = c else { return };
                    match hexfile::decode(&raw, addr, width, Some(&desc)) {
                        Ok(d) => apply(d.mem),
                        Err(e) => alert(&win3, "Load Image", &e),
                    }
                });
            }
        }
    });
}

/// `HexFile.save`: the format, then the file.
pub fn save_image(win: &gtk::ApplicationWindow, ed: &Shared, id: u32) {
    let Some(contents) = read_contents(ed, id) else {
        alert(win, "Save Image", "The memory has no contents yet.");
        return;
    };
    let contents = Rc::new(contents);
    let win2 = win.clone();
    format_dialog(
        win,
        "Save Image",
        "Choose the format of the image file:",
        Some("v2.0 raw"),
        false,
        move |c| {
            let Some(desc) = c else { return };
            let bytes = match hexfile::encode(&contents, &desc) {
                Ok(b) => b,
                Err(e) => {
                    alert(&win2, "Save Image", &e);
                    return;
                }
            };
            let dialog = gtk::FileDialog::builder().title("Save Image").build();
            let win3 = win2.clone();
            dialog.save(Some(&win2), gio::Cancellable::NONE, move |res| {
                let Ok(f) = res else { return };
                let Some(p) = f.path() else { return };
                if let Err(e) = std::fs::write(&p, &bytes) {
                    alert(
                        &win3,
                        "Save Image",
                        &format!("Could not write the file: {e}"),
                    );
                }
            });
        },
    );
}

/// `MemMenu.doClear`
pub fn clear_contents(win: &gtk::ApplicationWindow, ed: &Shared, id: u32) {
    let Some(c) = read_contents(ed, id) else {
        return;
    };
    if c.is_clear() {
        return;
    }
    let dialog = gtk::AlertDialog::builder()
        .message("Clear contents?")
        .detail("Are you sure you want to clear this memory?")
        .buttons(["Cancel", "Clear"])
        .cancel_button(0)
        .default_button(0)
        .build();
    let ed = ed.clone();
    dialog.choose(Some(win), gio::Cancellable::NONE, move |r| {
        if r == Ok(1) {
            edit_contents_with(&ed, id, |m| m.clear());
        }
    });
}

// ---- the hex editor (`HexFrame`, `HexEditor`, `Caret`, `Measures`) ----

const SELECT_COLOR: (f64, f64, f64) = (192.0 / 255.0, 192.0 / 255.0, 1.0);

struct HexView {
    ed: Shared,
    id: u32,
    mem: MemContents,
    cursor: i64,
    mark: i64,
    // measures (`Measures`)
    header_chars: i32,
    cell_chars: i32,
    char_w: f64,
    space_w: f64,
    cell_h: f64,
    cols: i64,
    base_x: f64,
    header_w: f64,
    cell_w: f64,
    visible_h: f64,
    /// Pixels scrolled down. Only the visible rows are drawn: a widget as tall as a large
    /// memory (millions of pixels) cannot be rendered.
    top: f64,
}

impl HexView {
    fn last(&self) -> i64 {
        self.mem.last_offset()
    }

    fn compute_chars(&mut self) {
        let mut log_size = 0;
        while self.last() > (1i64 << log_size) {
            log_size += 1;
        }
        self.header_chars = (log_size + 3) / 4;
        self.cell_chars = (self.mem.width() + 3) / 4;
    }

    fn measure(&mut self, cr: &gtk::cairo::Context, width: f64) {
        self.compute_chars();
        cr.select_font_face(
            "monospace",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );
        cr.set_font_size(13.0);
        let mut cw = 0.0f64;
        for i in 0..16 {
            if let Ok(e) = cr.text_extents(&format!("{i:x}")) {
                cw = cw.max(e.x_advance());
            }
        }
        self.char_w = cw.ceil();
        self.space_w = cr
            .text_extents(" ")
            .map(|e| e.x_advance().ceil())
            .unwrap_or(8.0);
        self.cell_h = cr
            .font_extents()
            .map(|e| (e.height()).ceil())
            .unwrap_or(16.0);
        self.header_w = f64::from(self.header_chars) * self.char_w + self.space_w;
        self.cell_w = f64::from(self.cell_chars) * self.char_w + self.space_w;
        let ret =
            ((width - self.header_w) / (self.cell_w + ((self.space_w + 3.0) / 4.0).floor())) as i64;
        self.cols = if ret >= 16 {
            16
        } else if ret >= 8 {
            8
        } else {
            4
        };
        let line_w = self.header_w
            + self.cols as f64 * self.cell_w
            + ((self.cols / 4) - 1) as f64 * self.space_w;
        self.base_x = self.header_w + ((width - line_w) / 2.0).max(0.0).floor();
    }

    fn to_x(&self, addr: i64) -> f64 {
        let col = addr % self.cols;
        self.base_x + (1 + col / 4) as f64 * self.space_w + col as f64 * self.cell_w
    }

    fn to_y(&self, addr: i64) -> f64 {
        (addr / self.cols) as f64 * self.cell_h - self.top
    }

    fn to_address(&self, x: f64, y: f64) -> i64 {
        let base = ((y + self.top) / self.cell_h).floor() as i64 * self.cols;
        let mut offs = ((x - self.base_x) / (self.cell_w + ((self.space_w + 2.0) / 4.0).floor()))
            .floor() as i64;
        offs = offs.clamp(0, self.cols - 1);
        (base + offs).clamp(0, self.last())
    }

    fn rows(&self) -> i64 {
        (self.last() + self.cols) / self.cols
    }

    /// `Caret.setDot`
    fn set_dot(&mut self, value: i64, keep_mark: bool) {
        let v = if value < 0 || value > self.last() {
            -1
        } else {
            value
        };
        if self.cursor != v {
            if !keep_mark {
                self.mark = v;
            }
            self.cursor = v;
        }
    }

    fn selection(&self) -> Option<(i64, i64)> {
        if self.mark >= 0 && self.cursor >= 0 {
            Some((self.mark.min(self.cursor), self.mark.max(self.cursor)))
        } else {
            None
        }
    }

    /// Writes `val` at `addr` into the view and the memory behind it.
    fn put(&mut self, addr: i64, val: i64) {
        self.mem.set(addr, val);
        let v = self.mem.get(addr);
        edit_contents_with(&self.ed, self.id, |m| m.set(addr, v));
    }

    fn fill(&mut self, start: i64, len: i64, val: i64) {
        self.mem.fill(start, len, val);
        edit_contents_with(&self.ed, self.id, |m| m.fill(start, len, val));
    }

    /// `HexEditor.delete`
    fn delete(&mut self) {
        if let Some((a, b)) = self.selection() {
            self.fill(a, b - a + 1, 0);
        }
    }

    /// `Caret.Listener.movecursor`
    fn movecursor(&mut self, key: gtk::gdk::Key, shift: bool) {
        use gtk::gdk::Key;
        let cols = self.cols;
        let last = self.last();
        let cur = self.cursor;
        let rows_vis = {
            let r = (self.visible_h / self.cell_h) as i64;
            if r > 2 {
                r - 1
            } else {
                r
            }
        };
        match key {
            Key::Up => {
                if cur >= cols {
                    self.set_dot(cur - cols, shift);
                }
            }
            Key::Left => {
                if cur >= 1 {
                    self.set_dot(cur - 1, shift);
                }
            }
            Key::Down => {
                if cur >= 0 && cur <= last - cols {
                    self.set_dot(cur + cols, shift);
                }
            }
            Key::Right => {
                if (0..last).contains(&cur) {
                    self.set_dot(cur + 1, shift);
                }
            }
            Key::Home => {
                if cur >= 0 {
                    let dist = cur % cols;
                    if dist == 0 {
                        self.set_dot(0, shift);
                    } else {
                        self.set_dot(cur - dist, shift);
                    }
                }
            }
            Key::End => {
                if cur >= 0 {
                    let mut dest = cur / cols * cols + cols - 1;
                    if dest > last || dest == cur {
                        dest = last;
                    }
                    self.set_dot(dest, shift);
                }
            }
            Key::Page_Down => {
                if cur >= 0 {
                    if cur + rows_vis * cols <= last {
                        self.set_dot(cur + rows_vis * cols, shift);
                    } else {
                        let mut n = cur;
                        while n + cols < last {
                            n += cols;
                        }
                        self.set_dot(n, shift);
                    }
                }
            }
            Key::Page_Up => {
                if cur >= rows_vis * cols {
                    self.set_dot(cur - rows_vis * cols, shift);
                } else if cur >= cols {
                    self.set_dot(cur % cols, shift);
                }
            }
            _ => {}
        }
    }

    /// `Clip.copy`: the selected words as hex text, one row of the editor per line.
    fn copy_text(&self) -> Option<String> {
        let (a, b) = self.selection()?;
        let w = self.cell_chars as usize;
        let mut out = String::new();
        for addr in a..=b {
            if addr != a {
                out.push(if addr % self.cols == 0 { '\n' } else { ' ' });
            }
            out.push_str(&format!("{:0w$x}", self.mem.get(addr) as u64));
        }
        Some(out)
    }

    /// `Clip.paste`: whitespace-separated hex words from the cursor on.
    fn paste_text(&mut self, text: &str) {
        let Ok(d) = hexfile::parse_clipboard(text, self.mem.log_length(), self.mem.width()) else {
            return;
        };
        let start = if self.cursor >= 0 { self.cursor } else { 0 };
        let n = d.num_words.min(self.last() - start + 1);
        for i in 0..n {
            let v = d.mem.get(i);
            self.put(start + i, v);
        }
    }

    fn scroll_to_cursor(&self, adj: &gtk::Adjustment) {
        if self.cursor < 0 {
            return;
        }
        let y = (self.cursor / self.cols) as f64 * self.cell_h;
        if y < adj.value() {
            adj.set_value(y);
        } else if y + self.cell_h > adj.value() + adj.page_size() {
            adj.set_value(y + self.cell_h - adj.page_size());
        }
    }
}

fn draw_view(v: &mut HexView, focus: bool, cr: &gtk::cairo::Context, w: i32, h: i32) {
    cr.set_source_rgb(1.0, 1.0, 1.0);
    let _ = cr.paint();
    v.measure(cr, f64::from(w));
    let total = v.rows() as f64 * v.cell_h;
    v.top = v.top.min(total - f64::from(h)).max(0.0);
    let first_row = ((v.top / v.cell_h).floor() as i64).max(0);
    let last_row = (((v.top + f64::from(h)) / v.cell_h).ceil() as i64).min(v.rows() - 1);
    // selection highlight (`Highlighter.paint`)
    if let Some((a, b)) = v.selection() {
        if a < b {
            cr.set_source_rgb(SELECT_COLOR.0, SELECT_COLOR.1, SELECT_COLOR.2);
            let line_start = v.base_x + v.space_w;
            let line_w = ((v.cols - 1) / 4) as f64 * v.space_w + v.cols as f64 * v.cell_w;
            // a selection can span far more than the window: keep the coordinates small
            let near = |y: f64| y.clamp(-2.0 * v.cell_h, f64::from(h) + 2.0 * v.cell_h);
            let (y0, y1) = (near(v.to_y(a)), near(v.to_y(b)));
            if (y0 - y1).abs() < 0.5 {
                cr.rectangle(v.to_x(a), y0, v.to_x(b) - v.to_x(a) + v.cell_w, v.cell_h);
            } else {
                cr.rectangle(v.to_x(a), y0, line_start + line_w - v.to_x(a), v.cell_h);
                let mid = y1 - (y0 + v.cell_h);
                if mid > 0.0 {
                    cr.rectangle(line_start, y0 + v.cell_h, line_w, mid);
                }
                cr.rectangle(line_start, y1, v.to_x(b) + v.cell_w - line_start, v.cell_h);
            }
            let _ = cr.fill();
        }
    }
    cr.set_source_rgb(0.0, 0.0, 0.0);
    let asc = cr.font_extents().map(|e| e.ascent()).unwrap_or(12.0);
    let (hc, cc) = (v.header_chars as usize, v.cell_chars as usize);
    for row in first_row..=last_row {
        let a = row * v.cols;
        let y = row as f64 * v.cell_h - v.top + asc;
        let label = format!("{a:0hc$x}");
        let label = if label.len() > hc {
            label[label.len() - hc..].to_string()
        } else {
            label
        };
        cr.select_font_face(
            "monospace",
            gtk::cairo::FontSlant::Italic,
            gtk::cairo::FontWeight::Normal,
        );
        let lw = cr
            .text_extents(&label)
            .map(|e| e.x_advance())
            .unwrap_or(0.0);
        cr.move_to(v.base_x - v.header_w + (v.header_w - lw) / 2.0, y);
        let _ = cr.show_text(&label);
        cr.select_font_face(
            "monospace",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );
        for j in 0..v.cols {
            let b = a + j;
            if b > v.last() {
                break;
            }
            let val = format!("{:0cc$x}", v.mem.get(b) as u64);
            let val = if val.len() > cc {
                val[val.len() - cc..].to_string()
            } else {
                val
            };
            let vw = cr.text_extents(&val).map(|e| e.x_advance()).unwrap_or(0.0);
            cr.move_to(v.to_x(b) + (v.cell_w - vw) / 2.0, y);
            let _ = cr.show_text(&val);
        }
    }
    // the caret (`Caret.paintForeground`)
    if v.cursor >= 0 && focus && (first_row..=last_row).contains(&(v.cursor / v.cols)) {
        cr.set_line_width(2.0);
        cr.rectangle(
            v.to_x(v.cursor) + 1.0,
            v.to_y(v.cursor) + 1.0,
            v.cell_w - 2.0,
            v.cell_h - 2.0,
        );
        let _ = cr.stroke();
    }
}

/// `MemMenu.doEdit`: the hex editor window of memory `id`.
pub fn edit_contents(win: &gtk::ApplicationWindow, ed: &Shared, id: u32) {
    let Some(mem) = read_contents(ed, id) else {
        alert(win, "Edit Contents", "The memory has no contents yet.");
        return;
    };
    let view = Rc::new(RefCell::new(HexView {
        ed: ed.clone(),
        id,
        mem,
        cursor: 0,
        mark: 0,
        header_chars: 4,
        cell_chars: 2,
        char_w: 8.0,
        space_w: 6.0,
        cell_h: 16.0,
        cols: 16,
        base_x: 0.0,
        header_w: 0.0,
        cell_w: 0.0,
        visible_h: 400.0,
        top: 0.0,
    }));
    let w = gtk::Window::new();
    w.set_title(Some("Hex Editor"));
    w.set_transient_for(Some(win));
    w.set_default_size(560, 420);
    let area = gtk::DrawingArea::new();
    area.set_focusable(true);
    area.set_hexpand(true);
    area.set_content_width(300);
    area.set_content_height(200);
    area.set_vexpand(true);
    let adj = gtk::Adjustment::new(0.0, 0.0, 200.0, 16.0, 200.0, 200.0);
    let scrollbar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&adj));
    let sw = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    sw.set_vexpand(true);
    sw.append(&area);
    sw.append(&scrollbar);
    {
        let (view, adj) = (view.clone(), adj.clone());
        area.set_draw_func(move |a, cr, w, h| {
            let mut v = view.borrow_mut();
            v.top = adj.value();
            draw_view(&mut v, a.has_focus(), cr, w, h);
            let total = v.rows() as f64 * v.cell_h;
            let (top, step, page) = (v.top, v.cell_h, f64::from(h));
            if adj.upper() != total || adj.page_size() != page {
                let adj = adj.clone();
                glib::idle_add_local_once(move || adj.configure(top, 0.0, total, step, page, page));
            }
        });
    }
    {
        let area = area.clone();
        adj.connect_value_changed(move |_| area.queue_draw());
    }
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (view, adj) = (view.clone(), adj.clone());
        wheel.connect_scroll(move |_, _, dy| {
            let row = view.borrow().cell_h;
            adj.set_value(adj.value() + dy * 3.0 * row);
            glib::Propagation::Stop
        });
    }
    area.add_controller(wheel);
    // keyboard (`Caret.Listener.keyPressed` / `keyTyped`)
    let keys = gtk::EventControllerKey::new();
    {
        let (view, area, adj) = (view.clone(), area.clone(), adj.clone());
        keys.connect_key_pressed(move |_, key, _, mods| {
            use gtk::gdk::Key;
            let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
            let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let mut v = view.borrow_mut();
            v.visible_h = f64::from(area.height());
            let handled = match key {
                Key::Up
                | Key::Down
                | Key::Left
                | Key::Right
                | Key::Home
                | Key::End
                | Key::Page_Up
                | Key::Page_Down => {
                    v.movecursor(key, shift);
                    true
                }
                Key::space => {
                    v.movecursor(if ctrl { Key::Page_Down } else { Key::Right }, shift);
                    true
                }
                Key::Return | Key::KP_Enter => {
                    v.movecursor(if ctrl { Key::Up } else { Key::Down }, shift);
                    true
                }
                Key::BackSpace => {
                    v.movecursor(Key::Left, shift);
                    true
                }
                Key::Delete => {
                    if ctrl {
                        v.movecursor(Key::Page_Up, shift);
                    } else {
                        v.delete();
                    }
                    true
                }
                Key::a if ctrl => {
                    let last = v.last();
                    v.set_dot(last, false);
                    v.set_dot(0, true);
                    true
                }
                Key::c if ctrl => {
                    if let Some(t) = v.copy_text() {
                        area.clipboard().set_text(&t);
                    }
                    true
                }
                Key::x if ctrl => {
                    if let Some(t) = v.copy_text() {
                        area.clipboard().set_text(&t);
                        v.delete();
                    }
                    true
                }
                Key::v if ctrl => {
                    let (view2, area2) = (view.clone(), area.clone());
                    area.clipboard()
                        .read_text_async(gio::Cancellable::NONE, move |r| {
                            if let Ok(Some(t)) = r {
                                view2.borrow_mut().paste_text(t.as_str());
                                area2.queue_draw();
                            }
                        });
                    true
                }
                _ => {
                    // a hex digit shifts into the word under the caret (`keyTyped`)
                    let digit = key.to_unicode().and_then(|c| c.to_digit(16));
                    match digit {
                        Some(d) if !ctrl => {
                            if v.cursor >= 0 && v.cursor <= v.last() {
                                let cur = v.mem.get(v.cursor);
                                let at = v.cursor;
                                v.put(at, 16 * cur + i64::from(d));
                            }
                            true
                        }
                        _ => false,
                    }
                }
            };
            if handled {
                v.scroll_to_cursor(&adj);
                area.queue_draw();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    area.add_controller(keys);
    // mouse (`Caret.Listener.mousePressed` / `mouseDragged`)
    let click = gtk::GestureDrag::new();
    {
        let (view, area2) = (view.clone(), area.clone());
        click.connect_drag_begin(move |g, x, y| {
            area2.grab_focus();
            let shift = g
                .current_event_state()
                .contains(gtk::gdk::ModifierType::SHIFT_MASK);
            let mut v = view.borrow_mut();
            let a = v.to_address(x, y);
            v.set_dot(a, shift);
            area2.queue_draw();
        });
    }
    {
        let (view, area2) = (view.clone(), area.clone());
        click.connect_drag_update(move |g, dx, dy| {
            if let Some((sx, sy)) = g.start_point() {
                let mut v = view.borrow_mut();
                let a = v.to_address(sx + dx, sy + dy);
                v.set_dot(a, true);
                area2.queue_draw();
            }
        });
    }
    area.add_controller(click);

    // buttons: Open…, Save…, Address:, Go, Close Window
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_top(6);
    bar.set_margin_bottom(6);
    bar.set_margin_start(6);
    bar.set_margin_end(6);
    let open = gtk::Button::with_label("Open…");
    let save = gtk::Button::with_label("Save…");
    let addr_label = gtk::Label::new(Some("Address:"));
    let addr_entry = gtk::Entry::new();
    addr_entry.set_width_chars(12);
    let go = gtk::Button::with_label("Go");
    let close = gtk::Button::with_label("Close Window");
    for b in [
        open.upcast_ref::<gtk::Widget>(),
        save.upcast_ref(),
        addr_label.upcast_ref(),
        addr_entry.upcast_ref(),
        go.upcast_ref(),
        close.upcast_ref(),
    ] {
        bar.append(b);
    }
    {
        let (win, ed, view, area) = (win.clone(), ed.clone(), view.clone(), area.clone());
        open.connect_clicked(move |_| {
            load_image(&win, &ed, id);
            // the editor re-reads the memory when the dialog work is done
            let (ed, view, area) = (ed.clone(), view.clone(), area.clone());
            glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                if let Some(m) = read_contents(&ed, id) {
                    view.borrow_mut().mem = m;
                    area.queue_draw();
                }
            });
        });
    }
    {
        let (win, ed) = (win.clone(), ed.clone());
        save.connect_clicked(move |_| save_image(&win, &ed, id));
    }
    let do_go = {
        let (view, area, entry, w, adj) = (
            view.clone(),
            area.clone(),
            addr_entry.clone(),
            w.clone(),
            adj.clone(),
        );
        Rc::new(move || {
            // `HexFrame.parseAddress`
            let t = entry.text().trim().to_string();
            let t = t
                .strip_prefix("0x")
                .or_else(|| t.strip_prefix("0X"))
                .unwrap_or(&t)
                .to_string();
            let last = view.borrow().last();
            match i64::from_str_radix(&t, 16) {
                Ok(a) if (0..=last).contains(&a) => {
                    let mut v = view.borrow_mut();
                    v.set_dot(a, false);
                    v.scroll_to_cursor(&adj);
                    area.grab_focus();
                    area.queue_draw();
                }
                _ => alert(
                    &w,
                    "Invalid address",
                    &format!("Enter an address between 0 and {last:x} (hexadecimal)."),
                ),
            }
        })
    };
    {
        let g = do_go.clone();
        go.connect_clicked(move |_| g());
    }
    {
        let g = do_go.clone();
        addr_entry.connect_activate(move |_| g());
    }
    {
        let w = w.clone();
        close.connect_clicked(move |_| w.close());
    }
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&sw);
    root.append(&bar);
    w.set_child(Some(&root));
    // keep the editor in step with the simulation (a RAM changes while the circuit runs)
    {
        let (view, area, ed) = (view.clone(), area.clone(), ed.clone());
        let w2 = w.clone();
        let shown_in = {
            let s = ed.borrow();
            (s.circuit.name.clone(), s.view.clone())
        };
        glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
            if !w2.is_visible() {
                return glib::ControlFlow::Break;
            }
            if let Ok(s) = ed.try_borrow() {
                if (&s.circuit.name, &s.view) != (&shown_in.0, &shown_in.1) {
                    // its memory is no longer on screen; edits would go nowhere
                    w2.close();
                    return glib::ControlFlow::Break;
                }
                if let Some(Kind::Ram(_)) = s.vc().component(id).map(|c| &c.kind) {
                    if let Some(m) = s.vsim().ram_contents(id) {
                        let mut v = view.borrow_mut();
                        let first = (v.top / v.cell_h) as i64 * v.cols;
                        let shown = ((v.visible_h / v.cell_h) as i64 + 4) * v.cols * 2;
                        if v.mem.last_offset() != m.last_offset()
                            || !same(&v.mem, m, first, first + shown)
                        {
                            v.mem = m.clone();
                            area.queue_draw();
                        }
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }
    w.present();
    area.grab_focus();
}

fn same(a: &MemContents, b: &MemContents, from: i64, to: i64) -> bool {
    let n = a.last_offset().min(b.last_offset()).min(to);
    (from..=n).all(|i| a.get(i) == b.get(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The end of a 24-bit memory (about 16 million pixels down) still draws its bytes.
    #[test]
    fn large_memory_shows_its_bytes() {
        let mut mem = MemContents::create(24, 8);
        let last = mem.last_offset();
        for i in 0..64 {
            mem.set(last - i, 0xa5);
        }
        let mut v = HexView {
            ed: state::EditorState::new(),
            id: 0,
            mem,
            cursor: last,
            mark: last - 20,
            header_chars: 4,
            cell_chars: 2,
            char_w: 8.0,
            space_w: 6.0,
            cell_h: 16.0,
            cols: 16,
            base_x: 0.0,
            header_w: 0.0,
            cell_w: 0.0,
            visible_h: 400.0,
            top: 1.0e9,
        };
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 560, 400).unwrap();
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        draw_view(&mut v, true, &cr, 560, 400);
        assert!(v.top > 1.0e6, "scrolled to the end");
        let y = v.to_y(last);
        assert!((0.0..400.0).contains(&y), "last row is visible: {y}");
        assert_eq!(v.to_address(v.to_x(last) + 2.0, y + 2.0), last);
        let mut png = std::fs::File::create("/tmp/claude-1000/hex_end.png").unwrap();
        surface.write_to_png(&mut png).unwrap();
    }
}

// ---- Poke tool on RAM/ROM (`std.memory.MemPoker`) ----

/// `MemPoker`: `data` is `None` for the `AddrPoker` (click outside the cells: scrolls), or
/// `(initValue, curValue)` for a `DataPoker` on the cell under the cursor.
#[derive(Clone, Copy, Debug)]
pub struct MemPoker {
    pub id: u32,
    pub data: Option<(i64, i64)>,
}

/// The keys `MemPoker` handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemKey {
    /// `keyTyped`, with Ctrl held
    Char(char, bool),
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
}

fn log_len(s: &EditorState, id: u32) -> Option<i32> {
    match s.circuit.component(id).map(|c| &c.kind) {
        Some(Kind::Rom(a)) => Some(a.contents.log_length()),
        Some(Kind::Ram(_)) => s.sim.ram_contents(id).map(|m| m.log_length()),
        _ => None,
    }
}

/// `MemPoker.init`: a click of the Poke tool on a RAM/ROM at `at`.
pub fn poke_init(s: &mut EditorState, id: u32, at: logisim_core::data::Location) {
    s.sim_propagate();
    let Some(bds) = s.vc().component(id).map(|c| c.bounds()) else {
        return;
    };
    let Some(len) = log_len(s, id) else {
        return;
    };
    let Some(st) = s.view_parts().1.mem_state_mut(id) else {
        return;
    };
    let addr = st.address_at(at.x() - bds.x(), at.y() - bds.y(), len);
    if addr < 0 {
        s.mem_poker = Some(MemPoker { id, data: None }); // AddrPoker
    } else {
        st.set_cursor(addr, len);
        let init = contents_get(s, id, addr);
        s.mem_poker = Some(MemPoker {
            id,
            data: Some((init, init)),
        });
    }
}

fn contents_get(s: &EditorState, id: u32, addr: i64) -> i64 {
    match s.vc().component(id).map(|c| &c.kind) {
        Some(Kind::Rom(a)) => a.contents.get(addr),
        _ => s.vsim().ram_contents(id).map_or(0, |m| m.get(addr)),
    }
}

/// `DataPoker.stopEditing`: the poked memory forgets its cursor.
pub fn poke_stop(s: &mut EditorState) {
    if let Some(p) = s.mem_poker.take() {
        if let Some(st) = s.view_parts().1.mem_state_mut(p.id) {
            st.set_cursor(-1, 64);
        }
    }
}

/// The red box `MemPoker.paint` draws (absolute coordinates).
pub fn poker_box(s: &EditorState) -> Option<logisim_core::data::Bounds> {
    let p = s.mem_poker?;
    let bds = s.vc().component(p.id)?.bounds();
    let st = s.vsim().mem_state(p.id)?;
    let b = match p.data {
        None => st.addr_bounds(bds),
        Some(_) => st.data_bounds(st.cursor(), bds, log_len(s, p.id)?),
    };
    (b != logisim_core::data::Bounds::EMPTY_BOUNDS).then_some(b)
}

/// `MemPoker.keyTyped` / `keyPressed`. Returns true when the key was used.
pub fn poke_key(ed: &Shared, key: MemKey) -> bool {
    let (p, lines, items, scroll, len, cursor) = {
        let mut s = ed.borrow_mut();
        let Some(p) = s.mem_poker else {
            return false;
        };
        s.sim_propagate();
        let Some(len) = log_len(&s, p.id) else {
            return false;
        };
        let Some(st) = s.vsim().mem_state(p.id) else {
            return false;
        };
        (
            p,
            st.nr_lines(),
            st.nr_line_items(),
            st.scroll(),
            len,
            st.cursor(),
        )
    };
    let page = i64::from(lines - 1) * i64::from(items);
    let line = i64::from(items);
    let last_address = (1i64 << len) - 1;
    let set_scroll = |to: i64| {
        let mut s = ed.borrow_mut();
        if let Some(st) = s.view_parts().1.mem_state_mut(p.id) {
            st.set_scroll(to);
        }
    };
    match p.data {
        None => {
            // AddrPoker
            let step = match key {
                MemKey::Char(c, ctrl) => match c {
                    c if c.is_ascii_hexdigit() => {
                        let v = i64::from(c.to_digit(16).unwrap());
                        Some(Err((scroll * 16 + v) & last_address))
                    }
                    ' ' => Some(Ok(page)),
                    '\n' | '\r' => Some(Ok(if ctrl { -line } else { line })),
                    '\u{8}' => Some(Ok(-page)),
                    '\u{7f}' if ctrl => Some(Ok(-page)),
                    'R' | 'r' => {
                        edit_contents_with(ed, p.id, |m| m.clear());
                        None
                    }
                    _ => None,
                },
                MemKey::Up | MemKey::Left => Some(Ok(-line)),
                MemKey::Down | MemKey::Right => Some(Ok(line)),
                MemKey::PageUp => Some(Ok(-page)),
                MemKey::PageDown => Some(Ok(page)),
            };
            match step {
                Some(Err(abs)) => set_scroll(abs),
                Some(Ok(delta)) => set_scroll(scroll + delta),
                None => {}
            }
        }
        Some((_, cur_value)) => {
            // DataPoker
            let move_to = |to: i64| {
                let mut s = ed.borrow_mut();
                if ((to as u64) >> (len as u32 & 63)) != 0 {
                    return;
                }
                if let Some(st) = s.view_parts().1.mem_state_mut(p.id) {
                    st.set_cursor(to, len);
                    st.show_address(to);
                }
                let init = contents_get(&s, p.id, to);
                s.mem_poker = Some(MemPoker {
                    id: p.id,
                    data: Some((init, init)),
                });
            };
            match key {
                MemKey::Char(c, ctrl) => {
                    if let Some(v) = c.to_digit(16) {
                        let new = cur_value.wrapping_mul(16).wrapping_add(i64::from(v));
                        edit_contents_with(ed, p.id, |m| m.set(cursor, new));
                        ed.borrow_mut().mem_poker = Some(MemPoker {
                            id: p.id,
                            data: Some((p.data.unwrap().0, new)),
                        });
                    } else {
                        match c {
                            ' ' => move_to(cursor + if ctrl { page } else { 1 }),
                            '\n' | '\r' => move_to(cursor + if ctrl { -line } else { line }),
                            '\u{8}' => move_to(cursor - 1),
                            'R' | 'r' => edit_contents_with(ed, p.id, |m| m.clear()),
                            '\u{7f}' => {
                                if ctrl {
                                    move_to(cursor - page);
                                } else {
                                    edit_contents_with(ed, p.id, |m| m.set(cursor, 0));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                MemKey::Up => move_to(cursor - line),
                MemKey::Down => move_to(cursor + line),
                MemKey::Left => move_to(cursor - 1),
                MemKey::Right => move_to(cursor + 1),
                MemKey::PageUp => move_to(cursor - page),
                MemKey::PageDown => move_to(cursor + page),
            }
        }
    }
    state::notify(ed);
    // `keyPressed` always consumes; `keyTyped` characters outside the handled set fall through
    !matches!(key, MemKey::Char(c, _) if !(c.is_ascii_hexdigit() || " \n\r\u{8}\u{7f}Rr".contains(c)))
}
