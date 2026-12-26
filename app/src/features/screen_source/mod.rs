//! The recording's and the live's screen, window or portal cast (code structure data-model.md
//! "Feature"): [`logic`] keeps one hold per consumer, waits for it to play and give a frame, and
//! follows its session; [`io`] keeps its handles and calls the screen hub. It has no interface of
//! its own: the Record and Stream panels choose the source.

pub mod io;
pub mod logic;

pub use io::{Io, ScreenHub};
pub use logic::{Event, ScreenSource};
