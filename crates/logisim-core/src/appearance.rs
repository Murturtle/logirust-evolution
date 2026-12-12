//! Port of `circuit.appear`: the default (classic / Evolution) and custom circuit appearances,
//! reduced to what the simulation and the subcircuit component need: anchor, port positions,
//! bounds and the shapes to paint.
//!
//! NOTE: `Text` shape bounds (font metrics) are not part of the bounds union; they sit inside the
//! drawn boxes. The FPGA ("holy cross") appearance is not ported (it falls back to Evolution).

use crate::circuit::{Circuit, Kind, PortType};
use crate::data::{BitWidth, Bounds, Direction, Location};

const OFFS: i32 = 50;
/// `DrawAttr.FIXED_FONT_*`
const FIXED_FONT_HEIGHT: i32 = 12;
const FIXED_FONT_CHAR_WIDTH: i32 = 8;
const FIXED_FONT_ASCENT: i32 = 9;
const FIXED_FONT_DESCENT: i32 = 1;

/// `CircuitAttributes.APPEARANCE_ATTR`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearStyle {
    Classic,
    Fpga,
    Evolution,
    Custom,
}

impl AppearStyle {
    pub fn name(self) -> &'static str {
        match self {
            AppearStyle::Classic => "classic",
            AppearStyle::Fpga => "evolution",
            AppearStyle::Evolution => "logisim_evolution",
            AppearStyle::Custom => "custom",
        }
    }
    pub fn parse(s: &str) -> Option<AppearStyle> {
        Some(match s {
            "classic" => AppearStyle::Classic,
            "evolution" => AppearStyle::Fpga,
            "logisim_evolution" => AppearStyle::Evolution,
            "custom" => AppearStyle::Custom,
            _ => return None,
        })
    }
}

/// A pin of a circuit as the appearance builders see it.
#[derive(Clone, Debug)]
pub struct PinInfo {
    pub id: u32,
    pub loc: Location,
    pub output: bool,
    pub facing: Direction,
    pub width: BitWidth,
    pub label: String,
}

impl crate::data::LocationAt for PinInfo {
    fn location(&self) -> Location {
        self.loc
    }
    fn java_hash_code(&self) -> i32 {
        self.id as i32
    }
}

/// A drawable piece of the appearance (absolute coordinates, before anchor/rotation).
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// stroke width, filled, rect
    Rect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        stroke: i32,
        fill: bool,
        gray: bool,
    },
    /// Quadratic "notch" curve of the classic appearance.
    Notch {
        e0: Location,
        e1: Location,
        ct: Location,
    },
    Text {
        x: i32,
        y: i32,
        text: String,
        /// `EditableLabel.LEFT/CENTER/RIGHT` as -1/0/1
        halign: i32,
        inverse: bool,
        name_font: bool,
    },
    ClockMark {
        x: i32,
        y: i32,
    },
    /// A shape of a custom appearance (`draw.shapes` read by `SvgReader`).
    Svg(SvgShape),
}

/// `DrawAttr.PAINT_TYPE`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintType {
    Stroke,
    Fill,
    StrokeFill,
}

/// The geometry of an `<appear>` shape.
#[derive(Clone, Debug, PartialEq)]
pub enum SvgKind {
    Rect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        /// `RoundRectangle` corner radius
        rx: Option<i32>,
    },
    Line {
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
    },
    Oval {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    },
    /// `draw.shapes.Curve`: quadratic from `p0` to `p2` with control point `ctrl`.
    Curve {
        p0: (i32, i32),
        ctrl: (i32, i32),
        p2: (i32, i32),
    },
    Poly {
        xs: Vec<i32>,
        ys: Vec<i32>,
        closed: bool,
    },
    Text {
        x: i32,
        y: i32,
        text: String,
        font: crate::gfx::Font,
        /// -1 left, 0 center, 1 right
        halign: i32,
        /// `EditableLabel.TOP/MIDDLE/BASELINE/BOTTOM`
        valign: SvgVAlign,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvgVAlign {
    Top,
    Middle,
    Baseline,
    Bottom,
}

/// A custom-appearance shape with its paint attributes.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgShape {
    pub kind: SvgKind,
    pub paint: PaintType,
    pub stroke_width: i32,
    pub stroke_color: crate::gfx::Color,
    pub fill_color: crate::gfx::Color,
}

