//! The router openings of a live (direct link T055, FR-016, research R14), on a thread of their own
//! so that a slow router never delays the live (FR-019): the port mapped and the IPv6 firewall
//! opened at Go live, both renewed while it runs, asked again while they fail (compatibility FR-019),
//! made again when the PC's addresses change (FR-020) and closed at its end; and, at the app's start,
//! the openings that a crash left. Each opening made or closed is an [`Event`]: the app keeps the
//! settings' list with them.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddrV4};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ::live::links::{Mapping, RouterFound};
use ::live::upnp::{self, Opening, Router, UpnpError};
use settings::{Opening as Saved, OpeningKind};

/// How long the search for a router may take.
const SEARCH: Duration = Duration::from_secs(2);
/// When a live searches again after no router answered, asks again for an opening that failed, and
/// reads the router's internet address again, which may change (FR-013).
const AGAIN: Duration = Duration::from_secs(60);
/// How many times an earlier run's openings are tried at one start, [`AGAIN`] apart: an app started with the
/// system may come before its network. What is left waits for the next start.
const CLEAN_TRIES: u32 = 5;
/// Asks in a row without an answer after which the router is searched again: one may be lost by chance.
const UNANSWERED: u32 = 2;
/// The openings' renewal; the router drops them an hour after the last time ([`upnp::LEASE`]).
const RENEW: Duration = Duration::from_secs(20 * 60);
/// The most a quit that did not end the live first waits for its openings to close.
const QUIT_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Made: recorded for the cleanup after a crash.
    Opened(Saved),
    /// Closed, or not the app's any more: out of the record.
    Closed(Saved),
    /// What the router says now: once after the search, then when it changes.
    Found(State),
    /// After [`Keeper::stop`]: nothing more comes from it.
    Ended,
}

/// What a live's router says (FR-013, FR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// None: no router answered.
    pub router: Option<RouterFound>,
    /// The PC's address it lets inbound IPv6 to the port in for; None: for none.
    pub pinhole: Option<Ipv6Addr>,
    /// Asked, no router let inbound IPv6 in, and none said that its firewall is off (compatibility
    /// FR-022). False until the answer.
    pub ipv6_unconfirmed: bool,
}

/// The PC's side of its network, read again every 30 s during a live (Access's gathering). None: none now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Addresses {
    pub ipv4: Option<Ipv4Addr>,
    pub ipv6: Option<Ipv6Addr>,
    pub gateway: Option<Ipv4Addr>,
}

impl Addresses {
    pub fn read() -> Self {
        Self {
            ipv4: platform::net::local_ipv4(),
            ipv6: platform::net::global_ipv6(),
            gateway: platform::net::default_gateway(),
        }
    }
}

/// The openings of one live, kept by a thread until stopped.
pub struct Keeper {
    /// The PC's addresses, for a live's keeper; dropped to stop.
    inbox: Sender<Addresses>,
    thread: JoinHandle<()>,
}

impl Keeper {
    /// Finds the router and makes the openings of `port` to `pc` once `after`, the thread that last
    /// talked to the router, is done: it may be closing the same port. None when no thread starts.
    pub fn start(
        port: u16,
        pc: Addresses,
        after: Option<JoinHandle<()>>,
        send: impl Fn(Event) + Send + 'static,
    ) -> Option<Self> {
        let (inbox, told) = channel();
        let thread = spawn(move || {
            // Told even by a panic: the live's end waits for it.
            let _ended = OnDrop(|| send(Event::Ended));
            join(after);
            let find = |ipv4, gateway| upnp::discover(ipv4, gateway, SEARCH).ok();
            keep(Keeping::new(find, port, pc, &send, Instant::now()), &told);
        })?;
        Some(Self { inbox, thread })
    }

    /// The PC's addresses now: the openings follow the ones that changed.
    pub fn follow(&self, pc: Addresses) {
        // An error is a thread that ended: its end was told.
        let _ = self.inbox.send(pc);
    }

    /// Closes the openings; [`Event::Ended`] follows. The thread is for the next one's `after`.
    pub fn stop(self) -> JoinHandle<()> {
        self.thread
    }

