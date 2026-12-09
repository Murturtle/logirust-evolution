//! Port of `gui.generic.AttrTable`: no header (`setTableHeader(null)`), a title row
//! (e.g. "Circuit: main"), then attribute name / value rows with in-place editors:
//! dropdowns for choices, entries for numbers and text.

use crate::state::{self, Shared};
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::circuit::{AttrKind, AttrSpec};
use logisim_core::i18n::Strings;

const S: Strings = Strings::new("gui/gui");

pub struct AttrTable {
    pub widget: gtk::Box,
    title: gtk::Label,
    list: gtk::ListBox,
}

impl AttrTable {
    pub fn new(circuit_name: &str) -> AttrTable {
        let title = gtk::Label::new(None);
        title.set_xalign(0.0);
        title.add_css_class("attr-title");
        title.set_margin_start(4);
        title.set_margin_top(2);
        title.set_margin_bottom(2);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        let sw = gtk::ScrolledWindow::new();
        sw.set_child(Some(&list));
        sw.set_vexpand(true);

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&title);
        widget.append(&sw);
        let t = AttrTable {
            widget,
            title,
            list,
        };
        t.set_circuit(circuit_name);
        t
    }

    fn clear(&self) {
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
        }
    }

    /// `AttrTableCircuitModel`: title only until circuit attributes are ported.
    pub fn set_circuit(&self, name: &str) {
        self.title.set_markup(&format!(
            "<b>{}</b>",
            gtk::glib::markup_escape_text(&S.fmt("circuitAttrTitle", &[&name]))
        ));
        self.clear();
    }

    /// Shows the editable rows of a selected component (`AttrTableComponentModel`).
    pub fn set_component(&self, editor: &Shared, id: u32, title: &str, specs: &[AttrSpec]) {
        self.title
            .set_markup(&format!("<b>{}</b>", gtk::glib::markup_escape_text(title)));
        self.clear();
        for spec in specs {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.set_margin_start(4);
            row.set_margin_end(4);
            row.set_margin_top(1);
            row.set_margin_bottom(1);
            let name = gtk::Label::new(Some(&spec.label));
            name.set_xalign(0.0);
            name.set_width_chars(16);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            row.append(&name);
            row.append(&editor_for(editor, id, spec));
            self.list.append(&row);
        }
    }
}

