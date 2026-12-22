//! The hotkeys (code structure data-model.md "Feature"): [`logic`] holds the keys and the recorder
//! and decides what a press runs, [`io`] holds the platform's `hotkeys` thread, [`ui`] binds the
//! Hotkeys category and reads the window's key events.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Action, Event, Hotkeys, WindowKeys};