    /// Closes the openings at a quit, waiting for it a short time. What is left stays recorded.
    pub fn quit(self) {
        let Self { inbox, thread } = self;
        drop(inbox);
        let until = Instant::now() + QUIT_WAIT;
        while !thread.is_finished() && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Closes the openings an earlier run left (`left`, the settings' list), on a thread, until stopped.
pub fn clean(mut left: Vec<Saved>, send: impl Fn(Event) + Send + 'static) -> Option<Keeper> {
    if left.is_empty() {
        return None;
    }
    log::info!("router: {} opening(s) left by an earlier run", left.len());
    let (inbox, stopped) = channel();
    let thread = spawn(move || {
        for _ in 0..CLEAN_TRIES {
            left = clean_up(left, |saved| upnp::router_at(&saved.service, &saved.router), &send);
            if left.is_empty() || stopped.recv_timeout(AGAIN) != Err(RecvTimeoutError::Timeout) {
                break;
            }
        }
    })?;
    Some(Keeper { inbox, thread })
}

/// Asks the router, on a thread, what a live on `port` would find (Access shown before a live);
/// None for no router. False when no thread starts.
pub fn check(port: u16, pc: Ipv4Addr, send: impl FnOnce(Option<RouterFound>) + Send + 'static) -> bool {
    spawn(move || {
        let found = upnp::discover(pc, platform::net::default_gateway(), SEARCH).ok();
        send(found.map(|router| look(&router, port, pc)));
    })
    .is_some()
}

fn spawn(run: impl FnOnce() + Send + 'static) -> Option<JoinHandle<()>> {
    thread::Builder::new()
        .name("router".into())
        .spawn(run)
        .inspect_err(|e| log::warn!("router: no thread: {e}"))
        .ok()
}

fn join(thread: Option<JoinHandle<()>>) {
    if let Some(thread) = thread
        && thread.join().is_err()
    {
        log::error!("router: the thread before panicked");
    }
}

struct OnDrop<F: Fn()>(F);

impl<F: Fn()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// What is asked of a router; the tests have their own.
trait Gateway: Clone + Sync {
    fn external_ipv4(&self) -> Result<Ipv4Addr, UpnpError>;
    fn mapping(&self, port: u16) -> Result<Option<SocketAddrV4>, UpnpError>;
    fn add_mapping(&self, port: u16, client: Ipv4Addr) -> Result<Opening, UpnpError>;
    fn add_pinhole(&self, client: Ipv6Addr, port: u16) -> Result<Opening, UpnpError>;
    fn firewall_enabled(&self) -> Result<bool, UpnpError>;
    fn renew(&self, opening: &Opening) -> Result<(), UpnpError>;
    fn remove(&self, opening: &Opening) -> Result<(), UpnpError>;
    /// The type and control URL of the service that made `opening`.
    fn service(&self, opening: &Opening) -> (String, String);
}

impl Gateway for Router {
    fn external_ipv4(&self) -> Result<Ipv4Addr, UpnpError> {
        self.external_ipv4()
    }
    fn mapping(&self, port: u16) -> Result<Option<SocketAddrV4>, UpnpError> {
        self.mapping(port)
    }
    fn add_mapping(&self, port: u16, client: Ipv4Addr) -> Result<Opening, UpnpError> {
        self.add_mapping(port, client)
    }
    fn add_pinhole(&self, client: Ipv6Addr, port: u16) -> Result<Opening, UpnpError> {
        self.add_pinhole(client, port)
    }
    fn firewall_enabled(&self) -> Result<bool, UpnpError> {
        self.firewall_enabled()
    }
    fn renew(&self, opening: &Opening) -> Result<(), UpnpError> {
        self.renew(opening)
    }
    fn remove(&self, opening: &Opening) -> Result<(), UpnpError> {
        self.remove(opening)
    }
    fn service(&self, opening: &Opening) -> (String, String) {
        self.service(opening)
            .map(|service| (service.kind.to_owned(), service.control_url.clone()))
            .unwrap_or_default()
    }
}

/// Runs `keeping`, following the addresses told, until stopped, then closes its openings. The inbox
/// is looked at between two steps, so a stop waits for one exchange at most.
fn keep<G, F, S>(mut keeping: Keeping<G, F, S>, told: &Receiver<Addresses>)
where
    G: Gateway,
    F: Fn(Ipv4Addr, Option<Ipv4Addr>) -> Option<G>,
    S: Fn(Event),
{
    let mut next = Instant::now();
    loop {
        match told.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(pc) => {
                keeping.follow(pc, Instant::now());
                next = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => next = keeping.step(Instant::now()),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    keeping.close();
}

/// An opening made, with the router that made it: only that one can close it.
struct Made<G> {
    router: G,
    opening: Opening,
    /// A try to close it failed: another PC may have its port by the next one.
    left: bool,
}

/// An opening the live wants.
struct Wanted<G> {
    /// Made: closed at the end.
    held: Option<Made<G>>,
    /// When it is asked for or renewed; None: not any more.
    next: Option<Instant>,
    /// The last failure, logged once while it repeats.
    failed: Option<UpnpError>,
}

impl<G> Default for Wanted<G> {
    fn default() -> Self {
        Self {
            held: None,
            next: None,
            failed: None,
        }
    }
}

impl<G> Wanted<G> {
    /// Logs what the router answered about `what`.
    fn heard(&mut self, what: &str, failed: Option<UpnpError>) {
        if let Some(e) = failed.as_ref().filter(|_| failed != self.failed) {
            log::warn!("router: {what} not open: {e:?}");
        }
        self.failed = failed;
    }
}

/// One live's search, openings and renewals, each with its next time (contracts/router.md
/// "Keeping"). It never waits: the caller gives the time.
struct Keeping<G, F, S> {
    find: F,
    send: S,
    port_number: u16,
    /// Where the openings lead.
    pc: Addresses,
    router: Option<G>,
    /// The next search, while there is no router.
    search: Option<Instant>,
    /// The last search.
    searched: Instant,
    /// How many asks in a row, of either opening, the router did not answer.
    unanswered: u32,
    port: Wanted<G>,
    /// The next reading of the router's internet address.
    read: Option<Instant>,
    pinhole: Wanted<G>,
    /// Openings to an earlier address that their router did not close: tried again.
    left: Vec<Made<G>>,
    state: State,
    /// The state last told.
    told: Option<State>,
}

impl<G, F, S> Keeping<G, F, S>
where
    G: Gateway,
    F: Fn(Ipv4Addr, Option<Ipv4Addr>) -> Option<G>,
    S: Fn(Event),
{
    fn new(find: F, port: u16, pc: Addresses, send: S, now: Instant) -> Self {
        Self {
            find,
            send,
            port_number: port,
            pc,
            router: None,
            search: Some(now),
            searched: now,
            unanswered: 0,
            port: Wanted::default(),
            read: None,
            pinhole: Wanted::default(),
            left: Vec::new(),
            state: State {
                router: None,
                pinhole: None,
                ipv6_unconfirmed: false,
            },
            told: None,
        }
    }

    /// Does the first thing due at `now`, if any; gives when the next one is.
    fn step(&mut self, now: Instant) -> Instant {
        let due = |at: Option<Instant>| at.is_some_and(|at| at <= now);
        if due(self.search) {
            self.search(now);
        } else if due(self.port.next) {
            self.ask_port(now);
        } else if due(self.read) {
            self.read_address(now);
        } else if due(self.pinhole.next) {
            self.ask_pinhole(now);
        }
        // The port's answer waits for the address read right after it: told without one, Access would
        // look it up outside.
        if !due(self.read) && self.told != Some(self.state) {
            self.told = Some(self.state);
            (self.send)(Event::Found(self.state));
        }
        let times = [self.search, self.port.next, self.read, self.pinhole.next];
        times.into_iter().flatten().min().unwrap_or(now + AGAIN)
    }

    /// Closes the openings that lead to an address the PC no longer has, or were made by the router
    /// of a network it left; the next steps make the new ones. An address gone for a moment changes
    /// nothing.
    fn follow(&mut self, new: Addresses, now: Instant) {
        let changed = |new: Option<Ipv4Addr>, old| new.is_some() && new != old;
        let ipv4 = changed(new.ipv4, self.pc.ipv4);
        let gateway = new.ipv4.is_some() && changed(new.gateway, self.pc.gateway);
        let ipv6 = new.ipv6.is_some() && new.ipv6 != self.pc.ipv6;
        // Another network may give its gateway the same address: a new IPv4 searches again too, as
        // Tailscale does (research R11).
        let network = ipv4 || gateway;
        if network {
            self.pc.ipv4 = new.ipv4;
            self.pc.gateway = new.gateway;
        }
        if ipv6 {
            self.pc.ipv6 = new.ipv6;
        }
        let port = self.port.held.take_if(|_| network);
        let pinhole = self.pinhole.held.take_if(|_| gateway || ipv6);
        // At the same address may be another network's router, with another PC's port: asked first.
        let old = [port, pinhole]
            .into_iter()
            .flatten()
            .map(|made| Made { left: true, ..made });
        let kept = close_all(old.collect(), &self.send);
        if !kept.is_empty() {
            log::warn!("router: {} old opening(s) not closed yet", kept.len());
        }
        self.left.extend(kept);
        if network {
            log::info!("router: the PC's network changed: searched again");
            self.router = None;
            self.state.router = None;
            // Access forgot the old one's answer: the new one's is told even when equal.
            self.told = None;
            self.search = Some(now);
            self.port = Wanted::default();
            self.read = None;
        }
        if gateway || ipv6 {
            log::info!("router: IPv6 inbound asked for again");
            self.state.pinhole = None;
            // A search asks for it by itself.
            let asks = self.router.is_some() && self.pinhole.failed != Some(UpnpError::Unsupported);
            self.pinhole.next = asks.then_some(now);
        }
    }

    fn search(&mut self, now: Instant) {
        self.searched = now;
        self.unanswered = 0;
        self.router = self.pc.ipv4.and_then(|ipv4| (self.find)(ipv4, self.pc.gateway));
        if self.router.is_none() {
            self.search = Some(now + AGAIN);
            self.state.ipv6_unconfirmed = self.pinhole.held.is_none();
            return;
        }
        self.search = None;
        self.port.next = Some(now);
        self.read = Some(now);
        // One already made goes on as it was.
        if self.pinhole.held.is_none() {
            self.pinhole.next = self.pc.ipv6.map(|_| now);
        }
        // The port is asked for before this is told.
        self.state.router = Some(RouterFound {
            external: None,
            mapping: Mapping::Refused,
        });
    }

    /// After an ask that gave `failed`. A router that restarted may answer at another control address, and never
    /// again at the one it had: searched again after [`UNANSWERED`], once in [`AGAIN`] at most.
    fn answered(&mut self, failed: Option<&UpnpError>, now: Instant) {
        if !failed.is_some_and(is_silence) {
            self.unanswered = 0;
            return;
        }
        self.unanswered += 1;
        let (Some(router), Some(ipv4)) = (&self.router, self.pc.ipv4) else {
            return;
        };
        if self.unanswered < UNANSWERED || now < self.searched + AGAIN {
            return;
        }
        self.searched = now;
        let gateway = self.pc.gateway;
        let Some(found) = (self.find)(ipv4, gateway) else {
            return;
        };
        let (old, new) = (control_urls(router), control_urls(&found));
        // Another router answers while the gateway restarts: it is not the way to the internet.
        let hosts = |urls: &[String; 2]| urls.iter().find_map(|url| upnp::host(url));
        let is_ours = hosts(&new) == hosts(&old) || hosts(&new).is_some_and(|host| Some(host) == gateway);
        if new == old || !is_ours {
            return;
        }
        log::info!("router: found at another control address: the openings are asked for again");
        self.router = Some(found);
        self.unanswered = 0;
        // Recorded while the old address does not close them.
        self.left.extend(self.port.held.take());
        self.left.extend(self.pinhole.held.take());
        self.port = Wanted::default();
        self.port.next = Some(now);
        self.read = Some(now);
        self.pinhole = Wanted::default();
        self.pinhole.next = self.pc.ipv6.map(|_| now);
    }

    /// Maps the port, or maps it again: this renews it, and brings it back on a router that
    /// restarted.
    fn ask_port(&mut self, now: Instant) {
        // An earlier address's mapping holds the port.
        self.left = close_all(std::mem::take(&mut self.left), &self.send);
        let (Some(router), Some(found), Some(ipv4)) = (&self.router, &mut self.state.router, self.pc.ipv4) else {
            return;
        };
        let port = self.port_number;
        let wanted = &mut self.port;
        wanted.next = Some(now + AGAIN);
        let result = router.add_mapping(port, ipv4);
        let made = match &result {
            Ok(opening) => {
                wanted.next = Some(now + RENEW);
                Some(*opening)
            }
            // Some routers give it for other refusals too, or for this PC's own mapping.
            Err(UpnpError::Conflict) => match router.mapping(port) {
                // Not renewed by the router, so still asked every minute: it may end meanwhile.
                Ok(Some(client)) if client == SocketAddrV4::new(ipv4, port) => {
                    Some(Opening::Port { port, client: ipv4 })
                }
                Ok(Some(_)) => {
                    found.mapping = Mapping::Conflict;
                    // Another's now: it must not be closed.
                    if let Some(lost) = wanted.held.take() {
                        (self.send)(Event::Closed(saved(&lost.router, &lost.opening)));
                    }
                    None
                }
                Ok(None) | Err(_) => {
                    found.mapping = Mapping::Refused;
                    None
                }
            },
            // As it was: its lease outlives many tries.
            Err(e) if is_silence(e) && wanted.held.is_some() => None,
            Err(_) => {
                found.mapping = Mapping::Refused;
                None
            }
        };
        if let Some(opening) = made {
            found.mapping = Mapping::Made;
            let record = saved(router, &opening);
            // The port is this opening's now: closing an earlier address's would close it.
            self.left.retain(|left| {
                let left = saved(&left.router, &left.opening);
                (left.kind, &left.router) != (record.kind, &record.router)
            });
            let made = Made {
                router: router.clone(),
                opening,
                left: false,
            };
            if wanted.held.replace(made).is_none() {
                log::info!("router: IPv4 port open");
                (self.send)(Event::Opened(record));
            }
        }
        let failed = result.err();
        wanted.heard("IPv4 port", failed.clone().filter(|_| made.is_none()));
        self.answered(failed.as_ref(), now);
    }

    /// One that gives none now leaves the last one.
    fn read_address(&mut self, now: Instant) {
        self.read = Some(now + AGAIN);
        if let (Some(router), Some(found)) = (&self.router, &mut self.state.router)
            && let Ok(address) = router.external_ipv4()
        {
            found.external = Some(address);
        }
    }

    /// Opens the IPv6 firewall or renews the opening; one the router does not renew, for any reason but
    /// silence, is asked for again at once: the standard has the router extend the one there is and give
    /// its id. Not open, the router is asked whether its firewall is on: miniupnpd refuses an opening
    /// also when it is off (702), and then everything comes in without one.
    fn ask_pinhole(&mut self, now: Instant) {
        let wanted = &mut self.pinhole;
        wanted.next = None;
        let Some(client) = self.pc.ipv6 else {
            return;
        };
        let renewed = wanted.held.as_ref().map(|held| held.router.renew(&held.opening));
        // It restarted, and has none by that id.
        if renewed == Some(Err(UpnpError::Refused(upnp::NO_SUCH_PINHOLE)))
            && let Some(lost) = wanted.held.take()
        {
            (self.send)(Event::Closed(saved(&lost.router, &lost.opening)));
        }
        let result = match (renewed, &self.router) {
            (Some(result @ (Ok(()) | Err(UpnpError::NoAnswer))), _) => result,
            (refused, Some(router)) => router.add_pinhole(client, self.port_number).map(|opening| {
                let record = saved(router, &opening);
                let is_new = |made: &Made<G>| saved(&made.router, &made.opening) != record;
                // Opened again by the router under an id left to close, maybe for an earlier address: in use now.
                self.left.retain(|left| {
                    let left = saved(&left.router, &left.opening);
                    (left.kind, &left.router, &left.id) != (record.kind, &record.router, &record.id)
                });
                // The same id is the one held, extended.
                if wanted.held.as_ref().is_none_or(is_new) {
                    log::info!("router: IPv6 inbound open");
                    if let Some(old) = wanted.held.take() {
                        if refused == Some(Err(UpnpError::Refused(upnp::NOT_AUTHORIZED))) {
                            // Another PC's by now: not ours to close.
                            (self.send)(Event::Closed(saved(&old.router, &old.opening)));
                        } else {
                            self.left.push(old);
                        }
                    }
                    (self.send)(Event::Opened(record));
                    wanted.held = Some(Made {
                        router: router.clone(),
                        opening,
                        left: false,
                    });
                }
            }),
            // Kept, and tried again: there is no router to ask for another.
            (Some(result), None) if wanted.held.is_some() => result,
            // Asked for once a router is found.
            (_, None) => {
                self.state.pinhole = None;
                return;
            }
        };
        match &result {
            Ok(()) => {
                wanted.next = Some(now + RENEW);
                self.state.pinhole = Some(client);
            }
            // It has no such service: nothing to ask again.
            Err(UpnpError::Unsupported) if wanted.held.is_none() => self.state.pinhole = None,
            Err(e) => {
                wanted.next = Some(now + AGAIN);
                // Without an answer, a pinhole already made is as it was.
                if wanted.held.is_none() || !is_silence(e) {
                    self.state.pinhole = None;
                }
            }
        }
        let failed = result.err();
        wanted.heard("IPv6 inbound", failed.clone());
        let router = wanted.held.as_ref().map(|held| &held.router).or(self.router.as_ref());
        self.state.ipv6_unconfirmed =
            self.state.pinhole.is_none() && router.is_none_or(|router| router.firewall_enabled() != Ok(false));
        self.answered(failed.as_ref(), now);
    }

    /// Closes everything made. What is left stays recorded: the next start tries again.
    fn close(self) {
        let held = [self.port.held, self.pinhole.held].into_iter().flatten();
        close_all(held.chain(self.left).collect(), &self.send);
    }
}

/// No answer at the control address, or none of its service: the opening asked for is as it was.
fn is_silence(e: &UpnpError) -> bool {
    matches!(e, UpnpError::NoAnswer | UpnpError::Network(_))
}

/// Where `router` is asked for each kind of opening; empty for a service it does not have.
fn control_urls(router: &impl Gateway) -> [String; 2] {
    let (port, client) = (0, Ipv4Addr::UNSPECIFIED);
    let pinhole = Opening::Pinhole {
        id: 0,
        client: Ipv6Addr::UNSPECIFIED,
    };
    [Opening::Port { port, client }, pinhole].map(|opening| router.service(&opening).1)
}

/// Closes `openings`, each on the router that made it, side by side: one that does not answer takes
/// its 3 s. Gives back those not closed.
fn close_all<G: Gateway>(mut openings: Vec<Made<G>>, send: &impl Fn(Event)) -> Vec<Made<G>> {
    let removed: Vec<_> = thread::scope(|scope| {
        let removals: Vec<_> = openings
            .iter()
            .map(|Made { router, opening, left }| {
                scope.spawn(move || {
                    if *left {
                        remove_ours(router, opening)
                    } else {
                        match router.remove(opening) {
                            Err(UpnpError::Refused(upnp::NO_SUCH_ENTRY)) => Ok(()),
                            result => result,
                        }
                    }
                })
            })
            .collect();
        removals.into_iter().map(|removal| removal.join()).collect()
    });
    let mut removed = removed.into_iter();
    openings.retain_mut(|made| match removed.next() {
        Some(Ok(Ok(()))) => {
            send(Event::Closed(saved(&made.router, &made.opening)));
            false
        }
        failed => {
            // Told once while it repeats.
            if !std::mem::replace(&mut made.left, true) {
                log::warn!("router: {:?} not closed: {failed:?}", made.opening);
            }
            true
        }
    });
    openings
}

/// Closes `opening`, a port only while it is still mapped to the PC it was made for: another may have
/// taken it since. A router that then answers that there is none refuses this PC's new address. A pinhole the
/// router does not have, or that is another's by now, is done with; a port's 606 only says who may ask.
fn remove_ours(router: &impl Gateway, opening: &Opening) -> Result<(), UpnpError> {
    if let Opening::Port { port, client: made_for } = opening
        && router.mapping(*port)?.is_none_or(|client| client.ip() != made_for)
    {
        return Ok(());
    }
    match (opening, router.remove(opening)) {
        (Opening::Pinhole { .. }, Err(UpnpError::Refused(upnp::NOT_AUTHORIZED | upnp::NO_SUCH_PINHOLE))) => Ok(()),
        (_, result) => result,
    }
}

/// What the router says before a live, asking nothing of it: its internet address and whether the
/// port is free or already this PC's. Only another PC's mapping is a conflict; a router that does
/// not tell is asked at Go live.
fn look(router: &impl Gateway, port: u16, pc: Ipv4Addr) -> RouterFound {
    let mapping = match router.mapping(port) {
        Ok(Some(client)) if *client.ip() != pc => Mapping::Conflict,
        _ => Mapping::Possible,
    };
    RouterFound {
        external: router.external_ipv4().ok(),
        mapping,
    }
}

/// Closes each of `left` on its router and gives back those it could not. Not closed, it stays recorded: on a
/// router with no leases nothing else ever closes it (compatibility research R13, LIV-1).
fn clean_up<G: Gateway>(
    left: Vec<Saved>,
    router_of: impl Fn(&Saved) -> Option<G>,
    send: &impl Fn(Event),
) -> Vec<Saved> {
    let mut kept = Vec::new();
    for saved in left {
        match (router_of(&saved), opening(&saved)) {
            (Some(router), Some(opening)) => match remove_ours(&router, &opening) {
                Ok(()) => log::info!("router: cleaned {} {}", saved.kind.as_str(), saved.id),
                Err(e) => {
                    log::warn!("router: {} {} not cleaned: {e:?}", saved.kind.as_str(), saved.id);
                    kept.push(saved);
                    continue;
                }
            },
            _ => log::warn!("router: an opening that cannot be read; forgotten"),
        }
        send(Event::Closed(saved));
    }
    kept
}

/// `opening` as the settings keep it.
fn saved(router: &impl Gateway, opening: &Opening) -> Saved {
    let (kind, id, client) = match *opening {
        Opening::Port { port, client } => (OpeningKind::Port, port, client.to_string()),
        Opening::Pinhole { id, client } => (OpeningKind::Pinhole, id, client.to_string()),
    };
    let (service, url) = router.service(opening);
    Saved {
        kind,
        router: url,
        service,
        id: id.to_string(),
        client,
    }
}

/// A saved opening read back; None when its id or address is not one.
fn opening(saved: &Saved) -> Option<Opening> {
    let id = saved.id.parse().ok()?;
    Some(match saved.kind {
        OpeningKind::Port => Opening::Port {
            port: id,
            client: saved.client.parse().ok()?,
        },
        OpeningKind::Pinhole => Opening::Pinhole {
            id,
            client: saved.client.parse().ok()?,
        },
    })
}

/// The settings' list after `event`. An opening made again (the same port) stays once.
pub fn record(openings: &mut Vec<Saved>, event: &Event) {
    let (Event::Opened(changed) | Event::Closed(changed)) = event else {
        return;
    };
    openings.retain(|o| (o.kind, &o.router, &o.id) != (changed.kind, &changed.router, &changed.id));
    if let Event::Opened(opened) = event {
        openings.push(opened.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::Range;
    use std::sync::Mutex;

    const PC4: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 10);
    const OTHER: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 20);
    const PC6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0x10);
    const GATEWAY: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 1);
    const PC: Addresses = Addresses {
        ipv4: Some(PC4),
        ipv6: Some(PC6),
        gateway: Some(GATEWAY),
    };
    /// The addresses after a change.
    const NEW4: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 11);
    const NEW6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 1, 0, 0, 0, 0x10);
    const PORT: Opening = Opening::Port {
        port: 8787,
        client: PC4,
    };

    const ADDRESS: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 7);
    /// The renewal's time, in seconds.
    const RENEWED: u64 = RENEW.as_secs();

