//! The thread that runs the rounds of one app by itself: when it is asked (a
//! local change, "Jetzt abgleichen", the app coming to the foreground, a
//! change of who is signed in), five minutes after the last round, and again
//! after a failure, in growing steps.
//!
//! A round moves its entries first and its files after that, which may take
//! long. If another round is due meanwhile, the running one makes way between
//! two files ([`Runner::round_due`]), but not before a file went through and
//! `SyncTiming::files_first` is over: so messages go on during a long
//! transfer, and the transfer does too. Such a round went well.
//!
//! # Locks
//!
//! In the only order they may be taken, each only after those above it:
//!
//! 1. `Shared::flight_files` (as everywhere, before `inner`).
//! 2. `Shared::inner`, the lock of the app.
//! 3. `Runner::state`, always last. It may be taken while `inner` is held
//!    (the scope changes under `inner` and cancels the round here), never the
//!    other way round: while `state` is held, no other lock is taken, no
//!    listener is called, and nothing waits but on `Runner::changed`, which
//!    releases `state` meanwhile.
//!
//! A round holds none of them across a request to the server: its store takes
//! `inner` for each short call, the runner takes `state` only before and
//! after the round, and the listener is called with nothing held. Whoever
//! waits for a round to end (`hold`, `wait_cancelled`, `close`) holds no lock
//! but `state` while waiting on `changed`, never `inner`, waits at most
//! `SyncTiming::cancel_wait`, and does not wait at all on the runner's own
//! thread: a listener may call back into the app.
//!
//! The watcher (`watch.rs`) is a second thread, started with the first: it
//! takes `inner` for short reads and `state` only to wait on `changed`, and
//! holds neither, nor the app, across its request to the server.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::{self, JoinHandle, ThreadId};
use std::time::{Duration, Instant};

use core_storage::Scope;
use uuid::Uuid;

use super::status::{SyncPhase, SyncProblem};
use crate::app::Shared;

/// How long the runner waits for what; shorter ones only in tests.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncTiming {
    /// After the end of the last round.
    pub regular: Duration,
    /// After the first failure; doubled after each further one.
    pub retry_first: Duration,
    pub retry_max: Duration,
    /// After the last local change.
    pub after_change: Duration,
    /// How long a cancelled round may take to end before the caller goes on.
    pub cancel_wait: Duration,
    /// How long a round moves files at least before it makes way for another
    /// one that was asked for. Each file that arrives at the server asks for
    /// one through the watcher; this keeps many small files from doing so.
    pub files_first: Duration,
    /// The listener hears of a running round at most this often.
    pub progress_every: Duration,
    /// How long the watcher asks the server to hold its request for
    /// something new (see `watch.rs`); zero switches the watcher off.
    pub watch_wait: Duration,
    /// The watcher's first pause after an error; doubled after each further one.
    pub watch_retry_first: Duration,
    pub watch_retry_max: Duration,
}

impl Default for SyncTiming {
    fn default() -> Self {
        SyncTiming {
            regular: Duration::from_secs(60),
            retry_first: Duration::from_secs(30),
            retry_max: Duration::from_secs(15 * 60),
            after_change: Duration::from_secs(3),
            cancel_wait: Duration::from_secs(5),
            files_first: Duration::from_secs(1),
            progress_every: Duration::from_millis(500),
            watch_wait: Duration::from_secs(25),
            watch_retry_first: Duration::from_secs(5),
            watch_retry_max: Duration::from_secs(5 * 60),
        }
    }
}

/// What follows a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Then {
    /// It went well: the next one in `regular`, failures count from the start.
    Done,
    /// The next one in `regular`.
    Again,
    /// The next one after the waiting time of failures, which grows.
    Retry,
    /// None by itself until asked.
    Wait,
}

