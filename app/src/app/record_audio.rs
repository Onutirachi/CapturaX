//! The Record panel's Audio category (recording T029, T053, T053b, T054, FR-016–FR-022): System's
//! switch and volume, the sources the user added with their tracks, volumes and remove buttons,
//! their order, and the **Add device**, **Add app** and **Choose apps** sheets. Every change is
//! saved; while recording only the volumes change, and a recorded source's volume reaches the file
//! at once (`Recorder::set_volume`). The rows come from app/src/record_panel.rs.
//!
//! The app watcher runs while the panel is open: it lists the apps for **Add app** and remembers
//! the ones seen playing (FR-020's Closed apps).

use std::collections::HashMap;
use std::path::PathBuf;

use platform::apps::{App as RunningApp, AppWatcher};
use platform::capture::Rgba;
use settings::AudioSourceKind;
use slint::{ComponentHandle, Global};

use super::{App, UserEvent};
use crate::panel_common::Panel;
use crate::record_panel::{self, AppChoice, InputChoice, KnownApp, KnownState};
use crate::ui::{AudioSheetRow, Record, RecordAudioSource, RecordSheet};

/// An app's icon in its source row and in the sheets, in logical pixels (audio-sheets.slint
/// `SourceIcon`, record-panel.slint `AudioRow.icon`).
const ICON: f32 = 24.0;

/// What the Audio category asks (indexes into the rows last shown).
#[derive(Debug, Clone)]
pub enum AudioUi {
    System(bool),
    SystemVolume(u8),
    Volume(usize, u8),
    Remove(usize),
    /// A source dragged by its grip, or moved with Alt+Up/Alt+Down: from, to.
    Move(usize, usize),
    /// A row of the Add device sheet: added, or taken out when in the list.
    AddInput(usize),
    /// A row of the Add app sheet, as `AddInput`.
    AddApp(usize),
    /// Add app's field: an executable name or path.
    TypedApp(String),
    /// Choose apps' switch on a row of the apps (FR-020): on = in System.
    InSystem(usize, bool),
    /// Choose apps' field: the app joins switched off.
    ExcludedApp(String),
    /// Browse… in Add app or Choose apps: the dialog opens.
    Browse,
    /// The dialog's answer: the executable picked, None when cancelled.
    Picked(Option<PathBuf>),
}

/// The apps for the Audio category: the watcher while the panel is open, what it last reported
/// and the icons made from it.
#[derive(Default)]
pub(super) struct RecordApps {
    watcher: Option<AppWatcher>,
    running: Vec<RunningApp>,
    /// A closed app's icon by key, looked up once per run (`platform::apps::app_icon`).
    closed_icons: HashMap<String, Option<Rgba>>,
    /// Each known app's icon: the pixels it was made from and its image.
    icons: HashMap<String, (Rgba, slint::Image)>,
    /// The window's scale factor the icons were made for.
    scale: f32,
    /// The executable dialog is open (one at a time).
    browsing: bool,
}

impl App {
    /// A panel opened or closed: the app watcher runs while the Record or the Stream panel is open
    /// (both list the apps, direct link FR-009); a closed Record panel drops its sheet (the Stream
    /// panel's drops its own in Slint).
    pub(super) fn apps_view_changed(&mut self) {
        self.show_record_quality();
        let record_open = self.ui.app.get_record_open();
        let open = record_open || self.ui.app.get_stream_open();
        if !record_open && Record::get(&self.ui.app).get_sheet() != RecordSheet::None {
            Record::get(&self.ui.app).set_sheet(RecordSheet::None);
        }
        let apps = &mut self.record_apps;
        if open && apps.watcher.is_none() {
            let proxy = self.proxy.clone();
            apps.watcher = Some(AppWatcher::start(move |running| {
                let _ = proxy.send_event(UserEvent::RecordApps(running));
            }));
        } else if !open && apps.watcher.is_some() {
            apps.watcher = None;
            apps.running.clear();
            crate::ui::Grips::get(&self.ui.app).set_cursor(0);
            self.show_record_audio();
        }
    }

    /// Escape over an open sheet closes the sheet, not the panel. True when it did.
    pub(super) fn close_record_sheet(&mut self) -> bool {
        let record = Record::get(&self.ui.app);
        if !self.ui.app.get_record_open() || record.get_sheet() == RecordSheet::None {
            return false;
        }
        record.set_sheet(RecordSheet::None);
        self.request_redraw();
        true
    }

