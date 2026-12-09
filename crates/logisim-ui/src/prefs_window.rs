//! Port of `gui.prefs.PreferencesFrame` and its option panels (labels from `gui.properties`).
//!
//! Every option of the Java dialog is listed. Options the port does not honour yet are shown
//! disabled (grayed, like the unported menu items); options that really take effect keep the
//! normal look; options that are not ready are disabled and use an orange font (`.pref-todo`).

use crate::prefs;
use crate::state::{self, Shared};
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::i18n::Strings;

const S: Strings = Strings::new("gui/gui");

/// How an option is edited.
enum Kind {
    Check {
        default: bool,
    },
    /// (stored value, label key in gui.properties)
    Combo {
        opts: &'static [(&'static str, &'static str)],
        default: &'static str,
    },
    /// `SymbolChooser`: one of the characters
    Symbol {
        choices: &'static str,
        default: char,
    },
    Color {
        default: u32,
    },
    Button,
}

struct Opt {
    key: &'static str,
    label: &'static str,
    kind: Kind,
    /// true when the port honours the option
    live: bool,
}

use Kind::*;

const fn o(key: &'static str, label: &'static str, kind: Kind, live: bool) -> Opt {
    Opt {
        key,
        label,
        kind,
        live,
    }
}

fn tabs() -> Vec<(&'static str, Vec<Opt>)> {
    vec![
        (
            "templateTitle",
            vec![
                o(
                    "templatePlain",
                    "templatePlainOption",
                    Check { default: true },
                    false,
                ),
                o(
                    "templateEmpty",
                    "templateEmptyOption",
                    Check { default: false },
                    false,
                ),
                o(
                    "templateCustom",
                    "templateCustomOption",
                    Check { default: false },
                    false,
                ),
                o("templateSelect", "templateSelectButton", Button, false),
                o(
                    "removeLibsOnSave",
                    "templateRemoveLibsOnSave",
                    Check { default: false },
                    false,
                ),
            ],
        ),
        (
            "intlTitle",
            vec![
                o(
                    "gateShape",
                    "intlGateShape",
                    Combo {
                        opts: &[
                            ("Shaped", "shapeShaped"),
                            ("Rectangular", "shapeRectangular"),
                        ],
                        default: "Shaped",
                    },
                    false,
                ),
                o(
                    "locale",
                    "intlLocale",
                    Combo {
                        opts: &[("en", "English")],
                        default: "en",
                    },
                    false,
                ),
            ],
        ),
        (
            "windowTitle",
            vec![
                o(
                    "uiAntialiasing",
                    "layoutAntiAliasing",
                    Check { default: true },
                    false,
                ),
                o(
                    "useHeaderBar",
                    "windowUseHeaderBar",
                    Check { default: true },
                    false,
                ),
                o(
                    "showTickRate",
                    "windowTickRate",
                    Check { default: false },
                    true,
                ),
                o(
                    "searchDoubleShift",
                    "windowSearchDoubleShift",
                    Check { default: true },
                    false,
                ),
                o(
                    "recenterOnDoubleMiddle",
                    "windowRecenterOnDoubleMiddleMouse",
                    Check { default: true },
                    false,
                ),
                o(
                    "canvasPlacement",
                    "windowCanvasLocation",
                    Combo {
                        opts: &[("east", "East"), ("west", "West")],
                        default: "east",
                    },
                    false,
                ),
                o(
                    "toolbarPlacement",
                    "windowToolbarLocation",
                    Combo {
                        opts: &[
                            ("north", "North"),
                            ("south", "South"),
                            ("east", "East"),
                            ("west", "West"),
                            ("hidden", "windowToolbarHidden"),
                        ],
                        default: "north",
                    },
                    false,
                ),
                o(
                    "circuitOpenZoom",
                    "windowCircuitOpenZoom",
                    Combo {
                        opts: &[
                            ("fit", "windowCircuitOpenZoomFit"),
                            ("last", "windowCircuitOpenZoomLastUsed"),
                        ],
                        default: "fit",
                    },
                    false,
                ),
                o(
                    "canvasBgColor",
                    "windowCanvasBgColor",
                    Color { default: 0xFFFFFF },
                    true,
                ),
                o(
                    "gridBgColor",
                    "windowGridBgColor",
                    Color { default: 0xFFFFFF },
                    false,
                ),
                o(
                    "gridDotColor",
                    "windowGridDotColor",
                    Color { default: 0x777777 },
                    false,
                ),
                o(
                    "gridZoomedDotColor",
                    "windowGridZoomedDotColor",
                    Color { default: 0xCCCCCC },
                    false,
                ),
                o(
                    "componentColor",
                    "windowComponentColor",
                    Color { default: 0x000000 },
                    false,
                ),
                o(
                    "componentIconColor",
                    "windowComponentIconColor",
                    Color { default: 0x000000 },
                    false,
                ),
                o("gridColorsReset", "windowGridColorsReset", Button, true),
                o("windowReset", "windowToolbarReset", Button, false),
            ],
        ),
        (
            "layoutTitle",
            vec![
                o(
                    "antiAliasing",
                    "layoutAntiAliasing",
                    Check { default: true },
                    false,
                ),
                o(
                    "attributeHalo",
                    "layoutAttributeHalo",
                    Check { default: true },
                    false,
                ),
                o(
                    "componentTips",
                    "layoutShowTips",
                    Check { default: true },
                    false,
                ),
                o(
                    "moveKeepConnect",
                    "layoutMoveKeepConnect",
                    Check { default: true },
                    false,
                ),
                o(
                    "addShowGhosts",
                    "layoutAddShowGhosts",
                    Check { default: true },
                    true,
                ),
                o(
                    "namedBoxesFixedSize",
                    "layoutNamedCircuitBoxesFixedSize",
                    Check { default: true },
                    false,
                ),
                o(
                    "newInputOutputShapes",
                    "layoutUseNewInputOutputSymbols",
                    Check { default: false },
                    false,
                ),
                o(
                    "defaultAppearance",
                    "layoutDefaultAppearance",
                    Combo {
                        opts: &[
                            ("classic", "Classic"),
                            ("evolution", "Evolution"),
                            ("fpga", "FPGA"),
                        ],
                        default: "classic",
                    },
                    false,
                ),
                o(
                    "afterAdd",
                    "layoutAddAfter",
                    Combo {
                        opts: &[
                            ("unchanged", "layoutAddAfterUnchanged"),
                            ("edit", "layoutAddAfterEdit"),
                        ],
                        default: "edit",
                    },
                    true,
                ),
                o(
                    "pokeWireRadix1",
                    "layoutRadix1",
                    Combo {
                        opts: &[("2", "2"), ("8", "8"), ("10", "10"), ("16", "16")],
                        default: "2",
                    },
                    false,
                ),
                o(
                    "pokeWireRadix2",
                    "layoutRadix2",
                    Combo {
                        opts: &[("2", "2"), ("8", "8"), ("10", "10"), ("16", "16")],
                        default: "16",
                    },
                    false,
                ),
                o(
                    "pinAppearance",
                    "layoutPinAppearance",
                    Combo {
                        opts: &[
                            ("small", "layoutPinAppearanceDotSmall"),
                            ("medium", "layoutPinAppearanceDotMedium"),
                            ("big", "layoutPinAppearanceDotBig"),
                            ("bigger", "layoutPinAppearanceDotBigger"),
                        ],
                        default: "small",
                    },
                    false,
                ),
            ],
        ),
        (
            "simTitle",
            vec![
                o(
                    "trueColor",
                    "simTrueColTitle",
                    Color { default: 0x00D200 },
                    false,
                ),
                o(
                    "trueChar",
                    "simTrueCharTitle",
                    Symbol {
                        choices: "1T",
                        default: '1',
                    },
                    true,
                ),
                o(
                    "falseColor",
                    "simFalseColTitle",
                    Color { default: 0x006400 },
                    false,
                ),
                o(
                    "falseChar",
                    "simFalseCharTitle",
                    Symbol {
                        choices: "0F",
                        default: '0',
                    },
                    true,
                ),
                o(
                    "unknownColor",
                    "simUnknownColTitle",
                    Color { default: 0x2828FF },
                    false,
                ),
                o(
                    "unknownChar",
                    "simUnknownCharTitle",
                    Symbol {
                        choices: "U?Z",
                        default: 'U',
                    },
                    true,
                ),
                o(
                    "errorColor",
                    "simErrorColTitle",
                    Color { default: 0xC00000 },
                    false,
                ),
                o(
                    "errorChar",
                    "simErrorCharTitle",
                    Symbol {
                        choices: "E!X",
                        default: 'E',
                    },
                    true,
                ),
                o(
                    "nilColor",
                    "simNilColTitle",
                    Color { default: 0x808080 },
                    false,
                ),
                o(
                    "dontCareChar",
                    "simDontCareCharTitle",
                    Symbol {
                        choices: "-X",
                        default: '-',
                    },
                    true,
                ),
                o(
                    "busColor",
                    "simBusColTitle",
                    Color { default: 0x000000 },
                    false,
                ),
                o(
                    "strokeColor",
                    "simStrokeColTitle",
                    Color { default: 0xFF00FF },
                    false,
                ),
                o(
                    "widthErrorColor",
                    "simWidthErrorTitle",
                    Color { default: 0xFF7B00 },
                    false,
                ),
                o(
                    "widthErrorCaptionColor",
                    "simWidthErrorCaptionTitle",
                    Color { default: 0x550000 },
                    false,
                ),
                o(
                    "widthErrorHighlightColor",
                    "simWidthErrorHighlightTitle",
                    Color { default: 0xFFFF00 },
                    false,
                ),
                o(
                    "widthErrorBackgroundColor",
                    "simWidthErrorBackgroundTitle",
                    Color { default: 0xFFE6D2 },
                    false,
                ),
                o(
                    "clockFrequencyColor",
                    "simClockFrequencyTitle",
                    Color { default: 0xFF00B4 },
                    false,
                ),
                o("simDefaultColors", "simDefaultColors", Button, false),
                o("simColorBlindColors", "simColorBlindColors", Button, false),
            ],
        ),
        (
            "experimentTitle",
            vec![
                o(
                    "graphicsAcceleration",
                    "accelLabel",
                    Combo {
                        opts: &[
                            ("default", "accelDefault"),
                            ("none", "accelNone"),
                            ("opengl", "accelOpenGL"),
                        ],
                        default: "default",
                    },
                    false,
                ),
                o(
                    "simQueue",
                    "simQueueLabel",
                    Combo {
                        opts: &[
                            ("default", "simQueueDefault"),
                            ("priority", "simQueuePriority"),
                            ("splay", "simQueueSplay"),
                            ("linked", "simQueueLinked"),
                        ],
                        default: "default",
                    },
                    false,
                ),
            ],
        ),
        (
            "hotkeyOptTitle",
            vec![o("hotkeysReset", "hotkeyOptResetBtn", Button, false)],
        ),
        (
            "autosaveTitle",
            vec![
                o(
                    "autosaveEnabled",
                    "autosaveEnabled",
                    Check { default: false },
                    false,
                ),
                o(
                    "autosaveInterval",
                    "autosaveInterval",
                    Combo {
                        opts: &[("60", "60"), ("300", "300"), ("600", "600")],
                        default: "300",
                    },
                    false,
                ),
            ],
        ),
    ]
}

