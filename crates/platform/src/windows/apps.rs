//! The apps on Windows (recording research R10, R13): the audio sessions of every active render
//! endpoint and the processes of the listed windows, each mapped to its app.
//!
//! A process belongs to the top-most ancestor with the same executable (a browser's audio
//! process is a child of its main process): [`app_root`] over a [`ProcessTable`] from
//! `Toolhelp32`. The watcher runs on one thread, `app-watcher`, in the multithreaded COM
//! apartment: it asks the sessions' states every 500 ms (their changes are not notified per app;
//! new sessions are, see [`Sessions`]), reads the endpoints and the windows every 2 s, the process
//! table when the processes in view change, and reports only when an app or its state changed.
//! Names come from the executable's description, icons from the window cards' cache (64 px,
//! [`executable_icon`]).

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl,
    IAudioSessionControl2, IAudioSessionManager2, IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::core::{Interface, Ref, implement};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use super::audio::{Com, device_id};
use super::capture::{executable, executable_icon, window_processes};
use super::registry;
use crate::apps::{App, AppState, OnApps};
use crate::capture::{Rgba, app_key};

/// How often the sessions are read; also the shortest time between two reports.
const TICK: Duration = Duration::from_millis(500);

/// The endpoints and the windows are read every this many ticks (2 s).
const SLOW_EVERY: u32 = 4;

/// The window host of UWP apps: it shows their windows, but it is no app (its sound is the app's
/// own process's).
const FRAME_HOST: &str = "applicationframehost";

/// The running watcher; dropping it stops its thread at its next tick.
pub(crate) struct Watcher {
    _stop: Option<Sender<()>>,
}

impl Watcher {
    pub(crate) fn start(on_apps: OnApps) -> Self {
        let (stop, stopped) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("app-watcher".into())
            .spawn(move || run(&on_apps, &stopped));
        match spawned {
            Ok(_) => Self { _stop: Some(stop) },
            Err(error) => {
                log::warn!("app watcher thread: {error}");
                Self { _stop: None }
            }
        }
    }
}

