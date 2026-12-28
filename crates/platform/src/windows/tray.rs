//! Tray on Windows: `tray-icon` (Shell_NotifyIcon) with a `muda` menu, on a `tray` thread of their
//! own (reliability research R11). An open menu runs its own message loop on the thread that made
//! the icon, until it closes: on the main thread that would stop the app's work.

use std::io;
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Mutex, Once, PoisonError};
use std::thread::JoinHandle;

use tray_icon::menu::{MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, PostMessageW, SM_CXSMICON, WM_CANCELMODE, WM_NULL,
};

use crate::tray::{Activity, Handler, IconImage, Labels, TrayEvent, pick};

const OPEN: &str = "open";
const QUIT: &str = "quit";
const RECORD: &str = "record";
const LIVE: &str = "live";

/// Where the library's handlers forward to. `tray-icon` and `muda` keep their handlers in
/// set-once cells, so they are installed once and this slot follows the current tray.
static HANDLER: Mutex<Option<Arc<Handler>>> = Mutex::new(None);
static INSTALL: Once = Once::new();

fn send(event: TrayEvent) {
    let handler = HANDLER.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(handler) = handler {
        handler(event);
    }
}

fn install_handlers() {
    INSTALL.call_once(|| {
        TrayIconEvent::set_event_handler(Some(|event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                send(TrayEvent::Open);
            }
        }));
        MenuEvent::set_event_handler(Some(|event: MenuEvent| match event.id.as_ref() {
            OPEN => send(TrayEvent::Open),
            QUIT => send(TrayEvent::Quit),
            RECORD => send(TrayEvent::Record),
            LIVE => send(TrayEvent::Live),
            _ => {}
        }));
    });
}

/// `&` marks an access key in Windows menus; texts show it as is.
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// A thread that owns a window and takes changes to what it made. They wait while a menu is open:
/// its message loop runs inside the dispatch of one message, and the queue is read between messages.
struct Pump<C> {
    /// The window's `HWND`, as a number so it can cross threads.
    window: isize,
    /// `None` once dropping: the closed channel ends the thread.
    changes: Option<mpsc::Sender<C>>,
    thread: Option<JoinHandle<()>>,
}

impl<C: Send + 'static> Pump<C> {
    /// Runs `make` on a new thread and returns once it is done, with its error if it failed.
    /// `make` returns what the thread owns and its window; what it owns drops on the thread.
    fn start<T>(
        name: &str,
        make: impl FnOnce() -> io::Result<(T, HWND)> + Send + 'static,
        apply: impl Fn(&mut T, C) + Send + 'static,
    ) -> io::Result<Self> {
        let (changes, inbox) = mpsc::channel();
        let (made_tx, made_rx) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new().name(name.into()).spawn(move || {
            let mut owned = match make() {
                Ok((owned, window)) => {
                    let _ = made_tx.send(Ok(window as isize));
                    owned
                }
                Err(err) => {
                    let _ = made_tx.send(Err(err));
                    return;
                }
            };
            let mut msg = MSG::default();
            // SAFETY: `msg` is a local MSG; GetMessageW returns 0 on WM_QUIT and -1 on an error.
            while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                // SAFETY: a message GetMessageW filled.
                unsafe { DispatchMessageW(&msg) };
                // After every message, not only a change's own: an open menu's loop takes those.
                // `tray-icon` posts a WM_NULL when its menu closes, which brings the thread here.
                loop {
                    match inbox.try_recv() {
                        Ok(change) => apply(&mut owned, change),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => return,
                    }
                }
            }
        })?;
        let window = made_rx.recv().map_err(other)??;
        Ok(Self {
            window,
            changes: Some(changes),
            thread: Some(thread),
        })
    }

    /// Asks for a change; never waits for it.
    fn send(&self, change: C) {
        if let Some(changes) = &self.changes
            && changes.send(change).is_ok()
        {
            // SAFETY: plain call; a window that is gone makes it fail, which is harmless.
            unsafe { PostMessageW(self.window as HWND, WM_NULL, 0, 0) };
        }
    }
}

