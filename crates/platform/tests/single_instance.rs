//! A first and a second claim of the same instance name in one process
//! (contracts/single-instance.md).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{sleep, spawn};
use std::time::Duration;

use capturax_platform::{ANSWER_WAIT, Answer, Claim, Reply, Start, claim_instance, claim_or_show};

/// A name no other test or running app uses.
fn unique(test: &str) -> String {
    format!("capturax-test-{}-{test}", std::process::id())
}

fn first(name: &str) -> capturax_platform::Listener {
    match claim_instance(name).unwrap() {
        Claim::First(listener) => listener,
        Claim::Running(_) => panic!("{name} is already taken"),
    }
}

fn running(name: &str) -> capturax_platform::Client {
    match claim_instance(name).unwrap() {
        Claim::First(_) => panic!("second claim of {name} got the name"),
        Claim::Running(client) => client,
    }
}

/// A start that asks for the window and leaves without its answer.
fn leave_a_show(name: &str) {
    use std::io::Write;
    #[cfg(windows)]
    let mut conn = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!(r"\\.\pipe\{name}"))
        .unwrap();
    #[cfg(target_os = "linux")]
    let mut conn = {
        use std::os::linux::net::SocketAddrExt;
        let address = std::os::unix::net::SocketAddr::from_abstract_name(name).unwrap();
        std::os::unix::net::UnixStream::connect_addr(&address).unwrap()
    };
    conn.write_all(b"show\n").unwrap();
}

#[test]
fn second_claim_asks_the_first_to_show() {
    let name = unique("show");
    let shows = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&shows);
    let _serving = first(&name)
        .serve(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            true
        })
        .unwrap();

    let client = running(&name);
    assert_eq!(client.show(ANSWER_WAIT), Reply::Answered(Answer::Raised));
    // The listener goes on serving later starts.
    assert_eq!(running(&name).show(ANSWER_WAIT), Reply::Answered(Answer::Raised));
    assert_eq!(shows.load(Ordering::SeqCst), 2);
}

#[test]
fn a_start_that_left_before_the_answer_is_still_carried_out() {
    // Source fixes FR-007: the first is slow to listen, the second gives up; the name stays taken.
    let name = unique("left");
    let listener = first(&name);
    leave_a_show(&name);
    let shows = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&shows);
    let _serving = listener
        .serve(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            true
        })
        .unwrap();
    assert_eq!(running(&name).show(ANSWER_WAIT), Reply::Answered(Answer::Raised));
    assert_eq!(shows.load(Ordering::SeqCst), 2);
}

#[test]
fn answer_follows_the_callback() {
    let name = unique("not-raised");
    let _serving = first(&name).serve(|| false).unwrap();
    assert_eq!(
        running(&name).show(ANSWER_WAIT),
        Reply::Answered(Answer::ShownNotRaised)
    );
}

#[test]
fn a_claim_before_listening_already_holds_the_name() {
    let name = unique("held");
    let _listener = first(&name);
    let _ = running(&name);
}

#[test]
fn stopping_releases_the_name() {
    let name = unique("release");
    let serving = first(&name).serve(|| true).unwrap();
    drop(serving);
    let _again = first(&name);
}

const ROUNDS: u64 = 20;

/// One start of `name`: a listener when it opened, which answers later starts and counts them.
fn start(name: &str, shows: &Arc<AtomicUsize>) -> Option<capturax_platform::Serving> {
    match claim_or_show(name, ANSWER_WAIT).unwrap() {
        Start::First(listener) => {
            let shows = Arc::clone(shows);
            let serving = listener.serve(move || {
                shows.fetch_add(1, Ordering::SeqCst);
                true
            });
            Some(serving.unwrap())
        }
        Start::Shown(answer) => {
            assert_eq!(answer, Answer::Raised);
            None
        }
        Start::NoAnswer => panic!("no answer"),
    }
}

/// Runs `round` 20 times side by side (SC-003).
fn rounds(round: fn(u64)) {
    let rounds: Vec<_> = (0..ROUNDS).map(|n| spawn(move || round(n))).collect();
    for round in rounds {
        round.join().unwrap();
    }
}

#[test]
fn several_starts_during_a_slow_first_one_open_nothing_and_raise_it_20_of_20() {
    // The first takes up to 2.4 s to listen: more than the 1 s a start waited before.
    rounds(|n| {
        let name = unique(&format!("slow-{n}"));
        let listener = first(&name);
        // One that gives up at once, then three that wait.
        leave_a_show(&name);
        let shows = Arc::new(AtomicUsize::new(0));
        let starts: Vec<_> = (0..3)
            .map(|_| {
                let (name, shows) = (name.clone(), Arc::clone(&shows));
                spawn(move || start(&name, &shows))
            })
            .collect();
        sleep(Duration::from_millis(500 + 100 * n));
        let counted = Arc::clone(&shows);
        let _serving = listener
            .serve(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                true
            })
            .unwrap();
        for other in starts {
            assert!(other.join().unwrap().is_none(), "round {n}: a second one opened");
        }
        assert_eq!(shows.load(Ordering::SeqCst), 4, "round {n}");
    });
}

#[test]
fn a_start_opens_when_the_first_closes_or_dies_while_it_waits_20_of_20() {
    rounds(|n| {
        let name = unique(&format!("dies-{n}"));
        let listener = first(&name);
        let shows = Arc::new(AtomicUsize::new(0));
        let starts: Vec<_> = (0..3)
            .map(|_| {
                let (name, shows) = (name.clone(), Arc::clone(&shows));
                spawn(move || start(&name, &shows))
            })
            .collect();
        sleep(Duration::from_millis(100 + 10 * n));
        drop(listener);
        // Kept until all have started: one opened, the others raised it.
        let opened: Vec<_> = starts.into_iter().map(|other| other.join().unwrap()).collect();
        assert_eq!(opened.iter().flatten().count(), 1, "round {n}");
        assert_eq!(shows.load(Ordering::SeqCst), 2, "round {n}");
    });
}

#[test]
fn a_start_during_the_quit_waits_for_the_name_and_opens() {
    let name = unique("quits");
    let shows = Arc::new(AtomicUsize::new(0));
    let quitting = start(&name, &shows).unwrap();
    quitting.leave();
    let other = {
        let (name, shows) = (name.clone(), Arc::clone(&shows));
        spawn(move || start(&name, &shows))
    };
    sleep(Duration::from_millis(400));
    assert!(!other.is_finished());
    drop(quitting);
    assert!(other.join().unwrap().is_some());
    assert_eq!(shows.load(Ordering::SeqCst), 0);
}

#[test]
fn a_first_that_never_answers_is_given_up_without_opening() {
    let name = unique("silent");
    let _listener = first(&name);
    let begun = std::time::Instant::now();
    let wait = Duration::from_millis(300);
    assert!(matches!(claim_or_show(&name, wait).unwrap(), Start::NoAnswer));
    assert!(begun.elapsed() >= wait);
}
