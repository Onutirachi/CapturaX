//! Screenshots (spec 20261121-134830-screenshot): the requests under way (data-model.md
//! "Screenshot request"), whether the preview's, the recording's or the live's screenshot can be
//! taken, its outcome's notice, and `--screenshot-every`. The frames are taken, written and copied
//! by the executor.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use audio::sound::Sound;

use crate::core::{Ctx, Logic, NoEdit, Note, Out};
use crate::features::notices::logic::{EventNotice, Reason};
use crate::features::preview::logic::PreviewState;
use crate::render::Frame;
use crate::services::screens::Consumer;

/// At most this many screenshots wait for a frame or for their file (FR-007).
pub const MAX_WAITING: u32 = 4;

/// The screenshots under way and `--screenshot-every`'s next time.
#[derive(Debug, Default)]
pub struct Screenshot {
    /// Requests sent or being written, 0 to [`MAX_WAITING`].
    waiting: u32,
    /// The number of the last request.
    serial: u64,
    /// The requests waiting for their image: the number, the output asked (None: the preview's
    /// frame) and when.
    asked: Vec<(u64, Option<Consumer>, Instant)>,
    /// `--screenshot-every`: a screenshot this often, and the next one's time.
    every: Option<(Duration, Instant)>,
    /// `--test-video` plays: the video area always shows an image.
    test_video: bool,
}

impl Screenshot {
    /// `every`: `--screenshot-every`, the first one `every` after `now`; `test_video`:
    /// `--test-video` plays.
    pub fn new(every: Option<Duration>, now: Instant, test_video: bool) -> Self {
        Self {
            every: every.map(|every| (every, now + every)),
            test_video,
            ..Self::default()
        }
    }
}

/// Why a request takes no frame. Only logged: the missing capture sound tells the user (FR-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The video area shows a state, or the window is hidden to the tray.
    NoImage,
    /// [`MAX_WAITING`] screenshots are already under way.
    Busy,
}

/// What the worker did with a screenshot's image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The file, or why there is none.
    pub saved: Result<std::path::PathBuf, Reason>,
    pub copied: bool,
}

impl Written {
    /// Its notice (FR-008).
    pub fn notice(self) -> EventNotice {
        match (self.saved, self.copied) {
            (Ok(path), true) => EventNotice::Saved(path),
            (Ok(path), false) => EventNotice::SavedNotCopied(path),
            (Err(reason), true) => EventNotice::CopiedNotSaved(reason),
            (Err(reason), false) => EventNotice::Failed(reason),
        }
    }
}

/// What a screenshot took: a frame the preview presents, or a recording's or live's frame already
/// in sRGB (recording FR-036, research R18; direct link FR-036).
#[derive(Debug)]
pub enum Image {
    Frame(Arc<Frame>),
    Still(capture::Still, Consumer),
}

#[derive(Debug)]
pub enum Event {
    /// The preview's screenshot is asked for (screenshot FR-001: the hotkey, the dock button,
    /// `--screenshot-every`): taken when the video area shows an image, not a state, and the window
    /// is not hidden to the tray.
    Take,
    /// The recording's or the live's screenshot is asked for (recording FR-036, direct link
    /// FR-036): its pipeline is asked for its next frame when that output runs, before a shared
    /// key's Record or Live, queued behind, stops it.
    TakeOutput(Consumer),
    /// The executor's answer: `output`'s pipeline was asked for its next frame ([`Event::Still`]
    /// answers, or is dropped when the request is refused); none when `pipeline` is false (an
    /// Apply is between its two).
    OutputAsked { output: Consumer, pipeline: bool },
    /// The video thread's frame for screenshot `serial`; None: no frame came (500 ms, or the source
    /// closed).
    Frame { serial: u64, frame: Option<Arc<Frame>> },
    /// The output's frame, for its oldest request; None: it gave none.
    Still {
        output: Consumer,
        still: Option<capture::Still>,
    },
    /// The worker is done with a screenshot (FR-008).
    Written(Written),
    /// `--screenshot-every`'s time came.
    Tick,
    /// The app exits: the screenshots already taken are written and copied first (research R5).
    Exiting,
}

