//! The watcher: one request kept open at the server, so that what arrives
//! there is fetched within seconds instead of with the next regular round.
//! Real test servers in throw-away folders; every wait has a deadline.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use common::open_with;
use common::sync::{PASSWORD, World};
use core_app::testing::{SyncTiming, open_account, set_sync_manual, set_sync_timing};
use core_app::{App, AppListener, RecordingStatus, SignIn, SyncPhase, SyncProblem, SyncStatus};
use core_location::{Fix, SourceStatus};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(20);

/// Waits until `done` holds, at most `WAIT`.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "waited in vain for: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Counts what the app tells of its rounds.
#[derive(Default)]
struct Heard {
    statuses: Mutex<Vec<SyncStatus>>,
}

impl Heard {
    fn count(&self) -> usize {
        self.statuses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

impl AppListener for Heard {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}

    fn on_sync(&self, status: &SyncStatus) {
        let mut statuses = self.statuses.lock().unwrap_or_else(PoisonError::into_inner);
        statuses.push(status.clone());
    }
}

/// A regular round only every ten minutes: what comes sooner, the watcher
/// brought.
fn watching(app: &App, wait: Duration) {
    set_sync_timing(
        app,
        SyncTiming {
            regular: Duration::from_secs(600),
            after_change: Duration::from_millis(50),
            watch_wait: wait,
            ..SyncTiming::default()
        },
    );
}

/// A Base of `login` in `dir` that runs by itself and watches the server.
fn watched_base(world: &World, dir: &Path, login: &str, wait: Duration) -> (App, Arc<Heard>) {
    std::fs::create_dir_all(dir).unwrap();
    let heard = Arc::new(Heard::default());
    let app = open_with(dir, heard.clone());
    watching(&app, wait);
    app.set_account_server(&world.server.url).unwrap();
    sign_in(&app, login);
    (app, heard)
}

fn sign_in(app: &App, login: &str) -> Uuid {
    let way = SignIn::Password {
        login: login.into(),
        password: PASSWORD.into(),
    };
    app.sign_in(way, "Watcher", true).unwrap().user_id
}

fn idle(app: &App) -> bool {
    let status = app.sync_status().unwrap();
    status.phase == SyncPhase::Idle && status.problem.is_none()
}

/// The requests of the watcher logged after `start`: answered ones only.
fn waits_since(world: &World, start: usize) -> Vec<String> {
    let requests = world.requests_since(start);
    requests
        .into_iter()
        .filter(|l| l.contains("&wait="))
        .collect()
}

/// The requests of rounds logged after `start`.
fn rounds_since(world: &World, start: usize) -> Vec<String> {
    let requests = world.requests_since(start);
    requests
        .into_iter()
        .filter(|l| l.contains("/api/v1/sync/") && !l.contains("&wait="))
        .collect()
}

/// `<time> <method> <target> <status> <bytes> <ms>`: the time it took.
fn took_ms(line: &str) -> u64 {
    line.rsplit(' ').next().unwrap().parse().unwrap()
}

fn bytes(line: &str) -> u64 {
    line.rsplit(' ').nth(1).unwrap().parse().unwrap()
}

/// Waits until a request of the watcher ran its full time without news and
/// the next one is open at the server.
fn wait_for_a_full_wait(world: &World, start: usize, wait: Duration) {
    let full = u64::try_from(wait.as_millis()).unwrap() * 9 / 10;
    wait_until("a full wait", || {
        waits_since(world, start).iter().any(|l| took_ms(l) >= full)
    });
    // On a busy machine the watcher needs a moment to ask again.
    wait_until("the next wait", || world.server.accounts_waiting() > 0);
}

#[test]
fn a_message_arrives_within_seconds() {
    let world = World::new("watch-arrives");
    let kim = world.second_account("kim", "Kim");
    let (watched, _) = watched_base(
        &world,
        &world.dir.join("kim/watched"),
        "kim",
        Duration::from_secs(5),
    );
    wait_until("the first round", || idle(&watched));
    // alex's Base learns of kim.
    world.round(&world.b);

    world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    let sent = Instant::now();
    wait_until("the message", || {
        !watched.chat_messages(world.user).unwrap().is_empty()
    });
    assert!(
        sent.elapsed() < Duration::from_secs(5),
        "{:?}",
        sent.elapsed()
    );
}

#[test]
fn closing_does_not_wait_for_the_watcher() {
    let world = World::new("watch-close");
    world.second_account("kim", "Kim");
    let wait = Duration::from_secs(3);
    let start = world.server.log_lines().len();
    let (watched, _) = watched_base(&world, &world.dir.join("kim/watched"), "kim", wait);
    wait_until("the first round", || idle(&watched));
    wait_for_a_full_wait(&world, start, wait);
    // Set to the longest wait: the open request is one of 25 s.
    watching(&watched, Duration::from_secs(25));
    std::thread::sleep(Duration::from_millis(3500));
    let begun = Instant::now();
    watched.sync_shutdown();
    assert!(
        begun.elapsed() < Duration::from_secs(6),
        "{:?}",
        begun.elapsed()
    );
    let begun = Instant::now();
    drop(watched);
    assert!(
        begun.elapsed() < Duration::from_secs(6),
        "{:?}",
        begun.elapsed()
    );
}

#[test]
fn a_switched_account_is_not_synced_by_an_old_wait() {
    let world = World::new("watch-switch");
    world.second_account("kim", "Kim");
    world.second_account("lee", "Lee");
    let dir = world.dir.join("kim/watched");
    std::fs::create_dir_all(&dir).unwrap();
    let heard = Arc::new(Heard::default());
    let watched = open_with(&dir, heard.clone());
    // Both on the device first, rounds by hand; then kim's, watched.
    set_sync_manual(&watched, true);
    watched.set_account_server(&world.server.url).unwrap();
    let kim = sign_in(&watched, "kim");
    let lee = sign_in(&watched, "lee");
    open_account(&watched, kim).unwrap();
    let wait = Duration::from_secs(5);
    watching(&watched, wait);
    let start = world.server.log_lines().len();
    set_sync_manual(&watched, false);
    watched.sync_now();
    wait_until("kim's round", || idle(&watched));
    wait_for_a_full_wait(&world, start, wait);

    // kim's next wait is open; lee's account is opened meanwhile.
    open_account(&watched, lee).unwrap();
    wait_until("lee's round", || idle(&watched));
    let (told, before) = (heard.count(), world.server.log_lines().len());
    world.round(&world.b);
    world.b.send_message(kim, "Hallo").unwrap();
    world.round(&world.b);
    // kim's old wait is answered with the message.
    wait_until("kim's wait answered", || {
        waits_since(&world, before).iter().any(|l| bytes(l) > 100)
    });
    // From here on alex's Base is done; any round now is the watched app's.
    let quiet = world.server.log_lines().len();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(heard.count(), told, "a round ran after kim's old wait");
    let rounds = rounds_since(&world, quiet);
    assert!(rounds.is_empty(), "{rounds:#?}");
}

#[test]
fn a_signed_out_account_is_not_synced_by_an_old_wait() {
    let world = World::new("watch-sign-out");
    world.second_account("kim", "Kim");
    let wait = Duration::from_secs(5);
    let start = world.server.log_lines().len();
    let (watched, heard) = watched_base(&world, &world.dir.join("kim/watched"), "kim", wait);
    let kim = watched.accounts().unwrap().current.unwrap().user_id;
    wait_until("the first round", || idle(&watched));
    wait_for_a_full_wait(&world, start, wait);

    // kim's next wait is open while this device signs out.
    let open = world.server.log_lines().len();
    watched.sign_out_device(true).unwrap();
    wait_until("the round after the sign-out", || {
        watched.sync_status().unwrap().problem == Some(SyncProblem::SignedOut)
    });
    std::thread::sleep(Duration::from_millis(300));
    let told = heard.count();
    world.round(&world.b);
    world.b.send_message(kim, "Hallo").unwrap();
    world.round(&world.b);
    // kim's old wait comes back: refused, the device is gone.
    wait_until("kim's wait answered", || {
        !waits_since(&world, open).is_empty()
    });
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(heard.count(), told, "a round ran after the sign-out");
    // Nothing more goes out with kim's old access.
    let waits = waits_since(&world, open);
    assert_eq!(waits.len(), 1, "{waits:#?}");
}

#[test]
fn paused_means_no_requests() {
    let world = World::new("watch-pause");
    let wait = Duration::from_secs(2);
    let trail = &world.a;
    watching(trail, wait);
    let start = world.server.log_lines().len();
    set_sync_manual(trail, false);
    trail.sync_resume();
    wait_for_a_full_wait(&world, start, wait);

    trail.sync_pause();
    // The open request ends by itself after `wait`.
    std::thread::sleep(wait + Duration::from_millis(1000));
    let quiet = world.server.log_lines().len();
    std::thread::sleep(Duration::from_millis(2500));
    let after = world.requests_since(quiet);
    assert!(after.is_empty(), "{after:#?}");
}