/// A built appearance in absolute (pre-anchor) coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub anchor: Location,
    pub facing: Direction,
    /// Port location and the pin component id.
    pub ports: Vec<(Location, u32)>,
    pub bounds: Bounds,
    pub shapes: Vec<Shape>,
}

fn shape_bounds(s: &Shape) -> Option<Bounds> {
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
            let b = Bounds::create(*x, *y, *w, *h);
            Some(if *stroke < 2 || *fill {
                b
            } else {
                b.expand(stroke / 2)
            })
        }
        Shape::Notch { e0, e1, ct } => {
            // `CurveUtil.getBounds` of the quadratic through e0, ct, e1 (rounded outwards)
            let xs = [e0.x(), e1.x(), ct.x()];
            let ys = [e0.y(), e1.y(), ct.y()];
            let minx = *xs.iter().min().unwrap();
            let maxx = *xs.iter().max().unwrap();
            let miny = *ys.iter().min().unwrap();
            let maxy = *ys.iter().max().unwrap();
            Some(Bounds::create(minx, miny, maxx - minx, maxy - miny))
        }
        Shape::Text { .. } | Shape::ClockMark { .. } | Shape::Svg(_) => None,
    }
}

/// `DefaultAppearance.build`
pub fn build_default(
    pins: &[PinInfo],
    style: AppearStyle,
    fixed_size: bool,
    circuit_name: &str,
) -> Layout {
    match style {
        AppearStyle::Classic => build_classic(pins),
        _ => build_evolution(pins, circuit_name, fixed_size),
    }
}

fn sort_pins(pins: &mut [PinInfo], facing: Direction) {
    if matches!(facing, Direction::North | Direction::South) {
        Location::sort_horizontal(pins);
    } else {
        Location::sort_vertical(pins);
    }
}

fn finish(
    shapes: Vec<Shape>,
    ports: Vec<(Location, u32)>,
    anchor: Location,
    facing: Direction,
) -> Layout {
    // `CircuitAppearance.getBounds(false)`: every shape's bounds plus every port/anchor point
    let mut bounds: Option<Bounds> = None;
    let mut add = |b: Bounds| {
        bounds = Some(match bounds {
            None => b,
            Some(r) => r.add_bounds(b),
        });
    };
    for s in &shapes {
        if let Some(b) = shape_bounds(s) {
            add(b);
        }
    }
    for (l, _) in &ports {
        add(Bounds::create_from_location(*l));
    }
    add(Bounds::create_from_location(anchor));
    Layout {
        anchor,
        facing,
        ports,
        bounds: bounds.unwrap_or_else(|| Bounds::create(0, 0, 0, 0)),
        shapes,
    }
}

// ---- DefaultClassicAppearance ----

fn compute_dimension(max_this: i32, max_others: i32) -> i32 {
    if max_this < 3 {
        30
    } else if max_others == 0 {
        10 * max_this
    } else {
        10 * max_this + 10
    }
}

fn compute_offset(num_facing: i32, num_opposite: i32, max_others: i32) -> i32 {
    let max_this = num_facing.max(num_opposite);
    let max_offs = match max_this {
        0 | 1 => {
            if max_others == 0 {
                15
            } else {
                10
            }
        }
        2 => 10,
        _ => {
            if max_others == 0 {
                5
            } else {
                10
            }
        }
    };
    max_offs + 10 * ((max_this - num_facing) / 2)
}

