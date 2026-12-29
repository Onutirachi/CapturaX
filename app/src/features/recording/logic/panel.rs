//! The Record panel's decisions (recording FR-002 to FR-026; code structure T036): what its Devices
//! tab, Audio category and Quality category show, built from the facts, the settings and what the
//! executor lists, without Slint; the rows last shown, whose picks index them; the window picked in
//! this run with its Audio list (FR-014, FR-018a). Every choice is an [`Edit`], refused while
//! recording but the volumes (FR-004). What both panels share is in app/src/panels/.

use capture::Device;
use platform::PathAnswer;
use platform::apps::App;
use settings::{AudioSourceKind, Recording, Settings};

use super::{Command, Edit};
use crate::core::{Apply as _, Facts, Note, Out};
use crate::features::preview::logic::{self as preview, Item};
use crate::features::recording::logic as recording;
use crate::features::recording::logic::{ShownName, VideoChoice};
use crate::features::source_tabs::logic::Pick;
use crate::panels::audio::{self, AppChoice, AudioRows, AudioUi, InputChoice, KnownApp, WindowAudio};
use crate::panels::quality::{PanelRows, QualityRows, QualitySource, QualityUi, Reduced};
use crate::panels::source;
use crate::panels::{self, DeviceRow, Panel as PanelKind};
use crate::services::screens::Consumer;

type Outs = Vec<Out<Command, Edit>>;

/// A part of the panel to show again when it changed: the Devices tab, the Audio category, the
/// Quality category. The Devices tab and the Audio list show Quality again too (its source and its
/// estimate follow them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Devices,
    Audio,
    Quality,
}

/// What the executor lists for the Quality category while it shows: the screens, the windows (while
/// a window is picked) and whether the portal can cast (while the source is a screen and it is the
/// portal's system).
#[derive(Debug, Clone, Default)]
pub struct Listed {
    pub screens: Vec<platform::capture::Screen>,
    pub windows: Vec<platform::capture::Window>,
    pub portal: bool,
    /// Windows gives about 60 frames a second at most of a window (`platform::capture::rate_capped`).
    pub capped: bool,
}

/// What a typed or picked executable does: **Add app** adds it, **Choose apps** excludes it, or the
/// sheet that opened the dialog decides (read by the executor as the answer comes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTarget {
    Add,
    Exclude,
    Sheet,
}

/// The Record panel: the rows last shown and the window picked in this run.
#[derive(Debug, Default)]
pub struct Panel {
    devices: Option<Vec<DeviceRow>>,
    audio: Option<AudioRows>,
    quality: Option<QualityRows>,
    /// Windows caps every window here, which Quality warns of ([`Listed::capped`], as last listed).
    warns_windows: bool,
    /// The window picked on the Windows tab in this run (its handle); never saved (FR-014).
    pub window: Option<u64>,
    /// The Audio list while that window is chosen (FR-018a): its app alone at first; never saved.
    pub window_audio: Option<WindowAudio>,
}

/// Applies `edit` to the settings this event sees and saves it: what is shown next in the same event
/// reads the change, as the router applies it before the next event.
fn save(outs: &mut Outs, settings: &mut Settings, edit: Edit) {
    edit.apply(settings);
    outs.push(Out::Save(edit));
}

/// The recording settings with `change` made, saved.
fn save_recording(outs: &mut Outs, settings: &mut Settings, change: impl FnOnce(&mut Recording)) {
    let mut recording = settings.recording.clone();
    change(&mut recording);
    save(outs, settings, Edit::Recording(Box::new(recording)));
}

impl Panel {
    /// The settings with the Audio list in effect: while a window is chosen, its own list (FR-018a).
    pub fn in_effect(&self, settings: &Settings) -> Settings {
        let mut settings = settings.clone();
        settings.recording = audio::audio_in_effect(&settings.recording, self.window_audio.as_ref());
        settings
    }

    /// Forgets the rows shown, so the next show shows them even if unchanged (a select marks the row
    /// picked itself, which the choices may not follow; the language changed).
    pub fn forget(&mut self) {
        self.devices = None;
        self.audio = None;
        self.quality = None;
    }

    /// The smaller size Quality warns of; None also when it does not show.
    pub fn warned(&self) -> Option<Reduced> {
        self.quality.as_ref()?.reduced
    }

    /// Whether Quality warns of a window's about 60 frames a second.
    pub fn warns_windows(&self) -> bool {
        self.warns_windows
    }

    /// Quality warns of `reduced`, for the starts' tests.
    #[cfg(test)]
    pub fn warns(&mut self, reduced: Reduced) {
        let rows = self.quality_rows(&Listed::default(), &Settings::default(), &Facts::default(), &[]);
        self.quality = Some(QualityRows {
            reduced: Some(reduced),
            ..rows
        });
    }

    /// Shows `part` again when it changed: the Devices rows at once, the Audio list and Quality once
    /// the executor listed what they need.
    pub fn show(&mut self, part: Part, settings: &Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        match part {
            Part::Devices => outs.extend(self.show_devices(settings, facts)),
            Part::Audio => {
                let effect = self.in_effect(settings);
                outs.push(Out::Do(Command::ListAudio(Box::new(effect.recording))));
            }
            Part::Quality => {}
        }
        outs.push(Out::Do(Command::ListScreens {
            windows: self.window.is_some(),
            portal: settings.recording.source == settings::RecordSource::Screen,
        }));
        outs
    }

    fn show_devices(&mut self, settings: &Settings, facts: &Facts) -> Outs {
        let preview = &facts.preview;
        let recorded = facts
            .device_source
            .get(Consumer::Recording)
            .map(|held| held.id.as_str());
        let rows = device_rows(
            preview.devices(),
            preview.previews_device(),
            recorded,
            self.window.is_some(),
            settings,
        );
        if self.devices.as_ref() == Some(&rows) {
            return Vec::new();
        }
        self.devices = Some(rows.clone());
        vec![Out::Do(Command::ShowDevices(rows))]
    }

