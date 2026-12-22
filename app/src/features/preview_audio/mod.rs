//! The preview audio (code structure data-model.md "Feature"; preview audio spec): [`logic`]
//! decides which audio session plays the preview's device and what the Audio select shows, [`io`]
//! runs the platform session on the shared audio service, [`ui`] binds the volume button, the
//! Audio select and the Exclusive boxes and shows them.

pub mod io;
pub mod logic;
pub mod ui;

pub use io::Io;
pub use logic::{Event, Input, PreviewAudio};
