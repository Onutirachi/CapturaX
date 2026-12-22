//! The recording's and the live's capture devices (code structure data-model.md "Feature",
//! FR-012): [`logic`] keeps one hold per consumer, waits for a device to play and follows its
//! session; [`io`] holds, taps and lets go of it in the source hub. It has no interface of its own.

pub mod io;
pub mod logic;

pub use io::Io;
pub use logic::{DeviceSource, Event};
