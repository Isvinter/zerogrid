//! The connections of the voice calls: puts the rules of `calls` to work.
//! It holds one connection for each device, hands the rules what devices say
//! and what time it is, and carries out what they decide.
//!
//! Deciding and putting messages into the queues of the connections happens
//! under one lock, which is never held across an `await`. So every device
//! gets its messages in the order in which they were decided on, however many
//! connections speak at once.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use core_sync::call::{EndReason, MAX_MESSAGE, ToServer};
use core_sync::chat::call_line_id;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};
use uuid::Uuid;

use crate::accounts::Accounts;
use crate::call_file::CallFile;
use crate::calls::{CallState, Effect, Member};
use crate::chats::CallLine;
use crate::http::{Log, blocking};
use crate::http_accounts::now_ms;
use crate::items::Items;
use crate::turn::Turn;
use crate::waiters::Waiters;
use crate::wake::Wakes;
use crate::wake::calls::{CallWake, CallWakes};

/// Connections at once. They do not count as connections of `http`.
const MAX_SOCKETS: usize = 200;
/// Messages waiting for one device; one more closes its connection.
const MAX_WAITING: usize = 256;
/// Bytes of a message to a device at most: a signal as long as a device may
/// send one, with room for what the server writes around the payload.
const MAX_TEXT: usize = MAX_MESSAGE + 256;
/// Lines of calls waiting to be written; more are dropped.
const MAX_LINES: usize = 1000;

/// The time limits that tests change.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    /// How often to look whether devices and accounts may still call.
    pub(crate) check_every: Duration,
    /// A connection without a message for this long is closed.
    pub(crate) silence: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            check_every: Duration::from_secs(10),
            silence: Duration::from_secs(30),
        }
    }
}

/// What the hub needs of the rest of the server.
pub(crate) struct Services {
    pub(crate) accounts: Arc<Accounts>,
    pub(crate) items: Arc<Items>,
    pub(crate) waiters: Waiters,
    pub(crate) wakes: Option<Arc<Wakes>>,
    /// Where calls that run wait for the next server.
    pub(crate) file: Arc<CallFile>,
    /// Where problems go.
    pub(crate) log: Log,
}

/// All calls with the connections of their devices.
pub(crate) struct CallHub {
    pub(crate) turn: Turn,
    services: Services,
    /// Wakes phones that are not connected; `None` without `[apple]`.
    phones: Option<CallWakes>,
    inner: Mutex<Inner>,
    /// Something happened that may change what is due next.
    changed: Notify,
    limits: watch::Sender<Limits>,
    places: Arc<Semaphore>,
    /// Taken by `start`.
    lines: Mutex<Option<mpsc::Receiver<CallLine>>>,
    /// Cancelled when the server stops.
    stop: CancellationToken,
}

struct Inner {
    state: CallState,
    connections: HashMap<Uuid, Connection>,
    /// The number of the last connection.
    last: u64,
    /// Where lines go to be written; `None` once the server stops.
    lines: Option<mpsc::Sender<CallLine>>,
}

/// The connection of a device. Dropping it closes the socket.
struct Connection {
    number: u64,
    queue: mpsc::Sender<String>,
    _open: DropGuard,
}

