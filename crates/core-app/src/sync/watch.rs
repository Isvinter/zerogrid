//! The watcher: a thread of its own that keeps one request open at the
//! server of the open account (`changes` with `wait`) and asks the runner
//! for a round as soon as the server answers with something new. Without
//! it, what arrives at the server comes with the next regular round only.
//!
//! It waits only while an account with access and a server address is
//! open, the app is in the foreground (Base: always) and not closing, and
//! `SyncTiming::watch_wait` is not zero. It holds the app only for short
//! reads, neither while it waits nor across a request, and no lock across a
//! request; closing the app does not wait for it. An answer that comes
//! after another account was opened, after a sign-out (anything that holds
//! the runner, `Runner::hold`), after a pause or after closing is discarded
//! (`Gate::watch_holds`).
//!
//! It never asks in a loop: after an error, after news that a round did not
//! take (the cursor of the account did not move), and after an answer
//! without news that came back in less than a fifth of the wait (a server
//! that does not know `wait`, or one that stops), it waits 5 s, 10 s, 20 s
//! … at most 5 min before it asks again (`SyncTiming::watch_retry_first`,
//! `watch_retry_max`); a success starts over. So it comes back by itself
//! after the server was restarted.

use std::sync::Weak;
use std::time::{Duration, Instant};

use core_sync::sync_client::SyncClient;
use uuid::Uuid;

use super::runner::{Gate, NotBefore, Turn};
use crate::app::Shared;

/// How long the watcher waits for the round it asked for.
const ROUND_WAIT: Duration = Duration::from_secs(10);
/// An account that cannot be watched (no access, no address) is looked at
/// again after this long, or as soon as something changes.
const LOOK_AGAIN: Duration = Duration::from_secs(60);

/// The growing pause after failures, for one account.
struct Backoff {
    owner: Option<Uuid>,
    /// The number of failures in a row.
    failures: u32,
}

impl Backoff {
    fn of(owner: Option<Uuid>) -> Backoff {
        Backoff { owner, failures: 0 }
    }

    /// The pause after one more failure, by `turn`'s timing.
    fn take(&mut self, turn: &Turn) -> Duration {
        let first = turn.timing.watch_retry_first;
        let pause = first.saturating_mul(2u32.saturating_pow(self.failures.min(31)));
        self.failures = self.failures.saturating_add(1);
        pause.min(turn.timing.watch_retry_max)
    }
}

/// What a request of the watcher needs.
struct Target {
    client: SyncClient,
    cursor: i64,
}

/// The loop of the thread; ends once the app is closed or gone. It holds
/// the app only for short reads, never while it waits.
pub(super) fn run(shared: &Weak<Shared>, gate: &Gate) {
    let mut backoff = Backoff::of(None);
    let mut not_before: Option<NotBefore> = None;
    loop {
        let Some(turn) = gate.next_watch(not_before.take()) else {
            return;
        };
        if backoff.owner != Some(turn.owner) {
            backoff = Backoff::of(Some(turn.owner));
        }
        let Some(app) = shared.upgrade() else {
            return;
        };
        let target = target(&app, turn.owner);
        drop(app);
        let Some(target) = target else {
            not_before = Some(NotBefore {
                at: Instant::now() + LOOK_AGAIN,
                epoch: turn.epoch,
            });
            continue;
        };
        // Signed out or switched while the access was read: not sent.
        if !gate.watch_holds(&turn) {
            continue;
        }
        let begun = Instant::now();
        let answer = target
            .client
            .wait_changes(target.cursor, seconds(turn.timing.watch_wait));
        let took = begun.elapsed();
        if !gate.watch_holds(&turn) {
            continue;
        }
        let went_well = match answer {
            Ok(true) => {
                gate.ask_and_wait(&turn, ROUND_WAIT);
                if !gate.watch_holds(&turn) {
                    continue;
                }
                let Some(app) = shared.upgrade() else {
                    return;
                };
                // News that the round did not take (it failed, or took
                // nothing) would be news again at once.
                cursor_of(&app, turn.owner).is_some_and(|cursor| cursor != target.cursor)
            }
            // Back at once without news: the server does not hold requests
            // (or stops); asked again only after a pause.
            Ok(false) => took >= turn.timing.watch_wait / 5,
            Err(_) => false,
        };
        if went_well {
            backoff = Backoff::of(Some(turn.owner));
        } else {
            not_before = Some(NotBefore {
                at: Instant::now() + backoff.take(&turn),
                epoch: turn.epoch,
            });
        }
    }
}