fn build_classic(pins: &[PinInfo]) -> Layout {
    let mut north = Vec::new();
    let mut south = Vec::new();
    let mut east = Vec::new();
    let mut west = Vec::new();
    for pin in pins {
        match pin.facing.reverse() {
            Direction::North => north.push(pin.clone()),
            Direction::South => south.push(pin.clone()),
            Direction::East => east.push(pin.clone()),
            Direction::West => west.push(pin.clone()),
        }
    }
    sort_pins(&mut north, Direction::North);
    sort_pins(&mut south, Direction::South);
    sort_pins(&mut east, Direction::East);
    sort_pins(&mut west, Direction::West);
    let (nn, ns, ne, nw) = (
        north.len() as i32,
        south.len() as i32,
        east.len() as i32,
        west.len() as i32,
    );
    let max_vert = nn.max(ns);
    let max_horz = ne.max(nw);
    let offs_north = compute_offset(nn, ns, max_horz);
    let offs_south = compute_offset(ns, nn, max_horz);
    let offs_east = compute_offset(ne, nw, max_vert);
    let offs_west = compute_offset(nw, ne, max_vert);
    let width = compute_dimension(max_vert, max_horz);
    let height = compute_dimension(max_horz, max_vert);

    let (ax, ay) = if ne > 0 {
        (width, offs_east)
    } else if nn > 0 {
        (offs_north, 0)
    } else if nw > 0 {
        (0, offs_west)
    } else if ns > 0 {
        (offs_south, height)
    } else {
        (0, 0)
    };
    let rx = ((OFFS + ax) / 10) * 10;
    let ry = ((OFFS + ay) / 10) * 10;
    let e0 = Location::create(rx + (width - 8) / 2, ry + 1, false);
    let e1 = Location::create(rx + (width + 8) / 2, ry + 1, false);
    let ct = Location::create(rx + width / 2, ry + 11, false);
    let mut shapes = vec![
        Shape::Notch { e0, e1, ct },
        Shape::Rect {
            x: rx,
            y: ry,
            w: width,
            h: height,
            stroke: 2,
            fill: false,
            gray: false,
        },
    ];
    let mut ports = Vec::new();
    let mut place = |pins: &[PinInfo], mut x: i32, mut y: i32, dx: i32, dy: i32| {
        for pin in pins {
            ports.push((Location::create(x, y, true), pin.id));
            x += dx;
            y += dy;
        }
    };
    place(&west, rx, ry + offs_west, 0, 10);
    place(&east, rx + width, ry + offs_east, 0, 10);
    place(&north, rx + offs_north, ry, 10, 0);
    place(&south, rx + offs_south, ry + height, 10, 0);
    let _ = &mut shapes;
    finish(
        shapes,
        ports,
        Location::create(rx + ax, ry + ay, true),
        Direction::East,
    )
}

// ---- DefaultEvolutionAppearance ----

