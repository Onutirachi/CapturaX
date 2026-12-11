//! The input hub (recording data-model.md "Audio routing", research R12): which audio inputs the
//! recording's and the live's taps take their samples from (a tap is routed by its endpoint,
//! whoever reads it: direct link research R12). An input the preview's session has open is shared
//! with it (constitution III; it may hold it in exclusive mode); any other one opens a
//! capture-only stream of its own, kept while a tap remains and opened again when its endpoint
//! returns after a disconnect.
//!
//! Pure, as `audio.rs`: the taps, the preview session's input, the capture streams' events, the
//! monitor's lists and the time go in; commands for `sound.rs` come out.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use platform::audio::{AudioError, AudioEvent};

/// A capture stream that failed for another reason than a disconnect is opened again this late.
pub const RETRY: Duration = Duration::from_secs(2);
/// The most a capture stream waits for the preview's closing session to release its endpoint
/// (the preview session's own close wait, research R9).
pub const RELEASE_WAIT: Duration = Duration::from_secs(1);

/// One recording tap, numbered by the hub.
pub type TapId = u64;

/// Where a tap takes its samples from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Nowhere for now: its track gets silence.
    None,
    /// The preview session's input.
    Preview,
    /// The capture stream numbered so.
    Capture(u64),
}

/// What `sound.rs` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Opens a capture-only stream on `endpoint`; its events carry `number`.
    Open { endpoint: String, number: u64 },
    /// Closes the capture stream `number` (its `Closed` comes later).
    Close { number: u64 },
    /// Moves a tap to `route`.
    Route { tap: TapId, route: Route },
}

/// The preview session's input as the hub sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Preview {
    /// No input open or asked.
    None,
    /// Asked to open on `endpoint`; its samples have not come yet.
    Opening { endpoint: String, exclusive: bool },
    /// Its input runs on `endpoint`.
    Live { endpoint: String },
}

impl Preview {
    fn endpoint(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Opening { endpoint, .. } | Self::Live { endpoint } => Some(endpoint),
        }
    }
}

/// A capture stream asked to open and not closed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Capture {
    endpoint: String,
    number: u64,
}

/// Why an endpoint has no capture stream though a tap wants one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lost {
    /// The device left: opened again when the monitor lists it.
    Gone,
    /// Another failure: opened again at this time.
    Retry(Instant),
}

/// The preview session asked to close, while it may still hold its endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Releasing {
    endpoint: String,
    session: u64,
    until: Instant,
}

/// The recording taps and the streams they read (data-model.md "Audio routing").
#[derive(Debug, Default)]
pub struct InputHub {
    /// Each tap's endpoint and the route last sent for it.
    taps: BTreeMap<TapId, (String, Route)>,
    captures: Vec<Capture>,
    lost: BTreeMap<String, Lost>,
    preview: Option<Preview>,
    releasing: Vec<Releasing>,
    /// The input endpoints present; none before the monitor's first list.
    listed: Option<BTreeSet<String>>,
    next_tap: TapId,
    next_number: u64,
}

impl InputHub {
    pub fn new() -> Self {
        Self::default()
    }

    fn preview(&self) -> &Preview {
        self.preview.as_ref().unwrap_or(&Preview::None)
    }

    /// A tap on `endpoint`; its route comes in the commands (none at first).
    pub fn add_tap(&mut self, endpoint: &str, now: Instant) -> (TapId, Vec<Command>) {
        self.next_tap += 1;
        let tap = self.next_tap;
        self.taps.insert(tap, (endpoint.to_owned(), Route::None));
        (tap, self.settle(now))
    }

    /// A tap number for a tap the hub does not route (System's and the apps', data-model.md
    /// "Audio routing"), so every tap's number is unique.
    pub fn reserve_tap(&mut self) -> TapId {
        self.next_tap += 1;
        self.next_tap
    }

    /// The tap leaves; a capture stream no tap reads any more closes. Its route is not sent: the
    /// caller drops the tap.
    pub fn remove_tap(&mut self, tap: TapId, now: Instant) -> Vec<Command> {
        self.taps.remove(&tap);
        self.settle(now)
    }

