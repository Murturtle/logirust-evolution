//! GTK adapters for the ported icons (`logisim_core::icons`, rendered by `logisim_gfx`).

use gtk::prelude::*;
use gtk4 as gtk;

/// The icon as a GDK texture, if the tool has one.
pub fn texture(tool: &str, output_pin: bool) -> Option<gtk::gdk::Texture> {
    if let Some(bytes) = resource_icon(tool) {
        // `IconsUtil.getIcon`: the GIF/PNG shipped in resources/logisim/icons
        let stream = gtk::gio::MemoryInputStream::from_bytes(&gtk::glib::Bytes::from_static(bytes));
        let pb = gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, gtk::gio::Cancellable::NONE).ok()?;
        return Some(gtk::gdk::Texture::for_pixbuf(&pb));
    }
    let (size, data) = logisim_gfx::render::render_icon(tool, output_pin)?;
    let bytes = gtk::glib::Bytes::from_owned(data);
    let tex = gtk::gdk::MemoryTexture::new(
        size,
        size,
        gtk::gdk::MemoryFormat::B8g8r8a8Premultiplied,
        &bytes,
        (size * 4) as usize,
    );
    Some(tex.upcast())
}

/// A larger icon for the toolbars (drawn at 3x and shown at 24 px, so it stays sharp).
pub fn big_image(tool: &str, output_pin: bool) -> Option<gtk::Image> {
    let tex = if resource_icon(tool).is_some() {
        texture(tool, output_pin)?
    } else {
        let (size, data) = logisim_gfx::render::render_icon_scaled(tool, output_pin, 3)?;
        let bytes = gtk::glib::Bytes::from_owned(data);
        gtk::gdk::MemoryTexture::new(
            size,
            size,
            gtk::gdk::MemoryFormat::B8g8r8a8Premultiplied,
            &bytes,
            (size * 4) as usize,
        )
        .upcast()
    };
    let img = gtk::Image::from_paintable(Some(&tex));
    img.set_pixel_size(24);
    Some(img)
}

/// Tight padding for the toolbar buttons (installed once).
pub fn install_toolbar_css() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_data("button.tbtn { padding: 2px; min-height: 0; min-width: 0; }");
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn resource_icon(tool: &str) -> Option<&'static [u8]> {
    macro_rules! ic {
        ($f:literal) => {
            Some(include_bytes!(concat!("../assets/icons/", $f)) as &[u8])
        };
    }
    match tool {
        "Tunnel" => ic!("tunnel.gif"),
        "Probe" => ic!("probe.gif"),
        "Clock" => ic!("clock.gif"),
        "POR" => ic!("por.png"),
        "Constant" => ic!("constant.gif"),
        "Splitter" => ic!("splitter.gif"),
        "Bit Extender" => ic!("extender.gif"),
        "Power" => ic!("power.gif"),
        "Ground" => ic!("ground.gif"),
        "NoConnect" => ic!("noconnect.gif"),
        "RealTimeClock" => ic!("realtimeclock.gif"),
        "Telnet" => ic!("telnet.gif"),
        _ => None,
    }
}