fn build_evolution(pins: &[PinInfo], circuit_name: &str, fixed_size: bool) -> Layout {
    let mut east = Vec::new();
    let mut west = Vec::new();
    let mut max_left = 0;
    let mut max_right = 0;
    let title_width = (circuit_name.encode_utf16().count() as i32) * FIXED_FONT_CHAR_WIDTH;
    for pin in pins {
        let label_width = (pin.label.encode_utf16().count() as i32) * FIXED_FONT_CHAR_WIDTH;
        if pin.output {
            if label_width > max_right {
                max_right = label_width;
            }
            east.push(pin.clone());
        } else {
            if label_width > max_left {
                max_left = label_width;
            }
            west.push(pin.clone());
        }
    }
    sort_pins(&mut east, Direction::East);
    sort_pins(&mut west, Direction::West);
    let (ne, nw) = (east.len() as i32, west.len() as i32);
    let max_vert = ne.max(nw);
    let dy = ((FIXED_FONT_HEIGHT + (FIXED_FONT_HEIGHT >> 2) + 5) / 10) * 10;
    let text_width = if fixed_size {
        25 * FIXED_FONT_CHAR_WIDTH
    } else {
        (max_left + max_right + 35).max(title_width + 15)
    };
    let thight = ((FIXED_FONT_HEIGHT + 10) / 10) * 10;
    let width = (text_width / 10) * 10 + 20;
    let height = if max_vert > 0 {
        max_vert * dy + thight
    } else {
        10 + thight
    };
    let sdy = (FIXED_FONT_ASCENT - FIXED_FONT_DESCENT) >> 1;
    let (ax, ay) = if ne > 0 {
        (width, 10)
    } else if nw > 0 {
        (0, 10)
    } else {
        (0, 0)
    };
    let rx = OFFS + (9 - (ax + 9) % 10);
    let ry = OFFS + (9 - (ay + 9) % 10);

    let mut shapes = Vec::new();
    let mut ports = Vec::new();
    let mut place = |pins: &[PinInfo], x: i32, mut y: i32, left: bool| {
        for pin in pins {
            // `Wire.WIDTH_BUS = 4`, `Wire.WIDTH = 3`
            let (offset, height) = if pin.width.width() > 1 {
                (4 >> 1, 4)
            } else {
                (3 >> 1, 3)
            };
            let (ldx, halign) = if left { (15, -1) } else { (-15, 1) };
            if left {
                shapes.push(Shape::Rect {
                    x,
                    y: y - offset,
                    w: 10,
                    h: height,
                    stroke: 1,
                    fill: true,
                    gray: false,
                });
            } else {
                shapes.push(Shape::Rect {
                    x: x - 10,
                    y: y - offset,
                    w: 10,
                    h: height,
                    stroke: 1,
                    fill: true,
                    gray: false,
                });
            }
            ports.push((Location::create(x, y, true), pin.id));
            let mut label = pin.label.clone();
            let max_length = 12;
            if fixed_size && label.encode_utf16().count() > max_length {
                let keep: String = label.chars().take(max_length - 3).collect();
                label = format!("{keep}...");
            }
            shapes.push(Shape::Text {
                x: x + ldx,
                y: y + sdy,
                text: label,
                halign,
                inverse: false,
                name_font: false,
            });
            y += dy;
        }
    };
    place(&west, rx, ry + 10, true);
    place(&east, rx + width, ry + 10, false);
    shapes.push(Shape::Rect {
        x: rx + 10,
        y: ry + height - thight,
        w: width - 20,
        h: thight,
        stroke: 1,
        fill: true,
        gray: false,
    });
    shapes.push(Shape::Rect {
        x: rx + 10,
        y: ry,
        w: width - 20,
        h: height,
        stroke: 2,
        fill: false,
        gray: false,
    });
    let mut label = circuit_name.to_string();
    let max_length = 23;
    if fixed_size && label.encode_utf16().count() > max_length {
        let keep: String = label.chars().take(max_length - 3).collect();
        label = format!("{keep}...");
    }
    shapes.push(Shape::Text {
        x: rx + (width >> 1),
        y: ry + (height - FIXED_FONT_DESCENT - 5),
        text: label,
        halign: 0,
        inverse: true,
        name_font: true,
    });
    finish(
        shapes,
        ports,
        Location::create(rx + ax, ry + ay, true),
        Direction::East,
    )
}

// ---- the circuit-level view ----

