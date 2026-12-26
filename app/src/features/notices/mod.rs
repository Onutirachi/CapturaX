//! The notices (code structure data-model.md "Feature"): [`logic`] decides which shows and where,
//! [`io`] shows it, [`ui`] reads its texts from the catalog.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, EventNotice, Notices};
