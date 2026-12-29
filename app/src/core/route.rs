//! The routing table: which features hear a [`Note`], in which order (FR-008, research R8). One
//! pure function, so every flow between features can be read in one place and is tested.

use std::time::Instant;

use super::{Msg, Note, Shell};
use crate::features::notices::logic::NoticeAction;
use crate::features::settings_panel::logic::Folder;
use crate::features::{
    access, appearance, bubbles, device_source, hotkeys, inputs, live, notices, power, preview, preview_audio,
    recording, screen_source, screenshot, settings_panel, sounds, source_tabs, tray, view, window,
};
use crate::panels::Panel;
use crate::services::screens::Consumer;

/// When each feature with a wake asks for its next tick ([`super::Logic::next_wake`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wakes {
    pub window: Option<Instant>,
    pub screenshot: Option<Instant>,
    pub preview: Option<Instant>,
    pub bubbles: Option<Instant>,
    pub preview_audio: Option<Instant>,
    pub inputs: Option<Instant>,
    pub sounds: Option<Instant>,
    pub device_source: Option<Instant>,
    pub screen_source: Option<Instant>,
    pub source_tabs: Option<Instant>,
    pub recording: Option<Instant>,
    pub live: Option<Instant>,
    pub access: Option<Instant>,
    pub power: Option<Instant>,
}

impl Wakes {
    /// The earliest of them.
    pub fn earliest(&self) -> Option<Instant> {
        [
            self.window,
            self.screenshot,
            self.preview,
            self.bubbles,
            self.preview_audio,
            self.inputs,
            self.sounds,
            self.device_source,
            self.screen_source,
            self.source_tabs,
            self.recording,
            self.live,
            self.access,
            self.power,
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

/// The ticks a [`Msg::Tick`] at `now` becomes: each feature whose wake came, in a fixed order
/// (research R8 case 7). The window first: its fullscreen leave came after the UI update and
/// before the screenshot's time in the loop's old order. The preview's relist, wake and access
/// checks, the preview audio's microphone access check, `[audio]` line and queued session, and the
/// audio inputs' retries and release waits, the event sounds' timers, and the recording's then the
/// live's wait for a device to play, and the screen hub's checks and the waits for a screen, window
/// or cast, and the shown source tab's list come before the recording's limits and footer second,
/// last as `App`'s recording tick was, then the live's limits, footer second and sleep check, last as
/// `App`'s live tick was, then Access's next gathering during a live (before: after `App`'s tick),
/// then the screens-on rule, last as `App`'s 1 s tick was (accepted differences, T019, T026, T027,
/// T028, T030, T031, T032, T036, T038, T039, T042).
pub fn ticks(wakes: Wakes, now: Instant) -> Vec<Msg> {
    let due = |wake: Option<Instant>| wake.is_some_and(|at| at <= now);
    [
        due(wakes.window).then_some(Msg::Window(window::Event::Tick)),
        due(wakes.screenshot).then_some(Msg::Screenshot(screenshot::Event::Tick)),
        due(wakes.preview).then_some(Msg::Preview(preview::Event::Tick)),
        due(wakes.bubbles).then_some(Msg::Bubbles(bubbles::Event::Tick)),
        due(wakes.preview_audio).then_some(Msg::PreviewAudio(preview_audio::Event::Tick)),
        due(wakes.inputs).then_some(Msg::Inputs(inputs::Event::Tick)),
        due(wakes.sounds).then_some(Msg::Sounds(sounds::Event::Tick)),
        due(wakes.device_source).then_some(Msg::DeviceSource(device_source::Event::Tick)),
        due(wakes.screen_source).then_some(Msg::ScreenSource(screen_source::Event::Tick)),
        due(wakes.source_tabs).then_some(Msg::SourceTabs(source_tabs::Event::Tick)),
        due(wakes.recording).then_some(Msg::Recording(recording::Event::Tick)),
        due(wakes.live).then_some(Msg::Live(live::Event::Tick)),
        due(wakes.access).then_some(Msg::Access(access::Event::Tick)),
        due(wakes.power).then_some(Msg::Power(power::Event::Tick)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The quits a [`Msg::Quit`] becomes: the features whose quit waits, the recording first (its file
/// is finished, at most its `QUIT_LIMIT`), then the live (it ends, at most its own), as `App`'s quit
/// asked them (research R8 case 6). The app exits once both are ready ([`crate::core::Logic::quit_ready`]).
pub fn quits() -> Vec<Msg> {
    vec![Msg::Recording(recording::Event::Quit), Msg::Live(live::Event::Quit)]
}

/// The messages `note` becomes, in the order the listeners get them.
pub fn route(note: Note) -> Vec<Msg> {
    match note {
        // Every text Rust handed out is read again from the new catalog, the tray's first as before;
        // the appearance hears it last, to end the switch's timing once everything shows the
        // language (FR-022, FR-024).
        Note::LanguageChanged => vec![
            Msg::Tray(tray::Event::LanguageChanged),
            Msg::Hotkeys(hotkeys::Event::LanguageChanged),
            Msg::Preview(preview::Event::LanguageChanged),
        ]
        .into_iter()
        .chain(menus_reset())
        .chain([
            Msg::View(view::Event::ShowState),
            Msg::Notices(notices::Event::LanguageChanged),
            Msg::Appearance(appearance::Event::LanguageShown),
        ])
        .collect(),
        Note::ShowNotice(notice) => vec![Msg::Notices(notices::Event::Show(notice))],
        Note::HotkeyPressed(action) => vec![match action {
            hotkeys::Action::Screenshot => Msg::Screenshot(screenshot::Event::Take),
            hotkeys::Action::RecordingScreenshot => Msg::Screenshot(screenshot::Event::TakeOutput(Consumer::Recording)),
            hotkeys::Action::LiveScreenshot => Msg::Screenshot(screenshot::Event::TakeOutput(Consumer::Live)),
            hotkeys::Action::Record => Msg::Recording(recording::Event::KeyPressed),
            hotkeys::Action::Live => Msg::Live(live::Event::GoAsked(live::logic::GoFrom::Hotkey)),
        }],
        Note::PlaySound(sound) => vec![Msg::Sounds(sounds::Event::Play(sound))],
        Note::ScreenshotDue => vec![Msg::Screenshot(screenshot::Event::Take)],
        // The notices first, as the window's focus reached them before the hotkeys.
        Note::WindowFocus(focused) => {
            let mut msgs = vec![Msg::Notices(notices::Event::Focus(focused))];
            if !focused {
                msgs.push(Msg::Hotkeys(hotkeys::Event::FocusLost));
            }
            msgs
        }
        Note::WindowShown => vec![Msg::Power(power::Event::Check)],
        // The screens-on rule reads the preview before it closes its device, as before.
        Note::WindowHidden => vec![
            Msg::Power(power::Event::Check),
            Msg::Preview(preview::Event::WindowHidden),
        ],
        // The video thread stops and the window goes before the screens-on rule reads it.
        Note::WindowGone => vec![
            Msg::Notices(notices::Event::Focus(false)),
            Msg::Shell(Shell::WindowGone),
            Msg::Power(power::Event::Check),
        ],
        Note::TrayShown => vec![Msg::Window(window::Event::TrayShown)],
        Note::TrayMissing => vec![Msg::Shell(Shell::StartWindow)],
        Note::QuitAsked => vec![Msg::Quit],
        Note::TrayRecordPicked => vec![Msg::Recording(recording::Event::Stop(recording::logic::StopFrom::Tray))],
        Note::TrayLivePicked => vec![Msg::Live(live::Event::Stop(live::logic::StopFrom::Tray))],
        // The video area's feed first, then the sound: it closes with a session the hub gave, not
        // when the same device opens again at once, where the next open hands it on (FR-018).
        Note::PreviewClosed { session, sound } => {
            let mut msgs = vec![Msg::View(view::Event::PreviewClosed)];
            if let (Some(session), true) = (session, sound) {
                msgs.push(Msg::PreviewAudio(preview_audio::Event::VideoClosed { session }));
            }
            msgs
        }
        Note::PreviewOpened { session, device, feed } => vec![
            Msg::View(view::Event::PreviewOpened(feed)),
            Msg::PreviewAudio(preview_audio::Event::VideoOpened { session, device }),
        ],
        Note::PreviewJoined { number, seen } => joined(number, seen),
        // The bubbles' wait first: the state message shows them (or not) at once.
        Note::PreviewState { plays } => vec![
            Msg::Bubbles(bubbles::Event::PreviewState { plays }),
            Msg::View(view::Event::ShowState),
        ],
        Note::PreviewChanged => preview_changed(),
        Note::MenusPicked => menus_reset(),
        // The bubbles read what the video area shows themselves.
        Note::InfoDue => vec![Msg::Bubbles(bubbles::Event::Show)],
        Note::NewSource => vec![Msg::Bubbles(bubbles::Event::NewSource)],
        Note::ViewTap(consumer, on) => vec![Msg::ScreenSource(screen_source::Event::View(consumer, on))],
        // The audio state first, as before, then the screens-on rule.
        Note::StateShown => vec![
            Msg::PreviewAudio(preview_audio::Event::StateShown),
            Msg::Power(power::Event::Check),
        ],
        // The panels' Audio lists: the preview's input in Stream's, and whether there is sound at
        // all in both.
        Note::PreviewAudioChanged => vec![
            Msg::Live(live::Event::Show(live::logic::Part::Audio)),
            Msg::Recording(recording::Event::Show(recording::logic::Part::Audio)),
        ],
        // What the audio inputs hear of the preview audio's session.
        Note::AudioMonitor(event) => vec![Msg::Inputs(inputs::Event::Monitor(event))],
        Note::PreviewInputAsked { input, exclusive } => {
            vec![Msg::Inputs(inputs::Event::PreviewAsked { input, exclusive })]
        }
        Note::PreviewInputLive(input) => vec![Msg::Inputs(inputs::Event::PreviewLive(input))],
        Note::PreviewInputLost => vec![Msg::Inputs(inputs::Event::PreviewLost)],
        Note::PreviewAudioClosing(session) => vec![Msg::Inputs(inputs::Event::PreviewClosing(session))],
        Note::PreviewAudioClosed(number) => vec![Msg::Inputs(inputs::Event::PreviewClosed(number))],
        Note::PreviewOutput(state) => vec![Msg::Sounds(sounds::Event::PreviewOutput(state))],
        Note::AudioReleased => vec![Msg::PreviewAudio(preview_audio::Event::Released)],
        // The preview locks its toolbar while its device is held.
        Note::DeviceHeld(Consumer::Recording, device) => vec![Msg::Preview(preview::Event::Recorded(device))],
        // The Record panel locks the device's color standard while the live holds it.
        Note::DeviceHeld(Consumer::Live, device) => vec![
            Msg::Preview(preview::Event::Streamed(device)),
            Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)),
        ],
        Note::HeldDeviceChanged(Consumer::Recording, change) => {
            vec![Msg::Recording(recording::Event::HeldDevice(change))]
        }
        Note::HeldDeviceChanged(Consumer::Live, change) => vec![Msg::Live(live::Event::HeldDevice(change))],
        Note::PreviewSessionEvent { session, event } => vec![Msg::Preview(preview::Event::Session { session, event })],
        Note::DeviceSignalLost(device) => vec![Msg::DeviceSource(device_source::Event::RetrySignal(device))],
        Note::DeviceRemoved(device) => vec![Msg::DeviceSource(device_source::Event::Removed(device))],
        // The preview first: what it opened is no longer lost, so the device never opens twice.
        Note::TryDevice(device) => vec![
            Msg::Preview(preview::Event::TryDevice(device.clone())),
            Msg::DeviceSource(device_source::Event::Reopen(device)),
        ],
        Note::TryDeviceAgain(device) => vec![Msg::DeviceSource(device_source::Event::TryAgain(device))],
        Note::PreviewLeftDevice(device) => vec![Msg::DeviceSource(device_source::Event::PreviewLeft(device))],
        Note::SystemWoke => vec![Msg::DeviceSource(device_source::Event::Woke)],
        Note::PreviewGaveUp(device) => vec![Msg::Preview(preview::Event::GaveUp(device))],
        Note::DeviceBack(device) => vec![Msg::Preview(preview::Event::DeviceBack(device))],
        Note::HeldScreenChanged(Consumer::Recording, change) => {
            vec![Msg::Recording(recording::Event::HeldScreen(change))]
        }
        // A recording of the same screen takes the live's session, at its size: the Record panel's warning
        // follows (compatibility FR-002a).
        Note::HeldScreenChanged(Consumer::Live, change) => vec![
            Msg::Live(live::Event::HeldScreen(change)),
            Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)),
        ],
        Note::CaptureCapped => vec![
            Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)),
            Msg::Live(live::Event::Show(live::logic::Part::Quality)),
        ],
        Note::SourceWaiting(Consumer::Recording) => vec![Msg::Recording(recording::Event::SourceWaiting)],
        Note::SourceWaiting(Consumer::Live) => vec![Msg::Live(live::Event::SourceWaiting)],
        Note::ReleaseSources(consumer) => release(consumer).into(),
        Note::ReleaseDevice(consumer) => vec![
            Msg::View(view::Event::End(consumer)),
            Msg::DeviceSource(device_source::Event::Release(consumer)),
        ],
        Note::ReleaseScreen { consumer, hand_back } => vec![
            Msg::View(view::Event::End(consumer)),
            Msg::ScreenSource(screen_source::Event::Release(consumer)),
            Msg::SourceTabs(if hand_back {
                source_tabs::Event::Return(Panel::of(consumer))
            } else {
                source_tabs::Event::Discard(Panel::of(consumer))
            }),
        ],
        Note::HoldDevice {
            consumer,
            device,
            mode,
            color,
        } => vec![Msg::DeviceSource(device_source::Event::Hold {
            consumer,
            device,
            mode,
            color,
        })],
        Note::LendCast(panel) => vec![Msg::SourceTabs(source_tabs::Event::Lend(panel))],
        Note::HoldScreen(consumer, hold) => vec![Msg::ScreenSource(screen_source::Event::Hold { consumer, hold })],
        Note::ReopenScreen(consumer, hold) => vec![Msg::ScreenSource(screen_source::Event::Reopen { consumer, hold })],
        // The source tabs show the panel on its Screen or window tab.
        Note::CastTabAsked(panel) => vec![Msg::SourceTabs(source_tabs::Event::CastTab(panel))],
        Note::SourceChanged(consumer) => vec![Msg::View(view::Event::Changed(consumer))],
        // A Record panel's pick becomes the recording's source, a Stream panel's the live's; a picked
        // window's app is named as the pick is handled.
        Note::SourcePicked(Panel::Record, pick) => vec![Msg::Recording(recording::Event::Picked { pick, name: None })],
        Note::SourcePicked(Panel::Stream, pick) => vec![Msg::Live(live::Event::Picked { pick, name: None })],
        // The panel's Devices tab and its Quality show the cast again; the Stream panel's shows it
        // too for the Record panel, as both list the devices.
        Note::PanelCastChanged(Panel::Record) => vec![
            Msg::Live(live::Event::Show(live::logic::Part::Devices)),
            Msg::Recording(recording::Event::Show(recording::logic::Part::Devices)),
        ],
        Note::PanelCastChanged(Panel::Stream) => vec![Msg::Live(live::Event::Show(live::logic::Part::Devices))],
        // Quality shows again in both panels, then the recording follows which panel is open.
        Note::PanelsViewed { record, stream } => vec![
            Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)),
            Msg::Live(live::Event::Show(live::logic::Part::Quality)),
            Msg::Recording(recording::Event::PanelsViewed { record, stream }),
        ],
        Note::AppsChanged => vec![
            Msg::Live(live::Event::Show(live::logic::Part::Audio)),
            Msg::Recording(recording::Event::Show(recording::logic::Part::Audio)),
        ],
        Note::SheetEscaped(Panel::Record) => vec![Msg::Recording(recording::Event::CloseSheet)],
        Note::SheetEscaped(Panel::Stream) => vec![Msg::Live(live::Event::CloseSheet)],
        Note::NoticeActed(action) => noticed(action),
        // The pipeline just built is fed: its video by the device or the screen held, then its audio
        // by the inputs' taps (an Apply's old taps let go first).
        Note::PipelineBuilt { consumer, audio } => vec![
            Msg::DeviceSource(device_source::Event::Feed(consumer)),
            Msg::ScreenSource(screen_source::Event::Feed(consumer)),
            Msg::Inputs(inputs::Event::Feed { consumer, audio }),
        ],
        // The sound's taps push nothing after the end of stream; the video's frames still come.
        Note::RecordingStopping => vec![
            Msg::Inputs(inputs::Event::Unfeed(Consumer::Recording)),
            Msg::Recording(recording::Event::Released),
        ],
        // The taps go first, then the device and the screen; the recording hears it is done.
        Note::RecordingReleasing => {
            let mut msgs = vec![Msg::Inputs(inputs::Event::Unfeed(Consumer::Recording))];
            msgs.extend(release(Consumer::Recording));
            msgs.push(Msg::Recording(recording::Event::Released));
            msgs
        }
        // The end returns to the preview (FR-015), then **View in preview**'s buttons, "Recording
        // continues" under a hidden preview, the recorded device's rows, the tray and the taskbar.
        Note::RecordingChanged(recording) => (!recording)
            .then_some(Msg::View(view::Event::End(Consumer::Recording)))
            .into_iter()
            .chain([
                Msg::View(view::Event::Show),
                Msg::View(view::Event::ShowState),
                Msg::Live(live::Event::Show(live::logic::Part::Devices)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Devices)),
                Msg::Tray(tray::Event::Activity),
            ])
            .collect(),
        Note::RecordSourceChosen | Note::LiveSourceChosen => vec![Msg::SourceTabs(source_tabs::Event::Show)],
        Note::LiveChoicesChanged => vec![Msg::Live(live::Event::ShowPending)],
        Note::WindowAsked => vec![Msg::Shell(Shell::ShowWindow)],
        Note::LiveStarting => vec![Msg::Notices(notices::Event::LiveStarted)],
        Note::LiveEnded(reason) => vec![Msg::Notices(notices::Event::LiveEnded(reason))],
        // The Record panel's Codec shows the format's next encoder.
        Note::LiveEncoderFailed(element) => vec![Msg::Recording(recording::Event::EncoderFailed(element))],
        // The live's pages show a minimized window.
        Note::LiveMinimized(minimized) => vec![Msg::Live(live::Event::Minimized(minimized))],
        // Access gathers at Go live, or shows the port closed.
        Note::LiveBound(bound) => vec![Msg::Access(access::Event::LiveBound(bound))],
        Note::ViewerLimitPicked(limit) => vec![Msg::Live(live::Event::ViewerLimit(limit))],
        // An Apply's swap: the view notes whether it shows the live, then the live opens the
        // source; the view follows the new one once it gives frames.
        Note::LiveSwap => vec![Msg::View(view::Event::Swap), Msg::Live(live::Event::Swap)],
        Note::LiveSwapped => vec![Msg::View(view::Event::Swapped)],
        // An Apply stops the feeding (the taps push nothing after the end of stream): the taps, the
        // device's and the screen's, then the live hears it is done. The end lets the taps go,
        // then the device and the screen.
        Note::LiveReleasing(live::logic::Release::Feeding) => vec![
            Msg::Inputs(inputs::Event::Unfeed(Consumer::Live)),
            Msg::DeviceSource(device_source::Event::Unfeed(Consumer::Live)),
            Msg::ScreenSource(screen_source::Event::Unfeed(Consumer::Live)),
            Msg::Live(live::Event::Released),
        ],
        Note::LiveReleasing(live::logic::Release::All) => {
            let mut msgs = vec![Msg::Inputs(inputs::Event::Unfeed(Consumer::Live))];
            msgs.extend(release(Consumer::Live));
            msgs.push(Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)));
            msgs.push(Msg::Live(live::Event::Released));
            msgs
        }
        // The tray and the taskbar (FR-037), **View in preview** (FR-004), then the pending changes.
        Note::LiveShown => vec![
            Msg::Tray(tray::Event::Activity),
            Msg::View(view::Event::Show),
            Msg::Live(live::Event::ShowPending),
        ],
        Note::LiveRouterStarted(started) => vec![Msg::Access(access::Event::RouterStarted(started))],
        Note::LiveRouterFound(state) => vec![Msg::Access(access::Event::RouterFound(state))],
        Note::PcAddresses(pc) => vec![Msg::Live(live::Event::PcAddresses(pc))],
        Note::LiveServerClosed => vec![Msg::Access(access::Event::ServerClosed)],
        Note::OpeningsSaved => vec![Msg::Shell(Shell::FlushSettings)],
        #[cfg(test)]
        Note::Probe(_) => Vec::new(),
    }
}

