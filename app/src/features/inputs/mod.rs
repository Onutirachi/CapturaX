//! The audio inputs (code structure data-model.md "Feature"; recording data-model.md "Audio
//! routing"): [`logic`] decides which stream each recording or live tap on an input reads, the
//! preview's session or a capture stream of its own; [`io`] runs the capture streams, the taps and
//! System's and the apps' captures. No interface of its own: the Record and Stream panels choose
//! the sources.

pub mod io;
pub mod logic;

pub use io::Io;
pub use logic::{Event, Inputs, TapId};
