//! The recording's executor (recording T020; code structure T036): the `Recorder` built from the
//! plan with the number its events carry, the end of stream, the copies into plain MP4s under way
//! (FR-028), the encoder probe (research R4), the measurements Start needs, and the footer, the
//! dock and the bubble shown, and the Record panel ([`super::panel`]). Until the stats printer is shared with the live (T037), `App` prints
//! the `[record]` line from [`Io::running`].

use std::path::PathBuf;
use std::time::SystemTime;

use record::pipeline::{CopyHandle, Recorder};
use slint::Global as _;

use super::logic::{Command, Event, Measures, Shown};
use crate::core::Msg;
use crate::features::Shared;
use crate::panels::audio::AudioUi;
use crate::stats::{RecordClock, RecordPlan};
use crate::ui::Record;

/// The folder for `[recording] folder` (data-model.md "Settings", research R16): the path, or the
/// system's Videos folder plus `CapturaX`, as the screenshots folder.
pub fn folder(setting: &str) -> PathBuf {
    if setting == settings::DEFAULT_FOLDER {
        default_folder()
    } else {
        PathBuf::from(setting)
    }
}

/// The system's Videos folder plus `CapturaX` (FR-033); `Videos/CapturaX` relative to the working
/// folder when the system has no home folder.
pub fn default_folder() -> PathBuf {
    platform::videos_folder()
        .unwrap_or_else(|| PathBuf::from("Videos"))
        .join("CapturaX")
}

/// The recorder that runs, with the number its events carry: events of a recorder already gone
/// are left out.
pub struct Running {
    serial: u64,
    pub recorder: Recorder,
    /// With `--stats`: the `[record]` line's plan, and its clock once the recording runs.
    pub stats: Option<(RecordPlan, Option<RecordClock>)>,
}

/// The recording's handles.
#[derive(Default)]
pub struct Io {
    running: Option<Running>,
    /// The last number given to a recorder or a copy.
    serial: u64,
    /// The copies into plain MP4s under way (FR-028), by number: dropped at quit, which cancels
    /// them and keeps the recorded files.
    copies: Vec<(u64, CopyHandle)>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("running", &self.running.as_ref().map(|running| running.serial))
            .field("serial", &self.serial)
            .field("copies", &self.copies.len())
            .finish()
    }
}

impl Io {
    /// The recorder that runs (its video and audio feeders, its volumes, its still).
    pub fn recorder(&self) -> Option<&Recorder> {
        self.running.as_ref().map(|running| &running.recorder)
    }

    /// The recorder that runs, with its `[record]` line's plan and clock.
    pub fn running(&mut self) -> Option<&mut Running> {
        self.running.as_mut()
    }

    /// Whether `event` is still for this executor: an old recorder's event is left out; a copy that
    /// ended drops its handle.
    pub fn current(&mut self, event: &Event) -> bool {
        match event {
            Event::Recorder { serial, event } => {
                let current = self.running.as_ref().is_some_and(|running| running.serial == *serial);
                if !current {
                    log::debug!("recording: {event:?} of an old recorder left out");
                }
                current
            }
            Event::CopyEnded { serial, .. } => {
                self.copies.retain(|(s, _)| s != serial);
                true
            }
            _ => true,
        }
    }

