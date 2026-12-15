//! Waking a phone through Apple's push service. A new message is handed to
//! `Wakes::notify`, which only queues it: the request that stored the
//! message never waits for Apple and never fails because of it. A task of
//! its own notes a random number per message and recipient and asks Apple,
//! a few at a time, to wake each registered device of the recipient.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::config::Config;
use crate::http::Log;
use crate::http_accounts::now_ms;

pub(crate) mod apns;
pub(crate) mod store;

use apns::{Apns, Sent, Signer, Target};
use store::WakeStore;

/// Messages waiting to be woken for at most; more are dropped.
const QUEUE: usize = 1000;
/// Requests to Apple at once, so that one that hangs holds up no other.
const AT_ONCE: usize = 8;
/// The pauses before the second, third and fourth try when Apple is busy
/// or out of reach.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(240),
];
/// A refusal by Apple, such as of a wrong key, is logged once in this time;
/// so is a wake-up given up after the last try, with a timer of its own.
const LOG_EVERY: Duration = Duration::from_secs(3600);

/// The way to Apple if `[apple]` is set. Loads the key, so a missing or
/// unreadable one stops the start instead of the first wake-up.
pub(crate) fn open(config: &Config) -> io::Result<Option<Apns>> {
    let Some(apple) = &config.apple else {
        return Ok(None);
    };
    Apns::new(apple, Signer::load(apple)?).map(Some)
}

/// The queue of wake-ups and what sends them.
pub(crate) struct Wakes {
    queue: mpsc::Sender<(Uuid, Uuid)>,
    /// Taken by `start`.
    waiting: Mutex<Option<mpsc::Receiver<(Uuid, Uuid)>>>,
    shared: Arc<Shared>,
}

struct Shared {
    apns: Apns,
    store: Arc<WakeStore>,
    retries: Mutex<[Duration; 3]>,
    permits: Arc<Semaphore>,
    /// Cancelled when the server stops: waiting tries end at once.
    stop: CancellationToken,
    /// Where the problems with Apple go.
    log: Log,
    last_refused: Mutex<Option<Instant>>,
    last_given_up: Mutex<Option<Instant>>,
}

impl Wakes {
    pub(crate) fn new(apns: Apns, store: Arc<WakeStore>, log: Log) -> Wakes {
        let (queue, waiting) = mpsc::channel(QUEUE);
        Wakes {
            queue,
            waiting: Mutex::new(Some(waiting)),
            shared: Arc::new(Shared {
                apns,
                store,
                retries: Mutex::new(RETRIES),
                permits: Arc::new(Semaphore::new(AT_ONCE)),
                stop: CancellationToken::new(),
                log,
                last_refused: Mutex::new(None),
                last_given_up: Mutex::new(None),
            }),
        }
    }

    /// The app id Apple wakes.
    pub(crate) fn topic(&self) -> &str {
        self.shared.apns.topic()
    }

    pub(crate) fn store(&self) -> Arc<WakeStore> {
        self.shared.store.clone()
    }