/// How a round ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Outcome {
    pub(super) phase: SyncPhase,
    pub(super) problem: Option<SyncProblem>,
    /// `None`: as before.
    pub(super) held_back: Option<u64>,
    pub(super) then: Then,
    /// The tours it took, for the listener.
    pub(super) tours: Vec<Uuid>,
    /// The routes it took, for the listener.
    pub(super) routes: Vec<Uuid>,
    /// Whether it took gear, packing modules or packing lists, for the listener.
    pub(super) pack: bool,
    /// Whether it took the body data, for the listener.
    pub(super) body: bool,
    /// The conversations whose messages or read marks it took, for the
    /// listener; `Some` also with none, if it changed the contacts.
    pub(super) messages: Option<Vec<Uuid>>,
}

/// What the listener is told after a round of `owner`.
struct Told {
    owner: Option<Uuid>,
    tours: Vec<Uuid>,
    routes: Vec<Uuid>,
    pack: bool,
    body: bool,
    messages: Option<Vec<Uuid>>,
}

impl Outcome {
    pub(super) fn new(phase: SyncPhase, problem: Option<SyncProblem>, then: Then) -> Outcome {
        Outcome {
            phase,
            problem,
            held_back: None,
            then,
            tours: Vec::new(),
            routes: Vec::new(),
            pack: false,
            body: false,
            messages: None,
        }
    }
}

/// The round that runs.
struct Round {
    /// Whose; `None` until the round has read who is signed in.
    user: Option<Uuid>,
    /// Who was signed in when it started, as `State::owner`.
    owner: Option<Uuid>,
    cancel: Arc<AtomicBool>,
    /// Counted from 1, see `State::started`.
    number: u64,
}

impl Round {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

struct State {
    thread: Option<JoinHandle<()>>,
    thread_id: Option<ThreadId>,
    /// The thread has left its loop.
    exited: bool,
    closed: bool,
    /// Tests: no round starts by itself.
    manual: bool,
    /// While above 0, no round starts.
    holds: u32,
    /// Trail: the app is in the foreground. Base: always.
    foreground: bool,
    /// The connection is free of charge.
    unmetered: bool,
    /// A round was asked for, at this time.
    due: Option<Instant>,
    retry_at: Option<Instant>,
    retry_delay: Duration,
    regular_at: Option<Instant>,
    /// No round by itself until asked (the account is disabled).
    stalled: bool,
    /// Who is signed in, as told by `scope_changed`.
    owner: Option<Uuid>,
    running: Option<Round>,
    phase: SyncPhase,
    problem: Option<SyncProblem>,
    held_back: u64,
    /// What the listener heard last.
    told: Option<(SyncPhase, Option<SyncProblem>)>,
    timing: SyncTiming,
    /// Server points files this device refused for a track, keeping its own,
    /// and asked a near round for: each pair asks once. In memory only.
    refused: HashSet<(Uuid, [u8; 32])>,
    /// The watcher's thread was started.
    watcher: bool,
    /// Counts the changes that end what the watcher is waiting for: a
    /// request open across one of them is discarded.
    watch_epoch: u64,
    /// The number of the last round begun.
    started: u64,
    /// The number of the last round whose entries went both ways, or that
    /// ended before.
    served: u64,
}

impl State {
    fn on_runner_thread(&self) -> bool {
        self.thread_id == Some(thread::current().id())
    }

    /// When the next round is due; `None` while none may start.
    fn next_at(&self) -> Option<Instant> {
        if self.holds > 0 || self.manual || !self.foreground {
            return None;
        }
        let regular = self.regular_at.filter(|_| !self.stalled);
        [self.due, self.retry_at, regular]
            .into_iter()
            .flatten()
            .min()
    }

    fn cancel_running(&self) {
        if let Some(round) = &self.running {
            round.cancel();
        }
    }

    fn ask(&mut self, at: Instant) {
        self.due = Some(self.due.map_or(at, |due| due.min(at)));
        self.stalled = false;
    }

    fn reset_retry(&mut self) {
        self.retry_delay = self.timing.retry_first;
        self.retry_at = None;
    }

    /// The account the watcher may wait for now, if any.
    fn watchable(&self) -> Option<Uuid> {
        if self.closed
            || self.manual
            || self.holds > 0
            || !self.foreground
            || self.timing.watch_wait.is_zero()
        {
            return None;
        }
        self.owner
    }

