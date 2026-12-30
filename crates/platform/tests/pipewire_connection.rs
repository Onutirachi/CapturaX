//! The `pipewire` thread's connection: tried again from the first one on, with its state said
//! (spec 20261225-232827-reliability, FR-016), and a server without sound told from one with it
//! (spec 20261227-105904-compatibility, FR-026). The server is one of the test's own, in a folder
//! of its own and with no devices: the user's sound is never touched. The only test of this file:
//! it sets the process's environment.
#![cfg(target_os = "linux")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use capturax_platform::audio::AudioEvent::{self, Added};
use capturax_platform::audio::{Flow, Monitor};

/// Enough for a try every second and a server's start on a busy machine.
const WAIT: Duration = Duration::from_secs(20);

const CONFIG: &str = r#"
context.properties = { core.daemon = true, core.name = pipewire-0 }
context.spa-libs = { support.* = support/libspa-support }
context.modules = [
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-access }
    { name = libpipewire-module-adapter }
]
"#;

/// Makes a node without a device.
fn node(name: &str, class: &str) -> String {
    format!("create-node adapter {{ factory.name=support.null-audio-sink node.name={name} media.class={class} }}")
}

/// The test's folder, removed at the end.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The test's server, killed when dropped.
struct Server(Child);

impl Server {
    /// None when PipeWire's server is not installed.
    fn start(folder: &Path) -> Option<Self> {
        match Command::new("pipewire")
            .arg("-c")
            .arg(folder.join("server.conf"))
            .stdout(Stdio::null())
            .spawn()
        {
            Ok(child) => Some(Self(child)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => panic!("pipewire: {error}"),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn next(events: &Receiver<AudioEvent>) -> AudioEvent {
    events.recv_timeout(WAIT).expect("an audio event")
}

#[test]
fn a_server_that_is_not_there_is_waited_for() {
    let folder = Folder(std::env::temp_dir().join(format!("capturax-pipewire-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    std::fs::write(folder.0.join("server.conf"), CONFIG).unwrap();
    // SAFETY: the process's only test, before it starts any thread.
    unsafe {
        std::env::set_var("PIPEWIRE_RUNTIME_DIR", &folder.0);
        std::env::remove_var("PIPEWIRE_REMOTE");
    }

    let (sender, events) = channel();
    let _monitor = Monitor::start(move |event| {
        let _ = sender.send(event);
    })
    .expect("the monitor starts without PipeWire");
    assert_eq!(next(&events), AudioEvent::Connected(false));

    let Some(server) = Server::start(&folder.0) else {
        eprintln!("pipewire is not installed: only the missing server was tested");
        return;
    };
    assert_eq!(next(&events), AudioEvent::Connected(true));
    let empty = AudioEvent::Listed {
        inputs: Vec::new(),
        outputs: Vec::new(),
        default_output: None,
    };
    assert_eq!(next(&events), empty);
    assert_eq!(next(&events), AudioEvent::NoSound(true));

    // An output comes and leaves. `pw-cli` keeps what it made while it runs.
    match Command::new("pw-cli")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
    {
        Ok(mut cli) => {
            let mut commands = cli.stdin.take().unwrap();
            writeln!(commands, "{}", node("capturax.test.sink", "Audio/Sink")).unwrap();
            let Added(sink) = next(&events) else {
                panic!("the sink was not added");
            };
            assert_eq!(sink.id, "capturax.test.sink");
            assert_eq!(next(&events), AudioEvent::NoSound(false));
            // Inputs without a card (source fixes FR-013).
            let mut made = vec![sink.id];
            for (name, class) in [
                ("capturax.test.virtual", "Audio/Source/Virtual"),
                ("capturax.test.duplex", "Audio/Duplex"),
            ] {
                writeln!(commands, "{}", node(name, class)).unwrap();
                let Added(input) = next(&events) else {
                    panic!("{class} was not added");
                };
                assert_eq!((input.id.as_str(), input.flow), (name, Flow::Input));
                made.push(input.id);
            }
            let _ = cli.kill();
            let _ = cli.wait();
            for _ in 0..made.len() {
                let AudioEvent::Removed(id) = next(&events) else {
                    panic!("a node was not removed");
                };
                made.retain(|made| *made != id);
            }
            assert!(made.is_empty(), "{made:?}");
            assert_eq!(next(&events), AudioEvent::NoSound(true));
        }
        Err(error) => eprintln!("pw-cli: {error}: the output that comes was not tested"),
    }

    // Lost later, and back: the list is not sent again.
    drop(server);
    assert_eq!(next(&events), AudioEvent::Connected(false));
    assert_eq!(next(&events), AudioEvent::NoSound(false));
    let _server = Server::start(&folder.0);
    assert_eq!(next(&events), AudioEvent::Connected(true));
    assert_eq!(next(&events), AudioEvent::NoSound(true));
    assert_eq!(events.recv_timeout(Duration::from_millis(500)).ok(), None);
}
