//! `.circ` reader/writer (port of `file.XmlReader` / `XmlWriter`, supported components only).
//!
//! Reader: tolerant like the original for unknown attributes; components from libraries that
//! are not ported yet are skipped and reported in `Project::skipped`.
//! Writer: attributes equal to their defaults are omitted, as Logisim does. NOT yet verified
//! byte-for-byte against Java output (library/option/toolbar sections are simplified).

use crate::appearance::{
    AppearStyle, CustomAppearance, Shape, SubInfo, SvgKind, SvgShape, SvgVAlign,
};
use crate::circuit::{Circuit, Kind, PinAttributes};
use crate::data::{BitWidth, Direction, Location, Value};
use crate::splitter::{Appear, SplitterAttributes};
use crate::std::arith::{self, ArithAttributes, ArithKind};
use crate::std::buffers::{BufferAttributes, CtlBufferAttributes};
use crate::std::counter::{self, CounterAttributes};
use crate::std::fparith::{FpAttributes, FpKind};
use crate::std::gates::{GateAttributes, GateKind, NotAttributes, OutputBehavior, XorBehavior};
use crate::std::io::{self, ButtonAttributes, DipAttributes, LedAttributes, SegmentAttributes};
use crate::std::memory::{FfKind, FlipFlopAttributes, Trigger};
use crate::std::misc::{self as miscm, BitSelAttributes, ExtenderAttributes, PriorityAttributes};
use crate::std::plexers::{PlexKind, PlexerAttributes};
use crate::std::ram::{AttrId as MemAttrId, MemAttributes};
use crate::std::register::{LabelLoc, RegisterAttributes};
use crate::std::transistor;
use crate::std::wiring::{
    ClockAttributes, ConstantAttributes, PullAttributes, SupplyAttributes, TunnelAttributes,
};
use crate::subcircuit::SubAttributes;
use crate::version::LogisimVersion;
use std::collections::HashMap;

/// A `<lib desc="file#...">` of the project: another `.circ` file used as a library.
#[derive(Clone, Debug, PartialEq)]
pub struct LibRef {
    /// The `name` attribute the components refer to.
    pub name: String,
    /// The descriptor as read (`file#path`, relative to the project's directory).
    pub desc: String,
    /// Canonical path of the file (identifies the library, `LibraryManager.findKnown`).
    pub key: String,
}

#[derive(Debug, Default)]
pub struct Project {
    pub circuits: Vec<Circuit>,
    /// External `.circ` libraries of the project (`LoadedLibrary` of a `LogisimFile`).
    pub libraries: Vec<LibRef>,
    /// The circuits of every loaded library (and of their libraries), tagged with `lib_key`.
    pub lib_circuits: Vec<Circuit>,
    pub main: String,
    /// Human-readable notes about content that could not be loaded.
    pub skipped: Vec<String>,
    /// `<options>`: simulation limit, undefined-gate behaviour, random noise.
    pub options: crate::sim::SimOptions,
}

impl Project {
    /// Recomputes the ports/bounds of every subcircuit instance from the appearance of the
    /// circuit it refers to (`SubcircuitFactory.computePorts`).
    pub fn refresh_subcircuits(&mut self) {
        let mut updates: Vec<(usize, usize, SubInfo)> = Vec::new();
        let n = self.circuits.len();
        for (ci, c) in self
            .circuits
            .iter()
            .chain(self.lib_circuits.iter())
            .enumerate()
        {
            for (ki, k) in c.components.iter().enumerate() {
                if let Kind::Subcircuit(a) = &k.kind {
                    if let Some(child) = self
                        .circuits
                        .iter()
                        .chain(self.lib_circuits.iter())
                        .find(|x| x.is_target_of(a))
                    {
                        updates.push((ci, ki, crate::appearance::sub_info(child, a.facing)));
                    }
                }
            }
        }
        for (ci, ki, info) in updates {
            let c = if ci < n {
                &mut self.circuits[ci]
            } else {
                &mut self.lib_circuits[ci - n]
            };
            if let Kind::Subcircuit(a) = &mut c.components[ki].kind {
                a.info = info;
            }
        }
    }

    /// Every circuit a simulation may need (the project's and the libraries'), for the `lib`
    /// slice of the `Simulation` methods.
    pub fn all_circuits(&self) -> Vec<&Circuit> {
        self.circuits
            .iter()
            .chain(self.lib_circuits.iter())
            .collect()
    }
}

fn parse_loc(s: &str) -> Result<Location, String> {
    Location::parse(s).map_err(|e| e.to_string())
}

fn attrs_of<'a, 'b>(node: roxmltree::Node<'a, 'b>) -> HashMap<&'a str, &'a str> {
    node.children()
        .filter(|n| n.has_tag_name("a"))
        .filter_map(|n| {
            // `attrElt.hasAttribute("val") ? val : getTextContent()`
            let v = n.attribute("val").or_else(|| n.text()).unwrap_or("");
            Some((n.attribute("name")?, v))
        })
        .collect()
}

/// Loads RAM/ROM attributes like `XmlReader.initAttributeSet`: the attribute list is refetched
/// at every step because it changes while attributes are applied.
fn mem_attrs(is_rom: bool, a: &HashMap<&str, &str>) -> Result<MemAttributes, String> {
    let mut m = if is_rom {
        MemAttributes::new_rom()
    } else {
        MemAttributes::new_ram()
    };
    let mut i = 0;
    loop {
        let list = m.attributes();
        if i >= list.len() {
            break;
        }
        let id = list[i];
        i += 1;
        if let Some(v) = a.get(id.name()) {
            m.set_attr(id.name(), v)?;
        } else if is_rom && id.name() == "contents" {
            // QUIRK (kept): the absent `contents` gets the factory default (8 x 8) AFTER
            // addrWidth/dataWidth were applied, so a loaded ROM without contents keeps an 8x8
            // table whatever its widths (the hex view and the painted rows show that table).
            m.contents = crate::std::memcontents::MemContents::create(8, 8);
        }
        // A missing `appearance` takes the Evolution default.
    }
    Ok(m)
}

fn out_behavior(v: Option<&str>) -> OutputBehavior {
    match v {
        Some("0Z") => OutputBehavior::Output0Z,
        Some("Z1") => OutputBehavior::OutputZ1,
        _ => OutputBehavior::Output01,
    }
}

fn gate_attrs(kind: GateKind, a: &HashMap<&str, &str>) -> Result<GateAttributes, String> {
    let mut g = GateAttributes::new(kind.is_xor());
    if let Some(v) = a.get("facing") {
        g.facing = Direction::parse(v).map_err(|e| e.to_string())?;
    }
    if let Some(v) = a.get("size") {
        g.size = v.parse().map_err(|_| format!("bad size {v}"))?;
    }
    if let Some(v) = a.get("inputs") {
        g.inputs = v.parse().map_err(|_| format!("bad inputs {v}"))?;
    }
    if let Some(v) = a.get("width") {
        g.set_width(BitWidth::parse(v).map_err(|e| e.to_string())?);
    }
    if let Some(v) = a.get("out") {
        g.out = match *v {
            "0Z" => OutputBehavior::Output0Z,
            "Z1" => OutputBehavior::OutputZ1,
            _ => OutputBehavior::Output01,
        };
    }
    if kind.is_xor() {
        if let Some(v) = a.get("xor") {
            g.xor = Some(if *v == "odd" {
                XorBehavior::Odd
            } else {
                XorBehavior::One
            });
        }
    }
    if let Some(v) = a.get("label") {
        g.label = v.to_string();
    }
    for i in 0..g.inputs {
        if let Some(v) = a.get(format!("negate{i}").as_str()) {
            g.set_negated(i, *v == "true");
        }
    }
    Ok(g)
}

/// Loads the plexer attributes: every attribute of the factory's list is applied in order, and an
/// absent one takes `getDefaultAttributeValue(attr, sourceVersion)`.
fn plexer_attrs(
    kind: PlexKind,
    a: &HashMap<&str, &str>,
    ver: &LogisimVersion,
) -> Result<PlexerAttributes, String> {
    let mut p = PlexerAttributes::new(kind);
    let boolean = |v: &str| -> Result<bool, String> {
        match v {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(format!("bad boolean {v}")),
        }
    };
    if let Some(v) = a.get("facing") {
        p.facing = Direction::parse(v).map_err(|e| e.to_string())?;
    }
    if kind == PlexKind::Mux {
        if let Some(v) = a.get("size") {
            p.wide = match *v {
                "40" => true,
                "20" => false,
                _ => return Err(format!("bad size {v}")),
            };
        }
    }
    if let Some(v) = a.get("selloc") {
        p.select_top_right = match *v {
            "tr" => true,
            "bl" => false,
            _ => return Err(format!("bad selloc {v}")),
        };
    }
    if let Some(v) = a.get("select") {
        p.select = BitWidth::parse_attribute(v, 1, 8).map_err(|e| e.to_string())?;
    }
    if kind != PlexKind::Decoder {
        if let Some(v) = a.get("width") {
            p.width = BitWidth::parse_attribute(v, 1, 64).map_err(|e| e.to_string())?;
        }
    }
    if kind != PlexKind::Mux {
        if let Some(v) = a.get("tristate") {
            p.tristate = boolean(v)?;
        }
    }
    if let Some(v) = a.get("disabled") {
        p.disabled_zero = match *v {
            "0" => true,
            "Z" => false,
            _ => return Err(format!("bad disabled {v}")),
        };
    }
    p.enable = match a.get("enable") {
        Some(v) => boolean(v)?,
        None => PlexerAttributes::default_enable_for_version(kind, ver),
    };
    Ok(p)
}

pub fn read(xml: &str) -> Result<Project, String> {
    read_in(xml, None, &mut Vec::new())
}

/// Reads a `.circ` file; `file#...` libraries are resolved against the file's directory
/// (`Loader.getFileFor`).
pub fn read_file(path: &std::path::Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let dir = canon.parent().map(|d| d.to_path_buf());
    read_in(&text, dir.as_deref(), &mut vec![canon])
}

/// `LibraryManager.toRelative`: `file` as a path relative to `current_dir` (both canonical).
pub fn to_relative(current_dir: &std::path::Path, file: &std::path::Path) -> String {
    let current: Vec<String> = current_dir
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    let new: Vec<String> = file
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    // the file name is part of `new` but not of `current`
    let mut equal = 0;
    while equal < current.len() && equal < new.len() - 1 && current[equal] == new[equal] {
        equal += 1;
    }
    let mut rel = "../".repeat(current.len() - equal);
    for (i, part) in new.iter().enumerate().skip(equal) {
        rel.push_str(part);
        if i < new.len() - 1 {
            rel.push('/');
        }
    }
    rel
}

impl Project {
    /// Rewrites the library descriptors for a file that is saved in `dest_dir`
    /// (`LibraryManager.getDescriptor` computes them relative to the saving directory).
    pub fn relocate_libraries(&mut self, dest_dir: &std::path::Path) {
        let dir = dest_dir
            .canonicalize()
            .unwrap_or_else(|_| dest_dir.to_path_buf());
        for l in &mut self.libraries {
            l.desc = format!("file#{}", to_relative(&dir, std::path::Path::new(&l.key)));
        }
    }
}

/// `ProjectLibraryActions.doLoadLogisimLibrary`: loads `path` as a library of a project saved in
/// `project_dir` (`None` = not saved yet, the descriptor is the absolute path). Returns the
/// reference, the circuits of the library (and of the libraries it uses) and what was skipped.
pub fn load_library_file(
    path: &std::path::Path,
    project_dir: Option<&std::path::Path>,
) -> Result<(LibRef, Vec<Circuit>, Vec<String>), String> {
    let canon = path.canonicalize().map_err(|e| e.to_string())?;
    let parent = canon.parent().ok_or("no directory")?;
    let name = canon
        .file_name()
        .ok_or("no file name")?
        .to_string_lossy()
        .to_string();
    let (key, lp) = load_file_library(parent, &name, &mut vec![])?;
    let desc = match project_dir.and_then(|d| d.canonicalize().ok()) {
        Some(d) => format!("file#{}", to_relative(&d, &canon)),
        None => format!("file#{}", canon.display()),
    };
    let circuits = lp.circuits.into_iter().chain(lp.lib_circuits).collect();
    Ok((
        LibRef {
            name: String::new(),
            desc,
            key,
        },
        circuits,
        lp.skipped,
    ))
}

/// `LibraryManager.loadLibrary` for a `file#` descriptor: the library's project, tagged with its
/// key. `opening` is the `Loader.filesOpening` stack (circular references fail to load).
fn load_file_library(
    dir: &std::path::Path,
    rel: &str,
    opening: &mut Vec<std::path::PathBuf>,
) -> Result<(String, Project), String> {
    // `ProjectBundlePaths.normalizeLibraryDescriptorPath`
    let norm = rel.replace('\\', "/");
    let mut file = std::path::PathBuf::from(&norm);
    if !file.is_absolute() {
        file = dir.join(&norm);
    }
    let canon = file
        .canonicalize()
        .map_err(|_| format!("library file {} cannot be read", file.display()))?;
    if opening.contains(&canon) {
        return Err(format!("circular library reference to {}", canon.display()));
    }
    let text = std::fs::read_to_string(&canon).map_err(|e| e.to_string())?;
    opening.push(canon.clone());
    let res = read_in(&text, canon.parent(), opening);
    opening.pop();
    let key = canon.to_string_lossy().to_string();
    let mut p = res?;
    // the library's own circuits belong to the library; their instances of each other too
    for c in &mut p.circuits {
        c.lib_key = Some(key.clone());
        for comp in &mut c.components {
            if let Kind::Subcircuit(a) = &mut comp.kind {
                if a.lib.is_none() {
                    a.lib = Some(key.clone());
                }
            }
        }
    }
    Ok((key, p))
}

