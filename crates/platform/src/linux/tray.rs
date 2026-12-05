//! Tray on Linux: a StatusNotifierItem through `ksni` (blocking API, its own thread, no GTK;
//! research R11).

use std::io;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};

use crate::tray::{Handler, IconImage, Labels, TrayEvent, argb};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// The item `ksni` serves; read on its thread.
struct Item {
    labels: Labels,
    pixmaps: Vec<ksni::Icon>,
    /// The icon with the recording dot (recording FR-038).
    recording_pixmaps: Vec<ksni::Icon>,
    recording: bool,
    handler: Handler,
}

/// An underscore marks an access key in StatusNotifierItem menus; texts show it as is.
fn menu_text(text: &str) -> String {
    text.replace('_', "__")
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "capturax".into()
    }

    fn title(&self) -> String {
        self.labels.title.clone()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        if self.recording {
            self.recording_pixmaps.clone()
        } else {
            self.pixmaps.clone()
        }
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.labels.title.clone(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        open(self);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: menu_text(&self.labels.open),
                activate: Box::new(open),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: menu_text(if self.recording {
                    &self.labels.stop_recording
                } else {
                    &self.labels.record
                }),
                activate: Box::new(|item: &mut Self| (item.handler)(TrayEvent::Record)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: menu_text(&self.labels.quit),
                activate: Box::new(|item: &mut Self| (item.handler)(TrayEvent::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Open, with the host's activation token kept for the window (research R15, T077); KDE Plasma
/// sends it before the click, so it is there when the click arrives (else none, logged).
fn open(item: &mut Item) {
    match ksni::current_xdg_activation_token() {
        Some(token) => crate::activation::offer(token),
        None => log::info!("tray: no activation token with the click"),
    }
    (item.handler)(TrayEvent::Open);
}

pub struct Tray(Handle<Item>);

impl Tray {
    pub fn create(
        icons: &[IconImage<'_>],
        recording: &[IconImage<'_>],
        labels: &Labels,
        handler: Handler,
    ) -> io::Result<Self> {
        let pixmaps = |icons: &[IconImage<'_>]| {
            icons
                .iter()
                .map(|i| ksni::Icon {
                    width: i.size as i32,
                    height: i.size as i32,
                    data: argb(i.rgba),
                })
                .collect()
        };
        let item = Item {
            labels: labels.clone(),
            pixmaps: pixmaps(icons),
            recording_pixmaps: pixmaps(recording),
            recording: false,
            handler,
        };
        item.spawn().map(Tray).map_err(|e| io::Error::other(e.to_string()))
    }

    pub fn set_labels(&self, labels: &Labels) {
        let labels = labels.clone();
        self.0.update(move |item| item.labels = labels);
    }

    pub fn set_recording(&self, recording: bool) {
        self.0.update(move |item| item.recording = recording);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.0.shutdown().wait();
    }
}

pub fn available() -> bool {
    let has_owner = || -> zbus::Result<bool> {
        let connection = zbus::blocking::Connection::session()?;
        let bus = zbus::blocking::fdo::DBusProxy::new(&connection)?;
        Ok(bus.name_has_owner(WATCHER.try_into()?)?)
    };
    has_owner().unwrap_or_else(|e| {
        log::info!("tray: no session bus or watcher: {e}");
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underscores_show_as_typed() {
        assert_eq!(menu_text("Open"), "Open");
        assert_eq!(menu_text("snake_case"), "snake__case");
    }
}
