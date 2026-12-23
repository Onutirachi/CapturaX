//! The live (spec 20261210-141616-direct-link; code structure T038): [`logic`] keeps the live's
//! state machine, the plan rules, the pending changes, what the footer and the bubble show and the
//! Stream panel's rows and choices; [`io`] keeps the server, the live pipeline and the router
//! keeper; [`panel`] shows the Stream panel's rows and reads what they need; [`router`] talks to
//! the router (the openings and their cleanup, the checks Access makes); [`ui`] binds the Stream
//! panel and the live bubble's display menu.

pub mod io;
pub mod logic;
pub mod panel;
pub mod router;
pub mod ui;

pub use io::Io;
pub use logic::{Event, Live};
