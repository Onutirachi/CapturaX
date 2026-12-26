//! The info bubbles (code structure data-model.md "Feature"): [`logic`] decides when they show and
//! what, and holds their displays and arrangement; [`io`] and [`ui`] show them and bind their menus,
//! their drag and the settings panel's Reset.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Bubbles, Event};
