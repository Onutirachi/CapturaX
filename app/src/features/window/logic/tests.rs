use std::time::SystemTime;

use super::*;
use crate::core::Os;

fn handle_with(window: &mut Window, event: Event, now: Instant, tray_shown: bool) -> Outs {
    handle_in(window, event, now, tray_shown, &Settings::default())
}

fn handle_in(window: &mut Window, event: Event, now: Instant, tray_shown: bool, settings: &Settings) -> Outs {
    let facts = Facts {
        tray_shown,
        ..Facts::default()
    };
    let ctx = Ctx {
        now,
        wall: SystemTime::UNIX_EPOCH,
        settings,
        facts: &facts,
        os: Os::Windows,
    };
    window.handle(event, &ctx)
}

fn handle_at(window: &mut Window, event: Event, now: Instant) -> Outs {
    handle_with(window, event, now, true)
}

/// A window opened at `start`, its first UI handed over then.
fn opened(start: Instant) -> Window {
    let mut window = Window::new(start);
    assert_eq!(handle_at(&mut window, Event::Opened, start), [Out::Do(Command::Attach)]);
    window
}

fn draw(edge: Option<Edge>) -> Out<Command, Edit> {
    Out::Do(Command::Draw {
        backdrop: Look::from(&Settings::default().preview),
        edge,
    })
}

fn facts(window: &Window) -> Facts {
    let mut facts = Facts::default();
    window.publish(&mut facts);
    facts
}

const MS: Duration = Duration::from_millis(1);

#[test]
fn title_bar_buttons_act_on_an_open_window_and_redraw() {
    let start = Instant::now();
    let mut closed = Window::new(start);
    assert!(handle_at(&mut closed, Event::Action(Action::Minimize), start).is_empty());
    let mut window = opened(start);
    for (action, command) in [
        (Action::Minimize, Command::Minimize),
        (Action::ToggleMaximize, Command::ToggleMaximize),
        (Action::ToggleFullscreen, Command::ReadFullscreen),
        (Action::StartMove, Command::StartMove),
    ] {
        assert_eq!(
            handle_at(&mut window, Event::Action(action), start),
            [Out::Do(command), Out::Do(Command::Redraw)]
        );
    }
}

#[test]
fn closing_hides_in_the_tray_or_quits_without_one() {
    let start = Instant::now();
    let mut window = opened(start);
    assert_eq!(
        handle_at(&mut window, Event::Action(Action::Close), start),
        [
            Out::Tell(Note::WindowHidden),
            Out::Do(Command::Hide),
            Out::Do(Command::Redraw)
        ]
    );
    assert_eq!(
        handle_with(&mut window, Event::Action(Action::Close), start, false),
        [Out::Tell(Note::QuitAsked), Out::Do(Command::Redraw)]
    );
}

#[test]
fn the_snap_flyout_lights_the_maximize_button() {
    let mut window = opened(Instant::now());
    let now = Instant::now();
    assert_eq!(
        handle_at(&mut window, Event::SnapHover(true), now),
        [Out::Do(Command::SnapHover(true)), Out::Do(Command::Redraw)]
    );
    assert_eq!(
        handle_at(&mut window, Event::SnapPress(false), now),
        [Out::Do(Command::SnapPress(false)), Out::Do(Command::Redraw)]
    );
}

#[test]
fn fullscreen_enters_at_once_and_leaves_two_refreshes_later() {
    let start = Instant::now();
    let mut window = opened(start);
    assert_eq!(
        handle_at(&mut window, Event::Fullscreen(true), start),
        [Out::Do(Command::ApplyFullscreen(true)), Out::Do(Command::Cursor(None))]
    );
    assert_eq!(
        handle_at(&mut window, Event::Fullscreen(false), start),
        [Out::Do(Command::HoldPresents)]
    );
    // A second ask while leaving changes nothing.
    assert!(handle_at(&mut window, Event::Fullscreen(false), start).is_empty());
    assert_eq!(window.next_wake(), Some(start + 2 * DEFAULT_REFRESH));
    assert!(handle_at(&mut window, Event::Tick, start + 31 * MS).is_empty());
    assert_eq!(
        handle_at(&mut window, Event::Tick, start + 32 * MS),
        [Out::Do(Command::ApplyFullscreen(false)), Out::Do(Command::Cursor(None))]
    );
    assert_eq!(window.next_wake(), None);
    // The first size after leaving is drawn at once.
    let outs = handle_at(&mut window, Event::Resized, start + 33 * MS);
    assert_eq!(outs.last(), Some(&draw(None)));
}

