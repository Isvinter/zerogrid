//! The thread that runs the rounds of one app by itself: when it is asked (a
//! local change, "Jetzt abgleichen", the app coming to the foreground, a
//! change of who is signed in), five minutes after the last round, and again
//! after a failure, in growing steps.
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
    /// The listener hears of a running round at most this often.
    pub progress_every: Duration,
}

impl Default for SyncTiming {
    fn default() -> Self {
        SyncTiming {
            regular: Duration::from_secs(60),
            retry_first: Duration::from_secs(30),
            retry_max: Duration::from_secs(15 * 60),
            after_change: Duration::from_secs(3),
            cancel_wait: Duration::from_secs(5),
            progress_every: Duration::from_millis(500),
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
}

/// Runs the rounds of one app on a thread of its own, started at the first
/// request and ended by `close`.
pub(crate) struct Runner {
    shared: Weak<Shared>,
    state: Mutex<State>,
    changed: Condvar,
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
        Runner {
            shared,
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
            }),
            changed: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts the thread if need be and tells it that something changed.
    fn wake(&self, mut state: MutexGuard<'_, State>) {
        self.start(&mut state);
        drop(state);
        self.changed.notify_all();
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
        state.reset_retry();
        state.ask(Instant::now());
        self.wake(state);
    }

    pub(crate) fn resume(&self) {
        let mut state = self.state();
        state.foreground = true;
        state.ask(Instant::now());
        self.wake(state);
    }

    pub(crate) fn pause(&self) {
        let mut state = self.state();
        state.foreground = false;
        state.cancel_running();
        drop(state);
        self.changed.notify_all();
    }

    /// Base syncs whenever it runs; the phones only in the foreground.
    pub(crate) fn set_always_foreground(&self, always: bool) {
        self.state().foreground = always;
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
            self.changed.notify_all();
            if state.on_runner_thread() {
                return;
            }
            let wait = state.timing.cancel_wait;
            let waited = self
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
                self.changed.notify_all();
                return None;
            }
            let now = Instant::now();
            state = match state.next_at() {
                Some(at) if at <= now => break,
                Some(at) => {
                    let waited = self.changed.wait_timeout(state, at - now);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                None => {
                    let waited = self.changed.wait(state);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
        state.due = None;
        state.retry_at = None;
        state.regular_at = None;
        let cancel = Arc::new(AtomicBool::new(false));
        state.running = Some(Round {
            user: None,
            owner: state.owner,
            cancel: Arc::clone(&cancel),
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

    /// Takes in how the round ended; returns whose round it was, the tours
    /// and routes it took, whether it took gear, packing modules or lists,
    /// and the conversations it took. `None`: another account was signed in
    /// meanwhile, and the outcome is dropped.
    fn finish(&self, outcome: Outcome) -> Option<Told> {
        let mut state = self.state();
        let round = state.running.take();
        let owner = round.and_then(|round| round.owner);
        if owner != state.owner {
            drop(state);
            self.changed.notify_all();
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
        self.changed.notify_all();
        Some(Told {
            owner,
            tours: outcome.tours,
            routes: outcome.routes,
            pack: outcome.pack,
            messages: outcome.messages,
        })
    }

    /// Whether `owner` is still the one signed in.
    fn is_open(&self, owner: Option<Uuid>) -> bool {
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
        self.wake(state);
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
        if let Some(chats) = messages
            && runner.is_open(owner)
        {
            let listener = &shared.listener;
            let told = catch_unwind(AssertUnwindSafe(|| listener.on_sync_messages(&chats)));
            drop(told);
        }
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
