use std::path::PathBuf;

use settings::Settings;

use super::*;
use crate::core::{Facts, Os};
use crate::features::notices::logic::NoticeAction;

fn handle_at(shots: &mut Screenshot, event: Event, now: Instant) -> Outs {
    handle_with(shots, event, now, &Facts::default())
}

fn handle_with(shots: &mut Screenshot, event: Event, now: Instant, facts: &Facts) -> Outs {
    let mut settings = Settings::default();
    settings.screenshot.folder = "/shots".into();
    let ctx = Ctx {
        now,
        wall: SystemTime::UNIX_EPOCH,
        settings: &settings,
        facts,
        os: Os::Windows,
    };
    shots.handle(event, &ctx)
}

fn handle(shots: &mut Screenshot, event: Event) -> Outs {
    handle_at(shots, event, Instant::now())
}

/// Screenshots with the test video, whose video area always shows an image.
fn shots() -> Screenshot {
    Screenshot::new(None, Instant::now(), true)
}

fn take(shots: &mut Screenshot) -> Option<u64> {
    match handle(shots, Event::Take).as_slice() {
        [Out::Do(Command::Take(serial))] => Some(*serial),
        [] => None,
        other => panic!("{other:?}"),
    }
}

fn written(saved: Result<PathBuf, Reason>, copied: bool) -> Written {
    Written { saved, copied }
}

/// The notice shown when a screenshot is written so.
fn notice(shots: &mut Screenshot, written: Written) -> EventNotice {
    match handle(shots, Event::Written(written)).as_slice() {
        [Out::Tell(Note::ShowNotice(notice))] => notice.clone(),
        other => panic!("{other:?}"),
    }
}

fn a_still() -> capture::Still {
    capture::Still {
        width: 1,
        height: 1,
        rgb: vec![0, 0, 0],
    }
}

#[test]
fn requests_follow_the_rules() {
    // The video area shows a state: no screenshot.
    let mut none = Screenshot::default();
    assert!(handle(&mut none, Event::Take).is_empty());
    assert_eq!(none.waiting, 0);
    let mut shots = shots();
    assert_eq!(take(&mut shots), Some(1));
    let file = PathBuf::from("a.png");
    assert_eq!(
        notice(&mut shots, written(Ok(file.clone()), true)),
        EventNotice::Saved(file.clone())
    );
    assert_eq!(take(&mut shots), Some(2));
    assert!(handle(&mut shots, Event::Frame { serial: 2, frame: None }).is_empty());
    assert_eq!(shots.waiting, 0);
    // Every outcome.
    for (saved, copied, wanted) in [
        (Ok(file.clone()), false, EventNotice::SavedNotCopied(file.clone())),
        (
            Err(Reason::DiskFull),
            true,
            EventNotice::CopiedNotSaved(Reason::DiskFull),
        ),
        (Err(Reason::ImageError), false, EventNotice::Failed(Reason::ImageError)),
    ] {
        take(&mut shots).unwrap();
        assert_eq!(notice(&mut shots, written(saved, copied)), wanted);
    }
    assert_eq!(shots.waiting, 0);
}

#[test]
fn a_burst_of_6_takes_4_and_refuses_2() {
    let mut shots = shots();
    let answers: Vec<_> = (0..6).map(|_| take(&mut shots)).collect();
    assert_eq!(answers, [Some(1), Some(2), Some(3), Some(4), None, None]);
    // One done makes room for one more, with the next number.
    handle(&mut shots, Event::Frame { serial: 1, frame: None });
    assert_eq!(take(&mut shots), Some(5));
    assert_eq!(take(&mut shots), None);
}