#[derive(Debug)]
pub enum Command {
    /// Asks the video thread for the next frame it presents, for this screenshot.
    Take(u64),
    /// Asks the output's pipeline for its next frame, when it has one; answers
    /// [`Event::OutputAsked`].
    AskStill(Consumer),
    /// Flashes the video area's outline (an output's screenshot; the preview's flashes with its
    /// frame).
    Flash,
    /// Hands the screenshot's image to the worker: `taken` from the request to the image's
    /// arrival; `wall`, the arrival, names the file; `folder`, the setting then.
    Write {
        serial: u64,
        image: Image,
        taken: Duration,
        wall: SystemTime,
        folder: String,
    },
    /// Lets the worker finish what it was given, at most [`QUIT_WAIT`](super::io::QUIT_WAIT).
    Stop,
}

type Outs = Vec<Out<Command, NoEdit>>;

impl Screenshot {
    /// A request: its number, or why none is taken.
    fn request(&mut self, output: Option<Consumer>, now: Instant) -> Result<u64, Refused> {
        if self.waiting >= MAX_WAITING {
            return Err(Refused::Busy);
        }
        self.waiting += 1;
        self.serial += 1;
        self.asked.push((self.serial, output, now));
        Ok(self.serial)
    }

    /// Screenshot `serial` is over (no frame came, or its file is done).
    fn done(&mut self) {
        self.waiting = self.waiting.saturating_sub(1);
    }

    /// When screenshot `serial` was asked for; it waits no more.
    fn asked(&mut self, serial: u64) -> Option<Instant> {
        let index = self.asked.iter().position(|(asked, _, _)| *asked == serial)?;
        Some(self.asked.remove(index).2)
    }

    /// Screenshot `serial`'s image came: the sound and the flash now (FR-010), then the worker
    /// writes and copies it.
    fn taken(&mut self, serial: u64, image: Image, ctx: &Ctx) -> Outs {
        // Until the answer reached the event loop; the worker logs it with the rest.
        let taken = self.asked(serial).map_or(Duration::ZERO, |asked| ctx.now - asked);
        vec![
            Out::Tell(Note::PlaySound(Sound::Screenshot)),
            Out::Do(Command::Write {
                serial,
                image,
                taken,
                // The folder and the file name's time are the ones at the image's arrival.
                wall: ctx.wall,
                folder: ctx.settings.screenshot.folder.clone(),
            }),
        ]
    }

    /// No image came for screenshot `serial`: no notice (FR-008).
    fn not_taken(&mut self, serial: u64) {
        self.asked(serial);
        self.done();
    }
}

