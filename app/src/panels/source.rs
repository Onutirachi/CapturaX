//! The video source the recording and the live choose for Start, Go live and an Apply (code
//! structure T038, 3b; recording T026, T040, direct link T030, T046): what the choice reads of the
//! system and of the hubs ([`Found`], read as the consumer's event is handled), the device each
//! opens and in which mode, and the hold of a screen, window or portal cast with what goes before
//! it. The consumer's logic chooses and tells the notes; the source features hold.

use capture::{ColorChoice, Device, Mode};
use record::encoders::{Card, Encoder};
use record::pipeline::InputMemory;

use crate::core::{Ctx, Facts, Note};
use crate::features::live::logic::Native;
use crate::features::preview::logic as preview;
use crate::features::recording::logic::{self as recording, ShownName, SourceVideo, VideoChoice};
use crate::features::screen_source::ScreenHub;
use crate::features::screen_source::logic::{Hold, OPEN_WAIT, PORTAL_SIZE, Stage, Target};
use crate::panels::Panel;
use crate::panels::quality::CAPPED_FPS;
use crate::services::screens::{self, Consumer};
use crate::services::sources::{self, Hub, Sessions};

/// A capture session the source hub has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub mode: Mode,
    pub color: ColorChoice,
    /// The live alone holds it.
    pub live_alone: bool,
}

/// What the choice reads of the system and the hubs as the consumer's event is handled: the
/// screens, the open windows (only while a window is picked), whether the portal is there, the
/// source hub's sessions, and how the screen hub has the consumer's held screen or window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub screens: Vec<platform::capture::Screen>,
    pub windows: Vec<platform::capture::Window>,
    pub portal: bool,
    pub sessions: Vec<Session>,
    /// The consumer holds its screen or window session alone (a portal's always).
    pub screen_alone: bool,
    /// Its screen left and is not back.
    pub screen_missing: bool,
}

impl Found {
    /// The mode and colors device `id`'s session runs in.
    pub fn opened_in(&self, id: &str) -> Option<(Mode, ColorChoice)> {
        sessions_opened_in(&self.sessions, id)
    }

    /// Whether the live alone holds device `id`'s session.
    pub fn live_alone(&self, id: &str) -> bool {
        live_alone(&self.sessions, id)
    }
}

/// The mode and colors device `id`'s session runs in, among `sessions`.
fn sessions_opened_in(sessions: &[Session], id: &str) -> Option<(Mode, ColorChoice)> {
    sessions
        .iter()
        .find(|session| session.id == id)
        .map(|session| (session.mode.clone(), session.color))
}

/// Whether the live alone holds device `id`'s session.
fn live_alone(sessions: &[Session], id: &str) -> bool {
    sessions.iter().any(|session| session.id == id && session.live_alone)
}

/// The source hub's sessions of the devices the choice may name: the listed ones, the preview's,
/// and the ones held.
pub fn sessions(facts: &Facts, hub: &Hub<Sessions>) -> Vec<Session> {
    let preview = &facts.preview;
    let held = [Consumer::Recording, Consumer::Live]
        .into_iter()
        .filter_map(|consumer| facts.device_source.get(consumer).map(|hold| hold.id.as_str()));
    let mut ids: Vec<&str> = preview.devices().iter().map(|device| device.id.as_str()).collect();
    ids.extend(preview.device().map(|device| device.id.as_str()));
    ids.extend(preview.resting_device().map(|device| device.id.as_str()));
    ids.extend(held);
    let mut found: Vec<Session> = Vec::new();
    for id in ids {
        if found.iter().any(|session| session.id == id) {
            continue;
        }
        if let Some((mode, color)) = hub.opened_in(id) {
            found.push(Session {
                id: id.to_owned(),
                mode,
                color,
                live_alone: hub.alone(id, sources::Consumer::Live),
            });
        }
    }
    found
}

/// Reads what `consumer`'s choice needs; `window`: a window is picked, so the open windows are
/// listed.
pub fn read(consumer: Consumer, window: bool, facts: &Facts, hub: &Hub<Sessions>, screens: &ScreenHub) -> Found {
    let key = facts.screen_source.get(consumer).and_then(|held| held.target.key());
    Found {
        screens: platform::capture::screens(),
        windows: if window {
            platform::capture::windows()
        } else {
            Vec::new()
        },
        portal: platform::screencast::ScreenCast::available(),
        sessions: sessions(facts, hub),
        screen_alone: key.as_ref().is_none_or(|key| screens.alone(key, consumer)),
        screen_missing: key
            .as_ref()
            .and_then(|key| screens.seen(key))
            .is_some_and(|seen| seen.missing),
    }
}

