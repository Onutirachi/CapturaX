//! The tray icon (code structure data-model.md "Feature"): [`logic`] decides, [`io`] holds the
//! system's icon, [`ui`] reads its texts.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, Tray};
