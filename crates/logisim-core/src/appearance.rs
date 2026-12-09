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
