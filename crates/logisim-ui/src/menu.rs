//! Port of `gui.menu.*`: menu bar structure, labels (from gui.properties) and accelerators.

use gtk::gio;
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::i18n::Strings;

const S: Strings = Strings::new("gui/gui");

enum E {
    /// (label key, action name, accelerator)
    Item(&'static str, &'static str, Option<&'static str>),
    /// Port extension: a menu line with fixed English text (label, action).
    Extra(&'static str, &'static str),
    Sep,
    /// (label key, entries)
    Sub(&'static str, Vec<E>),
    /// The auto-tick frequency radio items.
    FreqItems,
}
use E::*;

fn structure() -> Vec<(&'static str, Vec<E>)> {
    vec![
        (
            "fileMenu",
            vec![
                Item("fileNewItem", "new", Some("<Primary>n")),
                Item("fileMergeItem", "merge", Some("<Primary>m")),
                Item("fileOpenItem", "open", Some("<Primary>o")),
                Sub("fileOpenRecentItem", vec![]),
                Sep,
                Item("fileCloseItem", "close", Some("<Primary><Shift>w")),
                Item("fileSaveItem", "save", Some("<Primary>s")),
                Item("fileSaveAsItem", "save-as", Some("<Primary><Shift>s")),
                Sep,
                Item("fileExtractRunProject", "extract-run", None),
                Item("fileExportProject", "export-project", None),
                Sep,
                Item("fileExportImageItem", "export-image", None),
                Item("filePrintItem", "print", None),
                Sep,
                Item("filePreferencesItem", "preferences", None),
                Sep,
                Item("fileQuitItem", "quit", Some("<Primary>q")),
            ],
        ),
        (
            "editMenu",
            vec![
                Item("editCantUndoItem", "undo", Some("<Primary>z")),
                Sub("editUndoHistoryMenu", vec![]),
                Item("editCantRedoItem", "redo", Some("<Primary>y")),
                Sub("editRedoHistoryMenu", vec![]),
                Item("editClearHistoryAction", "clear-history", None),
                Sep,
                Item("editCutItem", "cut", Some("<Primary>x")),
                Item("editCopyItem", "copy", Some("<Primary>c")),
                Item("editPasteItem", "paste", Some("<Primary>v")),
                Sep,
                Item("editClearItem", "delete", Some("Delete")),
                Item("editDuplicateItem", "duplicate", Some("<Primary>d")),
                Item("editSelectAllItem", "select-all", Some("<Primary>a")),
                Sep,
                Item("editRaiseItem", "raise", Some("<Primary>Up")),
                Item("editLowerItem", "lower", Some("<Primary>Down")),
                Item("editRaiseTopItem", "raise-top", Some("<Primary><Shift>Up")),
                Item(
                    "editLowerBottomItem",
                    "lower-bottom",
                    Some("<Primary><Shift>Down"),
                ),
                Sep,
                Item("editAddControlItem", "add-control", None),
                Item("editRemoveControlItem", "remove-control", None),
            ],
        ),
        (
            "projectMenu",
            vec![
                Item("projectAddCircuitItem", "add-circuit", None),
                Item("projectAddVhdlItem", "add-vhdl", None),
                Item("projectImportVhdlItem", "import-vhdl", None),
                Item("projectImportVerilogItem", "import-verilog", None),
                Sub(
                    "projectLoadLibraryItem",
                    vec![
                        Sub("projectLoadBuiltinItem", vec![]),
                        Item("projectLoadLogisimItem", "load-logisim", None),
                        Item("projectLoadJarItem", "load-jar", None),
                    ],
                ),
                Item("projectUnloadLibrariesItem", "unload-libraries", None),
                Sep,
                Item("projectMoveCircuitUpItem", "move-circuit-up", None),
                Item("projectMoveCircuitDownItem", "move-circuit-down", None),
                Item("projectSetAsMainItem", "set-main", None),
                Item("projectRemoveCircuitItem", "remove-circuit", None),
                Item("projectRevertAppearanceItem", "revert-appearance", None),
                Sep,
                Item("projectEditCircuitLayoutItem", "edit-layout", None),
                Item("projectEditCircuitAppearanceItem", "edit-appearance", None),
                Sep,
                Item("projectAnalyzeCircuitItem", "analyze", None),
                Item("projectGetCircuitStatisticsItem", "stats", None),
                Sep,
                Item("projectOptionsItem", "options", None),
            ],
        ),
        (
            "simulateMenu",
            vec![
                Item("simulateRunItem", "sim-run", Some("<Primary>e")),
                Item("simulateStepItem", "sim-step", Some("<Primary>i")),
                Item("simulateResetItem", "sim-reset", Some("<Primary>r")),
                Item("simulateVhdlEnableItem", "sim-vhdl", None),
                Item("simulateGenVhdlFilesItem", "sim-vhdl-files", None),
                Sep,
                Item("simulateUpStateMenu", "state-up", None),
                Item("simulateDownStateMenu", "state-down", None),
                Sep,
                Item("simulateTickHalfItem", "tick-half", Some("<Primary>t")),
                Item("simulateTickFullItem", "tick-full", Some("<Primary>F9")),
                Item("simulateTickItem", "tick-enable", Some("<Primary>k")),
                Sub("simulateTickFreqMenu", vec![FreqItems]),
                Extra("Fast mode", "fast-mode"),
                Extra("Native compiled mode", "native-mode"),
                Extra("Assembly viewer", "assembly-viewer"),
                Sep,
                Item("ramEditMenuItem", "edit-contents", None),
                Item("ramClearMenuItem", "clear-contents", None),
                Item("ramLoadMenuItem", "load-image", None),
                Item("ramSaveMenuItem", "save-image", None),
                Sep,
                Item("simulateLogItem", "log", None),
                Item("simulateTestItem", "test", None),
                Sep,
                Item("simulateAssemblyViewer", "assembly", None),
            ],
        ),
        (
            "helpMenu",
            vec![
                Item("helpSearchItem", "help-search", None),
                Sep,
                Item("helpTutorialItem", "help-tutorial", None),
                Item("helpGuideItem", "help-guide", None),
                Item("helpLibraryItem", "help-library", None),
                Sep,
                Item("helpProjectWebsite", "help-www", None),
                Sep,
                Item("helpAboutItem", "help-about", None),
            ],
        ),
    ]
}

thread_local! {
    /// The first section of the Edit menu (undo, undo history, redo, redo history, clear).
    static EDIT_SECTION: std::cell::RefCell<Option<gio::Menu>> = const { std::cell::RefCell::new(None) };
    static LAST_LABELS: std::cell::RefCell<(String, String)> = const { std::cell::RefCell::new((String::new(), String::new())) };
}

/// `MenuEdit`: "Undo <action>" / "Can't Undo" labels follow the history.
pub fn set_undo_redo_labels(undo: &str, redo: &str) {
    let changed = LAST_LABELS.with(|l| {
        let mut l = l.borrow_mut();
        let same = l.0 == undo && l.1 == redo;
        *l = (undo.to_string(), redo.to_string());
        !same
    });
    if !changed {
        return;
    }
    EDIT_SECTION.with(|s| {
        if let Some(sec) = s.borrow().as_ref() {
            // Items: 0 undo, 1 undo history, 2 redo, 3 redo history, 4 clear history.
            sec.remove(2);
            sec.insert(2, Some(redo), Some("win.redo"));
            sec.remove(0);
            sec.insert(0, Some(undo), Some("win.undo"));
        }
    });
}

/// `MenuSimulate.SUPPORTED_TICK_FREQUENCIES`
pub const SUPPORTED_TICK_FREQUENCIES: [f64; 24] = [
    2048000.0, 1024000.0, 512000.0, 256000.0, 128000.0, 64000.0, 32000.0, 16000.0, 8000.0, 4000.0,
    2000.0, 1000.0, 512.0, 256.0, 128.0, 64.0, 32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.25,
];

/// The radio item key of a frequency (the supported value nearest to it is not searched:
/// Java compares by `==` on the stored value; unsupported values select nothing).
pub fn freq_key(f: f64) -> String {
    format!("{f}")
}

/// `TickFrequencyChoice.localeChanged`
pub fn freq_label(f: f64) -> String {
    if f < 1000.0 {
        let small = (f - f.round()).abs() < 0.0001;
        let hz = if small {
            format!("{}", f.round() as i64)
        } else {
            logisim_core::java::double_to_string(f)
        };
        S.get("simulateTickFreqItem").replace("%s", &hz)
    } else {
        let kf = (f / 100.0).round() / 10.0;
        let khz = if kf == kf.round() {
            format!("{}", kf as i64)
        } else {
            logisim_core::java::double_to_string(kf)
        };
        S.get("simulateTickKFreqItem").replace("%s", &khz)
    }
}

fn build_entries(entries: &[E], app: &gtk::Application) -> gio::Menu {
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    let flush = |menu: &gio::Menu, section: &gio::Menu| {
        if section.n_items() > 0 {
            menu.append_section(None, section);
        }
    };
    for e in entries {
        match e {
            Item(key, action, accel) => {
                let full = format!("win.{action}");
                let label = {
                    let v = S.get(key);
                    if v == *key {
                        // keys of the std library (e.g. `ramLoadMenuItem`)
                        logisim_core::library::STD.get(key)
                    } else {
                        v
                    }
                };
                section.append(Some(&label), Some(&full));
                if let Some(a) = accel {
                    app.set_accels_for_action(&full, &[a]);
                }
            }
            Sep => {
                flush(&menu, &section);
                section = gio::Menu::new();
            }
            FreqItems => {
                for f in SUPPORTED_TICK_FREQUENCIES {
                    let item = gio::MenuItem::new(Some(&freq_label(f)), None);
                    item.set_action_and_target_value(
                        Some("win.tick-freq"),
                        Some(&freq_key(f).to_variant()),
                    );
                    section.append_item(&item);
                }
                // Port extension (not in Logisim): any positive frequency
                section.append(Some("Custom\u{2026}"), Some("win.tick-freq-custom"));
            }
            Extra(label, action) => {
                section.append(Some(label), Some(&format!("win.{action}")));
            }
            Sub(key, inner) => {
                section.append_submenu(Some(&S.get(key)), &build_entries(inner, app));
            }
        }
    }
    flush(&menu, &section);
    menu
}

/// Builds the menu model and installs accelerators. Items whose action is not registered
/// on the window are shown disabled (they are not ported yet).
pub fn build_menubar(app: &gtk::Application) -> gio::Menu {
    let bar = gio::Menu::new();
    for (key, entries) in structure() {
        let m = build_entries(&entries, app);
        if key == "editMenu" {
            if let Some(first) = m
                .item_link(0, "section")
                .and_then(|l| l.downcast::<gio::Menu>().ok())
            {
                EDIT_SECTION.with(|s| *s.borrow_mut() = Some(first));
            }
        }
        bar.append_submenu(Some(&S.get(key)), &m);
    }
    bar
}