/// What an event notice's button asks for, told to its feature (device FR-027, screenshot FR-008,
/// recording FR-035b, direct link FR-033). **Show** is the notices' own.
fn noticed(action: NoticeAction) -> Vec<Msg> {
    vec![match action {
        NoticeAction::Open(device) => Msg::Preview(preview::Event::NoticeOpen(device)),
        NoticeAction::Show(_) => return Vec::new(),
        NoticeAction::Settings => Msg::SettingsPanel(settings_panel::Event::FoldersAsked(Folder::Screenshots)),
        NoticeAction::RecordingFolder => Msg::SettingsPanel(settings_panel::Event::FoldersAsked(Folder::Recordings)),
        NoticeAction::RecordSource => Msg::Recording(recording::Event::SourceAsked),
        NoticeAction::RetryRecording => Msg::Recording(recording::Event::RetryAsked),
        NoticeAction::LiveSettings => Msg::Access(access::Event::PortAsked),
        NoticeAction::LiveSource => Msg::Live(live::Event::SourceAsked),
        NoticeAction::RetryLive => Msg::Live(live::Event::RetryAsked),
    }]
}

/// What follows the preview's device outside the preview, after each event it handled: the Audio
/// select (the open video device, or while hidden the one showing would open, preview extras
/// FR-010a), the Stream and Record panels' Audio lists and Devices rows, and **View in preview**,
/// which hides for the preview's device (recording FR-015, direct link FR-004).
fn preview_changed() -> Vec<Msg> {
    vec![
        Msg::PreviewAudio(preview_audio::Event::VideoChosen),
        Msg::Live(live::Event::Show(live::logic::Part::Audio)),
        Msg::Recording(recording::Event::Show(recording::logic::Part::Audio)),
        Msg::Live(live::Event::Show(live::logic::Part::Devices)),
        Msg::Recording(recording::Event::Show(recording::logic::Part::Devices)),
        Msg::View(view::Event::Show),
    ]
}

/// The menus outside the preview shown again even if unchanged (after a toolbar pick, which the
/// preview shows again itself, and after a language change): a select marks the row picked
/// itself, which the choices may not follow.
fn menus_reset() -> Vec<Msg> {
    let mut msgs = vec![
        Msg::PreviewAudio(preview_audio::Event::MenusReset),
        Msg::Recording(recording::Event::MenusReset),
        Msg::Live(live::Event::MenusReset),
        Msg::Live(live::Event::Show(live::logic::Part::Audio)),
    ];
    msgs.extend(preview_changed());
    msgs
}

/// The preview joined a session the recording or the live kept: the events the session sent before
/// reach its listeners again under its number, as they came (playing, range, first frame).
fn joined(number: u64, seen: crate::services::sources::Seen) -> Vec<Msg> {
    log::info!("preview: joined the running session {number}");
    let playing = seen
        .playing
        .map(|(format, matrix)| capture::SessionEvent::Playing { format, matrix });
    let range = seen.range.map(capture::SessionEvent::Range);
    let first = seen.first_frame.then_some(capture::SessionEvent::FirstFrame);
    [playing, range, first]
        .into_iter()
        .flatten()
        .map(|event| Msg::Session { number, event })
        .collect()
}

