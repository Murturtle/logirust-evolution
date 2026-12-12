//! UI-independent model and simulation.
//! Port of com.cburch.logisim.{circuit,comp,data,file,instance,proj,std,tools}.
//!
//! Parity notes:
//! * Java integer arithmetic wraps; the workspace disables `overflow-checks` so Rust does too.
//! * Where Java code relied on object identity (`==`) of interned singletons, Rust uses
//!   structural equality unless the identity is observable (see `Bounds::EMPTY_BOUNDS`).

pub mod appearance;
pub mod awt;
pub mod circuit;
pub mod connector;
pub mod data;
pub mod fastsim;
pub mod file;
pub mod fxmap;
pub mod gfx;
pub mod i18n;
pub mod icons;
pub mod java;
pub mod library;
pub mod log;
pub mod sim;
pub mod splitter;
pub mod std;
pub mod subcircuit;
pub mod tooltip;
pub mod version;