    /// Whether what `turn` waits for still counts.
    fn watch_holds(&self, turn: &Turn) -> bool {
        self.watch_epoch == turn.epoch && self.watchable() == Some(turn.owner)
    }
}

/// One wait of the watcher: for whom, and as of which change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Turn {
    pub(super) owner: Uuid,
    pub(super) epoch: u64,
    /// The watcher's timing, as of this turn.
    pub(super) timing: SyncTiming,
}

/// Until when the watcher does not wait again: unless one of the changes
/// counted by `State::watch_epoch` comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NotBefore {
    pub(super) at: Instant,
    pub(super) epoch: u64,
}

/// Runs the rounds of one app on a thread of its own, started at the first
/// request and ended by `close`.
pub(crate) struct Runner {
    shared: Weak<Shared>,
    gate: Arc<Gate>,
}

/// The state of the runner and the news of its changes; the watcher holds
/// it and nothing else of the app while it waits.
pub(super) struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}

impl Gate {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // --- the watcher's side --------------------------------------------------

    /// Waits until the watcher may wait for an account, and not before
    /// `not_before` unless something changed since; `None` once closed.
    pub(super) fn next_watch(&self, not_before: Option<NotBefore>) -> Option<Turn> {
        let mut state = self.state();
        loop {
            if state.closed {
                return None;
            }
            let now = Instant::now();
            let held = not_before.filter(|n| n.epoch == state.watch_epoch && n.at > now);
            state = match (state.watchable(), held) {
                (Some(owner), None) => {
                    return Some(Turn {
                        owner,
                        epoch: state.watch_epoch,
                        timing: state.timing,
                    });
                }
                (Some(_), Some(held)) => {
                    let waited = self.changed.wait_timeout(state, held.at - now);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                (None, _) => {
                    let waited = self.changed.wait(state);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
    }

    /// Whether the answer to `turn` still counts: no account was opened or
    /// signed out, the app was not paused or closed meanwhile.
    pub(super) fn watch_holds(&self, turn: &Turn) -> bool {
        self.state().watch_holds(turn)
    }

    /// Asks for a round now and waits until the entries of one begun after
    /// this call went both ways or it ended, or until `turn` no longer holds.
    /// The files of that round are not waited for: what arrives meanwhile is
    /// to be noticed. It waits at most `max`, not counting the time an older
    /// round takes for the file it is at. Call with no lock held.
    pub(super) fn ask_and_wait(&self, turn: &Turn, max: Duration) {
        let mut state = self.state();
        let begun = state.started;
        // The runner's thread runs: it was started with the watcher's.
        state.ask(Instant::now());
        self.changed.notify_all();
        let mut until = None;
        while state.served <= begun && state.watch_holds(turn) {
            let older = state.running.as_ref().is_some_and(|r| r.number <= begun);
            if older {
                let waited = self.changed.wait(state);
                state = waited.unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            let now = Instant::now();
            let until = *until.get_or_insert(now + max);
            if until <= now {
                return;
            }
            let waited = self.changed.wait_timeout(state, until - now);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// Keeps rounds from starting while it lives, see [`Runner::hold`].
pub(crate) struct Hold<'a> {
    runner: &'a Runner,
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        let mut state = self.runner.state();
        state.holds = state.holds.saturating_sub(1);
        // The status may have changed meanwhile.
        state.ask(Instant::now());
        self.runner.wake(state);
    }
}

impl Runner {
    pub(crate) fn new(shared: Weak<Shared>) -> Runner {
        let timing = SyncTiming::default();
        let gate = Gate {
            state: Mutex::new(State {
                thread: None,
                thread_id: None,
                exited: false,
                closed: false,
                manual: false,
                holds: 0,
                foreground: true,
                unmetered: true,
                due: None,
                retry_at: None,
                retry_delay: timing.retry_first,
                regular_at: None,
                stalled: false,
                owner: None,
                running: None,
                phase: SyncPhase::Off,
                problem: None,
                held_back: 0,
                told: None,
                timing,
                refused: HashSet::new(),
                watcher: false,
                watch_epoch: 0,
                started: 0,
                served: 0,
            }),
            changed: Condvar::new(),
        };
        Runner {
            shared,
            gate: Arc::new(gate),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.gate.state()
    }

    /// Starts the thread if need be and tells it that something changed.
    fn wake(&self, mut state: MutexGuard<'_, State>) {
        self.start(&mut state);
        drop(state);
        self.gate.changed.notify_all();
    }

    fn start(&self, state: &mut State) {
        if state.closed || state.thread.is_some() {
            return;
        }
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        let spawned = thread::Builder::new()
            .name("sync".to_owned())
            .spawn(move || run(shared));
        // Without a thread, nothing is synchronised; everything else works.
        if let Ok(handle) = spawned {
            state.thread_id = Some(handle.thread().id());
            state.thread = Some(handle);
        }
        if !state.watcher {
            // It holds the app only while it does not wait for the server;
            // nobody waits for its end. Without it, the rounds still come.
            let shared = self.shared.clone();
            let gate = Arc::clone(&self.gate);
            let spawned = thread::Builder::new()
                .name("sync-watch".to_owned())
                .spawn(move || super::watch::run(&shared, &gate));
            state.watcher = spawned.is_ok();
        }
    }

    // --- what asks for a round -------------------------------------------

    /// Something of the open account changed here: a round soon after the
    /// last such change.
    pub(crate) fn local_change(&self) {
        let mut state = self.state();
        let now = Instant::now();
        let soon = now + state.timing.after_change;
        // One asked for now stays; one asked for after an earlier change moves.
        state.due = Some(match state.due {
            Some(due) if due <= now => due,
            _ => soon,
        });
        state.stalled = false;
        self.wake(state);
    }

    /// A round as soon as possible.
    pub(crate) fn ask_now(&self) {
        let mut state = self.state();
        state.ask(Instant::now());
        self.wake(state);
    }

    /// "Jetzt abgleichen": as soon as possible, failures count from the start.
    pub(crate) fn sync_now(&self) {
        let mut state = self.state();
        state.reset_retry();
        state.ask(Instant::now());
        self.wake(state);
    }

    /// The scope of the app changed to `scope`; called with `inner` held. A
    /// round of another account is cancelled; the caller waits for it with
    /// [`Runner::wait_cancelled`] once `inner` is free.
    pub(crate) fn scope_changed(&self, scope: Scope) {
        let owner = match scope {
            Scope::Owner(user) => Some(user),
            Scope::Unowned | Scope::Nobody => None,
        };
        let mut state = self.state();
        if let Some(round) = &state.running
            && (round.user.is_none() || round.user != owner)
        {
            round.cancel();
        }
        if state.owner != owner {
            // What the last account's rounds left is not the new one's.
            state.owner = owner;
            state.phase = SyncPhase::Off;
            state.problem = None;
            state.held_back = 0;
            state.told = None;
            state.refused.clear();
        }
        state.watch_epoch += 1;
        state.reset_retry();
        state.ask(Instant::now());
        self.wake(state);
    }

    pub(crate) fn resume(&self) {
        let mut state = self.state();
        state.foreground = true;
        state.watch_epoch += 1;
        state.ask(Instant::now());
        self.wake(state);
    }

    pub(crate) fn pause(&self) {
        let mut state = self.state();
        state.foreground = false;
        state.watch_epoch += 1;
        state.cancel_running();
        drop(state);
        self.gate.changed.notify_all();
    }

    /// Base syncs whenever it runs; the phones only in the foreground.
    pub(crate) fn set_always_foreground(&self, always: bool) {
        let mut state = self.state();
        state.foreground = always;
        state.watch_epoch += 1;
        drop(state);
        self.gate.changed.notify_all();
    }

    pub(crate) fn set_unmetered(&self, unmetered: bool) {
        let mut state = self.state();
        let freed = unmetered && !state.unmetered;
        state.unmetered = unmetered;
        if freed {
            // Photos and voice notes may go now.
            state.ask(Instant::now());
        }
        self.wake(state);
    }

    // --- waiting for a round ---------------------------------------------

    /// Keeps rounds from starting until the guard is dropped, cancels the
    /// running one and waits for its end, at most `cancel_wait`. Call with no
    /// lock held.
    pub(crate) fn hold(&self) -> Hold<'_> {
        let mut state = self.state();
        state.holds += 1;
        // The access may change meanwhile (sign-out, removal): what the
        // watcher waits for no longer counts.
        state.watch_epoch += 1;
        state.cancel_running();
        self.wait_while(state, |state| state.running.is_some());
        Hold { runner: self }
    }

    /// Waits for a cancelled round to end, at most `cancel_wait`. Call with no
    /// lock held.
    pub(crate) fn wait_cancelled(&self) {
        let state = self.state();
        self.wait_while(state, |state| {
            state.running.as_ref().is_some_and(Round::cancelled)
        });
    }

    fn wait_while(&self, state: MutexGuard<'_, State>, busy: impl Fn(&State) -> bool) {
        // The round would wait for its own end.
        if state.on_runner_thread() {
            return;
        }
        let wait = state.timing.cancel_wait;
        let waited = self
            .gate
            .changed
            .wait_timeout_while(state, wait, |state| busy(state));
        drop(waited);
    }

    /// Ends the thread: cancels the round and waits for the thread, at most
    /// `cancel_wait`; after that it ends by itself, without waiting.
    pub(crate) fn close(&self) {
        let handle = {
            let mut state = self.state();
            state.closed = true;
            state.cancel_running();
            self.gate.changed.notify_all();
            if state.on_runner_thread() {
                return;
            }
            let wait = state.timing.cancel_wait;
            let waited = self
                .gate
                .changed
                .wait_timeout_while(state, wait, |state| state.thread.is_some() && !state.exited);
            let (mut state, _) = waited.unwrap_or_else(PoisonError::into_inner);
            let handle = state.thread.take();
            // Not done yet: it goes on alone and ends after its round.
            handle.filter(|_| state.exited)
        };
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    // --- the round's side --------------------------------------------------

    /// Waits until a round is due; `None` once closed.
    fn next_round(&self) -> Option<(Arc<AtomicBool>, bool)> {
        let mut state = self.state();
        loop {
            if state.closed {
                state.exited = true;
                drop(state);
                self.gate.changed.notify_all();
                return None;
            }
            let now = Instant::now();
            state = match state.next_at() {
                Some(at) if at <= now => break,
                Some(at) => {
                    let waited = self.gate.changed.wait_timeout(state, at - now);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                None => {
                    let waited = self.gate.changed.wait(state);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
        state.due = None;
        state.retry_at = None;
        state.regular_at = None;
        let cancel = Arc::new(AtomicBool::new(false));
        state.started += 1;
        state.running = Some(Round {
            user: None,
            owner: state.owner,
            cancel: Arc::clone(&cancel),
            number: state.started,
        });
        Some((cancel, state.unmetered))
    }

    /// The running round is `user`'s. If the scope changed since the round
    /// read it, the round was cancelled already.
    pub(super) fn round_of(&self, user: Uuid) {
        if let Some(round) = &mut self.state().running {
            round.user = Some(user);
        }
    }

    /// Shows the running round, if it is still the one of who is signed in;
    /// returns whether it is. If not, the round ends without doing anything:
    /// its phase would be shown for another account.
    pub(super) fn set_running(&self) -> bool {
        let mut state = self.state();
        let open = state
            .running
            .as_ref()
            .is_some_and(|round| round.owner == state.owner && !round.cancelled());
        if open {
            state.phase = SyncPhase::Running;
        }
        open
    }

    /// The entries of the running round went both ways; its files follow.
    pub(super) fn entries_done(&self) {
        let mut state = self.state();
        if let Some(number) = state.running.as_ref().map(|round| round.number) {
            state.served = number;
        }
        drop(state);
        self.gate.changed.notify_all();
    }

    /// Whether the next round would start at once if the running one ended.
    pub(super) fn round_due(&self) -> bool {
        let state = self.state();
        state.next_at().is_some_and(|at| at <= Instant::now())
    }

    /// Takes in how the round ended; returns whose round it was, the tours
    /// and routes it took, whether it took gear, packing modules or lists,
    /// and the conversations it took. `None`: another account was signed in
    /// meanwhile, and the outcome is dropped.
    fn finish(&self, outcome: Outcome) -> Option<Told> {
        let mut state = self.state();
        let round = state.running.take();
        if let Some(round) = &round {
            state.served = round.number;
        }
        let owner = round.and_then(|round| round.owner);
        if owner != state.owner {
            drop(state);
            self.gate.changed.notify_all();
            return None;
        }
        state.phase = outcome.phase;
        state.problem = outcome.problem;
        if let Some(held_back) = outcome.held_back {
            state.held_back = held_back;
        }
        let now = Instant::now();
        let regular = now + state.timing.regular;
        match outcome.then {
            Then::Done => {
                state.reset_retry();
                state.regular_at = Some(regular);
            }
            Then::Again => state.regular_at = Some(regular),
            Then::Retry => {
                state.retry_at = Some(now + state.retry_delay);
                state.retry_delay = (state.retry_delay * 2).min(state.timing.retry_max);
            }
            Then::Wait => {
                state.stalled = true;
                state.regular_at = None;
            }
        }
        drop(state);
        self.gate.changed.notify_all();
        Some(Told {
            owner,
            tours: outcome.tours,
            routes: outcome.routes,
            pack: outcome.pack,
            body: outcome.body,
            messages: outcome.messages,
        })
    }

    /// Whether `owner` is still the one signed in.
    pub(super) fn is_open(&self, owner: Option<Uuid>) -> bool {
        self.state().owner == owner
    }

    /// Phase, problem and photos waiting for Wi-Fi, as the runner keeps them.
    pub(super) fn snapshot(&self) -> (SyncPhase, Option<SyncProblem>, u64) {
        let state = self.state();
        (state.phase, state.problem, state.held_back)
    }

    /// Notes what the listener is told; returns whether that changed.
    pub(super) fn told(&self, phase: SyncPhase, problem: Option<SyncProblem>) -> bool {
        let mut state = self.state();
        let now = Some((phase, problem));
        let changed = state.told != now;
        state.told = now;
        changed
    }

    pub(super) fn timing(&self) -> SyncTiming {
        self.state().timing
    }

    // --- tests --------------------------------------------------------------

    pub(super) fn set_manual(&self, manual: bool) {
        let mut state = self.state();
        state.manual = manual;
        state.watch_epoch += 1;
        self.wake(state);
    }

    /// This device refused the server's points file `sha256` for `track` and
    /// keeps its own: a round soon after, but only the first time for this
    /// pair, so that a push that keeps losing (a clock far behind) repeats
    /// only with the regular rounds.
    pub(super) fn refused_points(&self, track: Uuid, sha256: [u8; 32]) {
        let mut state = self.state();
        if !state.refused.insert((track, sha256)) {
            return;
        }
        drop(state);
        self.local_change();
    }

    /// Whether a round was asked for since the last call; forgets it.
    pub(super) fn take_asked(&self) -> bool {
        self.state().due.take().is_some()
    }

    pub(super) fn set_timing(&self, timing: SyncTiming) {
        let mut state = self.state();
        state.timing = timing;
        state.retry_delay = timing.retry_first;
        state.watch_epoch += 1;
        // Started only by what asks for a round, as before.
        drop(state);
        self.gate.changed.notify_all();
    }
}

/// The loop of the thread.
fn run(shared: Arc<Shared>) {
    let runner = &shared.sync;
    while let Some((cancel, unmetered)) = runner.next_round() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            super::round_once(&shared, &cancel, unmetered)
        }));
        let outcome = outcome.unwrap_or_else(|_| {
            Outcome::new(
                SyncPhase::Retrying,
                Some(SyncProblem::Internal),
                Then::Retry,
            )
        });
        // Each told only while the round's account is still the one signed in.
        let Some(Told {
            owner,
            tours,
            routes,
            pack,
            body,
            messages,
        }) = runner.finish(outcome)
        else {
            continue;
        };
        if runner.is_open(owner) {
            super::publish(&shared, true);
        }
        if !tours.is_empty() && runner.is_open(owner) {
            let told = catch_unwind(AssertUnwindSafe(|| shared.listener.on_sync_tours(&tours)));
            drop(told);
        }
        if !routes.is_empty() && runner.is_open(owner) {
            let told = catch_unwind(AssertUnwindSafe(|| shared.listener.on_sync_routes(&routes)));
            drop(told);
        }
        if pack && runner.is_open(owner) {
            let told = catch_unwind(AssertUnwindSafe(|| shared.listener.on_sync_pack()));
            drop(told);
        }
        if body && runner.is_open(owner) {
            let told = catch_unwind(AssertUnwindSafe(|| shared.listener.on_body_changed()));
            drop(told);
        }
        if let Some(chats) = messages {
            tell_messages(&shared, owner, &chats);
        }
    }
}

/// Tells the listener of the conversations `chats` of `owner`, with no lock
/// held, if that account is still the one signed in.
pub(super) fn tell_messages(shared: &Shared, owner: Option<Uuid>, chats: &[Uuid]) {
    if shared.sync.is_open(owner) {
        let told = catch_unwind(AssertUnwindSafe(|| shared.listener.on_sync_messages(chats)));
        drop(told);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A runner without an app: it starts no thread, rounds are begun by hand.
    fn runner_of(owner: Uuid) -> Runner {
        let runner = Runner::new(Weak::new());
        runner.scope_changed(Scope::Owner(owner));
        runner
    }

    #[test]
    fn a_round_of_the_open_account_shows_as_running() {
        let alex = Uuid::now_v7();
        let runner = runner_of(alex);
        assert!(runner.next_round().is_some());
        runner.round_of(alex);
        assert!(runner.set_running());
        assert_eq!(runner.snapshot().0, SyncPhase::Running);
    }

    #[test]
    fn a_round_makes_way_only_for_one_that_may_start() {
        let runner = runner_of(Uuid::now_v7());
        assert!(runner.next_round().is_some());
        assert!(!runner.round_due());
        // A change waits for further ones first.
        runner.local_change();
        assert!(!runner.round_due());
        runner.ask_now();
        assert!(runner.round_due());
        runner.pause();
        assert!(!runner.round_due());
        runner.resume();
        assert!(runner.round_due());
        runner.state().holds = 1;
        assert!(!runner.round_due());
        runner.state().holds = 0;

        // It went well: the next one starts at once, with what was asked.
        let outcome = Outcome::new(SyncPhase::Idle, None, Then::Done);
        assert!(runner.finish(outcome).is_some());
        assert!(runner.next_round().is_some());
        assert!(!runner.round_due());
    }

    #[test]
    fn the_watcher_waits_for_the_entries_not_for_the_files() {
        let runner = Arc::new(runner_of(Uuid::now_v7()));
        assert!(runner.next_round().is_some());
        let max = Duration::from_millis(100);
        let gate = Arc::clone(&runner.gate);
        let turn = gate.next_watch(None).unwrap();
        // Not in the thread: that may begin a moment after the sleep below.
        let begun = Instant::now();
        let watcher = thread::spawn(move || {
            gate.ask_and_wait(&turn, max);
            begun.elapsed()
        });
        // The older round is at a long file: what it moved does not count.
        runner.entries_done();
        thread::sleep(Duration::from_millis(400));
        assert!(!watcher.is_finished());
        let outcome = Outcome::new(SyncPhase::Idle, None, Then::Done);
        assert!(runner.finish(outcome).is_some());
        assert!(runner.next_round().is_some());
        runner.entries_done();
        assert!(watcher.join().unwrap() >= Duration::from_millis(400));
        // The second round still moves its files.
        assert!(runner.state().running.is_some());
    }

    #[test]
    fn an_old_round_does_not_show_as_running_for_another_account() {
        let (alex, kim) = (Uuid::now_v7(), Uuid::now_v7());
        let runner = runner_of(alex);
        assert!(runner.next_round().is_some());
        runner.round_of(alex);
        // Kim signs in before alex's round shows itself.
        runner.scope_changed(Scope::Owner(kim));
        assert!(!runner.set_running());
        assert_eq!(runner.snapshot().0, SyncPhase::Off);
    }
}