#[test]
fn every_failure_has_its_notice() {
    let mut shots = shots();
    for reason in [
        Reason::FolderNotFound,
        Reason::NoPermission,
        Reason::DiskFull,
        Reason::WriteError,
        Reason::ImageError,
    ] {
        for copied in [true, false] {
            take(&mut shots).unwrap();
            let notice = notice(&mut shots, written(Err(reason), copied));
            if copied {
                assert_eq!(notice, EventNotice::CopiedNotSaved(reason));
                assert_eq!(notice.kind(), "copied-not-saved");
                assert_eq!(notice.action(), Some(NoticeAction::Settings));
            } else {
                assert_eq!(notice, EventNotice::Failed(reason));
                assert_eq!(notice.kind(), "failed");
                assert_eq!(notice.action(), None);
            }
        }
    }
    assert_eq!(shots.waiting, 0);
}

#[test]
fn a_taken_frame_plays_the_sound_then_is_written() {
    let mut shots = shots();
    let asked = Instant::now();
    handle_at(&mut shots, Event::Take, asked);
    let frame = Arc::new(Frame::new(
        1,
        1,
        capture::PixelFormat::Rgba,
        vec![capture::Plane {
            bytes: vec![0, 0, 0, 255].into(),
            stride: 4,
        }],
        capture::Matrix::Bt709,
        capture::Range::Full,
        asked,
        asked,
        1,
    ));
    let outs = handle_at(
        &mut shots,
        Event::Frame {
            serial: 1,
            frame: Some(frame),
        },
        asked + Duration::from_millis(14),
    );
    assert!(matches!(
        outs.as_slice(),
        [
            Out::Tell(Note::PlaySound(Sound::Screenshot)),
            Out::Do(Command::Write {
                serial: 1,
                image: Image::Frame(_),
                taken,
                wall,
                folder,
            })
        ] if *taken == Duration::from_millis(14) && *wall == SystemTime::UNIX_EPOCH && folder == "/shots"
    ));
    // Still under way until written.
    assert_eq!(shots.waiting, 1);
    assert!(shots.asked.is_empty());
}

#[test]
fn an_output_screenshot_needs_its_output_running() {
    let mut shots = shots();
    for (output, wanted) in [
        (Consumer::Recording, EventNotice::NotRecording),
        (Consumer::Live, EventNotice::NotLive),
    ] {
        let outs = handle(&mut shots, Event::TakeOutput(output));
        assert!(matches!(outs.as_slice(), [Out::Tell(Note::ShowNotice(notice))] if *notice == wanted));
    }
    // Running: its pipeline is asked for its frame at once.
    let mut facts = Facts::default();
    facts.recording.phase = crate::features::recording::logic::Phase::Recording;
    let outs = handle_with(
        &mut shots,
        Event::TakeOutput(Consumer::Recording),
        Instant::now(),
        &facts,
    );
    assert!(matches!(
        outs.as_slice(),
        [Out::Do(Command::AskStill(Consumer::Recording))]
    ));
    // Between an Apply's two pipelines: nothing, and nothing counted.
    let outs = handle(
        &mut shots,
        Event::OutputAsked {
            output: Consumer::Live,
            pipeline: false,
        },
    );
    assert!(outs.is_empty());
    assert_eq!(shots.waiting, 0);
}

#[test]
fn an_output_screenshot_pairs_its_frame_then_flashes_and_writes() {
    let mut shots = shots();
    let ask = |shots: &mut Screenshot, output| handle(shots, Event::OutputAsked { output, pipeline: true });
    let still = |shots: &mut Screenshot, output, still| handle(shots, Event::Still { output, still });
    // The executor asked the pipeline: nothing more to do until its frame comes.
    assert!(ask(&mut shots, Consumer::Recording).is_empty());
    assert!(ask(&mut shots, Consumer::Live).is_empty());
    assert_eq!(shots.waiting, 2);
    let outs = still(&mut shots, Consumer::Live, Some(a_still()));
    assert!(matches!(
        outs.as_slice(),
        [
            Out::Do(Command::Flash),
            Out::Tell(Note::PlaySound(Sound::Screenshot)),
            Out::Do(Command::Write {
                serial: 2,
                image: Image::Still(_, Consumer::Live),
                ..
            })
        ]
    ));
    // No frame from the output: no notice.
    assert!(still(&mut shots, Consumer::Recording, None).is_empty());
    assert_eq!(shots.waiting, 1);
    // The output's screenshots count with the preview's; a refused one's frame is dropped.
    for _ in 0..3 {
        ask(&mut shots, Consumer::Recording);
    }
    assert!(ask(&mut shots, Consumer::Recording).is_empty());
    assert_eq!(take(&mut shots), None);
    assert_eq!(shots.waiting, 4);
    for _ in 0..3 {
        still(&mut shots, Consumer::Recording, Some(a_still()));
    }
    assert!(still(&mut shots, Consumer::Recording, Some(a_still())).is_empty());
    assert!(still(&mut shots, Consumer::Live, Some(a_still())).is_empty());
}

