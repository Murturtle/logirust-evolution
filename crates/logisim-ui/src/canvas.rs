//! The layout canvas (`gui.main.Canvas`): background, grid, circuit, tools and mouse handling.

use crate::state::{self, Drag, Item, Shared, Tool};
use crate::zoom::ZoomModel;
use gtk::prelude::*;
use gtk4 as gtk;
use logisim_core::circuit::Circuit;
use logisim_core::data::Location;
use logisim_core::gfx::{Color, Graphics};
use logisim_gfx::color::Theme;
use logisim_gfx::grid::GridPainter;
use logisim_gfx::CairoGraphics;
use std::cell::RefCell;
use std::rc::Rc;

pub struct Canvas {
    pub widget: gtk::DrawingArea,
}

fn grid_surface(g: &GridPainter) -> Option<cairo::ImageSurface> {
    let w = g.tile_width();
    let mut data = Vec::with_capacity((w * w * 4) as usize);
    for px in g.tile_pixels() {
        data.extend_from_slice(&px.to_ne_bytes());
    }
    cairo::ImageSurface::create_for_data(data, cairo::Format::ARgb32, w, w, w * 4).ok()
}

impl Canvas {
    pub fn new(zoom: &Rc<RefCell<ZoomModel>>, editor: &Shared) -> Canvas {
        let theme = Theme::LIGHT;
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_content_width(1200);
        area.set_content_height(900);
        area.set_focusable(true);

        let grid = Rc::new(RefCell::new(GridPainter::new(theme)));
        {
            let z = zoom.borrow();
            let mut g = grid.borrow_mut();
            g.show_grid = z.show_grid;
            g.set_zoom_factor(z.zoom);
        }
        let surface: Rc<RefCell<Option<cairo::ImageSurface>>> =
            Rc::new(RefCell::new(grid_surface(&grid.borrow())));

        {
            let grid = grid.clone();
            let surface = surface.clone();
            let area = area.clone();
            zoom.borrow_mut().connect_changed(move |z| {
                {
                    let mut g = grid.borrow_mut();
                    g.show_grid = z.show_grid;
                    g.set_zoom_factor(z.zoom);
                    *surface.borrow_mut() = grid_surface(&g);
                }
                area.queue_draw();
            });
        }
        // The scrolled area grows with the circuit (`CanvasPane`): wheel = vertical, Shift+wheel =
        // horizontal, scroll bars at the edges.
        let fit = {
            let (area, zoom, editor) = (area.clone(), zoom.clone(), editor.clone());
            Rc::new(move |zv: Option<f64>| {
                let z = match zv {
                    Some(z) => z,
                    None => match zoom.try_borrow() {
                        Ok(z) => z.zoom,
                        Err(_) => return,
                    },
                };
                let (w, h) = {
                    let s = editor.try_borrow();
                    match s {
                        Ok(s) => {
                            // a viewed substate (Simulate > Go Into State) has its own size
                            let b = match s.view_target() {
                                Some((circ, _)) if !s.view.is_empty() => circ.bounds(),
                                _ => s.circuit.bounds(),
                            };
                            (b.x() + b.width() + 100, b.y() + b.height() + 100)
                        }
                        Err(_) => return,
                    }
                };
                let (cw, ch) = (
                    ((f64::from(w) * z) as i32).max(1200),
                    ((f64::from(h) * z) as i32).max(900),
                );
                if area.content_width() != cw {
                    area.set_content_width(cw);
                }
                if area.content_height() != ch {
                    area.set_content_height(ch);
                }
            })
        };
        {
            let area = area.clone();
            let fit = fit.clone();
            editor.borrow_mut().connect_changed(move || {
                fit(None);
                area.queue_draw();
            });
        }
        {
            let fit = fit.clone();
            zoom.borrow_mut()
                .connect_changed(move |z| fit(Some(z.zoom)));
        }
        fit(None);

        // ---- drawing ----
        {
            let zoom = zoom.clone();
            let editor = editor.clone();
            let hooked = std::cell::Cell::new(false);
            area.set_draw_func(move |area, cr, width, height| {
                let (r, g, b) = (
                    theme.canvas_bg.r(),
                    theme.canvas_bg.g(),
                    theme.canvas_bg.b(),
                );
                // `AppPreferences.CANVAS_BG_COLOR`
                let (r, g, b) = crate::prefs::canvas_bg().unwrap_or((
                    f64::from(r) / 255.0,
                    f64::from(g) / 255.0,
                    f64::from(b) / 255.0,
                ));
                cr.set_source_rgb(r, g, b);
                let _ = cr.paint();
                if grid.borrow().show_grid {
                    if let Some(surf) = surface.borrow().as_ref() {
                        let pat = cairo::SurfacePattern::create(surf);
                        pat.set_extend(cairo::Extend::Repeat);
                        pat.set_filter(cairo::Filter::Nearest);
                        let _ = cr.set_source(&pat);
                        cr.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
                        let _ = cr.fill();
                    }
                }
                let z = zoom.borrow().zoom;
                cr.scale(z, z);
                paint_editor(cr, &editor.borrow());
                // `Canvas.paintComponent`: measured tick rate in the corner (screen space)
                if crate::prefs::get_bool("showTickRate", false) {
                    let hz = editor.borrow_mut().tick_counter.tick_rate();
                    if !hz.is_empty() {
                        cr.identity_matrix();
                        // `Canvas.Viewport.paintContents`: drawn in the visible corner of the
                        // scrolled area, so it stays put while the circuit scrolls.
                        let (mut ox, mut oy) = (0.0, 0.0);
                        if let Some(sw) = area
                            .ancestor(gtk::ScrolledWindow::static_type())
                            .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                        {
                            let (h, v) = (sw.hadjustment(), sw.vadjustment());
                            ox = h.value();
                            oy = v.value();
                            if !hooked.replace(true) {
                                let a = area.clone();
                                h.connect_value_changed(move |_| a.queue_draw());
                                let a = area.clone();
                                v.connect_value_changed(move |_| a.queue_draw());
                            }
                        }
                        cr.translate(ox, oy);
                        let mut g = CairoGraphics::new(cr);
                        g.set_font(logisim_core::gfx::Font {
                            family: "monospaced",
                            bold: false,
                            size: 28,
                        });
                        let y = g.font_ascent() + 10;
                        g.set_color(Color::from_rgb(0xFF00B4)); // CLOCK_FREQUENCY_COLOR
                        g.draw_string(&hz, 10, y);
                    }
                }
                // Port extension: fast mode was asked for but this circuit cannot use it
                let shown = {
                    let s = editor.borrow();
                    let error = s.canvas_error.as_ref().map(|m| format!("{m}\n"));
                    error.or_else(|| s.fast_note.clone())
                };
                if let Some(note) = shown {
                    cr.identity_matrix();
                    let (mut ox, mut oy) = (0.0, 0.0);
                    if let Some(sw) = area
                        .ancestor(gtk::ScrolledWindow::static_type())
                        .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                    {
                        ox = sw.hadjustment().value();
                        oy = sw.vadjustment().value();
                    }
                    cr.translate(ox, oy);
                    let mut g = CairoGraphics::new(cr);
                    g.set_font(logisim_core::gfx::Font {
                        family: "SansSerif",
                        bold: true,
                        size: 14,
                    });
                    let (head, note) = match note.split_once('\n') {
                        Some((h, n)) => (h.to_string(), n.to_string()),
                        None => (
                            "Fast mode is NOT active: running the normal engine".to_string(),
                            note,
                        ),
                    };
                    let head = head.as_str();
                    let lh = g.font_height();
                    let w = g.string_width(head).max(g.string_width(&note)) + 16;
                    let (h, y0) = (2 * lh + 10, 48);
                    g.set_color(Color::from_rgb(0xFFF3CD));
                    g.fill_rect(6, y0, w, h);
                    g.set_color(Color::from_rgb(0xB00020));
                    g.draw_rect(6, y0, w, h);
                    g.draw_string(head, 14, y0 + 5 + g.font_ascent());
                    g.draw_string(&note, 14, y0 + 5 + lh + g.font_ascent());
                }
            });
        }

        // ---- mouse ----
        let logical: Rc<dyn Fn(f64, f64) -> (i32, i32)> = {
            let zoom = zoom.clone();
            Rc::new(move |x: f64, y: f64| {
                let z = zoom.borrow().zoom;
                ((x / z) as i32, (y / z) as i32)
            })
        };

        let motion = gtk::EventControllerMotion::new();
        {
            let editor_m = editor.clone();
            let logical_m = logical.clone();
            motion.connect_motion(move |_, x, y| {
                let (lx, ly) = logical_m(x, y);
                let moved = {
                    let mut s = editor_m.borrow_mut();
                    let new = Some(Location::create(state::snap(lx), state::snap(ly), false));
                    let changed = s.mouse != new;
                    s.mouse = new;
                    // only tools that draw something at the pointer need a repaint; redrawing
                    // a big circuit on every mouse move made scrolling and poking crawl
                    changed && (s.drag.is_some() || matches!(s.tool, Tool::Add(_) | Tool::Wiring))
                };
                if moved {
                    state::notify(&editor_m);
                }
            });
            let editor_l = editor.clone();
            motion.connect_leave(move |_| {
                editor_l.borrow_mut().mouse = None;
                state::notify(&editor_l);
            });
        }
        area.add_controller(motion);

        // `Canvas.getToolTipText`: component tool tips (`AppPreferences.COMPONENT_TIPS`).
        area.set_has_tooltip(true);
        {
            let editor_t = editor.clone();
            let zoom_t = zoom.clone();
            area.connect_query_tooltip(move |_, x, y, _keyboard, tooltip| {
                if !crate::prefs::get_bool("componentTips", true) {
                    return false;
                }
                let Ok(z) = zoom_t.try_borrow().map(|z| z.zoom) else {
                    return false;
                };
                let Ok(s) = editor_t.try_borrow() else {
                    return false;
                };
                match tool_tip_at(&s, x, y, z) {
                    Some(text) => {
                        tooltip.set_text(Some(&text));
                        true
                    }
                    None => false,
                }
            });
        }

        let click = gtk::GestureDrag::new();
        click.set_button(1);
        {
            let editor_b = editor.clone();
            let logical_b = logical.clone();
            let area_b = area.clone();
            click.connect_drag_begin(move |_, x, y| {
                area_b.grab_focus();
                let (lx, ly) = logical_b(x, y);
                press(&editor_b, lx, ly);
            });
            let editor_u = editor.clone();
            let logical_u = logical.clone();
            click.connect_drag_update(move |g, dx, dy| {
                if let Some((sx, sy)) = g.start_point() {
                    let (lx, ly) = logical_u(sx + dx, sy + dy);
                    editor_u.borrow_mut().shift_down = g
                        .current_event_state()
                        .contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    drag(&editor_u, lx, ly);
                }
            });
            let editor_e = editor.clone();
            let logical_e = logical.clone();
            click.connect_drag_end(move |g, dx, dy| {
                if let Some((sx, sy)) = g.start_point() {
                    let (lx, ly) = logical_e(sx + dx, sy + dy);
                    editor_e.borrow_mut().shift_down = g
                        .current_event_state()
                        .contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    release(&editor_e, lx, ly);
                }
            });
        }
        area.add_controller(click);

        // Right button = `MenuTool` (the default mouse mapping): the component popup.
        let menu_click = gtk::GestureClick::new();
        menu_click.set_button(3);
        {
            let editor_m = editor.clone();
            let logical_m = logical.clone();
            let area_m = area.clone();
            menu_click.connect_pressed(move |_, _, x, y| {
                area_m.grab_focus();
                let (lx, ly) = logical_m(x, y);
                show_component_menu(&editor_m, &area_m, (x, y), Location::create(lx, ly, false));
            });
        }
        area.add_controller(menu_click);

        let keys = gtk::EventControllerKey::new();
        {
            let editor = editor.clone();
            keys.connect_key_pressed(move |_, key, _, mods| {
                if matches!(key, gtk::gdk::Key::Shift_L | gtk::gdk::Key::Shift_R) {
                    shift_changed(&editor, true);
                }
                if matches!(editor.borrow().tool, Tool::Poke) && editor.borrow().mem_poker.is_some()
                {
                    use crate::memory_ui::MemKey;
                    use gtk::gdk::Key;
                    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                    let mk = match key {
                        Key::Up => Some(MemKey::Up),
                        Key::Down => Some(MemKey::Down),
                        Key::Left => Some(MemKey::Left),
                        Key::Right => Some(MemKey::Right),
                        Key::Page_Up => Some(MemKey::PageUp),
                        Key::Page_Down => Some(MemKey::PageDown),
                        Key::BackSpace => Some(MemKey::Char('\u{8}', ctrl)),
                        Key::Delete => Some(MemKey::Char('\u{7f}', ctrl)),
                        Key::Return | Key::KP_Enter => Some(MemKey::Char('\n', ctrl)),
                        Key::space => Some(MemKey::Char(' ', ctrl)),
                        _ if ctrl => None,
                        _ => key.to_unicode().map(|c| MemKey::Char(c, false)),
                    };
                    if let Some(mk) = mk {
                        if crate::memory_ui::poke_key(&editor, mk) {
                            return gtk::glib::Propagation::Stop;
                        }
                    }
                }
                if matches!(editor.borrow().tool, Tool::Poke) && editor.borrow().poker.is_some() {
                    use gtk::gdk::Key;
                    use logisim_core::sim::KeyboardKey as K;
                    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                    let kb = match key {
                        Key::Delete => Some(state::KeyboardInput::Key(K::Delete)),
                        Key::Left => Some(state::KeyboardInput::Key(K::Left)),
                        Key::Right => Some(state::KeyboardInput::Key(K::Right)),
                        Key::Home => Some(state::KeyboardInput::Key(K::Home)),
                        Key::End => Some(state::KeyboardInput::Key(K::End)),
                        Key::BackSpace => Some(state::KeyboardInput::Typed(8)),
                        Key::Return | Key::KP_Enter => Some(state::KeyboardInput::Typed(10)),
                        _ if ctrl => (key == Key::l || key == Key::L)
                            .then_some(state::KeyboardInput::Typed(12)),
                        _ => key.to_unicode().map(|c| {
                            let mut b = [0u16; 2];
                            state::KeyboardInput::Typed(c.encode_utf16(&mut b)[0])
                        }),
                    };
                    if let Some(kb) = kb {
                        if state::keyboard_input(&editor, kb) {
                            return gtk::glib::Propagation::Stop;
                        }
                    }
                    let pin_poked = {
                        let e = editor.borrow();
                        e.poker.is_some_and(|(id, _)| {
                            matches!(
                                e.vc().component(id).map(|c| &c.kind),
                                Some(logisim_core::circuit::Kind::Pin(_))
                            )
                        })
                    };
                    if pin_poked {
                        if let Some(ch) = key.to_unicode() {
                            if state::pin_poker_key(&editor, ch) {
                                return gtk::glib::Propagation::Stop;
                            }
                        }
                    }
                    let used = if key == gtk::gdk::Key::Up {
                        state::poker_key(&editor, None, 1)
                    } else if key == gtk::gdk::Key::Down {
                        state::poker_key(&editor, None, -1)
                    } else {
                        key.to_unicode()
                            .and_then(|c| c.to_digit(16))
                            .is_some_and(|d| state::poker_key(&editor, Some(d), 0))
                    };
                    if used {
                        return gtk::glib::Propagation::Stop;
                    }
                }
                if key == gtk::gdk::Key::Delete || key == gtk::gdk::Key::BackSpace {
                    state::delete_selection(&editor);
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
        }
        {
            let editor = editor.clone();
            keys.connect_key_released(move |_, key, _, _| {
                if matches!(key, gtk::gdk::Key::Shift_L | gtk::gdk::Key::Shift_R) {
                    shift_changed(&editor, false);
                }
            });
        }
        area.add_controller(keys);

        // Ctrl + wheel zooms (`CanvasPane`/`ZoomModel`).
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        {
            let zoom = zoom.clone();
            wheel.connect_scroll(move |c, _dx, dy| {
                if !c
                    .current_event_state()
                    .contains(gtk::gdk::ModifierType::CONTROL_MASK)
                {
                    return gtk::glib::Propagation::Proceed;
                }
                let (cur, steps) = {
                    let z = zoom.borrow();
                    (z.zoom * 100.0, z.steps().to_vec())
                };
                let idx = steps
                    .iter()
                    .enumerate()
                    .min_by(|a, b| (a.1 - cur).abs().total_cmp(&(b.1 - cur).abs()))
                    .map_or(0, |(i, _)| i) as isize;
                let ni = (idx - dy.signum() as isize).clamp(0, steps.len() as isize - 1) as usize;
                crate::zoom::set_zoom(&zoom, steps[ni] / 100.0);
                gtk::glib::Propagation::Stop
            });
        }
        area.add_controller(wheel);

        Canvas { widget: area }
    }
}

/// What the active poker draws over the viewed circuit.
/// `Canvas.getToolTipText` for a pointer at widget pixel (x, y): the event is repaired to
/// logical coordinates (`zoomEvent`: `(int) Math.round(x / zoom)`), snapped to the grid, and the
/// tool tip is looked up in the displayed circuit (the viewed substate's circuit, if any).
pub(crate) fn tool_tip_at(s: &state::EditorState, x: i32, y: i32, zoom: f64) -> Option<String> {
    let unzoom = |v: i32| (f64::from(v) / zoom + 0.5).floor() as i32;
    let loc = Location::create(
        logisim_core::tooltip::snap_to_grid(unzoom(x)),
        logisim_core::tooltip::snap_to_grid(unzoom(y)),
        false,
    );
    // `getCircuit()`
    let circ = if s.view.is_empty() {
        Some(&s.circuit)
    } else {
        s.view_target().map(|(c, _)| c)
    };
    circ.and_then(|c| c.tool_tip(loc))
}

fn paint_pokers(g: &mut CairoGraphics, s: &state::EditorState) {
    use logisim_core::gfx::Color;
    use logisim_core::gfx::Graphics;
    // `RegisterPoker.paint`: red box around the digits being typed
    if let Some((id, _)) = s.poker {
        if let Some(c) = s.vc().component(id) {
            if let logisim_core::circuit::Kind::Register(a) = &c.kind {
                let b = c.bounds();
                let len = (a.width.width() + 3) / 4;
                let wid = 8 * len + 2;
                g.set_color(logisim_core::gfx::Color::from_rgb(0xFF0000));
                g.set_stroke_width(1.0);
                g.draw_rect(b.x() + (b.width() - wid) / 2, b.y(), wid, 16);
            }
        }
    }

    // `MemPoker.paint`: red box around the poked cell (or the address column)
    if matches!(s.tool, Tool::Poke) {
        if let Some(b) = crate::memory_ui::poker_box(s) {
            g.set_color(logisim_core::gfx::Color::from_rgb(0xFF0000));
            g.set_stroke_width(1.0);
            g.draw_rect(b.x(), b.y(), b.width(), b.height());
            g.set_color(Color::BLACK);
        }
    }

    // `Pin.PinPoker.paint`: the red caret
    if let (Tool::Poke, Some((id, caret))) = (&s.tool, s.poker) {
        if let Some(c) = s.vc().component(id) {
            if let logisim_core::circuit::Kind::Pin(a) = &c.kind {
                logisim_core::circuit::paint_pin_caret(&mut *g, a, c.bounds(), caret as i32);
                g.set_color(Color::BLACK);
            }
        }
    }

    // `CounterPoker.paint`
    if let (Tool::Poke, Some((id, _))) = (&s.tool, s.poker) {
        if let Some(c) = s.vc().component(id) {
            if let logisim_core::circuit::Kind::Counter(a) = &c.kind {
                let b = c.bounds();
                let width = a.width.width();
                let len = (width + 3) / 4;
                g.set_color(logisim_core::gfx::Color::from_rgb(0xFF0000));
                g.set_stroke_width(1.0);
                if a.classic {
                    if len > 4 {
                        g.draw_rect(b.x(), b.y() + 3, b.width(), 25);
                    } else {
                        let wid = 7 * len + 2;
                        g.draw_rect(b.x() + (b.width() - wid) / 2, b.y() + 4, wid, 15);
                    }
                } else {
                    let vb = logisim_core::std::counter::control_value_bounds(width);
                    g.draw_rect(b.x() + vb.x(), b.y() + vb.y(), vb.width(), vb.height());
                }
                g.set_color(Color::BLACK);
            }
        }
    }

    // `Joystick.Poker.paint`
    if let Some(Drag::Joystick { id }) = s.drag {
        if let Some(c) = s.vc().component(id) {
            if let logisim_core::circuit::Kind::Joystick(a) = &c.kind {
                logisim_core::std::dotmatrix::paint_joystick_poker(
                    &mut *g,
                    c.loc,
                    a,
                    s.vsim().stick_pos(id),
                    Color::BLACK,
                );
            }
        }
    }

    // `Keyboard.Poker.draw`: the text cursor
    if let Some((id, _)) = s.poker {
        if let Some(c) = s.vc().component(id) {
            if matches!(c.kind, logisim_core::circuit::Kind::Keyboard(_)) {
                if let Some(d) = s.vsim().keyboard_data(id) {
                    let (x, y0, y1) = logisim_core::std::tty::keyboard_cursor(&mut *g, c.loc, d);
                    g.set_color(Color::BLACK);
                    g.set_stroke_width(1.0);
                    g.draw_line(x, y0, x, y1);
                }
            }
        }
    }
}

fn paint_editor(cr: &cairo::Context, s: &state::EditorState) {
    let mut g = CairoGraphics::new(cr);
    if !s.view.is_empty() {
        // a viewed substate: read-only
        if let Some((circ, sim)) = s.view_target() {
            circ.paint(&mut g, true, sim);
            paint_pokers(&mut g, s);
            return;
        }
    }
    let hidden = match &s.drag {
        Some(Drag::Wire {
            start,
            cur,
            shortening,
            ..
        }) => will_shorten(&s.circuit, *shortening, *start, *cur),
        _ => None,
    };
    s.circuit.paint_hiding(&mut g, true, &s.sim, hidden);

    // Selection handles.
    for it in &s.selection {
        match it {
            Item::Comp(id) => {
                if let Some(c) = s.circuit.component(*id) {
                    let b = c.bounds();
                    let (l, r, t, bo) = (b.x(), b.x() + b.width(), b.y(), b.y() + b.height());
                    for (x, y) in [(r, t), (l, bo), (r, bo), (l, t)] {
                        draw_handle(&mut g, x, y);
                    }
                }
            }
            Item::Wire(id) => {
                if let Some(w) = s.circuit.wires.iter().find(|w| w.id == *id) {
                    draw_handle(&mut g, w.e0.x(), w.e0.y());
                    draw_handle(&mut g, w.e1.x(), w.e1.y());
                }
            }
        }
    }

    paint_pokers(&mut g, s);

    // `SelectTool.draw`: the wires that keep the moved selection connected, and the
    // connections that could not be kept
    if let (Some(Drag::Move { .. }), Some((dx, dy, res))) = (&s.drag, &s.move_preview) {
        g.set_color(Color::from_rgb(0x808080));
        g.set_stroke_width(3.0);
        for w in res.wires_to_add() {
            let (a, b) = (w.e0(), w.e1());
            g.draw_line(a.x(), a.y(), b.x(), b.y());
        }
        g.set_stroke_width(1.0);
        g.set_color(Color::from_rgb(0xFF5A5A)); // COLOR_UNMATCHED
        for l in res.unconnected_locations() {
            g.fill_oval(l.x() - 3, l.y() - 3, 6, 6);
            g.fill_oval(l.x() + dx - 3, l.y() + dy - 3, 6, 6);
        }
    }

    // Tool overlays.
    match (&s.tool, s.mouse, &s.drag) {
        (Tool::Add(spec), Some(at), None) if crate::prefs::show_ghosts() => {
            Circuit::paint_ghost(&mut g, at, &spec.kind);
        }
        (
            _,
            _,
            Some(Drag::Wire {
                start,
                cur,
                dir,
                shortening,
                ..
            }),
        ) => {
            // `WiringTool.draw`
            let (mut e0, mut e1) = (*start, *cur);
            if let Some(wid) = will_shorten(&s.circuit, *shortening, *start, *cur) {
                match shorten_result(&s.circuit, wid, *start, *cur) {
                    None => return,
                    Some((a, b)) => {
                        e0 = a;
                        e1 = b;
                    }
                }
            }
            let (x0, y0, x1, y1) = (e0.x(), e0.y(), e1.x(), e1.y());
            g.set_color(Color::BLACK);
            g.set_stroke_width(3.0);
            if *dir == WIRE_HORIZONTAL {
                if x0 != x1 {
                    g.draw_line(x0, y0, x1, y0);
                }
                if y0 != y1 {
                    g.draw_line(x1, y0, x1, y1);
                }
            } else if *dir == WIRE_VERTICAL {
                if y0 != y1 {
                    g.draw_line(x0, y0, x0, y1);
                }
                if x0 != x1 {
                    g.draw_line(x0, y1, x1, y1);
                }
            }
        }
        (_, _, Some(Drag::Rubber { start })) => {
            if let Some((x, y)) = s.drag_now {
                g.set_color(Color::from_argb(0xFF00_00FF));
                g.set_stroke_width(1.0);
                g.draw_rect(
                    start.0.min(x),
                    start.1.min(y),
                    (x - start.0).abs(),
                    (y - start.1).abs(),
                );
            }
        }
        _ => {}
    }
}

/// `ComponentDrawContext.drawHandle`.
fn draw_handle(g: &mut CairoGraphics, x: i32, y: i32) {
    g.set_color(Color::WHITE);
    g.fill_rect(x - 3, y - 3, 7, 7);
    g.set_color(Color::BLACK);
    g.set_stroke_width(1.0);
    g.draw_rect(x - 3, y - 3, 7, 7);
}

/// The wire end for a drag from `start` to (x, y): along the dominant axis, snapped.
const WIRE_HORIZONTAL: u8 = 1;
const WIRE_VERTICAL: u8 = 2;

/// `WiringTool.computeMove`: updates the first-segment direction for a new pointer location.
/// Returns false when the location did not change.
/// `WiringTool.willShorten`
fn will_shorten(c: &Circuit, shortening: Option<u32>, d0: Location, d1: Location) -> Option<u32> {
    let id = shortening?;
    let w = c.wire_by_id(id)?;
    if w.e0 == d0 || w.e1 == d0 || w.e0 == d1 || w.e1 == d1 {
        Some(id)
    } else {
        None
    }
}

/// `WiringTool.getShortenResult`: the replacement wire's ends, `None` when it vanishes.
fn shorten_result(
    c: &Circuit,
    wid: u32,
    d0: Location,
    d1: Location,
) -> Option<(Location, Location)> {
    let w = c.wire_by_id(wid)?;
    let other = |p: Location| if w.e0 == p { w.e1 } else { w.e0 };
    let (e0, e1) = if w.e0 == d0 || w.e1 == d0 {
        (d1, other(d0))
    } else if w.e0 == d1 || w.e1 == d1 {
        (d0, other(d1))
    } else {
        return None;
    };
    if e0 == e1 {
        None
    } else {
        let t = logisim_core::circuit::Wire::create(0, e0, e1);
        Some((t.e0, t.e1))
    }
}

/// `WiringTool.checkForRepairs`
fn check_for_repairs(
    c: &Circuit,
    w: logisim_core::circuit::Wire,
    end: Location,
) -> logisim_core::circuit::Wire {
    use logisim_core::circuit::Wire;
    let len = (w.e1.x() - w.e0.x()).abs() + (w.e1.y() - w.e0.y()).abs();
    // don't repair a short wire to nothing
    if len <= 10 || !c.non_wires_at(end).is_empty() {
        return w;
    }
    let delta = if end == w.e0 { 10 } else { -10 };
    let cand = if w.is_vertical() {
        Location::create(end.x(), end.y() + delta, false)
    } else {
        Location::create(end.x() + delta, end.y(), false)
    };
    for id in c.non_wires_at(cand) {
        let Some(comp) = c.component(id) else {
            continue;
        };
        if comp.bounds().contains_err(end, 2) && comp.should_repair_wire(cand) {
            let other = if w.e0 == end { w.e1 } else { w.e0 };
            return Wire::create(0, other, cand);
        }
    }
    w
}

/// The `hasDragged` branch of `WiringTool.mouseReleased`.
fn release_wire(
    s: &mut state::EditorState,
    start: Location,
    cur: Location,
    dir: u8,
    shortening: Option<u32>,
) {
    use logisim_core::circuit::Wire;
    let wire_len = |w: &Wire| (w.e1.x() - w.e0.x()).abs() + (w.e1.y() - w.e0.y()).abs();
    let mut wires: Vec<Wire> = Vec::new();
    if cur.y() == start.y() || cur.x() == start.x() {
        let mut wire = Wire::create(0, cur, start);
        wire = check_for_repairs(&s.circuit, wire, wire.e0);
        wire = check_for_repairs(&s.circuit, wire, wire.e1);
        // `performShortening`
        if let Some(wid) = will_shorten(&s.circuit, shortening, start, cur) {
            match shorten_result(&s.circuit, wid, start, cur) {
                None => {
                    s.begin_action("Remove Wire".to_string());
                    s.circuit.remove_wire(wid);
                    s.circuit.repair_wires();
                }
                Some((e0, e1)) => {
                    s.begin_action("Shorten Wire".to_string());
                    s.circuit.remove_wire(wid);
                    s.circuit.add_wire(e0, e1);
                }
            }
            return;
        }
        if wire_len(&wire) > 0 {
            wires.push(wire);
        }
    } else {
        let m = if dir == WIRE_HORIZONTAL {
            Location::create(cur.x(), start.y(), false)
        } else {
            Location::create(start.x(), cur.y(), false)
        };
        let mut wire0 = Wire::create(0, start, m);
        let mut wire1 = Wire::create(0, m, cur);
        wire0 = check_for_repairs(&s.circuit, wire0, start);
        wire1 = check_for_repairs(&s.circuit, wire1, cur);
        for w in [wire0, wire1] {
            if wire_len(&w) > 0 {
                wires.push(w);
            }
        }
    }
    if !wires.is_empty() {
        s.begin_action(
            if wires.len() == 1 {
                "Add Wire"
            } else {
                "Add Wires"
            }
            .to_string(),
        );
        for w in wires {
            s.circuit.add_wire(w.e0, w.e1);
        }
    }
}

fn wire_move(start: Location, cur: &mut Location, dir: &mut u8, nx: i32, ny: i32) -> bool {
    if cur.x() == nx && cur.y() == ny {
        return false;
    }
    if *dir == 0 {
        if nx != start.x() {
            *dir = WIRE_HORIZONTAL;
        } else if ny != start.y() {
            *dir = WIRE_VERTICAL;
        }
    } else if *dir == WIRE_HORIZONTAL && nx == start.x() {
        *dir = if ny == start.y() { 0 } else { WIRE_VERTICAL };
    } else if *dir == WIRE_VERTICAL && ny == start.y() {
        *dir = if nx == start.x() { 0 } else { WIRE_HORIZONTAL };
    }
    *cur = Location::create(nx, ny, false);
    true
}

pub(crate) fn press(editor: &Shared, x: i32, y: i32) {
    editor.borrow_mut().canvas_error = None;
    let tool = editor.borrow().tool.clone();
    if !editor.borrow().view.is_empty() {
        // viewing a substate: it can be poked, not edited
        if matches!(tool, Tool::Poke) {
            state::poke(editor, Location::create(x, y, false));
        }
        return;
    }
    let at = Location::create(x, y, false);
    let snapped = Location::create(state::snap(x), state::snap(y), false);
    match tool {
        Tool::Poke => state::poke(editor, at),
        Tool::Add(spec) => {
            if !editor.borrow().can_add(&spec.kind) {
                editor.borrow_mut().canvas_error =
                    Some(logisim_core::i18n::Strings::new("tools/tools").get("circularError"));
                state::notify(editor);
                return;
            }
            {
                let mut s = editor.borrow_mut();
                s.begin_action(state::add_action_name(spec.name));
                s.circuit.add_component(snapped, spec.kind.clone());
                // AppPreferences.ADD_AFTER defaults to "edit": switch back to the Edit tool.
                // `AppPreferences.ADD_AFTER`
                if crate::prefs::add_after_edit() {
                    s.tool = Tool::Edit;
                }
            }
            state::notify(editor);
        }
        Tool::Wiring => {
            let mut s = editor.borrow_mut();
            let start_shortening = !s.circuit.wires_with_end(snapped).is_empty();
            s.drag = Some(Drag::Wire {
                start: snapped,
                cur: snapped,
                dir: 0,
                has_dragged: false,
                start_shortening,
                shortening: None,
            });
            s.drag_now = Some((x, y));
        }
        Tool::Edit => {
            let mut s = editor.borrow_mut();
            let clicked: Vec<Item> = s
                .circuit
                .components
                .iter()
                .filter(|c| c.contains(at))
                .map(|c| Item::Comp(c.id))
                .chain(
                    s.circuit
                        .wires
                        .iter()
                        .filter(|w| w.contains(at))
                        .map(|w| Item::Wire(w.id)),
                )
                .collect();
            let near_point =
                at.manhattan_distance_to(snapped) <= 6 && is_port_or_end(&s.circuit, snapped);
            if near_point {
                s.selection.clear();
                let start_shortening = !s.circuit.wires_with_end(snapped).is_empty();
                s.drag = Some(Drag::Wire {
                    start: snapped,
                    cur: snapped,
                    dir: 0,
                    has_dragged: false,
                    start_shortening,
                    shortening: None,
                });
                s.drag_now = Some((x, y));
            } else if !clicked.is_empty() {
                // `SelectTool.mousePressed`: everything under the cursor joins the selection
                if !clicked.iter().any(|i| s.selection.contains(i)) {
                    s.selection.clear();
                }
                for item in clicked {
                    s.selection.insert(item);
                }
                s.drag = Some(Drag::Move {
                    start: snapped,
                    applied: (0, 0),
                });
            } else {
                s.selection.clear();
                s.drag = Some(Drag::Rubber { start: (x, y) });
                s.drag_now = Some((x, y));
            }
        }
    }
    state::notify(editor);
}

fn is_port_or_end(c: &Circuit, p: Location) -> bool {
    c.component_count_at(p) > 0
}

/// `SelectTool.keyPressed/keyReleased` for VK_SHIFT while MOVING: re-evaluates whether the
/// connections are kept.
fn shift_changed(editor: &Shared, down: bool) {
    {
        let mut s = editor.borrow_mut();
        s.shift_down = down;
        if let Some(Drag::Move { applied, .. }) = s.drag.clone() {
            state::update_move_preview(&mut s, applied.0, applied.1);
        }
    }
    state::notify(editor);
}

pub(crate) fn drag(editor: &Shared, x: i32, y: i32) {
    {
        let mut s = editor.borrow_mut();
        s.drag_now = Some((x, y));
        if let Some(Drag::Joystick { id }) = s.drag {
            // while auto-ticking the live simulation is on the worker thread: take it back,
            // or the stick position would be set on the display snapshot and lost
            s.reclaim_sim();
            state::joystick_to(&mut s, id, x, y);
            s.sim_propagate();
        }
        let st = &mut *s;
        let circuit = &st.circuit;
        if let Some(Drag::Wire {
            start,
            cur,
            dir,
            has_dragged,
            start_shortening,
            shortening,
        }) = st.drag.as_mut()
        {
            if wire_move(*start, cur, dir, state::snap(x), state::snap(y)) {
                *has_dragged = true;
                // `WiringTool.mouseDragged`: the wire that dragging back over would shorten
                let mut shorten = None;
                if *start_shortening {
                    shorten = circuit
                        .wires_with_end(*start)
                        .into_iter()
                        .find(|id| circuit.wire_by_id(*id).is_some_and(|w| w.contains(*cur)));
                }
                if shorten.is_none() {
                    shorten = circuit
                        .wires_with_end(*cur)
                        .into_iter()
                        .find(|id| circuit.wire_by_id(*id).is_some_and(|w| w.contains(*start)));
                }
                *shortening = shorten;
            }
        }
        if let Some(Drag::Move { start, applied }) = s.drag.clone() {
            let target = (state::snap(x) - start.x(), state::snap(y) - start.y());
            let (dx, dy) = (target.0 - applied.0, target.1 - applied.1);
            if dx != 0 || dy != 0 {
                if applied == (0, 0) {
                    s.begin_action(state::move_action_name());
                }
                let sel: Vec<Item> = s.selection.iter().copied().collect();
                for it in sel {
                    match it {
                        Item::Comp(id) => s.circuit.move_component(id, dx, dy),
                        Item::Wire(id) => s.circuit.move_wire(id, dx, dy),
                    }
                }
                s.drag = Some(Drag::Move {
                    start,
                    applied: target,
                });
                state::update_move_preview(&mut s, target.0, target.1);
            }
        }
    }
    state::notify(editor);
}

pub(crate) fn release(editor: &Shared, x: i32, y: i32) {
    {
        let mut s = editor.borrow_mut();
        match s.drag.take() {
            Some(Drag::Move { applied, .. }) => {
                if applied != (0, 0) && state::should_connect(&s) {
                    state::finish_connected_move(&mut s, applied.0, applied.1);
                }
                s.move_preview = None;
            }
            Some(Drag::Joystick { id }) => {
                s.reclaim_sim();
                let (cx, cy) = s
                    .vc()
                    .component(id)
                    .map_or((0, 0), |c| (c.loc.x() - 15, c.loc.y() + 5));
                state::joystick_to(&mut s, id, cx, cy);
                s.sim_propagate();
            }
            Some(Drag::Button { id }) => {
                s.sim_propagate();
                let (circuit, sim) = s.view_parts();
                sim.set_button(circuit, id, false);
            }
            Some(Drag::Wire {
                start,
                mut cur,
                mut dir,
                mut has_dragged,
                shortening,
                ..
            }) => {
                // `WiringTool.mouseReleased` (GTK always reports the final position as a drag
                // first, so a move seen only here also counts as dragged)
                if wire_move(start, &mut cur, &mut dir, state::snap(x), state::snap(y)) {
                    has_dragged = true;
                }
                if !has_dragged {
                    s.drag_now = None;
                    drop(s);
                    state::notify(editor);
                    return;
                }
                release_wire(&mut s, start, cur, dir, shortening);
            }
            Some(Drag::Rubber { start }) => {
                let (x0, x1) = (start.0.min(x), start.0.max(x));
                let (y0, y1) = (start.1.min(y), start.1.max(y));
                let mut picked = Vec::new();
                for c in &s.circuit.components {
                    let b = c.bounds();
                    if b.x() < x1 && b.x() + b.width() > x0 && b.y() < y1 && b.y() + b.height() > y0
                    {
                        picked.push(Item::Comp(c.id));
                    }
                }
                for w in &s.circuit.wires {
                    let (wx0, wx1) = (w.e0.x().min(w.e1.x()), w.e0.x().max(w.e1.x()));
                    let (wy0, wy1) = (w.e0.y().min(w.e1.y()), w.e0.y().max(w.e1.y()));
                    if wx0 < x1 && wx1 > x0 && wy0 < y1 && wy1 > y0 {
                        picked.push(Item::Wire(w.id));
                    }
                }
                s.selection.extend(picked);
            }
            _ => {}
        }
        s.drag_now = None;
    }
    state::notify(editor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use logisim_core::circuit::Kind;
    use logisim_core::data::Value;

    /// Load, reload and unload an external library.
    #[test]
    fn library_load_reload_unload() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../logisim-core/tests/golden/lib/lib0.circ");
        let ed = state::EditorState::new();
        ed.borrow_mut().load_library(&path).unwrap();
        let key = ed.borrow().libraries[0].key.clone();
        let n = ed.borrow().lib_circuits.len();
        assert!(n > 0);
        ed.borrow_mut().reload_library(&key).unwrap();
        assert_eq!(ed.borrow().lib_circuits.len(), n);
        assert!(ed.borrow().unload_message(&key).is_none());
        ed.borrow_mut().unload_libraries(&[key]);
        assert!(ed.borrow().libraries.is_empty());
        assert!(ed.borrow().lib_circuits.is_empty());
    }

    /// `WiringTool`: dragging back along an existing wire from its end shortens it.
    #[test]
    fn wiring_tool_shortens_a_wire() {
        let ed = state::EditorState::new();
        ed.borrow_mut().circuit.add_wire(
            Location::create(100, 100, false),
            Location::create(200, 100, false),
        );
        state::set_tool(&ed, Tool::Wiring);
        press(&ed, 100, 100);
        drag(&ed, 150, 100);
        release(&ed, 150, 100);
        let s = ed.borrow();
        assert_eq!(s.circuit.wires.len(), 1);
        assert_eq!(s.circuit.wires[0].e0, Location::create(150, 100, false));
        assert_eq!(s.circuit.wires[0].e1, Location::create(200, 100, false));
    }

    #[test]
    fn add_tool_places_snapped_and_switches_to_edit() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("AND Gate").unwrap());
        press(&ed, 103, 118);
        release(&ed, 103, 118);
        let s = ed.borrow();
        assert_eq!(s.circuit.components.len(), 1);
        assert_eq!(
            s.circuit.components[0].loc,
            Location::create(100, 120, false)
        );
        assert!(matches!(s.tool, Tool::Edit)); // AppPreferences.ADD_AFTER = "edit"
    }

    /// Two circuits: `inv` (input pin -> NOT -> output pin) used as a subcircuit in `main`.
    #[test]
    fn subcircuit_workflow_edit_place_simulate_view() {
        use logisim_core::circuit::Kind;
        let ed = state::EditorState::new();
        // build `inv` as the current circuit
        assert!(ed.borrow_mut().add_circuit("inv"));
        state::set_tool(&ed, state::tool_for("Pin").unwrap());
        press(&ed, 100, 100);
        {
            let mut s = ed.borrow_mut();
            let mut out_attrs = logisim_core::circuit::PinAttributes::new(true);
            out_attrs.facing = logisim_core::data::Direction::West;
            let out = s
                .circuit
                .add_component(Location::create(300, 100, false), Kind::Pin(out_attrs));
            let _ = out;
            s.circuit.add_component(
                Location::create(200, 100, false),
                Kind::Not(logisim_core::std::gates::NotAttributes::default()),
            );
            s.circuit.add_wire(
                Location::create(100, 100, false),
                Location::create(170, 100, false),
            );
            s.circuit.add_wire(
                Location::create(200, 100, false),
                Location::create(300, 100, false),
            );
        }
        // back to `main`: place an instance and wire its ports to pins
        assert!(ed.borrow_mut().switch_circuit("main"));
        let tool = {
            let mut s = ed.borrow_mut();
            state::subcircuit_tool(&mut s, "inv").unwrap()
        };
        state::set_tool(&ed, tool);
        press(&ed, 500, 300);
        let (inst, ports) = {
            let s = ed.borrow();
            let c = s
                .circuit
                .components
                .iter()
                .find(|c| matches!(c.kind, Kind::Subcircuit(_)))
                .unwrap();
            (c.id, c.ports())
        };
        assert_eq!(ports.len(), 2);
        {
            let mut s = ed.borrow_mut();
            let (pin_in, pin_out) = (
                s.circuit.add_component(
                    Location::create(100, ports[0].loc.y(), false),
                    Kind::Pin(logisim_core::circuit::PinAttributes::new(false)),
                ),
                s.circuit.add_component(
                    Location::create(900, ports[1].loc.y(), false),
                    Kind::Pin(logisim_core::circuit::PinAttributes::new(true)),
                ),
            );
            let _ = (pin_in, pin_out);
            s.circuit
                .add_wire(Location::create(100, ports[0].loc.y(), false), ports[0].loc);
            s.circuit
                .add_wire(ports[1].loc, Location::create(900, ports[1].loc.y(), false));
        }
        state::notify(&ed);
        // the NOT inverts the (0) input
        let out_loc = Location::create(900, ports[1].loc.y(), false);
        assert_eq!(ed.borrow().sim.value_at(out_loc), Value::TRUE);
        // view the substate: Poke on the instance descends, Up returns
        state::set_tool(&ed, Tool::Poke);
        press(&ed, 500 - 10, 300 - 10);
        assert_eq!(ed.borrow().view, vec![inst]);
        assert!(ed.borrow().view_target().is_some());
        // tool tips come from the viewed circuit, under zoom (pixel / zoom, then snapped)
        // QUIRK (kept): the east-facing input pin's port is on the exclusive right edge of its
        // bounds, so `getAllContaining` misses it and no tool tip shows (as in Java)
        assert_eq!(tool_tip_at(&ed.borrow(), 200, 203, 2.0), None);
        assert_eq!(
            tool_tip_at(&ed.borrow(), 448, 152, 1.5).as_deref(),
            Some("Add an output pin")
        );
        state::state_up(&ed);
        assert!(ed.borrow().view.is_empty());
        // in `main`: the instance body shows the circuit name (`CircuitFeature`), its ports (pins
        // without labels) show nothing
        assert_eq!(
            tool_tip_at(&ed.borrow(), 500 - 10, 300 - 10, 1.0).as_deref(),
            Some("inv")
        );
        assert_eq!(
            tool_tip_at(&ed.borrow(), ports[0].loc.x(), ports[0].loc.y(), 1.0),
            None
        );
        assert_eq!(tool_tip_at(&ed.borrow(), 100, ports[0].loc.y(), 1.0), None);
        // the circuit list survives a save/load round trip
        let project = logisim_core::file::Project {
            circuits: ed.borrow().project_circuits(),
            libraries: vec![],
            lib_circuits: vec![],
            main: "main".into(),
            skipped: vec![],
            options: Default::default(),
        };
        let back = logisim_core::file::read(&logisim_core::file::write(&project)).unwrap();
        assert_eq!(back.circuits.len(), 2);
    }

    #[test]
    fn poke_toggles_input_pin() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("Pin").unwrap());
        press(&ed, 200, 200);
        state::set_tool(&ed, Tool::Poke);
        let id = ed.borrow().circuit.components[0].id;
        let intended = |ed: &state::Shared| ed.borrow().sim.pin_state(id).unwrap().intended;
        assert_eq!(intended(&ed), Value::FALSE);
        press(&ed, 190, 200);
        assert_eq!(intended(&ed), Value::TRUE);
        press(&ed, 190, 200);
        assert_eq!(intended(&ed), Value::FALSE);
    }

    #[test]
    fn typing_into_a_wide_hex_pin() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("Pin").unwrap());
        press(&ed, 200, 200);
        let id = ed.borrow().circuit.components[0].id;
        state::set_attr(&ed, id, "width", "16").unwrap(); // NewPins: width > 8 selects hex
        state::set_tool(&ed, Tool::Poke);
        let b = ed.borrow().circuit.component(id).unwrap().bounds();
        let intended = |ed: &state::Shared| ed.borrow().sim.pin_state(id).unwrap().intended;
        // a click on the lowest digit counts it up (ones are all-or-nothing per digit)
        press(&ed, b.x() + b.width() - 25, b.y() + b.height() / 2);
        assert_eq!(intended(&ed).to_long_value(), 1);
        assert!(state::pin_poker_key(&ed, 'f')); // caret was on digit 0
        assert_eq!(intended(&ed).to_long_value(), 0xf);
        assert!(state::pin_poker_key(&ed, '1')); // caret wrapped to the top digit
        assert_eq!(intended(&ed).to_long_value(), 0x100f);
        assert!(!state::pin_poker_key(&ed, 'g'));
    }

    #[test]
    fn joystick_follows_the_mouse_and_recentres() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("Joystick").unwrap());
        press(&ed, 300, 200);
        state::set_tool(&ed, Tool::Poke);
        let x_out = Location::create(300, 200, true);
        let value = |ed: &state::Shared| ed.borrow().sim.value_at(x_out);
        // centre of the stick is (loc.x - 15, loc.y + 5)
        press(&ed, 285 + 10, 205);
        // 4 bits: (10 + 14) * 15 / 29 + 1 = 13
        assert_eq!(value(&ed).to_long_value(), 13);
        drag(&ed, 285 - 14, 205);
        assert_eq!(value(&ed).to_long_value(), 1); // (0 * 15 / 29) + 1
        release(&ed, 285 - 14, 205);
        // back at the centre: (14 * 15 / 29) + 1 = 8
        assert_eq!(value(&ed).to_long_value(), 8);
    }

    #[test]
    fn moving_a_gate_keeps_its_wires_connected() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("NOT Gate").unwrap());
        press(&ed, 200, 200);
        let (inp, out) = {
            let s = ed.borrow();
            let g = &s.circuit.components[0];
            let ps = g.ports();
            (ps[1].loc, ps[0].loc)
        };
        {
            let mut s = ed.borrow_mut();
            s.circuit
                .add_wire(Location::create(inp.x() - 50, inp.y(), false), inp);
            s.circuit
                .add_wire(out, Location::create(out.x() + 50, out.y(), false));
        }
        // Edit tool: press on the gate body, drag it down by 40, release.
        press(&ed, inp.x() + 15, inp.y());
        drag(&ed, inp.x() + 15, inp.y() + 40);
        release(&ed, inp.x() + 15, inp.y() + 40);
        let s = ed.borrow();
        let g = &s.circuit.components[0];
        let ps = g.ports();
        assert_eq!(ps[1].loc, Location::create(inp.x(), inp.y() + 40, false));
        // every port of the gate still touches a wire
        for p in &ps {
            assert!(
                s.circuit
                    .wires
                    .iter()
                    .any(|w| w.e0 == p.loc || w.e1 == p.loc),
                "no wire at {}",
                p.loc
            );
        }
        // and the far ends of the old wires did not move
        assert!(s
            .circuit
            .wires
            .iter()
            .any(|w| w.e0.x() == inp.x() - 50 || w.e1.x() == inp.x() - 50));
    }

    #[test]
    fn edit_tool_moves_and_deletes_selection() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("NOT Gate").unwrap());
        press(&ed, 100, 100);
        // Edit tool: press on the gate body, drag by (+30, +20), release.
        press(&ed, 85, 100);
        drag(&ed, 115, 120);
        release(&ed, 115, 120);
        assert_eq!(
            ed.borrow().circuit.components[0].loc,
            Location::create(130, 120, false)
        );
        assert_eq!(ed.borrow().selection.len(), 1);
        state::delete_selection(&ed);
        assert!(ed.borrow().circuit.components.is_empty());
    }

    #[test]
    fn undo_redo_and_attribute_edit() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("AND Gate").unwrap());
        press(&ed, 200, 200);
        assert_eq!(ed.borrow().circuit.components.len(), 1);
        let id = ed.borrow().circuit.components[0].id;
        assert!(state::set_attr(&ed, id, "inputs", "3").is_ok());
        assert_eq!(ed.borrow().circuit.components[0].ports().len(), 4);
        assert!(state::set_attr(&ed, id, "inputs", "1").is_err());
        assert_eq!(ed.borrow().undo.len(), 2); // add + successful edit; failed edit cancelled
        assert_eq!(ed.borrow().undo_label(), "Undo Change Attribute");
        state::undo(&ed);
        assert_eq!(ed.borrow().circuit.components[0].ports().len(), 3);
        state::undo(&ed);
        assert!(ed.borrow().circuit.components.is_empty());
        assert_eq!(ed.borrow().undo_label(), "Can\u{2019}t Undo");
        state::redo(&ed);
        state::redo(&ed);
        assert_eq!(ed.borrow().circuit.components[0].ports().len(), 4);
    }

    #[test]
    fn copy_paste_duplicate_cut() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, state::tool_for("AND Gate").unwrap());
        press(&ed, 200, 200);
        state::select_all(&ed);
        state::copy_selection(&ed);
        state::paste(&ed);
        assert_eq!(ed.borrow().circuit.components.len(), 2);
        assert_eq!(
            ed.borrow().circuit.components[1].loc,
            Location::create(210, 210, false)
        );
        assert_eq!(ed.borrow().selection.len(), 1); // the pasted gate
        state::duplicate(&ed);
        assert_eq!(ed.borrow().circuit.components.len(), 3);
        state::cut_selection(&ed);
        assert_eq!(ed.borrow().circuit.components.len(), 2);
        state::undo(&ed);
        assert_eq!(ed.borrow().circuit.components.len(), 3);
    }

    /// Randomized stress test: any sequence of editor operations must neither panic nor leave
    /// the engine inconsistent (the engine asserts its dirty-bus invariants).
    #[test]
    fn random_editor_operations_do_not_panic() {
        let tools = [
            "AND Gate",
            "OR Gate",
            "XOR Gate",
            "NAND Gate",
            "NOR Gate",
            "XNOR Gate",
            "NOT Gate",
            "Pin",
            "Clock",
            "Power",
            "Ground",
            "Constant",
            "Pull Resistor",
            "Splitter",
            "D Flip-Flop",
            "T Flip-Flop",
            "J-K Flip-Flop",
            "S-R Flip-Flop",
            "Multiplexer",
            "Demultiplexer",
            "Decoder",
            "Register",
        ];
        let attr_pool = [
            ("facing", ["east", "north", "west", "south"]),
            ("inputs", ["2", "3", "5", "64"]),
            ("width", ["1", "2", "4", "8"]),
            ("select", ["1", "2", "3", "4"]),
            ("size", ["20", "40", "30", "40"]),
            ("selloc", ["bl", "tr", "bl", "tr"]),
            ("enable", ["true", "false", "true", "false"]),
            ("disabled", ["Z", "0", "Z", "0"]),
            ("fanout", ["1", "2", "4", "7"]),
            ("incoming", ["1", "3", "5", "9"]),
            ("trigger", ["rising", "falling", "high", "low"]),
            ("appear", ["left", "right", "center", "legacy"]),
            ("value", ["0x0", "0x5", "0xff", "3"]),
            ("type", ["input", "output", "input", "output"]),
            ("size", ["20", "30", "50", "70"]),
            ("negate0", ["true", "false", "true", "false"]),
        ];
        for seed in 1..=std::env::var("STRESS_SEEDS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(6u64)
        {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut rnd = move |n: u64| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x % n
            };
            let ed = state::EditorState::new();
            for _ in 0..std::env::var("STRESS_STEPS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(300)
            {
                let (px, py) = (rnd(500) as i32, rnd(400) as i32);
                let op = rnd(12);
                if std::env::var("STRESS_TRACE").is_ok() {
                    eprintln!(
                        "seed {seed} op {op} at ({px},{py}) comps={} wires={}",
                        ed.borrow().circuit.components.len(),
                        ed.borrow().circuit.wires.len()
                    );
                }
                match op {
                    #[allow(clippy::manual_range_patterns)]
                    0 | 1 | 2 => {
                        let name = tools[rnd(tools.len() as u64) as usize];
                        state::set_tool(&ed, state::tool_for(name).unwrap());
                        press(&ed, px, py);
                        release(&ed, px, py);
                    }
                    3 => {
                        state::set_tool(&ed, Tool::Wiring);
                        press(&ed, px, py);
                        let (qx, qy) = (px + rnd(200) as i32 - 100, py + rnd(200) as i32 - 100);
                        drag(&ed, qx, qy);
                        release(&ed, qx, qy);
                    }
                    4 | 5 => {
                        state::set_tool(&ed, Tool::Edit);
                        press(&ed, px, py);
                        drag(&ed, px + rnd(80) as i32 - 40, py + rnd(80) as i32 - 40);
                        release(&ed, px, py);
                    }
                    6 => {
                        state::set_tool(&ed, Tool::Poke);
                        press(&ed, px, py);
                    }
                    7 => state::delete_selection(&ed),
                    8 => {
                        if rnd(2) == 0 {
                            state::undo(&ed)
                        } else {
                            state::redo(&ed)
                        }
                    }
                    9 => {
                        let id = ed
                            .borrow()
                            .circuit
                            .components
                            .iter()
                            .map(|c| c.id)
                            .nth(rnd(6) as usize);
                        if let Some(id) = id {
                            let (name, vals) = &attr_pool[rnd(attr_pool.len() as u64) as usize];
                            let _ = state::set_attr(&ed, id, name, vals[rnd(4) as usize]);
                        }
                    }
                    10 if ed.borrow().circuit.components.len() < 40 => {
                        state::select_all(&ed);
                        match rnd(3) {
                            0 => state::copy_selection(&ed),
                            1 => state::duplicate(&ed),
                            _ => state::cut_selection(&ed),
                        }
                        state::paste(&ed);
                    }
                    _ => {
                        state::tick_half(&ed);
                    }
                }
                // Painting must also be safe for whatever the editor now holds.
                let s = ed.borrow();
                let surf = cairo::ImageSurface::create(cairo::Format::Rgb24, 600, 500).unwrap();
                let cr = cairo::Context::new(&surf).unwrap();
                paint_editor(&cr, &s);
            }
        }
    }

    #[test]
    fn wiring_tool_draws_an_l_shape() {
        let ed = state::EditorState::new();
        state::set_tool(&ed, Tool::Wiring);
        press(&ed, 100, 100);
        drag(&ed, 160, 112);
        release(&ed, 160, 112);
        let s = ed.borrow();
        // horizontal first (x changed first), then vertical: (100,100)-(160,100)-(160,110)
        assert_eq!(s.circuit.wires.len(), 2);
        assert_eq!(s.circuit.wires[0].e1, Location::create(160, 100, false));
        assert_eq!(s.circuit.wires[1].e1, Location::create(160, 110, false));
        let _ = Kind::Not(Default::default());
    }

    #[test]
    fn wire_direction_follows_first_move() {
        let start = Location::create(100, 100, false);
        let mut cur = start;
        let mut dir = 0;
        wire_move(start, &mut cur, &mut dir, 150, 100);
        assert_eq!(dir, WIRE_HORIZONTAL);
        wire_move(start, &mut cur, &mut dir, 150, 160);
        assert_eq!(dir, WIRE_HORIZONTAL); // stays horizontal-first: L bends at x=150
        wire_move(start, &mut cur, &mut dir, 100, 160);
        assert_eq!(dir, WIRE_VERTICAL);
        wire_move(start, &mut cur, &mut dir, 100, 100);
        assert_eq!(dir, 0);
    }
}

