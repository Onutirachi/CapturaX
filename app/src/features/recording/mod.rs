//! The recording (spec 20261126-171330-recording; code structure data-model.md "Feature"):
//! [`logic`] keeps the recording's state machine, the plan rules, the encoder table and what the
//! footer and the bubble show; [`io`] keeps the recorder, the copies into plain MP4s, the encoder
//! probe and the measurements Start needs (the folder, its free space, the time, the names taken);
//! [`ui`] binds the recording bubble's display menu.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, Recording};
