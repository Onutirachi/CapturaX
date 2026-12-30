//! The Stream panel's decisions (direct link FR-003, FR-007 to FR-010; code structure T038): what
//! its Devices tab, Audio category and Quality category show, built from the facts, the settings
//! and what the executor lists, without Slint; the rows last shown, whose picks index them; the
//! window picked in this run with its Audio list (FR-007, FR-009). Nothing locks during a live
//! (FR-006): every choice is an [`Edit`] saved at once, and Apply decides when it reaches a live
//! that runs; a volume reaches it at once. What both panels share is in app/src/panels/.

use capture::Device;
use platform::PathAnswer;
use settings::{AudioSourceKind, Live, Recording, Settings};

use super::{Command, Edit, Mixed};
use crate::core::{Apply as _, Facts, Note, Out};
use crate::features::preview::logic as preview;
use crate::features::recording::logic::{self as recording, AppTarget, ShownName, VideoChoice};
use crate::features::source_tabs::logic::Pick;
use crate::panels::audio::{self, AppChoice, AudioRows, AudioUi, InputChoice, KnownApp, WindowAudio};
use crate::panels::quality::{PanelRows, QualityRows, QualitySource, QualityUi, Reduced};
use crate::panels::source;
use crate::panels::{self, DeviceRow, Panel as PanelKind};
use crate::services::screens::Consumer;

type Outs = Vec<Out<Command, Edit>>;

/// A part of the panel to show again when it changed: the Devices tab, the Audio category, the
/// Quality category. Each shows Quality again too (its source follows them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Devices,
    Audio,
    Quality,
}

/// The session the capture hub has open for the live's device, read by the executor: the mode it
/// runs in and whether the live alone holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub id: String,
    pub mode: capture::Mode,
    pub alone: bool,
}

/// What the executor lists for the Quality category while it shows: the screens, the windows
/// (while a window is picked), whether the portal can cast (while the source is a screen and it is
/// the portal's system), and the session open for the live's device.
#[derive(Debug, Clone, Default)]
pub struct Listed {
    pub screens: Vec<platform::capture::Screen>,
    pub windows: Vec<platform::capture::Window>,
    pub portal: bool,
    pub device: Option<Opened>,
    /// Windows gives about 60 frames a second at most of a window (`platform::capture::rate_capped`).
    pub capped: bool,
}

/// The Stream panel: the rows last shown and the window picked in this run.
#[derive(Debug, Default)]
pub struct Panel {
    devices: Option<Vec<DeviceRow>>,
    audio: Option<AudioRows>,
    quality: Option<QualityRows>,
    /// Windows caps every window here, which Quality warns of ([`Listed::capped`], as last listed).
    warns_windows: bool,
    /// The window picked for the live in this run, never saved (FR-007, recording FR-014).
    pub window: Option<u64>,
    /// The Audio list while that window is picked (FR-009, recording FR-018a): its app alone at
    /// first; never saved.
    pub window_audio: Option<WindowAudio>,
}

/// Applies `edit` to the settings this event sees and saves it: what is shown next in the same
/// event reads the change, as the router applies it before the next event.
fn save(outs: &mut Outs, settings: &mut Settings, edit: Edit) {
    edit.apply(settings);
    outs.push(Out::Save(edit));
}

/// The live settings with `change` made, saved.
fn save_live(outs: &mut Outs, settings: &mut Settings, change: impl FnOnce(&mut Live)) {
    let mut live = settings.live.clone();
    change(&mut live);
    save(outs, settings, Edit::Live(Box::new(live)));
}

