//! The Stream panel's rows (direct link T031–T033), the twin of the Record panel's wiring: the
//! models of app/src/stream_panel.rs shown in the panel's global `Stream`, and the picks made
//! there saved in `[live]`. Nothing locks during a live (FR-006): a pick is saved at once; Apply
//! (US4) decides when it reaches a live that runs.

use slint::{ComponentHandle, Global};

use super::{App, UserEvent, streamer::StreamUi};
use crate::panel_common::{self, DeviceRow};
use crate::record_panel::InputChoice;
use crate::stream_panel::{self, AudioRows, QualityRows};
use crate::ui::{AudioSheetRow, MenuItem, RecordAudioSource, RecordDevice, Stream, Texts, Ui};

/// The rows last shown, whose picks index them.
#[derive(Default)]
pub struct StreamRows {
    devices: Option<Vec<DeviceRow>>,
    audio: Option<AudioRows>,
    quality: Option<QualityRows>,
}

/// A choice in the Quality category (FR-010).
#[derive(Debug, Clone)]
pub enum QualityUi {
    /// An item of Resolution and FPS: 0 Native, then the lower modes.
    Mode(usize),
    Auto(bool),
    /// The Mbps field's text.
    Mbps(String),
}

/// A change asked in the Audio category (FR-009).
#[derive(Debug, Clone, Copy)]
pub enum AudioUi {
    System(bool),
    SystemVolume(u8),
    Volume(usize, u8),
    Remove(usize),
    /// A source dragged by its grip, or moved with Alt+Up/Alt+Down: from, to.
    Move(usize, usize),
    /// A row of the Add device sheet: added, or taken out when in the list.
    AddInput(usize),
}

/// The Audio category's callbacks; a moved row moves in the shown list at once, so the dropped
/// row stays where it was dropped.
pub(super) fn bind_audio(stream: &Stream<'_>, ui: &Ui, send: impl Fn(UserEvent) + Clone + 'static) {
    let volume = |value: i32| u8::try_from(value.clamp(0, 100)).unwrap_or(100);
    let audio = move |send: &dyn Fn(UserEvent), ui: AudioUi| send(UserEvent::StreamUi(StreamUi::Audio(ui)));
    let on = send.clone();
    stream.on_system_toggled(move |v| audio(&on, AudioUi::System(v)));
    let on = send.clone();
    stream.on_system_volume_changed(move |value| audio(&on, AudioUi::SystemVolume(volume(value))));
    let on = send.clone();
    stream.on_source_volume_changed(move |index, value| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::Volume(index, volume(value)));
        }
    });
    let on = send.clone();
    stream.on_source_removed(move |index| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::Remove(index));
        }
    });
    let on = send.clone();
    let weak = ui.app.as_weak();
    stream.on_source_moved(move |from, to| {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return;
        };
        if let Some(app) = weak.upgrade() {
            super::record_audio::move_shown_source(&app.global::<Stream>().get_audio_sources(), from, to);
        }
        audio(&on, AudioUi::Move(from, to));
    });
    let on = send.clone();
    stream.on_input_added(move |index| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::AddInput(index));
        }
    });
    let quality = move |send: &dyn Fn(UserEvent), ui: QualityUi| send(UserEvent::StreamUi(StreamUi::Quality(ui)));
    let on = send.clone();
    stream.on_quality_mode_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            quality(&on, QualityUi::Mode(index));
        }
    });
    let on = send.clone();
    stream.on_quality_auto_toggled(move |v| quality(&on, QualityUi::Auto(v)));
    stream.on_quality_mbps_typed(move |text| quality(&send, QualityUi::Mbps(text.into())));
}

impl App {
    /// Shows the Source category's device rows when they changed (FR-007): a device came or left,
    /// the preview's device or its mode changed, a choice was saved. Called with the Record
    /// panel's rows, which change on the same events.
    pub(super) fn show_stream_devices(&mut self) {
        self.show_stream_quality();
        let rows = crate::stream_panel::device_rows(self.preview.devices(), self.previews_device(), &self.store.get());
        if self.stream_rows.devices.as_ref() == Some(&rows) {
            return;
        }
        let texts = Texts::get(&self.ui.app);
        let model: Vec<RecordDevice> = rows
            .iter()
            .map(|row| RecordDevice {
                item: MenuItem {
                    checked: row.item.current,
                    ..crate::ui::menu_item(&row.item, &texts)
                },
                preview: row.preview,
            })
            .collect();
        Stream::get(&self.ui.app).set_devices(slint::ModelRc::new(slint::VecModel::from(model)));
        self.stream_rows.devices = Some(rows);
        self.request_redraw();
    }

