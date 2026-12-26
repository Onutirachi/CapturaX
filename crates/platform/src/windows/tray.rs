//! Tray on Windows: `tray-icon` (Shell_NotifyIcon) with a `muda` menu, driven by the winit
//! loop's message pump (research R11).

use std::io;
use std::sync::{Arc, Mutex, Once, PoisonError};

use tray_icon::menu::{MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;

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

pub(crate) struct Tray {
    icon: TrayIcon,
    open: MenuItem,
    record: MenuItem,
    live: MenuItem,
    quit: MenuItem,
    /// One per activity, in the order of `Activity::ALL`.
    images: [tray_icon::Icon; 4],
    labels: Mutex<Labels>,
    activity: Mutex<Activity>,
}

impl Tray {
    pub(crate) fn create(icons: &[Vec<IconImage<'_>>; 4], labels: &Labels, handler: Handler) -> io::Result<Self> {
        // The notification area's icon size at the system's scale.
        // SAFETY: plain queries with no pointers.
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
        let size = u32::try_from(size).unwrap_or(16);
        let image = |icons: &[IconImage<'_>]| -> io::Result<tray_icon::Icon> {
            let image = pick(icons, size).ok_or_else(|| other("no icon"))?;
            tray_icon::Icon::from_rgba(image.rgba.to_vec(), image.size, image.size).map_err(other)
        };
        let [idle, recording, streaming, both] = icons;
        let images = [image(idle)?, image(recording)?, image(streaming)?, image(both)?];

        let open = MenuItem::with_id(OPEN, menu_text(&labels.open), true, None);
        let record = MenuItem::with_id(RECORD, menu_text(&labels.record), true, None);
        let live = MenuItem::with_id(LIVE, menu_text(&labels.live), true, None);
        let quit = MenuItem::with_id(QUIT, menu_text(&labels.quit), true, None);
        let separator = PredefinedMenuItem::separator();
        let menu = tray_icon::menu::Menu::with_items(&[&open, &record, &live, &separator, &quit]).map_err(other)?;

        install_handlers();
        *HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(handler));
        let tray = TrayIconBuilder::new()
            .with_icon(images[Activity::Idle as usize].clone())
            .with_tooltip(&labels.title)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(other)?;
        Ok(Self {
            icon: tray,
            open,
            record,
            live,
            quit,
            images,
            labels: Mutex::new(labels.clone()),
            activity: Mutex::new(Activity::Idle),
        })
    }

    pub(crate) fn set_labels(&self, labels: &Labels) {
        *self.labels.lock().unwrap_or_else(PoisonError::into_inner) = labels.clone();
        self.open.set_text(menu_text(&labels.open));
        self.quit.set_text(menu_text(&labels.quit));
        self.show_items();
        if let Err(e) = self.icon.set_tooltip(Some(&labels.title)) {
            log::warn!("tray tooltip: {e}");
        }
    }

    pub(crate) fn set_activity(&self, activity: Activity) {
        *self.activity.lock().unwrap_or_else(PoisonError::into_inner) = activity;
        let image = self.images[activity as usize].clone();
        if let Err(e) = self.icon.set_icon(Some(image)) {
            log::warn!("tray icon: {e}");
        }
        self.show_items();
    }

    /// The Record and Live items' texts for what runs.
    fn show_items(&self) {
        let activity = *self.activity.lock().unwrap_or_else(PoisonError::into_inner);
        let labels = self.labels.lock().unwrap_or_else(PoisonError::into_inner);
        self.record.set_text(menu_text(labels.record_item(activity)));
        self.live.set_text(menu_text(labels.live_item(activity)));
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // The icon itself goes when `icon` drops; no event reaches the old handler after this.
        *HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub(crate) fn available() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ampersands_show_as_typed() {
        assert_eq!(menu_text("Open"), "Open");
        assert_eq!(menu_text("Save & quit"), "Save && quit");
    }
}