    /// The executor listed the known apps for the Audio list (`stale`: an icon changed; `app_sound`:
    /// this system captures System and apps): its rows,
    /// shown when they changed.
    pub fn known_apps(
        &mut self,
        known: &[KnownApp],
        stale: bool,
        app_sound: bool,
        settings: &Settings,
        facts: &Facts,
    ) -> Outs {
        if stale {
            self.audio = None;
        }
        let inputs: Vec<InputChoice> = facts
            .preview_audio
            .inputs()
            .iter()
            .map(|e| InputChoice {
                id: e.id.clone(),
                name: e.name.clone(),
            })
            .collect();
        let rows = audio::list_rows(&inputs, known, &self.in_effect(settings).recording)
            .with_app_sound(app_sound && !facts.preview_audio.no_sound());
        if self.audio.as_ref() == Some(&rows) {
            return Vec::new();
        }
        self.audio = Some(rows.clone());
        vec![Out::Do(Command::ShowAudio(rows))]
    }

    /// The executor listed the screens and windows (None: Quality does not show): its rows, shown
    /// when they changed.
    pub fn screens(
        &mut self,
        listed: Option<&Listed>,
        settings: &Settings,
        facts: &Facts,
        table: &[record::encoders::Encoder],
    ) -> Outs {
        let Some(listed) = listed else {
            self.quality = None;
            return Vec::new();
        };
        self.warns_windows = listed.capped;
        let rows = self.quality_rows(listed, &self.in_effect(settings), facts, table);
        if self.quality.as_ref() == Some(&rows) {
            return Vec::new();
        }
        self.quality = Some(rows.clone());
        vec![Out::Do(Command::ShowQuality(rows))]
    }

    /// The rows for the source the recording would take now (`recording::video_choice`), with the
    /// settings in effect.
    fn quality_rows(
        &self,
        listed: &Listed,
        settings: &Settings,
        facts: &Facts,
        table: &[record::encoders::Encoder],
    ) -> QualityRows {
        let screens = &listed.screens;
        let choice = recording::video_choice(
            &settings.recording,
            screens,
            self.window,
            &listed.windows,
            listed.portal,
        );
        let shared = choice.as_ref().and_then(|choice| {
            source::shared_size(
                Consumer::Recording,
                choice,
                screens,
                settings.recording.title_bar,
                facts,
            )
        });
        let capped = choice
            .as_ref()
            .is_some_and(|choice| source::capped(choice, listed.capped, facts));
        // A size not known yet (a portal source before it plays): the estimate takes 1080p.
        let screen_source = |name: ShownName, (width, height, fps): (u32, u32, u32)| {
            let (w, h) = if height == 0 { (1920, 1080) } else { (width, height) };
            let own = recording::screen_video(w, h, fps, record::pipeline::InputMemory::System);
            let out = recording::narrowed(own, settings.recording.resolution, settings.recording.fps);
            let source = QualitySource::Screen {
                name,
                width,
                height,
                fps,
            };
            // As Start makes it: a session the live opened gives its own size.
            let (width, height) = shared.unwrap_or((out.width, out.height));
            (source.into(), (width, height, out.fps))
        };
        let (source, size): (SourceQuality, _) = match choice {
            None => (QualitySource::None.into(), (1920, 1080, 60)),
            Some(VideoChoice::Device) => match quality_device(settings, facts) {
                Some(quality) => {
                    let size = match &quality.source {
                        QualitySource::Device { mode: Some(m), .. } => {
                            (m.width, m.height, m.fps_f64().round().max(1.0) as u32)
                        }
                        _ => (1920, 1080, 60),
                    };
                    (quality, size)
                }
                None => (QualitySource::None.into(), (1920, 1080, 60)),
            },
            Some(VideoChoice::Screen(screen)) => {
                let name = screens
                    .iter()
                    .position(|s| s.path == screen.path)
                    .and_then(|i| recording::screen_names(screens).into_iter().nth(i))
                    .unwrap_or(ShownName::Screen);
                screen_source(name, (screen.width, screen.height, screen.refresh_hz))
            }
            Some(VideoChoice::Window(window)) => {
                let fps = recording::window_fps(&window, screens);
                screen_source(recording::window_name(&window), (window.width, window.height, fps))
            }
            Some(VideoChoice::Portal) => {
                let (name, (width, height)) = facts
                    .source_tabs
                    .get(PanelKind::Record)
                    .source
                    .clone()
                    .unwrap_or((ShownName::Screen, (0, 0)));
                screen_source(name, (width, height, 0))
            }
        };
        quality_rows(source, &settings.recording, size, table).with_cap(capped)
    }

    /// A screen, a device or the portal's cast chosen: the window picked before is dropped, and the
    /// saved Audio list shows again (FR-018a).
    fn drop_window(&mut self, settings: &Settings, facts: &Facts) -> Outs {
        self.window = None;
        let mut outs = Vec::new();
        if self.window_audio.take().is_some() {
            outs.extend(self.show(Part::Audio, settings, facts));
        }
        outs
    }

    /// A device picked in the Devices tab (by its row last shown): saved as the recording's source
    /// (FR-007, FR-014); the caller refuses it while recording (FR-004).
    pub fn pick_device(&mut self, index: usize, settings: &mut Settings, facts: &Facts) -> Outs {
        let Some(id) = self
            .devices
            .as_ref()
            .and_then(|rows| rows.get(index))
            .map(|row| row.id.clone())
        else {
            return Vec::new();
        };
        let device = panels::device_choice(&id, facts.preview.previews_device());
        let mut outs = self.drop_window(settings, facts);
        save_recording(&mut outs, settings, |r| {
            r.source = settings::RecordSource::Device;
            r.device = device;
        });
        outs.extend(self.show(Part::Devices, settings, facts));
        outs.push(Out::Tell(Note::RecordSourceChosen));
        outs
    }

    /// A pick in the panel's source tab becomes its source (`name`: the name the app watcher gives
    /// a picked window's app); the caller refuses it while recording (FR-004).
    pub fn picked(&mut self, pick: Pick, name: Option<&str>, settings: &mut Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        match pick {
            // A screen: saved as the recording's source (FR-008, FR-014); a window picked before is
            // dropped.
            Pick::Screen(path) => {
                outs.extend(self.drop_window(settings, facts));
                save_recording(&mut outs, settings, |r| {
                    r.source = settings::RecordSource::Screen;
                    r.screen = path;
                });
            }
            // A window: recorded until another choice or the app's end, never saved; the saved
            // choice becomes the device, so the next run starts on it (FR-014, data-model.md). The
            // Audio list becomes the window's app alone, unsaved; another window starts again from
            // its own app (FR-018a).
            Pick::Window { handle, app } => {
                let same = self.window == Some(handle);
                self.window = Some(handle);
                save_recording(&mut outs, settings, |r| r.source = settings::RecordSource::Device);
                if !same {
                    self.window_audio = audio::window_audio(&settings.recording, &app, name);
                    outs.extend(self.show(Part::Audio, settings, facts));
                }
            }
            // The panel's portal source: saved as `source = "screen"`, a window picked in this run
            // forgotten.
            Pick::Cast => {
                outs.extend(self.drop_window(settings, facts));
                save_recording(&mut outs, settings, |r| r.source = settings::RecordSource::Screen);
            }
        }
        outs.push(Out::Tell(Note::RecordSourceChosen));
        outs.extend(self.show(Part::Devices, settings, facts));
        outs
    }