impl Panel {
    /// Forgets the rows shown, so the next show shows them even if unchanged (a select marks the
    /// row picked itself, which the choices may not follow; the language changed).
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
        let rows = quality_rows(QualitySource::None, &Live::default(), None);
        self.quality = Some(QualityRows {
            reduced: Some(reduced),
            ..rows
        });
    }

    /// Shows `part` again when it changed: the Devices rows at once, the Audio list and Quality
    /// once the executor listed what they need. The first time the preview plays an input with its
    /// device, that input joins the Audio list (US1 #1).
    pub fn show(&mut self, part: Part, settings: &mut Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        match part {
            Part::Devices => outs.extend(self.show_devices(settings, facts)),
            Part::Audio => {
                let paired = facts.preview_audio.preview_input();
                if !settings.live.paired_added && paired.is_some() {
                    let mut live = settings.live.clone();
                    if add_paired(&mut live, paired, &inputs(facts)) {
                        log::info!("live: the preview's input {paired:?} joins the Audio list");
                        save(&mut outs, settings, Edit::Live(Box::new(live)));
                    }
                }
                let view = audio_view(settings, self.window_audio.as_ref());
                outs.push(Out::Do(Command::ListAudio(Box::new(view))));
            }
            Part::Quality => {}
        }
        outs.push(Out::Do(Command::ListScreens {
            windows: self.window.is_some(),
            portal: settings.live.source == settings::RecordSource::Screen,
            device: live_device(settings, facts).map(|device| device.id.clone()),
        }));
        outs
    }

    fn show_devices(&mut self, settings: &Settings, facts: &Facts) -> Outs {
        let preview = &facts.preview;
        let rows = device_rows(
            preview.devices(),
            preview.previews_device(),
            self.window.is_some(),
            settings,
        );
        if self.devices.as_ref() == Some(&rows) {
            return Vec::new();
        }
        self.devices = Some(rows.clone());
        vec![Out::Do(Command::ShowDevices(rows))]
    }

    /// The executor listed the known apps of the live's list (`stale`: an icon changed; `app_sound`:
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
        let rows = audio_rows(&inputs(facts), known, settings, self.window_audio.as_ref())
            .with_app_sound(app_sound && !facts.preview_audio.no_sound());
        if self.audio.as_ref() == Some(&rows) {
            return Vec::new();
        }
        self.audio = Some(rows.clone());
        vec![Out::Do(Command::ShowAudio(rows))]
    }

    /// The executor listed the screens, the windows and the device's session (None: Quality does
    /// not show): its rows, shown when they changed.
    pub fn screens(&mut self, listed: Option<&Listed>, settings: &Settings, facts: &Facts) -> Outs {
        let Some(listed) = listed else {
            self.quality = None;
            return Vec::new();
        };
        self.warns_windows = listed.capped;
        let source = self.quality_source(listed, settings, facts);
        let reduced = facts.recording.live_encoder.as_ref().and_then(|encoder| {
            let chosen = self.output(&source, listed, settings, facts)?;
            Reduced::of(chosen, encoder, true)
        });
        let choice = recording::video_choice(
            &settings.live,
            &listed.screens,
            self.window,
            &listed.windows,
            listed.portal,
        );
        let capped = choice.is_some_and(|choice| source::capped(&choice, listed.capped, facts));
        let rows = quality_rows(source, &settings.live, reduced).with_cap(capped);
        if self.quality.as_ref() == Some(&rows) {
            return Vec::new();
        }
        self.quality = Some(rows.clone());
        vec![Out::Do(Command::ShowQuality(rows))]
    }

    /// What the live would stream (FR-010): the device with the mode its first items give (the
    /// preview's device as it runs, with the Preview tag; another as a session runs it, else its
    /// largest mode, also while only the live holds it: Apply opens it again, FR-006), or a screen
    /// or window with its own size and rate (T048).
    fn quality_source(&self, listed: &Listed, settings: &Settings, facts: &Facts) -> QualitySource {
        let screens = &listed.screens;
        let choice = recording::video_choice(&settings.live, screens, self.window, &listed.windows, listed.portal);
        match choice {
            Some(VideoChoice::Device) => {
                device_source(settings, facts, listed.device.as_ref()).unwrap_or(QualitySource::None)
            }
            Some(VideoChoice::Screen(screen)) => QualitySource::Screen {
                name: screens
                    .iter()
                    .position(|s| s.path == screen.path)
                    .and_then(|i| recording::screen_names(screens).into_iter().nth(i))
                    .unwrap_or(ShownName::Screen),
                width: screen.width,
                height: screen.height,
                fps: screen.refresh_hz,
            },
            Some(VideoChoice::Window(window)) => QualitySource::Screen {
                name: recording::window_name(&window),
                width: window.width,
                height: window.height,
                fps: recording::window_fps(&window, screens),
            },
            Some(VideoChoice::Portal) => {
                let (name, (width, height)) = facts
                    .source_tabs
                    .get(PanelKind::Stream)
                    .source
                    .clone()
                    .unwrap_or((ShownName::Screen, (0, 0)));
                QualitySource::Screen {
                    name,
                    width,
                    height,
                    fps: 0,
                }
            }
            None => QualitySource::None,
        }
    }

    /// The size the live would make of `source` before the encoder's limit, as Go live does: from
    /// the mode a device would open in, or the session a recording already opened. None while the
    /// source's size is not known.
    fn output(
        &self,
        source: &QualitySource,
        listed: &Listed,
        settings: &Settings,
        facts: &Facts,
    ) -> Option<(u32, u32)> {
        let live = &settings.live;
        let (width, height) = match source {
            QualitySource::Device { mode, preview, .. } => {
                let shared = listed.device.as_ref().is_some_and(|opened| !opened.alone);
                let opens = (!preview && !shared)
                    .then(|| super::open_mode(live_device(settings, facts)?, live.resolution, live.fps))
                    .flatten();
                let mode = opens.or_else(|| mode.clone())?;
                (mode.width, mode.height)
            }
            QualitySource::Screen { width, height, .. } => {
                let screens = &listed.screens;
                recording::video_choice(live, screens, self.window, &listed.windows, listed.portal)
                    .and_then(|choice| source::shared_size(Consumer::Live, &choice, screens, live.title_bar, facts))
                    .unwrap_or((*width, *height))
            }
            QualitySource::None => return None,
        };
        if width == 0 || height == 0 {
            return None;
        }
        let own = recording::screen_video(width, height, 0, record::pipeline::InputMemory::System);
        let out = recording::narrowed(own, live.resolution, None);
        Some((out.width, out.height))
    }

    /// A screen, a device or the portal's cast chosen: the window picked before is dropped, and
    /// the saved Audio list shows again (FR-009, recording FR-018a).
    fn drop_window(&mut self, settings: &mut Settings, facts: &Facts) -> Outs {
        self.window = None;
        let mut outs = Vec::new();
        if self.window_audio.take().is_some() {
            outs.extend(self.show(Part::Audio, settings, facts));
        }
        outs
    }

    /// A device picked in the Devices tab (by its row last shown): saved as the live's source, the
    /// preview's device as empty so the live follows the preview's device (FR-007).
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
        save_live(&mut outs, settings, |l| {
            l.source = settings::RecordSource::Device;
            l.device = device;
        });
        outs.extend(self.show(Part::Devices, settings, facts));
        outs.push(Out::Tell(Note::LiveSourceChosen));
        outs
    }

    /// A pick in the panel's source tab becomes the live's source (`name`: the name the app
    /// watcher gives a picked window's app).
    pub fn picked(&mut self, pick: Pick, name: Option<&str>, settings: &mut Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        match pick {
            // A screen: saved, a window picked before dropped (FR-007).
            Pick::Screen(path) => {
                outs.extend(self.drop_window(settings, facts));
                save_live(&mut outs, settings, |l| {
                    l.source = settings::RecordSource::Screen;
                    l.screen = path;
                });
            }
            // A window: the live's source for this run, never saved; the saved choice becomes the
            // device, so the next run starts on it (FR-007, as recording FR-014). The Audio list
            // becomes the window's app alone, unsaved; another window starts again from its own
            // app (FR-009, recording FR-018a).
            Pick::Window { handle, app } => {
                let same = self.window == Some(handle);
                self.window = Some(handle);
                save_live(&mut outs, settings, |l| l.source = settings::RecordSource::Device);
                if !same {
                    let view = audio_view(settings, None);
                    self.window_audio = audio::window_audio(&view, &app, name);
                    outs.extend(self.show(Part::Audio, settings, facts));
                }
            }
            // The panel's portal source: saved as `source = "screen"`, a window picked in this run
            // forgotten.
            Pick::Cast => {
                outs.extend(self.drop_window(settings, facts));
                save_live(&mut outs, settings, |l| l.source = settings::RecordSource::Screen);
            }
        }
        outs.push(Out::Tell(Note::LiveSourceChosen));
        outs.extend(self.show(Part::Devices, settings, facts));
        outs
    }

    /// The Screens and Windows tabs' Title bar switch, saved (never locked; a live that runs keeps
    /// its session until Apply, FR-006); the switch shows the saved value.
    pub fn title_bar(&mut self, on: bool, settings: &mut Settings) -> Outs {
        let mut outs = Vec::new();
        save_live(&mut outs, settings, |l| l.title_bar = on);
        outs.push(Out::Do(Command::ShowTitleBar(settings.live.title_bar)));
        outs
    }

    /// The panel's category, opened next time (FR-003): saved; Quality shows when it is picked.
    pub fn category(&mut self, category: settings::LiveCategory, settings: &mut Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        save_live(&mut outs, settings, |l| l.category = category);
        outs.extend(self.show(Part::Quality, settings, facts));
        outs
    }

    /// A notice's button for the source (FR-033): the panel opens on Source with the devices lit,
    /// saved as a pick.
    pub fn source_asked(&mut self, settings: &mut Settings) -> Outs {
        let mut outs = Vec::new();
        save_live(&mut outs, settings, |l| l.category = settings::LiveCategory::Source);
        outs.push(Out::Do(Command::ShowSource));
        outs
    }

    /// What the Audio category asked (FR-009): saved in `[live]` at once, or while a window is
    /// picked made to its own list. A volume also reaches a running live at once, when its source
    /// is in the mix (`mixed`, D8); the rest waits for Apply. Any edit of the list counts as the
    /// user's: the paired input is not added by itself after. A moved row moves in the shown list
    /// first (FR-009 of code structure: the callback only tells it).
    pub fn audio(&mut self, ui: AudioUi, mixed: &[Mixed], settings: &mut Settings, facts: &Facts) -> Outs {
        let mut outs = Vec::new();
        match ui {
            AudioUi::System(on) => self.edit_audio(&mut outs, settings, false, |r| r.system = on),
            AudioUi::SystemVolume(volume) => {
                let volume = volume.min(100);
                self.edit_audio(&mut outs, settings, false, |r| r.system_volume = volume);
                outs.extend(volume_command(mixed, Mixed::System, volume));
            }
            AudioUi::Volume(index, volume) => {
                let volume = volume.min(100);
                let mut source = None;
                self.edit_audio(&mut outs, settings, false, |r| {
                    if let Some(s) = r.sources.get_mut(index) {
                        s.volume = volume;
                        source = Some(Mixed::Source(s.kind, s.id.clone()));
                    }
                });
                if let Some(source) = source {
                    outs.extend(volume_command(mixed, source, volume));
                }
            }
            AudioUi::Remove(index) => self.edit_audio(&mut outs, settings, true, |r| {
                audio::remove_source(r, index);
            }),
            AudioUi::Move(from, to) => {
                outs.push(Out::Do(Command::MoveShown { from, to }));
                self.edit_audio(&mut outs, settings, false, |r| {
                    audio::move_source(r, from, to);
                });
            }
            AudioUi::AddInput(index) => {
                let Some(row) = self.audio.as_ref().and_then(|rows| rows.inputs.get(index)) else {
                    return outs;
                };
                let (input, listed) = (row.input.clone(), row.listed);
                self.edit_audio(&mut outs, settings, true, |r| {
                    if listed {
                        audio::remove_listed(r, AudioSourceKind::Input, &input.id);
                    } else {
                        audio::add_input(r, &input);
                    }
                });
            }
            AudioUi::AddApp(index) => {
                let Some(row) = self.audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return outs;
                };
                let (app, listed) = (row.app.clone(), row.own_track);
                self.edit_audio(&mut outs, settings, true, |r| {
                    if listed {
                        audio::remove_listed(r, AudioSourceKind::App, &app.key);
                    } else {
                        audio::add_app(r, &app);
                    }
                });
            }
            AudioUi::TypedApp(text) => outs.push(Out::Do(Command::ResolveApp {
                text,
                target: AppTarget::Add,
            })),
            AudioUi::InSystem(index, on) => {
                let Some(row) = self.audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return outs;
                };
                let key = row.app.key.clone();
                self.edit_audio(&mut outs, settings, false, |r| {
                    audio::set_in_system(r, &key, on);
                });
            }
            AudioUi::ExcludedApp(text) => outs.push(Out::Do(Command::ResolveApp {
                text,
                target: AppTarget::Exclude,
            })),
            AudioUi::Browse => outs.push(Out::Do(Command::Browse)),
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
        }
        outs.extend(self.show(Part::Audio, settings, facts));
        outs
    }

    /// The executor named a typed or picked executable: Choose apps excludes it, Add app adds it.
    pub fn app_resolved(
        &mut self,
        app: Option<&AppChoice>,
        exclude: bool,
        settings: &mut Settings,
        facts: &Facts,
    ) -> Outs {
        let mut outs = Vec::new();
        if let Some(app) = app {
            self.edit_audio(&mut outs, settings, !exclude, |r| {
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

    /// An Audio change made on the live's list ([`edit_audio`]): saved in `[live]`, or while a
    /// window is picked made to its own list; the known apps saved when they changed. `listed`: the
    /// user edited the saved list, so the paired input is not added by itself after (US1 #1).
    fn edit_audio(
        &mut self,
        outs: &mut Outs,
        settings: &mut Settings,
        listed: bool,
        edit: impl FnOnce(&mut Recording),
    ) {
        let mut changed = settings.clone();
        let saved_list = self.window_audio.is_none();
        edit_audio(&mut changed, self.window_audio.as_mut(), edit);
        if listed && saved_list {
            changed.live.paired_added = true;
        }
        save(outs, settings, Edit::Live(Box::new(changed.live)));
        if changed.recording.apps != settings.recording.apps {
            save(outs, settings, Edit::KnownApps(changed.recording.apps));
        }
    }

    /// A choice in the Quality category (by the rows last shown), saved at once (nothing locks
    /// during a live, FR-006; it reaches a running live at Apply, US4); the rows show again (a
    /// select marks the row picked itself).
    pub fn quality(&mut self, ui: QualityUi, settings: &mut Settings, facts: &Facts) -> Outs {
        let Some(rows) = self.quality.take() else {
            return Vec::new();
        };
        let mut outs = Vec::new();
        match ui {
            // The source's item (None) or a lower one.
            QualityUi::Resolution(index) => {
                let height = rows.resolutions.get(index).copied().flatten();
                save_live(&mut outs, settings, |l| l.resolution = height);
            }
            QualityUi::Fps(index) => {
                let fps = rows.rates.get(index).copied().flatten();
                save_live(&mut outs, settings, |l| l.fps = fps);
            }
            QualityUi::Auto(on) => {
                // Off: the field starts from the automatic value, kept within 1–50.
                let mbps = (!on).then(|| rows.kbps.div_ceil(1000).clamp(1, 50));
                save_live(&mut outs, settings, |l| l.bitrate = mbps);
            }
            QualityUi::Mbps(text) => {
                if let Some(mbps) =
                    panels::quality::typed_mbps(&text, settings::LIVE_BITRATE_MBPS).filter(|_| !rows.auto)
                {
                    save_live(&mut outs, settings, |l| l.bitrate = Some(mbps));
                }
            }
            // The Record panel's only: the Stream panel has no Mode, color choices or Codec.
            QualityUi::Mode(_) | QualityUi::Range(_) | QualityUi::Standard(_) | QualityUi::Codec(_) => {
                self.quality = Some(rows);
                return Vec::new();
            }
        }
        outs.extend(self.show(Part::Quality, settings, facts));
        outs
    }
}

/// The input's volume for the running live, when its source is in the mix (FR-009, D8): the
/// executor applies it and answers `VolumeApplied`.
fn volume_command(mixed: &[Mixed], source: Mixed, volume: u8) -> Option<Out<Command, Edit>> {
    let index = mix_index(mixed, &source)?;
    Some(Out::Do(Command::Volume {
        mixed: source,
        index,
        volume,
    }))
}

/// The inputs of the computer now, for the Audio list (none without sound).
fn inputs(facts: &Facts) -> Vec<InputChoice> {
    facts
        .preview_audio
        .inputs()
        .iter()
        .map(|e| InputChoice {
            id: e.id.clone(),
            name: e.name.clone(),
        })
        .collect()
}

/// The device the live takes: the chosen one, or the preview's while `live.device` is empty;
/// None when it is not listed.
fn live_device<'a>(settings: &Settings, facts: &'a Facts) -> Option<&'a Device> {
    let preview = &facts.preview;
    if settings.live.device.is_empty() {
        preview.device().or_else(|| preview.resting_device())
    } else {
        capture::device::find(&settings.live.device, preview.devices())
    }
}

/// The live's device as Quality shows it (FR-010), `opened` the hub's session for it: the
/// preview's device in the mode it runs or would open in, with the Preview tag; another in the
/// mode a session shared with others runs it in, else its largest mode.
fn device_source(settings: &Settings, facts: &Facts, opened: Option<&Opened>) -> Option<QualitySource> {
    let device = live_device(settings, facts)?;
    let previews = settings.live.device.is_empty() || facts.preview.previews_device() == Some(device.id.as_str());
    let opened = opened.filter(|opened| opened.id == device.id);
    let mode = match opened {
        Some(opened) if previews || !opened.alone => opened.mode.clone(),
        _ if previews => {
            let stored = settings.device(&device.id).map(|c| c.mode.as_str());
            preview::mode_to_open(device, stored)?
        }
        _ => {
            let open = super::open_mode(device, settings.live.resolution, settings.live.fps)?;
            largest_mode(device).cloned().unwrap_or(open)
        }
    };
    Some(QualitySource::Device {
        id: device.id.clone(),
        name: device.name.clone(),
        preview: previews,
        mode: Some(mode),
    })
}

/// The **Devices** tab's rows (FR-007): every listed device with the mode the live would open it
/// in, the preview's stored mode (the preview's device runs in it, FR-008; another device opens
/// in it for the live). The chosen device is `live.device`, or the preview's device when that is
/// empty; none while a screen is the live's source, a window is picked in this run (`window_picked`)
/// or the chosen device is not listed. Nothing locks during a live (FR-006).
pub fn device_rows(
    devices: &[Device],
    preview: Option<&str>,
    window_picked: bool,
    settings: &Settings,
) -> Vec<DeviceRow> {
    let chosen = if window_picked {
        None
    } else {
        panels::chosen_device(settings.live.source, &settings.live.device, preview)
    };
    panels::device_rows(devices, preview, chosen, |device, _| {
        settings.device(&device.id).map(|choices| choices.mode.as_str())
    })
}

/// The live's Audio list read as recording settings, so the Record panel's helpers serve it
/// (FR-009: the Record panel's list, the live's own): System, its volume and the sources the
/// live's, or the picked window's while one is (recording FR-018a); Choose apps' exclusions
/// `live.exclude`; the known apps `[[recording.apps]]`, one list for both panels.
pub fn audio_view(settings: &Settings, window: Option<&WindowAudio>) -> Recording {
    let live = &settings.live;
    let view = Recording {
        system: live.system,
        system_volume: live.system_volume,
        exclude: live.exclude.clone(),
        sources: live.sources.clone(),
        apps: settings.recording.apps.clone(),
        ..Recording::default()
    };
    audio::audio_in_effect(&view, window)
}

/// Applies an Audio change made on [`audio_view`]: System, its volume and the sources go to
/// `[live]`, or to the window's list while one is picked (never saved); the exclusions to
/// `live.exclude`; the known apps to `recording.apps`.
pub fn edit_audio(settings: &mut Settings, window: Option<&mut WindowAudio>, edit: impl FnOnce(&mut Recording)) {
    let mut view = audio_view(settings, window.as_deref());
    edit(&mut view);
    match window {
        Some(window) => {
            window.system = view.system;
            window.system_volume = view.system_volume;
            window.sources = view.sources;
        }
        None => {
            settings.live.system = view.system;
            settings.live.system_volume = view.system_volume;
            settings.live.sources = view.sources;
        }
    }
    settings.live.exclude = view.exclude;
    settings.recording.apps = view.apps;
}

/// The live settings in effect: the saved ones, with the window's list in place of System and
/// the sources while a window is picked (FR-009, recording FR-018a).
pub fn live_in_effect(live: &Live, window: Option<&WindowAudio>) -> Live {
    let mut live = live.clone();
    if let Some(window) = window {
        live.system = window.system;
        live.system_volume = window.system_volume;
        live.sources.clone_from(&window.sources);
    }
    live
}

/// The Audio category's rows (FR-009): the Record panel's ([`audio::list_rows`]) from
/// [`audio_view`]; the panel shows no Track column and no Mix (the live has one track, the mix of
/// every source), so the rows' tracks go unused.
pub fn audio_rows(
    inputs: &[InputChoice],
    known: &[KnownApp],
    settings: &Settings,
    window: Option<&WindowAudio>,
) -> AudioRows {
    audio::list_rows(inputs, known, &audio_view(settings, window))
}

/// The first time (US1 #1): the input the preview plays with its device (`paired`, its name
/// among `inputs`) joins the list, once. Nothing happens without one; the list edited by the user
/// first sets `paired_added` too. True when `live` changed.
pub fn add_paired(live: &mut Live, paired: Option<&str>, inputs: &[InputChoice]) -> bool {
    if live.paired_added {
        return false;
    }
    let Some(input) = paired.and_then(|id| inputs.iter().find(|input| input.id == id)) else {
        return false;
    };
    audio::push_input(&mut live.sources, &input.id, &input.name);
    live.paired_added = true;
    true
}

/// The index in the live's mix of `source`, from the sources the running pipeline was built with;
/// None when it is not in it (added since: it waits for Apply).
pub fn mix_index(mixed: &[Mixed], source: &Mixed) -> Option<usize> {
    mixed.iter().position(|mixed| mixed == source)
}

/// The Resolution items for a source `native` pixels tall: the source's (None) first, then each
/// of 1440, 1080, 720 and 480 below it; every one while the size is not known (0), as the
/// recording's.
pub fn live_heights(native: u32) -> Vec<Option<u32>> {
    std::iter::once(None)
        .chain(
            settings::LIVE_HEIGHTS
                .iter()
                .filter(|&&h| native == 0 || h < native)
                .map(|&h| Some(h)),
        )
        .collect()
}

/// The FPS items for a source at `native` frames a second: the source's (None) first, then each
/// of 120, 60 and 30 below it; every one while the rate is not known (0).
pub fn live_rates(native: u32) -> Vec<Option<u32>> {
    std::iter::once(None)
        .chain(
            settings::LIVE_FPS
                .iter()
                .filter(|&&f| native == 0 || f < native)
                .map(|&f| Some(f)),
        )
        .collect()
}

/// A device's largest mode: the tallest, then the fastest (what another device offers, FR-010), one only
/// for a choice by hand left out. The format it has now where it tells one: a camera of the older Windows
/// interface may refuse every other (compatibility FR-011, FR-012).
pub fn largest_mode(device: &Device) -> Option<&capture::Mode> {
    if let Some(now) = current_mode(device) {
        return Some(now);
    }
    capture::mode::for_automatic(&device.modes).into_iter().max_by(|a, b| {
        (a.height, a.width)
            .cmp(&(b.height, b.width))
            .then(a.fps_f64().total_cmp(&b.fps_f64()))
    })
}

/// The mode of the format `device` says it has now.
pub fn current_mode(device: &Device) -> Option<&capture::Mode> {
    let now = capture::mode::resolve(&capture::ModeChoice::AutoSource, &device.modes, device.signal)?;
    device.modes.iter().find(|mode| **mode == now)
}

/// A frame rate as the FPS items count it: rounded, at least 1.
pub fn whole_fps(mode: &capture::Mode) -> u32 {
    mode.fps_f64().round().max(1.0) as u32
}

/// What the live would stream and `[live]` as the Quality rows (FR-010): a device with the mode
/// its first items give, or a screen or window with its size and rate, Native first; the live's
/// **Resolution** and **FPS** never above the source, and the **Bitrate** with its "≈ X
/// Mbps/viewer". Without a source, or while a screen's size or rate is not known, the bitrate
/// counts 1080p60. `reduced`: the smaller size the live makes of these choices.
pub fn quality_rows(source: QualitySource, live: &Live, reduced: Option<Reduced>) -> QualityRows {
    let size = match &source {
        QualitySource::Device { mode: Some(mode), .. } => Some((mode.height, whole_fps(mode))),
        QualitySource::Screen { height, fps, .. } => Some((*height, *fps)),
        QualitySource::Device { mode: None, .. } | QualitySource::None => None,
    };
    let (resolutions, rates) = match size {
        Some((height, fps)) => (live_heights(height), live_rates(fps)),
        None => (Vec::new(), Vec::new()),
    };
    let (height, fps) = size.unwrap_or((1080, 60));
    let at = |items: &[Option<u32>], saved: Option<u32>| {
        saved
            .and_then(|v| items.iter().position(|&item| item == Some(v)))
            .unwrap_or(0)
    };
    let resolution = at(&resolutions, live.resolution);
    let rate = at(&rates, live.fps);
    let out_height = resolutions
        .get(resolution)
        .copied()
        .flatten()
        .unwrap_or(if height > 0 { height } else { 1080 });
    let out_height = reduced.map_or(out_height, |reduced| reduced.size.1);
    let out_fps = rates
        .get(rate)
        .copied()
        .flatten()
        .unwrap_or(if fps > 0 { fps } else { 60 });
    let kbps = match live.bitrate {
        Some(mbps) => mbps.saturating_mul(1000),
        None => record::bitrate::live_auto_kbps(out_height, out_fps),
    };
    QualityRows {
        source,
        resolutions,
        rates,
        resolution,
        rate,
        auto: live.bitrate.is_none(),
        kbps,
        reduced,
        capped: false,
        panel: PanelRows::Stream {
            per_viewer: record::bitrate::mbps_per_viewer(kbps),
        },
    }
}

#[cfg(test)]
mod tests;
