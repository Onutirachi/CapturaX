//! The apps on Linux (recording T047, research R11, R13): PipeWire's `Stream/Output/Audio` nodes,
//! grouped by the app's executable. The `pipewire` thread keeps the nodes, their clients and their
//! ports ([`super::pipewire`]); the rules here are pure: an app's key, which nodes are CapturaX's
//! own, the list of apps, which ports a System or app capture links, and where an icon is found in
//! the icon theme.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ::audio::layout::{Layout, Matrix, Speaker};
use ::audio::resample;

use super::pipewire::{self, Command};
use crate::apps::{App, AppState, OnApps};
use crate::capture::Rgba;

/// The size icons are made at (as Windows', R13).
const ICON_SIZE: u32 = 64;

/// The running watcher: a list watcher of the `pipewire` thread, removed when this is dropped.
pub(crate) struct Watcher {
    number: Option<u64>,
}

impl Watcher {
    pub(crate) fn start(on_apps: OnApps) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let on_apps: Arc<dyn Fn(Vec<App>) + Send + Sync> = Arc::from(on_apps);
        match pipewire::send(Command::WatchApps(number, Arc::clone(&on_apps))) {
            Ok(()) => Self { number: Some(number) },
            Err(error) => {
                log::warn!("apps: no PipeWire: {error:?}");
                on_apps(Vec::new());
                Self { number: None }
            }
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        if let Some(number) = self.number {
            pipewire::post(Command::UnwatchApps(number));
        }
    }
}

/// The icon of an app known by key only (a Closed app): the theme's icon named as the key.
pub(crate) fn app_icon(key: &str) -> Option<Rgba> {
    icon(key)
}

/// Linux executables carry no display name: the caller names the app by its key.
pub(crate) fn executable_name(_path: &Path) -> Option<String> {
    None
}

/// A node's or client's properties.
pub(super) type Props = BTreeMap<String, String>;

/// An app's playback node as the `pipewire` thread knows it.
#[derive(Debug, Clone, Copy)]
pub(super) struct StreamNode<'a> {
    pub id: u32,
    pub props: &'a Props,
    /// Its client's properties, when the client is known.
    pub client: Option<&'a Props>,
    /// The node is `running` (Playing).
    pub running: bool,
}

impl StreamNode<'_> {
    /// A property of the node, else of its client (research R11, probe P5: libpipewire puts the
    /// process keys on the client only).
    fn get(&self, key: &str) -> Option<&str> {
        self.props
            .get(key)
            .or_else(|| self.client.and_then(|client| client.get(key)))
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    /// The app's key (research R13): the executable's name, lowercase, else the app's name.
    pub(super) fn key(&self) -> Option<String> {
        let binary = self.get("application.process.binary").map(|path| {
            let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
            name.strip_suffix(".exe").map_or_else(|| name.clone(), str::to_owned)
        });
        binary
            .or_else(|| self.get("application.name").map(str::to_lowercase))
            .filter(|key| !key.is_empty())
    }

    /// CapturaX's own node: its process is this one, or its name is one of the app's.
    pub(super) fn own(&self, pid: u32) -> bool {
        self.get("application.process.id").and_then(|id| id.parse::<u32>().ok()) == Some(pid)
            || self
                .props
                .get("node.name")
                .is_some_and(|name| name.starts_with("capturax."))
    }
}

/// An app of the list, before its icon is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Listed {
    pub key: String,
    pub name: String,
    pub icon_name: Option<String>,
    pub state: AppState,
}

