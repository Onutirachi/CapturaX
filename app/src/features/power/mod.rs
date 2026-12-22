//! The screens kept on (code structure data-model.md "Feature", research R9): [`logic`] holds the
//! rule, [`io`] the system's request.

pub mod io;
pub mod logic;

pub use io::Io;
pub use logic::{Event, Power, Seen};