    /// A router on simulated time, which writes down when it is asked what.
    #[derive(Default)]
    struct Fake {
        /// Seconds since the live's start.
        now: Mutex<u64>,
        asked: Mutex<Vec<(u64, String)>>,
        /// Who has the port.
        mapped: Mutex<Option<SocketAddrV4>>,
        /// Who has it once a mapping is answered 718.
        taken: Option<SocketAddrV4>,
        /// Does not tell who has the port.
        silent: bool,
        /// The answers to the first mappings, the first one first; then all are made.
        port: Mutex<Vec<Result<(), UpnpError>>>,
        /// The same for the pinholes' requests and renewals.
        pinhole: Mutex<Vec<Result<(), UpnpError>>>,
        /// Its firewall is off, and it says so.
        firewall_off: bool,
        /// Restarts before the first renewal: its pinholes are lost.
        restarts: Mutex<bool>,
        /// Answers a pinhole asked for again with the one there is, extended.
        extends: bool,
        /// The pinholes open, and the last one's id.
        pinholes: Mutex<(Vec<u16>, u16)>,
        /// The answers to the first removals, as `port`'s; a refused one changes nothing.
        removal: Mutex<Vec<Result<(), UpnpError>>>,
        /// The seconds in which it answers nothing.
        gone: Range<u64>,
        /// Its control URLs' host; empty: the gateway's.
        host: &'static str,
        /// How long a removal takes.
        slow: Duration,
        /// Its internet address after the first answer; None: the same.
        moved: Option<Ipv4Addr>,
        /// The address was asked before.
        told: Mutex<bool>,
    }

