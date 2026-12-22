//! Tray on Linux: a StatusNotifierItem through `ksni` (blocking API, its own thread, no GTK;
//! research R11).

use std::io;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};

use crate::tray::{Activity, Handler, IconImage, Labels, TrayEvent, argb};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// The item `ksni` serves; read on its thread.
struct Item {
    labels: Labels,
    /// The icon's sizes for each activity, in the order of `Activity::ALL`.
    pixmaps: [Vec<ksni::Icon>; 4],
    activity: Activity,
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
        self.pixmaps[self.activity as usize].clone()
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
                label: menu_text(self.labels.record_item(self.activity)),
                activate: Box::new(|item: &mut Self| show(item, TrayEvent::Record)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: menu_text(self.labels.live_item(self.activity)),
                activate: Box::new(|item: &mut Self| show(item, TrayEvent::Live)),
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

fn open(item: &mut Item) {
    show(item, TrayEvent::Open);
}

/// Sends an event that can show the window, with the host's activation token kept for it (research
/// R15, T077); KDE Plasma sends it before the click, so it is there when the click arrives (else
/// none, logged).
fn show(item: &mut Item, event: TrayEvent) {
    match ksni::current_xdg_activation_token() {
        Some(token) => crate::activation::offer(token),
        None => log::info!("tray: no activation token with the click"),
    }
    (item.handler)(event);
}

pub(crate) struct Tray(Handle<Item>);

impl Tray {
    pub(crate) fn create(icons: &[Vec<IconImage<'_>>; 4], labels: &Labels, handler: Handler) -> io::Result<Self> {
        let pixmaps = icons.each_ref().map(|icons| {
            icons
                .iter()
                .map(|i| ksni::Icon {
                    width: i.size as i32,
                    height: i.size as i32,
                    data: argb(i.rgba),
                })
                .collect()
        });
        let item = Item {
            labels: labels.clone(),
            pixmaps,
            activity: Activity::Idle,
            handler,
        };
        item.spawn().map(Tray).map_err(|e| io::Error::other(e.to_string()))
    }

    pub(crate) fn set_labels(&self, labels: &Labels) {
        let labels = labels.clone();
        self.0.update(move |item| item.labels = labels);
    }

    pub(crate) fn set_activity(&self, activity: Activity) {
        self.0.update(move |item| item.activity = activity);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.0.shutdown().wait();
    }
}

pub(crate) fn available() -> bool {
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
