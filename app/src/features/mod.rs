//! The app's features, each in its own folder with its logic, executor and interface (code
//! structure FR-002, data-model.md "Feature"), and the set the router drives.
//!
//! Features move in one by one (plan steps 3 to 11); until then their code stays in `App` and
//! their events reach it as `Msg::Legacy`.

use std::time::Instant;

use crate::core::router::{Features, Turn};
use crate::core::{Ctx, Facts, Msg};

/// Every moved feature with its executor, in the router's fixed order.
#[derive(Debug, Default)]
pub struct All {}

impl Features for All {
    type Msg = Msg;

    fn spread(&self, msg: &Msg, _now: Instant) -> Option<Vec<Msg>> {
        match msg {
            Msg::Tick | Msg::Quit => Some(Vec::new()),
            Msg::Legacy(_) => None,
        }
    }

    fn handle(&mut self, msg: Msg, _ctx: &Ctx, _turn: &mut Turn<'_, Msg>) {
        match msg {
            // `App::dispatch` hands these to today's code; none reaches the features.
            Msg::Legacy(event) => log::error!("router: {event:?} reached the features"),
            Msg::Tick | Msg::Quit => {}
        }
    }

    fn publish(&self, _facts: &mut Facts) {}

    fn next_wake(&self) -> Option<Instant> {
        None
    }

    fn quit_ready(&self) -> bool {
        true
    }
}
