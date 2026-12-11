//! Port of `circuit.SubcircuitFactory` / `circuit.CircuitAttributes` (instance side): the
//! component that stands for another circuit. Ports, bounds and pin ids are a snapshot of the
//! circuit's appearance (`computePorts`), refreshed by `Project::refresh_subcircuits`.

use crate::appearance::{Shape, SubInfo};
use crate::data::{Bounds, Direction, Location};
use crate::gfx::{
    Color, Font, GeneralPath, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE, V_BOTTOM, V_CENTER,
    V_TOP,
};
use crate::std::gates::PaintInfo;

#[derive(Clone, Debug, PartialEq)]
pub struct SubAttributes {
    /// The circuit's name (also the component's factory name).
    pub name: String,
    /// Key of the external library file the circuit lives in (`None` = this project).
    pub lib: Option<String>,
    pub facing: Direction,
    pub label: String,
    pub label_loc: Direction,
    pub label_font: Option<String>,
    pub label_visible: bool,
    pub info: SubInfo,
}

impl SubAttributes {
    /// `new CircuitAttributes(source)` (facing = the appearance anchor's facing).
    pub fn new(name: &str, info: SubInfo) -> SubAttributes {
        SubAttributes {
            name: name.to_string(),
            lib: None,
            facing: info.default_facing.unwrap_or(Direction::East),
            label: String::new(),
            label_loc: Direction::North,
            label_font: None,
            label_visible: true,
            info,
        }
    }
}

pub fn offset_bounds(a: &SubAttributes) -> Bounds {
    a.info.bounds.unwrap_or_else(|| Bounds::create(0, 0, 0, 0))
}

/// `SubcircuitFactory.configureLabel`
pub fn label_field(a: &SubAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() || !a.label_visible {
        return None;
    }
    let bds = offset_bounds(a).translate(loc.x(), loc.y());
    let mut x = bds.x() + bds.width() / 2;
    let mut y = bds.y() + bds.height() / 2;
    let mut ha = H_CENTER;
    let mut va = V_CENTER;
    match a.label_loc {
        Direction::East => {
            x = bds.x() + bds.width() + 2;
            ha = H_LEFT;
        }
        Direction::West => {
            x = bds.x() - 2;
            ha = H_RIGHT;
        }
        Direction::South => {
            y = bds.y() + bds.height() + 2;
            va = V_TOP;
        }
        Direction::North => {
            y = bds.y() - 2;
            va = V_BASELINE;
        }
    }
    let _ = V_BOTTOM;
    Some((a.label.clone(), x, y, ha, va))
}

/// `SubcircuitFactory.paintInstance`: the appearance shapes, then the ports.
pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &SubAttributes) {
    let (x, y) = (info.loc.x(), info.loc.y());
    let default_facing = a.info.default_facing.unwrap_or(Direction::East);
    let anchor = a
        .info
        .anchor
        .unwrap_or_else(|| Location::create(0, 0, true));
    g.save();
    g.translate(f64::from(x), f64::from(y));
    if a.facing != default_facing {
        g.rotate(default_facing.to_radians() - a.facing.to_radians());
    }
    g.translate(-f64::from(anchor.x()), -f64::from(anchor.y()));
    let comp = info.component_color;
    for s in &a.info.shapes {
        g.save();
        match s {
            Shape::Rect {
                x,
                y,
                w,
                h,
                stroke,
                fill,
                ..
            } => {
                g.set_color(comp);
                if *fill {
                    g.fill_rect(*x, *y, *w, *h);
                } else {
                    g.set_stroke_width(f64::from(*stroke));
                    g.draw_rect(*x, *y, *w, *h);
                }
            }
            Shape::Notch { e0, e1, ct } => {
                g.set_color(Color::from_rgb(0x808080));
                g.set_stroke_width(2.0);
                let mut p = GeneralPath::new();
                p.move_to(f64::from(e0.x()), f64::from(e0.y()));
                // a quadratic through the control point: `Curve(e0, e1, ct)` bulges to `ct`
                p.quad_to(
                    f64::from(2 * ct.x() - (e0.x() + e1.x()) / 2),
                    f64::from(2 * ct.y() - (e0.y() + e1.y()) / 2),
                    f64::from(e1.x()),
                    f64::from(e1.y()),
                );
                g.draw_path(&p);
            }
            Shape::Text {
                x,
                y,
                text,
                halign,
                inverse,
                name_font,
            } => {
                g.set_color(if *inverse { Color::WHITE } else { comp });
                g.set_font(if *name_font {
                    Font {
                        family: "SansSerif",
                        bold: true,
                        size: 12,
                    }
                } else {
                    Font::MONOSPACED_12
                });
                let h = match halign {
                    -1 => H_LEFT,
                    1 => H_RIGHT,
                    _ => H_CENTER,
                };
                g.draw_text(text, *x, *y, h, V_BASELINE);
            }
            Shape::Svg(sv) => paint_svg(g, sv),
            Shape::ClockMark { x, y } => {
                g.set_color(comp);
                g.set_stroke_width(2.0);
                g.draw_polyline(&[x + 1, x + 8, x + 1], &[y - 4, *y, y + 4]);
            }
        }
        g.restore();
    }
    g.restore();
    if !info.ghost {
        let offs: Vec<Location> = a.info.ports.iter().map(|p| p.0).collect();
        crate::std::gates::draw_ports(g, info, &offs);
    }
}