/// Reads only the source hub's sessions and whether the portal casts (the live's pending changes):
/// no screen or window is listed.
pub fn read_sessions(facts: &Facts, hub: &Hub<Sessions>) -> Found {
    Found {
        screens: Vec::new(),
        windows: Vec::new(),
        portal: platform::screencast::ScreenCast::available(),
        sessions: sessions(facts, hub),
        screen_alone: true,
        screen_missing: false,
    }
}

/// What the video source has for Start or Go live.
#[derive(Debug, Clone, PartialEq)]
pub enum Prepared {
    Ready(SourceVideo),
    /// The source is asked for or opens: a device's `Plays` or a screen's `Ready` goes on.
    Waiting,
    /// Nothing to record or stream.
    None,
}

/// Whether Start or Go live waits for `consumer`'s source: a device to play, a screen, window or
/// cast to give frames.
pub fn waiting(facts: &Facts, consumer: Consumer) -> bool {
    facts
        .device_source
        .get(consumer)
        .is_some_and(|held| held.waiting.is_some())
        || facts.screen_source.get(consumer).is_some_and(Hold::waiting)
}

/// The device to record, with the mode and colors it opens in when the hub has no session for
/// it: the preview's device (`recording.device` empty) or the chosen one, when listed. The
/// preview's device records in the preview's mode and colors (FR-024): the open ones, or while it
/// is closed the stored ones it would open in; another device in its `record_mode` and
/// `record_range` (`recording::device_open_choice`), the color standard being the device's own
/// (compatibility FR-013). The source kind is chosen before (`recording::video_choice`).
pub fn record_device(settings: &settings::Settings, facts: &Facts) -> Option<(Device, Mode, ColorChoice)> {
    let preview = &facts.preview;
    let previews = preview.device().or_else(|| preview.resting_device());
    let device = if settings.recording.device.is_empty() {
        previews.cloned()?
    } else {
        capture::device::find(&settings.recording.device, preview.devices())?.clone()
    };
    if preview.previewed().is_some_and(|(held, _)| held == device.id)
        && let Some(source) = preview.source().filter(|source| source.id == device.id)
    {
        return Some((device, source.mode, preview.color()));
    }
    let preview_s = previews.is_some_and(|p| p.id == device.id);
    let stored_choices = settings.device(&device.id);
    let (stored, range) = recording::device_open_choice(stored_choices, preview_s);
    let mode = preview::mode_to_open(&device, stored)?;
    let color = preview::color_choice(stored_choices, range);
    Some((device, mode, color))
}

/// The device to stream, with the mode and colors it opens in when the hub has no session for
/// it: the preview's device (`live.device` empty, FR-007) or the chosen one, when listed. A
/// session the hub has open is joined as it runs (FR-008); otherwise the preview's device opens
/// in the mode and colors the preview would open it in, another device in the smallest of its
/// modes that gives the live's Resolution and FPS (FR-010), also while only the live holds it: an
/// Apply may open it in another mode (FR-006).
pub fn live_device(settings: &settings::Settings, facts: &Facts, found: &Found) -> Option<(Device, Mode, ColorChoice)> {
    let preview = &facts.preview;
    let device = if settings.live.device.is_empty() {
        preview.device().or_else(|| preview.resting_device()).cloned()?
    } else {
        capture::device::find(&settings.live.device, preview.devices())?.clone()
    };
    let previews = settings.live.device.is_empty() || preview.previews_device() == Some(device.id.as_str());
    if let Some((mode, color)) = found.opened_in(&device.id)
        && (previews || !found.live_alone(&device.id))
    {
        return Some((device, mode, color));
    }
    let stored = settings.device(&device.id);
    let mode = if previews {
        preview::mode_to_open(&device, stored.map(|c| c.mode.as_str()))?
    } else {
        crate::features::live::logic::open_mode(&device, settings.live.resolution, settings.live.fps)?
    };
    let color = preview::color_choice(stored, stored.map(|c| c.color_range).unwrap_or_default());
    Some((device, mode, color))
}

/// What Resolution and FPS start from for the device the live holds (FR-010): the mode it runs
/// in, or its largest when the live alone holds it and opened it in a lower one.
pub fn live_device_native(facts: &Facts, sessions: &[Session]) -> Option<Native> {
    let held = facts.device_source.get(Consumer::Live)?;
    let preview = &facts.preview;
    let resting = preview.resting_device().map(|device| device.id.as_str());
    let previews = [preview.previews_device(), resting].contains(&Some(held.id.as_str()));
    if previews || !live_alone(sessions, &held.id) {
        return Some(held.native);
    }
    let largest =
        capture::device::find(&held.id, preview.devices()).and_then(crate::features::live::logic::panel::largest_mode);
    Some(largest.map_or(held.native, |mode| Native {
        height: mode.height,
        fps: crate::features::live::logic::panel::whole_fps(mode),
    }))
}