fn editor_for(editor: &Shared, id: u32, spec: &AttrSpec) -> gtk::Widget {
    match &spec.kind {
        AttrKind::Choice(choices) => {
            let labels: Vec<&str> = choices.iter().map(|(_, d)| d.as_str()).collect();
            let dd = gtk::DropDown::from_strings(&labels);
            if let Some(i) = choices.iter().position(|(v, _)| *v == spec.value) {
                dd.set_selected(i as u32);
            }
            dd.set_hexpand(true);
            let (editor, name, values) = (
                editor.clone(),
                spec.name.clone(),
                choices.iter().map(|(v, _)| v.clone()).collect::<Vec<_>>(),
            );
            let current = spec.value.clone();
            dd.connect_selected_notify(move |d| {
                if let Some(v) = values.get(d.selected() as usize) {
                    if *v != current {
                        let _ = state::set_attr(&editor, id, &name, v);
                    }
                }
            });
            dd.upcast()
        }
        AttrKind::Int { .. } | AttrKind::Text => {
            let entry = gtk::Entry::new();
            entry.set_text(&spec.value);
            entry.set_hexpand(true);
            let commit = {
                let (editor, name, orig) = (editor.clone(), spec.name.clone(), spec.value.clone());
                move |e: &gtk::Entry| {
                    let text = e.text().to_string();
                    if text == orig {
                        return;
                    }
                    if let Err(msg) = state::set_attr(&editor, id, &name, &text) {
                        e.set_text(&orig);
                        if let Some(win) = e.root().and_then(|r| r.downcast::<gtk::Window>().ok()) {
                            gtk::AlertDialog::builder()
                                .message(S.get("attributeChangeInvalidTitle"))
                                .detail(msg)
                                .build()
                                .show(Some(&win));
                        }
                    }
                }
            };
            let c1 = commit.clone();
            entry.connect_activate(move |e| c1(e));
            let focus = gtk::EventControllerFocus::new();
            let entry2 = entry.clone();
            focus.connect_leave(move |_| commit(&entry2));
            entry.add_controller(focus);
            entry.upcast()
        }
        AttrKind::PlaTable => {
            let btn = gtk::Button::with_label(&spec.display);
            btn.set_hexpand(true);
            let (editor, name, value) = (editor.clone(), spec.name.clone(), spec.value.clone());
            btn.connect_clicked(move |b| {
                let Some(win) = b.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else {
                    return;
                };
                // Deviation: the table editor is a text editor of the program (see `std::pla`).
                let dlg = gtk::Window::builder()
                    .title(S.get("plaEditorTitle"))
                    .transient_for(&win)
                    .modal(true)
                    .default_width(420)
                    .default_height(320)
                    .build();
                let vbox = gtk::Box::new(gtk::Orientation::Vertical, 6);
                vbox.set_margin_top(8);
                vbox.set_margin_bottom(8);
                vbox.set_margin_start(8);
                vbox.set_margin_end(8);
                let tv = gtk::TextView::new();
                tv.set_monospace(true);
                tv.buffer().set_text(&value);
                let sw = gtk::ScrolledWindow::new();
                sw.set_vexpand(true);
                sw.set_child(Some(&tv));
                vbox.append(&sw);
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                row.set_halign(gtk::Align::End);
                let cancel = gtk::Button::with_label(&S.get("plaCancelButton"));
                let ok = gtk::Button::with_label(&S.get("plaOKButton"));
                row.append(&cancel);
                row.append(&ok);
                vbox.append(&row);
                dlg.set_child(Some(&vbox));
                {
                    let dlg = dlg.clone();
                    cancel.connect_clicked(move |_| dlg.close());
                }
                {
                    let (dlg, editor, name) = (dlg.clone(), editor.clone(), name.clone());
                    ok.connect_clicked(move |_| {
                        let buf = tv.buffer();
                        let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
                        // `PlaTable.parse` reports each bad row in an error dialog
                        let (_, errors) = logisim_core::std::pla::PlaTable::parse(&text);
                        if !errors.is_empty() {
                            gtk::AlertDialog::builder()
                                .message(S.get("plaTableError"))
                                .detail(errors.join("\n"))
                                .build()
                                .show(Some(&dlg));
                        }
                        let _ = state::set_attr(&editor, id, &name, text.as_str());
                        dlg.close();
                    });
                }
                dlg.present();
            });
            btn.upcast()
        }
        AttrKind::ImageSource => {
            let btn = gtk::Button::with_label(&spec.display);
            btn.set_hexpand(true);
            let (editor, name) = (editor.clone(), spec.name.clone());
            btn.connect_clicked(move |b| {
                let Some(win) = b.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else {
                    return;
                };
                let filter = gtk::FileFilter::new();
                filter.set_name(Some(&S.get("imageFileFilterDescription")));
                // ImageSourceAttribute filters case-insensitively
                for suffix in [".png", ".jpg", ".jpeg", ".gif"] {
                    filter.add_suffix(suffix.trim_start_matches('.'));
                }
                let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
                filters.append(&filter);
                let dlg = gtk::FileDialog::builder()
                    .title(S.get("imageChooseDialogTitle"))
                    .filters(&filters)
                    .build();
                let (editor, name) = (editor.clone(), name.clone());
                dlg.open(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            // `ImageSourceAttribute`: data URI, or the path if reading fails
                            let v = logisim_core::std::image::file_to_data_uri(&path)
                                .unwrap_or_else(|_| path.to_string_lossy().into_owned());
                            let _ = state::set_attr(&editor, id, &name, &v);
                        }
                    }
                });
            });
            btn.upcast()
        }
        AttrKind::Fixed => {
            let l = gtk::Label::new(Some(&spec.display));
            l.set_xalign(0.0);
            l.add_css_class("dim-label");
            l.upcast()
        }
    }
}