    fn next(answers: &Mutex<Vec<Result<(), UpnpError>>>) -> Result<(), UpnpError> {
        let mut answers = answers.lock().unwrap();
        if answers.is_empty() { Ok(()) } else { answers.remove(0) }
    }

    impl Fake {
        fn mapped_to(client: Option<Ipv4Addr>) -> Self {
            Self {
                mapped: Mutex::new(client.map(|client| SocketAddrV4::new(client, 8787))),
                ..Self::default()
            }
        }
        fn note(&self, what: impl Into<String>) {
            self.asked
                .lock()
                .unwrap()
                .push((*self.now.lock().unwrap(), what.into()));
        }
        fn answers(&self) -> Result<(), UpnpError> {
            let gone = self.gone.contains(&*self.now.lock().unwrap());
            if gone { Err(UpnpError::NoAnswer) } else { Ok(()) }
        }
        fn asked(&self) -> Vec<String> {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .map(|(_, what)| what.clone())
                .collect()
        }
        /// When `what` was asked.
        fn times(&self, what: &str) -> Vec<u64> {
            let asked = self.asked.lock().unwrap();
            asked
                .iter()
                .filter(|(_, asked)| asked == what)
                .map(|(at, _)| *at)
                .collect()
        }
        /// Nothing of this PC's is left open.
        fn is_closed(&self) -> bool {
            let ours = [PC4, NEW4].map(|pc| Some(SocketAddrV4::new(pc, 8787)));
            !ours.contains(&*self.mapped.lock().unwrap()) && self.pinholes.lock().unwrap().0.is_empty()
        }
    }

