//! The Record and Stream panels' source tabs (code structure data-model.md "Feature"): [`logic`]
//! keeps the Screens and Windows lists, when they are read again and which preview images are
//! wanted (Windows), and each panel's portal ask and answer and its card (Linux); [`io`] keeps the
//! workers, the images and the portal's handles; [`ui`] reads what the panels show and shows the
//! cards.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, SourceTabs};
