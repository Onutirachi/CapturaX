//! The Record panel's Audio category (recording T029, FR-016–FR-018, FR-022): System's switch and
//! volume, the sources the user added with their volumes and remove buttons, and **+ Add** with
//! the inputs not in the list. Every change is saved; while recording only the volumes change,
//! and a recorded source's volume reaches the file at once (`Recorder::set_volume`). The rows come
//! from app/src/record_panel.rs.

use slint::Global;

use super::App;
use crate::record_panel::{self, InputChoice};
use crate::ui::{MenuItem, Record, RecordAudioSource};

/// What the Audio category asks (indexes into the rows last shown).
#[derive(Debug, Clone, Copy)]
pub enum AudioUi {
    System(bool),
    SystemVolume(u8),
    Volume(usize, u8),
    Remove(usize),
    /// An input of **+ Add**'s menu.
    Add(usize),
}

impl App {
    /// Shows the Audio category when it changed: an input came or left, a choice was saved.
    pub(super) fn show_record_audio(&mut self) {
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
        let rows = record_panel::audio_rows(&inputs, &self.store.get());
        if self.record_audio.as_ref() == Some(&rows) {
            return;
        }
        let record = Record::get(&self.ui.app);
        record.set_system(rows.system);
        record.set_system_volume(i32::from(rows.system_volume));
        record.set_excluded(rows.excluded.as_str().into());
        record.set_sources_full(rows.full);
        crate::ui::sync_rows(
            &record.get_audio_sources(),
            rows.sources
                .iter()
                .map(|s| RecordAudioSource {
                    name: s.name.as_str().into(),
                    app: s.kind == settings::AudioSourceKind::App,
                    volume: i32::from(s.volume),
                })
                .collect(),
            |m| record.set_audio_sources(m),
        );
        crate::ui::sync_rows(
            &record.get_inputs(),
            rows.inputs
                .iter()
                .map(|i| MenuItem {
                    text: i.name.as_str().into(),
                    ..Default::default()
                })
                .collect(),
            |m| record.set_inputs(m),
        );
        self.record_audio = Some(rows);
        self.request_redraw();
    }

    pub(super) fn record_audio_ui(&mut self, ui: AudioUi) {
        let idle = self.recordings.machine.is_idle();
        match ui {
            AudioUi::System(on) if idle => self.store.update(|s| s.recording.system = on),
            AudioUi::SystemVolume(volume) => self.set_system_volume(volume.min(100)),
            AudioUi::Volume(index, volume) => self.set_source_volume(index, volume.min(100)),
            AudioUi::Remove(index) if idle => self.store.update(|s| {
                record_panel::remove_source(&mut s.recording, index);
            }),
            AudioUi::Add(index) if idle => {
                let Some(input) = self
                    .record_audio
                    .as_ref()
                    .and_then(|rows| rows.inputs.get(index))
                    .cloned()
                else {
                    return;
                };
                self.store.update(|s| {
                    record_panel::add_input(&mut s.recording, &input);
                });
            }
            // Locked while recording (FR-004).
            AudioUi::System(_) | AudioUi::Remove(_) | AudioUi::Add(_) => {}
        }
        self.show_record_audio();
    }

    /// Saves System's volume and, while it is recorded, sends it to the recorder (FR-022).
    fn set_system_volume(&mut self, volume: u8) {
        self.store.update(|s| s.recording.system_volume = volume);
        let Some(running) = &self.recordings.running else {
            return;
        };
        if let Some(track) = crate::recording::system_index(&self.store.get().recording) {
            running.recorder.set_volume(track, f32::from(volume) / 100.0);
        }
    }

    /// Saves a source's volume and, while it is recorded, sends it to the recorder (FR-022).
    fn set_source_volume(&mut self, index: usize, volume: u8) {
        self.store.update(|s| {
            if let Some(source) = s.recording.sources.get_mut(index) {
                source.volume = volume;
            }
        });
        let Some(running) = &self.recordings.running else {
            return;
        };
        if let Some(track) = crate::recording::recorded_index(&self.store.get().recording, index) {
            running.recorder.set_volume(track, f32::from(volume) / 100.0);
        }
    }
}