/// `consumer` lets its device and its screen go (its taps went before): **View in preview** returns
/// to the preview while the source still shows (recording FR-015, direct link FR-004), then the
/// device, then the screen, window or cast, whose portal session still alive goes back to the
/// panel's tab. Also where a start does not go on (`Note::ReleaseSources`).
pub fn release(consumer: Consumer) -> [Msg; 4] {
    [
        Msg::View(view::Event::End(consumer)),
        Msg::DeviceSource(device_source::Event::Release(consumer)),
        Msg::ScreenSource(screen_source::Event::Release(consumer)),
        Msg::SourceTabs(source_tabs::Event::Return(Panel::of(consumer))),
    ]
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use settings::Store;

    use super::*;
    use crate::core::router::{Features, Router, Turn};
    use crate::core::{Ctx, Facts, Logic as _};

    #[test]
    fn a_probe_reaches_no_feature() {
        assert!(route(Note::Probe(1)).is_empty());
    }

    #[test]
    fn a_language_change_reaches_the_tray_and_the_hotkeys_first_and_the_appearance_last() {
        let msgs = route(Note::LanguageChanged);
        assert!(matches!(
            msgs.as_slice(),
            [
                Msg::Tray(tray::Event::LanguageChanged),
                Msg::Hotkeys(hotkeys::Event::LanguageChanged),
                Msg::Preview(preview::Event::LanguageChanged),
                // The menus outside the preview, then the video area's state message.
                Msg::PreviewAudio(preview_audio::Event::MenusReset),
                Msg::Recording(recording::Event::MenusReset),
                Msg::Live(live::Event::MenusReset),
                Msg::Live(live::Event::Show(live::logic::Part::Audio)),
                Msg::PreviewAudio(preview_audio::Event::VideoChosen),
                Msg::Live(live::Event::Show(live::logic::Part::Audio)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Audio)),
                Msg::Live(live::Event::Show(live::logic::Part::Devices)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Devices)),
                Msg::View(view::Event::Show),
                Msg::View(view::Event::ShowState),
                Msg::Notices(notices::Event::LanguageChanged),
                Msg::Appearance(appearance::Event::LanguageShown)
            ]
        ));
    }

    #[test]
    fn a_hotkey_press_reaches_the_feature_its_action_runs() {
        let one = |action| {
            let mut msgs = route(Note::HotkeyPressed(action));
            assert_eq!(msgs.len(), 1);
            msgs.remove(0)
        };
        assert!(matches!(
            one(hotkeys::Action::Screenshot),
            Msg::Screenshot(screenshot::Event::Take)
        ));
        assert!(matches!(
            one(hotkeys::Action::RecordingScreenshot),
            Msg::Screenshot(screenshot::Event::TakeOutput(Consumer::Recording))
        ));
        assert!(matches!(
            one(hotkeys::Action::LiveScreenshot),
            Msg::Screenshot(screenshot::Event::TakeOutput(Consumer::Live))
        ));
        assert!(matches!(
            one(hotkeys::Action::Record),
            Msg::Recording(recording::Event::KeyPressed)
        ));
        assert!(matches!(
            one(hotkeys::Action::Live),
            Msg::Live(live::Event::GoAsked(live::logic::GoFrom::Hotkey))
        ));
    }

    #[test]
    fn a_sound_reaches_the_event_sounds_and_a_due_screenshot_the_screenshot() {
        let sound = audio::sound::Sound::Screenshot;
        assert!(matches!(
            route(Note::PlaySound(sound)).as_slice(),
            [Msg::Sounds(sounds::Event::Play(audio::sound::Sound::Screenshot))]
        ));
        assert!(matches!(
            route(Note::ScreenshotDue).as_slice(),
            [Msg::Screenshot(screenshot::Event::Take)]
        ));
    }

    #[test]
    fn the_window_s_focus_reaches_the_notices_and_its_loss_the_hotkeys() {
        assert!(matches!(
            route(Note::WindowFocus(true)).as_slice(),
            [Msg::Notices(notices::Event::Focus(true))]
        ));
        assert!(matches!(
            route(Note::WindowFocus(false)).as_slice(),
            [
                Msg::Notices(notices::Event::Focus(false)),
                Msg::Hotkeys(hotkeys::Event::FocusLost)
            ]
        ));
    }

    #[test]
    fn the_window_s_changes_reach_the_app() {
        assert!(matches!(
            route(Note::WindowShown).as_slice(),
            [Msg::Power(power::Event::Check)]
        ));
        // Hidden: the screens-on rule reads the preview before it closes its device.
        assert!(matches!(
            route(Note::WindowHidden).as_slice(),
            [
                Msg::Power(power::Event::Check),
                Msg::Preview(preview::Event::WindowHidden)
            ]
        ));
        assert!(matches!(route(Note::QuitAsked).as_slice(), [Msg::Quit]));
        assert!(matches!(
            route(Note::TrayShown).as_slice(),
            [Msg::Window(window::Event::TrayShown)]
        ));
        assert!(matches!(
            route(Note::TrayMissing).as_slice(),
            [Msg::Shell(Shell::StartWindow)]
        ));
        assert!(matches!(
            route(Note::WindowAsked).as_slice(),
            [Msg::Shell(Shell::ShowWindow)]
        ));
        // Gone: event notices go to the system before the window is dropped, then the screens-on
        // rule reads it gone.
        assert!(matches!(
            route(Note::WindowGone).as_slice(),
            [
                Msg::Notices(notices::Event::Focus(false)),
                Msg::Shell(Shell::WindowGone),
                Msg::Power(power::Event::Check)
            ]
        ));
    }

    #[test]
    fn the_tray_s_record_and_live_reach_their_features_and_the_openings_are_written() {
        assert!(matches!(
            route(Note::TrayRecordPicked).as_slice(),
            [Msg::Recording(recording::Event::Stop(recording::logic::StopFrom::Tray))]
        ));
        assert!(matches!(
            route(Note::TrayLivePicked).as_slice(),
            [Msg::Live(live::Event::Stop(live::logic::StopFrom::Tray))]
        ));
        assert!(matches!(
            route(Note::OpeningsSaved).as_slice(),
            [Msg::Shell(Shell::FlushSettings)]
        ));
    }

    #[test]
    fn a_notice_reaches_the_notices() {
        let msgs = route(Note::ShowNotice(notices::EventNotice::NotLive));
        assert!(matches!(
            msgs.as_slice(),
            [Msg::Notices(notices::Event::Show(notices::EventNotice::NotLive))]
        ));
    }

    #[test]
    fn the_preview_s_notes_reach_the_view_the_sound_and_the_app_in_order() {
        // The sound closes with a session the hub gave, not when the same device opens again.
        assert!(matches!(
            route(Note::PreviewClosed {
                session: Some(3),
                sound: true
            })
            .as_slice(),
            [
                Msg::View(view::Event::PreviewClosed),
                Msg::PreviewAudio(preview_audio::Event::VideoClosed { session: 3 })
            ]
        ));
        for (session, sound) in [(Some(3), false), (None, true)] {
            assert!(matches!(
                route(Note::PreviewClosed { session, sound }).as_slice(),
                [Msg::View(view::Event::PreviewClosed)]
            ));
        }
        let feed = crate::render::Feed {
            session: 9,
            fps: 60.0,
            gpu_performance: true,
        };
        let device = capture::Device::described("v4l2:1", "Card", Vec::new());
        assert!(matches!(
            route(Note::PreviewOpened {
                session: 3,
                device,
                feed
            })
            .as_slice(),
            [
                Msg::View(view::Event::PreviewOpened(crate::render::Feed { session: 9, .. })),
                Msg::PreviewAudio(preview_audio::Event::VideoOpened { session: 3, .. })
            ]
        ));
        let seen = crate::services::sources::Seen::default();
        assert!(route(Note::PreviewJoined { number: 9, seen }).is_empty());
        let seen = crate::services::sources::Seen {
            playing: None,
            range: Some(capture::Range::Full),
            first_frame: true,
        };
        assert!(matches!(
            route(Note::PreviewJoined { number: 9, seen }).as_slice(),
            [
                Msg::Session {
                    number: 9,
                    event: capture::SessionEvent::Range(capture::Range::Full)
                },
                Msg::Session {
                    number: 9,
                    event: capture::SessionEvent::FirstFrame
                }
            ]
        ));
        assert!(matches!(
            route(Note::PreviewState { plays: true }).as_slice(),
            [
                Msg::Bubbles(bubbles::Event::PreviewState { plays: true }),
                Msg::View(view::Event::ShowState)
            ]
        ));
        // What follows the preview's device: the Audio select, the panels' rows, the view.
        let changed = [
            Msg::PreviewAudio(preview_audio::Event::VideoChosen),
            Msg::Live(live::Event::Show(live::logic::Part::Audio)),
            Msg::Recording(recording::Event::Show(recording::logic::Part::Audio)),
            Msg::Live(live::Event::Show(live::logic::Part::Devices)),
            Msg::Recording(recording::Event::Show(recording::logic::Part::Devices)),
            Msg::View(view::Event::Show),
        ];
        let shown = |msgs: &[Msg]| msgs.iter().map(|msg| format!("{msg:?}")).collect::<Vec<_>>();
        assert_eq!(shown(&route(Note::PreviewChanged)), shown(&changed));
        // A toolbar pick: every menu again, then the same.
        let picked = route(Note::MenusPicked);
        assert!(matches!(
            &picked[..4],
            [
                Msg::PreviewAudio(preview_audio::Event::MenusReset),
                Msg::Recording(recording::Event::MenusReset),
                Msg::Live(live::Event::MenusReset),
                Msg::Live(live::Event::Show(live::logic::Part::Audio))
            ]
        ));
        assert_eq!(shown(&picked[4..]), shown(&changed));
    }

    #[test]
    fn the_bubbles_show_what_the_video_area_shows() {
        assert!(matches!(
            route(Note::InfoDue).as_slice(),
            [Msg::Bubbles(bubbles::Event::Show)]
        ));
        assert!(matches!(
            route(Note::NewSource).as_slice(),
            [Msg::Bubbles(bubbles::Event::NewSource)]
        ));
        assert!(matches!(
            route(Note::ViewTap(Consumer::Live, false)).as_slice(),
            [Msg::ScreenSource(screen_source::Event::View(Consumer::Live, false))]
        ));
    }

    #[test]
    fn the_view_s_state_message_reaches_the_audio_state_then_the_screens_on_rule() {
        assert!(matches!(
            route(Note::StateShown).as_slice(),
            [
                Msg::PreviewAudio(preview_audio::Event::StateShown),
                Msg::Power(power::Event::Check)
            ]
        ));
    }

    #[test]
    fn the_preview_audio_s_session_reaches_the_inputs_and_their_release_the_preview_audio() {
        assert!(matches!(
            route(Note::PreviewInputAsked {
                input: Some("card".into()),
                exclusive: true
            })
            .as_slice(),
            [Msg::Inputs(inputs::Event::PreviewAsked { exclusive: true, .. })]
        ));
        assert!(matches!(
            route(Note::PreviewInputLive("card".into())).as_slice(),
            [Msg::Inputs(inputs::Event::PreviewLive(_))]
        ));
        assert!(matches!(
            route(Note::PreviewInputLost).as_slice(),
            [Msg::Inputs(inputs::Event::PreviewLost)]
        ));
        assert!(matches!(
            route(Note::PreviewAudioClosing(Some(3))).as_slice(),
            [Msg::Inputs(inputs::Event::PreviewClosing(Some(3)))]
        ));
        assert!(matches!(
            route(Note::PreviewAudioClosed(3)).as_slice(),
            [Msg::Inputs(inputs::Event::PreviewClosed(3))]
        ));
        assert!(matches!(
            route(Note::AudioMonitor(platform::audio::AudioEvent::Removed("card".into()))).as_slice(),
            [Msg::Inputs(inputs::Event::Monitor(_))]
        ));
        assert!(matches!(
            route(Note::AudioReleased).as_slice(),
            [Msg::PreviewAudio(preview_audio::Event::Released)]
        ));
    }

    #[test]
    fn the_device_source_reaches_the_preview_the_consumers_and_itself() {
        use crate::features::device_source::logic::Change;
        assert!(matches!(
            route(Note::DeviceHeld(Consumer::Recording, Some("v4l2:1".into()))).as_slice(),
            [Msg::Preview(preview::Event::Recorded(Some(id)))] if id == "v4l2:1"
        ));
        assert!(matches!(
            route(Note::DeviceHeld(Consumer::Live, None)).as_slice(),
            [
                Msg::Preview(preview::Event::Streamed(None)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Quality))
            ]
        ));
        assert!(matches!(
            route(Note::HeldDeviceChanged(Consumer::Live, Change::Failed)).as_slice(),
            [Msg::Live(live::Event::HeldDevice(Change::Failed))]
        ));
        assert!(matches!(
            route(Note::PreviewSessionEvent {
                session: 4,
                event: capture::SessionEvent::FirstFrame
            })
            .as_slice(),
            [Msg::Preview(preview::Event::Session {
                session: 4,
                event: capture::SessionEvent::FirstFrame
            })]
        ));
        assert!(matches!(
            route(Note::DeviceSignalLost("v4l2:1".into())).as_slice(),
            [Msg::DeviceSource(device_source::Event::RetrySignal(id))] if id == "v4l2:1"
        ));
        assert!(matches!(
            route(Note::DeviceRemoved("v4l2:1".into())).as_slice(),
            [Msg::DeviceSource(device_source::Event::Removed(id))] if id == "v4l2:1"
        ));
        assert!(matches!(
            route(Note::TryDevice("v4l2:1".into())).as_slice(),
            [
                Msg::Preview(preview::Event::TryDevice(previewed)),
                Msg::DeviceSource(device_source::Event::Reopen(id))
            ] if previewed == "v4l2:1" && id == "v4l2:1"
        ));
        assert!(matches!(
            route(Note::TryDeviceAgain("v4l2:1".into())).as_slice(),
            [Msg::DeviceSource(device_source::Event::TryAgain(id))] if id == "v4l2:1"
        ));
        assert!(matches!(
            route(Note::PreviewLeftDevice("v4l2:1".into())).as_slice(),
            [Msg::DeviceSource(device_source::Event::PreviewLeft(id))] if id == "v4l2:1"
        ));
        assert!(matches!(
            route(Note::SystemWoke).as_slice(),
            [Msg::DeviceSource(device_source::Event::Woke)]
        ));
        assert!(matches!(
            route(Note::PreviewGaveUp("v4l2:1".into())).as_slice(),
            [Msg::Preview(preview::Event::GaveUp(id))] if id == "v4l2:1"
        ));
        assert!(matches!(
            route(Note::DeviceBack("v4l2:1".into())).as_slice(),
            [Msg::Preview(preview::Event::DeviceBack(id))] if id == "v4l2:1"
        ));
    }

    #[test]
    fn the_screen_source_s_changes_reach_their_consumer() {
        use crate::features::screen_source::logic::Change;
        assert!(matches!(
            route(Note::HeldScreenChanged(Consumer::Recording, Change::Ready)).as_slice(),
            [Msg::Recording(recording::Event::HeldScreen(Change::Ready))]
        ));
        assert!(matches!(
            route(Note::HeldScreenChanged(Consumer::Live, Change::Closed)).as_slice(),
            [
                Msg::Live(live::Event::HeldScreen(Change::Closed)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Quality))
            ]
        ));
    }

    #[test]
    fn a_consumer_s_choice_releases_through_the_view_first_and_holds_through_the_sources() {
        use crate::features::screen_source::logic::{Hold, Target};
        assert!(matches!(
            route(Note::ReleaseDevice(Consumer::Live)).as_slice(),
            [
                Msg::View(view::Event::End(Consumer::Live)),
                Msg::DeviceSource(device_source::Event::Release(Consumer::Live))
            ]
        ));
        for (hand_back, returned) in [(true, true), (false, false)] {
            let msgs = route(Note::ReleaseScreen {
                consumer: Consumer::Live,
                hand_back,
            });
            assert!(matches!(
                msgs.as_slice(),
                [
                    Msg::View(view::Event::End(Consumer::Live)),
                    Msg::ScreenSource(screen_source::Event::Release(Consumer::Live)),
                    Msg::SourceTabs(tab)
                ] if matches!(tab, source_tabs::Event::Return(Panel::Stream)) == returned
                    && matches!(tab, source_tabs::Event::Discard(Panel::Stream)) != returned
            ));
        }
        assert!(matches!(
            route(Note::ReleaseSources(Consumer::Recording)).as_slice(),
            [
                Msg::View(view::Event::End(Consumer::Recording)),
                Msg::DeviceSource(device_source::Event::Release(Consumer::Recording)),
                Msg::ScreenSource(screen_source::Event::Release(Consumer::Recording)),
                Msg::SourceTabs(source_tabs::Event::Return(Panel::Record))
            ]
        ));
        let mode = capture::Mode {
            width: 1920,
            height: 1080,
            fps: (60, 1),
            format: capture::mode::Format::Nv12,
            manual_only: false,
        };
        assert!(matches!(
            route(Note::HoldDevice {
                consumer: Consumer::Recording,
                device: Box::new(capture::Device::described("v4l2:1", "Card", vec![mode.clone()])),
                mode,
                color: capture::ColorChoice::default(),
            })
            .as_slice(),
            [Msg::DeviceSource(device_source::Event::Hold {
                consumer: Consumer::Recording,
                ..
            })]
        ));
        let hold = Box::new(Hold::new(
            Target::Portal,
            recording::logic::ShownName::Screen,
            (1920, 1080, 0),
            record::pipeline::InputMemory::System,
            (None, None),
        ));
        assert!(matches!(
            route(Note::LendCast(Panel::Stream)).as_slice(),
            [Msg::SourceTabs(source_tabs::Event::Lend(Panel::Stream))]
        ));
        assert!(matches!(
            route(Note::HoldScreen(Consumer::Live, hold.clone())).as_slice(),
            [Msg::ScreenSource(screen_source::Event::Hold {
                consumer: Consumer::Live,
                ..
            })]
        ));
        assert!(matches!(
            route(Note::ReopenScreen(Consumer::Live, hold)).as_slice(),
            [Msg::ScreenSource(screen_source::Event::Reopen {
                consumer: Consumer::Live,
                ..
            })]
        ));
        assert!(matches!(
            route(Note::CastTabAsked(Panel::Record)).as_slice(),
            [Msg::SourceTabs(source_tabs::Event::CastTab(Panel::Record))]
        ));
        assert!(matches!(
            route(Note::SourceChanged(Consumer::Live)).as_slice(),
            [Msg::View(view::Event::Changed(Consumer::Live))]
        ));
        // An Apply's swap: the view notes whether it shows the live first, then the live opens the source.
        assert!(matches!(
            route(Note::LiveSwap).as_slice(),
            [Msg::View(view::Event::Swap), Msg::Live(live::Event::Swap)]
        ));
        assert!(matches!(
            route(Note::LiveSwapped).as_slice(),
            [Msg::View(view::Event::Swapped)]
        ));
    }

    #[test]
    fn the_source_tabs_picks_reach_their_panel_s_feature() {
        use crate::features::source_tabs::logic::Pick;
        use crate::panels::Panel;
        assert!(matches!(
            route(Note::SourcePicked(Panel::Stream, Pick::Cast)).as_slice(),
            [Msg::Live(live::Event::Picked {
                pick: Pick::Cast,
                name: None
            })]
        ));
        assert!(matches!(
            route(Note::SourcePicked(Panel::Record, Pick::Cast)).as_slice(),
            [Msg::Recording(recording::Event::Picked {
                pick: Pick::Cast,
                name: None
            })]
        ));
        assert!(matches!(
            route(Note::PanelCastChanged(Panel::Record)).as_slice(),
            [
                Msg::Live(live::Event::Show(live::logic::Part::Devices)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Devices))
            ]
        ));
        assert!(matches!(
            route(Note::PanelCastChanged(Panel::Stream)).as_slice(),
            [Msg::Live(live::Event::Show(live::logic::Part::Devices))]
        ));
    }

    #[test]
    fn a_recording_s_start_and_end_reach_the_view_the_rows_and_the_tray() {
        assert!(matches!(
            route(Note::RecordingChanged(false)).as_slice(),
            [
                Msg::View(view::Event::End(Consumer::Recording)),
                Msg::View(view::Event::Show),
                Msg::View(view::Event::ShowState),
                Msg::Live(live::Event::Show(live::logic::Part::Devices)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Devices)),
                Msg::Tray(tray::Event::Activity)
            ]
        ));
        assert!(matches!(
            route(Note::RecordingChanged(true)).as_slice(),
            [Msg::View(view::Event::Show), .., Msg::Tray(tray::Event::Activity)]
        ));
        assert_eq!(route(Note::RecordingChanged(true)).len(), 5);
    }

    #[test]
    fn a_pipeline_built_is_fed_video_first_then_its_audio_taps() {
        let audio = vec![(0, inputs::logic::Tapped::Input("mic".into()))];
        let routed = route(Note::PipelineBuilt {
            consumer: Consumer::Recording,
            audio: audio.clone(),
        });
        assert!(matches!(
            routed.as_slice(),
            [
                Msg::DeviceSource(device_source::Event::Feed(Consumer::Recording)),
                Msg::ScreenSource(screen_source::Event::Feed(Consumer::Recording)),
                Msg::Inputs(inputs::Event::Feed { consumer: Consumer::Recording, audio: tapped }),
            ] if *tapped == audio
        ));
        assert!(matches!(
            route(Note::LiveMinimized(true)).as_slice(),
            [Msg::Live(live::Event::Minimized(true))]
        ));
    }

    #[test]
    fn the_taps_go_before_the_sources_are_released_or_their_feeding_stops() {
        // A recording that stops keeps its video source for the frames on their way.
        assert!(matches!(
            route(Note::RecordingStopping).as_slice(),
            [
                Msg::Inputs(inputs::Event::Unfeed(Consumer::Recording)),
                Msg::Recording(recording::Event::Released),
            ]
        ));
        assert!(matches!(
            route(Note::RecordingReleasing).as_slice(),
            [
                Msg::Inputs(inputs::Event::Unfeed(Consumer::Recording)),
                Msg::View(view::Event::End(Consumer::Recording)),
                Msg::DeviceSource(device_source::Event::Release(Consumer::Recording)),
                Msg::ScreenSource(screen_source::Event::Release(Consumer::Recording)),
                Msg::SourceTabs(source_tabs::Event::Return(Panel::Record)),
                Msg::Recording(recording::Event::Released),
            ]
        ));
        assert!(matches!(
            route(Note::LiveReleasing(live::logic::Release::Feeding)).as_slice(),
            [
                Msg::Inputs(inputs::Event::Unfeed(Consumer::Live)),
                Msg::DeviceSource(device_source::Event::Unfeed(Consumer::Live)),
                Msg::ScreenSource(screen_source::Event::Unfeed(Consumer::Live)),
                Msg::Live(live::Event::Released),
            ]
        ));
        assert!(matches!(
            route(Note::LiveReleasing(live::logic::Release::All)).as_slice(),
            [
                Msg::Inputs(inputs::Event::Unfeed(Consumer::Live)),
                Msg::View(view::Event::End(Consumer::Live)),
                Msg::DeviceSource(device_source::Event::Release(Consumer::Live)),
                Msg::ScreenSource(screen_source::Event::Release(Consumer::Live)),
                Msg::SourceTabs(source_tabs::Event::Return(Panel::Stream)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)),
                Msg::Live(live::Event::Released),
            ]
        ));
    }

    #[test]
    fn the_record_and_stream_panels_choices_reach_the_cards() {
        for note in [Note::RecordSourceChosen, Note::LiveSourceChosen] {
            assert!(matches!(
                route(note).as_slice(),
                [Msg::SourceTabs(source_tabs::Event::Show)]
            ));
        }
        assert!(matches!(
            route(Note::LiveChoicesChanged).as_slice(),
            [Msg::Live(live::Event::ShowPending)]
        ));
        // The footer shown: the tray and **View in preview**, then the live's own pending changes.
        assert!(matches!(
            route(Note::LiveShown).as_slice(),
            [
                Msg::Tray(tray::Event::Activity),
                Msg::View(view::Event::Show),
                Msg::Live(live::Event::ShowPending)
            ]
        ));
        // A source's wait reaches its consumer only.
        assert!(matches!(
            route(Note::SourceWaiting(Consumer::Recording)).as_slice(),
            [Msg::Recording(recording::Event::SourceWaiting)]
        ));
        assert!(matches!(
            route(Note::SourceWaiting(Consumer::Live)).as_slice(),
            [Msg::Live(live::Event::SourceWaiting)]
        ));
        assert!(matches!(
            route(Note::CaptureCapped).as_slice(),
            [
                Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)),
                Msg::Live(live::Event::Show(live::logic::Part::Quality))
            ]
        ));
    }

    #[test]
    fn the_panels_view_the_apps_the_sheets_and_the_notices_buttons_reach_their_features() {
        assert!(matches!(
            route(Note::PanelsViewed {
                record: true,
                stream: false
            })
            .as_slice(),
            [
                Msg::Recording(recording::Event::Show(recording::logic::Part::Quality)),
                Msg::Live(live::Event::Show(live::logic::Part::Quality)),
                Msg::Recording(recording::Event::PanelsViewed {
                    record: true,
                    stream: false
                })
            ]
        ));
        assert!(matches!(
            route(Note::AppsChanged).as_slice(),
            [
                Msg::Live(live::Event::Show(live::logic::Part::Audio)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Audio))
            ]
        ));
        assert!(matches!(
            route(Note::SheetEscaped(Panel::Record)).as_slice(),
            [Msg::Recording(recording::Event::CloseSheet)]
        ));
        assert!(matches!(
            route(Note::SheetEscaped(Panel::Stream)).as_slice(),
            [Msg::Live(live::Event::CloseSheet)]
        ));
        let acted = |action| route(Note::NoticeActed(action));
        assert!(matches!(
            acted(NoticeAction::Open("card".into())).as_slice(),
            [Msg::Preview(preview::Event::NoticeOpen(id))] if id == "card"
        ));
        assert!(acted(NoticeAction::Show("shot.png".into())).is_empty());
        assert!(matches!(
            acted(NoticeAction::Settings).as_slice(),
            [Msg::SettingsPanel(settings_panel::Event::FoldersAsked(
                Folder::Screenshots
            ))]
        ));
        assert!(matches!(
            acted(NoticeAction::RecordingFolder).as_slice(),
            [Msg::SettingsPanel(settings_panel::Event::FoldersAsked(
                Folder::Recordings
            ))]
        ));
        assert!(matches!(
            acted(NoticeAction::RecordSource).as_slice(),
            [Msg::Recording(recording::Event::SourceAsked)]
        ));
        assert!(matches!(
            acted(NoticeAction::RetryRecording).as_slice(),
            [Msg::Recording(recording::Event::RetryAsked)]
        ));
        assert!(matches!(
            acted(NoticeAction::LiveSettings).as_slice(),
            [Msg::Access(access::Event::PortAsked)]
        ));
        assert!(matches!(
            acted(NoticeAction::LiveSource).as_slice(),
            [Msg::Live(live::Event::SourceAsked)]
        ));
        assert!(matches!(
            acted(NoticeAction::RetryLive).as_slice(),
            [Msg::Live(live::Event::RetryAsked)]
        ));
    }

    #[test]
    fn the_preview_audio_s_changes_reach_the_panels_audio_lists() {
        assert!(matches!(
            route(Note::PreviewAudioChanged).as_slice(),
            [
                Msg::Live(live::Event::Show(live::logic::Part::Audio)),
                Msg::Recording(recording::Event::Show(recording::logic::Part::Audio))
            ]
        ));
    }

    #[test]
    fn a_tick_reaches_the_due_features_window_first_then_screenshot_preview_bubbles_audio_inputs_sounds_sources_recording_live_access_power()
     {
        // Research R8 case 7.
        let now = Instant::now();
        let all = Wakes {
            window: Some(now),
            screenshot: Some(now - Duration::from_secs(1)),
            preview: Some(now),
            bubbles: Some(now),
            preview_audio: Some(now),
            inputs: Some(now),
            sounds: Some(now),
            device_source: Some(now),
            screen_source: Some(now),
            source_tabs: Some(now),
            recording: Some(now),
            live: Some(now),
            access: Some(now),
            power: Some(now),
        };
        assert!(matches!(
            ticks(all, now).as_slice(),
            [
                Msg::Window(window::Event::Tick),
                Msg::Screenshot(screenshot::Event::Tick),
                Msg::Preview(preview::Event::Tick),
                Msg::Bubbles(bubbles::Event::Tick),
                Msg::PreviewAudio(preview_audio::Event::Tick),
                Msg::Inputs(inputs::Event::Tick),
                Msg::Sounds(sounds::Event::Tick),
                Msg::DeviceSource(device_source::Event::Tick),
                Msg::ScreenSource(screen_source::Event::Tick),
                Msg::SourceTabs(source_tabs::Event::Tick),
                Msg::Recording(recording::Event::Tick),
                Msg::Live(live::Event::Tick),
                Msg::Access(access::Event::Tick),
                Msg::Power(power::Event::Tick)
            ]
        ));
        assert_eq!(all.earliest(), Some(now - Duration::from_secs(1)));

        // Only the features whose wake came; a feature with no wake never ticks.
        let some = Wakes {
            window: None,
            screenshot: Some(now + Duration::from_secs(1)),
            preview: Some(now),
            bubbles: Some(now - Duration::from_millis(1)),
            preview_audio: Some(now + Duration::from_millis(1)),
            inputs: None,
            sounds: None,
            device_source: None,
            screen_source: None,
            source_tabs: None,
            recording: None,
            live: None,
            access: None,
            power: None,
        };
        assert!(matches!(
            ticks(some, now).as_slice(),
            [Msg::Preview(preview::Event::Tick), Msg::Bubbles(bubbles::Event::Tick)]
        ));
        assert!(ticks(Wakes::default(), now).is_empty());
        assert_eq!(Wakes::default().earliest(), None);
    }

    #[test]
    fn the_live_s_server_and_router_reach_access_and_a_viewer_limit_the_live() {
        assert!(matches!(
            route(Note::LiveBound(true)).as_slice(),
            [Msg::Access(access::Event::LiveBound(true))]
        ));
        assert!(matches!(
            route(Note::LiveRouterStarted(false)).as_slice(),
            [Msg::Access(access::Event::RouterStarted(false))]
        ));
        let state = live::router::State {
            router: None,
            pinhole: None,
            ipv6_unconfirmed: false,
        };
        assert!(matches!(
            route(Note::LiveRouterFound(state)).as_slice(),
            [Msg::Access(access::Event::RouterFound(_))]
        ));
        let pc = live::router::Addresses {
            ipv4: None,
            ipv6: None,
            gateway: None,
        };
        assert!(matches!(
            route(Note::PcAddresses(pc)).as_slice(),
            [Msg::Live(live::Event::PcAddresses(_))]
        ));
        assert!(matches!(
            route(Note::LiveServerClosed).as_slice(),
            [Msg::Access(access::Event::ServerClosed)]
        ));
        assert!(matches!(
            route(Note::ViewerLimitPicked(5)).as_slice(),
            [Msg::Live(live::Event::ViewerLimit(5))]
        ));
    }

    #[test]
    fn the_live_s_start_and_end_reach_the_notices_and_its_encoder_the_record_panel() {
        assert!(matches!(
            route(Note::LiveStarting).as_slice(),
            [Msg::Notices(notices::Event::LiveStarted)]
        ));
        assert!(matches!(
            route(Note::LiveEnded(live::logic::Reason::Sleep)).as_slice(),
            [Msg::Notices(notices::Event::LiveEnded(live::logic::Reason::Sleep))]
        ));
        // The Record panel's Codec shows the format's next encoder.
        assert!(matches!(
            route(Note::LiveEncoderFailed("nvh264enc".into())).as_slice(),
            [Msg::Recording(recording::Event::EncoderFailed(element))] if element == "nvh264enc"
        ));
    }

    #[test]
    fn the_preview_s_output_reaches_the_event_sounds() {
        use crate::features::preview_audio::logic::OutputState;
        assert!(matches!(
            route(Note::PreviewOutput(OutputState::Open)).as_slice(),
            [Msg::Sounds(sounds::Event::PreviewOutput(OutputState::Open))]
        ));
    }

    /// The real router and routing table with the preview's real logic; its executor is a fake
    /// hub, which answers an open at once, and every other feature only records what reached it.
    struct PreviewRun {
        preview: preview::Preview,
        /// The preview's commands, in the order its executor ran them.
        ran: Vec<preview::logic::Command>,
        /// Every message for another feature, in the order it came.
        others: Vec<Msg>,
        /// What the fake hub answers to an open: the session was running, with what it reported.
        joined: Option<crate::services::sources::Seen>,
    }

    impl PreviewRun {
        fn new(joined: Option<crate::services::sources::Seen>) -> Self {
            Self {
                preview: preview::Preview::new(false, Instant::now()),
                ran: Vec::new(),
                others: Vec::new(),
                joined,
            }
        }

        /// Queues `events` for the preview and drains.
        fn drain(&mut self, router: &mut Router<Msg>, store: &Store, events: Vec<preview::Event>) {
            for event in events {
                router.queue(Msg::Preview(event));
            }
            router.drain(self, store);
        }
    }

    impl Features for PreviewRun {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, now: Instant) -> Option<Vec<Msg>> {
            match msg {
                Msg::Tick => Some(ticks(
                    Wakes {
                        preview: self.preview.next_wake(),
                        ..Wakes::default()
                    },
                    now,
                )),
                Msg::Quit => Some(Vec::new()),
                _ => None,
            }
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            let Msg::Preview(event) = msg else {
                self.others.push(msg);
                return;
            };
            let input = preview::Input {
                event,
                camera: capture::Access::Allowed,
                refused: Vec::new(),
                suspended: Duration::ZERO,
            };
            // As `features::Bound` drives it: its answers are events, its input carries the access.
            let outs = self.preview.handle(input, ctx);
            let (ran, joined) = (&mut self.ran, self.joined);
            turn.perform(
                outs,
                |command| {
                    let answers = match &command {
                        preview::logic::Command::Open { session, .. } => vec![preview::Event::Acquired {
                            session: *session,
                            number: 4,
                            joined,
                        }],
                        _ => Vec::new(),
                    };
                    ran.push(command);
                    answers
                },
                Msg::Preview,
            );
        }

        fn publish(&self, facts: &mut Facts) {
            self.preview.publish(facts);
        }

        fn next_wake(&self) -> Option<Instant> {
            self.preview.next_wake()
        }

        fn quit_ready(&self) -> bool {
            true
        }
    }

    fn card() -> capture::Device {
        let mode = capture::Mode {
            width: 1920,
            height: 1080,
            fps: (60, 1),
            format: capture::mode::Format::Nv12,
            manual_only: false,
        };
        capture::Device::described("card", "ezcap Live GAMER ULTRA", vec![mode])
    }

    fn store() -> Store {
        Store::new(Default::default(), None, &[])
    }

    #[test]
    fn a_new_device_reaches_the_hub_before_the_preview_opens_it() {
        // Research R8 case 2: the router runs a turn's commands in order, at once, so a session
        // the recording keeps opens again before the preview's open takes it.
        let store = store();
        let mut router = Router::new(route);
        let mut run = PreviewRun::new(None);
        run.drain(
            &mut router,
            &store,
            vec![
                preview::Event::Started,
                preview::Event::Monitor(capture::MonitorEvent::Listed(Vec::new())),
            ],
        );
        run.ran.clear();
        run.drain(
            &mut router,
            &store,
            vec![preview::Event::Monitor(capture::MonitorEvent::Added(card()))],
        );
        let added = run
            .ran
            .iter()
            .position(|command| *command == preview::logic::Command::Added(card()));
        let open = run
            .ran
            .iter()
            .position(|command| matches!(command, preview::logic::Command::Open { device, .. } if device.id == "card"));
        assert!(
            matches!((added, open), (Some(added), Some(open)) if added < open),
            "{:?}",
            run.ran
        );
        // The open's answer came back through the queue in the same drain.
        assert!(
            run.others
                .iter()
                .any(|msg| matches!(msg, Msg::PreviewAudio(preview_audio::Event::VideoOpened { .. })))
        );
    }

    #[test]
    fn the_preview_joining_a_session_opens_its_sound_then_replays_what_it_reported() {
        // Research R8 case 3: once nested (`joined` → `session_event` → `preview_event`), now
        // queued notes in the same drain, in the old order: the video area's feed, the sound, then
        // the session's earlier events, handed back to the device source.
        let seen = crate::services::sources::Seen {
            playing: Some((capture::PixelFormat::Nv12, capture::Matrix::Bt709)),
            range: Some(capture::Range::Full),
            first_frame: true,
        };
        let store = store();
        let mut router = Router::new(route);
        let mut run = PreviewRun::new(Some(seen));
        run.drain(
            &mut router,
            &store,
            vec![
                preview::Event::Started,
                preview::Event::Monitor(capture::MonitorEvent::Listed(vec![card()])),
            ],
        );
        let session = run.others.iter().filter(|msg| {
            matches!(
                msg,
                Msg::View(view::Event::PreviewOpened(_))
                    | Msg::PreviewAudio(preview_audio::Event::VideoOpened { .. })
                    | Msg::Session { .. }
            )
        });
        assert!(matches!(
            session.collect::<Vec<_>>().as_slice(),
            [
                Msg::View(view::Event::PreviewOpened(crate::render::Feed { session: 4, .. })),
                Msg::PreviewAudio(preview_audio::Event::VideoOpened { session: 1, .. }),
                Msg::Session {
                    number: 4,
                    event: capture::SessionEvent::Playing { .. }
                },
                Msg::Session {
                    number: 4,
                    event: capture::SessionEvent::Range(capture::Range::Full)
                },
                Msg::Session {
                    number: 4,
                    event: capture::SessionEvent::FirstFrame
                }
            ]
        ));
        // The same end state: the preview holds the joined session as its own.
        assert_eq!(router.facts().preview.previews_device(), Some("card"));
    }

    /// The real router with the preview audio's real logic; its executor records, for each open,
    /// the input choice the store held as it ran, and the menus last shown.
    struct AudioRun<'s> {
        audio: preview_audio::PreviewAudio,
        store: &'s Store,
        /// The card's input choice in the store at each open.
        opened_with: Vec<Option<String>>,
        shown: Option<preview_audio::logic::Menus>,
    }

    impl Features for AudioRun<'_> {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, _now: Instant) -> Option<Vec<Msg>> {
            matches!(msg, Msg::Tick | Msg::Quit).then(Vec::new)
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            let Msg::PreviewAudio(event) = msg else {
                return;
            };
            let input = preview_audio::Input {
                event,
                microphone: platform::Access::Allowed,
                link: Some("link".into()),
                chosen: None,
            };
            let outs = self.audio.handle(input, ctx);
            let (store, opened_with, shown) = (self.store, &mut self.opened_with, &mut self.shown);
            turn.perform(
                outs,
                |command| {
                    match command {
                        preview_audio::logic::Command::Open { .. } => {
                            opened_with.push(store.get().device("card").map(|d| d.audio.clone()));
                        }
                        preview_audio::logic::Command::Show(menus) => *shown = Some(menus),
                        _ => {}
                    }
                    Vec::new()
                },
                Msg::PreviewAudio,
            );
        }

        fn publish(&self, facts: &mut Facts) {
            self.audio.publish(facts);
        }

        fn next_wake(&self) -> Option<Instant> {
            self.audio.next_wake()
        }

        fn quit_ready(&self) -> bool {
            true
        }
    }

    #[test]
    fn an_audio_pick_is_saved_before_the_open_it_leads_to() {
        // Research R8 case 5: `audio_picked` wrote the settings, then handed the pick to the
        // sound; now a `Save` the router applies before the logic's next `Do`.
        use platform::audio::{AudioEvent, Endpoint, Flow};
        let input = |id: &str, link: Option<&str>| Endpoint {
            id: id.into(),
            name: id.into(),
            base_name: id.into(),
            flow: Flow::Input,
            link: link.map(Into::into),
            format: None,
        };
        let store = store();
        let mut router = Router::new(route);
        let mut run = AudioRun {
            audio: preview_audio::PreviewAudio::new(true, false, crate::core::Os::Windows, Instant::now()),
            store: &store,
            opened_with: Vec::new(),
            shown: None,
        };
        let listed = AudioEvent::Listed {
            inputs: vec![input("mic", None), input("card-in", Some("link"))],
            outputs: Vec::new(),
            default_output: None,
        };
        for event in [
            preview_audio::Event::Monitor(listed),
            preview_audio::Event::VideoOpened {
                session: 1,
                device: card(),
            },
        ] {
            router.queue(Msg::PreviewAudio(event));
        }
        router.drain(&mut run, &store);
        assert_eq!(run.opened_with, [None], "Auto opens the paired input");
        let mic = preview_audio::logic::Pick::Input(::audio::choice::AudioChoice::Input("mic".into()));
        let row = run
            .shown
            .as_ref()
            .and_then(|menus| menus.menu.iter().position(|item| item.pick.as_ref() == Some(&mic)))
            .expect("the mic's row");
        router.queue(Msg::PreviewAudio(preview_audio::Event::Picked(row as i32)));
        router.drain(&mut run, &store);
        assert_eq!(run.opened_with, [None, Some("mic".to_string())]);
        assert_eq!(router.facts().preview_audio.preview_input(), Some("mic"));
    }

    /// What reached the features around a source's logic: another feature's message; a held
    /// screen's change with the hold's stage in the facts `App` reads as it acts on it; or a
    /// device source command its executor ran.
    #[derive(Debug)]
    enum Step {
        Other(Msg),
        Screen(Msg, Option<screen_source::logic::Stage>),
        Retried(String),
        Released(String),
    }

    /// The real router with the device source's real logic; its executor records a retry and a
    /// release, and every other feature only records what reached it.
    #[derive(Default)]
    struct DeviceRun {
        source: device_source::DeviceSource,
        log: Vec<Step>,
    }

    impl Features for DeviceRun {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, _now: Instant) -> Option<Vec<Msg>> {
            matches!(msg, Msg::Tick | Msg::Quit).then(Vec::new)
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            let Msg::DeviceSource(event) = msg else {
                self.log.push(Step::Other(msg));
                return;
            };
            let log = &mut self.log;
            turn.step(
                &mut self.source,
                event,
                ctx,
                |command| {
                    match command {
                        // The hub has the device playing in 1080p60.
                        device_source::logic::Command::Hold { consumer, device, .. } => {
                            return vec![device_source::Event::Held {
                                consumer,
                                id: device.id,
                                lost: false,
                                playing: Some(playing_1080p60()),
                            }];
                        }
                        device_source::logic::Command::RetrySignal(device) => log.push(Step::Retried(device)),
                        device_source::logic::Command::Release { id, .. } => log.push(Step::Released(id)),
                        _ => {}
                    }
                    Vec::new()
                },
                Msg::DeviceSource,
            );
        }

        fn publish(&self, facts: &mut Facts) {
            self.source.publish(facts);
        }

        fn next_wake(&self) -> Option<Instant> {
            self.source.next_wake()
        }

        fn quit_ready(&self) -> bool {
            true
        }
    }

    /// What the hub has of a 1080p60 session that plays.
    fn playing_1080p60() -> Box<device_source::logic::Playing> {
        Box::new(device_source::logic::Playing {
            mode: capture::Mode {
                width: 1920,
                height: 1080,
                fps: (60, 1),
                format: capture::mode::Format::Nv12,
                manual_only: false,
            },
            format: capture::PixelFormat::Nv12,
            matrix: capture::Matrix::Bt709,
            range: capture::Range::Limited,
        })
    }

    #[test]
    fn a_device_session_event_reaches_the_recording_then_the_live_then_the_preview_then_the_retry() {
        // Research R8 case 1: once nested in `session_event`, now the device source's notes in the
        // same drain, in the old order; the retry of a lost signal comes last.
        use crate::features::device_source::logic::Change;
        let card = "v4l2:card";
        let store = store();
        let mut router = Router::new(route);
        let mut run = DeviceRun::default();
        for consumer in [Consumer::Recording, Consumer::Live] {
            router.queue(Msg::DeviceSource(device_source::Event::Held {
                consumer,
                id: card.into(),
                lost: false,
                playing: None,
            }));
        }
        router.drain(&mut run, &store);
        run.log.clear();
        let session = |event: capture::SessionEvent| {
            Msg::DeviceSource(device_source::Event::Session {
                device: Some(card.into()),
                event,
                playing: Some(playing_1080p60()),
                recording: true,
                preview: Some(device_source::logic::Previewed {
                    session: 7,
                    after_signal: false,
                }),
            })
        };

        // Both waited for the card: Start, then Go live, goes on before the preview hears it plays;
        // then both hear that their wait ended ("Starting…").
        let playing = capture::SessionEvent::Playing {
            format: capture::PixelFormat::Nv12,
            matrix: capture::Matrix::Bt709,
        };
        router.queue(session(playing.clone()));
        router.drain(&mut run, &store);
        assert!(
            matches!(
                run.log.as_slice(),
                [
                    Step::Other(Msg::Recording(recording::Event::HeldDevice(Change::Plays(_)))),
                    Step::Other(Msg::Live(live::Event::HeldDevice(Change::Plays(_)))),
                    Step::Other(Msg::Preview(preview::Event::Session { session: 7, event })),
                    Step::Other(Msg::Recording(recording::Event::SourceWaiting)),
                    Step::Other(Msg::Live(live::Event::SourceWaiting))
                ] if *event == playing
            ),
            "{:?}",
            run.log
        );
        // The same end state: neither waits any more.
        let holds = &router.facts().device_source;
        for consumer in [Consumer::Recording, Consumer::Live] {
            assert!(holds.get(consumer).is_some_and(|hold| hold.waiting.is_none()));
        }

        // No signal: both hold the last frame, the preview shows it, then the session opens again.
        run.log.clear();
        let lost = capture::SessionEvent::Error(capture::Failure::now(capture::DeviceError::NoSignal, true));
        router.queue(session(lost.clone()));
        router.drain(&mut run, &store);
        assert!(
            matches!(
                run.log.as_slice(),
                [
                    Step::Other(Msg::Recording(recording::Event::HeldDevice(Change::Missing(_)))),
                    Step::Other(Msg::Live(live::Event::HeldDevice(Change::Missing(_)))),
                    Step::Other(Msg::Preview(preview::Event::Session { session: 7, event })),
                    Step::Retried(device)
                ] if *event == lost && device == card
            ),
            "{:?}",
            run.log
        );
    }

    /// What a try asked of the hub, in order.
    #[derive(Debug, PartialEq)]
    enum Asked {
        PreviewOpens(String),
        Reopen(String),
    }

    /// The real router with the preview's and the device source's real logic; their executors only
    /// record what they would ask the hub to open.
    struct TryRun {
        preview: preview::Preview,
        source: device_source::DeviceSource,
        asked: Vec<Asked>,
    }

    impl Features for TryRun {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, _now: Instant) -> Option<Vec<Msg>> {
            matches!(msg, Msg::Tick | Msg::Quit).then(Vec::new)
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            let asked = &mut self.asked;
            match msg {
                Msg::Preview(event) => {
                    let input = preview::Input {
                        event,
                        camera: capture::Access::Allowed,
                        refused: Vec::new(),
                        suspended: Duration::ZERO,
                    };
                    let outs = self.preview.handle(input, ctx);
                    turn.perform(
                        outs,
                        |command| {
                            if let preview::logic::Command::Open { device, .. } = command {
                                asked.push(Asked::PreviewOpens(device.id));
                            }
                            Vec::new()
                        },
                        Msg::Preview,
                    );
                }
                Msg::DeviceSource(event) => turn.step(
                    &mut self.source,
                    event,
                    ctx,
                    |command| {
                        if let device_source::logic::Command::Reopen(device) = command {
                            asked.push(Asked::Reopen(device));
                        }
                        Vec::new()
                    },
                    Msg::DeviceSource,
                ),
                _ => {}
            }
        }

        fn publish(&self, facts: &mut Facts) {
            self.preview.publish(facts);
            self.source.publish(facts);
        }

        fn next_wake(&self) -> Option<Instant> {
            self.source.next_wake()
        }

        fn quit_ready(&self) -> bool {
            true
        }
    }

    #[test]
    fn a_try_reaches_the_preview_then_the_hub_through_the_device_source() {
        // Reliability contracts/reconnection.md "Order of one try", from the timer and from
        // **Try again**.
        let card = || "card".to_string();
        for (ago, again) in [(2, false), (0, true)] {
            for hidden in [false, true] {
                let store = store();
                let mut router = Router::new(route);
                let mut run = TryRun {
                    preview: preview::Preview::new(false, Instant::now()),
                    source: device_source::DeviceSource::default(),
                    asked: Vec::new(),
                };
                for msg in [
                    Msg::Preview(preview::Event::Started),
                    Msg::Preview(preview::Event::Monitor(capture::MonitorEvent::Listed(vec![
                        self::card(),
                    ]))),
                    Msg::DeviceSource(device_source::Event::Held {
                        consumer: Consumer::Recording,
                        id: card(),
                        lost: false,
                        playing: Some(playing_1080p60()),
                    }),
                    Msg::Preview(preview::Event::Session {
                        session: 1,
                        event: capture::SessionEvent::FirstFrame,
                    }),
                    Msg::DeviceSource(device_source::Event::Session {
                        device: Some(card()),
                        event: capture::SessionEvent::Error(capture::Failure {
                            error: capture::DeviceError::Failed("read".into()),
                            at: Instant::now() - std::time::Duration::from_secs(ago),
                            played: true,
                        }),
                        playing: None,
                        recording: true,
                        preview: Some(device_source::logic::Previewed {
                            session: 1,
                            after_signal: false,
                        }),
                    }),
                ] {
                    router.queue(msg);
                }
                if hidden {
                    router.queue(Msg::Preview(preview::Event::Toggled));
                }
                router.drain(&mut run, &store);
                run.asked.clear();

                // A hidden preview has no **Try again** to press.
                router.queue(match (again, hidden) {
                    (false, _) => Msg::DeviceSource(device_source::Event::Tick),
                    (true, false) => Msg::Preview(preview::Event::TryAgain),
                    (true, true) => Msg::DeviceSource(device_source::Event::TryAgain(card())),
                });
                router.drain(&mut run, &store);
                // A hidden preview opens nothing; the recording's device is still tried.
                let mut expected = vec![Asked::PreviewOpens(card()), Asked::Reopen(card())];
                if hidden {
                    expected.remove(0);
                }
                assert_eq!(run.asked, expected, "again: {again}, hidden: {hidden}");
            }
        }
    }

    /// A time the simulated device fails while it stays listed.
    #[derive(Debug, Clone, Copy)]
    struct Outage {
        from: Instant,
        to: Instant,
        /// How long after a failure its session reports it (on Windows up to 1 s, the wait for the
        /// device's removal).
        report: Duration,
        /// The session that played reports No signal (source fixes FR-001).
        signal: bool,
    }

    /// How long the simulated device takes from its opening to its first frame.
    const OPENS_IN: Duration = Duration::from_millis(800);

    /// The simulated device, its open session and the clock.
    #[derive(Debug)]
    struct Sim {
        now: Instant,
        outages: Vec<Outage>,
        /// The open sessions: one at most.
        sessions: Vec<SimSession>,
        /// What the sessions will report, and when.
        reports: Vec<(Instant, u64, capture::SessionEvent)>,
        /// How many times the device was opened.
        opened: u32,
    }

    #[derive(Debug)]
    struct SimSession {
        number: u64,
        presenting: bool,
        taps: Vec<Consumer>,
        /// Frames come, unless the device fails.
        plays: bool,
    }

    impl Sim {
        fn outage(&self) -> Option<Outage> {
            let now = self.now;
            self.outages.iter().find(|o| o.from <= now && now < o.to).copied()
        }

        fn session(&mut self, number: u64) -> &mut SimSession {
            self.sessions.iter_mut().find(|s| s.number == number).expect("open")
        }

        /// The device's frames reach `who` now; `None`: the preview.
        fn feeds(&self, who: Option<Consumer>) -> bool {
            self.outage().is_none()
                && self.sessions.iter().any(|session| {
                    session.plays && who.map_or(session.presenting, |consumer| session.taps.contains(&consumer))
                })
        }

        /// The next report due by now, which changes its session.
        fn report(&mut self) -> Option<Msg> {
            let at = self.reports.iter().position(|(at, ..)| *at <= self.now)?;
            let (_, number, event) = self.reports.remove(at);
            match event {
                capture::SessionEvent::FirstFrame => self.session(number).plays = true,
                capture::SessionEvent::Error(_) => self.session(number).plays = false,
                _ => {}
            }
            Some(Msg::Session { number, event })
        }
    }

    /// The hub's backend over the simulated device.
    #[derive(Clone)]
    struct SimBackend(Rc<RefCell<Sim>>);

    impl crate::services::sources::Backend for SimBackend {
        type Session = u64;
        type Tap = ();
        type OnBuffer = Consumer;

        fn open(&mut self, _: &capture::Device, _: &capture::Mode, _: capture::ColorChoice, number: u64) -> u64 {
            let mut sim = self.0.borrow_mut();
            assert!(sim.sessions.is_empty(), "the device is opened twice at once");
            sim.opened += 1;
            sim.sessions.push(SimSession {
                number,
                presenting: true,
                taps: Vec::new(),
                plays: false,
            });
            let now = sim.now;
            let failure = |at, played, signal: bool| {
                let failed = capture::DeviceError::Failed("simulated".into());
                capture::SessionEvent::Error(capture::Failure {
                    error: if signal { capture::DeviceError::NoSignal } else { failed },
                    at,
                    played,
                })
            };
            if let Some(outage) = sim.outage() {
                sim.reports
                    .push((now + outage.report, number, failure(now, false, false)));
                return number;
            }
            let plays = now + OPENS_IN;
            let playing = capture::SessionEvent::Playing {
                format: capture::PixelFormat::Nv12,
                matrix: capture::Matrix::Bt709,
            };
            sim.reports.extend([
                (plays, number, playing),
                (plays, number, capture::SessionEvent::Range(capture::Range::Limited)),
                (plays, number, capture::SessionEvent::FirstFrame),
            ]);
            if let Some(next) = sim.outages.iter().find(|outage| outage.from > now).copied() {
                sim.reports
                    .push((next.from + next.report, number, failure(next.from, true, next.signal)));
            }
            number
        }

        fn close(&mut self, number: u64) {
            let mut sim = self.0.borrow_mut();
            sim.sessions.retain(|session| session.number != number);
            sim.reports.retain(|(_, session, _)| *session != number);
        }

        fn set_presenting(&mut self, number: &u64, presenting: bool) {
            self.0.borrow_mut().session(*number).presenting = presenting;
        }

        fn set_color(&mut self, _: &u64, _: capture::ColorChoice) {}

        fn tap(&mut self, number: &u64, _: u32, consumer: Consumer) {
            self.0.borrow_mut().session(*number).taps.push(consumer);
        }

        fn dropped(&self, (): &()) -> u64 {
            0
        }
    }

    /// The real router, routing table and source hub with the real logic of the preview, the device
    /// source, a recording and a live, over a simulated device and clock. Nothing is clicked: only
    /// the features' wakes and the device's reports move it.
    struct ReturnRun {
        sim: Rc<RefCell<Sim>>,
        hub: crate::services::sources::Hub<SimBackend>,
        source: device_source::DeviceSource,
        preview: preview::Preview,
        recording: Option<recording::Recording>,
        live: Option<live::Live>,
    }

    impl ReturnRun {
        fn wakes(&self) -> Wakes {
            Wakes {
                preview: self.preview.next_wake(),
                device_source: self.source.next_wake(),
                recording: self.recording.as_ref().and_then(|recording| recording.next_wake()),
                live: self.live.as_ref().and_then(|live| live.next_wake()),
                ..Wakes::default()
            }
        }
    }

    /// The preview's commands on the hub, as its executor runs them.
    fn preview_command(
        command: preview::logic::Command,
        hub: &mut crate::services::sources::Hub<SimBackend>,
    ) -> Vec<preview::Event> {
        use crate::services::sources::{Acquired, Consumer};
        match command {
            preview::logic::Command::Open {
                device,
                mode,
                color,
                session,
            } => {
                hub.release(&device.id, Consumer::Preview);
                let acquired = hub.acquire(&device, &mode, color, Consumer::Preview);
                vec![preview::Event::Acquired {
                    session,
                    number: acquired.number(),
                    joined: match acquired {
                        Acquired::Joined { seen, .. } => Some(seen),
                        Acquired::Opened { .. } => None,
                    },
                }]
            }
            preview::logic::Command::Close => {
                hub.release("card", Consumer::Preview);
                Vec::new()
            }
            // It stays listed.
            preview::logic::Command::Relist { timer } => vec![preview::Event::Relisted {
                devices: vec![card()],
                timer,
            }],
            _ => Vec::new(),
        }
    }

    /// The device source's commands on the hub, as its executor runs them.
    fn source_command(
        command: device_source::logic::Command,
        hub: &mut crate::services::sources::Hub<SimBackend>,
    ) -> Vec<device_source::Event> {
        use device_source::logic::Command;
        match command {
            Command::Hold {
                consumer,
                device,
                mode,
                color,
            } => vec![device_source::io::hold(hub, &device, &mode, color, consumer)],
            Command::Reopen(device) => device_source::io::reopen(hub, device).into_iter().collect(),
            Command::RetrySignal(device) => {
                hub.retry_signal(&device);
                Vec::new()
            }
            Command::Tap { consumer, id } => {
                assert!(device_source::io::tap(hub, &id, consumer, consumer));
                Vec::new()
            }
            command => panic!("not expected: {command:?}"),
        }
    }

    impl Features for ReturnRun {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, now: Instant) -> Option<Vec<Msg>> {
            matches!(msg, Msg::Tick).then(|| ticks(self.wakes(), now))
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            let hub = &mut self.hub;
            match msg {
                Msg::Preview(event) => {
                    let input = preview::Input {
                        event,
                        camera: capture::Access::Allowed,
                        refused: Vec::new(),
                        suspended: Duration::ZERO,
                    };
                    let outs = self.preview.handle(input, ctx);
                    turn.perform(outs, |command| preview_command(command, hub), Msg::Preview);
                }
                Msg::Session { number, event } => {
                    let event = device_source::io::session(number, event, hub, ctx.facts);
                    let run = |command| source_command(command, hub);
                    turn.step(&mut self.source, event, ctx, run, Msg::DeviceSource);
                }
                Msg::DeviceSource(event) => {
                    let run = |command| source_command(command, hub);
                    turn.step(&mut self.source, event, ctx, run, Msg::DeviceSource);
                }
                Msg::Recording(event) => {
                    if let Some(recording) = &mut self.recording {
                        let input = recording::logic::Input {
                            event,
                            found: None,
                            tapdrop: None,
                        };
                        turn.perform(recording.handle(input, ctx), |_| Vec::new(), Msg::Recording);
                    }
                }
                Msg::Live(event) => {
                    if let Some(live) = &mut self.live {
                        let input = live::logic::Input {
                            event,
                            suspended: Duration::ZERO,
                            found: None,
                            tapdrop: None,
                        };
                        turn.perform(live.handle(input, ctx), |_| Vec::new(), Msg::Live);
                    }
                }
                _ => {}
            }
        }

        fn publish(&self, facts: &mut Facts) {
            self.preview.publish(facts);
            self.source.publish(facts);
            if let Some(recording) = &self.recording {
                recording.publish(facts);
            }
            if let Some(live) = &self.live {
                live.publish(facts);
            }
        }

        fn next_wake(&self) -> Option<Instant> {
            self.wakes().earliest()
        }

        fn quit_ready(&self) -> bool {
            true
        }
    }

    /// Who uses the simulated device.
    #[derive(Debug, Clone, Copy)]
    struct Users {
        preview: bool,
        recording: bool,
        live: bool,
    }

    /// A [`ReturnRun`] with its router, moved through the simulated time.
    struct Return {
        run: ReturnRun,
        router: Router<Msg>,
        store: Store,
        users: Users,
        /// The preview's states, each with the moment it began.
        states: Vec<(Instant, preview::logic::PreviewState)>,
    }

    impl Return {
        /// `users` have the device playing 5 s after `at`.
        fn new(at: Instant, users: Users, outages: Vec<Outage>) -> Self {
            let sim = Rc::new(RefCell::new(Sim {
                now: at,
                outages,
                sessions: Vec::new(),
                reports: Vec::new(),
                opened: 0,
            }));
            let mut this = Self {
                run: ReturnRun {
                    hub: crate::services::sources::Hub::new(SimBackend(Rc::clone(&sim))),
                    sim,
                    source: device_source::DeviceSource::default(),
                    preview: preview::Preview::new(!users.preview, at),
                    recording: users.recording.then(|| recording::logic::feature_recording(at)),
                    live: users.live.then(|| live::logic::feature_live(at)),
                },
                router: Router::new(route),
                store: store(),
                users,
                states: Vec::new(),
            };
            this.router.queue(Msg::Preview(preview::Event::Started));
            this.router
                .queue(Msg::Preview(preview::Event::Monitor(capture::MonitorEvent::Listed(
                    vec![card()],
                ))));
            for (consumer, uses) in [(Consumer::Recording, users.recording), (Consumer::Live, users.live)] {
                if uses {
                    this.router.queue(Msg::DeviceSource(device_source::Event::Hold {
                        consumer,
                        device: Box::new(card()),
                        mode: playing_1080p60().mode,
                        color: capture::ColorChoice::default(),
                    }));
                    // The pipeline is built once the device is held.
                    this.drain();
                    this.router
                        .queue(Msg::DeviceSource(device_source::Event::Feed(consumer)));
                }
            }
            this.drain();
            this.until(at + Duration::from_secs(5), |_| false);
            assert!(this.all_play(), "{users:?}: {:?}", this.states);
            this
        }

        fn now(&self) -> Instant {
            self.run.sim.borrow().now
        }

        fn drain(&mut self) {
            let now = self.now();
            self.router.drain_at(&mut self.run, &self.store, now);
            let state = self.router.facts().preview.state();
            if self.states.last().is_none_or(|(_, last)| *last != state) {
                self.states.push((now, state));
            }
        }

        /// Moves the time to each wake and report, up to `end` or until `done`; whether it was.
        fn until(&mut self, end: Instant, done: impl Fn(&Self) -> bool) -> bool {
            let mut still = 0;
            while !done(self) {
                let wake = self.run.next_wake();
                let report = self.run.sim.borrow().reports.iter().map(|(at, ..)| *at).min();
                let next = wake.into_iter().chain(report).min().unwrap_or(end).max(self.now());
                if next > end {
                    self.run.sim.borrow_mut().now = end;
                    return false;
                }
                still = if next == self.now() { still + 1 } else { 0 };
                assert!(still < 100, "the time stands still: {:?}", self.run.wakes());
                self.run.sim.borrow_mut().now = next;
                let report = self.run.sim.borrow_mut().report();
                self.router.queue(report.unwrap_or(Msg::Tick));
                self.drain();
            }
            true
        }

        /// The preview shows the device's frames.
        fn preview_plays(&self) -> bool {
            self.router.facts().preview.state() == preview::logic::PreviewState::Playing
                && self.run.sim.borrow().feeds(None)
        }

        /// The device's frames reach `consumer`, which goes on and no longer misses it.
        fn plays(&self, consumer: Consumer) -> bool {
            let goes_on = match consumer {
                Consumer::Recording => self.recorded().is_some_and(|run| run.missing_since.is_none()),
                Consumer::Live => self.run.live.as_ref().is_some_and(|live| live.machine().is_live()),
            };
            let hold = self.router.facts().device_source.get(consumer);
            goes_on && hold.is_some_and(|hold| !hold.missing) && self.run.sim.borrow().feeds(Some(consumer))
        }

        /// Every user of the device has it.
        fn all_play(&self) -> bool {
            (!self.users.preview || self.preview_plays())
                && (!self.users.recording || self.plays(Consumer::Recording))
                && (!self.users.live || self.plays(Consumer::Live))
        }

        /// The recording under way.
        fn recorded(&self) -> Option<&recording::logic::Run> {
            match self.run.recording.as_ref()?.machine().state() {
                recording::logic::State::Recording(run) => Some(run),
                _ => None,
            }
        }

        /// The preview's states since `from`, in ms after it.
        fn states_since(&self, from: Instant) -> Vec<(u128, preview::logic::PreviewState)> {
            self.states
                .iter()
                .filter(|(at, _)| *at > from)
                .map(|(at, state)| ((*at - from).as_millis(), state.clone()))
                .collect()
        }
    }

    /// Reliability SC-001: how soon the device is back once it works again.
    const BACK_WITHIN: Duration = Duration::from_secs(6);

    #[test]
    fn a_device_that_fails_for_3_s_is_back_everywhere_within_6_s_5_times_of_5() {
        // Reliability SC-001. The last two work again just after the try at 3 s: the longest wait.
        let users = |preview, recording, live| Users {
            preview,
            recording,
            live,
        };
        for users in [
            users(true, true, true),
            users(true, false, false),
            users(false, true, false),
            users(false, false, true),
        ] {
            let at = Instant::now();
            let ms = Duration::from_millis;
            let outages: Vec<Outage> = [(3000, 1), (3000, 400), (3000, 900), (3001, 1), (3001, 900)]
                .into_iter()
                .zip(1..)
                .map(|((lasts, report), round)| {
                    let from = at + Duration::from_secs(30) * round;
                    Outage {
                        from,
                        to: from + ms(lasts),
                        report: ms(report),
                        signal: false,
                    }
                })
                .collect();
            let mut run = Return::new(at, users, outages.clone());
            let mut missing = Duration::ZERO;
            for (outage, round) in outages.into_iter().zip(1..) {
                assert!(!run.until(outage.to, |_| false));
                assert!(!run.all_play(), "{users:?}, round {round}: the device did not fail");
                let back = run.until(outage.to + BACK_WITHIN, Return::all_play);
                assert!(back, "{users:?}, round {round}: {:?}", run.states_since(outage.from));
                missing += run.now() - outage.from;
            }
            if let Some(recorded) = run.recorded() {
                assert_eq!(recorded.missing_total, missing, "{users:?}");
            }
        }
    }

    #[test]
    fn a_device_that_fails_after_no_signal_is_back_everywhere_10_times_of_10() {
        // Source fixes SC-001: No signal, then its reopening fails with another error for 10 s.
        for (preview, recording, live) in [
            (true, true, true),
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            let users = Users {
                preview,
                recording,
                live,
            };
            let at = Instant::now();
            let outages: Vec<Outage> = (1..=10)
                .map(|round| {
                    let from = at + Duration::from_secs(30) * round;
                    Outage {
                        from,
                        to: from + Duration::from_secs(10),
                        report: Duration::from_millis(100 * u64::from(round)),
                        signal: true,
                    }
                })
                .collect();
            let mut run = Return::new(at, users, outages.clone());
            for (outage, round) in outages.into_iter().zip(1..) {
                assert!(!run.until(outage.to, |_| false));
                assert!(!run.all_play(), "{users:?}, round {round}: the device did not fail");
                let back = run.until(outage.to + BACK_WITHIN, Return::all_play);
                assert!(back, "{users:?}, round {round}: {:?}", run.states_since(outage.from));
            }
        }
    }

    #[test]
    fn a_lost_device_prepared_again_is_missing_for_the_recording_and_the_live() {
        // Reliability FR-024: the mark is the hub's state, whatever the consumer remembered.
        for consumer in [Consumer::Recording, Consumer::Live] {
            let at = Instant::now();
            let from = at + Duration::from_secs(30);
            let users = Users {
                preview: false,
                recording: consumer == Consumer::Recording,
                live: consumer == Consumer::Live,
            };
            let outage = Outage {
                from,
                to: from + Duration::from_secs(3),
                report: Duration::from_millis(1),
                signal: false,
            };
            let mut run = Return::new(at, users, vec![outage]);
            let missing = |run: &Return| run.router.facts().device_source.get(consumer).map(|held| held.missing);
            let prepare = |run: &mut Return| {
                run.router.queue(Msg::DeviceSource(device_source::Event::Hold {
                    consumer,
                    device: Box::new(card()),
                    mode: playing_1080p60().mode,
                    color: capture::ColorChoice::default(),
                }));
                run.drain();
            };
            prepare(&mut run);
            assert_eq!(missing(&run), Some(false), "{consumer:?}, playing");
            assert!(run.until(from + Duration::from_secs(1), |run| run.run.hub.is_lost(&card().id)));
            prepare(&mut run);
            assert_eq!(missing(&run), Some(true), "{consumer:?}, lost");
        }
    }

    #[test]
    fn a_device_that_fails_for_10_minutes_is_back_in_a_recording_and_the_preview_fails_at_60_s() {
        // Reliability SC-001. The second works again just after a try: the longest wait.
        use preview::logic::PreviewState;
        let failed = |id: &str| PreviewState::Failed(id.into());
        for lasts in [600_000, 603_001] {
            for recording in [true, false] {
                let at = Instant::now();
                let from = at + Duration::from_secs(30);
                let outage = Outage {
                    from,
                    to: from + Duration::from_millis(lasts),
                    report: Duration::from_millis(400),
                    signal: false,
                };
                let users = Users {
                    preview: true,
                    recording,
                    live: false,
                };
                let mut run = Return::new(at, users, vec![outage]);
                assert!(!run.until(from + Duration::from_secs(61), |_| false));
                let opened = run.run.sim.borrow().opened;
                assert!(!run.until(outage.to, |_| false));
                assert_eq!(
                    run.states_since(from),
                    [
                        (400, PreviewState::Reconnecting("card".into())),
                        (60_000, failed("card"))
                    ]
                );
                let back = run.until(outage.to + BACK_WITHIN, Return::all_play);
                assert_eq!(back, recording, "{:?}", run.states_since(from));
                if let Some(recorded) = run.recorded() {
                    assert_eq!(recorded.missing_total, run.now() - from);
                } else {
                    // Alone, the preview opens nothing more until the user asks.
                    assert_eq!(run.router.facts().preview.state(), failed("card"));
                    assert_eq!(run.run.sim.borrow().opened, opened);
                }
            }
        }
    }

    #[test]
    fn a_device_that_plays_is_held_and_plays_in_the_same_drain_after_the_preview_hears_it() {
        // `App::hold_device` held in the hub and told `Held` at once, then went on with the video
        // it read; now the executor holds and answers, and `Plays` brings the video in the same
        // drain, after the preview locks its toolbar.
        use crate::features::device_source::logic::Change;
        let store = store();
        let mut router = Router::new(route);
        let mut run = DeviceRun::default();
        let mode = playing_1080p60().mode;
        router.queue(Msg::DeviceSource(device_source::Event::Hold {
            consumer: Consumer::Recording,
            device: Box::new(capture::Device::described("v4l2:card", "Card", vec![mode.clone()])),
            mode,
            color: capture::ColorChoice::default(),
        }));
        router.drain(&mut run, &store);
        assert!(
            matches!(
                run.log.as_slice(),
                [
                    Step::Other(Msg::Preview(preview::Event::Recorded(Some(device)))),
                    Step::Other(Msg::Recording(recording::Event::HeldDevice(Change::Plays(playing)))),
                ] if device == "v4l2:card" && playing.video().height == 1080
            ),
            "{:?}",
            run.log
        );
    }

    #[test]
    fn the_live_s_end_lets_its_device_go_before_it_hears_it_is_done() {
        // `App::live_releasing` released the device inside the note, then told the live at once;
        // now the routing table does it in the same drain, the hub's release before `Released`,
        // and the preview hears its device free after it, as the queued note it was.
        let card = "v4l2:card";
        let store = store();
        let mut router = Router::new(route);
        let mut run = DeviceRun::default();
        router.queue(Msg::DeviceSource(device_source::Event::Held {
            consumer: Consumer::Live,
            id: card.into(),
            lost: false,
            playing: Some(playing_1080p60()),
        }));
        router.drain(&mut run, &store);
        run.log.clear();
        for msg in route(Note::LiveReleasing(live::logic::Release::All)) {
            router.queue(msg);
        }
        router.drain(&mut run, &store);
        assert!(
            matches!(
                run.log.as_slice(),
                [
                    Step::Other(Msg::Inputs(inputs::Event::Unfeed(Consumer::Live))),
                    Step::Other(Msg::View(view::Event::End(Consumer::Live))),
                    Step::Released(device),
                    Step::Other(Msg::ScreenSource(screen_source::Event::Release(Consumer::Live))),
                    Step::Other(Msg::SourceTabs(source_tabs::Event::Return(Panel::Stream))),
                    Step::Other(Msg::Recording(recording::Event::Show(recording::logic::Part::Quality))),
                    Step::Other(Msg::Live(live::Event::Released)),
                    Step::Other(Msg::Preview(preview::Event::Streamed(None))),
                    Step::Other(Msg::Recording(recording::Event::Show(recording::logic::Part::Quality))),
                ] if device == card
            ),
            "{:?}",
            run.log
        );
        assert_eq!(router.facts().device_source.get(Consumer::Live), None);
    }

    /// The real router with the screen source's real logic; its executor answers an open with a
    /// new number, the hub's report says whether the session gave a frame, and every other
    /// feature only records what reached it.
    #[derive(Default)]
    struct ScreenRun {
        source: screen_source::ScreenSource,
        framed: bool,
        log: Vec<Step>,
    }

    impl ScreenRun {
        /// `consumer` holds the first screen, its session `number` opening.
        fn hold(&mut self, router: &mut Router<Msg>, store: &Store, consumer: Consumer, number: u64) {
            use screen_source::logic::{Hold, Target};
            let target = Target::Screen(crate::services::screens::Source::Monitor {
                path: r"\\.\DISPLAY1".into(),
                handle: 1,
            });
            let mut hold = Hold::new(
                target,
                crate::features::recording::logic::ShownName::Screen,
                (1920, 1080, 60),
                record::pipeline::InputMemory::D3d12,
                (None, None),
            );
            hold.acquired(crate::services::screens::Acquired::Opened { number }, Instant::now());
            self.drain(
                router,
                store,
                screen_source::Event::Held {
                    consumer,
                    hold: Box::new(hold),
                },
            );
        }

        fn drain(&mut self, router: &mut Router<Msg>, store: &Store, event: screen_source::Event) {
            router.queue(Msg::ScreenSource(event));
            router.drain(self, store);
        }
    }

    impl Features for ScreenRun {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, _now: Instant) -> Option<Vec<Msg>> {
            matches!(msg, Msg::Tick | Msg::Quit).then(Vec::new)
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            use screen_source::logic::{Command, Input, Probe, Report};
            let Msg::ScreenSource(event) = msg else {
                let step = match &msg {
                    Msg::Recording(recording::Event::HeldScreen(_)) | Msg::Live(live::Event::HeldScreen(_)) => {
                        let consumer = match &msg {
                            Msg::Recording(_) => Consumer::Recording,
                            _ => Consumer::Live,
                        };
                        let stage = ctx.facts.screen_source.get(consumer).map(|hold| hold.stage);
                        Step::Screen(msg, stage)
                    }
                    _ => Step::Other(msg),
                };
                self.log.push(step);
                return;
            };
            // As `screen_source::Io::intake` reads the hub: each consumer holds its session alone.
            let probe = Probe {
                alone: true,
                framed: self.framed,
                ..Probe::default()
            };
            let report = Report {
                recording: probe,
                live: probe,
                ..Report::default()
            };
            let outs = self.source.handle(Input { event, report }, ctx);
            turn.perform(
                outs,
                |command| match command {
                    Command::Hold { consumer, hold } | Command::Reopen { consumer, hold } => {
                        vec![screen_source::Event::Held { consumer, hold }]
                    }
                    Command::Open { consumer, .. } => vec![screen_source::Event::Opened { consumer, number: 9 }],
                    Command::Feed { .. } | Command::Detach(_) | Command::View { .. } | Command::Release { .. } => {
                        Vec::new()
                    }
                },
                Msg::ScreenSource,
            );
        }

        fn publish(&self, facts: &mut Facts) {
            self.source.publish(facts);
        }

        fn next_wake(&self) -> Option<Instant> {
            self.source.next_wake()
        }

        fn quit_ready(&self) -> bool {
            true
        }
    }

    fn screen_playing(number: u64) -> screen_source::Event {
        screen_source::Event::Screen {
            number,
            event: capture::ScreenEvent::Playing {
                width: 1920,
                height: 1080,
                fps: 60,
            },
        }
    }

    #[test]
    fn a_screen_s_first_frame_starts_the_recording_then_the_live_in_the_same_drain() {
        // Research R8 case 4: `screen_ready` called `start_recording` or `live_source_ready`
        // inside the event; now a note in the same drain, which the recording and the live
        // handle with the hold already ready in the facts they read, the same end state.
        use screen_source::logic::{Change, Stage};
        let store = store();
        let mut router = Router::new(route);
        let mut run = ScreenRun::default();
        for consumer in [Consumer::Recording, Consumer::Live] {
            run.hold(&mut router, &store, consumer, 3);
        }
        // Both wait for the screen ("Starting…").
        assert!(
            matches!(
                run.log.as_slice(),
                [
                    Step::Other(Msg::Recording(recording::Event::SourceWaiting)),
                    Step::Other(Msg::Live(live::Event::SourceWaiting))
                ]
            ),
            "{:?}",
            run.log
        );
        run.log.clear();
        run.drain(&mut router, &store, screen_playing(3));
        assert!(run.log.is_empty(), "{:?}", run.log);
        run.drain(&mut router, &store, screen_source::Event::Frame { number: 3 });
        assert!(
            matches!(
                run.log.as_slice(),
                [
                    Step::Screen(
                        Msg::Recording(recording::Event::HeldScreen(Change::Ready)),
                        Some(Stage::Ready)
                    ),
                    Step::Screen(Msg::Live(live::Event::HeldScreen(Change::Ready)), Some(Stage::Ready)),
                    Step::Other(Msg::Recording(recording::Event::Show(recording::logic::Part::Quality))),
                    Step::Other(Msg::Recording(recording::Event::SourceWaiting)),
                    Step::Other(Msg::Live(live::Event::SourceWaiting))
                ]
            ),
            "{:?}",
            run.log
        );
    }

    #[test]
    fn a_screen_that_plays_with_a_frame_starts_the_live_in_the_same_drain() {
        // Research R8 case 4: a session that already gave a frame is ready as it plays.
        use screen_source::logic::{Change, Stage};
        let store = store();
        let mut router = Router::new(route);
        let mut run = ScreenRun {
            framed: true,
            ..ScreenRun::default()
        };
        run.hold(&mut router, &store, Consumer::Live, 5);
        run.log.clear();
        run.drain(&mut router, &store, screen_playing(5));
        assert!(
            matches!(
                run.log.as_slice(),
                [
                    Step::Screen(Msg::Live(live::Event::HeldScreen(Change::Ready)), Some(Stage::Ready)),
                    Step::Other(Msg::Recording(recording::Event::Show(recording::logic::Part::Quality))),
                    Step::Other(Msg::Live(live::Event::SourceWaiting))
                ]
            ),
            "{:?}",
            run.log
        );
        let live = router.facts().screen_source.live.clone().expect("the live's hold");
        assert_eq!((live.width, live.height, live.fps, live.number), (1920, 1080, 60, 5));
    }
    /// The real router with the recording's and the live's real logic, spread as the app spreads a
    /// quit; their commands do nothing, and every message that reached them is recorded.
    #[derive(Default)]
    struct QuitRun {
        recording: recording::Recording,
        live: live::Live,
        log: Vec<Msg>,
    }

    impl Features for QuitRun {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, _now: Instant) -> Option<Vec<Msg>> {
            match msg {
                Msg::Quit => Some(quits()),
                Msg::Tick => Some(Vec::new()),
                _ => None,
            }
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            match msg {
                Msg::Recording(event) => {
                    self.log.push(Msg::Recording(event.clone()));
                    let input = recording::logic::Input {
                        event,
                        found: None,
                        tapdrop: None,
                    };
                    let outs = self.recording.handle(input, ctx);
                    turn.perform(outs, |_| Vec::<recording::Event>::new(), Msg::Recording);
                }
                Msg::Live(event) => {
                    self.log.push(Msg::Live(event.clone()));
                    let input = live::logic::Input {
                        event,
                        suspended: Duration::ZERO,
                        found: None,
                        tapdrop: None,
                    };
                    let outs = self.live.handle(input, ctx);
                    turn.perform(outs, |_| Vec::<live::Event>::new(), Msg::Live);
                }
                other => self.log.push(other),
            }
        }

        fn publish(&self, facts: &mut Facts) {
            self.recording.publish(facts);
            self.live.publish(facts);
        }

        fn next_wake(&self) -> Option<Instant> {
            [self.recording.next_wake(), self.live.next_wake()]
                .into_iter()
                .flatten()
                .min()
        }

        fn quit_ready(&self) -> bool {
            self.recording.quit_ready() && self.live.quit_ready()
        }
    }

    #[test]
    fn a_quit_reaches_the_recording_then_the_live_and_exits_once_both_are_ready() {
        // Research R8 case 6: `App::quit` asked the recording, then the live; the app exited once
        // both allowed it. Now one router step: the spread, then each quit in that order.
        let store = store();
        let mut router = Router::new(route);
        let mut run = QuitRun::default();
        assert!(!run.quit_ready());
        router.queue(Msg::Quit);
        // The spread, then the recording's quit alone: the live has not quit yet.
        for _ in 0..2 {
            let msg = router.pop().expect("queued");
            router.handle(msg, &mut run, &store);
        }
        assert!(run.recording.quit_ready());
        assert!(!run.quit_ready());
        router.drain(&mut run, &store);
        assert!(
            matches!(
                run.log.as_slice(),
                [Msg::Recording(recording::Event::Quit), Msg::Live(live::Event::Quit), ..]
            ),
            "{:?}",
            run.log
        );
        assert!(run.quit_ready());
    }
}
