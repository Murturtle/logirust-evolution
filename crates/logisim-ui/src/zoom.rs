//! Port of `BasicZoomModel` + `ZoomControl` (steps from `Frame.buildZoomSteps`).

use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::rc::Rc;

/// `Frame.buildZoomSteps()`: (maxZoom, step) pairs 50/5, 200/10, 1000/20, in percent.
pub fn build_zoom_steps() -> Vec<f64> {
    let config = [(50.0, 5.0), (200.0, 10.0), (1000.0, 20.0)];
    let mut steps = Vec::new();
    let mut zoom = 0.0;
    for (max, step) in config {
        while zoom < max {
            zoom += step;
            steps.push(zoom);
        }
    }
    steps
}

pub struct ZoomModel {
    steps: Vec<f64>,
    /// Zoom factor (1.0 = 100%).
    pub zoom: f64,
    pub show_grid: bool,
    #[allow(clippy::type_complexity)]
    listeners: Vec<Box<dyn Fn(&ZoomModel)>>,
}

impl ZoomModel {
    pub fn new(zoom: f64, show_grid: bool) -> Rc<RefCell<ZoomModel>> {
        Rc::new(RefCell::new(ZoomModel {
            steps: build_zoom_steps(),
            zoom,
            show_grid,
            listeners: Vec::new(),
        }))
    }

    pub fn steps(&self) -> &[f64] {
        &self.steps
    }

    pub fn connect_changed(&mut self, f: impl Fn(&ZoomModel) + 'static) {
        self.listeners.push(Box::new(f));
    }
}

/// Mutating helpers that notify listeners after releasing the borrow.
pub fn set_zoom(model: &Rc<RefCell<ZoomModel>>, zoom: f64) {
    {
        let mut m = model.borrow_mut();
        let max = m.steps.last().copied().unwrap_or(100.0) / 100.0;
        let min = m.steps.first().copied().unwrap_or(5.0) / 100.0;
        m.zoom = zoom.clamp(min, max);
    }
    notify(model);
}

pub fn set_show_grid(model: &Rc<RefCell<ZoomModel>>, on: bool) {
    model.borrow_mut().show_grid = on;
    notify(model);
}

fn notify(model: &Rc<RefCell<ZoomModel>>) {
    let m = model.borrow();
    for l in &m.listeners {
        l(&m);
    }
}

/// Index of the zoom step closest to the current zoom.
fn nearest_step(m: &ZoomModel) -> usize {
    let pct = m.zoom * 100.0;
    m.steps
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - pct).abs().total_cmp(&(b.1 - pct).abs()))
        .map_or(0, |(i, _)| i)
}

/// The control under the attribute table: [-] 100% [+], slider, grid toggle.
pub fn build_zoom_control(model: &Rc<RefCell<ZoomModel>>) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.set_margin_start(4);
    root.set_margin_end(4);
    root.set_margin_bottom(4);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let minus = gtk::Button::with_label("−");
    let plus = gtk::Button::with_label("+");
    let label = gtk::Label::new(Some("100%"));
    label.set_hexpand(true);
    row.append(&minus);
    row.append(&label);
    row.append(&plus);

    let n = model.borrow().steps().len();
    let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, (n - 1) as f64, 1.0);
    slider.set_draw_value(false);
    let grid = gtk::CheckButton::with_label("Grid");
    grid.set_active(model.borrow().show_grid);

    root.append(&row);
    root.append(&slider);
    root.append(&grid);

    let step_by = |model: &Rc<RefCell<ZoomModel>>, delta: isize| {
        let (idx, steps) = {
            let m = model.borrow();
            (nearest_step(&m) as isize, m.steps().to_vec())
        };
        let ni = (idx + delta).clamp(0, steps.len() as isize - 1) as usize;
        set_zoom(model, steps[ni] / 100.0);
    };
    {
        let m = model.clone();
        minus.connect_clicked(move |_| step_by(&m, -1));
        let m = model.clone();
        plus.connect_clicked(move |_| step_by(&m, 1));
        let m = model.clone();
        slider.connect_value_changed(move |s| {
            let steps = m.borrow().steps().to_vec();
            let i = (s.value().round() as usize).min(steps.len() - 1);
            if (steps[i] / 100.0 - m.borrow().zoom).abs() > 1e-9 {
                set_zoom(&m, steps[i] / 100.0);
            }
        });
        let m = model.clone();
        grid.connect_toggled(move |g| set_show_grid(&m, g.is_active()));
    }
    {
        let label = label.clone();
        let slider = slider.clone();
        model.borrow_mut().connect_changed(move |m| {
            label.set_text(&format!("{}%", (m.zoom * 100.0) as i32));
            slider.set_value(nearest_step(m) as f64);
        });
    }
    let init = nearest_step(&model.borrow());
    slider.set_value(init as f64);
    root
}