    /// Queues a wake-up for each recipient and message; returns at once.
    /// When the queue is full, the rest is dropped with one log line: the
    /// messages themselves are stored already.
    pub(crate) fn notify(&self, new: Vec<(Uuid, Uuid)>) {
        let mut dropped = 0;
        for wake in new {
            match self.queue.try_send(wake) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => dropped += 1,
                // The server stops.
                Err(mpsc::error::TrySendError::Closed(_)) => return,
            }
        }
        if dropped > 0 {
            eprintln!("zerogrid-server: too many wake-ups waiting, {dropped} dropped");
        }
    }

    /// Starts sending, on the runtime of the caller. Once only.
    pub(crate) fn start(&self) {
        let waiting = self
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(waiting) = waiting {
            tokio::spawn(work(self.shared.clone(), waiting));
        }
    }

    /// Stops sending; tries in flight or waiting for their turn end now.
    pub(crate) fn close(&self) {
        self.shared.stop.cancel();
    }

    /// Other pauses between tries, for tests.
    pub(crate) fn set_retries(&self, pauses: [Duration; 3]) {
        *self
            .shared
            .retries
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = pauses;
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Takes the queued wake-ups one by one until the server stops.
async fn work(shared: Arc<Shared>, mut waiting: mpsc::Receiver<(Uuid, Uuid)>) {
    loop {
        let next = tokio::select! {
            () = shared.stop.cancelled() => return,
            next = waiting.recv() => next,
        };
        let Some((user, item)) = next else { return };
        // Random, so that it tells Apple nothing of the message.
        let mut wake = [0u8; 16];
        if getrandom::fill(&mut wake).is_err() {
            eprintln!("zerogrid-server: no random number for a wake-up");
            continue;
        }
        let store = shared.store.clone();
        let noted =
            tokio::task::spawn_blocking(move || store.new_wake(user, item, &wake, now_ms()));
        let targets = match noted.await {
            Ok(Ok(targets)) => targets,
            Ok(Err(e)) => {
                eprintln!("zerogrid-server: wake-up failed: {e}");
                continue;
            }
            Err(e) => {
                eprintln!("zerogrid-server: wake-up failed: {e}");
                continue;
            }
        };
        let wake = hex(&wake);
        for (device, target) in targets {
            // Waits while eight requests are on their way: the queue holds the rest.
            let permit = tokio::select! {
                () = shared.stop.cancelled() => return,
                permit = shared.permits.clone().acquire_owned() => permit,
            };
            let Ok(permit) = permit else { return };
            let shared = shared.clone();
            let wake = wake.clone();
            tokio::spawn(async move {
                let stop = shared.stop.clone();
                tokio::select! {
                    () = stop.cancelled() => {}
                    () = wake_one(&shared, device, &target, &wake, permit) => {}
                }
            });
        }
    }
}

/// Asks Apple to wake one device, again after each pause while Apple is
/// busy or out of reach. Holds a permit only while a request is on its way.
/// What goes wrong is logged without the device token.
async fn wake_one(
    shared: &Shared,
    device: Uuid,
    target: &Target,
    wake: &str,
    permit: OwnedSemaphorePermit,
) {
    let mut permit = Some(permit);
    let pauses = *shared
        .retries
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let tries = pauses.len() + 1;
    let mut last = String::new();
    for pause in [None].into_iter().chain(pauses.map(Some)) {
        if let Some(pause) = pause {
            drop(permit.take());
            tokio::time::sleep(pause).await;
            let Ok(again) = shared.permits.clone().acquire_owned().await else {
                return;
            };
            permit = Some(again);
        }
        if !still_registered(shared, device, target).await {
            return;
        }
        let now_s = now_ms() / 1000;
        match shared.apns.send(target, wake, now_s).await {
            Sent::Done => return,
            Sent::Gone(reason) => {
                shared.log.write(format!(
                    "zerogrid-server: Apple no longer knows a device: {reason}; \
                     its registration is forgotten"
                ));
                forget(shared, device, target).await;
                return;
            }
            Sent::Refused(reason) => {
                shared.log_once(&shared.last_refused, || {
                    format!("zerogrid-server: Apple refused a wake-up: {reason}")
                });
                return;
            }
            Sent::Later(reason) => last = reason,
        }
    }
    shared.log_once(&shared.last_given_up, || {
        format!("zerogrid-server: a wake-up was given up after {tries} tries: {last}")
    });
}

/// Whether the device may still be woken with this token; `false` also
/// when the database cannot tell.
async fn still_registered(shared: &Shared, device: Uuid, target: &Target) -> bool {
    let store = shared.store.clone();
    let token = target.token.clone();
    let found = tokio::task::spawn_blocking(move || store.still_registered(device, &token));
    match found.await {
        Ok(Ok(found)) => found,
        Ok(Err(e)) => {
            eprintln!("zerogrid-server: wake-up failed: {e}");
            false
        }
        Err(e) => {
            eprintln!("zerogrid-server: wake-up failed: {e}");
            false
        }
    }
}

/// Forgets the device's token, unless it registered a new one meanwhile.
async fn forget(shared: &Shared, device: Uuid, target: &Target) {
    let store = shared.store.clone();
    let token = target.token.clone();
    match tokio::task::spawn_blocking(move || store.forget(device, &token)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => eprintln!("zerogrid-server: forgetting a device failed: {e}"),
        Err(e) => eprintln!("zerogrid-server: forgetting a device failed: {e}"),
    }
}

impl Shared {
    /// Logs the line of `make` unless `timer` saw one within the hour. The
    /// reasons in it hold no token and no key.
    fn log_once(&self, timer: &Mutex<Option<Instant>>, make: impl FnOnce() -> String) {
        let mut last = timer.lock().unwrap_or_else(PoisonError::into_inner);
        if last.is_none_or(|at| at.elapsed() >= LOG_EVERY) {
            *last = Some(Instant::now());
            self.log.write(make());
        }
    }
}