    /// The Title bar switch (recording FR-009): saved while idle; the switch shows the saved value.
    pub fn title_bar(&mut self, on: bool, idle: bool, settings: &mut Settings) -> Outs {
        let mut outs = Vec::new();
        if idle {
            save_recording(&mut outs, settings, |r| r.title_bar = on);
        }
        outs.push(Out::Do(Command::ShowTitleBar(settings.recording.title_bar)));
        outs
    }

    /// The panel's category, opened next time (FR-002): saved; Quality shows when it is picked.
    pub fn category(&mut self, category: settings::RecordCategory, settings: &mut Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        save_recording(&mut outs, settings, |r| r.category = category);
        outs.extend(self.show(Part::Quality, settings, facts));
        outs
    }

    /// A notice's button for the source (FR-035b): the panel opens on Source with the devices lit,
    /// saved as a pick.
    pub fn source_asked(&mut self, settings: &mut Settings) -> Outs {
        let mut outs = Vec::new();
        save_recording(&mut outs, settings, |r| r.category = settings::RecordCategory::Source);
        outs.push(Out::Do(Command::ShowSource));
        outs
    }

    /// The app watcher's list while a panel is open: the apps playing are remembered (FR-020's
    /// Closed apps), saved only when that changed; the lists show again.
    pub fn apps(&mut self, running: Vec<App>, settings: &mut Settings) -> Outs {
        let mut outs = Vec::new();
        let mut recording = settings.recording.clone();
        if audio::remember_playing(&mut recording, &running) {
            save(&mut outs, settings, Edit::Recording(Box::new(recording)));
        }
        outs.push(Out::Do(Command::SeenApps(running)));
        outs.push(Out::Tell(Note::AppsChanged));
        outs
    }

    /// What the Audio category asked (recording FR-016 to FR-022): every change saved, or while a
    /// window is chosen made to its own list; while recording only the volumes change, and a
    /// recorded source's volume reaches the file at once. A moved row moves in the shown list first
    /// (FR-009: the callback only tells it).
    pub fn audio(&mut self, ui: AudioUi, idle: bool, settings: &mut Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        match ui {
            AudioUi::System(on) if idle => self.edit_audio(&mut outs, settings, |r| r.system = on),
            AudioUi::SystemVolume(volume) => {
                let volume = volume.min(100);
                self.edit_audio(&mut outs, settings, |r| r.system_volume = volume);
                if let Some(track) = recording::system_index(&self.in_effect(settings).recording) {
                    outs.push(Out::Do(Command::Volume { track, volume }));
                }
            }
            AudioUi::Volume(index, volume) => {
                let volume = volume.min(100);
                self.edit_audio(&mut outs, settings, |r| {
                    if let Some(source) = r.sources.get_mut(index) {
                        source.volume = volume;
                    }
                });
                if let Some(track) = recording::recorded_index(&self.in_effect(settings).recording, index) {
                    outs.push(Out::Do(Command::Volume { track, volume }));
                }
            }
            AudioUi::Remove(index) if idle => self.edit_audio(&mut outs, settings, |r| {
                audio::remove_source(r, index);
            }),
            AudioUi::Move(from, to) => {
                outs.push(Out::Do(Command::MoveShown { from, to }));
                if idle {
                    self.edit_audio(&mut outs, settings, |r| {
                        audio::move_source(r, from, to);
                    });
                }
            }
            AudioUi::AddInput(index) if idle => {
                let Some(row) = self.audio.as_ref().and_then(|rows| rows.inputs.get(index)) else {
                    return outs;
                };
                let (input, listed) = (row.input.clone(), row.listed);
                self.edit_audio(&mut outs, settings, |r| {
                    if listed {
                        audio::remove_listed(r, AudioSourceKind::Input, &input.id);
                    } else {
                        audio::add_input(r, &input);
                    }
                });
            }
            AudioUi::AddApp(index) if idle => {
                let Some(row) = self.audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return outs;
                };
                let (app, listed) = (row.app.clone(), row.own_track);
                self.edit_audio(&mut outs, settings, |r| {
                    if listed {
                        audio::remove_listed(r, AudioSourceKind::App, &app.key);
                    } else {
                        audio::add_app(r, &app);
                    }
                });
            }
            AudioUi::TypedApp(text) if idle => outs.push(Out::Do(Command::ResolveApp {
                text,
                target: AppTarget::Add,
            })),
            AudioUi::InSystem(index, on) if idle => {
                let Some(row) = self.audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return outs;
                };
                let key = row.app.key.clone();
                self.edit_audio(&mut outs, settings, |r| {
                    audio::set_in_system(r, &key, on);
                });
            }
            AudioUi::ExcludedApp(text) if idle => outs.push(Out::Do(Command::ResolveApp {
                text,
                target: AppTarget::Exclude,
            })),
            AudioUi::Browse if idle => outs.push(Out::Do(Command::Browse)),
            // The executable the dialog picked: named by the executor, then added or excluded.
            AudioUi::Picked(picked) => {
                outs.push(Out::Do(Command::DialogClosed));
                match picked {
                    PathAnswer::Path(path) => outs.push(Out::Do(Command::ResolveApp {
                        text: path.to_string_lossy().into_owned(),
                        target: AppTarget::Sheet,
                    })),
                    PathAnswer::NoPicker => outs.push(Out::Do(Command::ShowPickerMissing)),
                    PathAnswer::Cancelled => {}
                }
            }
            // Locked while recording (FR-004).
            AudioUi::System(_)
            | AudioUi::Remove(_)
            | AudioUi::AddInput(_)
            | AudioUi::AddApp(_)
            | AudioUi::TypedApp(_)
            | AudioUi::InSystem(..)
            | AudioUi::ExcludedApp(_)
            | AudioUi::Browse => {}
        }
        outs.extend(self.show(Part::Audio, settings, facts));
        outs
    }

    /// The executor named a typed or picked executable: added (or excluded) while idle.
    pub fn app_resolved(
        &mut self,
        app: Option<&AppChoice>,
        exclude: bool,
        idle: bool,
        settings: &mut Settings,
        facts: &Facts,
    ) -> Outs {
        let mut outs = Vec::new();
        if let Some(app) = app.filter(|_| idle) {
            self.edit_audio(&mut outs, settings, |r| {
                if exclude {
                    audio::exclude_app(r, app);
                } else {
                    audio::add_app(r, app);
                }
            });
        }
        outs.extend(self.show(Part::Audio, settings, facts));
        outs
    }

    /// An Audio change: saved, or while a window is chosen made to its own list (FR-018a).
    fn edit_audio(&mut self, outs: &mut Outs, settings: &mut Settings, edit: impl FnOnce(&mut Recording)) {
        let mut recording = settings.recording.clone();
        audio::edit_audio(&mut recording, self.window_audio.as_mut(), edit);
        save(outs, settings, Edit::Recording(Box::new(recording)));
    }

    /// A choice in the Quality category (by the rows last shown), saved while idle (FR-004); the
    /// rows show again (a select marks the row picked itself), and the Devices tab with them.
    pub fn quality(&mut self, ui: QualityUi, idle: bool, settings: &mut Settings, facts: &Facts) -> Outs {
        let Some(rows) = self.quality.take() else {
            return Vec::new();
        };
        let mut outs = Vec::new();
        if idle {
            apply_quality(&mut outs, &rows, ui, settings);
        }
        outs.extend(self.show(Part::Quality, settings, facts));
        outs.extend(self.show(Part::Devices, settings, facts));
        outs
    }
}

