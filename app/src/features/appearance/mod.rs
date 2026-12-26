//! Theme and language (code structure data-model.md "Feature"): [`logic`] decides, [`io`] reads
//! the system and sets Slint, [`ui`] is what the interface shows.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Appearance, Event};
