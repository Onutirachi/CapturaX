//! The app's event sounds (screenshot FR-010, recording FR-035a, direct link FR-025a and FR-035):
//! [`logic`] decides where each plays, on the preview's output or on an output-only session of its
//! own, and when a viewer sound's turn comes; [`io`] has the sounds and plays them. No interface of
//! its own: the preview audio's output choice is theirs.

pub mod io;
pub mod logic;

pub use io::Io;
pub use logic::{Event, Sounds};