/// A Quality choice saved: a device's record Mode and Color range (not the preview's, FR-024), a
/// screen's Resolution and FPS, the Codec, the Bitrate.
fn apply_quality(outs: &mut Outs, rows: &QualityRows, ui: QualityUi, settings: &mut Settings) {
    let PanelRows::Record {
        modes,
        codecs,
        streamed,
        ..
    } = &rows.panel
    else {
        return;
    };
    let device = match &rows.source {
        QualitySource::Device {
            id,
            name,
            preview: false,
            ..
        } => Some((id.clone(), name.clone())),
        _ => None,
    };
    match ui {
        QualityUi::Mode(index) => {
            let Some((id, name)) = device else {
                return;
            };
            if let Some(preview::Pick::Mode(choice)) = modes.get(index).and_then(|i| i.pick.as_ref()) {
                log::info!("recording: {id} records in {choice}");
                let mode = choice.to_string();
                save(outs, settings, Edit::RecordMode { id, name, mode });
            }
        }
        QualityUi::Range(index) => {
            let Some((id, name)) = device else {
                return;
            };
            let range = match index {
                1 => settings::ColorRange::Full,
                2 => settings::ColorRange::Limited,
                _ => settings::ColorRange::Auto,
            };
            save(outs, settings, Edit::RecordRange { id, name, range });
        }
        // The device's own, the preview's too; locked while the live holds the device
        // (compatibility FR-013).
        QualityUi::Standard(_) if *streamed => {}
        QualityUi::Standard(index) => {
            let Some((id, name)) = device else {
                return;
            };
            let standard = preview::standard_at(index);
            save(outs, settings, Edit::Standard { id, name, standard });
        }
        QualityUi::Resolution(index) => {
            if let Some(&choice) = rows.resolutions.get(index) {
                save_recording(outs, settings, |r| r.resolution = choice);
            }
        }
        QualityUi::Fps(index) => {
            if let Some(&choice) = rows.rates.get(index) {
                save_recording(outs, settings, |r| r.fps = choice);
            }
        }
        QualityUi::Codec(index) => {
            if let Some(encoder) = codecs.get(index) {
                let codec = match encoder.codec {
                    record::encoders::Codec::H264 => settings::RecordCodec::H264,
                    record::encoders::Codec::Hevc => settings::RecordCodec::Hevc,
                    record::encoders::Codec::Av1 => settings::RecordCodec::Av1,
                };
                save_recording(outs, settings, |r| r.codec = codec);
            }
        }
        QualityUi::Auto(on) => {
            let bitrate = (!on).then(|| manual_from_auto(rows.kbps));
            save_recording(outs, settings, |r| r.bitrate = bitrate);
        }
        QualityUi::Mbps(text) => {
            if !rows.auto
                && let Some(mbps) = crate::panels::quality::typed_mbps(&text, settings::RECORD_BITRATE_MBPS)
            {
                save_recording(outs, settings, |r| r.bitrate = Some(mbps));
            }
        }
    }
}

/// The device the recording takes (the chosen one, or the preview's) with the mode it records in;
/// None when it is not listed.
fn quality_device(settings: &Settings, facts: &Facts) -> Option<SourceQuality> {
    let preview = &facts.preview;
    let previews = preview.device().or_else(|| preview.resting_device());
    let device = if settings.recording.device.is_empty() {
        previews?
    } else {
        capture::device::find(&settings.recording.device, preview.devices())?
    };
    let preview_s = previews.is_some_and(|p| p.id == device.id);
    Some(SourceQuality {
        streamed: live_holds(facts, &device.id),
        ..device_quality(device, preview_s, settings)
    })
}

/// Whether the live holds device `id`.
fn live_holds(facts: &Facts, id: &str) -> bool {
    facts
        .device_source
        .get(Consumer::Live)
        .is_some_and(|held| held.id == id)
}

/// The **Devices** tab's rows: every listed device with the mode it will record in. The preview's
/// device records in the preview's mode (FR-024): its stored choice, as the preview opens it;
/// another device in its own record mode (`recording::device_open_choice`). The chosen device is
/// the recorded one while recording, else `recording.device`, or the preview's device when that
/// is empty; none while another source kind is chosen (a screen, or `window_picked` in this run)
/// or the chosen device is not listed. An empty list is the panel's "No devices" state.
pub fn device_rows(
    devices: &[Device],
    preview: Option<&str>,
    recorded: Option<&str>,
    window_picked: bool,
    settings: &Settings,
) -> Vec<DeviceRow> {
    let chosen = recorded.or_else(|| {
        if window_picked {
            None
        } else {
            panels::chosen_device(settings.recording.source, &settings.recording.device, preview)
        }
    });
    panels::device_rows(devices, preview, chosen, |device, previews| {
        crate::features::recording::logic::device_open_choice(settings.device(&device.id), previews).0
    })
}