/// The apps (research R11): the nodes not CapturaX's grouped by key, named by `application.name`
/// (else the key with a capital), Playing when any of the app's nodes runs; ordered by key.
pub(super) fn listed(nodes: &[StreamNode<'_>], pid: u32) -> Vec<Listed> {
    let mut apps: BTreeMap<String, Listed> = BTreeMap::new();
    for node in nodes.iter().filter(|node| !node.own(pid)) {
        let Some(key) = node.key() else { continue };
        let state = if node.running {
            AppState::Playing
        } else {
            AppState::Open
        };
        let entry = apps.entry(key.clone()).or_insert_with(|| Listed {
            name: node
                .get("application.name")
                .map_or_else(|| capitalized(&key), str::to_owned),
            icon_name: None,
            key,
            state,
        });
        entry.state = entry.state.min(state);
        if entry.icon_name.is_none() {
            entry.icon_name = node.get("application.icon-name").map(str::to_owned);
        }
    }
    apps.into_values().collect()
}

fn capitalized(key: &str) -> String {
    let mut chars = key.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// What a System or app capture takes in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Rule {
    /// Every app but these keys (and CapturaX).
    System(Vec<String>),
    /// One app's nodes.
    App(String),
}

impl Rule {
    /// Whether the capture takes this node.
    pub(super) fn takes(&self, node: &StreamNode<'_>, pid: u32) -> bool {
        if node.own(pid) {
            return false;
        }
        let Some(key) = node.key() else {
            return matches!(self, Rule::System(_));
        };
        match self {
            Rule::System(exclude) => !exclude.iter().any(|excluded| excluded.eq_ignore_ascii_case(&key)),
            Rule::App(app) => app.eq_ignore_ascii_case(&key),
        }
    }
}

/// A port of the graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Port {
    pub node: u32,
    pub output: bool,
    pub monitor: bool,
    /// `audio.channel` (`FL`, `FR`, `MONO`…).
    pub channel: String,
}

/// Where a channel goes in stereo.
enum Side {
    /// `FL` or `FR`.
    Of(&'static str),
    Middle,
    /// The low-frequency channels: left out, as in our own mix (`capturax_audio::layout`).
    Nowhere,
    /// No place of its own (`AUX0`…).
    Unknown,
}

/// The channels of a capture's sink. A link has no gain, and what several apps play is one sum there: a
/// surround app has channels of its own, which [`Mix`] makes stereo at levels that do not distort, and the
/// others go to the first two, unchanged (compatibility FR-023). Those have a place's name because
/// PipeWire's `channelmix` loses the numbered channels (`AUX0`) when others have a place.
pub(super) const SINK: [&str; 9] = ["FLW", "FRW", "FL", "FR", "FC", "RL", "RR", "SL", "SR"];
/// Of [`SINK`], the ones that are stereo already.
const STEREO: usize = 2;

/// Makes the frames of a [`SINK`] stereo.
pub(super) struct Mix(Matrix);

impl Mix {
    pub(super) fn new() -> Self {
        use Speaker::*;
        let surround = [
            FrontLeft,
            FrontRight,
            FrontCenter,
            BackLeft,
            BackRight,
            SideLeft,
            SideRight,
        ];
        let input = resample::Format {
            rate: 48_000,
            channels: surround.len() as u16,
            layout: Layout::new(surround.len() as u16, surround),
        };
        Self(Matrix::new(input, resample::Format::standard(48_000, 2)))
    }

