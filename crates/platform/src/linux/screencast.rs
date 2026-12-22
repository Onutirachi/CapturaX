//! The ScreenCast portal (recording research R9, contracts/platform.md "Screen sharing portal")
//! through `zbus`: `CreateSession`, `SelectSources`, `Start` (the system's picker, or the saved
//! source with a valid restore token) and `OpenPipeWireRemote`, then the session's `Closed`
//! signal until the app closes it.
//!
//! Each [`ScreenCast`] has its own bus connection and `screencast` thread: the portal ends a
//! session when its connection goes, and closing the connection ends the thread's wait for
//! signals, so nothing is left behind by a cast that was closed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message};

use super::portal::{self, DESTINATION, PATH, REQUEST, SESSION};
use crate::screencast::{Cast, CastEvent, Selection, kind_of, selection, size_of};

const SCREENCAST: &str = "org.freedesktop.portal.ScreenCast";

type Results = HashMap<String, OwnedValue>;
type Streams = Vec<(u32, Results)>;
type OnEvent = Box<dyn Fn(CastEvent) + Send + Sync>;

/// What the portal offers here: its version, source types and cursor modes.
fn offer(connection: &Connection) -> zbus::Result<(u32, u32, u32)> {
    let proxy = Proxy::new(connection, DESTINATION, PATH, SCREENCAST)?;
    let version: u32 = proxy.get_property("version")?;
    let types: u32 = proxy.get_property("AvailableSourceTypes")?;
    // Version 1 has no cursor modes.
    let cursors: u32 = proxy.get_property("AvailableCursorModes").unwrap_or(0);
    Ok((version, types, cursors))
}

pub(crate) fn available() -> bool {
    let offered = Connection::session().and_then(|connection| offer(&connection));
    match offered {
        Ok((version, types, cursors)) => selection(version, types, cursors, None).is_some(),
        Err(err) => {
            log::info!("screencast: no ScreenCast portal: {err}");
            false
        }
    }
}

/// What the app's thread and the `screencast` thread share.
#[derive(Default)]
struct Shared {
    /// `close` was called: no more events.
    closed: AtomicBool,
    connection: Mutex<Option<Connection>>,
    /// The portal session, once created.
    session: Mutex<Option<OwnedObjectPath>>,
}

pub(crate) struct ScreenCast {
    shared: Arc<Shared>,
}

impl ScreenCast {
    pub(crate) fn start(token: Option<String>, on_event: OnEvent) -> ScreenCast {
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        let on_event = Arc::new(on_event);
        let report = on_event.clone();
        let spawned = std::thread::Builder::new().name("screencast".into()).spawn(move || {
            let emit = |event: CastEvent| {
                if !state.closed.load(Ordering::Acquire) {
                    on_event(event);
                }
            };
            let outcome = run(&state, token, &emit);
            match outcome {
                Ok(()) => {}
                Err(Stop::Unavailable(why)) => {
                    log::info!("screencast: no ScreenCast portal: {why}");
                    emit(CastEvent::Unavailable);
                }
                Err(Stop::Failed(why)) => {
                    log::warn!("screencast: {why}");
                    emit(CastEvent::Failed(why));
                }
            }
            end(&state);
        });
        if let Err(err) = spawned {
            log::warn!("screencast: cannot start the screencast thread: {err}");
            report(CastEvent::Failed(format!("cannot start the screencast thread: {err}")));
        }
        ScreenCast { shared }
    }

    pub(crate) fn close(&mut self) {
        if self.shared.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        end(&self.shared);
    }
}

