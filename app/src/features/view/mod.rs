//! **View in preview** and what the video area shows (code structure data-model.md "Feature"):
//! [`logic`] decides whose source the video area shows, its state message and what the bubbles
//! describe; [`io`] hands the session to the video thread and [`ui`] shows the footers' buttons,
//! the toolbar's viewed source and the state message.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::{Io, ViewSink};
pub use logic::{Event, View};