/// `consumer`'s device lets go, when it holds one: **View in preview** returns first (direct link
/// FR-004).
pub fn release_device(facts: &Facts, consumer: Consumer, notes: &mut Vec<Note>) {
    if facts.device_source.get(consumer).is_some() {
        notes.push(Note::ReleaseDevice(consumer));
    }
}

/// `consumer`'s screen, window or cast lets go, when it holds one; a portal session still alive
/// goes back to the panel's tab.
pub fn release_screen(facts: &Facts, consumer: Consumer, notes: &mut Vec<Note>) {
    if facts.screen_source.get(consumer).is_some() {
        notes.push(Note::ReleaseScreen {
            consumer,
            hand_back: true,
        });
    }
}

/// Asks the device source to hold `device` for `consumer`, one held before released; it answers
/// `Plays` with the session's video, at once when it already plays. `released`: the device
/// `consumer` held was let go already.
pub fn hold_device(
    facts: &Facts,
    consumer: Consumer,
    (device, mode, color): (Device, Mode, ColorChoice),
    released: bool,
    notes: &mut Vec<Note>,
) -> Prepared {
    if !released
        && facts
            .device_source
            .get(consumer)
            .is_some_and(|held| held.id != device.id)
    {
        notes.push(Note::ReleaseDevice(consumer));
    }
    notes.push(Note::HoldDevice {
        consumer,
        device: Box::new(device),
        mode,
        color,
    });
    Prepared::Waiting
}

/// What `choice` asks for, narrowed by the Resolution and FPS `choices`: the hold of its source,
/// with its shown name and where its frames are, and its listed size and rate; none for a device.
/// `screens` is the list just read.
fn asked(
    choice: &VideoChoice,
    screens: &[platform::capture::Screen],
    title_bar: bool,
    choices: (Option<u32>, Option<u32>),
) -> Option<(Hold, (u32, u32, u32))> {
    let (target, name, own, memory) = match choice {
        VideoChoice::Device => return None,
        VideoChoice::Screen(screen) => (
            Target::Screen(screens::Source::Monitor {
                path: screen.path.clone(),
                handle: screen.handle,
            }),
            screens
                .iter()
                .position(|s| s.path == screen.path)
                .and_then(|index| recording::screen_names(screens).into_iter().nth(index))
                .unwrap_or(ShownName::Screen),
            (screen.width, screen.height, screen.refresh_hz),
            InputMemory::D3d12,
        ),
        VideoChoice::Window(window) => (
            Target::Screen(screens::Source::Window {
                handle: window.handle,
                title_bar,
            }),
            recording::window_name(window),
            (window.width, window.height, recording::window_fps(window, screens)),
            InputMemory::D3d12,
        ),
        VideoChoice::Portal => (
            Target::Portal,
            ShownName::Screen,
            (PORTAL_SIZE.0, PORTAL_SIZE.1, 0),
            InputMemory::System,
        ),
    };
    Some((Hold::new(target, name, own, memory, choices), own))
}

/// The size of the session the other consumer opened for `choice`, which `consumer` would join
/// as it is (research R12); none when it would open its own.
pub fn shared_size(
    consumer: Consumer,
    choice: &VideoChoice,
    screens: &[platform::capture::Screen],
    title_bar: bool,
    facts: &Facts,
) -> Option<(u32, u32)> {
    let other = match consumer {
        Consumer::Recording => Consumer::Live,
        Consumer::Live => Consumer::Recording,
    };
    let (hold, _) = asked(choice, screens, title_bar, (None, None))?;
    let held = facts.screen_source.get(other)?;
    // Each has its own portal session.
    (hold.target != Target::Portal && held.target.same(&hold.target)).then(|| {
        let video = held.video();
        (video.width, video.height)
    })
}

/// Whether the capture of `choice` gives about 60 frames a second at most (compatibility FR-005a): a
/// window where Windows caps it (`windows_capped`), a screen while the recording or the live holds it
/// that way.
pub fn capped(choice: &VideoChoice, windows_capped: bool, facts: &Facts) -> bool {
    match choice {
        VideoChoice::Window(_) => windows_capped,
        VideoChoice::Screen(screen) => {
            let key = screens::Key::Monitor(screen.path.clone());
            [Consumer::Recording, Consumer::Live]
                .into_iter()
                .filter_map(|consumer| facts.screen_source.get(consumer))
                .any(|held| held.capped && held.target.key().as_ref() == Some(&key))
        }
        VideoChoice::Device | VideoChoice::Portal => false,
    }
}