    impl Gateway for &Fake {
        fn external_ipv4(&self) -> Result<Ipv4Addr, UpnpError> {
            self.answers()?;
            let told = std::mem::replace(&mut *self.told.lock().unwrap(), true);
            Ok(self.moved.filter(|_| told).unwrap_or(ADDRESS))
        }
        fn mapping(&self, port: u16) -> Result<Option<SocketAddrV4>, UpnpError> {
            self.note(format!("mapping {port}"));
            self.answers()?;
            if self.silent {
                return Err(UpnpError::NoAnswer);
            }
            Ok(*self.mapped.lock().unwrap())
        }
        fn add_mapping(&self, port: u16, client: Ipv4Addr) -> Result<Opening, UpnpError> {
            self.note(format!("map {port}"));
            self.answers()?;
            let answer = next(&self.port);
            let mut mapped = self.mapped.lock().unwrap();
            // A mapping to this PC's other address refuses this one, as in miniupnpd's `upnp_redirect`.
            let other = mapped.map(|other| *other.ip()).filter(|other| *other != client);
            if answer.is_ok() && other.is_some_and(|other| [PC4, NEW4].contains(&other)) {
                return Err(UpnpError::Conflict);
            }
            match answer {
                Ok(()) => *mapped = Some(SocketAddrV4::new(client, port)),
                Err(UpnpError::Conflict) => *mapped = self.taken,
                Err(_) => {}
            }
            answer.map(|()| Opening::Port { port, client })
        }
        fn add_pinhole(&self, client: Ipv6Addr, port: u16) -> Result<Opening, UpnpError> {
            self.note(format!("pinhole {port}"));
            self.answers()?;
            next(&self.pinhole)?;
            let (open, last) = &mut *self.pinholes.lock().unwrap();
            if self.extends && open.contains(last) {
                return Ok(Opening::Pinhole { id: *last, client });
            }
            *last += 1;
            open.push(*last);
            Ok(Opening::Pinhole { id: *last, client })
        }
        fn firewall_enabled(&self) -> Result<bool, UpnpError> {
            self.answers()?;
            Ok(!self.firewall_off)
        }
        fn renew(&self, opening: &Opening) -> Result<(), UpnpError> {
            let Opening::Pinhole { id, .. } = opening else {
                panic!("a port is renewed by mapping it again");
            };
            self.note(format!("renew {id}"));
            self.answers()?;
            let open = &mut self.pinholes.lock().unwrap().0;
            if std::mem::take(&mut *self.restarts.lock().unwrap()) {
                open.clear();
            }
            if !open.contains(id) {
                return Err(UpnpError::Refused(upnp::NO_SUCH_PINHOLE));
            }
            let answer = next(&self.pinhole);
            // By the standard, the id is another's.
            if answer == Err(UpnpError::Refused(upnp::NOT_AUTHORIZED)) {
                open.retain(|open| open != id);
            }
            answer
        }
        fn remove(&self, opening: &Opening) -> Result<(), UpnpError> {
            thread::sleep(self.slow);
            match opening {
                Opening::Port { port, .. } => {
                    self.note(format!("unmap {port}"));
                    self.answers()?;
                    next(&self.removal)?;
                    *self.mapped.lock().unwrap() = None;
                }
                Opening::Pinhole { id, .. } => {
                    self.note(format!("close {id}"));
                    self.answers()?;
                    next(&self.removal)?;
                    self.pinholes.lock().unwrap().0.retain(|open| open != id);
                }
            }
            Ok(())
        }
        fn service(&self, opening: &Opening) -> (String, String) {
            let kind = match opening {
                Opening::Port { .. } => "ip",
                Opening::Pinhole { .. } => "firewall",
            };
            let host = if self.host.is_empty() { "192.168.0.1" } else { self.host };
            (kind.into(), format!("http://{host}/{kind}"))
        }
    }

    /// A live of `seconds` in simulated time, whose router answers from the search number `search`
    /// on; gives its events, each with its second.
    fn live_from(search: usize, fake: &Fake, seconds: u64) -> Vec<(u64, Event)> {
        let events = Mutex::new(Vec::new());
        let searches = Mutex::new(0);
        let find = |_, _| {
            fake.note("search");
            *searches.lock().unwrap() += 1;
            (*searches.lock().unwrap() >= search).then_some(fake)
        };
        let send = |event| events.lock().unwrap().push((*fake.now.lock().unwrap(), event));
        let start = Instant::now();
        let mut keeping = Keeping::new(find, 8787, PC, send, start);
        let mut now = start;
        while now <= start + Duration::from_secs(seconds) {
            *fake.now.lock().unwrap() = (now - start).as_secs();
            now = keeping.step(now);
        }
        keeping.close();
        assert!(fake.is_closed());
        let events = events.into_inner().unwrap();
        assert_eq!(after(events.iter().map(|(_, event)| event)), []);
        events
    }

    fn live(fake: &Fake, seconds: u64) -> Vec<(u64, Event)> {
        live_from(1, fake, seconds)
    }

    /// Each state told: its second, the mapping (None: no router) and whether IPv6 is let in.
    fn states(events: &[(u64, Event)]) -> Vec<(u64, Option<Mapping>, bool)> {
        let state = |(at, event): &(u64, Event)| match event {
            Event::Found(state) => Some((*at, state.router.map(|r| r.mapping), state.pinhole == Some(PC6))),
            _ => None,
        };
        events.iter().filter_map(state).collect()
    }

    /// Each state told: its second and whether IPv6 is told as not confirmed.
    fn unconfirmed(events: &[(u64, Event)]) -> Vec<(u64, bool)> {
        let state = |(at, event): &(u64, Event)| match event {
            Event::Found(state) => Some((*at, state.ipv6_unconfirmed)),
            _ => None,
        };
        events.iter().filter_map(state).collect()
    }