/// `AbstractCanvasObject.setForFill` / `setForStroke` + the shapes' `draw` of `draw.shapes`.
fn paint_svg(g: &mut dyn Graphics, sv: &crate::appearance::SvgShape) {
    use crate::appearance::{PaintType, SvgKind, SvgVAlign};
    let fill_on =
        |sv: &crate::appearance::SvgShape| sv.paint != PaintType::Stroke && sv.fill_color.a() != 0;
    let stroke_on = |sv: &crate::appearance::SvgShape| {
        sv.paint != PaintType::Fill && sv.stroke_width > 0 && sv.stroke_color.a() != 0
    };
    match &sv.kind {
        SvgKind::Rect { x, y, w, h, rx } => {
            let diam = rx.map(|r| 2 * r);
            if fill_on(sv) {
                g.set_color(sv.fill_color);
                match diam {
                    Some(d) => g.fill_round_rect(*x, *y, *w, *h, d, d),
                    None => g.fill_rect(*x, *y, *w, *h),
                }
            }
            if stroke_on(sv) {
                g.set_color(sv.stroke_color);
                g.set_stroke_width(f64::from(sv.stroke_width));
                match diam {
                    Some(d) => g.draw_round_rect(*x, *y, *w, *h, d, d),
                    None => g.draw_rect(*x, *y, *w, *h),
                }
            }
        }
        SvgKind::Oval { x, y, w, h } => {
            if fill_on(sv) {
                g.set_color(sv.fill_color);
                g.fill_oval(*x, *y, *w, *h);
            }
            if stroke_on(sv) {
                g.set_color(sv.stroke_color);
                g.set_stroke_width(f64::from(sv.stroke_width));
                g.draw_oval(*x, *y, *w, *h);
            }
        }
        SvgKind::Line { x0, y0, x1, y1 } => {
            if sv.stroke_width > 0 && sv.stroke_color.a() != 0 {
                g.set_color(sv.stroke_color);
                g.set_stroke_width(f64::from(sv.stroke_width));
                g.draw_line(*x0, *y0, *x1, *y1);
            }
        }
        SvgKind::Curve { p0, ctrl, p2 } => {
            let mut p = GeneralPath::new();
            p.move_to(f64::from(p0.0), f64::from(p0.1));
            p.quad_to(
                f64::from(ctrl.0),
                f64::from(ctrl.1),
                f64::from(p2.0),
                f64::from(p2.1),
            );
            if fill_on(sv) {
                g.set_color(sv.fill_color);
                g.fill_path(&p);
            }
            if stroke_on(sv) {
                g.set_color(sv.stroke_color);
                g.set_stroke_width(f64::from(sv.stroke_width));
                g.draw_path(&p);
            }
        }
        SvgKind::Poly { xs, ys, closed } => {
            if *closed && fill_on(sv) {
                g.set_color(sv.fill_color);
                g.fill_polygon(xs, ys);
            }
            if stroke_on(sv) {
                g.set_color(sv.stroke_color);
                g.set_stroke_width(f64::from(sv.stroke_width));
                if *closed {
                    g.draw_polygon(xs, ys);
                } else {
                    g.draw_polyline(xs, ys);
                }
            }
        }
        SvgKind::Text {
            x,
            y,
            text,
            font,
            halign,
            valign,
        } => {
            // `Text.paint` -> `EditableLabel.paint`: the base line follows the vertical
            // alignment (ascent/descent of the font).
            g.set_font(*font);
            g.set_color(sv.fill_color);
            let asc = g.font_ascent();
            let desc = g.font_height() - asc;
            let base = match valign {
                SvgVAlign::Top => *y + asc,
                SvgVAlign::Middle => *y + ((asc - desc) as f32 / 2.0).floor() as i32,
                SvgVAlign::Baseline => *y,
                SvgVAlign::Bottom => *y - desc,
            };
            let h = match halign {
                -1 => H_LEFT,
                1 => H_RIGHT,
                _ => H_CENTER,
            };
            g.draw_text(text, *x, base, h, V_BASELINE);
        }
    }
}

/// `SubcircuitFactory.contains` after the bounds test: the point must also be on a shape of the
/// appearance (`CircuitAppearance.contains`), so clicks pass through its empty areas. `rel` is
/// relative to the component's location.
pub fn contains(a: &SubAttributes, rel: Location) -> bool {
    let default_facing = a.info.default_facing.unwrap_or(Direction::East);
    let q = if a.facing == default_facing {
        rel
    } else {
        rel.rotate(a.facing, default_facing, 0, 0)
    };
    let q = match a.info.anchor {
        Some(an) => Location::create(q.x() + an.x(), q.y() + an.y(), false),
        None => q,
    };
    a.info
        .shapes
        .iter()
        .any(|s| crate::appearance::shape_contains(s, q))
}
