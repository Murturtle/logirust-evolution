//! Port of `LayoutToolbarModel` + the `Toolbar` widget (default toolbar from `default.templ`).

use crate::state::{self, Shared, Tool};
use gtk::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;

pub enum Item {
    Tool {
        name: &'static str,
        tip: &'static str,
        output_pin: bool,
    },
    Sep,
}

/// Default toolbar (`<toolbar>` in default.templ). Entries for libraries not yet ported
/// (Image, Text tool, D flip-flop, Register) are shown disabled.
pub fn default_items() -> Vec<Item> {
    use Item::*;
    let t = |name, tip| Tool {
        name,
        tip,
        output_pin: false,
    };
    vec![
        t("Poke Tool", "Poke Tool"),
        t("Edit Tool", "Edit Tool"),
        t("Wiring Tool", "Wiring Tool"),
        t("Text Tool", "Text Tool"),
        t("Image", "Image"),
        Sep,
        t("Pin", "Input Pin"),
        Tool {
            name: "Pin",
            tip: "Output Pin",
            output_pin: true,
        },
        Sep,
        t("NOT Gate", "NOT Gate"),
        t("AND Gate", "AND Gate"),
        t("OR Gate", "OR Gate"),
        t("XOR Gate", "XOR Gate"),
        t("NAND Gate", "NAND Gate"),
        t("NOR Gate", "NOR Gate"),
        Sep,
        t("D Flip-Flop", "D Flip-Flop"),
        t("Register", "Register"),
    ]
}

fn short_label(name: &str) -> String {
    match name {
        "Poke Tool" => "Poke".into(),
        "Edit Tool" => "Edit".into(),
        "Wiring Tool" => "Wire".into(),
        "Text Tool" => "Text".into(),
        other => other
            .split_whitespace()
            .next()
            .unwrap_or(other)
            .chars()
            .take(4)
            .collect(),
    }
}

fn resolve(name: &str, output_pin: bool) -> Option<Tool> {
    let t = state::tool_for(name)?;
    if let (true, Tool::Add(mut spec)) = (output_pin, t.clone()) {
        if let logisim_core::circuit::Kind::Pin(_) = spec.kind {
            // default.templ: output pin has `facing = west`.
            let mut a = logisim_core::circuit::PinAttributes::new(true);
            a.facing = logisim_core::data::Direction::West;
            spec.kind = logisim_core::circuit::Kind::Pin(a);
        }
        return Some(Tool::Add(spec));
    }
    Some(t)
}

pub fn build_toolbar(editor: &Shared) -> gtk::Box {
    crate::icons::install_toolbar_css();
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("toolbar");
    bar.set_margin_start(4);
    bar.set_margin_top(2);
    bar.set_margin_bottom(2);
    let mut group = None::<gtk::ToggleButton>;
    let mut buttons: Vec<(gtk::ToggleButton, Option<Tool>)> = Vec::new();
    for item in default_items() {
        match item {
            Item::Sep => {
                let s = gtk::Separator::new(gtk::Orientation::Vertical);
                s.set_margin_start(4);
                s.set_margin_end(4);
                bar.append(&s);
            }
            Item::Tool {
                name,
                tip,
                output_pin,
            } => {
                // Icons come from each component's `paintIcon`; text stands in until ported.
                let b = match crate::icons::big_image(name, output_pin) {
                    Some(img) => {
                        let b = gtk::ToggleButton::new();
                        b.set_child(Some(&img));
                        b
                    }
                    None => gtk::ToggleButton::with_label(&short_label(name)),
                };
                b.add_css_class("tbtn");
                b.set_tooltip_text(Some(tip));
                match &group {
                    None => group = Some(b.clone()),
                    Some(f) => b.set_group(Some(f)),
                }
                let tool = resolve(name, output_pin);
                b.set_sensitive(tool.is_some());
                if let Some(t) = tool.clone() {
                    let editor = editor.clone();
                    b.connect_toggled(move |b| {
                        if b.is_active() && !editor.borrow().tool.is_same(&t) {
                            state::set_tool(&editor, t.clone());
                        }
                    });
                }
                bar.append(&b);
                buttons.push((b, tool));
            }
        }
    }
    // Keep the toolbar in sync when the tool changes elsewhere (e.g. AddTool -> Edit).
    let buttons = Rc::new(buttons);
    {
        let editor2 = editor.clone();
        editor.borrow_mut().connect_changed(move || {
            let cur = editor2.borrow().tool.clone();
            for (b, t) in buttons.iter() {
                if let Some(t) = t {
                    if t.is_same(&cur) && !b.is_active() {
                        b.set_active(true);
                    }
                }
            }
        });
    }
    if let Some(f) = bar
        .first_child()
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
    {
        let _ = f;
    }
    bar
}
