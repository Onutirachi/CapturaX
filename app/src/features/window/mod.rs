//! The window (code structure data-model.md "Feature"): [`logic`] decides its placement,
//! fullscreen, resize edge and UI pacing, [`io`] makes the window's calls and hands the UI to the
//! video thread. `App` makes and drops the window and its video thread.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, Window};