impl CallHub {
    pub(crate) fn new(turn: Turn, services: Services) -> CallHub {
        let (sender, lines) = mpsc::channel(MAX_LINES);
        CallHub {
            turn,
            phones: services.wakes.as_ref().map(|wakes| wakes.for_calls()),
            services,
            inner: Mutex::new(Inner {
                state: CallState::default(),
                connections: HashMap::new(),
                last: 0,
                lines: Some(sender),
            }),
            changed: Notify::new(),
            limits: watch::Sender::new(Limits::default()),
            places: Arc::new(Semaphore::new(MAX_SOCKETS)),
            lines: Mutex::new(Some(lines)),
            stop: CancellationToken::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Goes on with the calls of the server before this one and starts watching
    /// time and accounts, writing lines and waking phones, on the runtime of the
    /// caller. Once only, and before any connection is taken. What it returns
    /// ends after `close`, when the last line is written.
    pub(crate) fn start(self: &Arc<Self>) -> Option<JoinHandle<()>> {
        let lines = self
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        self.restore();
        if let Some(phones) = &self.phones {
            let hub = self.clone();
            phones.start(move |call| hub.lock().state.is_ringing(call));
        }
        let hub = self.clone();
        tokio::spawn(async move {
            tokio::select! {
                () = hub.stop.cancelled() => {}
                () = hub.watch_time() => {}
                () = hub.watch_accounts() => {}
            }
        });
        Some(tokio::spawn(write_lines(self.clone(), lines)))
    }

    fn restore(&self) {
        let now_ms = now_ms();
        match self.services.file.take(now_ms) {
            Ok(calls) => self.lock().state.restore(calls, Instant::now(), now_ms),
            Err(e) => self.problem(&format!("the running calls could not be read: {e}")),
        }
    }

    /// Closes all connections and takes no more. Calls that run go on with the
    /// next server, if it comes soon; those that ring are lost, without a line.
    pub(crate) fn close(&self) {
        self.stop.cancel();
        let now_ms = now_ms();
        let calls = {
            let mut inner = self.lock();
            // From here on no connection counts, so nothing changes any more.
            inner.lines = None;
            inner.connections.clear();
            inner.state.saved(Instant::now(), now_ms)
        };
        if let Err(e) = self.services.file.save(calls, now_ms) {
            self.problem(&format!("the running calls could not be kept: {e}"));
        }
    }

    /// Waits until no socket is open any more.
    pub(crate) async fn closed(&self) {
        let all = u32::try_from(MAX_SOCKETS).unwrap_or(u32::MAX);
        let _ = self.places.acquire_many(all).await;
    }

    pub(crate) fn limits(&self) -> Limits {
        *self.limits.borrow()
    }

    /// Other limits, for tests.
    pub(crate) fn set_limits(&self, limits: Limits) {
        self.limits.send_replace(limits);
    }

    /// A place for one more socket, free again once this is dropped.
    pub(crate) fn place(&self) -> Option<OwnedSemaphorePermit> {
        self.places.clone().try_acquire_owned().ok()
    }

    /// How many places are taken.
    pub(crate) fn sockets(&self) -> usize {
        MAX_SOCKETS - self.places.available_permits()
    }

    /// Takes in the connection of `who`, in place of an older one of the same
    /// device, which is closed. `None` if the server stops.
    pub(crate) fn join(self: &Arc<Self>, who: Member) -> Option<Seat> {
        let (sender, queue) = mpsc::channel(MAX_WAITING);
        let closed = CancellationToken::new();
        let mut inner = self.lock();
        inner.lines.as_ref()?;
        inner.last += 1;
        let number = inner.last;
        let connection = Connection {
            number,
            queue: sender,
            _open: closed.clone().drop_guard(),
        };
        inner.connections.insert(who.device, connection);
        let now = Instant::now();
        let effects = inner.state.connected(&who, now);
        self.carry_out(inner, effects, now);
        self.changed.notify_one();
        Some(Seat {
            hub: self.clone(),
            who,
            number,
            queue,
            closed,
        })
    }

    /// A device was signed out: it leaves its call and is disconnected.
    pub(crate) fn device_gone(&self, device: Uuid) {
        self.act(|inner, now| {
            let effects = inner.state.device_gone(device, now);
            inner.connections.remove(&device);
            effects
        });
    }

    /// Why nobody can call `to`, if so.
    pub(crate) async fn refusal(&self, to: Uuid) -> Option<EndReason> {
        let accounts = self.services.accounts.clone();
        match blocking(move || accounts.active_among(&[to])).await {
            Ok(active) if active.is_empty() => Some(EndReason::Unavailable),
            Ok(_) => None,
            Err(e) => {
                self.problem(&format!("an account could not be checked: {e}"));
                Some(EndReason::Failed)
            }
        }
    }

    /// Ends the calls of those among `devices` and `users` that are gone or
    /// disabled. If the database cannot tell, nothing ends.
    pub(crate) async fn check(&self, devices: Vec<Uuid>, users: Vec<Uuid>) {
        if devices.is_empty() && users.is_empty() {
            return;
        }
        let accounts = self.services.accounts.clone();
        let checked = blocking(move || {
            let alive = accounts.devices_alive(&devices)?;
            let active = accounts.active_among(&users)?;
            let gone = |all: Vec<Uuid>, left: &[Uuid]| -> Vec<Uuid> {
                all.into_iter().filter(|id| !left.contains(id)).collect()
            };
            Ok::<_, crate::accounts::AccountsError>((gone(devices, &alive), gone(users, &active)))
        });
        match checked.await {
            Ok((devices, users)) => {
                for device in devices {
                    self.device_gone(device);
                }
                for user in users {
                    self.act(|inner, now| inner.state.account_gone(user, now));
                }
            }
            Err(e) => self.problem(&format!("devices could not be checked: {e}")),
        }
    }

    /// Looks at everyone in `check` again and again.
    async fn watch_accounts(&self) {
        let mut limits = self.limits.subscribe();
        loop {
            let every = limits.borrow_and_update().check_every;
            tokio::select! {
                _ = limits.changed() => {}
                () = tokio::time::sleep(every) => {
                    let (devices, users) = {
                        let inner = self.lock();
                        let devices = inner.connections.keys().copied().collect();
                        (devices, inner.state.accounts())
                    };
                    self.check(devices, users).await;
                }
            }
        }
    }

    /// Does what is due when it is due.
    async fn watch_time(&self) {
        loop {
            let due = self.lock().state.next_due();
            let wait = async {
                match due {
                    Some(due) => tokio::time::sleep_until(due.into()).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = self.changed.notified() => {}
                () = wait => {
                    let mut inner = self.lock();
                    let now = Instant::now();
                    let effects = inner.state.tick(now);
                    self.carry_out(inner, effects, now);
                }
            }
        }
    }

    /// Lets `rule` decide and carries it out.
    fn act(&self, rule: impl FnOnce(&mut Inner, Instant) -> Vec<Effect>) {
        let mut inner = self.lock();
        let now = Instant::now();
        let effects = rule(&mut inner, now);
        self.carry_out(inner, effects, now);
        self.changed.notify_one();
    }

    /// Carries out `effects` in their order and gives up the lock. Nothing
    /// here waits: messages, lines and wake-ups are only queued, and problems
    /// are logged once others may go on.
    fn carry_out(&self, mut inner: MutexGuard<'_, Inner>, effects: Vec<Effect>, now: Instant) {
        let mut effects = VecDeque::from(effects);
        let mut lines_missing = 0;
        let mut wakes_missing = 0;
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::Send { device, message } => {
                    let Some(connection) = inner.connections.get(&device) else {
                        continue;
                    };
                    // As text, whose size is known. A signal was read and is
                    // written anew here, which makes some numbers longer:
                    // `1e15` becomes `1000000000000000.0`.
                    let text = serde_json::to_string(&message).unwrap_or_default();
                    if text.is_empty() || text.len() > MAX_TEXT {
                        continue;
                    }
                    if connection.queue.try_send(text).is_err() {
                        // It does not read. With one message missing, the
                        // later ones would be of no use.
                        inner.connections.remove(&device);
                        effects.extend(inner.state.disconnected(device, now));
                    }
                }
                Effect::Line(line) => {
                    let full = inner
                        .lines
                        .as_ref()
                        .is_some_and(|lines| lines.try_send(line).is_err());
                    lines_missing += usize::from(full);
                }
                Effect::Wake { call, user, not } => {
                    if let Some(phones) = &self.phones {
                        let queued = phones.wake(CallWake { call, user, not });
                        wakes_missing += usize::from(!queued);
                    }
                }
            }
        }
        drop(inner);
        if lines_missing > 0 {
            self.problem(&format!(
                "too many calls ended at once, {lines_missing} lines are missing"
            ));
        }
        if wakes_missing > 0 {
            self.problem(&format!(
                "too many wake-ups waiting, {wakes_missing} dropped"
            ));
        }
    }

    /// Writes the line of a call, then tells the two about it as about a
    /// message. Blocks.
    fn write_line(&self, line: &CallLine) {
        match self.services.items.add_call_line(line, now_ms()) {
            Ok(Some(touched)) => {
                self.services.waiters.wake(touched);
                if line.outcome.missed()
                    && let Some(wakes) = &self.services.wakes
                {
                    wakes.notify(vec![(line.callee, call_line_id(line.call))]);
                }
            }
            Ok(None) => {}
            Err(e) => self.problem(&format!("the line of a call was not written: {e}")),
        }
    }

    /// Logs a problem; `text` names nobody.
    fn problem(&self, text: &str) {
        self.services
            .log
            .write(format!("zerogrid-server: calls: {text}"));
    }
}

/// Writes the lines one after the other, until the hub is closed and all are
/// written.
async fn write_lines(hub: Arc<CallHub>, mut lines: mpsc::Receiver<CallLine>) {
    while let Some(line) = lines.recv().await {
        let writer = hub.clone();
        if let Err(e) = tokio::task::spawn_blocking(move || writer.write_line(&line)).await {
            hub.problem(&format!("the line of a call was not written: {e}"));
        }
    }
}

/// The connection of a device as its socket holds it. Dropping it takes the
/// device out, unless a newer connection has taken its place.
pub(crate) struct Seat {
    hub: Arc<CallHub>,
    who: Member,
    number: u64,
    queue: mpsc::Receiver<String>,
    closed: CancellationToken,
}

impl Seat {
    pub(crate) fn who(&self) -> &Member {
        &self.who
    }

