//! The watcher: a thread of its own that keeps one request open at the
//! server of the open account (`changes` with `wait`) and asks the runner
//! for a round as soon as the server answers with something new. Without
//! it, what arrives at the server comes with the next regular round only.
//!
//! It waits only while an account with access and a server address is
//! open, the app is in the foreground (Base: always) and not closing, and
//! `SyncTiming::watch_wait` is not zero. It holds the app only for short
//! reads, neither while it waits nor across a request, and no lock across a
//! request; closing the app does not wait for it. An answer that comes after another account was
//! opened, after a pause or after closing is discarded (`Runner::watch_holds`).
//!
//! It never asks in a loop: after an error, and after news that a round did
//! not take (the cursor of the account did not move), it waits 5 s, 10 s,
//! 20 s … at most 5 min before it asks again; a success starts over. A
//! server that answers at once without news does not know `wait`: the
//! account is not watched again until an account is opened or the app
//! starts anew.

use std::sync::Weak;
use std::time::{Duration, Instant};

use core_sync::sync_client::SyncClient;
use uuid::Uuid;

use super::runner::{Gate, NotBefore};
use crate::app::Shared;

/// How long the watcher waits for the round it asked for.
const ROUND_WAIT: Duration = Duration::from_secs(10);
/// The first pause after an error; doubled after each further one.
const BACKOFF_FIRST: Duration = Duration::from_secs(5);
const BACKOFF_MAX: Duration = Duration::from_secs(5 * 60);
/// An account that cannot be watched (no access, no address) is looked at
/// again after this long, or as soon as something changes.
const LOOK_AGAIN: Duration = Duration::from_secs(60);

/// The growing pause after failures, for one account.
struct Backoff {
    owner: Option<Uuid>,
    next: Duration,
}

impl Backoff {
    fn of(owner: Option<Uuid>) -> Backoff {
        Backoff {
            owner,
            next: BACKOFF_FIRST,
        }
    }

    /// The pause now; the next one is twice as long.
    fn take(&mut self) -> Duration {
        let now = self.next;
        self.next = (self.next * 2).min(BACKOFF_MAX);
        now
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
        let begun = Instant::now();
        let answer = target
            .client
            .wait_changes(target.cursor, seconds(turn.wait));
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
            Ok(false) if took < turn.wait / 5 => {
                gate.give_up_watch(&turn);
                continue;
            }
            Ok(false) => true,
            Err(_) => false,
        };
        if went_well {
            backoff = Backoff::of(Some(turn.owner));
        } else {
            not_before = Some(NotBefore {
                at: Instant::now() + backoff.take(),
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
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;

    use core_location::{Fix, SourceStatus};
    use core_storage::AccountRow;
    use core_sync::items::{Changes, Item, ServerItem};

    use super::*;
    use crate::sync::{SYNC_LEVEL, SyncTiming, set_timing};
    use crate::{App, AppListener, RecordingStatus};

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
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
    }

    /// A stand-in server; notes when each request of the watcher came.
    struct Stand {
        url: String,
        waits: Arc<Mutex<Vec<Instant>>>,
    }

    impl Stand {
        fn new(answer: Answer) -> Stand {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let waits = Arc::new(Mutex::new(Vec::new()));
            let noted = Arc::clone(&waits);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let noted = Arc::clone(&noted);
                    thread::spawn(move || serve(stream, answer, &noted));
                }
            });
            Stand { url, waits }
        }

        /// The requests of the watcher within `span` from the first.
        fn waits_within(&self, span: Duration) -> usize {
            let waits = self.waits.lock().unwrap_or_else(PoisonError::into_inner);
            let first = waits[0];
            waits.iter().filter(|at| **at - first < span).count()
        }

        fn first_wait(&self) -> bool {
            let waits = self.waits.lock().unwrap_or_else(PoisonError::into_inner);
            !waits.is_empty()
        }
    }

    fn serve(mut stream: TcpStream, answer: Answer, noted: &Mutex<Vec<Instant>>) {
        let mut head = Vec::new();
        let mut buffer = [0u8; 1024];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(n) => head.extend_from_slice(&buffer[..n]),
            }
        }
        let head = String::from_utf8_lossy(&head);
        let watching = head.lines().next().unwrap_or("").contains("&wait=");
        if watching {
            noted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Instant::now());
        }
        let (status, body) = match (watching, answer) {
            (_, Answer::Gone) => return,
            (true, Answer::Empty) => (200, changes(Vec::new())),
            (true, Answer::News) => (200, changes(vec![news()])),
            (false, _) => (500, "{}".to_owned()),
        };
        let reply = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(reply.as_bytes());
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

    /// A Base with an account at `stand`, watched with `wait`.
    fn watched(name: &str, stand: &Stand, wait: Duration) -> (App, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("core-app-unit-{}-watch-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
        let timing = SyncTiming {
            regular: Duration::from_secs(600),
            watch_wait: wait,
            ..SyncTiming::default()
        };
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
        (app, dir)
    }

    fn first_wait(stand: &Stand) {
        let start = Instant::now();
        while !stand.first_wait() {
            assert!(start.elapsed() < Duration::from_secs(10), "no request");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn the_watcher_gives_up_on_a_server_without_wait() {
        let stand = Stand::new(Answer::Empty);
        let (app, dir) = watched("gives-up", &stand, Duration::from_secs(5));
        first_wait(&stand);
        thread::sleep(Duration::from_secs(2));
        assert_eq!(stand.waits_within(Duration::from_secs(10)), 1);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn errors_back_off() {
        let stand = Stand::new(Answer::Gone);
        let (app, dir) = watched("errors", &stand, Duration::from_secs(5));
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
        let (app, dir) = watched("news", &stand, Duration::from_secs(5));
        first_wait(&stand);
        thread::sleep(Duration::from_secs(8));
        let asked = stand.waits_within(Duration::from_secs(8));
        assert!((1..=2).contains(&asked), "{asked}");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