/// Whether a notice tells `consumer`, running at `fps`, of its capped capture: a window's only when its
/// panel did not warn of it or the warning was not seen (`unseen`), a screen's always, as nothing said it before.
pub fn tells_cap(facts: &Facts, consumer: Consumer, fps: u32, unseen: bool) -> bool {
    facts.screen_source.get(consumer).is_some_and(|held| {
        let window = matches!(held.target, Target::Screen(screens::Source::Window { .. }));
        held.capped && fps > CAPPED_FPS && (unseen || !window)
    })
}

/// The graphics card a screen or window is captured on: the encoder's, so that the frames are not
/// copied between two cards (compatibility FR-004, research R3); none for the default one (an
/// encoder in software, or one that does not say its card). The one place that chooses it.
fn capture_card(encoder: Option<&Encoder>) -> Option<i64> {
    match encoder?.card {
        Some(Card::Luid(luid)) => Some(luid),
        Some(Card::Node(_)) | None => None,
    }
}

/// What a portal choice does with no token to restore and no stream in the panel's tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoToken {
    /// The panel shows its Screen or window tab, where Choose asks: Start or Go live waits.
    ShowTab,
    /// Nothing picked: no source.
    Nothing,
}

/// A screen, window or portal cast for `consumer` (the recording, or the live: direct link
/// T046): `Ready` when it already holds it and it gives frames, else `Waiting`: the screen source
/// holds it and tells `Ready` once it gives frames (or plays without one for `FRAME_WAIT`), at
/// once when it already does. A portal cast is the panel's stream when its Screen or window tab
/// shows the card, lent through the cast service, else restored from the consumer's own token
/// (research R12); with neither, `no_token` says what happens. The live's source held at another
/// Resolution or FPS (an Apply, FR-006) opens again at its own size narrowed by the new ones when
/// the live alone holds it; a session the recording shares keeps its size and the live's pipeline
/// scales it down (research R12). `encoder` is the one that will take its frames.
pub fn prepare_screen(
    consumer: Consumer,
    choice: &VideoChoice,
    found: &Found,
    no_token: NoToken,
    encoder: Option<&Encoder>,
    ctx: &Ctx,
    notes: &mut Vec<Note>,
) -> Prepared {
    let settings = ctx.settings;
    let (title_bar, choices, token) = match consumer {
        Consumer::Recording => {
            let r = &settings.recording;
            (r.title_bar, (r.resolution, r.fps), r.portal_token.clone())
        }
        Consumer::Live => {
            let l = &settings.live;
            (l.title_bar, (l.resolution, l.fps), l.portal_token.clone())
        }
    };
    let Some((mut hold, size)) = asked(choice, &found.screens, title_bar, choices) else {
        return Prepared::None;
    };
    let panel = Panel::of(consumer);
    if let Some(held) = ctx.facts.screen_source.get(consumer) {
        // Another pick in the live's picker since (Apply, FR-006); the recording's panel locks.
        let repicked = consumer == Consumer::Live && hold.target == Target::Portal && held.token != token;
        if held.target.same(&hold.target) && !repicked {
            if held.waiting() {
                return Prepared::Waiting;
            }
            if consumer == Consumer::Live {
                let mut again = held.clone();
                if again.reapply(size, choices, found.screen_alone) {
                    again.stage = Stage::Opening(ctx.now + OPEN_WAIT);
                    notes.push(Note::ReopenScreen(consumer, Box::new(again)));
                    return Prepared::Waiting;
                }
            }
            return Prepared::Ready(held.video());
        }
        // A repicked cast closes, not handed back to the tab: the tab's stream is the new pick's.
        notes.push(Note::ReleaseScreen {
            consumer,
            hand_back: !repicked,
        });
    }
    let who = consumer.name();
    hold.token.clone_from(&token);
    hold.card = capture_card(encoder);
    let out = hold.video();
    log::info!(
        "{who}: opening {:?} ({}x{}@{}) at {}x{}@{}",
        hold.target,
        hold.width,
        hold.height,
        hold.fps,
        out.width,
        out.height,
        out.fps
    );
    if hold.target == Target::Portal {
        // The panel's Screen or window tab's stream, when it shows the card: no second session.
        let open = ctx.facts.source_tabs.get(panel).open;
        notes.push(Note::LendCast(panel));
        if !open && token.is_empty() {
            return match no_token {
                NoToken::ShowTab => {
                    log::info!("{who}: no portal token; showing the Screen or window tab");
                    notes.push(Note::CastTabAsked(panel));
                    Prepared::Waiting
                }
                NoToken::Nothing => {
                    log::info!("{who}: no portal token; nothing picked for the {who}");
                    Prepared::None
                }
            };
        }
    }
    notes.push(Note::HoldScreen(consumer, Box::new(hold)));
    Prepared::Waiting
}