#[test]
fn screenshot_every_asks_on_its_times() {
    let start = Instant::now();
    let every = Duration::from_millis(250);
    let mut shots = Screenshot::new(Some(every), start, false);
    assert_eq!(shots.next_wake(), Some(start + every));
    assert!(handle_at(&mut shots, Event::Tick, start).is_empty());
    let late = start + every + Duration::from_millis(5);
    assert!(matches!(
        handle_at(&mut shots, Event::Tick, late).as_slice(),
        [Out::Tell(Note::ScreenshotDue)]
    ));
    assert_eq!(shots.next_wake(), Some(late + every));
    let mut none = Screenshot::new(None, start, false);
    assert_eq!(none.next_wake(), None);
    assert!(handle_at(&mut none, Event::Tick, late).is_empty());
}

#[test]
fn exiting_stops_the_worker() {
    let mut shots = shots();
    assert!(matches!(
        handle(&mut shots, Event::Exiting).as_slice(),
        [Out::Do(Command::Stop)]
    ));
}

#[test]
fn short_folders_stay_whole() {
    let windows = r"C:\Users\clandini\Pictures\CapturaX";
    assert_eq!(shorten(windows, '\\'), windows);
    assert_eq!(shorten("/home/me/Pictures/CapturaX", '/'), "/home/me/Pictures/CapturaX");
}

#[test]
fn long_folders_keep_their_start_and_end() {
    assert_eq!(
        shorten(r"D:\Arquivos\Mídia\Capturas de tela\Jogos\2026\PlayStation 5", '\\'),
        r"D:\Arquivos\…\Jogos\2026\PlayStation 5"
    );
    assert_eq!(
        shorten("/home/carlos/Documentos/Projetos/Vídeos/Capturas/CapturaX", '/'),
        "/home/carlos/…/Vídeos/Capturas/CapturaX"
    );
    assert_eq!(
        shorten(r"\\server\share\equipe\mídia\capturas\CapturaX 2026", '\\'),
        r"\\server\share\…\capturas\CapturaX 2026"
    );
    // A last folder too long to fit is kept whole; the panel elides what does not fit.
    let long = "/home/me/a/b/a folder whose name alone is longer than the limit";
    assert_eq!(
        shorten(long, '/'),
        "/home/me/…/a folder whose name alone is longer than the limit"
    );
    // Nothing to take out between the start and the last folder.
    let two = "/home/me/a folder whose name alone is longer than the limit";
    assert_eq!(shorten(two, '/'), two);
}

#[test]
fn a_picked_folder_loses_its_trailing_separator_but_a_root_keeps_it() {
    assert_eq!(picked_folder("/mnt/capxusb/"), "/mnt/capxusb");
    assert_eq!(picked_folder("/mnt/capxusb//"), "/mnt/capxusb");
    assert_eq!(picked_folder("/home/me/Shots"), "/home/me/Shots");
    assert_eq!(picked_folder("/"), "/");
    assert_eq!(picked_folder("//"), "/");
    assert_eq!(picked_folder(r"D:\Shots\"), r"D:\Shots");
    assert_eq!(picked_folder(r"C:\"), r"C:\");
    assert_eq!(picked_folder("C:"), "C:");
    assert_eq!(picked_folder(r"\\server\share\"), r"\\server\share");
}