/// The Record panel's Quality source (FR-023): the source and, for a device, its Mode items as
/// the toolbar's (the choice it records in marked) and its color choices. The preview's
/// device shows the preview's choices, locked (FR-024).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceQuality {
    pub source: QualitySource,
    pub modes: Vec<Item>,
    pub color: capture::ColorChoice,
    /// The live holds the device: its color standard is locked (compatibility FR-013).
    pub streamed: bool,
}

impl From<QualitySource> for SourceQuality {
    /// A source with no Mode or Color range: a screen, a window, the portal's, or none.
    fn from(source: QualitySource) -> Self {
        SourceQuality {
            source,
            modes: Vec::new(),
            color: capture::ColorChoice::default(),
            streamed: false,
        }
    }
}

/// A device's Quality source with the mode it records in: the preview's device the preview's
/// choices, another its record choices (FR-024, `recording::device_open_choice`).
pub fn device_quality(device: &Device, previews: bool, settings: &Settings) -> SourceQuality {
    let choices = settings.device(&device.id);
    let (stored, range) = recording::device_open_choice(choices, previews);
    let choice = preview::mode_choice(device, stored);
    SourceQuality {
        source: QualitySource::Device {
            id: device.id.clone(),
            name: device.name.clone(),
            preview: previews,
            mode: capture::mode::resolve(&choice, &device.modes, device.signal),
        },
        modes: preview::mode_items(device, &choice),
        color: preview::color_choice(choices, range),
        streamed: false,
    }
}

/// The audio tracks a recording with `settings` has: the Mix and each source, none without a
/// source (FR-021).
pub fn audio_track_count(settings: &Recording) -> u32 {
    let sources = u32::try_from(recording::tracks(settings).len()).unwrap_or(u32::MAX);
    if sources == 0 { 0 } else { sources + 1 }
}

/// The Quality rows (FR-023–FR-026) for `source`, whose recorded video is `width` × `height` at
/// `fps` before the encoder's limit (the device's mode; a screen's native size narrowed by the choices), with the encoder
/// `table`. Resolution and FPS offer the steps below a screen's native size and rate; a device
/// has its Mode instead.
pub fn quality_rows(
    source: SourceQuality,
    settings: &Recording,
    (width, height, fps): (u32, u32, u32),
    table: &[record::encoders::Encoder],
) -> QualityRows {
    let SourceQuality {
        source,
        modes,
        color,
        streamed,
    } = source;
    let (resolutions, rates) = match &source {
        QualitySource::Screen { height, fps, .. } => (
            native_choices(
                recording::resolution_choices(*height),
                *height,
                &settings::RECORD_HEIGHTS,
            ),
            native_choices(recording::fps_choices(*fps), *fps, &settings::RECORD_FPS),
        ),
        _ => (vec![None], vec![None]),
    };
    let position =
        |list: &[Option<u32>], chosen: Option<u32>| list.iter().position(|item| *item == chosen).unwrap_or(0);
    let codecs = table.to_vec();
    let encoder = recording::encoder(settings.codec, table);
    let codec = encoder
        .as_ref()
        .and_then(|e| codecs.iter().position(|c| c == e))
        .unwrap_or(0);
    let reduced = encoder.as_ref().and_then(|e| Reduced::of((width, height), e, false));
    let height = reduced.map_or(height, |reduced| reduced.size.1);
    let auto_kbps = encoder.map_or(0, |e| record::bitrate::auto_bitrate_kbps(e.codec, height, fps));
    let kbps = settings.bitrate.map_or(auto_kbps, |mbps| mbps * 1000);
    QualityRows {
        resolution: position(&resolutions, settings.resolution),
        rate: position(&rates, settings.fps),
        resolutions,
        rates,
        source,
        auto: settings.bitrate.is_none(),
        kbps,
        reduced,
        capped: false,
        panel: PanelRows::Record {
            modes,
            color,
            streamed,
            codecs,
            codec,
            gb_per_hour: record::bitrate::gb_per_hour(kbps, audio_track_count(settings)),
        },
    }
}

/// The choices below a native value; every step when the native value is not known (0).
fn native_choices(choices: Vec<Option<u32>>, native: u32, steps: &[u32]) -> Vec<Option<u32>> {
    if native == 0 {
        std::iter::once(None).chain(steps.iter().map(|&s| Some(s))).collect()
    } else {
        choices
    }
}