#[test]
fn fullscreen_needs_an_open_window() {
    let start = Instant::now();
    let mut window = Window::new(start);
    assert!(handle_at(&mut window, Event::Fullscreen(true), start).is_empty());
}

#[test]
fn the_leave_deadline_follows_the_monitor_s_refresh() {
    let start = Instant::now();
    let mut window = opened(start);
    let refresh = Duration::from_micros(6944);
    handle_at(
        &mut window,
        Event::Refresh {
            refresh,
            monitor: Some(refresh),
        },
        start,
    );
    assert_eq!(facts(&window).monitor_refresh, Some(refresh));
    handle_at(&mut window, Event::Fullscreen(false), start);
    assert_eq!(window.next_wake(), Some(start + 2 * refresh));
}

#[test]
fn own_keys_follow_the_escape_order() {
    assert_eq!(
        own_key(OwnKey::F11, true, None, true, false),
        Some(Event::Fullscreen(true))
    );
    assert_eq!(
        own_key(OwnKey::F11, false, None, false, true),
        Some(Event::Fullscreen(false))
    );
    assert_eq!(own_key(OwnKey::Escape, true, None, true, true), None);
    assert_eq!(
        own_key(OwnKey::Escape, false, None, true, true),
        Some(Event::ClosePanels)
    );
    assert_eq!(
        own_key(OwnKey::Escape, false, None, false, true),
        Some(Event::Fullscreen(false))
    );
    assert_eq!(own_key(OwnKey::Escape, false, None, false, false), None);
    // A sheet closes before its panel; an open menu still takes Escape first.
    assert_eq!(
        own_key(OwnKey::Escape, false, Some(Panel::Stream), true, true),
        Some(Event::SheetEscaped(Panel::Stream))
    );
    assert_eq!(own_key(OwnKey::Escape, true, Some(Panel::Record), true, false), None);
    let mut window = opened(Instant::now());
    assert_eq!(
        handle_at(&mut window, Event::ClosePanels, Instant::now()),
        [Out::Do(Command::ClosePanels)]
    );
    assert_eq!(
        handle_at(&mut window, Event::SheetEscaped(Panel::Record), Instant::now()),
        [Out::Tell(Note::SheetEscaped(Panel::Record))]
    );
}

#[test]
fn showing_at_start_draws_before_the_window_shows() {
    let start = Instant::now();
    let mut window = opened(start);
    assert_eq!(
        handle_at(&mut window, Event::Show(Showing::Start), start),
        [
            draw(None),
            Out::Do(Command::Show(Showing::Start)),
            Out::Tell(Note::WindowShown)
        ]
    );
    assert_eq!(
        handle_at(&mut window, Event::Show(Showing::Again), start),
        [Out::Do(Command::Show(Showing::Again)), Out::Tell(Note::WindowShown)]
    );
}

#[test]
fn a_start_with_the_system_opens_the_window_when_no_panel_comes() {
    let start = Instant::now();
    let mut window = opened(start);
    assert!(handle_with(&mut window, Event::AwaitTray, start, false).is_empty());
    assert_eq!(window.next_wake(), Some(start + TRAY_WAIT));
    assert!(handle_with(&mut window, Event::Tick, start + TRAY_WAIT - MS, false).is_empty());
    assert_eq!(
        handle_with(&mut window, Event::Tick, start + TRAY_WAIT, false),
        [Out::Tell(Note::TrayMissing)]
    );
    // Once: a panel at 20 s only brings the icon.
    assert_eq!(window.next_wake(), None);
    let later = start + 2 * TRAY_WAIT;
    assert!(handle_at(&mut window, Event::TrayShown, later).is_empty());
    assert!(handle_at(&mut window, Event::Tick, later).is_empty());
}

#[test]
fn a_start_with_the_system_stays_in_the_tray_when_the_panel_comes_in_time() {
    let start = Instant::now();
    let mut window = opened(start);
    handle_with(&mut window, Event::AwaitTray, start, false);
    assert!(handle_at(&mut window, Event::TrayShown, start + TRAY_WAIT / 2).is_empty());
    assert_eq!(window.next_wake(), None);
    // Also when the panel is gone again at 10 s.
    assert!(handle_with(&mut window, Event::Tick, start + TRAY_WAIT, false).is_empty());
}

#[test]
fn a_window_asked_for_ends_the_wait_for_the_panel() {
    let start = Instant::now();
    let mut window = opened(start);
    handle_with(&mut window, Event::AwaitTray, start, false);
    handle_with(&mut window, Event::Show(Showing::Again), start + MS, false);
    assert!(handle_with(&mut window, Event::Tick, start + TRAY_WAIT, false).is_empty());
}