    /// Cancelled when the socket is to be closed at once.
    pub(crate) fn closed(&self) -> CancellationToken {
        self.closed.clone()
    }

    /// The next message for the device; `None` when no more will come.
    pub(crate) async fn next(&mut self) -> Option<String> {
        self.queue.recv().await
    }

    /// The device says `message`. For a `Start`, `refused` is what `refusal`
    /// gave.
    pub(crate) fn say(&self, message: ToServer, refused: Option<EndReason>) {
        self.act(|state, now| state.handle(&self.who, message, refused, now, now_ms()));
    }

    /// `rule` applies only as long as this is the connection of the device.
    fn act(&self, rule: impl FnOnce(&mut CallState, Instant) -> Vec<Effect>) {
        self.hub.act(|inner, now| {
            if self.is_current(inner) {
                rule(&mut inner.state, now)
            } else {
                Vec::new()
            }
        });
    }

    fn is_current(&self, inner: &Inner) -> bool {
        inner
            .connections
            .get(&self.who.device)
            .is_some_and(|connection| connection.number == self.number)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.hub.act(|inner, now| {
            if self.is_current(inner) {
                inner.connections.remove(&self.who.device);
                inner.state.disconnected(self.who.device, now)
            } else {
                Vec::new()
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;
    use crate::config::Calls;
    use crate::db::Db;

    fn hub() -> (tempfile::TempDir, Arc<CallHub>) {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("turn-secret");
        std::fs::write(&secret, "0123456789abcdef0123456789abcdef").unwrap();
        let turn = Turn::load(&Calls {
            turn_url: "turn:192.0.2.1".into(),
            turn_secret_file: secret,
        });
        let db = Db::open(dir.path()).unwrap();
        let services = Services {
            accounts: Arc::new(Accounts::new(db.clone())),
            items: Arc::new(Items::new(db)),
            waiters: Waiters::default(),
            wakes: None,
            file: Arc::new(CallFile::new(dir.path())),
            log: Log::Memory(Arc::default()),
        };
        (dir, Arc::new(CallHub::new(turn.unwrap(), services)))
    }

    /// Device `n` of account `n`.
    fn member(n: u128) -> Member {
        Member {
            user: Uuid::from_u128(n),
            name: "Kim".into(),
            device: Uuid::from_u128(n),
        }
    }

    fn talking(a: &Seat, b: &Seat) -> Uuid {
        let call = Uuid::from_u128(7);
        let to = b.who.user;
        a.say(ToServer::Start { call, to }, None);
        b.say(ToServer::Accept { call }, None);
        call
    }

    #[test]
    fn who_does_not_read_is_disconnected() {
        let (_dir, hub) = hub();
        let (a, mut b) = (hub.join(member(1)).unwrap(), hub.join(member(2)).unwrap());
        let call = talking(&a, &b);
        // `Welcome`, `Incoming` and `Accepted` wait already.
        for n in 0..MAX_WAITING - 3 {
            let payload = json!(n);
            a.say(ToServer::Signal { call, payload }, None);
        }
        assert!(!b.closed.is_cancelled());
        let payload = json!("one too many");
        a.say(ToServer::Signal { call, payload }, None);
        assert!(b.closed.is_cancelled() && !a.closed.is_cancelled());
        // Nothing comes after the gap, also when there is room again.
        while b.queue.try_recv().is_ok() {}
        let payload = json!("late");
        a.say(ToServer::Signal { call, payload }, None);
        assert!(b.queue.try_recv().is_err());
        // The call waits for the device to come back.
        let back = hub.join(member(2)).unwrap();
        drop(b);
        back.say(ToServer::Resume { call }, None);
        assert_eq!(hub.lock().connections.len(), 2);
        assert_eq!(hub.lock().state.accounts().len(), 2);
    }

    #[test]
    fn a_signal_that_grows_too_long_is_dropped() {
        let (_dir, hub) = hub();
        let (a, mut b) = (hub.join(member(1)).unwrap(), hub.join(member(2)).unwrap());
        let call = talking(&a, &b);
        while b.queue.try_recv().is_ok() {}
        let signal = |payload: &str| {
            let text = format!(r#"{{"type":"signal","call":"{call}","payload":{payload}}}"#);
            assert!(text.len() <= MAX_MESSAGE);
            serde_json::from_str::<ToServer>(&text).unwrap()
        };
        // Below the limit as it came in, far above it as it would go out.
        let numbers = vec!["1e15"; 13_000].join(",");
        a.say(signal(&format!("[{numbers}]")), None);
        assert!(b.queue.try_recv().is_err());
        // One that is as long as may be goes through, and so does the call.
        let frame = format!(r#"{{"type":"signal","call":"{call}","payload":""}}"#).len();
        let longest = format!("\"{}\"", "x".repeat(MAX_MESSAGE - frame));
        a.say(signal(&longest), None);
        assert_eq!(b.queue.try_recv().unwrap().len(), MAX_MESSAGE);
        assert!(!b.closed.is_cancelled());
    }

    #[test]
    fn a_replaced_connection_says_nothing_more() {
        let (_dir, hub) = hub();
        let (old, b) = (hub.join(member(1)).unwrap(), hub.join(member(2)).unwrap());
        let call = talking(&old, &b);
        let _new = hub.join(member(1)).unwrap();
        assert!(old.closed.is_cancelled());
        old.say(ToServer::Hangup { call }, None);
        drop(old);
        assert_eq!(hub.lock().state.accounts().len(), 2);
        assert_eq!(hub.lock().connections.len(), 2);
    }

    #[test]
    fn nobody_joins_a_server_that_stops() {
        let (_dir, hub) = hub();
        let seat = hub.join(member(1)).unwrap();
        hub.close();
        assert!(seat.closed.is_cancelled());
        assert!(hub.join(member(2)).is_none());
    }
}