    /// The watcher's list: the apps playing are remembered (saved), the rows follow.
    pub(super) fn record_apps(&mut self, running: Vec<RunningApp>) {
        if self.record_apps.watcher.is_none() {
            return;
        }
        // Saved only when it changed (`Store::update`).
        self.store.update(|s| {
            record_panel::remember_playing(&mut s.recording, &running);
        });
        self.record_apps.running = running;
        self.show_record_audio();
    }

    /// The known apps (running, saved, excluded, with their own source) of list `r`, a closed
    /// one's icon looked up once.
    fn known_apps(&mut self, r: &settings::Recording) -> Vec<KnownApp> {
        let RecordApps {
            running, closed_icons, ..
        } = &mut self.record_apps;
        record_panel::known_apps(running, r, |key| {
            closed_icons
                .entry(key.to_string())
                .or_insert_with(|| platform::apps::app_icon(key))
                .clone()
        })
    }

    /// The known apps of the Record panel's list and of the live's (direct link FR-009), with
    /// the icons of both kept; when an icon changed, both panels' rows are shown again.
    pub(super) fn known_app_lists(&mut self) -> (Vec<KnownApp>, Vec<KnownApp>) {
        let record = self.known_apps(&self.recording_settings().recording);
        let view = crate::stream_panel::audio_view(&self.store.get(), self.lives.window_audio.as_ref());
        let live = self.known_apps(&view);
        let both: Vec<KnownApp> = record.iter().chain(&live).cloned().collect();
        if self.keep_app_icons(&both) {
            self.record_audio = None;
            self.stream_rows.forget_audio();
        }
        (record, live)
    }

    /// A source row of either panel's Audio list, an app with its icon or letter.
    pub(super) fn audio_source_row(&self, s: &record_panel::SourceRow) -> RecordAudioSource {
        let app = s.kind == settings::AudioSourceKind::App;
        RecordAudioSource {
            name: s.name.as_str().into(),
            app,
            icon: if app { self.app_image(&s.id) } else { Default::default() },
            // Shown when the app has no icon of its own.
            letter: if app {
                record_panel::initial(&s.name).into()
            } else {
                Default::default()
            },
            volume: i32::from(s.volume),
            track: i32::try_from(s.track).unwrap_or(0),
        }
    }

    /// A row of either panel's Add app and Choose apps sheets.
    pub(super) fn app_sheet_row(&self, r: &record_panel::AppRow) -> AudioSheetRow {
        AudioSheetRow {
            name: r.app.name.as_str().into(),
            input: false,
            icon: self.app_image(&r.app.key),
            letter: record_panel::initial(&r.app.name).into(),
            state: match r.state {
                KnownState::Playing => "playing",
                KnownState::Open => "open",
                KnownState::Closed => "closed",
            }
            .into(),
            added: r.own_track,
            in_system: r.in_system,
        }
    }

    /// Makes the icons of apps new or changed, drops those no longer known; true when any changed.
    fn keep_app_icons(&mut self, known: &[KnownApp]) -> bool {
        let scale = self.ui.app.window().scale_factor();
        let RecordApps {
            icons, scale: made_for, ..
        } = &mut self.record_apps;
        let mut changed = false;
        if *made_for != scale {
            changed = !icons.is_empty();
            icons.clear();
            *made_for = scale;
        }
        let before = icons.len();
        icons.retain(|key, (rgba, _)| {
            known
                .iter()
                .any(|app| &app.key == key && app.icon.as_ref() == Some(&*rgba))
        });
        changed |= icons.len() != before;
        let pixels = (ICON * scale).round() as u32;
        for app in known {
            let Some(icon) = &app.icon else { continue };
            if icons.contains_key(&app.key) {
                continue;
            }
            let image = super::source_cards::image(&crate::panel_common::shrink_icon(icon, pixels));
            icons.insert(app.key.clone(), (icon.clone(), image));
            changed = true;
        }
        changed
    }

    /// An app's image, none when it has no icon (its letter tile shows).
    fn app_image(&self, key: &str) -> slint::Image {
        self.record_apps
            .icons
            .get(key)
            .map(|(_, image)| image.clone())
            .unwrap_or_default()
    }

