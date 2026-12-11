//! GTK4 widgets and panels. Port of com.cburch.logisim.gui.*.
#![allow(deprecated)] // GtkTreeView & friends: the original explorer is a JTree; same shape.

mod assembly_ui;
mod attr_table;
mod canvas;
mod explorer;
mod files;
mod icons;
mod logwin;
mod memory_ui;
mod menu;
mod prefs;
mod prefs_window;
mod sound;
mod state;
mod tick_counter;
mod ticker;
mod toolbar;
mod window;
mod zoom;

use gtk::prelude::*;
use gtk4 as gtk;

pub use gtk::glib::ExitCode;

/// Options handled before the UI starts.
#[derive(Default, Clone)]
pub struct Options {
    /// Render the main window to this PNG shortly after it appears, then quit (dev aid).
    pub screenshot: Option<String>,
    /// Preload a small demo circuit (dev aid).
    pub demo: bool,
    /// `.circ` file to open at startup.
    pub open: Option<String>,
}

pub fn run(options: Options) -> ExitCode {
    let app = gtk::Application::builder()
        .application_id("org.logirust.Evolution")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| window::MainWindow::build(app, &options));
    app.run_with_args::<&str>(&[])
}