    /// One frame of the sink in stereo. Allocates nothing.
    pub(super) fn frame(&self, sink: &[f32]) -> [f32; 2] {
        let mut mixed = [0.0; 2];
        self.0.apply(&sink[STEREO..], &mut mixed);
        [mixed[0] + sink[0], mixed[1] + sink[1]]
    }
}

/// The side of PipeWire's channel `name` (`spa/param/audio/raw-types.h`), as its `channelmix` places it.
fn side(name: &str) -> Side {
    match name {
        "FL" | "SL" | "RL" | "FLC" | "RLC" | "FLW" | "FLH" | "TFL" | "TRL" | "TSL" | "TFLC" | "BLC" => Side::Of("FL"),
        "FR" | "SR" | "RR" | "FRC" | "RRC" | "FRW" | "FRH" | "TFR" | "TRR" | "TSR" | "TFRC" | "BRC" => Side::Of("FR"),
        "MONO" | "FC" | "RC" | "TC" | "TFC" | "TRC" | "FCH" | "BC" => Side::Middle,
        "LFE" | "LFE2" | "LLFE" | "RLFE" => Side::Nowhere,
        _ => Side::Unknown,
    }
}

/// The links a capture wants (research R11), as `(output port, input port)` pairs. A node with up to two
/// placed channels goes to the [`SINK`]'s stereo pair: each to its side, one in the middle to both ([`side`]),
/// one with no place by the port's place among the node's outputs. A surround node goes to the channels of
/// the same names, one the sink has not to its side's front or the center.
pub(super) fn wanted_links(taken: &[u32], ports: &BTreeMap<u32, Port>, sink: u32) -> Vec<(u32, u32)> {
    let inputs: Vec<(u32, &Port)> = ports
        .iter()
        .filter(|(_, port)| port.node == sink && !port.output)
        .map(|(id, port)| (*id, port))
        .collect();
    if inputs.is_empty() {
        return Vec::new();
    }
    let mut links = Vec::new();
    for &node in taken {
        let outputs: Vec<(&u32, &Port)> = ports
            .iter()
            .filter(|(_, port)| port.node == node && port.output && !port.monitor)
            .collect();
        let placed = |port: &Port| matches!(side(&port.channel), Side::Of(_) | Side::Middle);
        let surround = outputs.iter().filter(|(_, port)| placed(port)).count() > STEREO;
        for (place, (id, port)) in outputs.into_iter().enumerate() {
            let channel = port.channel.as_str();
            let to: &[&str] = match side(channel) {
                Side::Nowhere => &[],
                _ if surround && SINK[STEREO..].contains(&channel) => &[channel],
                Side::Middle if surround => &["FC"],
                Side::Of(front) if surround => &[front],
                Side::Unknown if surround => &[],
                Side::Middle => &SINK[..STEREO],
                Side::Of("FL") => &SINK[..1],
                Side::Of(_) => &SINK[1..STEREO],
                Side::Unknown => &SINK[place % STEREO..][..1],
            };
            let into = inputs.iter().filter(|(_, input)| to.contains(&input.channel.as_str()));
            links.extend(into.map(|(input, _)| (*id, *input)));
        }
    }
    links.sort_unstable();
    links.dedup();
    links
}

/// Where an icon named `name` may be, in the order looked at (R13): each data folder's `hicolor`
/// theme at the sizes from 64 up, then down, then scalable SVG, then `pixmaps`. A path names the
/// file itself.
pub(super) fn icon_paths(name: &str, data_dirs: &[PathBuf]) -> Vec<PathBuf> {
    if name.contains('/') {
        return vec![PathBuf::from(name)];
    }
    const SIZES: [&str; 9] = [
        "64x64", "72x72", "96x96", "128x128", "256x256", "48x48", "32x32", "24x24", "16x16",
    ];
    let mut paths = Vec::new();
    for dir in data_dirs {
        let theme = dir.join("icons").join("hicolor");
        paths.extend(
            SIZES
                .iter()
                .map(|size| theme.join(size).join("apps").join(format!("{name}.png"))),
        );
        paths.push(theme.join("scalable").join("apps").join(format!("{name}.svg")));
    }
    for dir in data_dirs {
        paths.push(dir.join("pixmaps").join(format!("{name}.png")));
        paths.push(dir.join("pixmaps").join(format!("{name}.svg")));
    }
    paths
}

/// The data folders: `$XDG_DATA_HOME` (else `~/.local/share`), then `$XDG_DATA_DIRS` (else
/// `/usr/local/share:/usr/share`), and Flatpak's exports.
fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")))
        .into_iter()
        .collect();
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(system.split(':').filter(|dir| !dir.is_empty()).map(PathBuf::from));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    if let Some(home) = home {
        dirs.push(home.join(".local/share/flatpak/exports/share"));
    }
    dirs
}

/// The theme's icon named `name`, at [`ICON_SIZE`]; None when it is not found or not read.
pub(super) fn icon(name: &str) -> Option<Rgba> {
    icon_paths(name, &data_dirs())
        .into_iter()
        .filter(|path| path.is_file())
        .find_map(|path| read_icon(&path))
}

fn read_icon(path: &Path) -> Option<Rgba> {
    let bytes = std::fs::read(path).ok()?;
    if path.extension().is_some_and(|ext| ext == "svg") {
        render_svg(&bytes)
    } else {
        decode_png(&bytes)
    }
}