impl Logic for Screenshot {
    type Event = Event;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        match event {
            Event::Take => {
                // Hidden to the tray the device is closed, though the state still reads Playing.
                let preview = &ctx.facts.preview;
                let shows_image = !preview.hidden() && (self.test_video || preview.state() == PreviewState::Playing);
                let taken = if shows_image {
                    self.request(None, ctx.now)
                } else {
                    Err(Refused::NoImage)
                };
                match taken {
                    Ok(serial) => vec![Out::Do(Command::Take(serial))],
                    // No sound and no notice: the missing click tells it (FR-008).
                    Err(refused) => {
                        log::info!("screenshot: not taken ({refused:?})");
                        Vec::new()
                    }
                }
            }
            Event::TakeOutput(output) => {
                let runs = match output {
                    Consumer::Recording => ctx.facts.recording.is_recording(),
                    Consumer::Live => ctx.facts.live.machine.is_live(),
                };
                if runs {
                    return vec![Out::Do(Command::AskStill(output))];
                }
                log::info!("screenshot: {output:?} does not run");
                vec![Out::Tell(Note::ShowNotice(match output {
                    Consumer::Recording => EventNotice::NotRecording,
                    Consumer::Live => EventNotice::NotLive,
                }))]
            }
            Event::OutputAsked {
                output,
                pipeline: false,
            } => {
                // No frame, and as for any other missing one the missing click tells it (FR-008).
                log::info!("screenshot: {output:?} has no pipeline now");
                Vec::new()
            }
            Event::OutputAsked { output, .. } => {
                if let Err(refused) = self.request(Some(output), ctx.now) {
                    log::info!("screenshot: {output:?} not taken ({refused:?})");
                }
                Vec::new()
            }
            Event::Frame { serial, frame: None } => {
                log::info!("screenshot {serial}: no frame");
                self.not_taken(serial);
                Vec::new()
            }
            Event::Frame {
                serial,
                frame: Some(frame),
            } => self.taken(serial, Image::Frame(frame), ctx),
            Event::Still { output, still } => {
                let Some(&(serial, _, _)) = self.asked.iter().find(|(_, asked, _)| *asked == Some(output)) else {
                    log::info!("screenshot: {output:?} frame not wanted");
                    return Vec::new();
                };
                let Some(still) = still else {
                    log::info!("screenshot {serial}: no {output:?} frame");
                    self.not_taken(serial);
                    return Vec::new();
                };
                let mut outs = vec![Out::Do(Command::Flash)];
                outs.extend(self.taken(serial, Image::Still(still, output), ctx));
                outs
            }
            Event::Written(written) => {
                self.done();
                vec![Out::Tell(Note::ShowNotice(written.notice()))]
            }
            Event::Tick => {
                let Some((every, at)) = &mut self.every else {
                    return Vec::new();
                };
                if ctx.now < *at {
                    return Vec::new();
                }
                *at = ctx.now + *every;
                vec![Out::Tell(Note::ScreenshotDue)]
            }
            Event::Exiting => vec![Out::Do(Command::Stop)],
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        self.every.map(|(_, at)| at)
    }
}

/// A picked folder as kept in the settings (FR-022): without a trailing separator, except a root
/// (`/`, `C:\`).
pub fn picked_folder(text: &str) -> &str {
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        // A root: keep its first separator.
        &text[..(trimmed.len() + 1).min(text.len())]
    } else {
        trimmed
    }
}

/// Folders longer than this, in characters, are shortened in the settings (FR-020).
const SHORT_FOLDER: usize = 40;

/// The folder as the settings show it (FR-020): whole when short, else its start (the drive or
/// root and its first folder), "…" and as many of its last folders as fit in [`SHORT_FOLDER`]
/// characters, the last one always.
pub fn short_folder(path: &Path) -> String {
    shorten(&path.display().to_string(), std::path::MAIN_SEPARATOR)
}

fn shorten(text: &str, sep: char) -> String {
    let len = |s: &str| s.chars().count();
    if len(text) <= SHORT_FOLDER {
        return text.to_string();
    }
    let sep_text = sep.to_string();
    let parts: Vec<&str> = text.split(sep).collect();
    // The start ends with its second named part: `C:\Users`, `/home/me`, `\\server\share`.
    let Some(head_end) = parts
        .iter()
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .nth(1)
        .map(|(i, _)| i)
    else {
        return text.to_string();
    };
    let head = parts[..=head_end].join(&sep_text);
    // The start, "…" between two separators, then the tail.
    let fits = |start: usize| len(&head) + 3 + len(&parts[start..].join(&sep_text)) <= SHORT_FOLDER;
    let mut tail_start = parts.len() - 1;
    while tail_start > head_end + 2 && fits(tail_start - 1) {
        tail_start -= 1;
    }
    if tail_start <= head_end + 1 {
        return text.to_string();
    }
    format!("{head}{sep}…{sep}{}", parts[tail_start..].join(&sep_text))
}

#[cfg(test)]
mod tests;