    /// Does what the command asks; returns the events it produced at once.
    pub fn run(&mut self, command: Command, shared: &mut Shared<'_>) -> Vec<Event> {
        match command {
            Command::Measure { setting } => return vec![Event::Measured(measure(&setting))],
            Command::Build { plan, kind } => {
                self.serial += 1;
                let serial = self.serial;
                let proxy = shared.proxy.clone();
                let stats = shared.stats.then(|| (RecordPlan::new(kind, &plan), None));
                match Recorder::start(*plan, move |event| {
                    let _ = proxy.send_event(Msg::Recording(Event::Recorder { serial, event }));
                }) {
                    Ok(recorder) => {
                        self.running = Some(Running {
                            serial,
                            recorder,
                            stats,
                        });
                    }
                    Err(e) => {
                        log::warn!("recording: not started: {e}");
                        return vec![Event::Failed(e)];
                    }
                }
            }
            Command::Stop => {
                if let Some(running) = &self.running {
                    running.recorder.stop();
                }
            }
            Command::Discard { path } => {
                self.running = None;
                match std::fs::remove_file(&path) {
                    Ok(()) => log::info!("recording: {} removed (not started)", path.display()),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => log::warn!("recording: {} not removed: {e}", path.display()),
                }
            }
            Command::Drop => self.running = None,
            // The notice follows the copy, also when it cannot start.
            Command::Copy { path, saved } => {
                self.serial += 1;
                let serial = self.serial;
                let free = path.parent().and_then(platform::free_space);
                let proxy = shared.proxy.clone();
                let done = saved.clone();
                match record::pipeline::copy_to_plain(&path, free, move |result| {
                    let _ = proxy.send_event(Msg::Recording(Event::CopyEnded {
                        serial,
                        saved: done,
                        result,
                    }));
                }) {
                    Ok(handle) => self.copies.push((serial, handle)),
                    Err(e) => {
                        return vec![Event::CopyEnded {
                            serial,
                            saved,
                            result: Err(e),
                        }];
                    }
                }
            }
            Command::Show(shown) => show(&shown, shared),
            Command::OpenPanel => shared.ui.app.set_record_open(true),
            Command::ClosePanel => shared.ui.app.set_record_open(false),
            Command::Probe(preferred) => {
                let proxy = shared.proxy.clone();
                record::encoders::probe_encoders(preferred, move |validated| {
                    let _ = proxy.send_event(Msg::Recording(Event::Encoders(validated)));
                });
            }
            Command::ShowDevices(rows) => super::panel::show_devices(&rows, shared),
            Command::ListAudio(r) => return vec![super::panel::list_audio(&r, shared)],
            Command::ShowAudio(rows) => super::panel::show_audio(&rows, shared),
            Command::ListScreens { windows, portal } => {
                return vec![super::panel::list_screens(windows, portal, shared)];
            }
            Command::ShowQuality(rows) => super::panel::show_quality(&rows, shared),
            Command::ShowTitleBar(on) => super::panel::show_title_bar(on, shared),
            Command::MoveShown { from, to } => super::panel::move_shown(from, to, shared),
            Command::Volume { track, volume } => {
                if let Some(running) = &self.running {
                    running.recorder.set_volume(track, f32::from(volume) / 100.0);
                }
            }
            Command::Browse => {
                let proxy = shared.proxy.clone();
                shared.apps.browse(shared.window, move |picked| {
                    let _ = proxy.send_event(Msg::Recording(Event::Audio(AudioUi::Picked(picked))));
                });
            }
            Command::DialogClosed => shared.apps.dialog_closed(),
            Command::ResolveApp { text, target } => return vec![super::panel::resolve_app(&text, target, shared)],
            Command::Exit => {
                if self.running.is_some() {
                    log::warn!("recording: quit before the file was finished; it keeps what was written");
                }
                self.running = None;
                self.copies.clear();
            }
        }
        Vec::new()
    }
}

/// What Start needs of the folder of `setting`: made if missing, its free space, the local time,
/// and the names a recording's name would take that are already there (FR-028).
fn measure(setting: &str) -> Measures {
    let folder = folder(setting);
    let folder_ready = match std::fs::create_dir_all(&folder) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("recording: cannot create {}: {e}", folder.display());
            false
        }
    };
    let time = crate::features::screenshot::io::LocalTime::at(SystemTime::now());
    let now = record::name::LocalTime {
        year: time.year,
        month: time.month,
        day: time.day,
        hour: time.hour,
        minute: time.minute,
        second: time.second,
    };
    let taken = std::cell::RefCell::new(Vec::new());
    record::name::file_name(now, |name| {
        let exists = folder.join(name).exists();
        if exists {
            taken.borrow_mut().push(name.to_string());
        }
        exists
    });
    let taken = taken.into_inner();
    Measures {
        free: platform::free_space(&folder),
        folder,
        folder_ready,
        now,
        taken,
    }
}

/// The footer, the dock and the recording bubble (FR-003, FR-034).
fn show(shown: &Shown, shared: &Shared<'_>) {
    let record = Record::get(&shared.ui.app);
    record.set_recording(shown.recording);
    if let Some((elapsed, size)) = &shown.footer {
        record.set_elapsed(elapsed.as_str().into());
        record.set_size(size.as_str().into());
    }
    shared.ui.app.set_info_recording(shown.bubble.as_str().into());
    shared.request_redraw();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_setting_is_videos_plus_capturax() {
        let folder = folder(settings::DEFAULT_FOLDER);
        assert_eq!(folder, default_folder());
        assert!(folder.ends_with("CapturaX"), "{}", folder.display());
        assert_eq!(folder.parent(), platform::videos_folder().as_deref());
    }

    #[test]
    fn a_path_setting_is_kept() {
        let path = std::env::temp_dir().join("Gravações");
        assert_eq!(folder(path.to_str().unwrap()), path);
    }

    #[test]
    fn the_measures_make_the_folder() {
        let dir = std::env::temp_dir().join(format!("capturax-measure-{}", std::process::id()));
        let measures = measure(dir.to_str().unwrap());
        let made = dir.is_dir();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(measures.folder_ready && made);
        assert!(measures.taken.is_empty());
        assert_eq!(measures.folder, dir);
    }
}