/// A `gui.properties` key; texts that are not keys (such as "English") are shown as they are.
fn label_text(key: &str) -> String {
    S.get(key)
}

/// The open Preferences window, if any (dev screenshots).
pub fn current() -> Option<gtk::Window> {
    WINDOW.with(|w| w.borrow().clone())
}

fn install_css() {
    thread_local! {
        static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_data(".pref-todo, .pref-todo label { color: #e8820c; opacity: 1; }");
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn rgb_to_rgba(rgb: u32) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::new(
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
        1.0,
    )
}

fn rgba_to_hex(c: &gtk::gdk::RGBA) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c.red() * 255.0).round() as u32,
        (c.green() * 255.0).round() as u32,
        (c.blue() * 255.0).round() as u32
    )
}

fn build_tab(opts: Vec<Opt>, editor: &Shared) -> gtk::ScrolledWindow {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(12);
    grid.set_margin_top(12);
    grid.set_margin_bottom(12);
    grid.set_margin_start(12);
    grid.set_margin_end(12);
    for (row, opt) in opts.into_iter().enumerate() {
        let row = row as i32;
        let text = label_text(opt.label);
        let live = opt.live;
        let key = opt.key;
        let tint = |w: &gtk::Widget| {
            if !live {
                w.add_css_class("pref-todo");
            }
        };
        match opt.kind {
            Kind::Check { default } => {
                let c = gtk::CheckButton::with_label(&text);
                c.set_active(prefs::get_bool(key, default));
                tint(c.upcast_ref());
                c.set_sensitive(live);
                if live {
                    let editor = editor.clone();
                    c.connect_toggled(move |c| {
                        prefs::set(key, if c.is_active() { "true" } else { "false" });
                        state::notify(&editor);
                    });
                }
                grid.attach(&c, 0, row, 2, 1);
            }
            Kind::Button => {
                let b = gtk::Button::with_label(&text);
                b.set_halign(gtk::Align::Start);
                b.set_sensitive(false);
                grid.attach(&b, 0, row, 2, 1);
            }
            Kind::Combo { opts, default } => {
                let l = gtk::Label::new(Some(&text));
                l.set_halign(gtk::Align::Start);
                tint(l.upcast_ref());
                let combo = gtk::ComboBoxText::new();
                for (val, lab) in opts {
                    combo.append(Some(val), &label_text(lab));
                }
                combo.set_active_id(Some(&prefs::get_or(key, default)));
                tint(combo.upcast_ref());
                l.set_sensitive(live);
                combo.set_sensitive(live);
                if live {
                    let editor = editor.clone();
                    combo.connect_changed(move |c| {
                        if let Some(id) = c.active_id() {
                            prefs::set(key, &id);
                            state::notify(&editor);
                        }
                    });
                }
                grid.attach(&l, 0, row, 1, 1);
                grid.attach(&combo, 1, row, 1, 1);
            }
            Kind::Symbol { choices, default } => {
                let l = gtk::Label::new(Some(&text));
                l.set_halign(gtk::Align::Start);
                tint(l.upcast_ref());
                let combo = gtk::ComboBoxText::new();
                for ch in choices.chars() {
                    combo.append(Some(&ch.to_string()), &ch.to_string());
                }
                let cur = prefs::get(key)
                    .and_then(|v| v.chars().next())
                    .unwrap_or(default);
                combo.set_active_id(Some(&cur.to_string()));
                tint(combo.upcast_ref());
                l.set_sensitive(live);
                combo.set_sensitive(live);
                if live {
                    let editor = editor.clone();
                    combo.connect_changed(move |c| {
                        if let Some(id) = c.active_id() {
                            prefs::set(key, &id);
                            prefs::apply_value_chars();
                            state::notify(&editor);
                        }
                    });
                }
                grid.attach(&l, 0, row, 1, 1);
                grid.attach(&combo, 1, row, 1, 1);
            }
            Kind::Color { default } => {
                let l = gtk::Label::new(Some(&text));
                l.set_halign(gtk::Align::Start);
                tint(l.upcast_ref());
                let b = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
                let cur = prefs::get(key)
                    .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
                    .unwrap_or(default);
                b.set_rgba(&rgb_to_rgba(cur));
                l.set_sensitive(live);
                b.set_sensitive(live);
                if live {
                    let editor = editor.clone();
                    b.connect_rgba_notify(move |b| {
                        prefs::set(key, &rgba_to_hex(&b.rgba()));
                        state::notify(&editor);
                    });
                }
                grid.attach(&l, 0, row, 1, 1);
                grid.attach(&b, 1, row, 1, 1);
            }
        }
    }
    let sw = gtk::ScrolledWindow::new();
    sw.set_child(Some(&grid));
    sw
}