/// The server, access and cursor of `owner`, if it is the open account and
/// may be synchronised.
fn target(shared: &Shared, owner: Uuid) -> Option<Target> {
    let ready = super::ready(shared).ok()?.ok()?;
    if ready.user != owner {
        return None;
    }
    let cursor = cursor_of(shared, owner)?;
    let client = SyncClient::new(&ready.server, &ready.token).ok()?;
    Some(Target { client, cursor })
}

fn cursor_of(shared: &Shared, user: Uuid) -> Option<i64> {
    let row = shared.inner().storage.account(user).ok()??;
    Some(row.cursor)
}

/// Whole seconds for the server, at least one.
fn seconds(wait: Duration) -> u32 {
    u32::try_from(wait.as_secs().max(1)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;

    use core_location::{Fix, SourceStatus};
    use core_storage::AccountRow;
    use core_sync::items::{Changes, Item, ServerItem};

    use super::*;
    use crate::sync::{SYNC_LEVEL, SyncTiming, set_timing};
    use crate::{App, AppListener, RecordingStatus, SyncProblem, SyncStatus};

    /// Counts what the app tells of its rounds.
    #[derive(Default)]
    struct Told(AtomicUsize);

    impl Told {
        fn count(&self) -> usize {
            self.0.load(Ordering::SeqCst)
        }
    }

    impl AppListener for Told {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}

        fn on_sync(&self, _: &SyncStatus) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// How the stand-in server answers a request of the watcher; every
    /// other request fails, and so does every round.
    #[derive(Clone, Copy)]
    enum Answer {
        /// At once, without news: a server that does not know `wait`.
        Empty,
        /// At once, with news.
        News,
        /// Not at all: the connection is closed.
        Gone,
        /// The first at once without news (a server that stops); after it,
        /// held until there is news or the wait is over.
        Recovers,
        /// Each held until there is news or the wait is over.
        Holds,
    }

    /// A stand-in server; notes when each request came.
    struct Stand {
        url: String,
        heard: Arc<Heard>,
    }

    #[derive(Default)]
    struct Heard {
        /// The requests of the watcher.
        waits: Mutex<Vec<Instant>>,
        /// All others: those of rounds.
        others: Mutex<Vec<Instant>>,
        /// `Answer::Recovers` has news.
        news: AtomicBool,
    }

    fn lock<T>(list: &Mutex<Vec<T>>) -> std::sync::MutexGuard<'_, Vec<T>> {
        list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    impl Stand {
        fn new(answer: Answer) -> Stand {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let heard = Arc::new(Heard::default());
            let noted = Arc::clone(&heard);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let noted = Arc::clone(&noted);
                    thread::spawn(move || serve(stream, answer, &noted));
                }
            });
            Stand { url, heard }
        }

        /// The requests of the watcher within `span` from the first.
        fn waits_within(&self, span: Duration) -> usize {
            let waits = lock(&self.heard.waits);
            let first = waits[0];
            waits.iter().filter(|at| **at - first < span).count()
        }

        fn waits(&self) -> Vec<Instant> {
            lock(&self.heard.waits).clone()
        }

        fn others(&self) -> usize {
            lock(&self.heard.others).len()
        }
    }

    fn serve(mut stream: TcpStream, answer: Answer, heard: &Heard) {
        let mut head = Vec::new();
        let mut buffer = [0u8; 1024];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(n) => head.extend_from_slice(&buffer[..n]),
            }
        }
        let head = String::from_utf8_lossy(&head);
        let line = head.lines().next().unwrap_or("").to_owned();
        let watching = line.contains("&wait=");
        let earlier = {
            let mut list = lock(if watching {
                &heard.waits
            } else {
                &heard.others
            });
            list.push(Instant::now());
            list.len() - 1
        };
        let (status, body) = match (watching, answer) {
            (_, Answer::Gone) => return,
            (true, Answer::Empty) => (200, changes(Vec::new())),
            (true, Answer::News) => (200, changes(vec![news()])),
            (true, Answer::Recovers) if earlier == 0 => (200, changes(Vec::new())),
            (true, Answer::Recovers | Answer::Holds) => (200, held(&line, heard)),
            (false, _) => (500, "{}".to_owned()),
        };
        let reply = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(reply.as_bytes());
    }

    /// The answer of a server that knows `wait`: news as soon as there is
    /// some, nothing once the wait of the request in `line` is over.
    fn held(line: &str, heard: &Heard) -> String {
        let wait = line
            .split("wait=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .and_then(|secs| secs.parse().ok())
            .unwrap_or(1);
        let until = Instant::now() + Duration::from_secs(wait);
        while Instant::now() < until {
            if heard.news.load(Ordering::SeqCst) {
                return changes(vec![news()]);
            }
            thread::sleep(Duration::from_millis(20));
        }
        changes(Vec::new())
    }

    fn changes(items: Vec<ServerItem>) -> String {
        let next = items.len() as i64;
        let changes = Changes {
            items,
            next,
            more: false,
        };
        serde_json::to_string(&changes).unwrap()
    }

    fn news() -> ServerItem {
        ServerItem {
            item: Item {
                kind: "track".into(),
                id: Uuid::now_v7(),
                parent: None,
                updated_at_ms: 1,
                deleted: false,
                format: 1,
                data: serde_json::json!({}),
                files: Vec::new(),
            },
            seq: 1,
        }
    }

    /// The timing of the tests: no regular round, a wait of 5 s.
    fn timing() -> SyncTiming {
        SyncTiming {
            regular: Duration::from_secs(600),
            watch_wait: Duration::from_secs(5),
            ..SyncTiming::default()
        }
    }

    /// A Base with an account at `stand`, watched with `timing`.
    fn watched(name: &str, stand: &Stand, timing: SyncTiming) -> (App, PathBuf, Arc<Told>) {
        let dir =
            std::env::temp_dir().join(format!("core-app-unit-{}-watch-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let told = Arc::new(Told::default());
        let app = App::open(&dir.join("app.sqlite"), told.clone()).unwrap();
        set_timing(&app, timing);
        let server = app.set_account_server(&stand.url).unwrap();
        let user = Uuid::now_v7();
        let row = AccountRow {
            user_id: user,
            login: "alex".into(),
            display: "Alex".into(),
            server,
            device_id: Uuid::now_v7(),
            token: Some("token".into()),
            verifier: None,
            cursor: 0,
            added_at: 0,
            last_login_at: None,
            last_sync_at: None,
            sync_level: SYNC_LEVEL,
        };
        app.shared.inner().storage.save_account(&row).unwrap();
        app.open_unchecked(user).unwrap();
        (app, dir, told)
    }

    /// Waits until `done` holds, at most 10 s.
    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "waited in vain for: {what}"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn first_wait(stand: &Stand) {
        wait_until("a request", || !stand.waits().is_empty());
    }

    #[test]
    fn a_server_without_wait_is_asked_rarely() {
        let stand = Stand::new(Answer::Empty);
        let (app, dir, _) = watched("rarely", &stand, timing());
        first_wait(&stand);
        thread::sleep(Duration::from_secs(2));
        assert_eq!(stand.waits_within(Duration::from_secs(10)), 1);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_watcher_comes_back_after_a_quick_empty_answer() {
        let stand = Stand::new(Answer::Recovers);
        let pause = Duration::from_millis(500);
        let timing = SyncTiming {
            watch_retry_first: pause,
            ..timing()
        };
        let (app, dir, _) = watched("recovers", &stand, timing);
        wait_until("the second request", || stand.waits().len() == 2);
        let waits = stand.waits();
        assert!(waits[1] - waits[0] >= pause, "{:?}", waits[1] - waits[0]);

        // It is held open; news there brings a round.
        thread::sleep(Duration::from_millis(300));
        assert_eq!(stand.waits().len(), 2);
        let rounds = stand.others();
        stand.heard.news.store(true, Ordering::SeqCst);
        wait_until("a round", || stand.others() > rounds);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn errors_back_off() {
        let stand = Stand::new(Answer::Gone);
        let (app, dir, _) = watched("errors", &stand, timing());
        first_wait(&stand);
        thread::sleep(Duration::from_secs(8));
        let asked = stand.waits_within(Duration::from_secs(8));
        assert!((1..=2).contains(&asked), "{asked}");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn news_that_no_round_takes_backs_off() {
        let stand = Stand::new(Answer::News);
        let (app, dir, _) = watched("news", &stand, timing());
        first_wait(&stand);
        thread::sleep(Duration::from_secs(8));
        let asked = stand.waits_within(Duration::from_secs(8));
        assert!((1..=2).contains(&asked), "{asked}");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sign_out_discards_the_open_wait() {
        let stand = Stand::new(Answer::Holds);
        let (app, dir, told) = watched("sign-out", &stand, timing());
        first_wait(&stand);
        // The request is open while the access is dropped here.
        app.sign_out_device(true).unwrap();
        wait_until("the round after the sign-out", || {
            app.sync_status().unwrap().problem == Some(SyncProblem::SignedOut)
        });
        thread::sleep(Duration::from_millis(300));
        let before = told.count();

        // The old request is answered with news: no round follows.
        stand.heard.news.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(1500));
        assert_eq!(told.count(), before);
        assert_eq!(stand.waits().len(), 1);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