fn run(on_apps: &OnApps, stopped: &Receiver<()>) {
    let _com = Com::init();
    // SAFETY: COM is initialized on this thread.
    let enumerator: IMMDeviceEnumerator = match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
        Ok(enumerator) => enumerator,
        Err(error) => {
            log::warn!("app watcher: no device enumerator: {error}");
            return;
        }
    };
    // SAFETY: no preconditions.
    let own = unsafe { GetCurrentProcessId() };
    let mut sessions = Sessions::default();
    let mut windows = Vec::new();
    let mut table = ProcessTable::default();
    let mut processes: Vec<u32> = Vec::new();
    let mut reported: Option<Vec<Found>> = None;
    for tick in 0u32.. {
        if tick % SLOW_EVERY == 0 {
            sessions.follow_endpoints(&enumerator);
            windows = window_processes();
        }
        let playing = sessions.read();
        // The table is read again when the processes in view change: a new one is in it, and a
        // reused id gets its new executable.
        let mut now: Vec<u32> = playing.iter().map(|s| s.pid).chain(windows.iter().copied()).collect();
        now.sort_unstable();
        now.dedup();
        if now != processes {
            table = ProcessTable::snapshot();
            processes = now;
        }
        let found = find_apps(&playing, &windows, &table, own);
        if reported.as_ref() != Some(&found) {
            on_apps(found.iter().map(describe).collect());
            reported = Some(found);
        }
        match stopped.recv_timeout(TICK) {
            Err(RecvTimeoutError::Timeout) => {}
            // The owner dropped the watcher.
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// The audio sessions of the active render endpoints, kept between ticks: a tick asks only each
/// kept session's state; the sessions are listed again when an endpoint's manager notifies a new
/// one (`OnSessionCreated`) or the endpoints change. Listing them is the costly part (about 7 ms
/// for 16 endpoints), asking their states is not. Also the process loopback's (T049), which is
/// woken by `on_created`.
#[derive(Default)]
pub(crate) struct Sessions {
    /// The ids of the endpoints the managers belong to, in the system's order.
    endpoints: Vec<String>,
    managers: Vec<(IAudioSessionManager2, IAudioSessionNotification)>,
    /// Each session's control and process; system sounds and multi-process sessions left out.
    controls: Vec<(IAudioSessionControl2, u32)>,
    /// Set by a notification (on a system thread) and at a new endpoint list.
    created: Arc<AtomicBool>,
    /// Called by a notification after `created` is set; must not block.
    on_created: Option<OnCreated>,
}

/// What a new-session notification calls besides marking the list.
type OnCreated = Arc<dyn Fn() + Send + Sync>;

impl Sessions {
    /// Sessions whose new-session notifications also call `on_created` (from a system thread).
    pub(crate) fn with_wake(on_created: impl Fn() + Send + Sync + 'static) -> Self {
        let mut sessions = Self::default();
        sessions.on_created = Some(Arc::new(on_created));
        sessions
    }

    /// Takes a manager for each active render endpoint when the list changed, and registers for
    /// its new sessions.
    pub(crate) fn follow_endpoints(&mut self, enumerator: &IMMDeviceEnumerator) {
        // SAFETY: COM calls on the watcher's thread; every out value is owned.
        let devices: Vec<IMMDevice> = unsafe {
            let Ok(list) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
                return;
            };
            (0..list.GetCount().unwrap_or(0))
                .filter_map(|index| list.Item(index).ok())
                .collect()
        };
        let ids: Vec<String> = devices
            .iter()
            .map(|device| device_id(device).unwrap_or_default())
            .collect();
        if ids == self.endpoints {
            return;
        }
        self.unregister();
        for device in &devices {
            // SAFETY: as above. The system notifies only after the sessions were listed once, so
            // the enumerator is asked for before registering.
            let registered = unsafe {
                device
                    .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                    .and_then(|manager| {
                        manager.GetSessionEnumerator()?;
                        let notification: IAudioSessionNotification = Created {
                            created: self.created.clone(),
                            wake: self.on_created.clone(),
                        }
                        .into();
                        manager.RegisterSessionNotification(&notification)?;
                        Ok((manager, notification))
                    })
            };
            match registered {
                Ok(pair) => self.managers.push(pair),
                Err(error) => log::debug!("app watcher: an endpoint's sessions: {error}"),
            }
        }
        self.endpoints = ids;
        self.created.store(true, Ordering::Relaxed);
    }

    /// The sessions now, without the expired ones (they are dropped).
    pub(crate) fn read(&mut self) -> Vec<Session> {
        if self.created.swap(false, Ordering::Acquire) {
            self.controls = self.list();
        }
        let mut sessions = Vec::new();
        self.controls.retain(|(control, pid)| {
            // SAFETY: a COM call on the watcher's thread.
            let Ok(state) = (unsafe { control.GetState() }) else {
                return false;
            };
            if state == AudioSessionStateExpired {
                return false;
            }
            sessions.push(Session {
                pid: *pid,
                active: state == AudioSessionStateActive,
            });
            true
        });
        sessions
    }

    /// Every session of every manager, without the system sounds' (no process to capture, R10)
    /// and the ones of several processes.
    fn list(&self) -> Vec<(IAudioSessionControl2, u32)> {
        let mut controls = Vec::new();
        for (manager, _) in &self.managers {
            // SAFETY: COM calls on the watcher's thread; every out value is owned.
            unsafe {
                let Ok(list) = manager.GetSessionEnumerator() else {
                    continue;
                };
                for index in 0..list.GetCount().unwrap_or(0) {
                    let Some(control) = list
                        .GetSession(index)
                        .ok()
                        .and_then(|control| control.cast::<IAudioSessionControl2>().ok())
                    else {
                        continue;
                    };
                    if control.IsSystemSoundsSession() == S_OK {
                        continue;
                    }
                    // A session of several processes answers a success code with no single pid.
                    match control.GetProcessId() {
                        Ok(pid) if pid != 0 => controls.push((control, pid)),
                        _ => {}
                    }
                }
            }
        }
        controls
    }

    fn unregister(&mut self) {
        for (manager, notification) in self.managers.drain(..) {
            // SAFETY: a COM call on the watcher's thread, never from inside a notification.
            let _ = unsafe { manager.UnregisterSessionNotification(&notification) };
        }
        self.controls.clear();
    }
}

impl Drop for Sessions {
    fn drop(&mut self) {
        self.unregister();
    }
}

/// A manager's new-session notification: it marks the list to be read again and wakes its owner
/// when asked (the callback runs on a system thread and must not block).
#[implement(IAudioSessionNotification)]
struct Created {
    created: Arc<AtomicBool>,
    wake: Option<OnCreated>,
}

impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, _session: Ref<IAudioSessionControl>) -> windows::core::Result<()> {
        self.created.store(true, Ordering::Release);
        if let Some(wake) = &self.wake {
            wake();
        }
        Ok(())
    }
}

