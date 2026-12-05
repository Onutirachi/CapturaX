//! Tray on Windows: `tray-icon` (Shell_NotifyIcon) with a `muda` menu, driven by the winit
//! loop's message pump (research R11).

use std::io;
use std::sync::{Arc, Mutex, Once, PoisonError};

use tray_icon::menu::{MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;

use crate::tray::{Handler, IconImage, Labels, TrayEvent, pick};

const OPEN: &str = "open";
const QUIT: &str = "quit";
const RECORD: &str = "record";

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

pub struct Tray {
    icon: TrayIcon,
    open: MenuItem,
    record: MenuItem,
    quit: MenuItem,
    /// The plain icon and the one with the recording dot.
    images: [tray_icon::Icon; 2],
    labels: Mutex<Labels>,
    recording: Mutex<bool>,
}

impl Tray {
    pub fn create(
        icons: &[IconImage<'_>],
        recording: &[IconImage<'_>],
        labels: &Labels,
        handler: Handler,
    ) -> io::Result<Self> {
        // The notification area's icon size at the system's scale.
        // SAFETY: plain queries with no pointers.
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
        let size = u32::try_from(size).unwrap_or(16);
        let image = |icons: &[IconImage<'_>]| -> io::Result<tray_icon::Icon> {
            let image = pick(icons, size).ok_or_else(|| other("no icon"))?;
            tray_icon::Icon::from_rgba(image.rgba.to_vec(), image.size, image.size).map_err(other)
        };
        let icon = image(icons)?;
        let dotted = image(recording).unwrap_or_else(|_| icon.clone());

        let open = MenuItem::with_id(OPEN, menu_text(&labels.open), true, None);
        let record = MenuItem::with_id(RECORD, menu_text(&labels.record), true, None);
        let quit = MenuItem::with_id(QUIT, menu_text(&labels.quit), true, None);
        let menu = tray_icon::menu::Menu::with_items(&[&open, &record, &PredefinedMenuItem::separator(), &quit])
            .map_err(other)?;

        install_handlers();
        *HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(handler));
        let tray = TrayIconBuilder::new()
            .with_icon(icon.clone())
            .with_tooltip(&labels.title)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(other)?;
        Ok(Self {
            icon: tray,
            open,
            record,
            quit,
            images: [icon, dotted],
            labels: Mutex::new(labels.clone()),
            recording: Mutex::new(false),
        })
    }

    pub fn set_labels(&self, labels: &Labels) {
        *self.labels.lock().unwrap_or_else(PoisonError::into_inner) = labels.clone();
        self.open.set_text(menu_text(&labels.open));
        self.quit.set_text(menu_text(&labels.quit));
        self.show_record();
        if let Err(e) = self.icon.set_tooltip(Some(&labels.title)) {
            log::warn!("tray tooltip: {e}");
        }
    }

    pub fn set_recording(&self, recording: bool) {
        *self.recording.lock().unwrap_or_else(PoisonError::into_inner) = recording;
        let image = self.images[usize::from(recording)].clone();
        if let Err(e) = self.icon.set_icon(Some(image)) {
            log::warn!("tray icon: {e}");
        }
        self.show_record();
    }

    /// The Record item's text for the recording state.
    fn show_record(&self) {
        let recording = *self.recording.lock().unwrap_or_else(PoisonError::into_inner);
        let labels = self.labels.lock().unwrap_or_else(PoisonError::into_inner);
        let text = if recording {
            &labels.stop_recording
        } else {
            &labels.record
        };
        self.record.set_text(menu_text(text));
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // The icon itself goes when `icon` drops; no event reaches the old handler after this.
        *HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub fn available() -> bool {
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
