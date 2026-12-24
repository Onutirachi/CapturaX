//! Screenshots (code structure data-model.md "Feature"): [`logic`] decides whether one is taken and
//! counts those under way, [`io`] asks for the frames and writes and copies them. The dock button,
//! the screenshot keys and `--screenshot-every` ask for one.

pub mod io;
pub mod logic;

pub use io::Io;
pub use logic::{Event, Screenshot};