thread_local! {
    static WINDOW: std::cell::RefCell<Option<gtk::Window>> = const { std::cell::RefCell::new(None) };
}

/// `PreferencesFrame.showPreferences`
pub fn show(parent: &gtk::ApplicationWindow, editor: &Shared) {
    install_css();
    if let Some(w) = WINDOW.with(|w| w.borrow().clone()) {
        w.present();
        return;
    }
    let win = gtk::Window::new();
    win.set_title(Some(&S.get("preferencesFrameTitle")));
    win.set_transient_for(Some(parent));
    win.set_default_size(560, 520);
    let nb = gtk::Notebook::new();
    nb.set_scrollable(true);
    for (title, opts) in tabs() {
        nb.append_page(
            &build_tab(opts, editor),
            Some(&gtk::Label::new(Some(&S.get(title)))),
        );
    }
    // `intlOptions` is the tab selected first in Java
    // dev aid: LOGISIM_PREFS_TAB selects another tab for screenshots
    let tab = std::env::var("LOGISIM_PREFS_TAB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    nb.set_current_page(Some(tab));
    let hint = gtk::Label::new(Some("Orange options are not implemented yet (disabled)."));
    hint.set_wrap(true);
    hint.set_margin_top(6);
    hint.set_margin_bottom(6);
    let bx = gtk::Box::new(gtk::Orientation::Vertical, 0);
    nb.set_vexpand(true);
    bx.append(&nb);
    bx.append(&hint);
    win.set_child(Some(&bx));
    win.connect_close_request(|_| {
        WINDOW.with(|w| *w.borrow_mut() = None);
        gtk::glib::Propagation::Proceed
    });
    WINDOW.with(|w| *w.borrow_mut() = Some(win.clone()));
    win.present();
}