fn render_svg(bytes: &[u8]) -> Option<Rgba> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = ICON_SIZE as f32 / size.width().max(size.height());
    let mut pixmap = tiny_skia::Pixmap::new(ICON_SIZE, ICON_SIZE)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let pixels = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Some(Rgba {
        width: ICON_SIZE,
        height: ICON_SIZE,
        pixels,
    })
}

fn decode_png(bytes: &[u8]) -> Option<Rgba> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let (width, height) = (info.width, info.height);
    let pixels: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buffer[..info.buffer_size()].to_vec(),
        png::ColorType::GrayscaleAlpha => buffer[..info.buffer_size()]
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[v, a]| [v, v, v, a])
            .collect(),
        _ => return None,
    };
    Some(Rgba { width, height, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(pairs: &[(&str, &str)]) -> Props {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn the_key_comes_from_the_node_else_its_client() {
        // Probe P5: mpv's node has its name and icon, its client the binary.
        let node = props(&[
            ("application.name", "mpv Media Player"),
            ("application.icon-name", "mpv"),
        ]);
        let client = props(&[
            ("application.process.binary", "mpv"),
            ("application.process.id", "4242"),
        ]);
        let mpv = StreamNode {
            id: 50,
            props: &node,
            client: Some(&client),
            running: true,
        };
        assert_eq!(mpv.key().as_deref(), Some("mpv"));
        assert!(!mpv.own(1));
        assert!(mpv.own(4242));
        // A path, a Windows binary under Wine, a name alone.
        let wine = props(&[("application.process.binary", "/opt/Game/Game.EXE")]);
        assert_eq!(StreamNode { props: &wine, ..mpv }.key().as_deref(), Some("game"));
        let named = props(&[("application.name", "Firefox")]);
        let alone = StreamNode {
            props: &named,
            client: None,
            ..mpv
        };
        assert_eq!(alone.key().as_deref(), Some("firefox"));
        let empty = props(&[]);
        assert_eq!(
            StreamNode {
                props: &empty,
                client: None,
                ..mpv
            }
            .key(),
            None
        );
        // CapturaX's own streams by name.
        let own = props(&[("node.name", "capturax.system.1")]);
        assert!(
            StreamNode {
                props: &own,
                client: None,
                ..mpv
            }
            .own(1)
        );
    }

    #[test]
    fn apps_are_grouped_by_key_and_playing_wins() {
        let a = props(&[
            ("application.name", "Firefox"),
            ("application.process.binary", "firefox"),
        ]);
        let b = props(&[
            ("application.process.binary", "firefox"),
            ("application.icon-name", "firefox"),
        ]);
        let c = props(&[("application.process.binary", "spotify")]);
        let own = props(&[("application.name", "CapturaX"), ("application.process.id", "7")]);
        let node = |id, props, running| StreamNode {
            id,
            props,
            client: None,
            running,
        };
        let nodes = [
            node(1, &a, false),
            node(2, &b, true),
            node(3, &c, false),
            node(4, &own, true),
        ];
        assert_eq!(
            listed(&nodes, 7),
            vec![
                Listed {
                    key: "firefox".into(),
                    name: "Firefox".into(),
                    icon_name: Some("firefox".into()),
                    state: AppState::Playing,
                },
                Listed {
                    key: "spotify".into(),
                    name: "Spotify".into(),
                    icon_name: None,
                    state: AppState::Open,
                },
            ]
        );
    }

    #[test]
    fn a_rule_takes_the_apps_it_names() {
        let discord = props(&[("application.process.binary", "Discord")]);
        let mpv = props(&[("application.process.binary", "mpv")]);
        let nameless = props(&[]);
        let own = props(&[("node.name", "capturax.system.2")]);
        let node = |props| StreamNode {
            id: 1,
            props,
            client: None,
            running: true,
        };
        let system = Rule::System(vec!["discord".into()]);
        assert!(!system.takes(&node(&discord), 1));
        assert!(system.takes(&node(&mpv), 1));
        // A node with no name still sounds: System takes it.
        assert!(system.takes(&node(&nameless), 1));
        assert!(!system.takes(&node(&own), 1));
        let app = Rule::App("discord".into());
        assert!(app.takes(&node(&discord), 1));
        assert!(!app.takes(&node(&mpv), 1));
        assert!(!app.takes(&node(&nameless), 1));
    }

    fn port(node: u32, output: bool, channel: &str) -> Port {
        Port {
            node,
            output,
            monitor: false,
            channel: channel.into(),
        }
    }

    #[test]
    fn each_output_links_to_the_sinks_input_of_its_channel() {
        let mut ports = BTreeMap::new();
        // The sink (node 9): its inputs, from 90 on, and a monitor.
        for (id, channel) in (90..).zip(SINK) {
            ports.insert(id, port(9, false, channel));
        }
        ports.insert(
            99,
            Port {
                monitor: true,
                ..port(9, true, "FL")
            },
        );
        // A stereo app (node 1), a mono app (node 2), a surround app (node 3) with a top channel, channels
        // with no place (node 5).
        ports.insert(10, port(1, true, "FL"));
        ports.insert(11, port(1, true, "FR"));
        ports.insert(20, port(2, true, "MONO"));
        ports.insert(30, port(3, true, "FC"));
        ports.insert(31, port(3, true, "LFE"));
        ports.insert(32, port(3, true, "SL"));
        ports.insert(33, port(3, true, "SR"));
        ports.insert(34, port(3, true, "TFL"));
        ports.insert(35, port(3, true, "FL"));
        ports.insert(50, port(5, true, "AUX0"));
        ports.insert(51, port(5, true, "AUX1"));
        // An app not taken (node 4).
        ports.insert(40, port(4, true, "FL"));
        assert_eq!(
            wanted_links(&[1, 2, 3, 5], &ports, 9),
            vec![
                (10, 90),
                (11, 91),
                (20, 90),
                (20, 91),
                (30, 94),
                (32, 97),
                (33, 98),
                (34, 92),
                (35, 92),
                (50, 90),
                (51, 91)
            ]
        );
        // No sink ports yet: nothing.
        assert!(wanted_links(&[1], &ports, 8).is_empty());
    }

    #[test]
    fn a_surround_app_at_full_level_stays_within_it_and_a_stereo_one_is_unchanged() {
        let mix = Mix::new();
        let mut surround = [1.0; SINK.len()];
        surround[..STEREO].fill(0.0);
        let [left, right] = mix.frame(&surround);
        assert!(left == right && (0.999..=1.000_01).contains(&left), "{left}");
        let mut stereo = [0.0; SINK.len()];
        stereo[..STEREO].copy_from_slice(&[1.0, -0.5]);
        assert_eq!(mix.frame(&stereo), [1.0, -0.5]);
        // Each channel on its own side, the center on both.
        for (channel, sides) in [
            ("FL", (true, false)),
            ("SR", (false, true)),
            ("RL", (true, false)),
            ("FC", (true, true)),
        ] {
            let alone = SINK.map(|name| if name == channel { 1.0 } else { 0.0 });
            let [left, right] = mix.frame(&alone);
            assert_eq!((left > 0.0, right > 0.0), sides, "{channel}");
        }
    }

    #[test]
    fn icons_are_looked_up_in_the_theme_then_pixmaps() {
        let dirs = [PathBuf::from("/home/u/.local/share"), PathBuf::from("/usr/share")];
        let paths = icon_paths("mpv", &dirs);
        assert_eq!(
            paths[0],
            PathBuf::from("/home/u/.local/share/icons/hicolor/64x64/apps/mpv.png")
        );
        assert!(paths.contains(&PathBuf::from("/usr/share/icons/hicolor/scalable/apps/mpv.svg")));
        let user_svg = paths
            .iter()
            .position(|p| *p == Path::new("/home/u/.local/share/icons/hicolor/scalable/apps/mpv.svg"));
        let system_png = paths
            .iter()
            .position(|p| *p == Path::new("/usr/share/icons/hicolor/64x64/apps/mpv.png"));
        assert!(user_svg < system_png, "the user's theme first");
        assert_eq!(paths.last(), Some(&PathBuf::from("/usr/share/pixmaps/mpv.svg")));
        assert_eq!(
            icon_paths("/opt/app/icon.png", &dirs),
            [PathBuf::from("/opt/app/icon.png")]
        );
    }
}