/// An audio session's process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Session {
    pub pid: u32,
    /// Playing now (not only open).
    pub active: bool,
}

/// A picture of the system's processes: each one's parent and executable file name.
#[derive(Debug, Default)]
pub(crate) struct ProcessTable {
    /// Process id → (parent id, executable file name as given, "chrome.exe").
    processes: HashMap<u32, (u32, String)>,
}

impl ProcessTable {
    pub(crate) fn from_entries(entries: impl IntoIterator<Item = (u32, u32, String)>) -> Self {
        Self {
            processes: entries
                .into_iter()
                .map(|(pid, parent, exe)| (pid, (parent, exe)))
                .collect(),
        }
    }

    /// The processes now (`Toolhelp32`); empty when the snapshot fails.
    pub(crate) fn snapshot() -> Self {
        let mut entries = Vec::new();
        // SAFETY: the snapshot handle is read and then closed once; the entry's size field is set
        // before the first call, and its name buffer is NUL-terminated by the system.
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Self::default();
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
            while more {
                let length = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..length]);
                entries.push((entry.th32ProcessID, entry.th32ParentProcessID, exe));
                more = Process32NextW(snapshot, &mut entry).is_ok();
            }
            CloseHandle(snapshot.0);
        }
        Self::from_entries(entries)
    }

    pub(crate) fn parent(&self, pid: u32) -> Option<u32> {
        self.processes.get(&pid).map(|(parent, _)| *parent)
    }

    /// The app key of a process's executable (research R13).
    pub(crate) fn key(&self, pid: u32) -> Option<String> {
        self.processes.get(&pid).map(|(_, exe)| app_key(exe))
    }

    /// The parent, grandparent… up to the first that is unknown, 0, or already met (a reused id).
    pub(crate) fn ancestors(&self, pid: u32) -> Vec<u32> {
        let mut chain = Vec::new();
        let mut seen = HashSet::from([pid]);
        let mut current = pid;
        while let Some(parent) = self.parent(current) {
            if parent == 0 || !seen.insert(parent) || !self.processes.contains_key(&parent) {
                break;
            }
            chain.push(parent);
            current = parent;
        }
        chain
    }

    /// The process and all its descendants.
    pub(crate) fn tree(&self, pid: u32) -> HashSet<u32> {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (&child, &(parent, _)) in &self.processes {
            if child != parent {
                children.entry(parent).or_default().push(child);
            }
        }
        let mut found = HashSet::from([pid]);
        let mut stack = vec![pid];
        while let Some(current) = stack.pop() {
            for &child in children.get(&current).into_iter().flatten() {
                if found.insert(child) {
                    stack.push(child);
                }
            }
        }
        found
    }
}

/// The process an app is known by: the top-most of the unbroken chain of ancestors running the
/// same executable (`chrome.exe`'s audio process → its main `chrome.exe`). A parent id that was
/// reused, or that points back into the chain, ends the walk.
pub(crate) fn app_root(table: &ProcessTable, pid: u32) -> u32 {
    let Some(key) = table.key(pid) else {
        return pid;
    };
    let mut root = pid;
    let mut seen = HashSet::from([pid]);
    while let Some(parent) = table.parent(root) {
        if parent == 0 || !seen.insert(parent) || table.key(parent).as_deref() != Some(key.as_str()) {
            break;
        }
        root = parent;
    }
    root
}

/// An app found: its key, the process it is known by and its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub key: String,
    pub root: u32,
    pub state: AppState,
}

/// The apps of the sessions and windows, one per key, ordered by key: **Playing** when one of its
/// sessions is active, **Open** otherwise. CapturaX's processes (its own tree), processes gone
/// from the table and the UWP window host are left out.
pub(crate) fn find_apps(sessions: &[Session], windows: &[u32], table: &ProcessTable, own: u32) -> Vec<Found> {
    let own_tree = table.tree(own);
    let mut apps: HashMap<String, Found> = HashMap::new();
    let processes = sessions
        .iter()
        .map(|session| (session.pid, session.active))
        .chain(windows.iter().map(|&pid| (pid, false)));
    for (pid, active) in processes {
        if pid == own || own_tree.contains(&pid) {
            continue;
        }
        let Some(key) = table.key(pid) else {
            continue;
        };
        if key.is_empty() || key == FRAME_HOST {
            continue;
        }
        let state = if active { AppState::Playing } else { AppState::Open };
        let found = apps.entry(key.clone()).or_insert_with(|| Found {
            key,
            root: app_root(table, pid),
            state,
        });
        found.state = found.state.min(state);
    }
    let mut apps: Vec<Found> = apps.into_values().collect();
    apps.sort_by(|a, b| a.key.cmp(&b.key));
    apps
}