    /// The tap's route as last sent.
    #[cfg(test)]
    fn route(&self, tap: TapId) -> Option<Route> {
        self.taps.get(&tap).map(|(_, route)| *route)
    }

    /// A preview session's input was asked to open on `endpoint` (a new session or a reopen of
    /// its input); None: the session has no input. Exclusive, a capture stream on the endpoint
    /// closes first: the caller waits for its `Closed` before opening the preview.
    pub fn preview_asked(&mut self, endpoint: Option<&str>, exclusive: bool, now: Instant) -> Vec<Command> {
        self.preview = Some(match endpoint {
            Some(endpoint) => Preview::Opening {
                endpoint: endpoint.to_owned(),
                exclusive,
            },
            None => Preview::None,
        });
        self.settle(now)
    }

    /// The preview session's input opened on `endpoint` (its `Opened`): its taps take the
    /// preview's samples and a capture stream on it closes.
    pub fn preview_live(&mut self, endpoint: &str, now: Instant) -> Vec<Command> {
        self.preview = Some(Preview::Live {
            endpoint: endpoint.to_owned(),
        });
        self.settle(now)
    }

    /// The preview session's input stopped (an error): its taps open their own stream.
    pub fn preview_lost(&mut self, now: Instant) -> Vec<Command> {
        self.preview = Some(Preview::None);
        self.settle(now)
    }

    /// The preview session was asked to close. `session`: its number when it was open (a session
    /// still queued holds nothing); a capture stream on its endpoint waits for its `Closed`.
    pub fn preview_closed(&mut self, session: Option<u64>, now: Instant) -> Vec<Command> {
        if let (Some(session), Some(endpoint)) = (session, self.preview().endpoint()) {
            self.releasing.push(Releasing {
                endpoint: endpoint.to_owned(),
                session,
                until: now + RELEASE_WAIT,
            });
        }
        self.preview = Some(Preview::None);
        self.settle(now)
    }

    /// A preview session reported `Closed`.
    pub fn session_closed(&mut self, session: u64, now: Instant) -> Vec<Command> {
        self.releasing.retain(|r| r.session != session);
        self.settle(now)
    }

    /// A capture stream failed (final): opened again when its endpoint returns (`Gone`) or after
    /// [`RETRY`].
    pub fn capture_error(&mut self, number: u64, error: &AudioError, now: Instant) -> Vec<Command> {
        let Some(at) = self.captures.iter().position(|c| c.number == number) else {
            return Vec::new();
        };
        let capture = self.captures.remove(at);
        let lost = match error {
            AudioError::Gone => Lost::Gone,
            _ => Lost::Retry(now + RETRY),
        };
        self.lost.insert(capture.endpoint, lost);
        let mut out = vec![Command::Close { number }];
        out.extend(self.settle(now));
        out
    }

    /// The audio monitor's events: a lost endpoint listed again opens again.
    pub fn monitor(&mut self, event: &AudioEvent, now: Instant) -> Vec<Command> {
        match event {
            AudioEvent::Listed { inputs, .. } => {
                let listed: BTreeSet<String> = inputs.iter().map(|e| e.id.clone()).collect();
                self.lost
                    .retain(|id, lost| !(*lost == Lost::Gone && listed.contains(id)));
                self.listed = Some(listed);
            }
            AudioEvent::Added(endpoint) => {
                if self.lost.get(&endpoint.id) == Some(&Lost::Gone) {
                    self.lost.remove(&endpoint.id);
                }
                self.listed.get_or_insert_default().insert(endpoint.id.clone());
            }
            AudioEvent::Removed(id) => {
                if let Some(listed) = &mut self.listed {
                    listed.remove(id);
                }
            }
            AudioEvent::DefaultOutput(_) => return Vec::new(),
        }
        self.settle(now)
    }

    /// When [`InputHub::tick`] has something to do.
    pub fn next_wake(&self) -> Option<Instant> {
        let retries = self.lost.values().filter_map(|lost| match lost {
            Lost::Retry(at) => Some(*at),
            Lost::Gone => None,
        });
        retries.chain(self.releasing.iter().map(|r| r.until)).min()
    }