/// `MenuTool.mousePressed`: a popup for the component under the pointer (or for the selection).
fn show_component_menu(editor: &Shared, area: &gtk::DrawingArea, px: (f64, f64), at: Location) {
    let Some(menu) = build_component_menu(editor, at) else {
        return;
    };
    state::notify(editor);
    let pop = gtk::PopoverMenu::from_model(Some(&menu));
    pop.set_parent(area);
    pop.set_has_arrow(false);
    pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(
        px.0 as i32,
        px.1 as i32,
        1,
        1,
    )));
    pop.connect_closed(|p| {
        let p = p.clone();
        gtk::glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}

/// `SubcircuitFactory.configureMenu`
fn view_item(name: &str, id: u32) -> gtk::gio::MenuItem {
    let text = logisim_core::library::circuit_strings().fmt("subcircuitViewItem", &[&name]);
    let item = gtk::gio::MenuItem::new(Some(&text), None);
    item.set_action_and_target_value(Some("win.view-subcircuit"), Some(&id.to_variant()));
    item
}

/// `MemMenu.configureMenu`
fn memory_items(menu: &gtk::gio::Menu) {
    use logisim_core::library::STD;
    menu.append(Some(&STD.get("ramEditMenuItem")), Some("win.edit-contents"));
    menu.append(
        Some(&STD.get("ramClearMenuItem")),
        Some("win.clear-contents"),
    );
    menu.append(Some(&STD.get("ramLoadMenuItem")), Some("win.load-image"));
    menu.append(Some(&STD.get("ramSaveMenuItem")), Some("win.save-image"));
}

/// The `MenuTool` popup model for the point (also selects the clicked component).
fn build_component_menu(editor: &Shared, at: Location) -> Option<gtk::gio::Menu> {
    use gtk::gio;
    use logisim_core::circuit::Kind;
    use logisim_core::library::TOOLS;
    let menu = gio::Menu::new();
    {
        let mut s = editor.borrow_mut();
        if !s.view.is_empty() {
            // a viewed substate: only the memory items and "view" (nothing that edits)
            let (id, kind) = s.vc().component_at(at).map(|c| (c.id, c.kind.clone()))?;
            match kind {
                Kind::Ram(_) | Kind::Rom(_) => {
                    s.selection.clear();
                    s.selection.insert(Item::Comp(id));
                    memory_items(&menu);
                }
                Kind::Subcircuit(a) => menu.append_item(&view_item(&a.name, id)),
                _ => return None,
            }
            return Some(menu);
        }
        let in_sel: Vec<u32> = s
            .selection
            .iter()
            .filter_map(|i| match i {
                Item::Comp(id) => Some(*id),
                Item::Wire(_) => None,
            })
            .filter(|id| s.circuit.component(*id).is_some_and(|c| c.contains(at)))
            .collect();
        let multi = s.selection.len() > 1 && !in_sel.is_empty();
        if multi {
            menu.append(Some(&TOOLS.get("selDeleteItem")), Some("win.delete"));
            menu.append(Some(&TOOLS.get("selCutItem")), Some("win.cut"));
            menu.append(Some(&TOOLS.get("selCopyItem")), Some("win.copy"));
        } else {
            let hit = in_sel
                .first()
                .copied()
                .or_else(|| s.circuit.component_at(at).map(|c| c.id));
            let id = hit?;
            // the clicked component becomes the selection (the menu actions use it)
            if !(s.selection.len() == 1 && s.selection.contains(&Item::Comp(id))) {
                s.selection.clear();
                s.selection.insert(Item::Comp(id));
            }
            let kind = s.circuit.component(id).map(|c| c.kind.clone());
            menu.append(Some(&TOOLS.get("compDeleteItem")), Some("win.delete"));
            menu.append(
                Some(&TOOLS.get("compShowAttrItem")),
                Some("win.show-attributes"),
            );
            match kind {
                Some(Kind::Ram(_) | Kind::Rom(_)) => {
                    memory_items(&menu);
                }
                Some(Kind::Subcircuit(a)) => {
                    // `SubcircuitFactory.configureMenu`
                    menu.append_item(&view_item(&a.name, id));
                }
                _ => {}
            }
        }
    }
    Some(menu)
}

#[cfg(test)]
mod popup_tests {
    use super::*;
    use logisim_core::circuit::Kind;

    #[test]
    fn a_circuit_cannot_be_put_inside_itself() {
        let ed = state::EditorState::new();
        let mut s = ed.borrow_mut();
        s.add_circuit("inner");
        s.switch_circuit("main");
        let Some(Tool::Add(inner)) = state::subcircuit_tool(&mut s, "inner") else {
            panic!("no tool");
        };
        assert!(s.can_add(&inner.kind));
        s.circuit.add_component(
            logisim_core::data::Location::create(300, 300, false),
            inner.kind.clone(),
        );
        // the tool for "main" was picked while another circuit was shown
        s.switch_circuit("inner");
        assert!(!s.can_add(&inner.kind));
        let Some(Tool::Add(main)) = state::subcircuit_tool(&mut s, "main") else {
            panic!("no tool");
        };
        assert!(!s.can_add(&main.kind));
    }

    #[test]
    fn ram_in_a_viewed_substate_can_be_edited_and_keeps_it() {
        use logisim_core::data::Location;
        let ed = state::EditorState::new();
        let ram = {
            let mut s = ed.borrow_mut();
            s.add_circuit("ram_module");
            let a = logisim_core::std::ram::MemAttributes::new_ram();
            let ram = s
                .circuit
                .add_component(Location::create(100, 100, false), Kind::Ram(a));
            s.switch_circuit("main");
            let Some(Tool::Add(spec)) = state::subcircuit_tool(&mut s, "ram_module") else {
                panic!("no tool");
            };
            s.circuit
                .add_component(Location::create(300, 300, false), spec.kind);
            ram
        };
        state::notify(&ed);
        let sub = ed.borrow().circuit.components[0].id;
        assert!(ed.borrow_mut().state_down(sub));
        crate::memory_ui::edit_contents_with(&ed, ram, |m| m.set(7, 0x42));
        state::state_up(&ed);
        assert!(ed.borrow_mut().switch_circuit("ram_module"));
        assert!(ed.borrow_mut().switch_circuit("main"));
        state::notify(&ed);
        assert!(ed.borrow_mut().state_down(sub));
        let got = crate::memory_ui::read_contents(&ed, ram).unwrap().get(7);
        assert_eq!(got, 0x42);
    }

    fn labels(m: &gtk::gio::Menu) -> Vec<String> {
        (0..m.n_items())
            .filter_map(|i| m.item_attribute_value(i, "label", None))
            .filter_map(|v| v.get::<String>())
            .collect()
    }

    fn paint_png(ed: &Shared, path: &str) {
        let s = ed.borrow();
        let surf = cairo::ImageSurface::create(cairo::Format::Rgb24, 700, 500).unwrap();
        let cr = cairo::Context::new(&surf).unwrap();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().unwrap();
        paint_editor(&cr, &s);
        if let Ok(mut f) = std::fs::File::create(path) {
            let _ = surf.write_to_png(&mut f);
        }
    }

    #[test]
    fn ram_survives_switching_circuits() {
        let ed = state::EditorState::new();
        let ram = {
            let mut s = ed.borrow_mut();
            let a = logisim_core::std::ram::MemAttributes::new_ram();
            s.circuit
                .add_component(Location::create(100, 100, false), Kind::Ram(a))
        };
        state::notify(&ed);
        crate::memory_ui::edit_contents_with(&ed, ram, |m| m.set(7, 0x42));
        let read = |ed: &Shared| crate::memory_ui::read_contents(ed, ram).unwrap().get(7);
        let main = ed.borrow().circuit.name.clone();
        assert_eq!(read(&ed), 0x42);
        assert!(ed.borrow_mut().add_circuit("other"));
        state::notify(&ed);
        assert!(ed.borrow_mut().switch_circuit(&main));
        state::notify(&ed);
        assert_eq!(read(&ed), 0x42);
        assert!(ed.borrow_mut().switch_circuit("other"));
        assert!(ed.borrow_mut().remove_circuit());
        state::notify(&ed);
        assert_eq!(read(&ed), 0x42);
    }

    #[test]
    fn poke_tool_edits_ram_cells() {
        use crate::memory_ui::{poke_key, MemKey};
        let ed = state::EditorState::new();
        let ram = {
            let mut s = ed.borrow_mut();
            let a = logisim_core::std::ram::MemAttributes::new_ram();
            s.circuit
                .add_component(Location::create(100, 100, false), Kind::Ram(a))
        };
        state::set_tool(&ed, Tool::Poke);
        paint_png(&ed, "/tmp/claude-1000/poke_before.png"); // computes the display parameters
        let cell = |ed: &Shared, addr: i64| {
            let s = ed.borrow();
            let b = s.circuit.component(ram).unwrap().bounds();
            let st = s.sim.mem_state(ram).expect("state");
            let c = st.data_bounds(addr, b, 24);
            Location::create(c.x() + c.width() / 2, c.y() + c.height() / 2, false)
        };
        let get = |ed: &Shared, addr: i64| ed.borrow().sim.ram_contents(ram).unwrap().get(addr);
        state::poke(&ed, cell(&ed, 3));
        assert!(poke_key(&ed, MemKey::Char('a', false)));
        assert!(poke_key(&ed, MemKey::Char('5', false)));
        assert_eq!(get(&ed, 3), 0xa5);
        assert!(poke_key(&ed, MemKey::Right)); // cursor to 4, typing starts afresh
        assert!(poke_key(&ed, MemKey::Char('7', false)));
        assert_eq!(get(&ed, 4), 7);
        assert!(poke_key(&ed, MemKey::Char(' ', false))); // space: next cell
        assert!(poke_key(&ed, MemKey::Char('f', false)));
        assert_eq!(get(&ed, 5), 0xf);
        assert!(poke_key(&ed, MemKey::Char('\u{8}', false))); // backspace: previous cell
        assert!(poke_key(&ed, MemKey::Char('\u{7f}', false))); // delete: clears it
        assert_eq!(get(&ed, 4), 0);
        assert!(!poke_key(&ed, MemKey::Char('g', false))); // not handled
        paint_png(&ed, "/tmp/claude-1000/poke_after.png");
        // a click outside the cells scrolls instead (`AddrPoker`)
        let b = ed.borrow().circuit.component(ram).unwrap().bounds();
        state::poke(&ed, Location::create(b.x() + 2, b.y() + 2, false));
        assert!(ed.borrow().mem_poker.is_some_and(|p| p.data.is_none()));
        let before = ed.borrow().sim.mem_state(ram).unwrap().scroll();
        assert!(poke_key(&ed, MemKey::Char('1', false)));
        assert_ne!(ed.borrow().sim.mem_state(ram).unwrap().scroll(), before);
    }

    #[test]
    fn rom_popup_has_the_memory_items() {
        let ed = state::EditorState::new();
        let rom = {
            let mut s = ed.borrow_mut();
            let a = logisim_core::std::ram::MemAttributes::new_rom();
            s.circuit
                .add_component(Location::create(500, 500, false), Kind::Rom(a))
        };
        let at = {
            let s = ed.borrow();
            let b = s.circuit.component(rom).unwrap().bounds();
            Location::create(b.x() + b.width() / 2, b.y() + b.height() / 2, false)
        };
        let m = build_component_menu(&ed, at).expect("menu");
        let l = labels(&m);
        assert!(l.iter().any(|t| t.starts_with("Edit Contents")), "{l:?}");
        assert!(l.iter().any(|t| t == "Delete"), "{l:?}");
        assert!(build_component_menu(&ed, Location::create(5000, 5000, false)).is_none());
    }
}