/// What is known of an app's executable, cached per key: its name and icon.
#[derive(Clone)]
struct Known {
    name: String,
    icon: Option<Rgba>,
}

static KNOWN: Mutex<Option<HashMap<String, Known>>> = Mutex::new(None);

/// The app's name and icon from its root process's executable, cached per key; a process that
/// cannot be read (a protected one) gets the key's name and no icon, and is tried again next time.
fn describe(found: &Found) -> App {
    let known = cached(&found.key).or_else(|| {
        let path = executable(found.root)?;
        let known = read_known(&found.key, &path);
        remember(&found.key, &known);
        Some(known)
    });
    let Known { name, icon } = known.unwrap_or_else(|| Known {
        name: display_name(&found.key),
        icon: None,
    });
    App {
        key: found.key.clone(),
        name,
        icon,
        state: found.state,
    }
}

fn cached(key: &str) -> Option<Known> {
    let known = KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known.as_ref()?.get(key).cloned()
}

fn remember(key: &str, value: &Known) {
    let mut known = KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known
        .get_or_insert_with(HashMap::new)
        .insert(key.to_owned(), value.clone());
}

fn read_known(key: &str, path: &str) -> Known {
    Known {
        name: file_description(path).unwrap_or_else(|| display_name(key)),
        icon: executable_icon(path),
    }
}

/// A Closed app's icon: from the executable seen in this run, else from the system's `App Paths`
/// entry for it (the user's, then the machine's).
pub(crate) fn app_icon(key: &str) -> Option<Rgba> {
    if let Some(known) = cached(key) {
        return known.icon;
    }
    let entry = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{key}.exe");
    let path = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|root| registry::read_string_in(root, &entry, ""))?;
    let path = path.trim().trim_matches('"');
    executable_icon(path)
}

/// The key as a name, its first letter in capital (`spotify` → "Spotify").
pub(crate) fn display_name(key: &str) -> String {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The `FileDescription` of an executable picked by path (`files::executable_name`).
pub(crate) fn executable_name(path: &std::path::Path) -> Option<String> {
    file_description(&path.to_string_lossy())
}

/// The executable's `FileDescription` ("Google Chrome"), in the first language its version
/// resource lists, else in U.S. English; None when it has none or it is blank.
fn file_description(path: &str) -> Option<String> {
    let wide = registry::wide(path);
    // SAFETY: the path is NUL-terminated; the handle out pointer may be null.
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), null_mut()) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: the buffer holds the `size` bytes passed.
    if unsafe { GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let mut languages: Vec<(u16, u16)> = query(&data, r"\VarFileInfo\Translation", 1)
        .map(|bytes| {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| (u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]])))
                .collect()
        })
        .unwrap_or_default();
    languages.extend([(0x0409, 0x04B0), (0x0409, 0x04E4)]);
    languages.into_iter().find_map(|(language, code_page)| {
        let bytes = query(
            &data,
            &format!(r"\StringFileInfo\{language:04x}{code_page:04x}\FileDescription"),
            2,
        )?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&u| u != 0)
            .collect();
        let text = String::from_utf16_lossy(&units).trim().to_owned();
        (!text.is_empty()).then_some(text)
    })
}

