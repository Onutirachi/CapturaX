//! The router openings of a live (direct link T055, FR-016, research R14), on a thread of their own
//! so that a slow router never delays the live (FR-019): the port mapped and the IPv6 firewall
//! opened at Go live, both renewed while it runs and closed at its end; and, at the app's start,
//! the openings that a crash left. Each opening made or closed is an [`Event`]: the app keeps the
//! settings' list with them.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddrV4};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ::live::links::{Mapping, RouterFound};
use ::live::upnp::{self, Opening, Router, UpnpError};
use settings::{Opening as Saved, OpeningKind};

/// How long the search for a router may take.
const SEARCH: Duration = Duration::from_secs(2);
/// How often a live asks the router.
#[derive(Debug, Clone, Copy)]
struct Every {
    /// Its internet address, which may change (FR-013).
    read: Duration,
    /// The openings' renewal; the router drops them an hour after the last time.
    renew: Duration,
}
const EVERY: Every = Every {
    read: Duration::from_secs(60),
    renew: Duration::from_secs(20 * 60),
};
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
}

/// Where the openings lead.
#[derive(Debug, Clone, Copy)]
pub struct Pc {
    pub port: u16,
    pub ipv4: Ipv4Addr,
    pub ipv6: Option<Ipv6Addr>,
}

/// The openings of one live, kept by a thread until stopped.
pub struct Keeper {
    /// Dropped to stop.
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

impl Keeper {
    /// Finds the router and makes the openings to `pc` once `after`, the thread that last talked to
    /// the router, is done: it may be closing the same port. None when no thread starts.
    pub fn start(pc: Pc, after: Option<JoinHandle<()>>, send: impl Fn(Event) + Send + 'static) -> Option<Self> {
        let (stop, stopped) = channel();
        let thread = spawn(move || {
            // Told even by a panic: the live's end waits for it.
            let _ended = OnDrop(|| send(Event::Ended));
            join(after);
            if is_stopped(&stopped) {
                return;
            }
            match upnp::discover(pc.ipv4, platform::net::default_gateway(), SEARCH) {
                Ok(router) => keep(&router, pc, &stopped, EVERY, &send),
                Err(_) => {
                    send(Event::Found(State {
                        router: None,
                        pinhole: None,
                    }));
                    // Only the stop is left to wait for.
                    let _ = stopped.recv();
                }
            }
        })?;
        Some(Self { stop, thread })
    }

    /// Closes the openings; [`Event::Ended`] follows. The thread is for the next one's `after`.
    pub fn stop(self) -> JoinHandle<()> {
        self.thread
    }