    /// Retries and release waits that ended.
    pub fn tick(&mut self, now: Instant) -> Vec<Command> {
        self.releasing.retain(|r| now < r.until);
        self.lost
            .retain(|_, lost| !matches!(lost, Lost::Retry(at) if now >= *at));
        self.settle(now)
    }

    /// Every capture stream asked to close, for the quit; the taps are left to the caller.
    pub fn close_all(&mut self) -> Vec<Command> {
        self.taps.clear();
        self.captures
            .drain(..)
            .map(|c| Command::Close { number: c.number })
            .collect()
    }

    /// Brings the streams and the routes to the rules (data-model.md "Audio routing").
    fn settle(&mut self, now: Instant) -> Vec<Command> {
        let mut out = Vec::new();
        let wanted: BTreeSet<String> = self.taps.values().map(|(e, _)| e.clone()).collect();
        let preview = self.preview().clone();

        // Capture streams no tap reads, or that the preview replaces.
        let mut kept = Vec::new();
        for capture in std::mem::take(&mut self.captures) {
            let replaced = match &preview {
                Preview::Live { endpoint } => *endpoint == capture.endpoint,
                Preview::Opening { endpoint, exclusive } => *exclusive && *endpoint == capture.endpoint,
                Preview::None => false,
            };
            if replaced || !wanted.contains(&capture.endpoint) {
                out.push(Command::Close { number: capture.number });
            } else {
                kept.push(capture);
            }
        }
        self.captures = kept;
        self.lost.retain(|endpoint, _| wanted.contains(endpoint));

        // Capture streams the taps need.
        for endpoint in &wanted {
            let has = self.captures.iter().any(|c| c.endpoint == *endpoint);
            let preview_has = preview.endpoint() == Some(endpoint.as_str());
            let held = self.releasing.iter().any(|r| r.endpoint == *endpoint && now < r.until);
            let listed = self.listed.as_ref().is_none_or(|l| l.contains(endpoint));
            if !has && !preview_has && !held && listed && !self.lost.contains_key(endpoint) {
                self.next_number += 1;
                let number = self.next_number;
                self.captures.push(Capture {
                    endpoint: endpoint.clone(),
                    number,
                });
                out.push(Command::Open {
                    endpoint: endpoint.clone(),
                    number,
                });
            }
        }

        // Each tap's route.
        for (tap, (endpoint, route)) in &mut self.taps {
            let capture = self.captures.iter().find(|c| c.endpoint == *endpoint);
            let next = match (&preview, capture) {
                (Preview::Live { endpoint: live }, _) if live == endpoint => Route::Preview,
                (_, Some(capture)) => Route::Capture(capture.number),
                _ => Route::None,
            };
            if next != *route {
                *route = next;
                out.push(Command::Route { tap: *tap, route: next });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use platform::audio::{Endpoint, Flow};

    use super::*;

    const CARD: &str = "card";
    const MIC: &str = "mic";

    fn endpoint(id: &str) -> Endpoint {
        Endpoint {
            id: id.into(),
            name: id.into(),
            base_name: id.into(),
            flow: Flow::Input,
            link: None,
            format: None,
        }
    }

    fn listed(ids: &[&str]) -> AudioEvent {
        AudioEvent::Listed {
            inputs: ids.iter().map(|id| endpoint(id)).collect(),
            outputs: Vec::new(),
            default_output: None,
        }
    }

    fn open(endpoint: &str, number: u64) -> Command {
        Command::Open {
            endpoint: endpoint.into(),
            number,
        }
    }

    fn close(number: u64) -> Command {
        Command::Close { number }
    }

    fn route(tap: TapId, route: Route) -> Command {
        Command::Route { tap, route }
    }

    fn hub() -> (InputHub, Instant) {
        let mut hub = InputHub::new();
        let now = Instant::now();
        assert!(hub.monitor(&listed(&[CARD, MIC]), now).is_empty());
        (hub, now)
    }

    #[test]
    fn a_tap_opens_its_own_stream_and_the_last_one_closes_it() {
        let (mut hub, now) = hub();
        let (first, out) = hub.add_tap(MIC, now);
        assert_eq!(out, [open(MIC, 1), route(first, Route::Capture(1))]);
        let (second, out) = hub.add_tap(MIC, now);
        assert_eq!(out, [route(second, Route::Capture(1))], "one stream per endpoint");
        assert!(hub.remove_tap(first, now).is_empty());
        assert_eq!(hub.remove_tap(second, now), [close(1)]);
    }

    #[test]
    fn the_previews_live_input_is_shared() {
        let (mut hub, now) = hub();
        assert!(hub.preview_asked(Some(CARD), false, now).is_empty());
        assert!(hub.preview_live(CARD, now).is_empty());
        let (tap, out) = hub.add_tap(CARD, now);
        assert_eq!(out, [route(tap, Route::Preview)]);
        assert!(hub.remove_tap(tap, now).is_empty(), "the preview keeps its session");
    }

    #[test]
    fn the_recordings_and_the_lives_taps_share_the_preview_then_one_stream() {
        let (mut hub, now) = hub();
        hub.preview_asked(Some(CARD), false, now);
        hub.preview_live(CARD, now);
        let (recording, _) = hub.add_tap(CARD, now);
        let (live, out) = hub.add_tap(CARD, now);
        assert_eq!(out, [route(live, Route::Preview)]);
        // The preview closes: both move to one stream of their own once it is released.
        hub.preview_closed(Some(7), now);
        let out = hub.session_closed(7, now);
        assert_eq!(
            out,
            [
                open(CARD, 1),
                route(recording, Route::Capture(1)),
                route(live, Route::Capture(1))
            ]
        );
        // The recording ends: the live keeps the stream; it ends, the stream closes.
        assert!(hub.remove_tap(recording, now).is_empty());
        assert_eq!(hub.remove_tap(live, now), [close(1)]);
    }

    #[test]
    fn a_shared_preview_takes_over_once_live() {
        let (mut hub, now) = hub();
        let (tap, _) = hub.add_tap(CARD, now);
        assert!(
            hub.preview_asked(Some(CARD), false, now).is_empty(),
            "the stream feeds meanwhile"
        );
        assert_eq!(hub.route(tap), Some(Route::Capture(1)));
        assert_eq!(hub.preview_live(CARD, now), [close(1), route(tap, Route::Preview)]);
    }

    #[test]
    fn an_exclusive_preview_closes_the_stream_first() {
        let (mut hub, now) = hub();
        let (tap, _) = hub.add_tap(CARD, now);
        assert_eq!(
            hub.preview_asked(Some(CARD), true, now),
            [close(1), route(tap, Route::None)]
        );
        assert_eq!(hub.preview_live(CARD, now), [route(tap, Route::Preview)]);
    }

    #[test]
    fn the_preview_closing_hands_the_input_to_a_stream_once_released() {
        let (mut hub, now) = hub();
        hub.preview_asked(Some(CARD), true, now);
        hub.preview_live(CARD, now);
        let (tap, _) = hub.add_tap(CARD, now);
        assert_eq!(hub.preview_closed(Some(7), now), [route(tap, Route::None)]);
        assert_eq!(hub.next_wake(), Some(now + RELEASE_WAIT));
        assert_eq!(
            hub.session_closed(7, now),
            [open(CARD, 1), route(tap, Route::Capture(1))]
        );
    }

    #[test]
    fn a_release_that_never_comes_waits_at_most_its_time() {
        let (mut hub, now) = hub();
        hub.preview_asked(Some(CARD), false, now);
        hub.preview_live(CARD, now);
        let (tap, _) = hub.add_tap(CARD, now);
        hub.preview_closed(Some(7), now);
        assert!(hub.tick(now + RELEASE_WAIT / 2).is_empty());
        assert_eq!(
            hub.tick(now + RELEASE_WAIT),
            [open(CARD, 1), route(tap, Route::Capture(1))]
        );
    }

    #[test]
    fn a_queued_preview_closing_holds_nothing() {
        let (mut hub, now) = hub();
        hub.preview_asked(Some(CARD), false, now);
        let (tap, out) = hub.add_tap(CARD, now);
        assert!(out.is_empty(), "the preview opens on it: no stream");
        assert_eq!(
            hub.preview_closed(None, now),
            [open(CARD, 1), route(tap, Route::Capture(1))]
        );
    }

    #[test]
    fn the_preview_switching_input_hands_the_old_one_to_a_stream() {
        let (mut hub, now) = hub();
        hub.preview_asked(Some(CARD), false, now);
        hub.preview_live(CARD, now);
        let (tap, _) = hub.add_tap(CARD, now);
        assert_eq!(
            hub.preview_asked(Some(MIC), false, now),
            [open(CARD, 1), route(tap, Route::Capture(1))]
        );
        assert!(hub.preview_live(MIC, now).is_empty());
    }

    #[test]
    fn a_preview_input_error_hands_it_to_a_stream() {
        let (mut hub, now) = hub();
        hub.preview_asked(Some(CARD), false, now);
        hub.preview_live(CARD, now);
        let (tap, _) = hub.add_tap(CARD, now);
        assert_eq!(hub.preview_lost(now), [open(CARD, 1), route(tap, Route::Capture(1))]);
    }

    #[test]
    fn a_disconnected_input_opens_again_when_listed() {
        let (mut hub, now) = hub();
        let (tap, _) = hub.add_tap(MIC, now);
        assert_eq!(
            hub.capture_error(1, &AudioError::Gone, now),
            [close(1), route(tap, Route::None)]
        );
        assert!(hub.monitor(&AudioEvent::Removed(MIC.into()), now).is_empty());
        assert_eq!(hub.next_wake(), None, "no retry: it waits for the device");
        assert_eq!(
            hub.monitor(&AudioEvent::Added(endpoint(MIC)), now),
            [open(MIC, 2), route(tap, Route::Capture(2))]
        );
    }

    #[test]
    fn a_gone_error_before_the_removal_waits_for_the_next_add() {
        let (mut hub, now) = hub();
        let (tap, _) = hub.add_tap(MIC, now);
        hub.capture_error(1, &AudioError::Gone, now);
        assert!(hub.tick(now + RETRY).is_empty(), "still listed, but gone");
        assert_eq!(hub.route(tap), Some(Route::None));
    }

    #[test]
    fn a_missing_input_opens_when_it_comes() {
        let (mut hub, now) = hub();
        let headset = "headset";
        let (tap, out) = hub.add_tap(headset, now);
        assert!(out.is_empty(), "no stream, no route yet");
        assert_eq!(hub.route(tap), Some(Route::None));
        assert_eq!(
            hub.monitor(&AudioEvent::Added(endpoint(headset)), now),
            [open(headset, 1), route(tap, Route::Capture(1))]
        );
    }

    #[test]
    fn another_failure_retries_later() {
        let (mut hub, now) = hub();
        let (tap, _) = hub.add_tap(MIC, now);
        hub.capture_error(1, &AudioError::InUse, now);
        assert_eq!(hub.next_wake(), Some(now + RETRY));
        assert!(hub.tick(now + RETRY / 2).is_empty());
        assert_eq!(hub.tick(now + RETRY), [open(MIC, 2), route(tap, Route::Capture(2))]);
    }

    #[test]
    fn an_error_of_a_closed_stream_is_ignored() {
        let (mut hub, now) = hub();
        let (tap, _) = hub.add_tap(MIC, now);
        hub.remove_tap(tap, now);
        assert!(hub.capture_error(1, &AudioError::Gone, now).is_empty());
    }

    #[test]
    fn before_the_first_list_a_tap_opens_at_once() {
        let mut hub = InputHub::new();
        let now = Instant::now();
        let (tap, out) = hub.add_tap(MIC, now);
        assert_eq!(out, [open(MIC, 1), route(tap, Route::Capture(1))]);
    }

    #[test]
    fn the_quit_closes_every_stream() {
        let (mut hub, now) = hub();
        hub.add_tap(MIC, now);
        hub.add_tap(CARD, now);
        assert_eq!(hub.close_all(), [close(1), close(2)]);
    }
}