    /// A device picked in the Devices tab: saved as the live's source, the preview's device as
    /// empty so the live follows the preview's device (FR-007).
    pub(super) fn pick_stream_device(&mut self, index: usize) {
        let Some(id) = self
            .stream_rows
            .devices
            .as_ref()
            .and_then(|rows| rows.get(index))
            .map(|row| row.id.clone())
        else {
            return;
        };
        let device = panel_common::device_choice(&id, self.previews_device());
        self.store.update(|s| {
            s.live.source = settings::RecordSource::Device;
            s.live.device = device;
        });
        self.show_stream_devices();
    }

    /// Shows the Quality rows when they changed (FR-010): the device the live would stream and
    /// the mode it runs in (the session's own when the hub has it open, else the preview's stored
    /// one), `live.mode` and `live.bitrate`.
    pub(super) fn show_stream_quality(&mut self) {
        let settings = self.store.get();
        let device = (settings.live.source == settings::RecordSource::Device)
            .then(|| self.live_device())
            .flatten();
        let preview = self.previews_device().map(str::to_owned);
        let rows = stream_panel::quality_rows(
            device
                .as_ref()
                .map(|(device, mode, _)| (device, mode, preview.as_deref() == Some(device.id.as_str()))),
            &settings.live,
        );
        if self.stream_rows.quality.as_ref() == Some(&rows) {
            return;
        }
        let stream = Stream::get(&self.ui.app);
        let texts = Texts::get(&self.ui.app);
        let item = |mode: &capture::Mode| {
            crate::ui::menu_item(
                &crate::preview::Item {
                    text: crate::preview::Label::Plain(mode.size_text()),
                    detail: None,
                    rate: Some(capture::mode::rate_text(mode.fps)),
                    tags: Some(mode.tags()),
                    current: false,
                    disabled: false,
                    pick: None,
                },
                &texts,
            )
        };
        let mut items = Vec::new();
        if let Some(running) = &rows.running {
            items.push(MenuItem {
                text: texts.get_native(),
                detail: running.size_text().into(),
                ..item(running)
            });
            if !rows.lower.is_empty() {
                items.push(MenuItem {
                    text: texts.get_lower(),
                    kind: "header".into(),
                    ..MenuItem::default()
                });
            }
            items.extend(rows.lower.iter().map(item));
        }
        // The chosen item's place in the menu: the header sits between Native and the lower modes.
        let current = if rows.chosen == 0 { 0 } else { rows.chosen + 1 };
        stream.set_quality_name(rows.name.as_deref().unwrap_or_default().into());
        stream.set_quality_preview(rows.preview);
        stream.set_quality_modes(slint::ModelRc::new(slint::VecModel::from(items)));
        stream.set_quality_mode(i32::try_from(current).unwrap_or(0));
        stream.set_quality_auto(rows.auto);
        stream.set_quality_mbps(crate::record_panel::mbps_text(rows.kbps).into());
        stream.set_quality_per_viewer(format!("{:.1}", rows.per_viewer).into());
        self.stream_rows.quality = Some(rows);
        self.request_redraw();
    }

    /// A choice in the Quality category, saved at once (nothing locks during a live, FR-006; it
    /// reaches a running live at Apply, US4).
    pub(super) fn stream_quality_ui(&mut self, ui: QualityUi) {
        let Some(rows) = self.stream_rows.quality.clone() else {
            return;
        };
        match ui {
            // The menu's index: Native at 0, the header at 1, then the lower modes.
            QualityUi::Mode(index) => {
                let item = index.saturating_sub(1);
                let mode = stream_panel::picked_mode(&rows, item);
                self.store.update(|s| s.live.mode = mode);
            }
            QualityUi::Auto(on) => {
                // Off: the field starts from the automatic value, kept within 1–50.
                let mbps = (!on).then(|| (rows.kbps.div_ceil(1000)).clamp(1, 50));
                self.store.update(|s| s.live.bitrate = mbps);
            }
            QualityUi::Mbps(text) => {
                if let Some(mbps) = stream_panel::typed_mbps(&text).filter(|_| !rows.auto) {
                    self.store.update(|s| s.live.bitrate = Some(mbps));
                }
            }
        }
        // A refused or changed choice: the rows again (a select marks the row picked itself).
        self.stream_rows.quality = None;
        self.show_stream_quality();
    }

    /// The inputs of the computer now, for the Audio lists.
    pub(super) fn input_choices(&self) -> Vec<InputChoice> {
        self.sound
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
            .unwrap_or_default()
    }

