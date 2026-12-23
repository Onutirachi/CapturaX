//! The Stream panel's Access category and the settings' Streaming rows (direct link FR-012 to
//! FR-018, FR-030; code structure data-model.md "Feature"): [`logic`] decides, [`io`] asks the
//! PC, the router and the STUN server and holds the clipboard, [`ui`] binds the rows.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Access, Event};