/// `Pin` components of a circuit (`CircuitPins.getPins`), in component order.
pub fn circuit_pins(c: &Circuit) -> Vec<PinInfo> {
    c.components
        .iter()
        .filter_map(|k| match &k.kind {
            Kind::Pin(a) => Some(PinInfo {
                id: k.id,
                loc: k.loc,
                output: a.output,
                facing: a.facing,
                width: a.width,
                label: a.label.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// `CircuitAppearance` objects of a circuit (default or custom).
pub fn layout_of(c: &Circuit) -> Layout {
    let pins = circuit_pins(c);
    match (&c.attrs.appearance, &c.attrs.custom) {
        (AppearStyle::Custom, Some(custom)) => custom.to_layout(&pins),
        (style, _) => build_default(&pins, *style, c.attrs.fixed_size, &c.name),
    }
}

/// What a subcircuit instance needs from its circuit: offset bounds, ports (sorted like the
/// `TreeMap<Location, Instance>` of `getPortOffsets`) and the pin ids behind the ports.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SubInfo {
    pub bounds: Option<Bounds>,
    pub ports: Vec<(Location, PortType, BitWidth)>,
    pub pins: Vec<u32>,
    /// `Port.getToolTip()` per port: the pin's label when it is not empty
    /// (`SubcircuitFactory.computePorts`).
    pub tips: Vec<Option<String>>,
    pub default_facing: Option<Direction>,
    /// Shapes (pre-anchor coordinates) and the anchor, for painting.
    pub shapes: Vec<Shape>,
    pub anchor: Option<Location>,
}

/// `SubcircuitFactory.computePorts` + `getOffsetBounds` for an instance facing `facing`.
pub fn sub_info(c: &Circuit, facing: Direction) -> SubInfo {
    let layout = layout_of(c);
    let pins = circuit_pins(c);
    let default_facing = layout.facing;
    let anchor = layout.anchor;
    let mut rel = layout.bounds.translate(-anchor.x(), -anchor.y());
    if facing != default_facing {
        rel = rel.rotate(default_facing, facing, 0, 0);
    }
    let mut ports: Vec<(Location, u32)> = layout
        .ports
        .iter()
        .map(|(l, id)| {
            let mut loc = l.translate(-anchor.x(), -anchor.y());
            if facing != default_facing {
                loc = loc.rotate(default_facing, facing, 0, 0);
            }
            (loc, *id)
        })
        .collect();
    // `TreeMap<Location, Instance>`: ordered by `Location.compareTo` (x, then y); a later port
    // at an identical location replaces the earlier one.
    ports.sort_by_key(|a| (a.0.x(), a.0.y()));
    ports.dedup_by(|later, earlier| {
        if later.0 == earlier.0 {
            *earlier = *later;
            true
        } else {
            false
        }
    });
    let mut out = SubInfo {
        bounds: Some(rel),
        ports: Vec::new(),
        pins: Vec::new(),
        tips: Vec::new(),
        default_facing: Some(default_facing),
        shapes: layout.shapes.clone(),
        anchor: Some(anchor),
    };
    for (loc, id) in ports {
        if let Some(p) = pins.iter().find(|p| p.id == id) {
            out.ports.push((
                loc,
                if p.output {
                    PortType::Output
                } else {
                    PortType::Input
                },
                p.width,
            ));
            out.pins.push(id);
            out.tips
                .push((!p.label.is_empty()).then(|| p.label.clone()));
        }
    }
    out
}

/// A custom appearance read from an `<appear>` element.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CustomAppearance {
    pub anchor: Option<(Location, Direction)>,
    /// (port location, pin location)
    pub ports: Vec<(Location, Location)>,
    /// Bounds of the other shapes.
    pub shape_bounds: Vec<Bounds>,
    /// The shapes to draw, in file order (`getObjectsFromBottom`).
    pub shapes: Vec<Shape>,
    /// The original XML text, kept for saving.
    pub raw: String,
}

impl CustomAppearance {
    fn to_layout(&self, pins: &[PinInfo]) -> Layout {
        let (anchor, facing) = self
            .anchor
            .unwrap_or((Location::create(100, 100, true), Direction::East));
        let mut ports = Vec::new();
        for (loc, pin_loc) in &self.ports {
            if let Some(p) = pins.iter().find(|p| p.loc == *pin_loc) {
                ports.push((*loc, p.id));
            }
        }
        let mut bounds: Option<Bounds> = None;
        let mut add = |b: Bounds| {
            bounds = Some(match bounds {
                None => b,
                Some(r) => r.add_bounds(b),
            });
        };
        for b in &self.shape_bounds {
            add(*b);
        }
        for (l, _) in &ports {
            add(Bounds::create_from_location(*l));
        }
        add(Bounds::create_from_location(anchor));
        Layout {
            anchor,
            facing,
            ports,
            bounds: bounds.unwrap_or_else(|| Bounds::create(0, 0, 0, 0)),
            shapes: self.shapes.clone(),
        }
    }
}

/// `CanvasObject.contains(loc, true)` ("assume filled") of the `draw.shapes` behind a [`Shape`].
/// Stroked closed shapes count their whole interior; empty space between shapes does not.
pub fn shape_contains(s: &Shape, q: Location) -> bool {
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
            let paint = if *fill {
                PaintType::Fill
            } else {
                PaintType::StrokeFill
            };
            area_contains(Area::Rect, paint, *stroke, [*x, *y, *w, *h], q)
        }
        Shape::Notch { e0, e1, ct } => {
            // `Curve(e0, e1, ct)`: the quadratic that passes through `ct`
            let cx = f64::from(2 * ct.x()) - f64::from(e0.x() + e1.x()) / 2.0;
            let cy = f64::from(2 * ct.y()) - f64::from(e0.y() + e1.y()) / 2.0;
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for i in 0..=16 {
                let t = f64::from(i) / 16.0;
                let u = 1.0 - t;
                xs.push(u * u * f64::from(e0.x()) + 2.0 * u * t * cx + t * t * f64::from(e1.x()));
                ys.push(u * u * f64::from(e0.y()) + 2.0 * u * t * cy + t * t * f64::from(e1.y()));
            }
            poly_contains(&xs, &ys, false, PaintType::StrokeFill, 2, q)
        }
        Shape::Text {
            x, y, text, halign, ..
        } => text_contains((*x, *y), text, 12, *halign, SvgVAlign::Baseline, q),
        Shape::ClockMark { x, y } => poly_contains(
            &[f64::from(x + 1), f64::from(x + 8), f64::from(x + 1)],
            &[f64::from(y - 4), f64::from(*y), f64::from(y + 4)],
            false,
            PaintType::StrokeFill,
            2,
            q,
        ),
        Shape::Svg(sv) => match &sv.kind {
            SvgKind::Rect { x, y, w, h, rx } => area_contains(
                rx.map_or(Area::Rect, Area::Round),
                assume_filled(sv.paint),
                sv.stroke_width,
                [*x, *y, *w, *h],
                q,
            ),
            SvgKind::Oval { x, y, w, h } => area_contains(
                Area::Oval,
                assume_filled(sv.paint),
                sv.stroke_width,
                [*x, *y, *w, *h],
                q,
            ),
            SvgKind::Line { x0, y0, x1, y1 } => {
                let thresh = 2.max(sv.stroke_width / 2);
                segment_dist_sq(
                    (f64::from(*x0), f64::from(*y0)),
                    (f64::from(*x1), f64::from(*y1)),
                    q,
                ) < f64::from(thresh * thresh)
            }
            SvgKind::Curve { p0, ctrl, p2 } => {
                let (xs, ys): (Vec<f64>, Vec<f64>) = (0..=64)
                    .map(|i| {
                        let t = f64::from(i) / 64.0;
                        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                        let at = |u: i32, v: i32, w: i32| {
                            a * f64::from(u) + b * f64::from(v) + c * f64::from(w)
                        };
                        (at(p0.0, ctrl.0, p2.0), at(p0.1, ctrl.1, p2.1))
                    })
                    .unzip();
                poly_contains(&xs, &ys, false, assume_filled(sv.paint), sv.stroke_width, q)
            }
            SvgKind::Poly { xs, ys, closed } => {
                let xs: Vec<f64> = xs.iter().map(|v| f64::from(*v)).collect();
                let ys: Vec<f64> = ys.iter().map(|v| f64::from(*v)).collect();
                poly_contains(
                    &xs,
                    &ys,
                    *closed,
                    assume_filled(sv.paint),
                    sv.stroke_width,
                    q,
                )
            }
            SvgKind::Text {
                x,
                y,
                text,
                font,
                halign,
                valign,
            } => text_contains((*x, *y), text, font.size, *halign, *valign, q),
        },
    }
}

fn assume_filled(p: PaintType) -> PaintType {
    if p == PaintType::Stroke {
        PaintType::StrokeFill
    } else {
        p
    }
}

#[derive(Clone, Copy)]
enum Area {
    Rect,
    Round(i32),
    Oval,
}

/// `Rectangular.contains` with the per-shape area test.
fn area_contains(area: Area, paint: PaintType, stroke: i32, b: [i32; 4], q: Location) -> bool {
    let [mut x, mut y, mut w, mut h] = b;
    if paint == PaintType::StrokeFill {
        let tol = stroke / 2;
        (x, y, w, h) = (x - tol, y - tol, w + stroke, h + stroke);
    }
    let (qx, qy) = (q.x(), q.y());
    if !(qx >= x && qx < x + w && qy >= y && qy < y + h) {
        return false;
    }
    let in_ellipse = |cx: f64, cy: f64, ew: f64, eh: f64| {
        let dx = f64::from(qx) - cx;
        let dy = f64::from(qy) - cy;
        (dx * dx) / (ew * ew) + (dy * dy) / (eh * eh) <= 0.25
    };
    match area {
        Area::Rect => true,
        Area::Oval => in_ellipse(
            f64::from(x) + 0.5 * f64::from(w),
            f64::from(y) + 0.5 * f64::from(h),
            f64::from(w),
            f64::from(h),
        ),
        Area::Round(r) => {
            let rx = if 2 * r > w { w / 2 } else { r };
            let ry = if 2 * r > h { h / 2 } else { r };
            let cx = if qx < x + rx {
                x + rx
            } else if qx < x + w - rx {
                return true;
            } else {
                x + w - rx
            };
            let cy = if qy < y + ry {
                y + ry
            } else if qy < y + h - ry {
                return true;
            } else {
                y + h - ry
            };
            in_ellipse(
                f64::from(cx),
                f64::from(cy),
                f64::from(2 * rx),
                f64::from(2 * ry),
            )
        }
    }
}

fn segment_dist_sq(a: (f64, f64), b: (f64, f64), q: Location) -> f64 {
    let (px, py) = (f64::from(q.x()), f64::from(q.y()));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0.0 {
        0.0
    } else {
        (((px - a.0) * dx + (py - a.1) * dy) / len).clamp(0.0, 1.0)
    };
    let (ex, ey) = (a.0 + t * dx - px, a.1 + t * dy - py);
    ex * ex + ey * ey
}

/// `Poly.contains`: the outline, plus (unless stroke-only) the path's interior; an open path is
/// closed implicitly and filled non-zero, as `GeneralPath` does.
fn poly_contains(
    xs: &[f64],
    ys: &[f64],
    closed: bool,
    paint: PaintType,
    stroke: i32,
    q: Location,
) -> bool {
    let n = xs.len();
    if n == 0 {
        return false;
    }
    let near = |thresh_sq: f64| {
        let segs = if closed { n } else { n - 1 };
        (0..segs).any(|i| {
            let j = (i + 1) % n;
            segment_dist_sq((xs[i], ys[i]), (xs[j], ys[j]), q) < thresh_sq
        })
    };
    if paint == PaintType::Stroke {
        let t = 2.max(stroke / 2);
        return near(f64::from(t * t));
    }
    let (px, py) = (f64::from(q.x()), f64::from(q.y()));
    let mut winding = 0;
    for i in 0..n {
        let j = (i + 1) % n;
        let side = (xs[j] - xs[i]) * (py - ys[i]) - (px - xs[i]) * (ys[j] - ys[i]);
        if ys[i] <= py && ys[j] > py && side > 0.0 {
            winding += 1;
        } else if ys[i] > py && ys[j] <= py && side < 0.0 {
            winding -= 1;
        }
    }
    winding != 0 || (paint == PaintType::StrokeFill && near(f64::from((stroke * stroke) / 4)))
}

/// `EditableLabel.contains`.
// NOTE: interim metrics (core has no fonts): 0.6em per character, ascent = size, descent = size/4.
fn text_contains(
    at: (i32, i32),
    text: &str,
    size: i32,
    halign: i32,
    valign: SvgVAlign,
    q: Location,
) -> bool {
    let width = f64::from(size) * 0.6 * text.chars().count() as f64;
    let (asc, desc) = (f64::from(size), f64::from(size / 4));
    let x0 = f64::from(at.0)
        - match halign {
            -1 => 0.0,
            1 => width,
            _ => width / 2.0,
        };
    let base = f64::from(at.1)
        + match valign {
            SvgVAlign::Top => asc,
            SvgVAlign::Middle => (asc - desc) / 2.0,
            SvgVAlign::Baseline => 0.0,
            SvgVAlign::Bottom => -desc,
        };
    let (qx, qy) = (f64::from(q.x()), f64::from(q.y()));
    qx >= x0 && qx < x0 + width && qy >= base - asc && qy < base + desc
}

/// `CurveUtil.getBounds`
pub fn curve_bounds(p0: (i32, i32), p1: (i32, i32), p2: (i32, i32)) -> Bounds {
    let axis = |p0: i32, p1: i32, p2: i32| {
        let (p0, p1, p2) = (f64::from(p0), f64::from(p1), f64::from(p2));
        let mut min = p0.min(p1.min(p2));
        let mut max = p0.max(p1.max(p2));
        if min == p1 || max == p1 {
            let u = -(p1 - p0) / (p0 - 2.0 * p1 + p2);
            let u = (1.0 - u) * (1.0 - u) * p0 + 2.0 * u * (1.0 - u) * p1 + u * u * p2;
            if min == p1 {
                min = u;
            } else {
                max = u;
            }
        }
        (min as i32, max.ceil() as i32)
    };
    let (x0, x1) = axis(p0.0, p1.0, p2.0);
    let (y0, y1) = axis(p0.1, p1.1, p2.1);
    Bounds::create(x0, y0, x1 - x0, y1 - y0)
}