    fn after<'a>(events: impl IntoIterator<Item = &'a Event>) -> Vec<Saved> {
        let mut list = Vec::new();
        for event in events {
            record(&mut list, event);
        }
        list
    }

    #[test]
    fn a_live_opens_both_and_closes_them_at_its_end() {
        let fake = Fake::default();
        let events = live(&fake, 0);
        let mut asked = fake.asked();
        assert_eq!(asked[..3], ["search", "map 8787", "pinhole 8787"]);
        asked[3..].sort();
        assert_eq!(asked[3..], ["close 1", "unmap 8787"]);
        // Recorded for the cleanup before it is told.
        assert_eq!(events[0].1, Event::Opened(saved(&&fake, &PORT)));
        assert!(matches!(events[1].1, Event::Found(State { router: Some(r), .. }) if r.external == Some(ADDRESS)));
        assert!(matches!(events[2].1, Event::Opened(_)));
        assert_eq!(
            states(&events),
            [(0, Some(Mapping::Made), false), (0, Some(Mapping::Made), true)]
        );
    }

    #[test]
    fn slow_removals_run_side_by_side() {
        let fake = Fake {
            slow: Duration::from_millis(400),
            ..Fake::default()
        };
        let start = Instant::now();
        live(&fake, 0);
        assert!(start.elapsed() < Duration::from_millis(750), "{:?}", start.elapsed());
    }

    #[test]
    fn a_router_that_answers_at_the_third_search_is_used() {
        let fake = Fake::default();
        let events = live_from(3, &fake, 600);
        assert_eq!(fake.times("search"), [0, 60, 120]);
        assert_eq!(
            states(&events),
            [
                (0, None, false),
                (120, Some(Mapping::Made), false),
                (120, Some(Mapping::Made), true)
            ]
        );
    }

    #[test]
    fn a_refused_opening_is_asked_again_every_minute() {
        for error in [UpnpError::Refused(606), UpnpError::NoAnswer] {
            let twice = || Mutex::new(vec![Err(error.clone()), Err(error.clone())]);
            let port = Fake {
                port: twice(),
                ..Fake::default()
            };
            let events = live(&port, 120 + RENEWED);
            assert_eq!(port.times("map 8787"), [0, 60, 120, 120 + RENEWED]);
            // IPv6 does not wait for it.
            assert_eq!(
                states(&events),
                [
                    (0, Some(Mapping::Refused), false),
                    (0, Some(Mapping::Refused), true),
                    (120, Some(Mapping::Made), true)
                ]
            );
            let pinhole = Fake {
                pinhole: twice(),
                ..Fake::default()
            };
            let events = live(&pinhole, 600);
            assert_eq!(pinhole.times("pinhole 8787"), [0, 60, 120]);
            assert_eq!(
                states(&events),
                [
                    (0, Some(Mapping::Made), false),
                    (0, Some(Mapping::Made), false),
                    (120, Some(Mapping::Made), true)
                ]
            );
            // Told only once it was asked for.
            assert_eq!(unconfirmed(&events), [(0, false), (0, true), (120, false)]);
        }
    }

    #[test]
    fn a_router_without_an_ipv6_firewall_is_asked_once() {
        let fake = Fake {
            pinhole: Mutex::new(vec![Err(UpnpError::Unsupported)]),
            ..Fake::default()
        };
        let events = live(&fake, 600);
        assert_eq!(fake.times("pinhole 8787"), [0]);
        assert_eq!(unconfirmed(&events), [(0, false), (0, true)]);
    }

    #[test]
    fn ipv6_is_not_unconfirmed_with_the_router_s_firewall_off() {
        // miniupnpd's 702, FirewallDisabled (`upnpsoap.c`, `CheckStatus`).
        let fake = Fake {
            pinhole: Mutex::new(vec![Err(UpnpError::Refused(702)); 3]),
            firewall_off: true,
            ..Fake::default()
        };
        let events = live(&fake, 600);
        // Asked again all the same: the firewall may be turned on.
        assert_eq!(fake.times("pinhole 8787"), [0, 60, 120, 180]);
        assert_eq!(unconfirmed(&events), [(0, false), (180, false)]);
    }

    #[test]
    fn ipv6_is_unconfirmed_while_no_router_answers() {
        let events = live_from(3, &Fake::default(), 600);
        assert_eq!(unconfirmed(&events), [(0, true), (120, true), (120, false)]);
    }

    #[test]
    fn a_718_is_a_conflict_only_when_another_has_the_port() {
        for (taken, silent, mapping) in [
            (Some(SocketAddrV4::new(PC4, 8787)), false, Mapping::Made),
            (Some(SocketAddrV4::new(OTHER, 8787)), false, Mapping::Conflict),
            // Another program of this PC.
            (Some(SocketAddrV4::new(PC4, 9000)), false, Mapping::Conflict),
            (None, false, Mapping::Refused),
            (None, true, Mapping::Refused),
        ] {
            let conflicts = |before: usize| {
                let answers = [vec![Ok(()); before], vec![Err(UpnpError::Conflict); 2]];
                Fake {
                    port: Mutex::new(answers.concat()),
                    taken,
                    silent,
                    ..Fake::default()
                }
            };
            // At the start, asked again every minute until it is made.
            let fake = conflicts(0);
            let events = live(&fake, 300);
            assert_eq!(fake.times("map 8787"), [0, 60, 120]);
            assert_eq!(fake.times("mapping 8787"), [0, 60]);
            let mut told = vec![(0, Some(mapping), false), (0, Some(mapping), true)];
            if mapping != Mapping::Made {
                told.push((120, Some(Mapping::Made), true));
            }
            assert_eq!(states(&events), told);

            // At a renewal, with the end before the next try.
            let fake = conflicts(1);
            let events = live(&fake, RENEWED);
            let mut told = vec![(0, Some(Mapping::Made), false), (0, Some(Mapping::Made), true)];
            if mapping != Mapping::Made {
                told.push((RENEWED, Some(mapping), true));
            }
            assert_eq!(states(&events), told);
            // Another's port is left alone.
            assert_eq!(fake.times("unmap 8787").is_empty(), mapping == Mapping::Conflict);
        }
    }

    #[test]
    fn openings_are_renewed_and_a_lost_pinhole_made_again() {
        let fake = Fake {
            restarts: Mutex::new(true),
            ..Fake::default()
        };
        let events = live(&fake, RENEWED * 2);
        assert_eq!(fake.times("map 8787"), [0, RENEWED, RENEWED * 2]);
        assert_eq!(fake.times("renew 1"), [RENEWED]);
        assert_eq!(fake.times("pinhole 8787"), [0, RENEWED]);
        assert_eq!(fake.times("renew 2"), [RENEWED * 2]);
        let opened = events.iter().filter_map(|(_, event)| match event {
            Event::Opened(opened) => Some(opened.id.as_str()),
            _ => None,
        });
        assert_eq!(opened.collect::<Vec<_>>(), ["8787", "1", "2"]);
        // Nothing changed for the viewers.
        assert_eq!(states(&events).len(), 2);
    }

    #[test]
    fn a_renewal_that_fails_is_told_only_when_the_router_answers() {
        // 501, ActionFailed: refused when renewed and when asked for again. Invented, as the standard has it.
        for (error, told) in [(UpnpError::Refused(501), true), (UpnpError::NoAnswer, false)] {
            let answers = |refused| Mutex::new([vec![Ok(())], vec![Err(error.clone()); refused]].concat());
            let fake = Fake {
                port: answers(1),
                pinhole: answers(if told { 2 } else { 1 }),
                ..Fake::default()
            };
            let events = live(&fake, RENEWED + 60);
            assert_eq!(fake.times("map 8787"), [0, RENEWED, RENEWED + 60]);
            assert_eq!(fake.times("renew 1"), [RENEWED, RENEWED + 60]);
            let expected = [
                (RENEWED, Some(Mapping::Refused), true),
                (RENEWED, Some(Mapping::Refused), false),
                (RENEWED + 60, Some(Mapping::Made), false),
                (RENEWED + 60, Some(Mapping::Made), true),
            ];
            assert_eq!(states(&events)[2..], expected[..if told { 4 } else { 0 }]);
            // Made once: the router never lost them.
            let opened = events.iter().filter(|(_, event)| matches!(event, Event::Opened(_)));
            assert_eq!(opened.count(), 2);
            assert_eq!(fake.times("close 1"), [RENEWED + 60]);
        }
    }

    #[test]
    fn a_pinhole_not_renewed_is_asked_for_again_at_once() {
        // The codes are the standard's (WANIPv6FirewallControl:1 and UPnP's common ones), the last a router without
        // the action whose server says 404; when a router gives which is invented.
        let network = UpnpError::Network("HTTP 404".into());
        let refusals = [501, 602, 606].map(UpnpError::Refused);
        for error in refusals.into_iter().chain([network]) {
            for extends in [false, true] {
                let fake = Fake {
                    pinhole: Mutex::new(vec![Ok(()), Err(error.clone())]),
                    extends,
                    ..Fake::default()
                };
                let events = live(&fake, RENEWED * 2);
                assert_eq!(fake.times("renew 1")[0], RENEWED);
                assert_eq!(fake.times("pinhole 8787"), [0, RENEWED]);
                // Nothing changed for the viewers.
                assert_eq!(states(&events).len(), 2);
                let not_ours = error == UpnpError::Refused(upnp::NOT_AUTHORIZED);
                let (first, second) = match (not_ours, extends) {
                    // The first was forgotten, never closed.
                    (true, _) => (vec![], vec![RENEWED * 2]),
                    // Closed before the port's next renewal.
                    (false, false) => (vec![RENEWED * 2], vec![RENEWED * 2]),
                    // Extended: one opening, closed only at the end.
                    (false, true) => (vec![RENEWED * 2], vec![]),
                };
                assert_eq!(
                    (fake.times("close 1"), fake.times("close 2")),
                    (first, second),
                    "{error:?}"
                );
            }
        }
    }

    #[test]
    fn an_opening_left_that_the_router_gives_again_is_kept() {
        // Invented: 501 to the renewals of 1 and then of 2, and to the first tries to close 1; the router
        // then gives 1 again, to the same address or to the PC's new one.
        for address in [PC6, NEW6] {
            an_opening_left_is_given_again(address);
        }
    }

    fn an_opening_left_is_given_again(address: Ipv6Addr) {
        let refused = Err(UpnpError::Refused(501));
        let fake = Fake {
            pinhole: Mutex::new(vec![Ok(()), refused.clone(), Ok(()), refused.clone()]),
            removal: Mutex::new(vec![refused]),
            ..Fake::default()
        };
        let events = Mutex::new(Vec::new());
        let send = |event| events.lock().unwrap().push(event);
        let start = Instant::now();
        let mut keeping = Keeping::new(|_, _| Some(&fake), 8787, PC, send, start);
        let renewal = Duration::from_secs(RENEWED);
        while keeping.step(start) <= start {}
        while keeping.step(start + renewal) <= start + renewal {}
        assert_eq!(keeping.left.len(), 1);
        *fake.pinholes.lock().unwrap() = (vec![2], 0);
        keeping.pc.ipv6 = Some(address);
        while keeping.step(start + renewal * 2) <= start + renewal * 2 {}
        // 1 is held; 2 is the one left.
        assert_eq!(keeping.left[0].opening, Opening::Pinhole { id: 2, client: PC6 });
        assert_eq!(keeping.left.len(), 1);
        keeping.close();
        assert_eq!(
            (
                fake.asked().iter().filter(|asked| *asked == "close 1").count(),
                fake.is_closed()
            ),
            (2, true)
        );
        assert_eq!(after(events.lock().unwrap().iter()), []);
    }

    /// A live of `seconds` that finds `first`, and `then` at every later search; gives its events and the
    /// settings' list at its end.
    fn restarting(first: &Fake, then: Option<&Fake>, seconds: u64) -> (Vec<(u64, Event)>, Vec<Saved>) {
        let events = Mutex::new(Vec::new());
        let find = |_, _| {
            let before = first.times("search").len();
            first.note("search");
            if before == 0 { Some(first) } else { then }
        };
        let send = |event| events.lock().unwrap().push((*first.now.lock().unwrap(), event));
        let start = Instant::now();
        let mut keeping = Keeping::new(find, 8787, PC, send, start);
        let mut now = start;
        while now <= start + Duration::from_secs(seconds) {
            for fake in [Some(first), then].into_iter().flatten() {
                *fake.now.lock().unwrap() = (now - start).as_secs();
            }
            now = keeping.step(now);
        }
        keeping.close();
        let events = events.into_inner().unwrap();
        let list = after(events.iter().map(|(_, event)| event));
        (events, list)
    }

    /// The routers' answers in these are invented: none that changes its address was at hand.
    #[test]
    fn a_router_that_restarts_at_another_address_is_found_in_the_live() {
        let first = Fake {
            gone: RENEWED - 1..u64::MAX,
            ..Fake::default()
        };
        let then = Fake {
            host: "192.168.0.1:49153",
            ..Fake::default()
        };
        let (events, list) = restarting(&first, Some(&then), RENEWED + 600);
        assert_eq!(first.times("search"), [0, RENEWED]);
        assert_eq!(
            (then.times("map 8787"), then.times("pinhole 8787")),
            (vec![RENEWED], vec![RENEWED])
        );
        assert_eq!(opened(&events).len(), 4);
        // Nothing changed for the viewers.
        assert_eq!(states(&events).len(), 2);
        assert!(then.is_closed());
        // What the first address did not close waits for the next start.
        let pinhole = Opening::Pinhole { id: 1, client: PC6 };
        assert_eq!(list, [saved(&&first, &PORT), saved(&&first, &pinhole)]);
    }

    #[test]
    fn a_router_that_only_was_away_goes_on_as_it_was() {
        // Found again at the same address, not found, or another router found meanwhile.
        let gone = || Fake {
            gone: RENEWED - 1..RENEWED + 150,
            ..Fake::default()
        };
        let other = Fake {
            host: "192.168.0.2",
            ..Fake::default()
        };
        let same = Fake::default();
        for then in [Some(&same), None, Some(&other)] {
            let first = gone();
            let (events, list) = restarting(&first, then, RENEWED + 600);
            assert_eq!(first.times("search"), [0, RENEWED, RENEWED + 60, RENEWED + 120]);
            assert_eq!((opened(&events).len(), states(&events).len()), (2, 2));
            assert!(first.is_closed() && list.is_empty());
        }
        assert_eq!((same.asked(), other.asked()), (vec![], vec![]));
    }

    #[test]
    fn one_answer_lost_searches_nothing() {
        let fake = Fake {
            port: Mutex::new(vec![Ok(()), Err(UpnpError::NoAnswer)]),
            ..Fake::default()
        };
        live(&fake, RENEWED + 600);
        assert_eq!(fake.times("map 8787"), [0, RENEWED, RENEWED + 60]);
        assert_eq!(fake.times("search"), [0]);
    }

    #[test]
    fn a_new_internet_address_is_told_once() {
        let moved = Ipv4Addr::new(198, 51, 100, 9);
        let fake = Fake {
            moved: Some(moved),
            ..Fake::default()
        };
        let events = live(&fake, 600);
        let told = events.iter().filter_map(|(at, event)| match event {
            Event::Found(state) => Some((*at, state.router?.external?)),
            _ => None,
        });
        assert_eq!(told.collect::<Vec<_>>(), [(0, ADDRESS), (0, ADDRESS), (60, moved)]);
    }

    /// A live of 600 s whose PC says each of `moves` at its second. `routers`: each gateway's, the
    /// first one the first's. Gives its events and the settings' list at its end.
    fn moving(
        routers: &[(Ipv4Addr, &Fake)],
        pc: Addresses,
        moves: &[(u64, Addresses)],
    ) -> (Vec<(u64, Event)>, Vec<Saved>) {
        let events = Mutex::new(Vec::new());
        let clock = Mutex::new(0);
        let find = |_, gateway: Option<Ipv4Addr>| {
            let (_, fake) = routers.iter().find(|(at, _)| Some(*at) == gateway)?;
            fake.note("search");
            Some(*fake)
        };
        let send = |event| events.lock().unwrap().push((*clock.lock().unwrap(), event));
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut keeping = Keeping::new(find, 8787, pc, send, start);
        let mut now = start;
        let mut moves = moves.iter().peekable();
        while now <= at(600) {
            let told = moves.next_if(|(second, _)| at(*second) <= now);
            let time = told.map_or(now, |(second, _)| at(*second));
            *clock.lock().unwrap() = (time - start).as_secs();
            for (_, fake) in routers {
                *fake.now.lock().unwrap() = (time - start).as_secs();
            }
            if let Some((_, addresses)) = told {
                keeping.follow(*addresses, time);
                now = time;
            } else {
                now = keeping.step(now);
                // The inbox wakes it before its next step.
                if let Some((second, _)) = moves.peek() {
                    now = now.min(at(*second));
                }
            }
        }
        *clock.lock().unwrap() = 600;
        for (_, fake) in routers {
            *fake.now.lock().unwrap() = 600;
        }
        keeping.close();
        let events = events.into_inner().unwrap();
        let list = after(events.iter().map(|(_, event)| event));
        (events, list)
    }

    /// Where each opening made leads, with its second.
    fn opened(events: &[(u64, Event)]) -> Vec<(u64, String)> {
        let client = |(at, event): &(u64, Event)| match event {
            Event::Opened(saved) => Some((*at, saved.client.clone())),
            _ => None,
        };
        events.iter().filter_map(client).collect()
    }

    #[test]
    fn only_the_opening_whose_address_changed_is_made_again() {
        let new4 = Addresses { ipv4: Some(NEW4), ..PC };
        let new6 = Addresses { ipv6: Some(NEW6), ..PC };
        let first = [(0, PC4.to_string()), (0, PC6.to_string())];

        let fake = Fake::default();
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new4)]);
        assert_eq!(opened(&events), [&first[..], &[(30, NEW4.to_string())]].concat());
        // Closed before the new one is asked for, by a search of its own; IPv6 is left alone.
        assert_eq!(fake.times("search"), [0, 30]);
        assert_eq!(fake.times("map 8787"), [0, 30]);
        assert_eq!(fake.times("unmap 8787"), [30, 600]);
        assert_eq!(
            (fake.times("pinhole 8787"), fake.times("close 1")),
            (vec![0], vec![600])
        );
        // Told again, though equal: Access forgot what the old network's router said.
        let told = states(&events);
        assert_eq!(told.len(), 3);
        assert_eq!((told[1].1, told[1].2), (told[2].1, told[2].2));
        assert!(fake.is_closed() && list.is_empty());

        let fake = Fake::default();
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new6)]);
        assert_eq!(opened(&events), [&first[..], &[(30, NEW6.to_string())]].concat());
        assert_eq!((fake.times("search"), fake.times("map 8787")), (vec![0], vec![0]));
        assert_eq!((fake.times("close 1"), fake.times("close 2")), (vec![30], vec![600]));
        let last = events.iter().rev().find_map(|(_, event)| match event {
            Event::Found(state) => state.pinhole,
            _ => None,
        });
        assert_eq!(last, Some(NEW6));
        assert!(fake.is_closed() && list.is_empty());
    }

    #[test]
    fn a_new_gateway_is_asked_for_both_and_the_old_one_closes_its_own() {
        let gateway = Ipv4Addr::new(192, 168, 0, 254);
        let new = Addresses {
            gateway: Some(gateway),
            ..PC
        };
        let (old_router, new_router) = (
            Fake::default(),
            Fake {
                host: "192.168.0.254",
                ..Fake::default()
            },
        );
        let (events, list) = moving(&[(GATEWAY, &old_router), (gateway, &new_router)], PC, &[(30, new)]);
        assert_eq!(opened(&events).len(), 4);
        assert_eq!(
            (old_router.times("unmap 8787"), old_router.times("close 1")),
            (vec![30], vec![30])
        );
        assert_eq!(
            (new_router.times("map 8787"), new_router.times("pinhole 8787")),
            (vec![30], vec![30])
        );
        assert!(old_router.is_closed() && new_router.is_closed() && list.is_empty());

        // It does not answer UPnP: told, with nothing left open.
        let fake = Fake::default();
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new)]);
        assert_eq!(states(&events).last(), Some(&(30, None, false)));
        assert!(fake.is_closed() && list.is_empty());
    }

    #[test]
    fn an_address_gone_and_back_changes_nothing() {
        let gone = Addresses {
            ipv4: None,
            ipv6: None,
            gateway: None,
        };
        let no_gateway = Addresses { gateway: None, ..PC };
        let fake = Fake::default();
        let moves = [(30, PC), (60, gone), (90, no_gateway), (120, PC)];
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &moves);
        assert_eq!((opened(&events).len(), states(&events).len()), (2, 2));
        assert_eq!((fake.times("search"), fake.times("unmap 8787")), (vec![0], vec![600]));
        assert!(fake.is_closed() && list.is_empty());

        // None at Go live: told at once, so that Access does not wait, then made when there is one.
        let fake = Fake::default();
        let (events, list) = moving(&[(GATEWAY, &fake)], gone, &[(30, PC)]);
        assert_eq!(states(&events)[0], (0, None, false));
        assert_eq!(opened(&events), [(30, PC4.to_string()), (30, PC6.to_string())]);
        assert!(fake.is_closed() && list.is_empty());
    }

    #[test]
    fn an_old_mapping_not_closed_is_tried_again_until_the_port_is_free() {
        let new = Addresses { ipv4: Some(NEW4), ..PC };
        // One answer lost: closed right after the search, before the new one is asked for.
        let fake = Fake {
            removal: Mutex::new(vec![Err(UpnpError::NoAnswer)]),
            ..Fake::default()
        };
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new)]);
        assert_eq!(opened(&events)[2], (30, NEW4.to_string()));
        assert_eq!(fake.times("unmap 8787"), [30, 30, 600]);
        assert!(fake.is_closed() && list.is_empty());

        // miniupnpd in its secure mode refuses the new address (606, `DeletePortMapping` in
        // upnpsoap.c): the port is another's until the lease ends, here after two more tries.
        let fake = Fake {
            removal: Mutex::new(vec![Err(UpnpError::Refused(606)); 3]),
            ..Fake::default()
        };
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new)]);
        assert_eq!(
            states(&events)[2..],
            [(30, Some(Mapping::Conflict), true), (150, Some(Mapping::Made), true)]
        );
        assert!(fake.is_closed() && list.is_empty());

        // Without IGD v2 it says 714 instead, though the mapping is there.
        let fake = Fake {
            removal: Mutex::new(vec![Err(UpnpError::Refused(upnp::NO_SUCH_ENTRY)); 3]),
            ..Fake::default()
        };
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new)]);
        assert_eq!(
            states(&events)[2..],
            [(30, Some(Mapping::Conflict), true), (150, Some(Mapping::Made), true)]
        );
        assert!(fake.is_closed() && list.is_empty());

        // Never closed: still recorded for the next start, as the one it was made for.
        let fake = Fake {
            removal: Mutex::new(vec![Err(UpnpError::Refused(606)); 99]),
            ..Fake::default()
        };
        let (_, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new)]);
        let port = list.iter().find(|saved| saved.kind == OpeningKind::Port);
        assert_eq!(port, Some(&saved(&&fake, &PORT)));
    }

    #[test]
    fn a_change_back_keeps_the_mapping_that_was_not_closed() {
        let new = Addresses { ipv4: Some(NEW4), ..PC };
        let fake = Fake {
            removal: Mutex::new(vec![Err(UpnpError::Refused(606)); 3]),
            ..Fake::default()
        };
        let (events, list) = moving(&[(GATEWAY, &fake)], PC, &[(30, new), (60, PC)]);
        // Two removals refused at 30, one at 60; then the mapping is this PC's again.
        assert_eq!(states(&events).last(), Some(&(60, Some(Mapping::Made), true)));
        assert!(fake.is_closed() && list.is_empty());
    }

    #[test]
    fn before_a_live_only_another_pcs_mapping_is_a_conflict() {
        for (mapped, mapping) in [
            (None, Mapping::Possible),
            (Some(PC4), Mapping::Possible),
            (Some(OTHER), Mapping::Conflict),
        ] {
            let fake = Fake::mapped_to(mapped);
            let external = Some(ADDRESS);
            assert_eq!(look(&&fake, 8787, PC4), RouterFound { external, mapping });
            assert_eq!(fake.asked(), ["mapping 8787"]);
        }
    }

    #[test]
    fn a_stop_while_it_waits_closes_everything() {
        let fake = Fake::default();
        let (stop, stopped) = channel();
        let (send, told) = channel();
        thread::scope(|scope| {
            let find = |_, _| Some(&fake);
            let send = move |event| drop(send.send(event));
            let keeping = Keeping::new(find, 8787, PC, send, Instant::now());
            scope.spawn(move || keep(keeping, &stopped));
            // Both told: the next step is a minute away.
            let both = |event: Event| matches!(event, Event::Found(state) if state.pinhole.is_some());
            while !both(told.recv_timeout(Duration::from_secs(30)).unwrap()) {}
            drop(stop);
        });
        assert!(fake.is_closed());
        assert_eq!(told.iter().filter(|event| matches!(event, Event::Closed(_))).count(), 2);
    }

    #[test]
    fn a_stop_before_the_search_asks_nothing() {
        let fake = Fake::default();
        let (stop, stopped) = channel();
        drop(stop);
        let find = |_, _| Some(&fake);
        let keeping = Keeping::new(find, 8787, PC, |e| panic!("{e:?}"), Instant::now());
        keep(keeping, &stopped);
        assert_eq!(fake.asked(), [""; 0]);
    }

    #[test]
    fn the_cleanup_removes_a_port_only_while_it_is_this_pcs() {
        for (mapped, asked) in [
            (Some(PC4), &["mapping 8787", "unmap 8787"][..]),
            (Some(OTHER), &["mapping 8787"]),
            (None, &["mapping 8787"]),
        ] {
            let fake = Fake::mapped_to(mapped);
            let left = saved(&&fake, &PORT);
            let events = Mutex::new(Vec::new());
            let kept = clean_up(vec![left.clone()], |_| Some(&fake), &|e| {
                events.lock().unwrap().push(e);
            });
            assert!(kept.is_empty());
            assert_eq!(fake.asked(), asked);
            assert_eq!(events.into_inner().unwrap(), [Event::Closed(left)]);
        }
    }

    #[test]
    fn the_cleanup_keeps_what_the_router_did_not_close() {
        let mut fake = Fake::mapped_to(Some(PC4));
        fake.silent = true;
        let left = saved(&&fake, &PORT);
        let kept = clean_up(vec![left.clone()], |_| Some(&fake), &|e| panic!("{e:?}"));
        assert_eq!(kept, [left]);
        // It answers at the next try.
        fake.silent = false;
        assert!(clean_up(kept, |_| Some(&fake), &|_| {}).is_empty());
        assert!(fake.is_closed());
    }

    #[test]
    fn the_cleanup_forgets_a_pinhole_that_is_not_ours() {
        for code in [upnp::NOT_AUTHORIZED, upnp::NO_SUCH_PINHOLE] {
            for (opening, forgotten) in [(Opening::Pinhole { id: 7, client: PC6 }, true), (PORT, false)] {
                let fake = Fake {
                    removal: Mutex::new(vec![Err(UpnpError::Refused(code))]),
                    ..Fake::mapped_to(Some(PC4))
                };
                let kept = clean_up(vec![saved(&&fake, &opening)], |_| Some(&fake), &|_| {});
                // A port's refusal says only who may ask: it is tried again.
                assert_eq!(kept.is_empty(), forgotten, "{code} {opening:?}");
            }
        }
    }

    #[test]
    fn the_cleanup_forgets_what_it_cannot_read() {
        let fake = Fake::default();
        let pinhole = saved(&&fake, &Opening::Pinhole { id: 7, client: PC6 });
        let broken = Saved {
            id: "x".into(),
            ..pinhole.clone()
        };
        let closed = Mutex::new(0);
        clean_up(vec![broken, pinhole], |_| Some(&fake), &|_| {
            *closed.lock().unwrap() += 1;
        });
        assert_eq!(fake.asked(), ["close 7"]);
        assert_eq!(closed.into_inner().unwrap(), 2);
    }

    #[test]
    fn the_record_keeps_a_port_once() {
        let fake = Fake::default();
        let port = saved(&&fake, &PORT);
        let opened = Event::Opened(port.clone());
        assert_eq!(after(&[opened.clone(), opened, Event::Ended]), [port]);
    }
}
