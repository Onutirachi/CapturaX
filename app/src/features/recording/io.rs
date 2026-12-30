//! The recording's executor (recording T020; code structure T036): the `Recorder` built from the
//! plan with the number its events carry, the end of stream, the copies into plain MP4s under way
//! (FR-028), the encoder probe (research R4), the measurements Start needs, and the footer, the
//! dock and the bubble shown, and the Record panel ([`super::panel`]). The recorder is the pipelines
//! service's (services/pipelines.rs), where the sources' executors feed it.

use std::path::PathBuf;
use std::time::SystemTime;

use record::pipeline::CopyHandle;
use slint::Global as _;

use super::logic::{Command, Event, Measures, Shown};
use crate::core::Msg;
use crate::features::Shared;
use crate::panels::audio::AudioUi;
use crate::panels::running::Running;
use crate::services::pipelines::Pipelines;
use crate::services::screens::Consumer;
use crate::ui::{Record, RecordCategory, RecordSheet};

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

/// The recording's handles.
#[derive(Default)]
pub struct Io {
    /// The last number given to a recorder or a copy.
    serial: u64,
    /// The copies into plain MP4s under way (FR-028), by number: dropped at quit, which cancels
    /// them and keeps the recorded files.
    copies: Vec<(u64, CopyHandle)>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("serial", &self.serial)
            .field("copies", &self.copies.len())
            .finish()
    }
}

impl Io {
    /// Whether `event` is still for this executor: an old recorder's event is left out; a copy that
    /// ended drops its handle.
    pub fn current(&mut self, event: &Event, pipelines: &Pipelines) -> bool {
        match event {
            Event::Recorder { serial, event } => {
                let current = pipelines.current(Consumer::Recording, *serial);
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
            Command::Measure { setting } => {
                clean_parts(&setting);
                return vec![Event::Measured(measure(&setting))];
            }
            Command::Build { plan, kind } => {
                self.serial += 1;
                let serial = self.serial;
                let proxy = shared.proxy.clone();
                match Running::start(serial, *plan, kind, shared.stats, move |event| {
                    let _ = proxy.send_event(Msg::Recording(Event::Recorder { serial, event }));
                }) {
                    Ok(running) => *shared.pipelines.slot(Consumer::Recording) = Some(running),
                    Err(e) => {
                        log::warn!("recording: not started: {e}");
                        return vec![Event::Failed(e)];
                    }
                }
            }
            Command::Stop => {
                if let Some(running) = shared.pipelines.get(Consumer::Recording) {
                    running.recorder().stop();
                }
            }
            Command::Discard { path } => {
                *shared.pipelines.slot(Consumer::Recording) = None;
                match std::fs::remove_file(&path) {
                    Ok(()) => log::info!("recording: {} removed (not started)", path.display()),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => log::warn!("recording: {} not removed: {e}", path.display()),
                }
            }
            Command::Drop => *shared.pipelines.slot(Consumer::Recording) = None,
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
            Command::WatchApps => {
                let proxy = shared.proxy.clone();
                shared.apps.watch(move |running| {
                    let _ = proxy.send_event(Msg::Recording(Event::Apps(running)));
                });
            }
            Command::StopApps => {
                shared.apps.stop();
                crate::ui::Grips::get(&shared.ui.app).set_cursor(0);
            }
            Command::SeenApps(running) => shared.apps.seen(running),
            Command::CloseSheet => {
                let record = Record::get(&shared.ui.app);
                if record.get_sheet() != RecordSheet::None {
                    record.set_sheet(RecordSheet::None);
                    shared.request_redraw();
                }
            }
            // The devices lit until the pointer passes over them.
            Command::ShowSource => {
                let record = Record::get(&shared.ui.app);
                record.set_category(RecordCategory::Source);
                record.set_devices_flag(true);
                shared.ui.app.set_record_open(true);
                shared.request_redraw();
            }
            Command::Probe(preferred) => {
                let proxy = shared.proxy.clone();
                record::encoders::probe_encoders(preferred, platform::card_vendor, move |mut validated| {
                    let cards: Vec<_> = platform::cards().iter().map(|card| (card.vendor, card.luid)).collect();
                    record::encoders::tell_cards(&mut validated, &cards);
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
                if let Some(running) = shared.pipelines.get(Consumer::Recording) {
                    running.recorder().set_volume(track, f32::from(volume) / 100.0);
                }
            }
            Command::Browse => {
                Record::get(&shared.ui.app).set_picker_missing(false);
                let proxy = shared.proxy.clone();
                shared.apps.browse(shared.window, move |picked| {
                    let _ = proxy.send_event(Msg::Recording(Event::Audio(AudioUi::Picked(picked))));
                });
            }
            Command::DialogClosed => shared.apps.dialog_closed(),
            Command::ShowPickerMissing => {
                Record::get(&shared.ui.app).set_picker_missing(true);
                shared.request_redraw();
            }
            Command::ResolveApp { text, target } => return vec![super::panel::resolve_app(&text, target, shared)],
            Command::InputColor { id, matrix, range } => {
                if let Some(running) = shared.pipelines.get(Consumer::Recording) {
                    log::info!("recording: {id} color in use {matrix:?} {range:?}");
                    running.recorder().set_input_color(Some(matrix), range);
                }
            }
            Command::Stats(ask) => {
                let next = crate::panels::running::stats(shared.pipelines.get_mut(Consumer::Recording), ask, None);
                return vec![Event::StatsDue(next)];
            }
            Command::ShowStarting(starting) => {
                Record::get(&shared.ui.app).set_starting(starting);
                shared.request_redraw();
            }
            Command::Exit => {
                if shared.pipelines.get(Consumer::Recording).is_some() {
                    log::warn!("recording: quit before the file was finished; it keeps what was written");
                }
                *shared.pipelines.slot(Consumer::Recording) = None;
                self.copies.clear();
            }
        }
        Vec::new()
    }
}

/// Deletes what a crash left of the copies into plain MP4s in the folder of `setting`, on a thread: a network
/// folder may be slow (source fixes FR-017).
pub fn clean_parts(setting: &str) {
    let folder = folder(setting);
    let cleaning = std::thread::Builder::new()
        .name("record-parts".into())
        .spawn(move || record::pipeline::clean_parts(&folder));
    if let Err(e) = cleaning {
        log::warn!("recording: no thread for the cleanup: {e}");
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