fn read_in(
    xml: &str,
    dir: Option<&std::path::Path>,
    opening: &mut Vec<std::path::PathBuf>,
) -> Result<Project, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("project") {
        return Err("not a Logisim project file".into());
    }
    // lib name -> descriptor ("#Wiring", "#Gates", ...)
    let libs: HashMap<&str, &str> = root
        .children()
        .filter(|n| n.has_tag_name("lib"))
        .filter_map(|n| Some((n.attribute("name")?, n.attribute("desc")?)))
        .collect();
    // `XmlReader.toLogisimFile`: an empty `source` means the current build version.
    let source_version = match root.attribute("source").unwrap_or("") {
        "" => LogisimVersion::current(),
        v => LogisimVersion::from_string(v),
    };
    let mut options = crate::sim::SimOptions::default();
    if let Some(o) = root.children().find(|n| n.has_tag_name("options")) {
        let oa = attrs_of(o);
        if let Some(v) = oa
            .get("simlimit")
            .and_then(|v| v.trim().parse::<i32>().ok())
        {
            options.sim_limit = v;
        }
        if let Some(v) = oa.get("gateUndefined") {
            options.gate_undefined_error = *v == "error";
        }
        if let Some(v) = oa.get("simrand").and_then(|v| v.trim().parse::<i32>().ok()) {
            options.sim_rand = v;
        }
    }
    let mut project = Project {
        options,
        main: root
            .children()
            .find(|n| n.has_tag_name("main"))
            .and_then(|n| n.attribute("name"))
            .unwrap_or("main")
            .to_string(),
        ..Default::default()
    };
    // `XmlReader.toLogisimFile`: the `file#` libraries are loaded before the circuits.
    let mut file_keys: HashMap<String, String> = HashMap::new();
    if let Some(dir) = dir {
        for n in root.children().filter(|n| n.has_tag_name("lib")) {
            let (Some(name), Some(desc)) = (n.attribute("name"), n.attribute("desc")) else {
                continue;
            };
            let Some(rel) = desc.strip_prefix("file#") else {
                continue;
            };
            match load_file_library(dir, rel, opening) {
                Ok((key, lp)) => {
                    for c in lp.circuits.into_iter().chain(lp.lib_circuits) {
                        if !project
                            .lib_circuits
                            .iter()
                            .any(|x| x.lib_key == c.lib_key && x.name == c.name)
                        {
                            project.lib_circuits.push(c);
                        }
                    }
                    project.skipped.extend(lp.skipped);
                    file_keys.insert(desc.to_string(), key.clone());
                    project.libraries.push(LibRef {
                        name: name.to_string(),
                        desc: desc.to_string(),
                        key,
                    });
                }
                Err(e) => project.skipped.push(format!("library {desc}: {e}")),
            }
        }
    }
    for cnode in root.children().filter(|n| n.has_tag_name("circuit")) {
        let mut c = Circuit::new(cnode.attribute("name").unwrap_or("main"));
        // `initAttributeSet` for the circuit's static attributes
        let ca = attrs_of(cnode);
        if let Some(v) = ca.get("appearance") {
            if let Some(st) = AppearStyle::parse(v) {
                c.attrs.appearance = st;
            }
        }
        if let Some(v) = ca.get("circuitnamedboxfixedsize") {
            c.attrs.fixed_size = *v == "true";
        }
        if let Some(v) = ca.get("clabel") {
            c.attrs.label = v.to_string();
        }
        if let Some(v) = ca.get("clabelup") {
            if let Ok(d) = Direction::parse(v) {
                c.attrs.label_up = d;
            }
        }
        if let Some(v) = ca.get("simulationFrequency") {
            if let Ok(f) = v.trim().parse::<f64>() {
                c.attrs.sim_freq = f;
            }
        }
        if let Some(v) = ca.get("clabelfont") {
            c.attrs.label_font = Some(v.to_string());
        }
        for n in cnode.children().filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "appear" => {
                    c.attrs.custom = Some(parse_appear(n, xml));
                }
                "wire" => {
                    let from = parse_loc(n.attribute("from").ok_or("wire without from")?)?;
                    let to = parse_loc(n.attribute("to").ok_or("wire without to")?)?;
                    c.add_wire_raw(from, to);
                }
                "comp" => {
                    let name = n.attribute("name").unwrap_or("");
                    let lib = libs
                        .get(n.attribute("lib").unwrap_or(""))
                        .copied()
                        .unwrap_or("");
                    let loc = parse_loc(n.attribute("loc").ok_or("comp without loc")?)?;
                    let a = attrs_of(n);
                    let kind = match (lib, name) {
                        ("#Wiring", "Pin") => {
                            let output = a.get("type").is_some_and(|v| *v == "output")
                                || a.get("output").is_some_and(|v| *v == "true");
                            let mut p = PinAttributes::new(output);
                            if let Some(v) = a.get("facing") {
                                p.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("width") {
                                p.width = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("label") {
                                p.label = v.to_string();
                            }
                            // QUIRK (kept): a missing `appearance` loads classic (as Probe/Clock).
                            p.new_appearance = a.get("appearance").is_some_and(|v| *v == "NewPins");
                            p.radix = match a.get("radix") {
                                Some(v) if p.width.width() > 1 => {
                                    crate::std::wiring::Radix::decode(v)
                                }
                                _ if p.width.width() > 8 && p.new_appearance => {
                                    crate::std::wiring::Radix::R16
                                }
                                _ => crate::std::wiring::Radix::R2,
                            };
                            match a.get("behavior").copied() {
                                Some("tristate") => p.tristate = true,
                                Some("pullup") => p.pull = Some(true),
                                Some("pulldown") => p.pull = Some(false),
                                _ => {}
                            }
                            if a.get("tristate").is_some_and(|v| *v == "true") {
                                p.tristate = true;
                            }
                            if let Some(v) = a.get("initial") {
                                let t = v.trim();
                                p.initial = match t.strip_prefix("0x") {
                                    Some(h) => u64::from_str_radix(h, 16).unwrap_or(0),
                                    None => t.parse::<u64>().unwrap_or(0),
                                };
                            }
                            Some(Kind::Pin(p))
                        }
                        ("#Wiring", "Clock") => {
                            let mut k = ClockAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            for (name, field) in [
                                ("highDuration", &mut k.high),
                                ("lowDuration", &mut k.low),
                                ("phaseOffset", &mut k.phase),
                            ] {
                                if let Some(v) = a.get(name) {
                                    *field = v.parse().map_err(|_| format!("bad {name} {v}"))?;
                                }
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            // QUIRK (kept): a missing `appearance` loads as the preference default
                            // (classic), while a freshly created Clock uses "NewPins".
                            k.new_appearance = a.get("appearance").is_some_and(|v| *v == "NewPins");
                            Some(Kind::Clock(k))
                        }
                        ("#Wiring", "Probe") => {
                            let mut k = crate::std::wiring::ProbeAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("radix") {
                                k.radix = crate::std::wiring::Radix::decode(v);
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            if let Some(v) = a.get("labelloc") {
                                k.label_loc = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            // QUIRK (kept): as for the Clock, a missing `appearance` loads classic.
                            k.new_appearance = a.get("appearance").is_some_and(|v| *v == "NewPins");
                            Some(Kind::Probe(k))
                        }
                        ("#Wiring", "NoConnect") => {
                            let mut w = BitWidth::ONE;
                            if let Some(v) = a.get("width") {
                                w = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            Some(Kind::NoConnect(w))
                        }
                        ("#Wiring", "Power") | ("#Wiring", "Ground") => {
                            let ground = name == "Ground";
                            let mut k = if ground {
                                SupplyAttributes::ground()
                            } else {
                                SupplyAttributes::power()
                            };
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("width") {
                                k.width = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            Some(if ground {
                                Kind::Ground(k)
                            } else {
                                Kind::Power(k)
                            })
                        }
                        ("#Memory", other) if FfKind::ALL.iter().any(|k| k.name() == other) => {
                            let k = FfKind::ALL.into_iter().find(|k| k.name() == other).unwrap();
                            let mut f = FlipFlopAttributes::default();
                            if let Some(v) = a.get("trigger") {
                                if let Some(t) = Trigger::parse(v) {
                                    f.trigger = t;
                                }
                            }
                            if let Some(v) = a.get("label") {
                                f.label = v.to_string();
                            }
                            // Missing `appearance` = the preference default (logisim_evolution).
                            f.classic = a.get("appearance").is_some_and(|v| *v == "classic");
                            Some(Kind::FlipFlop(k, f))
                        }
                        ("#Plexers", other) if PlexKind::ALL.iter().any(|k| k.name() == other) => {
                            let k = PlexKind::ALL
                                .into_iter()
                                .find(|k| k.name() == other)
                                .unwrap();
                            Some(Kind::Plexer(k, plexer_attrs(k, &a, &source_version)?))
                        }
                        ("#Arithmetic", other)
                            if ArithKind::ALL.iter().any(|k| k.name() == other) =>
                        {
                            let k = ArithKind::ALL
                                .into_iter()
                                .find(|k| k.name() == other)
                                .unwrap();
                            let mut m = ArithAttributes::new(k);
                            if let Some(v) = a.get("width") {
                                m.width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if k.has_mode() {
                                if let Some(md) = a.get("mode").and_then(|v| arith::Mode::parse(v))
                                {
                                    m.mode = md;
                                }
                            }
                            if k == ArithKind::Shifter {
                                if let Some(s) = a.get("shift").and_then(|v| arith::Shift::parse(v))
                                {
                                    m.shift = s;
                                }
                            }
                            Some(Kind::Arith(k, m))
                        }
                        (crate::std::fparith::LIB, other)
                            if FpKind::ALL.iter().any(|k| k.name() == other) =>
                        {
                            let k = FpKind::ALL.into_iter().find(|k| k.name() == other).unwrap();
                            let mut comp = Kind::Fp(k, FpAttributes::new(k));
                            for name in [
                                "width",
                                "fpwidth",
                                "fpwidthin",
                                "fpwidthout",
                                "value",
                                "multiplyMode",
                                "mode",
                                "type",
                            ] {
                                if let (Some(v), Kind::Fp(_, m)) = (a.get(name), &mut comp) {
                                    crate::circuit::set_fp_attr(k, m, name, v)?;
                                }
                            }
                            Some(comp)
                        }
                        ("#Arithmetic", "BitAdder") => {
                            let mut m = arith::BitAdderAttributes::default();
                            if let Some(v) = a.get("width") {
                                m.width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("inputs") {
                                if let Ok(n) = crate::java::parse_int(v) {
                                    if (1..=64).contains(&n) {
                                        m.inputs = n;
                                    }
                                }
                            }
                            Some(Kind::BitAdder(m))
                        }
                        ("#Arithmetic", "BitFinder") => {
                            let mut m = arith::BitFinderAttributes::default();
                            if let Some(v) = a.get("width") {
                                m.width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(t) = a.get("type").and_then(|v| arith::FinderType::parse(v))
                            {
                                m.ty = t;
                            }
                            Some(Kind::BitFinder(m))
                        }
                        ("#Wiring", "Transistor" | "Transmission Gate") => {
                            let mut m = transistor::TransAttributes::default();
                            if let Some(v) = a.get("type") {
                                m.n_type = *v == "n";
                            }
                            if let Some(v) = a.get("facing") {
                                m.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("selloc") {
                                m.select_top_right = *v == "tr";
                            }
                            if let Some(v) = a.get("width") {
                                m.width = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            Some(if name == "Transistor" {
                                Kind::Transistor(m)
                            } else {
                                Kind::TransGate(m)
                            })
                        }
                        ("#I/O", "Telnet") => {
                            let mut m = crate::std::telnet::TelnetAttributes::default();
                            let int = |k: &str, max: i32| {
                                a.get(k)
                                    .and_then(|v| crate::java::parse_int(v).ok())
                                    .filter(|v| (1..=max).contains(v))
                            };
                            m.mode = a
                                .get("telnetMode")
                                .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                            m.port = int("port", 65535).unwrap_or(m.port);
                            m.buflen =
                                int("buflen", crate::std::telnet::MAX_BUFFER).unwrap_or(m.buflen);
                            m.falling = a.get("trigger").is_some_and(|v| *v == "falling");
                            if let Some(v) = a.get("label") {
                                m.label = v.to_string();
                            }
                            if let Some(l) = a
                                .get("labelloc")
                                .and_then(|v| crate::std::register::LabelLoc::parse(v))
                            {
                                m.label_loc = l;
                            }
                            m.label_font = a.get("labelfont").map(|v| v.to_string());
                            Some(Kind::Telnet(m))
                        }
                        ("#I/O", "RealTimeClock") => {
                            let mut m = crate::std::rtc::RtcAttributes::default();
                            if let Some(v) = a.get("facing") {
                                m.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            m.seconds = a.get("timeType").is_some_and(|v| *v == "2");
                            m.narrow = a.get("porsize").is_some_and(|v| *v == "2");
                            Some(Kind::Rtc(m))
                        }
                        ("#Wiring", "POR") => {
                            let mut m = crate::std::por::PorAttributes::default();
                            if let Some(v) = a.get("facing") {
                                m.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a
                                .get("porsize")
                                .and_then(|v| crate::std::por::PorSize::parse(v))
                            {
                                m.size = v;
                            }
                            if let Some(v) = a.get("porTransition") {
                                m.high_to_low = *v != "2";
                            }
                            if let Some(v) = a.get("PorHighDuration") {
                                if let Ok(n) = crate::java::parse_int(v) {
                                    if (1..=10).contains(&n) {
                                        m.duration = n;
                                    }
                                }
                            }
                            Some(Kind::Por(m))
                        }
                        ("#Wiring", "Bit Extender") => {
                            let mut k = ExtenderAttributes::default();
                            if let Some(v) = a.get("in_width") {
                                k.in_width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("out_width") {
                                k.out_width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(t) = a.get("type").and_then(|v| miscm::ExtType::parse(v)) {
                                k.ty = t;
                            }
                            Some(Kind::Extender(k))
                        }
                        ("#Plexers", "BitSelector") => {
                            let mut k = BitSelAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("selloc") {
                                k.select_top_right = *v == "tr";
                            }
                            if let Some(v) = a.get("width") {
                                k.width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("group") {
                                k.group = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            Some(Kind::BitSelector(k))
                        }
                        ("#Plexers", "Priority Encoder") => {
                            let mut k = PriorityAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("select") {
                                k.select = BitWidth::parse_attribute(v, 1, 8)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("disabled") {
                                k.disabled_zero = *v != "Z";
                            }
                            Some(Kind::Priority(k))
                        }
                        ("#Memory", "Counter") => {
                            let mut k = CounterAttributes::default();
                            // `initAttributeSet` applies the attributes in list order; setting the
                            // width moves the maximum
                            if let Some(v) = a.get("width") {
                                k.set_width(
                                    BitWidth::parse_attribute(v, 1, 64)
                                        .map_err(|e| e.to_string())?,
                                );
                            }
                            // QUIRK (kept): `initAttributeSet` applies the factory default of every
                            // absent attribute (`isAllDefaultValues` is false for instance factories),
                            // so a missing `max` becomes 0xff again after the width moved it.
                            let m = match a.get("max") {
                                Some(v) => {
                                    let t = v.trim();
                                    match t.strip_prefix("0x") {
                                        Some(h) => {
                                            u64::from_str_radix(h, 16).map_err(|e| e.to_string())?
                                        }
                                        None => t.parse::<u64>().map_err(|e| e.to_string())?,
                                    }
                                }
                                None => CounterAttributes::default().max,
                            };
                            k.set_max(m);
                            if let Some(g) = a.get("ongoal").and_then(|v| counter::OnGoal::parse(v))
                            {
                                k.on_goal = g;
                            }
                            if let Some(t) = a.get("trigger").and_then(|v| Trigger::parse(v)) {
                                if matches!(t, Trigger::Rising | Trigger::Falling) {
                                    k.trigger = t;
                                }
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            if let Some(l) = a.get("labelloc").and_then(|v| LabelLoc::parse(v)) {
                                k.label_loc = l;
                            }
                            k.show_in_tab = a.get("showInTab").is_some_and(|v| *v == "true");
                            k.classic = a.get("appearance").is_some_and(|v| *v == "classic");
                            Some(Kind::Counter(k))
                        }
                        ("#I/O", "7-Segment Display") | ("#I/O", "Hex Digit Display") => {
                            let mut k = SegmentAttributes::default();
                            if let Some(c) = a.get("color").and_then(|v| io::color_from_string(v)) {
                                k.on_color = c;
                            }
                            if let Some(c) =
                                a.get("offcolor").and_then(|v| io::color_from_string(v))
                            {
                                k.off_color = c;
                            }
                            if let Some(c) = a.get("bg").and_then(|v| io::color_from_string(v)) {
                                k.background = c;
                            }
                            if let Some(v) = a.get("active") {
                                k.active_high = *v == "true";
                            }
                            if let Some(v) = a.get("decimalPoint") {
                                k.dp = *v == "true";
                            }
                            if let Some(v) = a.get("inputmode") {
                                k.bus_input = *v == "bus";
                            }
                            if let Some(v) = a.get("busside") {
                                if let Ok(d) = Direction::parse(v) {
                                    k.bus_side = d;
                                }
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            if let Some(l) = a.get("labelloc").and_then(|v| LabelLoc::parse(v)) {
                                k.label_loc = l;
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            if let Some(v) = a.get("labelvisible") {
                                k.label_visible = *v == "true";
                            }
                            Some(if name == "Hex Digit Display" {
                                Kind::HexDigit(k)
                            } else {
                                Kind::SevenSeg(k)
                            })
                        }
                        ("#I/O", "LED") => {
                            let mut k = LedAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(c) = a.get("color").and_then(|v| io::color_from_string(v)) {
                                k.on_color = c;
                            }
                            if let Some(c) =
                                a.get("offcolor").and_then(|v| io::color_from_string(v))
                            {
                                k.off_color = c;
                            }
                            if let Some(v) = a.get("active") {
                                k.active_high = *v == "true";
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            if let Some(l) = a.get("labelloc").and_then(|v| LabelLoc::parse(v)) {
                                k.label_loc = l;
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            k.label_color = a.get("labelcolor").map(|v| v.to_string());
                            if let Some(v) = a.get("labelvisible") {
                                k.label_visible = *v == "true";
                            }
                            Some(Kind::Led(k))
                        }
                        ("#I/O", "TTY") => {
                            let mut k = crate::std::tty::TtyAttributes::default();
                            let int = |n: &str, lo: i32, hi: i32| {
                                a.get(n)
                                    .and_then(|v| crate::java::parse_int(v).ok())
                                    .filter(|v| (lo..=hi).contains(v))
                            };
                            if let Some(v) = int("rows", 1, 48) {
                                k.rows = v;
                            }
                            if let Some(v) = int("cols", 1, 120) {
                                k.cols = v;
                            }
                            if let Some(t) = a.get("trigger").and_then(|v| Trigger::parse(v)) {
                                if matches!(t, Trigger::Rising | Trigger::Falling) {
                                    k.trigger = t;
                                }
                            }
                            if let Some(c) = a.get("color").and_then(|v| io::color_from_string(v)) {
                                k.color = c;
                            }
                            if let Some(c) = a.get("bg").and_then(|v| io::color_from_string(v)) {
                                k.background = c;
                            }
                            Some(Kind::Tty(k))
                        }
                        ("#I/O", "RGB Video" | "Buffered RGB Video") => {
                            // `XmlReader.initAttributeSet` walks `VideoAttributes.getAttributes()`
                            // in order; a missing attribute is set to its default (the factory's
                            // `isAllDefaultValues` is false). Invalid values are skipped (Java
                            // reports them and drops the component).
                            use crate::std::video::{self, ColorModel, VideoAttributes};
                            let mut m = VideoAttributes::new(name == video::BUFFERED_NAME);
                            let d = VideoAttributes::default();
                            match a.get("cursor").copied() {
                                Some(video::BLINK_YES) => m.blink = true,
                                Some(video::BLINK_NO) => m.blink = false,
                                Some(_) => {}
                                None => m.blink = d.blink,
                            }
                            match a.get("reset").copied() {
                                Some(video::RESET_ASYNC) => m.reset_sync = false,
                                Some(video::RESET_SYNC) => m.reset_sync = true,
                                Some(_) => {}
                                None => m.reset_sync = d.reset_sync,
                            }
                            match a.get("color") {
                                Some(v) => {
                                    if let Some(c) = ColorModel::parse(v) {
                                        m.color = c;
                                    }
                                }
                                None => m.color = d.color,
                            }
                            match a.get("resolution") {
                                Some(v) => {
                                    if let Some(i) = video::resolution_parse(v) {
                                        m.set_resolution(i);
                                    }
                                }
                                None => m.set_resolution(d.resolution),
                            }
                            let int = |n: &str, lo: i64, hi: i64| -> Option<Option<i32>> {
                                a.get(n).map(|v| {
                                    crate::java::parse_long(v)
                                        .ok()
                                        .filter(|v| (lo..=hi).contains(v))
                                        .map(|v| v as i32)
                                })
                            };
                            match int("width", 2, 4096) {
                                Some(Some(v)) => m.set_width(v),
                                Some(None) => {}
                                None => m.set_width(d.width),
                            }
                            match int("height", 2, 4096) {
                                Some(Some(v)) => m.set_height(v),
                                Some(None) => {}
                                None => m.set_height(d.height),
                            }
                            match int("scale", 1, 8) {
                                Some(Some(v)) => m.scale = v,
                                Some(None) => {}
                                None => m.scale = d.scale,
                            }
                            // PORT EXTENSION
                            if m.buffered {
                                use crate::std::video::{MAX_BUFFERS, MIN_BUFFERS};
                                if let Some(Some(v)) =
                                    int("buffers", MIN_BUFFERS.into(), MAX_BUFFERS.into())
                                {
                                    m.buffers = v;
                                }
                            }
                            Some(Kind::Video(m))
                        }
                        ("#I/O", "Keyboard") => {
                            let mut k = crate::std::tty::KeyboardAttributes::default();
                            if let Some(v) = a
                                .get("buflen")
                                .and_then(|v| crate::java::parse_int(v).ok())
                                .filter(|v| (1..=256).contains(v))
                            {
                                k.buflen = v;
                            }
                            if let Some(t) = a.get("trigger").and_then(|v| Trigger::parse(v)) {
                                if matches!(t, Trigger::Rising | Trigger::Falling) {
                                    k.trigger = t;
                                }
                            }
                            Some(Kind::Keyboard(k))
                        }
                        ("#I/O", "DotMatrix" | "LedBar") => {
                            use crate::std::dotmatrix::{
                                DotMatrixAttributes, DotShape, MatrixInput,
                            };
                            let bar = name == "LedBar";
                            let mut k = if bar {
                                DotMatrixAttributes::led_bar()
                            } else {
                                DotMatrixAttributes::default()
                            };
                            if bar {
                                if let Some(v) = a.get("facing") {
                                    k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                                }
                                if let Some(v) = a.get("height") {
                                    k.height =
                                        v.parse().ok().filter(|h| (1..=8).contains(h)).unwrap_or(3);
                                }
                            }
                            if let Some(m) = a.get("inputtype").and_then(|v| MatrixInput::parse(v))
                            {
                                k.input = m;
                            }
                            if let Some(v) = a.get("matrixcols") {
                                k.cols = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("matrixrows") {
                                k.rows = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("selloc") {
                                k.select_top_right = *v == "tr";
                            }
                            if let Some(c) = a.get("color").and_then(|v| io::color_from_string(v)) {
                                k.on_color = c;
                            }
                            if let Some(c) =
                                a.get("offcolor").and_then(|v| io::color_from_string(v))
                            {
                                k.off_color = c;
                            }
                            if let Some(v) = a
                                .get("persist")
                                .and_then(|v| crate::java::parse_int(v).ok())
                                .filter(|v| *v >= 0)
                            {
                                k.persist = v;
                            }
                            if let Some(s) = a.get("dotshape").and_then(|v| DotShape::parse(v)) {
                                k.shape = s;
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            if let Some(v) = a.get("labelloc") {
                                if let Ok(d) = Direction::parse(v) {
                                    k.label_loc = d;
                                }
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            k.label_color = a.get("labelcolor").map(|v| v.to_string());
                            if let Some(v) = a.get("labelvisible") {
                                k.label_visible = *v == "true";
                            }
                            Some(Kind::DotMatrix(k))
                        }
                        ("#I/O", "Joystick") => {
                            let mut k = crate::std::dotmatrix::JoystickAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("bits") {
                                k.bits = BitWidth::parse_attribute(v, 2, 5)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(c) = a.get("color").and_then(|v| io::color_from_string(v)) {
                                k.color = c;
                            }
                            if let Some(c) = a.get("bg").and_then(|v| io::color_from_string(v)) {
                                k.background = c;
                            }
                            Some(Kind::Joystick(k))
                        }
                        ("#Input/Output-Extra", "Buzzer") => {
                            use crate::std::dotmatrix::{BuzzerAttributes, Waveform};
                            let mut k = BuzzerAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("selloc") {
                                k.select_top_right = *v == "tr";
                            }
                            if let Some(v) = a.get("freq_measure") {
                                k.dhz = *v == "dHz";
                            }
                            if let Some(v) = a.get("vol_width") {
                                k.vol_width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            if let Some(w) = a.get("waveform").and_then(|v| Waveform::parse(v)) {
                                k.waveform = w;
                            }
                            if let Some(v) = a.get("channel").and_then(|v| v.parse::<i32>().ok()) {
                                if (1..=3).contains(&v) {
                                    k.channel = v;
                                }
                            }
                            if let Some(v) = a
                                .get("smooth_level")
                                .and_then(|v| crate::java::parse_int(v).ok())
                                .filter(|v| (0..=10).contains(v))
                            {
                                k.smooth_level = v;
                            }
                            if let Some(v) = a
                                .get("smooth_width")
                                .and_then(|v| crate::java::parse_int(v).ok())
                                .filter(|v| (1..=10).contains(v))
                            {
                                k.smooth_width = v;
                            }
                            Some(Kind::Buzzer(k))
                        }
                        ("#I/O", "Button") => {
                            let mut k = ButtonAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(c) = a.get("color").and_then(|v| io::color_from_string(v)) {
                                k.color = c;
                            }
                            if let Some(v) = a.get("press") {
                                k.passive = *v == "passive";
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            if let Some(l) = a.get("labelloc").and_then(|v| LabelLoc::parse(v)) {
                                k.label_loc = l;
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            k.label_color = a.get("labelcolor").map(|v| v.to_string());
                            if let Some(v) = a.get("labelvisible") {
                                k.label_visible = *v == "true";
                            }
                            Some(Kind::Button(k))
                        }
                        ("#I/O", "DipSwitch") => {
                            let mut k = DipAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("label") {
                                k.label = v.to_string();
                            }
                            if let Some(l) = a.get("labelloc").and_then(|v| LabelLoc::parse(v)) {
                                k.label_loc = l;
                            }
                            k.label_font = a.get("labelfont").map(|v| v.to_string());
                            k.label_color = a.get("labelcolor").map(|v| v.to_string());
                            if let Some(v) = a.get("labelvisible") {
                                k.label_visible = *v == "true";
                            }
                            if let Some(v) = a.get("number") {
                                k.size = BitWidth::parse_attribute(v, 1, 32)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(r) =
                                a.get("resetbehavior").and_then(|v| io::DipReset::parse(v))
                            {
                                k.reset = r;
                            }
                            if let Some(v) = a.get("positions") {
                                let t = v.trim();
                                k.positions = match t.strip_prefix("0x") {
                                    Some(h) => i64::from_str_radix(h, 16).unwrap_or(0) as i32,
                                    None => t.parse::<i64>().unwrap_or(0) as i32,
                                };
                            }
                            Some(Kind::Dip(k))
                        }
                        ("#Wiring", "Tunnel") => {
                            let mut t = TunnelAttributes::default();
                            if let Some(v) = a.get("facing") {
                                t.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("width") {
                                t.width = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("label") {
                                t.label = v.to_string();
                            }
                            if let Some(v) = a.get("labelfont") {
                                t.label_font = Some(v.to_string());
                            }
                            Some(Kind::Tunnel(t))
                        }
                        ("#Memory", "RAM") => Some(Kind::Ram(mem_attrs(false, &a)?)),
                        ("#Memory", "ROM") => Some(Kind::Rom(mem_attrs(true, &a)?)),
                        ("#Memory", "Shift Register") => {
                            let mut r = crate::std::shiftreg::ShiftAttributes::default();
                            if let Some(v) = a.get("width") {
                                r.width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a
                                .get("length")
                                .and_then(|v| crate::java::parse_int(v).ok())
                                .filter(|v| (1..=64).contains(v))
                            {
                                r.length = v;
                            }
                            if let Some(v) = a.get("parallel") {
                                r.parallel = *v == "true";
                            }
                            if let Some(t) = a.get("trigger").and_then(|v| Trigger::parse(v)) {
                                if matches!(t, Trigger::Rising | Trigger::Falling) {
                                    r.trigger = t;
                                }
                            }
                            if let Some(v) = a.get("label") {
                                r.label = v.to_string();
                            }
                            r.label_font = a.get("labelfont").map(|v| v.to_string());
                            r.classic = a.get("appearance").is_some_and(|v| *v == "classic");
                            Some(Kind::ShiftReg(r))
                        }
                        ("#Memory", "Random") => {
                            let mut r = crate::std::random::RandomAttributes::default();
                            if let Some(v) = a.get("width") {
                                r.width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) =
                                a.get("seed").and_then(|v| crate::java::parse_int(v).ok())
                            {
                                r.seed = v;
                            }
                            if let Some(t) = a.get("trigger").and_then(|v| Trigger::parse(v)) {
                                if matches!(t, Trigger::Rising | Trigger::Falling) {
                                    r.trigger = t;
                                }
                            }
                            if let Some(v) = a.get("label") {
                                r.label = v.to_string();
                            }
                            r.label_font = a.get("labelfont").map(|v| v.to_string());
                            r.classic = a.get("appearance").is_some_and(|v| *v == "classic");
                            Some(Kind::Random(r))
                        }
                        ("#Memory", "Register") => {
                            let mut r = RegisterAttributes::default();
                            if let Some(v) = a.get("width") {
                                r.width = BitWidth::parse_attribute(v, 1, 64)
                                    .map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("trigger") {
                                if let Some(t) = Trigger::parse(v) {
                                    r.trigger = t;
                                }
                            }
                            if let Some(v) = a.get("label") {
                                r.label = v.to_string();
                            }
                            if let Some(v) = a.get("labelloc") {
                                if let Some(l) = LabelLoc::parse(v) {
                                    r.label_loc = l;
                                }
                            }
                            r.show_in_tab = a.get("showInTab").is_some_and(|v| *v == "true");
                            r.classic = a.get("appearance").is_some_and(|v| *v == "classic");
                            Some(Kind::Register(r))
                        }
                        ("#Base", "Text") => {
                            let mut t = crate::std::text::TextAttributes::default();
                            if let Some(v) = a.get("text") {
                                t.text = v.to_string();
                            }
                            if let Some(v) = a.get("font") {
                                t.font = v.to_string();
                            }
                            if let Some(c) = a.get("color").and_then(|v| io::color_from_string(v)) {
                                t.color = c;
                            }
                            if let Some(h) = a
                                .get("halign")
                                .and_then(|v| crate::std::text::halign_parse(v))
                            {
                                t.halign = h;
                            }
                            if let Some(h) = a
                                .get("valign")
                                .and_then(|v| crate::std::text::valign_parse(v))
                            {
                                t.valign = h;
                            }
                            Some(Kind::Text(t))
                        }
                        ("#Base", "Image") => {
                            let mut m = crate::std::image::ImageAttributes::default();
                            if let Some(v) = a.get("image") {
                                m.set_source(v);
                            }
                            // QUIRK (kept): `XmlReader.initAttributeSet` re-applies the default of every
                            // attribute missing from the file, so an absent width/height becomes 64 and
                            // counts as user-set: the image is NOT resized to its own dimensions.
                            for (name, w) in [("width", true), ("height", false)] {
                                let n = a
                                    .get(name)
                                    .and_then(|v| crate::java::parse_int(v).ok())
                                    .unwrap_or(64);
                                if w {
                                    m.set_width(n);
                                } else {
                                    m.set_height(n);
                                }
                            }
                            if let Some(v) = a
                                .get("scale")
                                .and_then(|v| crate::std::image::ImageScale::parse(v))
                            {
                                m.scale = v;
                            }
                            if let Some(v) = a.get("license") {
                                if crate::std::image::LICENSES.contains(v) {
                                    m.license = v.to_string();
                                }
                            }
                            if let Some(v) = a.get("attribution") {
                                m.attribution = v.to_string();
                            }
                            Some(Kind::Image(m))
                        }
                        ("#Wiring", "Splitter") => {
                            // The loader applies every attribute in list order; absent bit
                            // attributes take their default `which + 1` (ignored if > fanout).
                            let mut k = SplitterAttributes::new();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("fanout") {
                                k.set_fanout(crate::java::parse_int(v).map_err(|e| e.to_string())?);
                            }
                            if let Some(v) = a.get("incoming") {
                                k.set_incoming(
                                    BitWidth::parse(v).map_err(|e| e.to_string())?.width(),
                                );
                            }
                            if let Some(v) = a.get("appear") {
                                k.appear = Appear::parse(v).unwrap_or(Appear::Left);
                            }
                            if let Some(v) = a.get("spacing") {
                                k.spacing = crate::java::parse_int(v).map_err(|e| e.to_string())?;
                            }
                            for i in 0..k.incoming() {
                                let val = match a.get(format!("bit{i}").as_str()) {
                                    Some(v) if *v == "none" => 0,
                                    Some(v) => {
                                        1 + crate::java::parse_int(v).map_err(|e| e.to_string())?
                                    }
                                    None => i + 1,
                                };
                                k.set_bit(i as usize, val);
                            }
                            Some(Kind::Splitter(k))
                        }
                        ("#Wiring", "Pull Resistor") => {
                            let mut k = PullAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("pull") {
                                k.pull = match *v {
                                    "1" => Value::TRUE,
                                    "X" => Value::ERROR,
                                    _ => Value::FALSE,
                                };
                            }
                            Some(Kind::Pull(k))
                        }
                        ("#Wiring", "Constant") => {
                            let mut k = ConstantAttributes::default();
                            if let Some(v) = a.get("facing") {
                                k.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("width") {
                                k.set_width(BitWidth::parse(v).map_err(|e| e.to_string())?);
                            }
                            // QUIRK (kept): the loader applies *every* attribute in list order,
                            // using the default for ones missing from the file, so the value
                            // (default 1) is re-applied after the width: a 2-bit constant
                            // without a `value` attribute is 0b01, not sign-extended 0b11.
                            let n = match a.get("value") {
                                Some(v) => if let Some(h) = v.strip_prefix("0x") {
                                    i64::from_str_radix(h, 16)
                                        .or_else(|_| u64::from_str_radix(h, 16).map(|u| u as i64))
                                } else {
                                    v.parse::<i64>()
                                }
                                .map_err(|_| format!("bad constant value {v}"))?,
                                None => 1,
                            };
                            k.set_value(n);
                            Some(Kind::Constant(k))
                        }
                        ("#Gates", "NOT Gate") => {
                            let mut g = NotAttributes::default();
                            if let Some(v) = a.get("facing") {
                                g.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("size") {
                                g.size = v.parse().map_err(|_| format!("bad size {v}"))?;
                            }
                            if let Some(v) = a.get("width") {
                                g.width = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("label") {
                                g.label = v.to_string();
                            }
                            Some(Kind::Not(g))
                        }
                        ("#Gates", "Buffer") => {
                            let mut g = BufferAttributes::default();
                            if let Some(v) = a.get("facing") {
                                g.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("width") {
                                g.width = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            g.out = out_behavior(a.get("out").copied());
                            if let Some(v) = a.get("label") {
                                g.label = v.to_string();
                            }
                            Some(Kind::Buffer(g))
                        }
                        ("#Gates", "Controlled Buffer") | ("#Gates", "Controlled Inverter") => {
                            let inv = name == "Controlled Inverter";
                            let mut g = CtlBufferAttributes::default();
                            if let Some(v) = a.get("facing") {
                                g.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("width") {
                                g.width = BitWidth::parse(v).map_err(|e| e.to_string())?;
                            }
                            if inv {
                                if let Some(v) = a.get("size") {
                                    g.size = v.parse().map_err(|_| format!("bad size {v}"))?;
                                }
                            }
                            g.left_handed = a.get("control").is_some_and(|v| *v == "left");
                            if let Some(v) = a.get("label") {
                                g.label = v.to_string();
                            }
                            Some(Kind::CtlBuffer(inv, g))
                        }
                        ("#Gates", "PLA") => {
                            let mut m = crate::std::pla::PlaAttributes::default();
                            if let Some(v) = a.get("facing") {
                                m.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            for (key, is_in) in [("in_width", true), ("out_width", false)] {
                                if let Some(v) = a.get(key) {
                                    let w = BitWidth::parse_attribute(v, 1, 32)
                                        .map_err(|e| e.to_string())?;
                                    if is_in {
                                        m.set_in_width(w);
                                    } else {
                                        m.set_out_width(w);
                                    }
                                }
                            }
                            if let Some(v) = a.get("label") {
                                m.label = v.to_string();
                            }
                            if let Some(v) = a.get("labelloc").and_then(|v| LabelLoc::parse(v)) {
                                m.label_loc = v;
                            }
                            m.label_font = a.get("labelfont").map(|v| v.to_string());
                            // QUIRK (kept): `PlaTable` has no `equals`, so the table is always
                            // loaded/saved; a table without rows is 2x2 and resets the widths.
                            if let Some(v) = a.get("table") {
                                let (t, _errors) = crate::std::pla::PlaTable::parse(v);
                                m.set_table(t);
                            }
                            Some(Kind::Pla(m))
                        }
                        ("#Gates", other) => {
                            match GateKind::ALL.into_iter().find(|k| k.name() == other) {
                                Some(k) => Some(Kind::Gate(k, gate_attrs(k, &a)?)),
                                None => None,
                            }
                        }
                        ("", _) => {
                            // a subcircuit instance: ports are filled in by
                            // `Project::refresh_subcircuits` once every circuit is known
                            let mut s = SubAttributes::new(name, SubInfo::default());
                            if let Some(v) = a.get("facing") {
                                s.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                            }
                            if let Some(v) = a.get("label") {
                                s.label = v.to_string();
                            }
                            if let Some(v) = a.get("labelloc") {
                                if let Ok(d) = Direction::parse(v) {
                                    s.label_loc = d;
                                }
                            }
                            if let Some(v) = a.get("labelfont") {
                                s.label_font = Some(v.to_string());
                            }
                            if let Some(v) = a.get("labelvisible") {
                                s.label_visible = *v == "true";
                            }
                            Some(Kind::Subcircuit(s))
                        }
                        (l, _) if file_keys.contains_key(l) => {
                            // a circuit of an external library, used as a subcircuit
                            let key = &file_keys[l];
                            if project
                                .lib_circuits
                                .iter()
                                .any(|x| x.lib_key.as_deref() == Some(key) && x.name == name)
                            {
                                let mut s = SubAttributes::new(name, SubInfo::default());
                                s.lib = Some(key.clone());
                                if let Some(v) = a.get("facing") {
                                    s.facing = Direction::parse(v).map_err(|e| e.to_string())?;
                                }
                                if let Some(v) = a.get("label") {
                                    s.label = v.to_string();
                                }
                                if let Some(v) = a.get("labelloc") {
                                    if let Ok(d) = Direction::parse(v) {
                                        s.label_loc = d;
                                    }
                                }
                                if let Some(v) = a.get("labelfont") {
                                    s.label_font = Some(v.to_string());
                                }
                                if let Some(v) = a.get("labelvisible") {
                                    s.label_visible = *v == "true";
                                }
                                Some(Kind::Subcircuit(s))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    match kind {
                        Some(k) => {
                            c.add_component(loc, k);
                        }
                        None => {
                            project.skipped.push(format!("{lib} {name} at {loc}"));
                            // keep it as an inert, saved-verbatim placeholder
                            let attrs: Vec<(String, String)> = n
                                .children()
                                .filter(|x| x.has_tag_name("a"))
                                .filter_map(|x| {
                                    Some((
                                        x.attribute("name")?.to_string(),
                                        x.attribute("val")
                                            .map(str::to_string)
                                            .or_else(|| x.text().map(str::to_string))
                                            .unwrap_or_default(),
                                    ))
                                })
                                .collect();
                            c.add_component(
                                loc,
                                Kind::Opaque(crate::circuit::OpaqueAttributes {
                                    lib_desc: lib.to_string(),
                                    name: name.to_string(),
                                    attrs,
                                }),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        project.circuits.push(c);
    }
    if project.circuits.is_empty() {
        return Err("project has no circuits".into());
    }
    // Subcircuit ports come from the appearance of the referenced circuit, then (as
    // `XmlReader` runs inside a transaction) `WireRepair` runs once everything is added.
    project.refresh_subcircuits();
    for c in &mut project.circuits {
        c.repair_wires();
    }
    Ok(project)
}

/// `SvgReader.getColor(hue, opacity)`
fn svg_color(hue: &str, opacity: &str) -> crate::gfx::Color {
    let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
    if hue.len() == 7 {
        let p = |a: usize, c: usize| u32::from_str_radix(&hue[a..c], 16).ok();
        if let (Some(rr), Some(gg), Some(bb)) = (p(1, 3), p(3, 5), p(5, 7)) {
            (r, g, b) = (rr, gg, bb);
        }
    }
    let mut alpha = 255u32;
    if !opacity.is_empty() {
        if let Ok(o) = opacity.replace(',', ".").parse::<f64>() {
            alpha = ((o * 255.0 + 0.5).floor() as i64).clamp(0, 255) as u32;
        }
    }
    crate::gfx::Color::from_argb((alpha << 24) | (r << 16) | (g << 8) | b)
}

/// The paint attributes `SvgReader.createShape` sets on a shape.
fn svg_paint(
    e: roxmltree::Node,
    fillable: bool,
) -> (
    crate::appearance::PaintType,
    i32,
    crate::gfx::Color,
    crate::gfx::Color,
) {
    use crate::appearance::PaintType;
    let attr = |n: &str| e.attribute(n).unwrap_or("");
    let (stroke, fill) = (attr("stroke"), attr("fill"));
    let paint = if !fillable {
        PaintType::Stroke
    } else if stroke.is_empty() || stroke == "none" {
        PaintType::Fill
    } else if fill == "none" {
        PaintType::Stroke
    } else {
        PaintType::StrokeFill
    };
    let sw = attr("stroke-width").parse::<i32>().unwrap_or(1);
    let stroke_color = if stroke == "none" {
        crate::gfx::Color::BLACK
    } else {
        svg_color(stroke, attr("stroke-opacity"))
    };
    let fill_hue = if fill.is_empty() { "#000000" } else { fill };
    let fill_color = if fill_hue == "none" {
        crate::gfx::Color::from_argb(0x00FF_FFFF) // DrawAttr default fill: transparent white
    } else {
        svg_color(fill_hue, attr("fill-opacity"))
    };
    (paint, sw, stroke_color, fill_color)
}

/// `AppearanceSvgReader.getLocation(elt, true)`: the centre of the element when it has a width and
/// a height (`Math.round(x + w / 2)`), otherwise its `x`/`y`; snapped.
fn appear_location(e: roxmltree::Node) -> Location {
    let f = |n: &str| e.attribute(n).and_then(|v| v.trim().parse::<f64>().ok());
    let round = |v: f64| (v + 0.5).floor() as i32;
    if let (Some(_), Some(_), Some(w), Some(h)) = (
        e.attribute("width"),
        e.attribute("height"),
        f("width"),
        f("height"),
    ) {
        let (x, y) = (f("x").unwrap_or(0.0), f("y").unwrap_or(0.0));
        return Location::create(round(x + w / 2.0), round(y + h / 2.0), true);
    }
    let int = |n: &str| {
        e.attribute(n)
            .and_then(|v| v.trim().parse::<i32>().ok())
            .unwrap_or(0)
    };
    Location::create(int("x"), int("y"), true)
}

/// Reads an `<appear>` element (`AppearanceSvgReader`): anchor, ports and shape bounds.
fn parse_appear(n: roxmltree::Node, xml: &str) -> CustomAppearance {
    use crate::data::Bounds;
    let mut out = CustomAppearance {
        raw: xml[n.range()].to_string(),
        ..Default::default()
    };
    let num = |e: roxmltree::Node, name: &str| -> i32 {
        e.attribute(name)
            .and_then(|v| v.parse::<f64>().ok())
            .map_or(0, |v| v.round() as i32)
    };
    let pair = |v: &str| -> Option<Location> {
        let v = v.trim().trim_start_matches('(').trim_end_matches(')');
        let (x, y) = v.split_once(',')?;
        Some(Location::create(
            x.trim().parse().ok()?,
            y.trim().parse().ok()?,
            false,
        ))
    };
    for e in n.children().filter(|e| e.is_element()) {
        match e.tag_name().name() {
            "circ-anchor" => {
                let facing = e
                    .attribute("facing")
                    .and_then(|v| Direction::parse(v).ok())
                    .unwrap_or(Direction::East);
                out.anchor = Some((appear_location(e), facing));
            }
            "circ-port" => {
                if let Some(pin) = e.attribute("pin").and_then(pair) {
                    out.ports.push((appear_location(e), pin));
                }
            }
            "rect" => {
                let sw = e
                    .attribute("stroke-width")
                    .and_then(|v| v.parse::<i32>().ok())
                    .unwrap_or(1);
                let filled = e.attribute("fill").is_some_and(|v| v != "none");
                let b = Bounds::create(num(e, "x"), num(e, "y"), num(e, "width"), num(e, "height"));
                out.shape_bounds.push(if sw < 2 || filled {
                    b
                } else {
                    b.expand(sw / 2)
                });
                let (paint, stroke_width, stroke_color, fill_color) = svg_paint(e, true);
                out.shapes.push(Shape::Svg(SvgShape {
                    kind: SvgKind::Rect {
                        x: num(e, "x"),
                        y: num(e, "y"),
                        w: num(e, "width"),
                        h: num(e, "height"),
                        rx: e.attribute("rx").map(|_| num(e, "rx")),
                    },
                    paint,
                    stroke_width,
                    stroke_color,
                    fill_color,
                }));
            }
            "text" => {
                let attr = |n: &str| e.attribute(n).unwrap_or("");
                let family = match attr("font-family") {
                    "Dialog" => "Dialog",
                    "monospaced" | "Monospaced" | "Courier" => "monospaced",
                    _ => "SansSerif",
                };
                let bold = attr("font-weight").to_lowercase().contains("bold");
                let size = attr("font-size").parse::<i32>().unwrap_or(12);
                let halign = match attr("text-anchor") {
                    "start" => -1,
                    "end" => 1,
                    _ => 0,
                };
                let valign = match attr("dominant-baseline") {
                    "top" => SvgVAlign::Top,
                    "bottom" => SvgVAlign::Bottom,
                    "alphabetic" => SvgVAlign::Baseline,
                    _ => SvgVAlign::Middle,
                };
                let (_, _, _, fill_color) = svg_paint(e, false);
                out.shapes.push(Shape::Svg(SvgShape {
                    kind: SvgKind::Text {
                        x: num(e, "x"),
                        y: num(e, "y"),
                        text: e.text().unwrap_or("").to_string(),
                        font: crate::gfx::Font { family, bold, size },
                        halign,
                        valign,
                    },
                    paint: crate::appearance::PaintType::Fill,
                    stroke_width: 0,
                    stroke_color: crate::gfx::Color::BLACK,
                    fill_color,
                }));
            }
            "line" => {
                let (x0, y0, x1, y1) = (num(e, "x1"), num(e, "y1"), num(e, "x2"), num(e, "y2"));
                out.shape_bounds.push(Bounds::create(
                    x0.min(x1),
                    y0.min(y1),
                    (x1 - x0).abs(),
                    (y1 - y0).abs(),
                ));
                let (_, stroke_width, stroke_color, _) = svg_paint(e, false);
                out.shapes.push(Shape::Svg(SvgShape {
                    kind: SvgKind::Line { x0, y0, x1, y1 },
                    paint: crate::appearance::PaintType::Stroke,
                    stroke_width,
                    stroke_color,
                    fill_color: crate::gfx::Color::BLACK,
                }));
            }
            "ellipse" => {
                let (cx, cy, rx, ry) = (num(e, "cx"), num(e, "cy"), num(e, "rx"), num(e, "ry"));
                out.shape_bounds
                    .push(Bounds::create(cx - rx, cy - ry, 2 * rx, 2 * ry));
                let (paint, stroke_width, stroke_color, fill_color) = svg_paint(e, true);
                out.shapes.push(Shape::Svg(SvgShape {
                    kind: SvgKind::Oval {
                        x: cx - rx,
                        y: cy - ry,
                        w: 2 * rx,
                        h: 2 * ry,
                    },
                    paint,
                    stroke_width,
                    stroke_color,
                    fill_color,
                }));
            }
            "path" => {
                // `SvgReader.createPath`: only "M x y Q x y x y" is supported
                let d = e.attribute("d").unwrap_or("");
                let rel = d.contains('q');
                let n: Vec<i32> = d
                    .split(|c: char| !(c.is_ascii_digit() || c == '-'))
                    .filter_map(|t| t.parse().ok())
                    .collect();
                if let [x0, y0, mut x1, mut y1, mut x2, mut y2] = n[..] {
                    if rel {
                        (x1, y1, x2, y2) = (x1 + x0, y1 + y0, x2 + x0, y2 + y0);
                    }
                    let (p0, ctrl, p2) = ((x0, y0), (x1, y1), (x2, y2));
                    out.shape_bounds
                        .push(crate::appearance::curve_bounds(p0, ctrl, p2));
                    let (paint, stroke_width, stroke_color, fill_color) = svg_paint(e, true);
                    out.shapes.push(Shape::Svg(SvgShape {
                        kind: SvgKind::Curve { p0, ctrl, p2 },
                        paint,
                        stroke_width,
                        stroke_color,
                        fill_color,
                    }));
                }
            }
            "polyline" | "polygon" => {
                let pts: Vec<Location> = e
                    .attribute("points")
                    .unwrap_or("")
                    .split_whitespace()
                    .filter_map(pair)
                    .collect();
                if !pts.is_empty() {
                    let x0 = pts.iter().map(|p| p.x()).min().unwrap();
                    let x1 = pts.iter().map(|p| p.x()).max().unwrap();
                    let y0 = pts.iter().map(|p| p.y()).min().unwrap();
                    let y1 = pts.iter().map(|p| p.y()).max().unwrap();
                    out.shape_bounds
                        .push(Bounds::create(x0, y0, x1 - x0, y1 - y0));
                    let (paint, stroke_width, stroke_color, fill_color) = svg_paint(e, true);
                    out.shapes.push(Shape::Svg(SvgShape {
                        kind: SvgKind::Poly {
                            xs: pts.iter().map(|p| p.x()).collect(),
                            ys: pts.iter().map(|p| p.y()).collect(),
                            closed: e.tag_name().name() == "polygon",
                        },
                        paint,
                        stroke_width,
                        stroke_color,
                        fill_color,
                    }));
                }
            }
            _ => {}
        }
    }
    out
}

fn out_name(o: OutputBehavior) -> &'static str {
    match o {
        OutputBehavior::Output01 => "01",
        OutputBehavior::Output0Z => "0Z",
        OutputBehavior::OutputZ1 => "Z1",
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn a(out: &mut String, indent: &str, name: &str, val: &str) {
    if val.contains('\n') {
        // `XmlWriter`: multi-line values are written as the element's text content.
        let t = val
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        out.push_str(&format!("{indent}<a name=\"{name}\">{t}</a>\n"));
        return;
    }
    out.push_str(&format!(
        "{indent}<a name=\"{}\" val=\"{}\"/>\n",
        name,
        esc(val)
    ));
}

pub fn write(project: &Project) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n");
    out.push_str("<project source=\"5.1.0dev\" version=\"1.0\">\n");
    out.push_str("  <lib desc=\"#Wiring\" name=\"0\"/>\n");
    out.push_str("  <lib desc=\"#Gates\" name=\"1\"/>\n");
    out.push_str("  <lib desc=\"#Memory\" name=\"2\"/>\n");
    out.push_str("  <lib desc=\"#Plexers\" name=\"3\"/>\n");
    out.push_str("  <lib desc=\"#I/O\" name=\"4\"/>\n");
    out.push_str("  <lib desc=\"#Arithmetic\" name=\"5\"/>\n");
    // libraries of components that are kept as placeholders
    let mut extra_libs: Vec<String> = project.libraries.iter().map(|l| l.desc.clone()).collect();
    for c in &project.circuits {
        for comp in &c.components {
            if let Kind::Opaque(o) = &comp.kind {
                if !o.lib_desc.is_empty() && !extra_libs.contains(&o.lib_desc) {
                    extra_libs.push(o.lib_desc.clone());
                }
            }
            if matches!(comp.kind, Kind::Text(_) | Kind::Image(_))
                && !extra_libs.iter().any(|d| d == "#Base")
            {
                extra_libs.push("#Base".to_string());
            }
            if matches!(comp.kind, Kind::Fp(..))
                && !extra_libs.iter().any(|d| d == crate::std::fparith::LIB)
            {
                extra_libs.push(crate::std::fparith::LIB.to_string());
            }
            if matches!(comp.kind, Kind::Buzzer(_))
                && !extra_libs
                    .iter()
                    .any(|d| d == crate::std::dotmatrix::EXTRA_LIB)
            {
                extra_libs.push(crate::std::dotmatrix::EXTRA_LIB.to_string());
            }
        }
    }
    for (i, d) in extra_libs.iter().enumerate() {
        out.push_str(&format!(
            "  <lib desc=\"{}\" name=\"{}\"/>\n",
            esc(d),
            6 + i
        ));
    }
    out.push_str(&format!("  <main name=\"{}\"/>\n", esc(&project.main)));
    out.push_str("  <options>\n");
    a(
        &mut out,
        "    ",
        "gateUndefined",
        if project.options.gate_undefined_error {
            "error"
        } else {
            "ignore"
        },
    );
    a(
        &mut out,
        "    ",
        "simlimit",
        &project.options.sim_limit.to_string(),
    );
    a(
        &mut out,
        "    ",
        "simrand",
        &project.options.sim_rand.to_string(),
    );
    out.push_str("  </options>\n");
    for c in &project.circuits {
        out.push_str(&format!("  <circuit name=\"{}\">\n", esc(&c.name)));
        a(&mut out, "    ", "appearance", c.attrs.appearance.name());
        a(&mut out, "    ", "circuit", &c.name);
        if !c.attrs.label.is_empty() {
            a(&mut out, "    ", "clabel", &c.attrs.label);
        }
        if c.attrs.label_up != Direction::East {
            a(&mut out, "    ", "clabelup", c.attrs.label_up.name());
        }
        a(
            &mut out,
            "    ",
            "circuitnamedboxfixedsize",
            if c.attrs.fixed_size { "true" } else { "false" },
        );
        a(
            &mut out,
            "    ",
            "simulationFrequency",
            &crate::java::double_to_string(c.attrs.sim_freq),
        );
        if let Some(custom) = &c.attrs.custom {
            out.push_str("    ");
            out.push_str(&custom.raw);
            out.push('\n');
        }
        let lib_numbers: HashMap<&str, String> = extra_libs
            .iter()
            .enumerate()
            .map(|(i, d)| (d.as_str(), (6 + i).to_string()))
            .collect();
        for comp in &c.components {
            let (lib, name) = match &comp.kind {
                Kind::Pin(_) => ("0", "Pin"),
                Kind::Clock(_) => ("0", "Clock"),
                Kind::Probe(_) => ("0", "Probe"),
                Kind::Power(_) => ("0", "Power"),
                Kind::Ground(_) => ("0", "Ground"),
                Kind::NoConnect(_) => ("0", "NoConnect"),
                Kind::Constant(_) => ("0", "Constant"),
                Kind::Pull(_) => ("0", "Pull Resistor"),
                Kind::Transistor(_) => ("0", "Transistor"),
                Kind::TransGate(_) => ("0", "Transmission Gate"),
                Kind::Tunnel(_) => ("0", "Tunnel"),
                Kind::Led(_)
                | Kind::Button(_)
                | Kind::Dip(_)
                | Kind::SevenSeg(_)
                | Kind::HexDigit(_)
                | Kind::Tty(_)
                | Kind::Keyboard(_)
                | Kind::Video(_)
                | Kind::DotMatrix(_)
                | Kind::Joystick(_) => ("4", comp.name()),
                Kind::Text(_) => (lib_numbers.get("#Base").map_or("", |s| s.as_str()), "Text"),
                Kind::Image(_) => (lib_numbers.get("#Base").map_or("", |s| s.as_str()), "Image"),
                Kind::Buzzer(_) => (
                    lib_numbers
                        .get(crate::std::dotmatrix::EXTRA_LIB)
                        .map_or("", |s| s.as_str()),
                    "Buzzer",
                ),
                Kind::Fp(..) => (
                    lib_numbers
                        .get(crate::std::fparith::LIB)
                        .map_or("", |s| s.as_str()),
                    comp.name(),
                ),
                Kind::Arith(..) | Kind::BitAdder(_) | Kind::BitFinder(_) => ("5", comp.name()),
                Kind::Counter(_) => ("2", "Counter"),
                Kind::Opaque(o) => (
                    if o.lib_desc.is_empty() {
                        ""
                    } else {
                        lib_numbers
                            .get(o.lib_desc.as_str())
                            .map_or("", |s| s.as_str())
                    },
                    comp.name(),
                ),
                Kind::Extender(_) => ("0", "Bit Extender"),
                Kind::BitSelector(_) => ("3", "BitSelector"),
                Kind::Priority(_) => ("3", "Priority Encoder"),
                Kind::Subcircuit(sa) => match &sa.lib {
                    None => ("", comp.name()),
                    Some(key) => (
                        project
                            .libraries
                            .iter()
                            .find(|l| &l.key == key)
                            .and_then(|l| lib_numbers.get(l.desc.as_str()))
                            .map_or("", |s| s.as_str()),
                        comp.name(),
                    ),
                },
                Kind::Splitter(_) => ("0", "Splitter"),
                Kind::FlipFlop(..) => ("2", comp.name()),
                Kind::Plexer(k, _) => ("3", k.name()),
                Kind::Register(_) => ("2", "Register"),
                Kind::ShiftReg(_) => ("2", "Shift Register"),
                Kind::Random(_) => ("2", "Random"),
                Kind::Pla(_) => ("1", "PLA"),
                Kind::Por(_) => ("0", "POR"),
                Kind::Rtc(_) => ("4", "RealTimeClock"),
                Kind::Telnet(_) => ("4", "Telnet"),
                Kind::Ram(_) => ("2", "RAM"),
                Kind::Buffer(_) => ("1", "Buffer"),
                Kind::CtlBuffer(..) => ("1", comp.name()),
                Kind::Rom(_) => ("2", "ROM"),
                Kind::Not(_) => ("1", "NOT Gate"),
                Kind::Gate(k, _) => ("1", k.name()),
            };
            let mut attrs = String::new();
            match &comp.kind {
                Kind::Pin(p) => {
                    let d = PinAttributes::new(false);
                    if p.facing != d.facing {
                        a(&mut attrs, "      ", "facing", p.facing.name());
                    }
                    if p.output {
                        a(&mut attrs, "      ", "type", "output");
                    }
                    if !p.label.is_empty() {
                        a(&mut attrs, "      ", "label", &p.label);
                    }
                    if p.width != d.width {
                        a(&mut attrs, "      ", "width", &p.width.to_string());
                    }
                    if p.tristate || p.pull.is_some() {
                        a(
                            &mut attrs,
                            "      ",
                            "behavior",
                            crate::circuit::pin_behavior_name(p),
                        );
                    }
                    if p.radix != crate::std::wiring::Radix::R2 {
                        a(&mut attrs, "      ", "radix", p.radix.save_name());
                    }
                    if p.new_appearance {
                        a(&mut attrs, "      ", "appearance", "NewPins");
                    }
                    if p.initial != 0 && !p.output && !p.tristate {
                        a(
                            &mut attrs,
                            "      ",
                            "initial",
                            &format!("0x{:x}", p.initial),
                        );
                    }
                }
                Kind::NoConnect(w) => {
                    if *w != BitWidth::ONE {
                        a(&mut attrs, "      ", "width", &w.to_string());
                    }
                }
                Kind::Power(k) | Kind::Ground(k) => {
                    let d = if matches!(comp.kind, Kind::Ground(_)) {
                        SupplyAttributes::ground()
                    } else {
                        SupplyAttributes::power()
                    };
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.width != d.width {
                        a(&mut attrs, "      ", "width", &k.width.to_string());
                    }
                }
                Kind::Buffer(g) => {
                    let d = BufferAttributes::default();
                    if g.facing != d.facing {
                        a(&mut attrs, "      ", "facing", g.facing.name());
                    }
                    if g.width != d.width {
                        a(&mut attrs, "      ", "width", &g.width.to_string());
                    }
                    if g.out != d.out {
                        a(&mut attrs, "      ", "out", out_name(g.out));
                    }
                    if !g.label.is_empty() {
                        a(&mut attrs, "      ", "label", &g.label);
                    }
                }
                Kind::CtlBuffer(inv, g) => {
                    let d = CtlBufferAttributes::default();
                    if g.facing != d.facing {
                        a(&mut attrs, "      ", "facing", g.facing.name());
                    }
                    if g.width != d.width {
                        a(&mut attrs, "      ", "width", &g.width.to_string());
                    }
                    if *inv && g.size != d.size {
                        a(&mut attrs, "      ", "size", &g.size.to_string());
                    }
                    if g.left_handed != d.left_handed {
                        a(&mut attrs, "      ", "control", "left");
                    }
                    if !g.label.is_empty() {
                        a(&mut attrs, "      ", "label", &g.label);
                    }
                }
                Kind::Ram(m) | Kind::Rom(m) => {
                    for id in m.attributes() {
                        if id == MemAttrId::LabelFont && m.label_font.is_none() {
                            continue;
                        }
                        let val = m.attr_string(id);
                        // `dflt == null || (!dflt.equals(val) && !defaultValue.equals(newValue))`
                        if m.default_string(id).as_deref() != Some(val.as_str()) {
                            a(&mut attrs, "      ", id.name(), &val);
                        }
                    }
                }
                Kind::Register(r) => {
                    let d = RegisterAttributes::default();
                    if r.width != d.width {
                        a(&mut attrs, "      ", "width", &r.width.to_string());
                    }
                    if r.trigger != d.trigger {
                        a(&mut attrs, "      ", "trigger", r.trigger.name());
                    }
                    if !r.label.is_empty() {
                        a(&mut attrs, "      ", "label", &r.label);
                    }
                    if r.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", r.label_loc.name());
                    }
                    if r.show_in_tab {
                        a(&mut attrs, "      ", "showInTab", "true");
                    }
                    if r.classic {
                        a(&mut attrs, "      ", "appearance", "classic");
                    }
                }
                Kind::DotMatrix(k) => {
                    let d = if k.bar {
                        crate::std::dotmatrix::DotMatrixAttributes::led_bar()
                    } else {
                        crate::std::dotmatrix::DotMatrixAttributes::default()
                    };
                    if k.bar {
                        if k.facing != d.facing {
                            a(&mut attrs, "      ", "facing", k.facing.name());
                        }
                        if k.height != d.height {
                            a(&mut attrs, "      ", "height", &k.height.to_string());
                        }
                    }
                    if k.input != d.input {
                        a(&mut attrs, "      ", "inputtype", k.input.name());
                    }
                    if k.cols != d.cols {
                        a(&mut attrs, "      ", "matrixcols", &k.cols.to_string());
                    }
                    if k.rows != d.rows {
                        a(&mut attrs, "      ", "matrixrows", &k.rows.to_string());
                    }
                    if k.select_top_right != d.select_top_right {
                        a(&mut attrs, "      ", "selloc", "tr");
                    }
                    if k.on_color != d.on_color {
                        a(
                            &mut attrs,
                            "      ",
                            "color",
                            &io::color_to_string(k.on_color),
                        );
                    }
                    if k.off_color != d.off_color {
                        a(
                            &mut attrs,
                            "      ",
                            "offcolor",
                            &io::color_to_string(k.off_color),
                        );
                    }
                    if k.persist != d.persist {
                        a(&mut attrs, "      ", "persist", &k.persist.to_string());
                    }
                    if k.shape != d.shape {
                        a(&mut attrs, "      ", "dotshape", k.shape.name());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if k.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", k.label_loc.name());
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if let Some(f) = &k.label_color {
                        a(&mut attrs, "      ", "labelcolor", f);
                    }
                    if k.label_visible != d.label_visible {
                        a(
                            &mut attrs,
                            "      ",
                            "labelvisible",
                            &k.label_visible.to_string(),
                        );
                    }
                }
                Kind::Joystick(k) => {
                    let d = crate::std::dotmatrix::JoystickAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.bits != d.bits {
                        a(&mut attrs, "      ", "bits", &k.bits.to_string());
                    }
                    if k.color != d.color {
                        a(&mut attrs, "      ", "color", &io::color_to_string(k.color));
                    }
                    if k.background != d.background {
                        a(
                            &mut attrs,
                            "      ",
                            "bg",
                            &io::color_to_string(k.background),
                        );
                    }
                }
                Kind::Buzzer(k) => {
                    let d = crate::std::dotmatrix::BuzzerAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.select_top_right {
                        a(&mut attrs, "      ", "selloc", "tr");
                    }
                    if k.dhz {
                        a(&mut attrs, "      ", "freq_measure", "dHz");
                    }
                    if k.vol_width != d.vol_width {
                        a(&mut attrs, "      ", "vol_width", &k.vol_width.to_string());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if k.waveform != d.waveform {
                        a(&mut attrs, "      ", "waveform", k.waveform.name());
                    }
                    if k.channel != d.channel {
                        a(&mut attrs, "      ", "channel", &k.channel.to_string());
                    }
                    if k.smooth_level != d.smooth_level {
                        a(
                            &mut attrs,
                            "      ",
                            "smooth_level",
                            &k.smooth_level.to_string(),
                        );
                    }
                    if k.smooth_width != d.smooth_width {
                        a(
                            &mut attrs,
                            "      ",
                            "smooth_width",
                            &k.smooth_width.to_string(),
                        );
                    }
                }
                Kind::ShiftReg(r) => {
                    let d = crate::std::shiftreg::ShiftAttributes::default();
                    if r.width != d.width {
                        a(&mut attrs, "      ", "width", &r.width.to_string());
                    }
                    if r.length != d.length {
                        a(&mut attrs, "      ", "length", &r.length.to_string());
                    }
                    if r.parallel != d.parallel {
                        a(&mut attrs, "      ", "parallel", &r.parallel.to_string());
                    }
                    if r.trigger != d.trigger {
                        a(&mut attrs, "      ", "trigger", r.trigger.name());
                    }
                    if !r.label.is_empty() {
                        a(&mut attrs, "      ", "label", &r.label);
                    }
                    if let Some(f) = &r.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if r.classic {
                        a(&mut attrs, "      ", "appearance", "classic");
                    }
                }
                Kind::Telnet(m) => {
                    let d = crate::std::telnet::TelnetAttributes::default();
                    if m.mode != d.mode {
                        a(&mut attrs, "      ", "telnetMode", "true");
                    }
                    if m.port != d.port {
                        a(&mut attrs, "      ", "port", &m.port.to_string());
                    }
                    if m.buflen != d.buflen {
                        a(&mut attrs, "      ", "buflen", &m.buflen.to_string());
                    }
                    if m.falling {
                        a(&mut attrs, "      ", "trigger", "falling");
                    }
                    if !m.label.is_empty() {
                        a(&mut attrs, "      ", "label", &m.label);
                    }
                    if m.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", m.label_loc.name());
                    }
                    if let Some(f) = &m.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                }
                Kind::Rtc(m) => {
                    let d = crate::std::rtc::RtcAttributes::default();
                    if m.facing != d.facing {
                        a(&mut attrs, "      ", "facing", m.facing.name());
                    }
                    if m.seconds != d.seconds {
                        a(
                            &mut attrs,
                            "      ",
                            "timeType",
                            if m.seconds { "2" } else { "1" },
                        );
                    }
                    if m.narrow != d.narrow {
                        a(
                            &mut attrs,
                            "      ",
                            "porsize",
                            if m.narrow { "2" } else { "1" },
                        );
                    }
                }
                Kind::Por(m) => {
                    let d = crate::std::por::PorAttributes::default();
                    if m.facing != d.facing {
                        a(&mut attrs, "      ", "facing", m.facing.name());
                    }
                    if m.size != d.size {
                        a(&mut attrs, "      ", "porsize", m.size.id());
                    }
                    if m.high_to_low != d.high_to_low {
                        a(
                            &mut attrs,
                            "      ",
                            "porTransition",
                            crate::std::por::transition_id(m.high_to_low),
                        );
                    }
                    if m.duration != d.duration {
                        a(
                            &mut attrs,
                            "      ",
                            "PorHighDuration",
                            &m.duration.to_string(),
                        );
                    }
                }
                Kind::Pla(m) => {
                    let d = crate::std::pla::PlaAttributes::default();
                    if m.facing != d.facing {
                        a(&mut attrs, "      ", "facing", m.facing.name());
                    }
                    if m.in_width != d.in_width {
                        a(&mut attrs, "      ", "in_width", &m.in_width.to_string());
                    }
                    if m.out_width != d.out_width {
                        a(&mut attrs, "      ", "out_width", &m.out_width.to_string());
                    }
                    a(&mut attrs, "      ", "table", &m.table.to_standard_string());
                    if !m.label.is_empty() {
                        a(&mut attrs, "      ", "label", &m.label);
                    }
                    if m.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", m.label_loc.name());
                    }
                    if let Some(f) = &m.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                }
                Kind::Random(r) => {
                    let d = crate::std::random::RandomAttributes::default();
                    if r.width != d.width {
                        a(&mut attrs, "      ", "width", &r.width.to_string());
                    }
                    if r.seed != d.seed {
                        a(&mut attrs, "      ", "seed", &r.seed.to_string());
                    }
                    if r.trigger != d.trigger {
                        a(&mut attrs, "      ", "trigger", r.trigger.name());
                    }
                    if !r.label.is_empty() {
                        a(&mut attrs, "      ", "label", &r.label);
                    }
                    if let Some(f) = &r.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if r.classic {
                        a(&mut attrs, "      ", "appearance", "classic");
                    }
                }
                Kind::Plexer(k, p) => {
                    // `XmlWriter`: write every attribute that differs from the factory default
                    // for the current version, in attribute-list order.
                    let d = PlexerAttributes::new(*k);
                    let cur = LogisimVersion::current();
                    let d_enable = PlexerAttributes::default_enable_for_version(*k, &cur);
                    if p.facing != d.facing {
                        a(&mut attrs, "      ", "facing", p.facing.name());
                    }
                    if *k == PlexKind::Mux && p.wide != d.wide {
                        a(
                            &mut attrs,
                            "      ",
                            "size",
                            if p.wide { "40" } else { "20" },
                        );
                    }
                    if p.select_top_right != d.select_top_right {
                        a(
                            &mut attrs,
                            "      ",
                            "selloc",
                            if p.select_top_right { "tr" } else { "bl" },
                        );
                    }
                    if p.select != d.select {
                        a(&mut attrs, "      ", "select", &p.select.to_string());
                    }
                    if *k != PlexKind::Decoder && p.width != d.width {
                        a(&mut attrs, "      ", "width", &p.width.to_string());
                    }
                    if *k != PlexKind::Mux && p.tristate != d.tristate {
                        a(&mut attrs, "      ", "tristate", &p.tristate.to_string());
                    }
                    if p.disabled_zero != d.disabled_zero {
                        a(
                            &mut attrs,
                            "      ",
                            "disabled",
                            if p.disabled_zero { "0" } else { "Z" },
                        );
                    }
                    if p.enable != d_enable {
                        a(&mut attrs, "      ", "enable", &p.enable.to_string());
                    }
                }
                Kind::FlipFlop(_, f) => {
                    let d = FlipFlopAttributes::default();
                    if f.trigger != d.trigger {
                        a(&mut attrs, "      ", "trigger", f.trigger.name());
                    }
                    if !f.label.is_empty() {
                        a(&mut attrs, "      ", "label", &f.label);
                    }
                    if f.classic {
                        a(&mut attrs, "      ", "appearance", "classic");
                    }
                }
                Kind::Splitter(k) => {
                    let d = SplitterAttributes::new();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.fanout != d.fanout {
                        a(&mut attrs, "      ", "fanout", &k.fanout.to_string());
                    }
                    if k.incoming() != d.incoming() {
                        a(&mut attrs, "      ", "incoming", &k.incoming().to_string());
                    }
                    if k.appear != d.appear {
                        a(&mut attrs, "      ", "appear", k.appear.name());
                    }
                    if k.spacing != d.spacing {
                        a(&mut attrs, "      ", "spacing", &k.spacing.to_string());
                    }
                    for (i, &b) in k.bit_end.iter().enumerate() {
                        // `BitOutAttribute.getDefault()` is `which + 1`.
                        if b != i as i32 + 1 {
                            let v = if b == 0 {
                                "none".to_string()
                            } else {
                                (b - 1).to_string()
                            };
                            a(&mut attrs, "      ", &format!("bit{i}"), &v);
                        }
                    }
                }
                Kind::Image(m) => {
                    let d = crate::std::image::ImageAttributes::default();
                    if !m.source.is_empty() {
                        // `ImageSourceAttribute.toStandardString`: no line breaks
                        let v: String = m
                            .source
                            .chars()
                            .filter(|c| *c != '\r' && *c != '\n')
                            .collect();
                        a(&mut attrs, "      ", "image", &v);
                    }
                    if m.width != d.width {
                        a(&mut attrs, "      ", "width", &m.width.to_string());
                    }
                    if m.height != d.height {
                        a(&mut attrs, "      ", "height", &m.height.to_string());
                    }
                    if m.scale != d.scale {
                        a(&mut attrs, "      ", "scale", m.scale.name());
                    }
                    if m.license != d.license {
                        a(&mut attrs, "      ", "license", &m.license);
                    }
                    if !m.attribution.is_empty() {
                        a(&mut attrs, "      ", "attribution", &m.attribution);
                    }
                }
                Kind::Text(t) => {
                    let d = crate::std::text::TextAttributes::default();
                    if !t.text.is_empty() {
                        a(&mut attrs, "      ", "text", &t.text);
                    }
                    if t.font != d.font {
                        a(&mut attrs, "      ", "font", &t.font);
                    }
                    if t.color != d.color {
                        a(&mut attrs, "      ", "color", &io::color_to_string(t.color));
                    }
                    if t.halign != d.halign {
                        a(
                            &mut attrs,
                            "      ",
                            "halign",
                            crate::std::text::halign_name(t.halign),
                        );
                    }
                    if t.valign != d.valign {
                        a(
                            &mut attrs,
                            "      ",
                            "valign",
                            crate::std::text::valign_name(t.valign),
                        );
                    }
                }
                Kind::Opaque(o) => {
                    for (k, v) in &o.attrs {
                        a(&mut attrs, "      ", k, v);
                    }
                }
                Kind::Extender(k) => {
                    let d = ExtenderAttributes::default();
                    if k.in_width != d.in_width {
                        a(&mut attrs, "      ", "in_width", &k.in_width.to_string());
                    }
                    if k.out_width != d.out_width {
                        a(&mut attrs, "      ", "out_width", &k.out_width.to_string());
                    }
                    if k.ty != d.ty {
                        a(&mut attrs, "      ", "type", k.ty.name());
                    }
                }
                Kind::BitSelector(k) => {
                    let d = BitSelAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.select_top_right != d.select_top_right {
                        a(&mut attrs, "      ", "selloc", "tr");
                    }
                    if k.width != d.width {
                        a(&mut attrs, "      ", "width", &k.width.to_string());
                    }
                    if k.group != d.group {
                        a(&mut attrs, "      ", "group", &k.group.to_string());
                    }
                }
                Kind::Priority(k) => {
                    let d = PriorityAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.select != d.select {
                        a(&mut attrs, "      ", "select", &k.select.to_string());
                    }
                    if k.disabled_zero != d.disabled_zero {
                        a(&mut attrs, "      ", "disabled", "Z");
                    }
                }
                Kind::Counter(k) => {
                    let d = CounterAttributes::default();
                    if k.width != d.width {
                        a(&mut attrs, "      ", "width", &k.width.to_string());
                    }
                    // `max` is written when it differs from the *factory default* (0xff)
                    if k.max != d.max {
                        a(&mut attrs, "      ", "max", &format!("0x{:x}", k.max));
                    }
                    if k.on_goal != d.on_goal {
                        a(&mut attrs, "      ", "ongoal", k.on_goal.name());
                    }
                    if k.trigger != d.trigger {
                        a(&mut attrs, "      ", "trigger", k.trigger.name());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if k.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", k.label_loc.name());
                    }
                    if k.show_in_tab {
                        a(&mut attrs, "      ", "showInTab", "true");
                    }
                    if k.classic {
                        a(&mut attrs, "      ", "appearance", "classic");
                    }
                }
                Kind::Tty(k) => {
                    let d = crate::std::tty::TtyAttributes::default();
                    if k.rows != d.rows {
                        a(&mut attrs, "      ", "rows", &k.rows.to_string());
                    }
                    if k.cols != d.cols {
                        a(&mut attrs, "      ", "cols", &k.cols.to_string());
                    }
                    if k.trigger != d.trigger {
                        a(&mut attrs, "      ", "trigger", k.trigger.name());
                    }
                    if k.color != d.color {
                        a(&mut attrs, "      ", "color", &io::color_to_string(k.color));
                    }
                    if k.background != d.background {
                        a(
                            &mut attrs,
                            "      ",
                            "bg",
                            &io::color_to_string(k.background),
                        );
                    }
                }
                Kind::Video(k) => {
                    // `XmlWriter.addAttributeSetContent` writes the non-default values
                    // (`resolution` is never saved: `isToSave`), and `XmlWriter.sort` then
                    // orders the `<a>` elements by name.
                    let d = crate::std::video::VideoAttributes::default();
                    // PORT EXTENSION (sorts before `color`)
                    if k.buffered && k.buffers != d.buffers {
                        a(&mut attrs, "      ", "buffers", &k.buffers.to_string());
                    }
                    if k.color != d.color {
                        a(&mut attrs, "      ", "color", k.color.name());
                    }
                    if k.blink != d.blink {
                        a(&mut attrs, "      ", "cursor", crate::std::video::BLINK_NO);
                    }
                    if k.height != d.height {
                        a(&mut attrs, "      ", "height", &k.height.to_string());
                    }
                    if k.reset_sync != d.reset_sync {
                        a(&mut attrs, "      ", "reset", crate::std::video::RESET_SYNC);
                    }
                    if k.scale != d.scale {
                        a(&mut attrs, "      ", "scale", &k.scale.to_string());
                    }
                    if k.width != d.width {
                        a(&mut attrs, "      ", "width", &k.width.to_string());
                    }
                }
                Kind::Keyboard(k) => {
                    let d = crate::std::tty::KeyboardAttributes::default();
                    if k.buflen != d.buflen {
                        a(&mut attrs, "      ", "buflen", &k.buflen.to_string());
                    }
                    if k.trigger != d.trigger {
                        a(&mut attrs, "      ", "trigger", k.trigger.name());
                    }
                }
                Kind::Fp(k, m) => {
                    let d = FpAttributes::new(*k);
                    if k.has_int_width() && m.int_width != d.int_width {
                        a(&mut attrs, "      ", "width", &m.int_width.to_string());
                    }
                    if m.fp_width != d.fp_width {
                        a(&mut attrs, "      ", "fpwidth", &m.fp_width.to_string());
                    }
                    if m.width_in != d.width_in {
                        a(&mut attrs, "      ", "fpwidthin", &m.width_in.to_string());
                    }
                    if m.width_out != d.width_out {
                        a(&mut attrs, "      ", "fpwidthout", &m.width_out.to_string());
                    }
                    if let Some((name, _, choices)) = k.mode_attr() {
                        if m.mode != d.mode {
                            a(&mut attrs, "      ", name, choices[m.mode].0);
                        }
                    }
                    if m.value.to_bits() != d.value.to_bits() {
                        a(
                            &mut attrs,
                            "      ",
                            "value",
                            &crate::java::double_to_string(m.value),
                        );
                    }
                }
                Kind::Arith(k, m) => {
                    let d = ArithAttributes::new(*k);
                    if m.width != d.width {
                        a(&mut attrs, "      ", "width", &m.width.to_string());
                    }
                    if k.has_mode() && m.mode != d.mode {
                        a(&mut attrs, "      ", "mode", m.mode.name());
                    }
                    if *k == ArithKind::Shifter && m.shift != d.shift {
                        a(&mut attrs, "      ", "shift", m.shift.name());
                    }
                }
                Kind::BitAdder(m) => {
                    let d = arith::BitAdderAttributes::default();
                    if m.width != d.width {
                        a(&mut attrs, "      ", "width", &m.width.to_string());
                    }
                    if m.inputs != d.inputs {
                        a(&mut attrs, "      ", "inputs", &m.inputs.to_string());
                    }
                }
                Kind::Transistor(m) | Kind::TransGate(m) => {
                    let d = transistor::TransAttributes::default();
                    if matches!(comp.kind, Kind::Transistor(_)) && m.n_type != d.n_type {
                        a(
                            &mut attrs,
                            "      ",
                            "type",
                            if m.n_type { "n" } else { "p" },
                        );
                    }
                    if m.facing != d.facing {
                        a(&mut attrs, "      ", "facing", m.facing.name());
                    }
                    if m.select_top_right != d.select_top_right {
                        a(
                            &mut attrs,
                            "      ",
                            "selloc",
                            if m.select_top_right { "tr" } else { "bl" },
                        );
                    }
                    if m.width != d.width {
                        a(&mut attrs, "      ", "width", &m.width.to_string());
                    }
                }
                Kind::BitFinder(m) => {
                    let d = arith::BitFinderAttributes::default();
                    if m.width != d.width {
                        a(&mut attrs, "      ", "width", &m.width.to_string());
                    }
                    if m.ty != d.ty {
                        a(&mut attrs, "      ", "type", m.ty.name());
                    }
                }
                Kind::SevenSeg(k) | Kind::HexDigit(k) => {
                    let d = SegmentAttributes::default();
                    let hex = matches!(comp.kind, Kind::HexDigit(_));
                    if k.on_color != d.on_color {
                        a(
                            &mut attrs,
                            "      ",
                            "color",
                            &io::color_to_string(k.on_color),
                        );
                    }
                    if k.off_color != d.off_color {
                        a(
                            &mut attrs,
                            "      ",
                            "offcolor",
                            &io::color_to_string(k.off_color),
                        );
                    }
                    if k.background != d.background {
                        a(
                            &mut attrs,
                            "      ",
                            "bg",
                            &io::color_to_string(k.background),
                        );
                    }
                    if !hex && k.active_high != d.active_high {
                        a(&mut attrs, "      ", "active", &k.active_high.to_string());
                    }
                    if k.dp != d.dp {
                        a(&mut attrs, "      ", "decimalPoint", &k.dp.to_string());
                    }
                    if !hex && k.bus_input {
                        a(&mut attrs, "      ", "inputmode", "bus");
                    }
                    if !hex && k.bus_side != d.bus_side {
                        a(&mut attrs, "      ", "busside", k.bus_side.name());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if k.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", k.label_loc.name());
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if k.label_visible != d.label_visible {
                        a(
                            &mut attrs,
                            "      ",
                            "labelvisible",
                            &k.label_visible.to_string(),
                        );
                    }
                }
                Kind::Led(k) => {
                    let d = LedAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.on_color != d.on_color {
                        a(
                            &mut attrs,
                            "      ",
                            "color",
                            &io::color_to_string(k.on_color),
                        );
                    }
                    if k.off_color != d.off_color {
                        a(
                            &mut attrs,
                            "      ",
                            "offcolor",
                            &io::color_to_string(k.off_color),
                        );
                    }
                    if k.active_high != d.active_high {
                        a(&mut attrs, "      ", "active", &k.active_high.to_string());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if k.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", k.label_loc.name());
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if let Some(f) = &k.label_color {
                        a(&mut attrs, "      ", "labelcolor", f);
                    }
                    if !k.label_visible {
                        a(&mut attrs, "      ", "labelvisible", "false");
                    }
                }
                Kind::Button(k) => {
                    let d = ButtonAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.color != d.color {
                        a(&mut attrs, "      ", "color", &io::color_to_string(k.color));
                    }
                    if k.passive {
                        a(&mut attrs, "      ", "press", "passive");
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if k.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", k.label_loc.name());
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if let Some(f) = &k.label_color {
                        a(&mut attrs, "      ", "labelcolor", f);
                    }
                    if !k.label_visible {
                        a(&mut attrs, "      ", "labelvisible", "false");
                    }
                }
                Kind::Dip(k) => {
                    let d = DipAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if k.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", k.label_loc.name());
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if let Some(f) = &k.label_color {
                        a(&mut attrs, "      ", "labelcolor", f);
                    }
                    if !k.label_visible {
                        a(&mut attrs, "      ", "labelvisible", "false");
                    }
                    if k.size != d.size {
                        a(&mut attrs, "      ", "number", &k.size.to_string());
                    }
                    if k.reset != d.reset {
                        a(&mut attrs, "      ", "resetbehavior", k.reset.name());
                    }
                    if k.positions != d.positions {
                        a(
                            &mut attrs,
                            "      ",
                            "positions",
                            &format!("0x{:x}", k.positions),
                        );
                    }
                }
                Kind::Subcircuit(s) => {
                    let d = SubAttributes::new(&s.name, s.info.clone());
                    if s.facing != d.facing {
                        a(&mut attrs, "      ", "facing", s.facing.name());
                    }
                    if !s.label.is_empty() {
                        a(&mut attrs, "      ", "label", &s.label);
                    }
                    if s.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", s.label_loc.name());
                    }
                    if let Some(f) = &s.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if !s.label_visible {
                        a(&mut attrs, "      ", "labelvisible", "false");
                    }
                }
                Kind::Tunnel(t) => {
                    let d = TunnelAttributes::default();
                    if t.facing != d.facing {
                        a(&mut attrs, "      ", "facing", t.facing.name());
                    }
                    if t.width != d.width {
                        a(&mut attrs, "      ", "width", &t.width.to_string());
                    }
                    if !t.label.is_empty() {
                        a(&mut attrs, "      ", "label", &t.label);
                    }
                    if let Some(f) = &t.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                }
                Kind::Pull(k) => {
                    let d = PullAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.pull != d.pull {
                        a(
                            &mut attrs,
                            "      ",
                            "pull",
                            if k.pull == Value::TRUE { "1" } else { "X" },
                        );
                    }
                }
                Kind::Constant(k) => {
                    let d = ConstantAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.width != d.width {
                        a(&mut attrs, "      ", "width", &k.width.to_string());
                    }
                    if k.value != d.value {
                        a(
                            &mut attrs,
                            "      ",
                            "value",
                            &format!("0x{:x}", k.value.to_long_value()),
                        );
                    }
                }
                Kind::Clock(k) => {
                    let d = ClockAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.high != d.high {
                        a(&mut attrs, "      ", "highDuration", &k.high.to_string());
                    }
                    if k.low != d.low {
                        a(&mut attrs, "      ", "lowDuration", &k.low.to_string());
                    }
                    if k.phase != d.phase {
                        a(&mut attrs, "      ", "phaseOffset", &k.phase.to_string());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if k.new_appearance {
                        a(&mut attrs, "      ", "appearance", "NewPins");
                    }
                }
                Kind::Probe(k) => {
                    let d = crate::std::wiring::ProbeAttributes::default();
                    if k.facing != d.facing {
                        a(&mut attrs, "      ", "facing", k.facing.name());
                    }
                    if k.radix != d.radix {
                        a(&mut attrs, "      ", "radix", k.radix.save_name());
                    }
                    if !k.label.is_empty() {
                        a(&mut attrs, "      ", "label", &k.label);
                    }
                    if k.label_loc != d.label_loc {
                        a(&mut attrs, "      ", "labelloc", k.label_loc.name());
                    }
                    if let Some(f) = &k.label_font {
                        a(&mut attrs, "      ", "labelfont", f);
                    }
                    if k.new_appearance {
                        a(&mut attrs, "      ", "appearance", "NewPins");
                    }
                }
                Kind::Not(g) => {
                    let d = NotAttributes::default();
                    if g.facing != d.facing {
                        a(&mut attrs, "      ", "facing", g.facing.name());
                    }
                    if !g.label.is_empty() {
                        a(&mut attrs, "      ", "label", &g.label);
                    }
                    if g.size != d.size {
                        a(&mut attrs, "      ", "size", &g.size.to_string());
                    }
                    if g.width != d.width {
                        a(&mut attrs, "      ", "width", &g.width.to_string());
                    }
                }
                Kind::Gate(k, g) => {
                    let d = GateAttributes::new(k.is_xor());
                    if g.facing != d.facing {
                        a(&mut attrs, "      ", "facing", g.facing.name());
                    }
                    if g.inputs != d.inputs {
                        a(&mut attrs, "      ", "inputs", &g.inputs.to_string());
                    }
                    if !g.label.is_empty() {
                        a(&mut attrs, "      ", "label", &g.label);
                    }
                    for i in 0..g.inputs {
                        if (g.negated >> i) & 1 == 1 {
                            a(&mut attrs, "      ", &format!("negate{i}"), "true");
                        }
                    }
                    if g.size != d.size {
                        a(&mut attrs, "      ", "size", &g.size.to_string());
                    }
                    if g.width != d.width {
                        a(&mut attrs, "      ", "width", &g.width.to_string());
                    }
                    if g.xor != d.xor {
                        a(
                            &mut attrs,
                            "      ",
                            "xor",
                            if g.xor == Some(XorBehavior::Odd) {
                                "odd"
                            } else {
                                "1"
                            },
                        );
                    }
                }
            }
            let lib_attr = if lib.is_empty() {
                String::new()
            } else {
                format!("lib=\"{lib}\" ")
            };
            let name = esc(name);
            if attrs.is_empty() {
                out.push_str(&format!(
                    "    <comp {lib_attr}loc=\"{}\" name=\"{name}\"/>\n",
                    comp.loc
                ));
            } else {
                out.push_str(&format!(
                    "    <comp {lib_attr}loc=\"{}\" name=\"{name}\">\n{attrs}    </comp>\n",
                    comp.loc
                ));
            }
        }
        for w in &c.wires {
            out.push_str(&format!("    <wire from=\"{}\" to=\"{}\"/>\n", w.e0, w.e1));
        }
        out.push_str("  </circuit>\n");
    }
    out.push_str("</project>\n");
    out
}

/// Keeps `Value` import used for pin defaults in future readers.
#[allow(dead_code)]
fn _value_marker() -> Value {
    Value::FALSE
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<project source="4.1.0" version="1.0">
  <lib desc="#Wiring" name="0"/>
  <lib desc="#Gates" name="1"/>
  <main name="main"/>
  <circuit name="main">
    <comp lib="0" loc="(100,80)" name="Pin"><a name="label" val="x"/></comp>
    <comp lib="0" loc="(240,120)" name="Pin"><a name="facing" val="west"/><a name="type" val="output"/></comp>
    <comp lib="1" loc="(200,100)" name="AND Gate"><a name="inputs" val="3"/><a name="negate1" val="true"/></comp>
    <comp lib="0" loc="(150,80)" name="Probe"/>
    <wire from="(100,80)" to="(130,80)"/>
  </circuit>
</project>"##;

    #[test]
    fn constant_width_without_value_is_default_one() {
        let xml = r##"<project><lib desc="#Wiring" name="0"/><circuit name="main">
            <comp lib="0" loc="(100,700)" name="Constant"><a name="width" val="2"/></comp></circuit></project>"##;
        let p = read(xml).unwrap();
        match &p.circuits[0].components[0].kind {
            Kind::Constant(k) => assert_eq!(k.value.to_long_value(), 1),
            _ => panic!(),
        }
    }

    #[test]
    fn splitter_splits_and_merges_bits() {
        use crate::data::Location;
        use crate::sim::Simulation;
        // 4-bit constant 0b1010 -> splitter (4 ends, one bit each, left-handed) -> end bundles.
        let xml = r##"<project><lib desc="#Wiring" name="0"/><circuit name="main">
            <comp lib="0" loc="(150,100)" name="Constant"><a name="width" val="4"/><a name="value" val="0xa"/></comp>
            <comp lib="0" loc="(200,100)" name="Splitter"><a name="fanout" val="4"/><a name="incoming" val="4"/></comp>
            <wire from="(150,100)" to="(200,100)"/></circuit></project>"##;
        let p = read(xml).unwrap();
        let c = &p.circuits[0];
        let mut sim = Simulation::new();
        sim.propagate(c);
        let at = |x, y| sim.value_at(Location::create(x, y, false)).to_string();
        // Ends at (220, 60..90): bit 0 -> end 1 (top) ... bit 3 -> end 4.
        assert_eq!(
            [at(220, 60), at(220, 70), at(220, 80), at(220, 90)],
            ["0", "1", "0", "1"]
        );
        assert_eq!(at(200, 100), "1010");
    }

    #[test]
    fn read_sample_and_roundtrip() {
        let p = read(SAMPLE).unwrap();
        // the Probe is a real component now (it used to be an inert placeholder)
        assert_eq!(p.circuits[0].components.len(), 4);
        assert_eq!(p.skipped.len(), 0);
        let text = write(&p);
        let p2 = read(&text).unwrap();
        assert_eq!(p2.circuits[0].components.len(), 4);
        assert_eq!(p2.circuits[0].wires.len(), 1);
        let kinds: Vec<_> = p2.circuits[0]
            .components
            .iter()
            .map(|c| c.kind.clone())
            .collect();
        let orig: Vec<_> = p.circuits[0]
            .components
            .iter()
            .map(|c| c.kind.clone())
            .collect();
        assert_eq!(kinds, orig);
    }
}
