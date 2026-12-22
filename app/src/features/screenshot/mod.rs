//! Screenshots (code structure data-model.md "Feature"): [`logic`] decides whether one is taken and
//! counts those under way, [`io`] asks for the frames and writes and copies them. The dock button
//! stays in `App` until the preview moves: it tells whether the video area shows an image.

pub mod io;
pub mod logic;

pub use io::Io;
pub use logic::{Event, Screenshot};
