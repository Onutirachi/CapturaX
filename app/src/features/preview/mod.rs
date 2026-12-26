//! The preview (code structure data-model.md "Feature"): [`logic`] decides what the video area
//! shows and which device is open, [`io`] runs the device monitor and holds the preview's session
//! in the source hub, [`ui`] binds the toolbar and shows it.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, Input, Preview};
