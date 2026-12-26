//! The settings panel's own rows (code structure data-model.md "Feature"): [`logic`] decides,
//! [`io`] reaches the system, [`ui`] binds the rows.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, SettingsPanel};