impl<C> Drop for Pump<C> {
    /// Closes an open menu and waits for the thread, so what it owns is gone on return.
    fn drop(&mut self) {
        // Closed before the message, so the thread finds it closed after any menu.
        self.changes = None;
        // SAFETY: plain call; a window that is gone makes it fail, which is harmless.
        unsafe { PostMessageW(self.window as HWND, WM_CANCELMODE, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

enum Change {
    Labels(Labels),
    Activity(Activity),
}

pub(crate) struct Tray(Pump<Change>);

impl Tray {
    pub(crate) fn create(icons: &[Vec<IconImage<'_>>; 4], labels: &Labels, handler: Handler) -> io::Result<Self> {
        // The notification area's icon size at the system's scale.
        // SAFETY: plain queries with no pointers.
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
        let size = u32::try_from(size).unwrap_or(16);
        let image = |icons: &[IconImage<'_>]| -> io::Result<(Vec<u8>, u32)> {
            let image = pick(icons, size).ok_or_else(|| other("no icon"))?;
            Ok((image.rgba.to_vec(), image.size))
        };
        let [idle, recording, streaming, both] = icons;
        let images = [image(idle)?, image(recording)?, image(streaming)?, image(both)?];
        let labels = labels.clone();

        install_handlers();
        *HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(handler));
        let make = move || {
            let shown = Shown::create(images, labels)?;
            let window = shown.icon.window_handle();
            Ok((shown, window))
        };
        Pump::start("tray", make, |shown: &mut Shown, change| match change {
            Change::Labels(labels) => shown.set_labels(labels),
            Change::Activity(activity) => shown.set_activity(activity),
        })
        .map(Self)
    }

    pub(crate) fn set_labels(&self, labels: &Labels) {
        self.0.send(Change::Labels(labels.clone()));
    }

    pub(crate) fn set_activity(&self, activity: Activity) {
        self.0.send(Change::Activity(activity));
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // The icon itself goes when the pump drops; no event reaches the old handler after this.
        *HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// The icon and its menu, owned by the `tray` thread.
struct Shown {
    icon: TrayIcon,
    open: MenuItem,
    record: MenuItem,
    live: MenuItem,
    quit: MenuItem,
    /// One per activity, in the order of `Activity::ALL`.
    images: [tray_icon::Icon; 4],
    labels: Labels,
    activity: Activity,
}

impl Shown {
    /// `images`: RGBA and size, one per activity.
    fn create(images: [(Vec<u8>, u32); 4], labels: Labels) -> io::Result<Self> {
        let image = |(rgba, size)| tray_icon::Icon::from_rgba(rgba, size, size).map_err(other);
        let [idle, recording, streaming, both] = images;
        let images = [image(idle)?, image(recording)?, image(streaming)?, image(both)?];

        let open = MenuItem::with_id(OPEN, menu_text(&labels.open), true, None);
        let record = MenuItem::with_id(RECORD, menu_text(&labels.record), true, None);
        let live = MenuItem::with_id(LIVE, menu_text(&labels.live), true, None);
        let quit = MenuItem::with_id(QUIT, menu_text(&labels.quit), true, None);
        let separator = PredefinedMenuItem::separator();
        let menu = tray_icon::menu::Menu::with_items(&[&open, &record, &live, &separator, &quit]).map_err(other)?;
        let icon = TrayIconBuilder::new()
            .with_icon(images[Activity::Idle as usize].clone())
            .with_tooltip(&labels.title)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(other)?;
        Ok(Self {
            icon,
            open,
            record,
            live,
            quit,
            images,
            labels,
            activity: Activity::Idle,
        })
    }

    fn set_labels(&mut self, labels: Labels) {
        self.labels = labels;
        self.open.set_text(menu_text(&self.labels.open));
        self.quit.set_text(menu_text(&self.labels.quit));
        self.show_items();
        if let Err(e) = self.icon.set_tooltip(Some(&self.labels.title)) {
            log::warn!("tray tooltip: {e}");
        }
    }

    fn set_activity(&mut self, activity: Activity) {
        self.activity = activity;
        let image = self.images[activity as usize].clone();
        if let Err(e) = self.icon.set_icon(Some(image)) {
            log::warn!("tray icon: {e}");
        }
        self.show_items();
    }

    /// The Record and Live items' texts for what runs.
    fn show_items(&self) {
        self.record.set_text(menu_text(self.labels.record_item(self.activity)));
        self.live.set_text(menu_text(self.labels.live_item(self.activity)));
    }
}

pub(crate) fn available() -> bool {
    true
}

pub(crate) fn watch(_on_change: impl Fn(bool) + Send + 'static) {}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, RegisterClassW, SendNotifyMessageW, WM_APP,
        WNDCLASSW,
    };

    use super::*;

    /// Opens the test window's "menu": a message loop inside its procedure, as `TrackPopupMenu` runs.
    const OPEN_MENU: u32 = WM_APP;
    const CLOSE_MENU: u32 = WM_APP + 1;
    /// Answered with [`Seen::Reached`]: every message posted before it was taken.
    const REACH: u32 = WM_APP + 2;
    const WAIT: Duration = Duration::from_secs(10);

    #[derive(Debug, PartialEq, Eq)]
    enum Seen {
        MenuOpen,
        Reached,
        Applied(u32),
        Removed,
    }

    thread_local! {
        static SEEN: RefCell<Option<mpsc::Sender<Seen>>> = const { RefCell::new(None) };
        static MENU: Cell<bool> = const { Cell::new(false) };
    }

    /// A test that failed no longer listens: ignored, so its own failure is the one shown.
    fn seen(what: Seen) {
        SEEN.with_borrow(|seen| {
            if let Some(seen) = seen {
                let _ = seen.send(what);
            }
        });
    }

    unsafe extern "system" fn menu_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match message {
            OPEN_MENU => {
                MENU.set(true);
                seen(Seen::MenuOpen);
                let mut msg = MSG::default();
                // SAFETY: `msg` is a local MSG.
                while MENU.get() && unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                    // SAFETY: a message GetMessageW filled.
                    unsafe { DispatchMessageW(&msg) };
                }
                // As `tray-icon` does after its menu.
                // SAFETY: this thread's window.
                unsafe { PostMessageW(window, WM_NULL, 0, 0) };
            }
            CLOSE_MENU | WM_CANCELMODE => MENU.set(false),
            REACH => seen(Seen::Reached),
            // SAFETY: the arguments of this call.
            _ => return unsafe { DefWindowProcW(window, message, w, l) },
        }
        0
    }

    struct TestWindow(HWND);

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: made by this thread.
            unsafe { DestroyWindow(self.0) };
            seen(Seen::Removed);
        }
    }

    /// A pump with a window nobody sees, and what happens on its thread.
    fn pump() -> (Pump<u32>, mpsc::Receiver<Seen>) {
        let (tx, rx) = mpsc::channel();
        let make = move || {
            SEEN.set(Some(tx));
            let name = windows_sys::core::w!("capturax_tray_test");
            let class = WNDCLASSW {
                lpfnWndProc: Some(menu_proc),
                lpszClassName: name,
                ..Default::default()
            };
            let null = std::ptr::null_mut();
            // SAFETY: the class name is static; a second registration fails, which is harmless.
            let window = unsafe {
                RegisterClassW(&class);
                CreateWindowExW(0, name, name, 0, 0, 0, 0, 0, HWND_MESSAGE, null, null, std::ptr::null())
            };
            if window.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok((TestWindow(window), window))
        };
        let pump = Pump::start("tray test", make, |_: &mut TestWindow, n| seen(Seen::Applied(n))).unwrap();
        (pump, rx)
    }

    fn open_menu(pump: &Pump<u32>, rx: &mpsc::Receiver<Seen>) {
        // Sent, not posted: then the menu runs inside GetMessageW, the harder case.
        // SAFETY: plain call; it does not wait.
        unsafe { SendNotifyMessageW(pump.window as HWND, OPEN_MENU, 0, 0) };
        assert_eq!(rx.recv_timeout(WAIT), Ok(Seen::MenuOpen));
    }

    fn post(pump: &Pump<u32>, message: u32) {
        // SAFETY: plain call.
        unsafe { PostMessageW(pump.window as HWND, message, 0, 0) };
    }

    #[test]
    fn a_change_is_applied_at_once_without_a_menu() {
        let (pump, rx) = pump();
        pump.send(1);
        assert_eq!(rx.recv_timeout(WAIT), Ok(Seen::Applied(1)));
    }

    #[test]
    fn changes_wait_for_an_open_menu_and_none_is_lost() {
        let (pump, rx) = pump();
        open_menu(&pump, &rx);
        pump.send(1);
        pump.send(2);
        post(&pump, REACH);
        assert_eq!(rx.recv_timeout(WAIT), Ok(Seen::Reached), "applied with the menu open");
        post(&pump, CLOSE_MENU);
        assert_eq!(rx.recv_timeout(WAIT), Ok(Seen::Applied(1)));
        assert_eq!(rx.recv_timeout(WAIT), Ok(Seen::Applied(2)));
    }

    #[test]
    fn dropping_closes_an_open_menu_and_removes_the_icon_before_returning() {
        let (pump, rx) = pump();
        open_menu(&pump, &rx);
        let (done_tx, done_rx) = mpsc::channel();
        std::thread::spawn(move || {
            drop(pump);
            // What was already seen when the drop returned.
            let _ = done_tx.send(rx.try_recv());
        });
        assert_eq!(done_rx.recv_timeout(WAIT), Ok(Ok(Seen::Removed)));
    }

    #[test]
    fn a_failure_to_make_the_icon_is_returned() {
        let made = Pump::<u32>::start("tray test", || Err::<((), HWND), _>(other("no icon")), |(), _| {});
        assert_eq!(made.err().unwrap().to_string(), "no icon");
    }

    #[test]
    fn ampersands_show_as_typed() {
        assert_eq!(menu_text("Open"), "Open");
        assert_eq!(menu_text("Save & quit"), "Save && quit");
    }
}