    /// Closes the openings at a quit, waiting for it a short time. What is left stays recorded.
    pub fn quit(self) {
        let Self { stop, thread } = self;
        drop(stop);
        let until = Instant::now() + QUIT_WAIT;
        while !thread.is_finished() && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Closes the openings an earlier run left (`left`, the settings' list), on a thread. `pc` is this
/// PC's IPv4 address now.
pub fn clean(left: Vec<Saved>, pc: Option<Ipv4Addr>, send: impl Fn(Event) + Send + 'static) -> Option<JoinHandle<()>> {
    if left.is_empty() {
        return None;
    }
    log::info!("router: {} opening(s) left by an earlier run", left.len());
    spawn(move || clean_up(left, pc, |saved| upnp::router_at(&saved.service, &saved.router), &send))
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
trait Gateway: Sync {
    fn external_ipv4(&self) -> Result<Ipv4Addr, UpnpError>;
    fn mapping(&self, port: u16) -> Result<Option<SocketAddrV4>, UpnpError>;
    fn add_mapping(&self, port: u16, client: Ipv4Addr) -> Result<Opening, UpnpError>;
    fn add_pinhole(&self, client: Ipv6Addr, port: u16) -> Result<Opening, UpnpError>;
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

fn is_stopped(stopped: &Receiver<()>) -> bool {
    stopped.try_recv() != Err(TryRecvError::Empty)
}

/// Makes the openings, keeps them and tells their state until stopped, then closes them.
fn keep(router: &impl Gateway, pc: Pc, stopped: &Receiver<()>, every: Every, send: &impl Fn(Event)) {
    if is_stopped(stopped) {
        return;
    }
    let mut openings = Vec::new();
    let mut opened = |result: Result<Opening, UpnpError>, what: &str| match result {
        Ok(opening) => {
            log::info!("router: {what} open");
            send(Event::Opened(saved(router, &opening)));
            openings.push(opening);
            Ok(())
        }
        Err(e) => {
            log::warn!("router: {what} not open: {e:?}");
            Err(e)
        }
    };
    let mapping = match opened(router.add_mapping(pc.port, pc.ipv4), "IPv4 port") {
        Ok(()) => Mapping::Made,
        Err(UpnpError::Conflict) => Mapping::Conflict,
        Err(_) => Mapping::Refused,
    };
    let external = router.external_ipv4().ok();
    let mut state = State {
        router: Some(RouterFound { external, mapping }),
        pinhole: None,
    };
    send(Event::Found(state));
    if let Some(ipv6) = pc.ipv6.filter(|_| !is_stopped(stopped))
        && opened(router.add_pinhole(ipv6, pc.port), "IPv6 inbound").is_ok()
    {
        state.pinhole = Some(ipv6);
        send(Event::Found(state));
    }

    let mut renewed = Instant::now();
    while stopped.recv_timeout(every.read) == Err(RecvTimeoutError::Timeout) {
        let before = state;
        if let Some(found) = &mut state.router
            && let Ok(address) = router.external_ipv4()
        {
            found.external = Some(address);
        }
        if renewed.elapsed() >= every.renew {
            renewed = Instant::now();
            openings.retain_mut(|opening| renew_one(router, pc.port, opening, &mut state, send));
        }
        if state != before {
            send(Event::Found(state));
        }
    }
    // Side by side: each may take its 2 s.
    let removed: Vec<_> = thread::scope(|scope| {
        let removals: Vec<_> = openings
            .iter()
            .map(|opening| scope.spawn(move || router.remove(opening)))
            .collect();
        removals.into_iter().map(|removal| removal.join()).collect()
    });
    for (opening, removed) in openings.iter().zip(removed) {
        match removed {
            Ok(Ok(())) => send(Event::Closed(saved(router, opening))),
            // It stays recorded: the next start tries again.
            failed => log::warn!("router: {opening:?} not closed: {failed:?}"),
        }
    }
}

/// Renews `opening` and puts what the router said in `state`; a pinhole it lost (it restarted) is
/// made again. One that gets no answer is as it was: its lease outlives two tries. False when the
/// opening is not the app's any more: another host took the port, which must not be closed.
fn renew_one(
    router: &impl Gateway,
    port: u16,
    opening: &mut Opening,
    state: &mut State,
    send: &impl Fn(Event),
) -> bool {
    let mut result = router.renew(opening);
    if let (Err(UpnpError::Refused(upnp::NO_SUCH_PINHOLE)), Opening::Pinhole { client, .. }) = (&result, *opening) {
        result = router.add_pinhole(client, port).map(|again| {
            send(Event::Closed(saved(router, opening)));
            send(Event::Opened(saved(router, &again)));
            *opening = again;
        });
    }
    if let Err(e) = &result {
        log::warn!("router: not renewed: {e:?}");
    }
    let answer = match result {
        Ok(()) => Mapping::Made,
        Err(UpnpError::Conflict) => Mapping::Conflict,
        Err(UpnpError::Refused(_) | UpnpError::Unsupported) => Mapping::Refused,
        Err(UpnpError::NoAnswer | UpnpError::Network(_)) => return true,
    };
    match opening {
        Opening::Port { .. } => {
            if let Some(found) = &mut state.router {
                found.mapping = answer;
            }
        }
        Opening::Pinhole { client, .. } => state.pinhole = (answer == Mapping::Made).then_some(*client),
    }
    let ours = answer != Mapping::Conflict;
    if !ours {
        send(Event::Closed(saved(router, opening)));
    }
    ours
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

/// Closes each of `left` on its router. A port only while it is still mapped to this PC: another may
/// have taken it since. Whatever the router says, the record goes: the lease ends what is left.
fn clean_up<G: Gateway>(
    left: Vec<Saved>,
    pc: Option<Ipv4Addr>,
    router_of: impl Fn(&Saved) -> Option<G>,
    send: &impl Fn(Event),
) {
    for saved in left {
        match (router_of(&saved), opening(&saved)) {
            (Some(router), Some(opening)) => {
                let ours = match opening {
                    Opening::Port { port, .. } => router
                        .mapping(port)
                        .map(|client| client.is_some_and(|client| Some(*client.ip()) == pc)),
                    Opening::Pinhole { .. } => Ok(true),
                };
                match ours.and_then(|ours| if ours { router.remove(&opening) } else { Ok(()) }) {
                    Ok(()) => log::info!("router: cleaned {} {}", saved.kind.as_str(), saved.id),
                    Err(e) => log::warn!("router: {} {} not cleaned: {e:?}", saved.kind.as_str(), saved.id),
                }
            }
            _ => log::warn!("router: an opening that cannot be read; forgotten"),
        }
        send(Event::Closed(saved));
    }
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
    use std::sync::Mutex;

    const PC4: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 10);
    const OTHER: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 20);
    const PC6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0x10);
    const PC: Pc = Pc {
        port: 8787,
        ipv4: PC4,
        ipv6: Some(PC6),
    };
    const PORT: Opening = Opening::Port {
        port: 8787,
        client: PC4,
    };

    const ADDRESS: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 7);
    const NEVER: Duration = Duration::from_secs(60);
    const LIMIT: Duration = Duration::from_secs(30);
    /// Nothing asked again.
    const ONCE: Every = Every {
        read: NEVER,
        renew: NEVER,
    };
    /// Renewed 100 ms after the openings and every 100 ms.
    const OFTEN: Every = Every {
        read: Duration::from_millis(100),
        renew: Duration::from_millis(50),
    };

    /// A router that writes down what it is asked.
    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<String>>,
        mapped: Option<Ipv4Addr>,
        /// Refuses the port mapping.
        refuses: bool,
        /// Lost its pinholes.
        restarted: bool,
        /// What it answers to a port's renewal (the mappings after the first).
        renewal: Option<UpnpError>,
        /// How long a removal takes.
        slow: Duration,
        /// The pinholes made.
        pinholes: Mutex<u16>,
        /// Its internet address after the first answer; None: the same.
        moved: Option<Ipv4Addr>,
        /// The address was asked before.
        told: Mutex<bool>,
    }

    impl Fake {
        fn note(&self, what: impl Into<String>) {
            self.asked.lock().unwrap().push(what.into());
        }
        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Gateway for &Fake {
        fn external_ipv4(&self) -> Result<Ipv4Addr, UpnpError> {
            let told = std::mem::replace(&mut *self.told.lock().unwrap(), true);
            Ok(self.moved.filter(|_| told).unwrap_or(ADDRESS))
        }
        fn mapping(&self, port: u16) -> Result<Option<SocketAddrV4>, UpnpError> {
            self.note(format!("mapping {port}"));
            Ok(self.mapped.map(|client| SocketAddrV4::new(client, port)))
        }
        fn add_mapping(&self, port: u16, client: Ipv4Addr) -> Result<Opening, UpnpError> {
            self.note(format!("map {port}"));
            if self.refuses {
                return Err(UpnpError::Conflict);
            }
            Ok(Opening::Port { port, client })
        }
        fn add_pinhole(&self, client: Ipv6Addr, port: u16) -> Result<Opening, UpnpError> {
            let mut id = self.pinholes.lock().unwrap();
            *id += 1;
            self.note(format!("pinhole {port}"));
            Ok(Opening::Pinhole { id: *id, client })
        }
        fn renew(&self, opening: &Opening) -> Result<(), UpnpError> {
            match opening {
                Opening::Pinhole { id, .. } if self.restarted && *id == 1 => {
                    Err(UpnpError::Refused(upnp::NO_SUCH_PINHOLE))
                }
                _ => {
                    self.note("renew");
                    match (&self.renewal, opening) {
                        (Some(e), Opening::Port { .. }) => Err(e.clone()),
                        _ => Ok(()),
                    }
                }
            }
        }
        fn remove(&self, opening: &Opening) -> Result<(), UpnpError> {
            thread::sleep(self.slow);
            self.note(match opening {
                Opening::Port { port, .. } => format!("unmap {port}"),
                Opening::Pinhole { id, .. } => format!("close {id}"),
            });
            Ok(())
        }
        fn service(&self, opening: &Opening) -> (String, String) {
            let kind = match opening {
                Opening::Port { .. } => "ip",
                Opening::Pinhole { .. } => "firewall",
            };
            (kind.into(), format!("http://192.168.0.1/{kind}"))
        }
    }

    /// Runs [`keep`] until `done`, whatever the machine's speed; gives its events. [`LIMIT`] only
    /// ends a hung test: the caller's checks then fail.
    fn keep_until(fake: &Fake, every: Every, done: impl Fn(&Fake, &[Event]) -> bool) -> Vec<Event> {
        let events = Mutex::new(Vec::new());
        let (stop, stopped) = channel();
        thread::scope(|scope| {
            let events = &events;
            let keeping = scope.spawn(move || keep(&fake, PC, &stopped, every, &|e| events.lock().unwrap().push(e)));
            let start = Instant::now();
            while !done(fake, &events.lock().unwrap()) && !keeping.is_finished() && start.elapsed() < LIMIT {
                thread::sleep(Duration::from_millis(1));
            }
            drop(stop);
        });
        events.into_inner().unwrap()
    }

    /// Both openings were asked and told.
    fn both_told(_: &Fake, events: &[Event]) -> bool {
        states(events).len() == 2
    }

    /// The second round of renewals started, and [`keep`] ends a round before it stops: a round
    /// notes one or two renewals.
    fn renewed_twice(fake: &Fake, _: &[Event]) -> bool {
        fake.asked().iter().filter(|asked| *asked == "renew").count() >= 3
    }

    /// The mapping and the pinhole of each state told.
    fn states(events: &[Event]) -> Vec<(Mapping, bool)> {
        let state = |event: &Event| match event {
            Event::Found(state) => Some((state.router?.mapping, state.pinhole == Some(PC6))),
            _ => None,
        };
        events.iter().filter_map(state).collect()
    }

    fn after(events: &[Event]) -> Vec<Saved> {
        let mut list = Vec::new();
        for event in events {
            record(&mut list, event);
        }
        list
    }

    #[test]
    fn a_live_opens_both_and_closes_them_at_its_end() {
        let fake = Fake::default();
        let events = keep_until(&fake, ONCE, both_told);
        let mut asked = fake.asked();
        assert_eq!(asked[..2], ["map 8787", "pinhole 8787"]);
        asked[2..].sort();
        assert_eq!(asked[2..], ["close 1", "unmap 8787"]);
        let port = saved(&&fake, &PORT);
        assert_eq!(events[0], Event::Opened(port.clone()));
        assert!(events.contains(&Event::Closed(port)));
        assert_eq!(states(&events), [(Mapping::Made, false), (Mapping::Made, true)]);
        assert_eq!(after(&events), []);
    }

    #[test]
    fn slow_removals_run_side_by_side() {
        let fake = Fake {
            slow: Duration::from_millis(400),
            ..Fake::default()
        };
        let start = Instant::now();
        keep_until(&fake, ONCE, both_told);
        assert!(start.elapsed() < Duration::from_millis(750), "{:?}", start.elapsed());
    }

    #[test]
    fn a_refused_port_still_opens_ipv6() {
        let fake = Fake {
            refuses: true,
            ..Fake::default()
        };
        let events = keep_until(&fake, ONCE, both_told);
        assert_eq!(fake.asked(), ["map 8787", "pinhole 8787", "close 1"]);
        assert_eq!(states(&events), [(Mapping::Conflict, false), (Mapping::Conflict, true)]);
    }

    #[test]
    fn openings_are_renewed_and_a_lost_pinhole_made_again() {
        let fake = Fake {
            restarted: true,
            ..Fake::default()
        };
        let events = keep_until(&fake, OFTEN, renewed_twice);
        let asked = fake.asked();
        assert_eq!(asked[2..4], ["renew", "pinhole 8787"]);
        assert!(asked.contains(&"close 2".to_owned()) && !asked.contains(&"close 1".to_owned()));
        let opened = events.iter().filter_map(|event| match event {
            Event::Opened(opened) => Some(opened.id.as_str()),
            _ => None,
        });
        assert_eq!(opened.collect::<Vec<_>>(), ["8787", "1", "2"]);
        // Nothing changed for the viewers.
        assert_eq!(states(&events).len(), 2);
        assert_eq!(after(&events), []);
    }

    #[test]
    fn a_new_internet_address_is_told_once() {
        let moved = Ipv4Addr::new(198, 51, 100, 9);
        let fake = Fake {
            moved: Some(moved),
            ..Fake::default()
        };
        let events = keep_until(&fake, OFTEN, renewed_twice);
        let told = events.iter().filter_map(|event| match event {
            Event::Found(state) => state.router?.external,
            _ => None,
        });
        assert_eq!(told.collect::<Vec<_>>(), [ADDRESS, ADDRESS, moved]);
    }

    #[test]
    fn a_refused_renewal_is_told_and_another_pcs_port_is_left_alone() {
        for (answer, mapping, unmapped) in [
            (UpnpError::Refused(606), Mapping::Refused, true),
            (UpnpError::Conflict, Mapping::Conflict, false),
        ] {
            let fake = Fake {
                renewal: Some(answer),
                ..Fake::default()
            };
            let events = keep_until(&fake, OFTEN, renewed_twice);
            assert_eq!(states(&events)[2..], [(mapping, true)]);
            assert_eq!(fake.asked().contains(&"unmap 8787".to_owned()), unmapped);
            assert_eq!(after(&events), []);
        }
        // No answer: as it was.
        let fake = Fake {
            renewal: Some(UpnpError::NoAnswer),
            ..Fake::default()
        };
        let events = keep_until(&fake, OFTEN, renewed_twice);
        assert_eq!(states(&events).len(), 2);
    }

    #[test]
    fn before_a_live_only_another_pcs_mapping_is_a_conflict() {
        for (mapped, mapping) in [
            (None, Mapping::Possible),
            (Some(PC4), Mapping::Possible),
            (Some(OTHER), Mapping::Conflict),
        ] {
            let fake = Fake {
                mapped,
                ..Fake::default()
            };
            let external = Some(ADDRESS);
            assert_eq!(look(&&fake, 8787, PC4), RouterFound { external, mapping });
            assert_eq!(fake.asked(), ["mapping 8787"]);
        }
    }

    #[test]
    fn a_stop_before_the_router_answers_opens_nothing() {
        let fake = Fake::default();
        let (stop, stopped) = channel();
        drop(stop);
        keep(&&fake, PC, &stopped, ONCE, &|e| panic!("{e:?}"));
        assert_eq!(fake.asked(), [""; 0]);
    }

    #[test]
    fn the_cleanup_removes_a_port_only_while_it_is_this_pcs() {
        for (mapped, pc, asked) in [
            (Some(PC4), Some(PC4), &["mapping 8787", "unmap 8787"][..]),
            (Some(OTHER), Some(PC4), &["mapping 8787"]),
            (None, Some(PC4), &["mapping 8787"]),
            (None, None, &["mapping 8787"]),
        ] {
            let fake = Fake {
                mapped,
                ..Fake::default()
            };
            let left = saved(&&fake, &PORT);
            let events = Mutex::new(Vec::new());
            clean_up(vec![left.clone()], pc, |_| Some(&fake), &|e| {
                events.lock().unwrap().push(e);
            });
            assert_eq!(fake.asked(), asked);
            assert_eq!(events.into_inner().unwrap(), [Event::Closed(left)]);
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
        clean_up(vec![broken, pinhole], Some(PC4), |_| Some(&fake), &|_| {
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