#[test]
fn a_window_that_cannot_hide_goes_and_comes_back_as_it_was() {
    let start = Instant::now();
    let mut window = opened(start);
    handle_at(&mut window, Event::Fullscreen(true), start);
    handle_at(&mut window, Event::Moved, start);
    assert_eq!(
        handle_at(&mut window, Event::Unhidable { fullscreen: true }, start),
        [
            Out::Do(Command::ReadPlacement),
            Out::Do(Command::Forget),
            Out::Tell(Note::WindowGone)
        ]
    );
    assert!(facts(&window).window_gone);
    // Gone: the title bar does nothing until it is made again.
    assert!(handle_at(&mut window, Event::Action(Action::Close), start).is_empty());
    assert_eq!(handle_at(&mut window, Event::Opened, start), [Out::Do(Command::Attach)]);
    assert_eq!(
        handle_at(&mut window, Event::Show(Showing::Reopen), start),
        [
            Out::Do(Command::ApplyFullscreen(true)),
            Out::Do(Command::Cursor(None)),
            draw(None),
            Out::Do(Command::Show(Showing::Reopen)),
            Out::Tell(Note::WindowShown)
        ]
    );
    assert!(!facts(&window).window_gone);
}

#[test]
fn a_window_gone_while_leaving_fullscreen_comes_back_windowed() {
    let start = Instant::now();
    let mut window = opened(start);
    handle_at(&mut window, Event::Fullscreen(true), start);
    handle_at(&mut window, Event::Fullscreen(false), start);
    // Nothing moved since the last save: no placement is read.
    assert_eq!(
        handle_at(&mut window, Event::Unhidable { fullscreen: true }, start),
        [Out::Do(Command::Forget), Out::Tell(Note::WindowGone)]
    );
    assert_eq!(window.next_wake(), None);
    handle_at(&mut window, Event::Opened, start);
    assert_eq!(
        handle_at(&mut window, Event::Show(Showing::Reopen), start).first(),
        Some(&draw(None))
    );
}

#[test]
fn focus_tells_the_others_and_shows_the_window_back() {
    let mut window = opened(Instant::now());
    let now = Instant::now();
    assert_eq!(
        handle_at(&mut window, Event::Focused(true), now),
        [
            Out::Tell(Note::WindowFocus(true)),
            Out::Do(Command::UpdateShown),
            Out::Tell(Note::WindowShown)
        ]
    );
    assert_eq!(
        handle_at(&mut window, Event::Focused(false), now),
        [Out::Tell(Note::WindowFocus(false))]
    );
}

#[test]
fn a_resize_is_drawn_at_most_once_per_refresh() {
    let start = Instant::now();
    let mut window = opened(start);
    let shown = [
        Out::Do(Command::UpdateShown),
        Out::Tell(Note::WindowShown),
        Out::Do(Command::Size),
    ];
    let outs = handle_at(&mut window, Event::Resized, start + MS);
    assert_eq!(outs[..3], shown);
    assert_eq!(outs[3], Out::Do(Command::Redraw));
    let outs = handle_at(&mut window, Event::Resized, start + 16 * MS);
    assert_eq!(outs[3], draw(None));
    handle_at(
        &mut window,
        Event::Drawn {
            sent: true,
            animating: false,
        },
        start + 16 * MS,
    );
    assert_eq!(
        handle_at(&mut window, Event::Resized, start + 20 * MS)[3],
        Out::Do(Command::Redraw)
    );
}

#[test]
fn a_redraw_waits_for_the_refresh() {
    let start = Instant::now();
    let mut window = opened(start);
    assert!(handle_at(&mut window, Event::Redraw, start + MS).is_empty());
    assert_eq!(handle_at(&mut window, Event::Redraw, start + 16 * MS), [draw(None)]);
    // Nothing sent: the last image's time stays.
    handle_at(
        &mut window,
        Event::Drawn {
            sent: false,
            animating: false,
        },
        start + 16 * MS,
    );
    assert_eq!(handle_at(&mut window, Event::Redraw, start + 17 * MS), [draw(None)]);
}

