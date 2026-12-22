//! The video's backdrop (code structure data-model.md "Feature"): [`logic`] saves the background,
//! the watermark, the shadow and the ambient light and gives what the video thread draws around
//! the video ([`Look`]); [`io`] and [`ui`] show them and bind the settings panel's rows and the
//! ambient light's dock button.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Backdrop, Event, Look};