    /// Shows the Audio category when it changed: an input or an app came or left, a choice was
    /// saved.
    pub(super) fn show_record_audio(&mut self) {
        self.show_stream_audio();
        let inputs: Vec<InputChoice> = self
            .sound
            .as_ref()
            .map(|sound| {
                sound
                    .controller()
                    .inputs()
                    .iter()
                    .map(|e| InputChoice {
                        id: e.id.clone(),
                        name: e.name.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let settings = self.recording_settings();
        let (known, _) = self.known_app_lists();
        let rows = record_panel::audio_rows(&inputs, &known, &settings);
        // Quality's estimate counts the audio tracks.
        self.show_record_quality();
        if self.record_audio.as_ref() == Some(&rows) {
            return;
        }
        let record = Record::get(&self.ui.app);
        record.set_system(rows.system);
        record.set_system_volume(i32::from(rows.system_volume));
        record.set_system_track(rows.system_track.map_or(0, |track| i32::try_from(track).unwrap_or(0)));
        record.set_excluded(rows.excluded.as_str().into());
        record.set_sources_full(rows.full);
        record.set_no_inputs(rows.inputs.is_empty());
        crate::ui::sync_rows(
            &record.get_audio_sources(),
            rows.sources.iter().map(|s| self.audio_source_row(s)).collect(),
            |m| record.set_audio_sources(m),
        );
        crate::ui::sync_rows(
            &record.get_input_rows(),
            rows.inputs
                .iter()
                .map(|r| AudioSheetRow {
                    name: r.input.name.as_str().into(),
                    input: true,
                    added: r.listed,
                    ..Default::default()
                })
                .collect(),
            |m| record.set_input_rows(m),
        );
        crate::ui::sync_rows(
            &record.get_app_rows(),
            rows.apps.iter().map(|r| self.app_sheet_row(r)).collect(),
            |m| record.set_app_rows(m),
        );
        self.record_audio = Some(rows);
        self.request_redraw();
    }

    pub(super) fn record_audio_ui(&mut self, ui: AudioUi) {
        let idle = self.recordings.machine.is_idle();
        match ui {
            AudioUi::System(on) if idle => self.edit_audio(|r| r.system = on),
            AudioUi::SystemVolume(volume) => self.set_system_volume(volume.min(100)),
            AudioUi::Volume(index, volume) => self.set_source_volume(index, volume.min(100)),
            AudioUi::Remove(index) if idle => self.edit_audio(|r| {
                record_panel::remove_source(r, index);
            }),
            AudioUi::Move(from, to) if idle => self.edit_audio(|r| {
                record_panel::move_source(r, from, to);
            }),
            AudioUi::AddInput(index) if idle => {
                let Some(row) = self.record_audio.as_ref().and_then(|rows| rows.inputs.get(index)) else {
                    return;
                };
                let (input, listed) = (row.input.clone(), row.listed);
                self.edit_audio(|r| {
                    if listed {
                        record_panel::remove_listed(r, AudioSourceKind::Input, &input.id);
                    } else {
                        record_panel::add_input(r, &input);
                    }
                });
            }
            AudioUi::AddApp(index) if idle => {
                let Some(row) = self.record_audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return;
                };
                let (app, listed) = (row.app.clone(), row.own_track);
                if listed {
                    self.edit_audio(|r| {
                        record_panel::remove_listed(r, AudioSourceKind::App, &app.key);
                    });
                } else {
                    self.add_app(&app);
                }
            }
            AudioUi::TypedApp(text) if idle => {
                if let Some(app) = typed_app(&text) {
                    self.add_app(&app);
                }
            }
            AudioUi::InSystem(index, on) if idle => {
                let Some(row) = self.record_audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return;
                };
                let key = row.app.key.clone();
                self.edit_audio(|r| {
                    record_panel::set_in_system(r, &key, on);
                });
            }
            AudioUi::ExcludedApp(text) if idle => {
                if let Some(app) = typed_app(&text) {
                    self.exclude_app(&app);
                }
            }
            AudioUi::Browse if idle => self.browse_app(Panel::Record),
            AudioUi::Picked(picked) => {
                self.app_dialog_closed();
                let app = picked.and_then(|path| typed_app(&path.to_string_lossy()));
                if let Some(app) = app.filter(|_| idle) {
                    // The sheet that opened the dialog: Choose apps excludes, Add app adds.
                    if Record::get(&self.ui.app).get_sheet() == RecordSheet::Choose {
                        self.exclude_app(&app);
                    } else {
                        self.add_app(&app);
                    }
                }
            }
            // Locked while recording (FR-004).
            AudioUi::System(_)
            | AudioUi::Remove(_)
            | AudioUi::Move(..)
            | AudioUi::AddInput(_)
            | AudioUi::AddApp(_)
            | AudioUi::TypedApp(_)
            | AudioUi::InSystem(..)
            | AudioUi::ExcludedApp(_)
            | AudioUi::Browse => {}
        }
        self.show_record_audio();
    }

    fn add_app(&mut self, app: &AppChoice) {
        self.edit_audio(|r| {
            record_panel::add_app(r, app);
        });
    }

    fn exclude_app(&mut self, app: &AppChoice) {
        self.edit_audio(|r| {
            record_panel::exclude_app(r, app);
        });
    }

    /// An Audio change: saved, or while a window is chosen made to its own list (FR-018a).
    fn edit_audio(&mut self, edit: impl FnOnce(&mut settings::Recording)) {
        let window = self.recordings.window_audio.as_mut();
        self.store
            .update(|s| record_panel::edit_audio(&mut s.recording, window, edit));
    }

    /// The name the app watcher gives a running app, none when it does not list it.
    pub(super) fn running_app_name(&self, key: &str) -> Option<String> {
        self.record_apps
            .running
            .iter()
            .find(|app| app.key == key)
            .map(|app| app.name.clone())
    }

    /// Opens the system's dialog for an executable (FR-017) for `panel`'s sheet, which gets the
    /// answer; one at a time.
    pub(super) fn browse_app(&mut self, panel: Panel) {
        if self.record_apps.browsing {
            return;
        }
        let Some(window) = self.window.clone() else {
            return;
        };
        let proxy = self.proxy.clone();
        self.record_apps.browsing = platform::pick_executable(&window, move |picked| {
            let event = match panel {
                Panel::Record => UserEvent::RecordAudio(AudioUi::Picked(picked)),
                Panel::Stream => UserEvent::StreamUi(super::streamer::StreamUi::Audio(
                    super::stream_rows::AudioUi::Picked(picked),
                )),
            };
            let _ = proxy.send_event(event);
        });
    }

    /// The executable dialog answered.
    pub(super) fn app_dialog_closed(&mut self) {
        self.record_apps.browsing = false;
    }

    /// Saves System's volume and, while it is recorded, sends it to the recorder (FR-022).
    fn set_system_volume(&mut self, volume: u8) {
        self.edit_audio(|r| r.system_volume = volume);
        let Some(running) = &self.recordings.running else {
            return;
        };
        if let Some(track) = crate::recording::system_index(&self.recording_settings().recording) {
            running.recorder.set_volume(track, f32::from(volume) / 100.0);
        }
    }

    /// Saves a source's volume and, while it is recorded, sends it to the recorder (FR-022).
    fn set_source_volume(&mut self, index: usize, volume: u8) {
        self.edit_audio(|r| {
            if let Some(source) = r.sources.get_mut(index) {
                source.volume = volume;
            }
        });
        let Some(running) = &self.recordings.running else {
            return;
        };
        if let Some(track) = crate::recording::recorded_index(&self.recording_settings().recording, index) {
            running.recorder.set_volume(track, f32::from(volume) / 100.0);
        }
    }
}

/// Moves a row of the shown source list at once, before the move is saved, so the dropped row
/// stays where it was dropped (the UI's drag state ends in the same call). The track numbers stay
/// with the places.
pub(super) fn move_shown_source(model: &slint::ModelRc<RecordAudioSource>, from: usize, to: usize) {
    use slint::Model;
    let Some(rows) = model.as_any().downcast_ref::<slint::VecModel<RecordAudioSource>>() else {
        return;
    };
    let mut list: Vec<RecordAudioSource> = rows.iter().collect();
    if from >= list.len() || to >= list.len() || from == to {
        return;
    }
    let tracks: Vec<i32> = list.iter().map(|row| row.track).collect();
    let row = list.remove(from);
    list.insert(to, row);
    for (index, (row, track)) in list.into_iter().zip(tracks).enumerate() {
        rows.set_row_data(index, RecordAudioSource { track, ..row });
    }
}

/// The app a typed or picked executable names: [`record_panel::typed_app`], named by the
/// executable's description when the text is the path of a file that has one (Windows).
pub(super) fn typed_app(text: &str) -> Option<AppChoice> {
    let mut app = record_panel::typed_app(text)?;
    let path = std::path::Path::new(text.trim().trim_matches('"').trim());
    if path.is_file()
        && let Some(name) = platform::executable_name(path)
    {
        app.name = name;
    }
    Some(app)
}