    /// Shows the Audio category when it changed: an input came or left, a choice was saved. The
    /// first time the preview plays an input with its device, that input joins the list (US1 #1).
    /// Called with the Record panel's audio, which changes on the same events.
    pub(super) fn show_stream_audio(&mut self) {
        let inputs = self.input_choices();
        let paired = self
            .sound
            .as_ref()
            .and_then(|sound| sound.controller().preview_input(&self.store.get()));
        if !self.store.get().live.paired_added && paired.is_some() {
            let mut live = self.store.get().live;
            if stream_panel::add_paired(&mut live, paired.as_deref(), &inputs) {
                log::info!("live: the preview's input {paired:?} joins the Audio list");
                self.store.update(|s| s.live = live);
            }
        }
        let rows = stream_panel::audio_rows(&inputs, &self.store.get().live);
        if self.stream_rows.audio.as_ref() == Some(&rows) {
            return;
        }
        let stream = Stream::get(&self.ui.app);
        stream.set_system(rows.system);
        stream.set_system_volume(i32::from(rows.system_volume));
        stream.set_sources_full(rows.full);
        stream.set_no_inputs(rows.inputs.is_empty());
        crate::ui::sync_rows(
            &stream.get_audio_sources(),
            rows.sources
                .iter()
                .map(|s| RecordAudioSource {
                    name: s.name.as_str().into(),
                    volume: i32::from(s.volume),
                    ..Default::default()
                })
                .collect(),
            |m| stream.set_audio_sources(m),
        );
        crate::ui::sync_rows(
            &stream.get_input_rows(),
            rows.inputs
                .iter()
                .map(|r| AudioSheetRow {
                    name: r.input.name.as_str().into(),
                    input: true,
                    added: r.listed,
                    ..Default::default()
                })
                .collect(),
            |m| stream.set_input_rows(m),
        );
        self.stream_rows.audio = Some(rows);
        self.request_redraw();
    }

    /// A change in the Audio category, saved in `[live]` at once; nothing locks during a live
    /// (FR-006). A volume also reaches a running live at once (FR-009); the rest waits for Apply.
    /// Any edit of the list counts as the user's: the paired input is not added by itself after.
    pub(super) fn stream_audio_ui(&mut self, ui: AudioUi) {
        match ui {
            AudioUi::System(on) => self.edit_live_audio(|l| l.system = on),
            AudioUi::SystemVolume(volume) => self.edit_live_audio(|l| l.system_volume = volume.min(100)),
            AudioUi::Volume(index, volume) => {
                let volume = volume.min(100);
                let mut id = None;
                self.edit_live_audio(|l| {
                    if let Some(source) = l.sources.get_mut(index) {
                        source.volume = volume;
                        id = Some(source.id.clone());
                    }
                });
                let mixed = id.and_then(|id| stream_panel::mix_index(&self.lives.mixed, &id));
                if let (Some(mixed), Some(recorder)) = (mixed, self.live_recorder()) {
                    recorder.set_volume(mixed, f32::from(volume) / 100.0);
                }
            }
            AudioUi::Remove(index) => self.edit_live_audio(|l| {
                panel_common::remove_source(&mut l.sources, index);
                l.paired_added = true;
            }),
            AudioUi::Move(from, to) => self.edit_live_audio(|l| {
                panel_common::move_source(&mut l.sources, from, to);
            }),
            AudioUi::AddInput(index) => {
                let Some(row) = self.stream_rows.audio.as_ref().and_then(|rows| rows.inputs.get(index)) else {
                    return;
                };
                let (input, listed) = (row.input.clone(), row.listed);
                self.edit_live_audio(|l| {
                    if listed {
                        panel_common::remove_listed(&mut l.sources, settings::AudioSourceKind::Input, &input.id);
                    } else {
                        panel_common::add_input(&mut l.sources, &input.id, &input.name);
                    }
                    l.paired_added = true;
                });
            }
        }
    }

    fn edit_live_audio(&mut self, edit: impl FnOnce(&mut settings::Live)) {
        self.store.update(|s| edit(&mut s.live));
        self.show_stream_audio();
    }

    /// Escape over the Add device sheet closes the sheet, not the panel. True when it did.
    pub(super) fn close_stream_sheet(&mut self) -> bool {
        let stream = Stream::get(&self.ui.app);
        if !self.ui.app.get_stream_open() || !stream.get_sheet() {
            return false;
        }
        stream.set_sheet(false);
        self.request_redraw();
        true
    }
}