#[test]
fn idle_saves_a_changed_placement_and_draws_when_due() {
    let start = Instant::now();
    let mut window = opened(start);
    assert!(handle_at(&mut window, Event::Idle { animating: false }, start + MS).is_empty());
    // Not due: the UI waits for its refresh.
    assert_eq!(window.next_wake(), Some(start + DEFAULT_REFRESH));
    assert_eq!(
        handle_at(&mut window, Event::Moved, start + MS),
        [Out::Do(Command::Moved)]
    );
    assert_eq!(
        handle_at(&mut window, Event::Idle { animating: false }, start + 16 * MS),
        [Out::Do(Command::Settle), draw(None)]
    );
    // Due and drawn, nothing animating: nothing to wait for.
    assert_eq!(window.next_wake(), None);
    handle_at(
        &mut window,
        Event::Drawn {
            sent: true,
            animating: true,
        },
        start + 16 * MS,
    );
    // The update started an animation: its next frame one refresh later.
    assert_eq!(window.next_wake(), Some(start + 32 * MS));
    assert_eq!(
        handle_at(&mut window, Event::Idle { animating: true }, start + 32 * MS),
        [draw(None)]
    );
    assert_eq!(window.next_wake(), Some(start + 32 * MS));
}

#[test]
fn a_placement_read_is_saved_unless_fullscreen_or_minimized() {
    let mut window = opened(Instant::now());
    let placed = Placed {
        fullscreen: false,
        minimized: Some(false),
        maximized: false,
        size: (1280, 720),
        scale: 1.0,
        position: Some((10, 20)),
        monitor: Some("DISPLAY1".into()),
    };
    let outs = handle_at(&mut window, Event::Placed(placed.clone()), Instant::now());
    assert_eq!(outs, [Out::Save(Edit::Placement(placed.clone()))]);
    let mut settings = Settings::default();
    Edit::Placement(placed.clone()).apply(&mut settings);
    assert_eq!(
        (
            settings.window.width,
            settings.window.x,
            settings.window.monitor.as_deref()
        ),
        (1280, Some(10), Some("DISPLAY1"))
    );
    let fullscreen = Placed {
        fullscreen: true,
        ..placed
    };
    assert!(handle_at(&mut window, Event::Placed(fullscreen), Instant::now()).is_empty());
}

#[test]
fn the_pointer_on_an_edge_resizes_on_a_press() {
    let mut window = opened(Instant::now());
    let now = Instant::now();
    assert!(handle_at(&mut window, Event::ResizePress, now).is_empty());
    let on_edge = Event::Pointer {
        position: (2.0, 300.0),
        size: (1000, 600),
        scale: 1.0,
        resizable: true,
    };
    assert_eq!(
        handle_at(&mut window, on_edge, now),
        [Out::Do(Command::Cursor(Some(Edge::West)))]
    );
    assert!(facts(&window).window_edge);
    assert_eq!(
        handle_at(&mut window, Event::ResizePress, now),
        [Out::Do(Command::DragResize(Edge::West))]
    );
    assert_eq!(
        handle_at(&mut window, Event::PointerSeen, now),
        [Out::Do(Command::Cursor(Some(Edge::West)))]
    );
    // The next draw sets the cursor from the same edge.
    assert_eq!(
        handle_at(&mut window, Event::Show(Showing::Start), now)[0],
        draw(Some(Edge::West))
    );
    // Fullscreen leaves the edge.
    handle_at(&mut window, Event::Fullscreen(true), now);
    assert!(!facts(&window).window_edge);
}

#[test]
fn the_draw_takes_the_saved_backdrop() {
    let start = Instant::now();
    let mut window = opened(start);
    let mut settings = Settings::default();
    settings.preview.background = settings::Background::Black;
    let black = Look::from(&settings.preview);
    assert!(black.black);
    assert_eq!(
        handle_in(&mut window, Event::Redraw, start + 16 * MS, true, &settings),
        [Out::Do(Command::Draw {
            backdrop: black,
            edge: None
        })]
    );
}

#[test]
fn scale_and_exit_reach_the_executor() {
    let mut window = opened(Instant::now());
    let now = Instant::now();
    assert_eq!(
        handle_at(&mut window, Event::Scale(1.5), now),
        [Out::Do(Command::Scale(1.5))]
    );
    assert_eq!(handle_at(&mut window, Event::Exiting, now), [Out::Do(Command::Detach)]);
}

#[test]
fn the_monitor_is_read_again_while_unknown() {
    let mut window = opened(Instant::now());
    assert_eq!(
        handle_at(&mut window, Event::MonitorCheck, Instant::now()),
        [Out::Do(Command::ReadMonitor)]
    );
}

#[test]
fn a_start_with_the_system_stays_hidden_only_with_an_icon_or_a_panel_to_wait_for() {
    assert_eq!(start(true, true, false), Start::Hidden);
    assert_eq!(start(true, false, true), Start::AwaitTray);
    assert_eq!(start(true, false, false), Start::Window);
    for (shown, waits) in [(true, false), (false, true), (false, false)] {
        assert_eq!(start(false, shown, waits), Start::Window);
    }
}