/// The manual bitrate **Automatic** switched off starts from: the automatic value, whole, within
/// 1–150.
pub fn manual_from_auto(kbps: u32) -> u32 {
    let range = settings::RECORD_BITRATE_MBPS;
    ((kbps + 500) / 1000).clamp(*range.start(), *range.end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::quality::mbps_text;
    use settings::AudioSource;

    /// The Record panel's own rows: the codecs, the chosen one and the estimate.
    fn record_rows(rows: &QualityRows) -> (&[record::encoders::Encoder], usize, f64) {
        let PanelRows::Record {
            codecs,
            codec,
            gb_per_hour,
            ..
        } = &rows.panel
        else {
            panic!("the Record panel's rows: {rows:?}");
        };
        (codecs, *codec, *gb_per_hour)
    }

    fn recorded(text: &str) -> Device {
        capture::recorded::device(text).expect("a recorded device")
    }

    fn c920() -> Device {
        recorded(include_str!(
            "../../../../../crates/capture/tests/data/c920-windows.txt"
        ))
    }

    fn ezcap() -> Device {
        recorded(include_str!("../../../../../crates/capture/tests/data/ezcap-linux.txt"))
    }

    /// Each row as (id, mode line, chosen, Preview tag).
    fn rows(rows: &[DeviceRow]) -> Vec<(String, String, bool, bool)> {
        rows.iter()
            .map(|r| {
                let detail = r.item.detail.as_ref().map_or_else(String::new, |d| {
                    let auto = d.automatic.as_ref().map_or_else(String::new, |a| format!("{a} · "));
                    format!("{auto}{} {} FPS", d.mode, r.item.rate.clone().unwrap_or_default())
                });
                (r.id.clone(), detail, r.item.current, r.preview)
            })
            .collect()
    }

    #[test]
    fn by_default_the_previews_device_is_chosen_and_tagged() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &Settings::default()));
        assert_eq!(shown[0].0, cam.id);
        assert_eq!((shown[0].2, shown[0].3), (false, false));
        assert_eq!(shown[1].0, card.id);
        assert_eq!(shown[1].1, "1920 × 1080 60 FPS");
        assert_eq!((shown[1].2, shown[1].3), (true, true));
        // The row reads as the device menu's: name and tags.
        let row = &device_rows(&list, Some(&card.id), None, false, &Settings::default())[1];
        assert_eq!(row.item.text, preview::Label::Plain(card.name.clone()));
        assert!(row.item.tags.is_some());
        // No preview device: nothing chosen, nothing tagged.
        let shown = rows(&device_rows(&list, None, None, false, &Settings::default()));
        assert!(shown.iter().all(|r| !r.2 && !r.3));
    }

    #[test]
    fn the_previews_device_follows_its_stored_mode_another_its_record_mode() {
        let (cam, card) = (c920(), ezcap());
        let mut settings = Settings::default();
        settings.touch_device(&card.id, &card.base_name).mode = "1280x720@60".into();
        settings.touch_device(&cam.id, &cam.base_name).mode = "auto-max-fps".into();
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &settings));
        assert_eq!(shown[1].1, "1280 × 720 60 FPS");
        // The C920 is not the preview's: its default (Auto max resolution), not its stored mode.
        assert_eq!(shown[0].1, "auto-max-resolution · 1920 × 1080 30 FPS");
        // With the C920 in the preview, its stored mode and the ezcap's default.
        let shown = rows(&device_rows(&list, Some(&cam.id), None, false, &settings));
        assert_eq!(shown[0].1, "auto-max-fps · 1920 × 1080 30 FPS");
        assert_eq!(shown[1].1, "1920 × 1080 60 FPS");
        // A device not in the preview shows its own record mode (FR-024).
        settings.touch_device(&card.id, &card.base_name).record_mode = "1280x720@60".into();
        let shown = rows(&device_rows(&list, Some(&cam.id), None, false, &settings));
        assert_eq!(shown[1].1, "1280 × 720 60 FPS");
    }

    #[test]
    fn the_saved_choice_wins_over_the_preview() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let mut settings = Settings::default();
        settings.recording.device = cam.id.clone();
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &settings));
        assert_eq!((shown[0].2, shown[1].2), (true, false));
        assert!(shown[1].3);
        // The chosen device unplugged: nothing chosen.
        let shown = rows(&device_rows(
            std::slice::from_ref(&card),
            Some(&card.id),
            None,
            false,
            &settings,
        ));
        assert!(!shown[0].2);
        // A screen chosen: no device row is.
        settings.recording.device.clear();
        settings.recording.source = settings::RecordSource::Screen;
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &settings));
        assert!(shown.iter().all(|r| !r.2));
    }

    #[test]
    fn while_recording_the_recorded_device_is_chosen() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        // Recording the ezcap that followed the preview, which has moved to the C920.
        let shown = rows(&device_rows(
            &list,
            Some(&cam.id),
            Some(&card.id),
            false,
            &Settings::default(),
        ));
        assert_eq!((shown[0].2, shown[1].2), (false, true));
        assert_eq!((shown[0].3, shown[1].3), (true, false));
    }

    fn nvidia_table() -> Vec<record::encoders::Encoder> {
        use record::encoders::{Codec, Encoder, Vendor};
        vec![
            Encoder::new(Codec::H264, "nvh264enc", Vendor::Nvidia),
            Encoder::new(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
        ]
    }

    fn input_source(name: &str) -> AudioSource {
        AudioSource {
            kind: AudioSourceKind::Input,
            id: name.into(),
            name: name.into(),
            volume: 100,
        }
    }

    #[test]
    fn quality_shows_the_previews_device_locked_and_another_with_its_record_choices() {
        let (cam, card) = (c920(), ezcap());
        let mut settings = Settings::default();
        settings.touch_device(&card.id, &card.base_name).mode = "1280x720@60".into();
        {
            let cam_choices = settings.touch_device(&cam.id, &cam.base_name);
            cam_choices.mode = "auto-max-fps".into();
            cam_choices.record_mode = "1920x1080@30".into();
            cam_choices.record_range = settings::ColorRange::Limited;
        }
        // The preview's device: the preview's mode and range.
        let quality = device_quality(&card, true, &settings);
        let QualitySource::Device { preview, mode, .. } = &quality.source else {
            panic!("a device: {quality:?}");
        };
        assert!(*preview);
        assert_eq!(quality.color.range, capture::RangeChoice::Auto);
        let current = quality.modes.iter().find(|i| i.current).expect("a current mode");
        assert_eq!(current.text, preview::Label::Plain("1280 × 720".into()));
        assert_eq!(mode.as_ref().map(|m| (m.width, m.height)), Some((1280, 720)));
        // Another device: its record mode and range, not the preview's choice.
        let quality = device_quality(&cam, false, &settings);
        let QualitySource::Device { preview, id, mode, .. } = &quality.source else {
            panic!("a device: {quality:?}");
        };
        assert!(!*preview);
        assert_eq!(id, &cam.id);
        assert_eq!(quality.color.range, capture::RangeChoice::Limited);
        assert_eq!(mode.as_ref().map(|m| (m.width, m.height)), Some((1920, 1080)));
    }

    #[test]
    fn quality_shows_and_saves_one_standard_for_the_device() {
        let cam = c920();
        let mut settings = Settings::default();
        let rows = |settings: &Settings, previews| {
            quality_rows(
                device_quality(&cam, previews, settings),
                &settings.recording,
                (1920, 1080, 30),
                &nvidia_table(),
            )
        };
        let mut outs = Vec::new();
        let shown = rows(&settings, false);
        apply_quality(&mut outs, &shown, QualityUi::Standard(1), &mut settings);
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Save(Edit::Standard { id, standard: capture::StandardChoice::Bt601, .. })
            ] if *id == cam.id
        ));
        // One value, whether the preview shows the device or not; the ranges stay.
        for previews in [false, true] {
            let color = device_quality(&cam, previews, &settings).color;
            assert_eq!(color.standard, capture::StandardChoice::Bt601);
            assert_eq!(color.range, capture::RangeChoice::Auto);
        }
        // The live holds it: the standard is locked, the recording's own range is not.
        let mut facts = Facts::default();
        assert!(!live_holds(&facts, &cam.id));
        facts.device_source.live = Some(crate::features::device_source::logic::Hold {
            id: cam.id.clone(),
            waiting: None,
            missing: false,
            native: crate::features::live::logic::Native { height: 1080, fps: 30 },
        });
        assert!(!live_holds(&facts, "another"));
        let held = SourceQuality {
            streamed: live_holds(&facts, &cam.id),
            ..device_quality(&cam, false, &settings)
        };
        let shown = quality_rows(held, &settings.recording, (1920, 1080, 30), &nvidia_table());
        outs.clear();
        apply_quality(&mut outs, &shown, QualityUi::Standard(2), &mut settings);
        assert!(outs.is_empty());
        apply_quality(&mut outs, &shown, QualityUi::Range(1), &mut settings);
        assert!(matches!(outs.as_slice(), [Out::Save(Edit::RecordRange { .. })]));
        // The preview's device is locked here.
        let shown = rows(&settings, true);
        outs.clear();
        apply_quality(&mut outs, &shown, QualityUi::Standard(2), &mut settings);
        assert!(outs.is_empty());
    }

    #[test]
    fn quality_rows_offer_the_steps_below_native_and_follow_the_choices() {
        let mut r = Recording {
            resolution: Some(1080),
            fps: Some(60),
            ..Recording::default()
        };
        let screen = SourceQuality::from(QualitySource::Screen {
            name: ShownName::Given("27G2G4".into()),
            width: 2560,
            height: 1440,
            fps: 144,
        });
        let rows = quality_rows(screen.clone(), &r, (1920, 1080, 60), &nvidia_table());
        assert_eq!(rows.resolutions, [None, Some(1080), Some(720)]);
        assert_eq!(rows.resolution, 1);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        assert_eq!(rows.rate, 2);
        // H.264 by default, the table's entry; automatic: 12 Mbit/s for 1080p60, with the Mix and
        // System.
        assert_eq!((record_rows(&rows).1, rows.auto, rows.kbps), (0, true, 12_000));
        assert_eq!(record_rows(&rows).2, 5.5);
        // HEVC: 8.5 Mbit/s.
        r.codec = settings::RecordCodec::Hevc;
        let rows = quality_rows(screen.clone(), &r, (1920, 1080, 60), &nvidia_table());
        assert_eq!((record_rows(&rows).1, rows.kbps), (1, 8_500));
        // AV1 is not in the table: H.264 shows (recording::encoder).
        r.codec = settings::RecordCodec::Av1;
        assert_eq!(
            record_rows(&quality_rows(screen.clone(), &r, (1920, 1080, 60), &nvidia_table())).1,
            0
        );
        // A manual bitrate and the story's tracks (Mix, System, the card): 8 Mbit/s → 3.8 GB.
        r.bitrate = Some(8);
        r.sources = vec![input_source("HDMI")];
        let rows = quality_rows(screen, &r, (1920, 1080, 60), &nvidia_table());
        assert_eq!((rows.auto, rows.kbps, record_rows(&rows).2), (false, 8_000, 3.8));
        // A source of unknown size offers every step.
        let portal = SourceQuality::from(QualitySource::Screen {
            name: ShownName::Screen,
            width: 0,
            height: 0,
            fps: 0,
        });
        let rows = quality_rows(portal, &Recording::default(), (1920, 1080, 60), &nvidia_table());
        assert_eq!(rows.resolutions, [None, Some(1440), Some(1080), Some(720)]);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        // A device has neither.
        let rows = quality_rows(QualitySource::None.into(), &Recording::default(), (1920, 1080, 60), &[]);
        assert_eq!(
            (rows.resolutions.len(), rows.rates.len(), record_rows(&rows).0.len()),
            (1, 1, 0)
        );
    }

    #[test]
    fn the_size_warned_of_is_the_size_made() {
        let screen = |width, height| platform::capture::Screen {
            path: "wide".into(),
            model: "Wide".into(),
            left: 0,
            top: 0,
            width,
            height,
            refresh_hz: 60,
            handle: 1,
        };
        let table = nvidia_table();
        for (width, height) in [(5120, 1440), (7680, 2160), (3840, 2160), (4319, 7680)] {
            for codec in [settings::RecordCodec::H264, settings::RecordCodec::Hevc] {
                for resolution in [None, Some(1440), Some(1080)] {
                    let listed = Listed {
                        screens: vec![screen(width, height)],
                        ..Listed::default()
                    };
                    let mut settings = Settings::default();
                    settings.recording.source = settings::RecordSource::Screen;
                    settings.recording.screen = "wide".into();
                    settings.recording.codec = codec;
                    settings.recording.resolution = resolution;
                    let rows = Panel::default().quality_rows(&listed, &settings, &Facts::default(), &table);
                    let own = recording::screen_video(width, height, 60, record::pipeline::InputMemory::D3d12);
                    let plan = recording::plan(
                        &recording::StartFacts {
                            settings: &settings.recording,
                            folder: std::path::Path::new("D:/Videos"),
                            folder_ready: true,
                            free: None,
                            source: Some(recording::narrowed(own, resolution, None)),
                            encoders: &table,
                            now: record::name::LocalTime {
                                year: 2026,
                                month: 12,
                                day: 27,
                                hour: 20,
                                minute: 0,
                                second: 0,
                            },
                        },
                        |_| false,
                    )
                    .unwrap();
                    let case = format!("{width}x{height} {codec:?} {resolution:?}");
                    let made = plan.input_size.map(|_| (plan.width, plan.height));
                    assert_eq!(rows.reduced.map(|reduced| reduced.size), made, "{case}");
                    assert_eq!(rows.kbps, plan.bitrate_kbps, "{case}");
                }
            }
        }
    }

    #[test]
    fn a_screen_the_live_already_opened_is_warned_of_at_its_size() {
        use crate::features::screen_source::logic::{Hold, Target};
        let screen = platform::capture::Screen {
            path: "wide".into(),
            model: "Wide".into(),
            left: 0,
            top: 0,
            width: 5120,
            height: 1440,
            refresh_hz: 60,
            handle: 1,
        };
        let target = Target::Screen(crate::services::screens::Source::Monitor {
            path: screen.path.clone(),
            handle: 1,
        });
        let listed = Listed {
            screens: vec![screen],
            ..Listed::default()
        };
        let mut settings = Settings::default();
        settings.recording.source = settings::RecordSource::Screen;
        settings.recording.screen = "wide".into();
        let mut facts = Facts::default();
        let reduced = |facts: &Facts| {
            Panel::default()
                .quality_rows(&listed, &settings, facts, &nvidia_table())
                .reduced
                .map(|reduced| reduced.size)
        };
        assert_eq!(reduced(&facts), Some((4096, 1152)));
        // Opened by the live at 1080p, 3840 wide: joined as it is.
        facts.screen_source.live = Some(Hold::new(
            target,
            ShownName::Screen,
            (5120, 1440, 60),
            record::pipeline::InputMemory::D3d12,
            (Some(1080), None),
        ));
        assert_eq!(reduced(&facts), None);
    }

    #[test]
    fn a_screen_captured_at_about_60_is_warned_of_while_it_is_held_that_way() {
        use crate::features::screen_source::logic::{Hold, Target};
        let screen = platform::capture::Screen {
            path: "fast".into(),
            model: "Fast".into(),
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            refresh_hz: 144,
            handle: 1,
        };
        let target = Target::Screen(crate::services::screens::Source::Monitor {
            path: screen.path.clone(),
            handle: 1,
        });
        let listed = Listed {
            screens: vec![screen],
            capped: true,
            ..Listed::default()
        };
        let mut settings = Settings::default();
        settings.recording.source = settings::RecordSource::Screen;
        settings.recording.screen = "fast".into();
        let capped = |settings: &Settings, facts: &Facts| {
            Panel::default()
                .quality_rows(&listed, settings, facts, &nvidia_table())
                .capped
        };
        let mut facts = Facts::default();
        assert!(!capped(&settings, &facts), "its first way is not capped");
        let mut hold = Hold::new(
            target,
            ShownName::Screen,
            (1920, 1080, 144),
            record::pipeline::InputMemory::D3d12,
            (None, None),
        );
        facts.screen_source.live = Some(hold.clone());
        assert!(!capped(&settings, &facts));
        hold.capped = true;
        facts.screen_source.live = Some(hold);
        assert!(capped(&settings, &facts), "also held by the live");
        settings.recording.fps = Some(60);
        assert!(!capped(&settings, &facts), "no more than 60 chosen");
    }

    #[test]
    fn a_window_is_warned_of_as_soon_as_it_is_chosen_where_windows_caps_it() {
        let window = platform::capture::Window {
            handle: 7,
            process_id: 1,
            app: "game".into(),
            title: "Game".into(),
            icon: None,
            width: 1280,
            height: 720,
            minimized: false,
            screen: 1,
        };
        let choice = VideoChoice::Window(window);
        let facts = Facts::default();
        assert!(source::capped(&choice, true, &facts));
        assert!(!source::capped(&choice, false, &facts), "Windows 11 24H2 and later");
        assert!(!source::capped(&VideoChoice::Device, true, &facts));
        assert!(!source::capped(&VideoChoice::Portal, true, &facts));
    }

    #[test]
    fn the_estimate_matches_the_long_blocks_recording() {
        // SC-005: T055's long block, 1080p60 H.264 automatic, tracks Mix, System and the card:
        // 973 307 748 bytes in 600.4 s. The estimate must be within ±15 %.
        let r = Recording {
            sources: vec![input_source("HDMI (ezcap Live GAMER ULTRA)")],
            ..Recording::default()
        };
        assert_eq!(audio_track_count(&r), 3);
        let rows = quality_rows(QualitySource::None.into(), &r, (1920, 1080, 60), &nvidia_table());
        let estimated = record_rows(&rows).2 * 1e9 * 600.4 / 3600.0;
        let actual = 973_307_748.0;
        let off = (actual - estimated) / estimated;
        assert!(
            off.abs() <= 0.15,
            "estimate {estimated:.0} bytes, file {actual}, off {:+.1} %",
            off * 100.0
        );
    }

    #[test]
    fn the_track_count_is_the_mix_and_each_source() {
        assert_eq!(audio_track_count(&Recording::default()), 2);
        let silent = Recording {
            system: false,
            ..Recording::default()
        };
        assert_eq!(audio_track_count(&silent), 0);
        let one = Recording {
            system: false,
            sources: vec![input_source("Mic")],
            ..Recording::default()
        };
        assert_eq!(audio_track_count(&one), 2);
    }

    #[test]
    fn the_typed_bitrate_is_a_whole_number_within_its_range() {
        assert_eq!(
            crate::panels::quality::typed_mbps("8", settings::RECORD_BITRATE_MBPS),
            Some(8)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps(" 12 ", settings::RECORD_BITRATE_MBPS),
            Some(12)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("8,6", settings::RECORD_BITRATE_MBPS),
            Some(9)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("8.4", settings::RECORD_BITRATE_MBPS),
            Some(8)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("0", settings::RECORD_BITRATE_MBPS),
            Some(1)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("-5", settings::RECORD_BITRATE_MBPS),
            Some(1)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("400", settings::RECORD_BITRATE_MBPS),
            Some(150)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("", settings::RECORD_BITRATE_MBPS),
            None
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("fast", settings::RECORD_BITRATE_MBPS),
            None
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("inf", settings::RECORD_BITRATE_MBPS),
            None
        );
        assert_eq!(manual_from_auto(12_000), 12);
        assert_eq!(manual_from_auto(8_500), 9);
        assert_eq!(manual_from_auto(200_000), 150);
        assert_eq!(mbps_text(12_000), "12");
        assert_eq!(mbps_text(8_500), "8.5");
    }

    #[test]
    fn no_devices_no_rows() {
        assert!(device_rows(&[], None, None, false, &Settings::default()).is_empty());
    }

    #[test]
    fn picking_the_previews_device_follows_the_preview() {
        assert_eq!(panels::device_choice("ezcap", Some("ezcap")), "");
        assert_eq!(panels::device_choice("c920", Some("ezcap")), "c920");
        assert_eq!(panels::device_choice("c920", None), "c920");
    }

    #[test]
    fn a_window_picked_in_this_run_unchecks_the_device() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), None, true, &Settings::default()));
        assert!(shown.iter().all(|r| !r.2));
        // The Preview tag stays.
        assert!(shown[1].3);
        // Recording a device: the recorded one is checked whatever was picked.
        let shown = rows(&device_rows(
            &list,
            Some(&card.id),
            Some(&cam.id),
            true,
            &Settings::default(),
        ));
        assert!(shown[0].2);
    }
}