/// A value of a version resource, as bytes inside it: `unit` bytes per element the system counts
/// (2 for strings, whose length is in characters; 1 otherwise).
fn query<'a>(data: &'a [u8], path: &str, unit: usize) -> Option<&'a [u8]> {
    let wide = registry::wide(path);
    let mut value: *mut c_void = null_mut();
    let mut length = 0u32;
    // SAFETY: `data` is a whole version resource; the out pointers are to locals.
    let found = unsafe { VerQueryValueW(data.as_ptr().cast(), wide.as_ptr(), &mut value, &mut length) };
    if found == 0 || value.is_null() {
        return None;
    }
    // The value lies inside `data`; the slice is taken by offsets, never from the raw pointer.
    let start = (value as usize).checked_sub(data.as_ptr() as usize)?;
    let end = start.checked_add(length as usize * unit)?.min(data.len());
    data.get(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// explorer (10) started chrome (20), whose renderer (21) started an audio process (22);
    /// chrome also started a crashpad helper (23) with another executable; discord (30) under
    /// explorer; CapturaX (40) with a child (41).
    fn table() -> ProcessTable {
        ProcessTable::from_entries([
            (4, 0, "System".to_owned()),
            (10, 4, "explorer.exe".to_owned()),
            (20, 10, "chrome.exe".to_owned()),
            (21, 20, "chrome.exe".to_owned()),
            (22, 21, "chrome.exe".to_owned()),
            (23, 20, "chrome_crashpad_handler.exe".to_owned()),
            (30, 10, "Discord.exe".to_owned()),
            (40, 10, "capturax.exe".to_owned()),
            (41, 40, "capturax.exe".to_owned()),
        ])
    }

    #[test]
    fn a_child_belongs_to_its_topmost_same_executable_ancestor() {
        let table = table();
        assert_eq!(app_root(&table, 22), 20);
        assert_eq!(app_root(&table, 21), 20);
        assert_eq!(app_root(&table, 20), 20);
        // Another executable starts its own app.
        assert_eq!(app_root(&table, 23), 23);
        assert_eq!(app_root(&table, 30), 30);
        // Unknown processes stay themselves.
        assert_eq!(app_root(&table, 99), 99);
    }

    #[test]
    fn a_cycle_of_reused_parents_ends_the_walk() {
        let table = ProcessTable::from_entries([
            (1, 2, "a.exe".to_owned()),
            (2, 3, "a.exe".to_owned()),
            (3, 1, "a.exe".to_owned()),
        ]);
        let root = app_root(&table, 1);
        assert!([1, 2, 3].contains(&root));
        // A process that is its own parent.
        let table = ProcessTable::from_entries([(5, 5, "a.exe".to_owned())]);
        assert_eq!(app_root(&table, 5), 5);
    }

    #[test]
    fn apps_are_keyed_merged_and_playing_wins() {
        let table = table();
        let sessions = [
            Session { pid: 22, active: false },
            Session { pid: 21, active: true },
            Session { pid: 30, active: false },
        ];
        let found = find_apps(&sessions, &[30, 10], &table, 40);
        assert_eq!(
            found,
            vec![
                Found {
                    key: "chrome".into(),
                    root: 20,
                    state: AppState::Playing
                },
                Found {
                    key: "discord".into(),
                    root: 30,
                    state: AppState::Open
                },
                Found {
                    key: "explorer".into(),
                    root: 10,
                    state: AppState::Open
                },
            ]
        );
    }

    #[test]
    fn capturax_the_frame_host_and_gone_processes_are_left_out() {
        let mut entries: Vec<(u32, u32, String)> = vec![
            (10, 4, "explorer.exe".to_owned()),
            (40, 10, "capturax.exe".to_owned()),
            (41, 40, "helper.exe".to_owned()),
            (50, 10, "ApplicationFrameHost.exe".to_owned()),
        ];
        entries.push((60, 10, String::new()));
        let table = ProcessTable::from_entries(entries);
        let sessions = [
            Session { pid: 40, active: true },
            Session { pid: 41, active: true },
            Session { pid: 77, active: true },
        ];
        assert_eq!(find_apps(&sessions, &[40, 50, 60], &table, 40), Vec::new());
    }

    #[test]
    fn a_tree_holds_every_descendant() {
        let table = table();
        assert_eq!(table.tree(20), HashSet::from([20, 21, 22, 23]));
        assert_eq!(table.tree(30), HashSet::from([30]));
    }

    #[test]
    fn ancestors_stop_at_the_unknown_zero_or_a_cycle() {
        let table = table();
        assert_eq!(table.ancestors(22), [21, 20, 10, 4]);
        assert_eq!(table.ancestors(4), Vec::<u32>::new());
        // A parent id not in the table (exited) ends the chain.
        let orphan = ProcessTable::from_entries([(5, 9, "a.exe".to_owned())]);
        assert_eq!(orphan.ancestors(5), Vec::<u32>::new());
        let cycle = ProcessTable::from_entries([(1, 2, "a.exe".to_owned()), (2, 1, "a.exe".to_owned())]);
        assert_eq!(cycle.ancestors(1), [2]);
    }

    #[test]
    fn display_names_capitalize_the_key() {
        assert_eq!(display_name("spotify"), "Spotify");
        assert_eq!(display_name(""), "");
    }
}