/// Closes the portal session and the connection, which ends the `screencast` thread's wait.
fn end(shared: &Shared) {
    let session = lock(&shared.session).take();
    let Some(connection) = lock(&shared.connection).take() else {
        return;
    };
    if let Some(session) = session {
        let closed = Proxy::new(&connection, DESTINATION, session.as_str(), SESSION)
            .and_then(|proxy| proxy.call_method("Close", &()).map(|_| ()));
        if let Err(err) = closed {
            log::debug!("screencast: closing the portal session: {err}");
        }
    }
    if let Err(err) = connection.close() {
        log::debug!("screencast: closing the bus connection: {err}");
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why the thread stopped early.
enum Stop {
    Unavailable(String),
    Failed(String),
}

impl From<zbus::Error> for Stop {
    fn from(err: zbus::Error) -> Stop {
        Stop::Failed(err.to_string())
    }
}

/// How one portal session ended.
enum Outcome {
    /// Cancelled, closed, or streamed until its end.
    Done,
    /// The portal gave no stream, with why.
    NoStream(String),
}

/// How a wait for a request's answer ended.
enum Answer {
    /// The response code (0 done, 1 cancelled by the user, 2 ended another way) and results.
    Response(u32, Results),
    /// The portal closed the session meanwhile.
    SessionClosed,
    /// The connection was closed (`close`).
    Ended,
}

struct Worker<'a> {
    screencast: Proxy<'static>,
    messages: MessageIterator,
    next_token: u32,
    session: Option<OwnedObjectPath>,
    shared: &'a Shared,
}

fn run(shared: &Shared, token: Option<String>, emit: &dyn Fn(CastEvent)) -> Result<(), Stop> {
    let connection = Connection::session().map_err(|err| Stop::Unavailable(err.to_string()))?;
    {
        let mut kept = lock(&shared.connection);
        if shared.closed.load(Ordering::Acquire) {
            return Ok(());
        }
        *kept = Some(connection.clone());
    }
    portal::register(&connection, "screencast");
    let (version, types, cursors) = offer(&connection).map_err(|err| Stop::Unavailable(err.to_string()))?;
    let Some(selection) = selection(version, types, cursors, token) else {
        return Err(Stop::Unavailable(format!(
            "the portal shares no screen nor window (types {types})"
        )));
    };
    log::info!("screencast: ScreenCast portal version {version}, types {types}, cursor modes {cursors}");

    // Every signal under the portal's path (the requests' answers and the session's `Closed`),
    // subscribed before any call so no answer is missed.
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .path_namespace(PATH)?
        .build();
    let messages = MessageIterator::for_match_rule(rule, &connection, None)?;
    let mut worker = Worker {
        screencast: Proxy::new_owned(connection.clone(), DESTINATION, PATH, SCREENCAST)?,
        messages,
        next_token: 0,
        session: None,
        shared,
    };
    worker.cast(&selection, emit)
}

impl Worker<'_> {
    /// A new `handle_token`.
    fn token(&mut self, kind: &str) -> String {
        self.next_token += 1;
        format!("capturax_{kind}_{}", self.next_token)
    }

    /// The cast with the saved token, if any; a saved source that gives no stream (the window
    /// closed, the screen gone) is forgotten and the picker opens once (hardening FR-015,
    /// research R13): the new choice's token replaces the saved one.
    fn cast(&mut self, selection: &Selection, emit: &dyn Fn(CastEvent)) -> Result<(), Stop> {
        let saved = selection.persist.as_ref().and_then(|(_, saved)| saved.as_deref());
        match self.attempt(selection, saved, emit)? {
            Outcome::Done => Ok(()),
            Outcome::NoStream(why) if saved.is_some() => {
                log::info!("screencast: the saved source gave no stream ({why}); asking the user");
                self.close_session();
                match self.attempt(selection, None, emit)? {
                    Outcome::Done => Ok(()),
                    Outcome::NoStream(why) => Err(Stop::Failed(why)),
                }
            }
            Outcome::NoStream(why) => Err(Stop::Failed(why)),
        }
    }

    /// Closes the session of a failed attempt; its `Closed` signal is not the next one's.
    fn close_session(&mut self) {
        let Some(session) = self.session.take() else {
            return;
        };
        lock(&self.shared.session).take();
        let closed = Proxy::new(self.screencast.connection(), DESTINATION, session.as_str(), SESSION)
            .and_then(|proxy| proxy.call_method("Close", &()).map(|_| ()));
        if let Err(err) = closed {
            log::debug!("screencast: closing the portal session: {err}");
        }
    }

    /// One portal session: `saved` is the token to restore, None to open the picker.
    fn attempt(
        &mut self,
        selection: &Selection,
        saved: Option<&str>,
        emit: &dyn Fn(CastEvent),
    ) -> Result<Outcome, Stop> {
        // The session.
        let token = self.token("cast");
        let session_token = self.token("session");
        let options = HashMap::from([
            ("handle_token", Value::from(token.as_str())),
            ("session_handle_token", Value::from(session_token.as_str())),
        ]);
        let handle: OwnedObjectPath = self.screencast.call("CreateSession", &(options,))?;
        let results = match self.wait(&handle)? {
            Answer::Response(0, results) => results,
            Answer::Response(code, _) => return Err(Stop::Failed(format!("the session was refused ({code})"))),
            Answer::SessionClosed | Answer::Ended => return Ok(Outcome::Done),
        };
        let session = session_handle(&results).ok_or_else(|| Stop::Failed("no session handle".into()))?;
        self.session = Some(session.clone());
        {
            let mut kept = lock(&self.shared.session);
            if self.shared.closed.load(Ordering::Acquire) {
                return Ok(Outcome::Done);
            }
            *kept = Some(session.clone());
        }

        // What may be picked. KDE refuses a token it cannot read (`InvalidArgument`) instead of
        // showing the picker: asked again without it.
        let handle = match self.select_sources(&session, selection, saved) {
            Err(err) if saved.is_some() => {
                log::info!("screencast: the saved source was refused ({err}); asking the user");
                self.select_sources(&session, selection, None)?
            }
            other => other?,
        };
        match self.wait(&handle)? {
            Answer::Response(0, _) => {}
            Answer::Response(1, _) => {
                emit(CastEvent::Cancelled);
                return Ok(Outcome::Done);
            }
            Answer::Response(code, _) => return Err(Stop::Failed(format!("the sources were refused ({code})"))),
            Answer::SessionClosed => {
                emit(CastEvent::Closed);
                return Ok(Outcome::Done);
            }
            Answer::Ended => return Ok(Outcome::Done),
        }

        // The picker, or the saved source.
        let token = self.token("cast");
        let options = HashMap::from([("handle_token", Value::from(token.as_str()))]);
        let handle: OwnedObjectPath = self.screencast.call("Start", &(&session, "", options))?;
        let results = match self.wait(&handle)? {
            Answer::Response(0, results) => results,
            Answer::Response(1, _) => {
                // The portal has ended the session itself.
                lock(&self.shared.session).take();
                emit(CastEvent::Cancelled);
                return Ok(Outcome::Done);
            }
            Answer::Response(code, _) if saved.is_some() => {
                return Ok(Outcome::NoStream(format!("the sharing was refused ({code})")));
            }
            Answer::Response(code, _) => return Err(Stop::Failed(format!("the sharing was refused ({code})"))),
            Answer::SessionClosed => {
                emit(CastEvent::Closed);
                return Ok(Outcome::Done);
            }
            Answer::Ended => return Ok(Outcome::Done),
        };
        let streams = get::<Streams>(&results, "streams").unwrap_or_default();
        let restore_token = get::<String>(&results, "restore_token").filter(|token| !token.is_empty());
        let Some((node, properties)) = streams.into_iter().next() else {
            return Ok(Outcome::NoStream("the portal gave no stream".into()));
        };
        let source_type = get::<u32>(&properties, "source_type");
        let size = get::<(i32, i32)>(&properties, "size");
        log::info!(
            "screencast: node {node}, source type {source_type:?}, size {size:?}, id {:?}, token {}",
            get::<String>(&properties, "id"),
            if restore_token.is_some() { "given" } else { "none" }
        );

        // The PipeWire remote.
        let options: HashMap<&str, Value> = HashMap::new();
        let fd: zbus::zvariant::OwnedFd = self.screencast.call("OpenPipeWireRemote", &(&session, options))?;
        let (width, height) = size_of(size);
        emit(CastEvent::Started {
            cast: Cast {
                fd: fd.into(),
                node,
                kind: kind_of(source_type),
                name: String::new(),
                width,
                height,
            },
            token: restore_token,
        });

        // Until the system stops the sharing or the app closes it.
        loop {
            match self.next() {
                Some(message) if self.closes_session(&message) => {
                    log::info!("screencast: the system stopped the sharing");
                    lock(&self.shared.session).take();
                    emit(CastEvent::Closed);
                    return Ok(Outcome::Done);
                }
                Some(_) => {}
                None => return Ok(Outcome::Done),
            }
        }
    }

    /// `SelectSources` with `restore` as the saved token; the request to wait on.
    fn select_sources(
        &mut self,
        session: &OwnedObjectPath,
        selection: &Selection,
        restore: Option<&str>,
    ) -> zbus::Result<OwnedObjectPath> {
        let token = self.token("cast");
        let mut options = HashMap::from([
            ("handle_token", Value::from(token.as_str())),
            ("types", Value::from(selection.types)),
            ("multiple", Value::from(false)),
        ]);
        if let Some(mode) = selection.cursor_mode {
            options.insert("cursor_mode", Value::from(mode));
        }
        if let Some((persist, _)) = &selection.persist {
            options.insert("persist_mode", Value::from(*persist));
            if let Some(restore) = restore {
                options.insert("restore_token", Value::from(restore));
            }
        }
        self.screencast.call("SelectSources", &(session, options))
    }

    /// The next signal; None once the connection is closed.
    fn next(&mut self) -> Option<Message> {
        loop {
            match self.messages.next()? {
                Ok(message) => return Some(message),
                // The socket closed (`close`, or the bus went away).
                Err(zbus::Error::InputOutput(_)) => return None,
                Err(err) => log::debug!("screencast: bad portal signal: {err}"),
            }
        }
    }

    fn closes_session(&self, message: &Message) -> bool {
        let header = message.header();
        header.interface().is_some_and(|name| name.as_str() == SESSION)
            && header.member().is_some_and(|name| name.as_str() == "Closed")
            && header
                .path()
                .zip(self.session.as_ref())
                .is_some_and(|(path, session)| path.as_str() == session.as_str())
    }

    /// Waits for the answer on `request` (the picker may stay open for long: no timeout).
    fn wait(&mut self, request: &OwnedObjectPath) -> zbus::Result<Answer> {
        while let Some(message) = self.next() {
            if self.closes_session(&message) {
                return Ok(Answer::SessionClosed);
            }
            let header = message.header();
            let answers = header.interface().is_some_and(|name| name.as_str() == REQUEST)
                && header.member().is_some_and(|name| name.as_str() == "Response")
                && header.path().is_some_and(|path| path.as_str() == request.as_str());
            if answers {
                let (code, results) = message.body().deserialize::<(u32, Results)>()?;
                return Ok(Answer::Response(code, results));
            }
        }
        Ok(Answer::Ended)
    }
}

/// A result's value as `T`; None when missing or of another type.
fn get<T>(results: &Results, key: &str) -> Option<T>
where
    T: TryFrom<OwnedValue>,
{
    let value = results.get(key)?.try_clone().ok()?;
    T::try_from(value).ok()
}

/// `session_handle`: a string in the portal's spec, an object path from some portals.
fn session_handle(results: &Results) -> Option<OwnedObjectPath> {
    get::<String>(results, "session_handle")
        .and_then(|text| OwnedObjectPath::try_from(text).ok())
        .or_else(|| get::<OwnedObjectPath>(results, "session_handle"))
}
