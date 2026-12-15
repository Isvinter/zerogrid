//! The own live position: who sees it, when it is reported, and when that is
//! over. The app only hands over its fixes and shows the state. The positions
//! of others are in `look.rs`, on the same thread.
//!
//! One share runs at most, for the open account. It is stored in the
//! settings (`live.share`, with its account, never a place), so it goes on
//! when the app is opened again. It ends when asked, when its time is over,
//! when another device of the account takes over, when nobody can see it any
//! more, and with the access or the account it belongs to. An end counts here
//! at once; the server hears of it as soon as it can be reached, until it
//! would have forgotten the share by itself ([`App::live_ending`]).
//!
//! A share also ends [`SILENT_LIMIT_MS`] after the server last took a report
//! of it, or after its begin. The server does the same, so a share does not
//! come back to life after days, and the GPS does not run for nothing.
//!
//! # The thread
//!
//! The thread `live` sleeps until something is due and does one thing at a
//! time, in this order (`State::next` in `state.rs`): end a share whose time
//! is over, tell the server of an end, report the position, ask for the
//! positions of others. Only the newest fix counts; nothing is made up for. A
//! request takes at most [`CALL_LIMIT`], so nothing waits longer for another.
//!
//! # Locks
//!
//! `Gate::state` is taken last, as `Runner::state` is: it may be taken while
//! `Shared::inner` is held, never the other way round, and only for a moment,
//! so `handle_fix` does not wait. No lock is held across a request or while
//! the listener is called, and the thread holds the app across neither, so
//! closing does not wait for it. What a request brings back counts only
//! while the share it was made for still runs: every start has an id of its
//! own.

mod look;
mod state;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use core_location::Fix;
use core_storage::{Scope, Storage, StorageError};
use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::round::RoundError;
use core_sync::sync_client::SyncClient;
use serde::Serialize;
use uuid::Uuid;

use look::Answer;
pub use look::LivePosition;
use state::{
    END_RETRY_FIRST, Job, Newest, News, Running, Share, State, millis, store_end, store_messages,
};
pub(crate) use state::{Kept, LONGEST_MS, SILENT_LIMIT_MS};

use crate::app::{Inner, Shared, now_ms};
use crate::messages::{owner, recipient};
use crate::sync::{access_of, problem_of};
use crate::{App, AppError, SyncProblem, TransferError};

/// Recipients a server takes at most.
const MAX_RECIPIENTS: usize = 50;
/// A request of this module takes at most this long.
const CALL_LIMIT: Duration = Duration::from_secs(20);

/// When the own position is reported and those of others are asked for;
/// other values only in tests.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveTiming {
    /// Between two reports when moved by `moved_m`, and after a failed one.
    pub moving: Duration,
    /// Between two reports otherwise.
    pub still: Duration,
    pub moved_m: f64,
    /// Between two looks at the positions of others while there are any.
    pub look: Duration,
    pub look_idle: Duration,
}

impl Default for LiveTiming {
    fn default() -> Self {
        LiveTiming {
            moving: Duration::from_secs(15),
            still: Duration::from_secs(60),
            moved_m: 15.0,
            look: Duration::from_secs(15),
            look_idle: Duration::from_secs(120),
        }
    }
}

/// The own live position while it is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveStatus {
    pub recipients: Vec<Uuid>,
    pub began_at_ms: i64,
    /// `None`: until it is stopped.
    pub until_ms: Option<i64>,
    /// When the server last took a position, since the app was opened.
    pub last_sent_ms: Option<i64>,
    /// Why the last report failed, if it did.
    pub problem: Option<SyncProblem>,
}

/// Why the own live position is no longer sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveEnd {
    /// Asked for, also by starting another one.
    Stopped,
    /// Its time is over.
    Over,
    /// The server took no report for twelve hours.
    Silent,
    /// Another device of the account sends now, or ended it.
    Elsewhere,
    /// None of the recipients can see it any more.
    NoRecipient,
    /// The account was signed out, locked or changed.
    SignedOut,
}

/// The state and the news of its changes; the thread holds it and nothing
/// else of the app while it waits.
struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}

impl Gate {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until something is due; `None` once closed.
    fn next_job(&self) -> Option<Job> {
        let mut state = self.state();
        loop {
            if state.closed {
                return None;
            }
            let now = Instant::now();
            state = match state.next(now) {
                Ok(job) => return Some(job),
                Err(Some(at)) => {
                    let waited = self.changed.wait_timeout(state, at - now);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                Err(None) => {
                    let waited = self.changed.wait(state);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
    }
}

/// The own live position of one app.
pub(crate) struct Live {
    shared: Weak<Shared>,
    gate: Arc<Gate>,
}

impl Live {
    /// With what an earlier run of the program left.
    pub(crate) fn new(shared: Weak<Shared>, kept: Kept) -> Live {
        Live {
            shared,
            gate: Arc::new(Gate {
                state: Mutex::new(State::new(kept)),
                changed: Condvar::new(),
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.gate.state()
    }

    /// Takes in the newest fix; it only waits for a moment, see the module.
    pub(crate) fn fix(&self, fix: &Fix) {
        let age = millis(now_ms().saturating_sub(fix.time_ms));
        let mut state = self.state();
        state.newest = Some(Newest {
            number: state.newest.as_ref().map_or(1, |last| last.number + 1),
            lat: fix.lat,
            lon: fix.lon,
            accuracy_m: fix.h_accuracy_m,
            course_deg: fix.course_deg,
            age,
            at: Instant::now(),
        });
        let wanted = state.active().is_some();
        drop(state);
        if wanted {
            self.gate.changed.notify_all();
        }
    }

    /// Whether the thread runs; starts it if need be. Without it, nothing
    /// would end a share.
    fn start_thread(&self) -> bool {
        let mut state = self.state();
        if !state.thread && !state.closed {
            let (shared, gate) = (self.shared.clone(), Arc::clone(&self.gate));
            let spawned = thread::Builder::new()
                .name("live".to_owned())
                .spawn(move || run(&shared, &gate));
            state.thread = spawned.is_ok();
        }
        state.thread && !state.closed
    }

    /// A start or a stop: from here on no earlier start begins anything.
    fn order(&self) -> u64 {
        let mut state = self.state();
        state.orders += 1;
        state.orders
    }

    /// Lets the thread look at what changed.
    fn wake(&self) {
        let busy = {
            let state = self.state();
            let looks = state.look.is_on() && state.owner.is_some();
            let own = state.active().is_some() || !state.ending.is_empty();
            own || looks || state.unsaved.is_some()
        };
        if busy {
            self.start_thread();
        }
        self.gate.changed.notify_all();
    }

    /// Ends the thread without waiting for it. What runs stays stored and
    /// goes on when the app is opened again.
    pub(crate) fn close(&self) {
        self.state().closed = true;
        self.gate.changed.notify_all();
    }

    pub(crate) fn set_timing(&self, timing: LiveTiming) {
        self.state().timing = timing;
        self.gate.changed.notify_all();
    }

    /// What the listener hears next, unless somebody is telling it already.
    fn next_news(&self) -> Option<News> {
        let mut state = self.state();
        if state.telling || state.closed {
            return None;
        }
        let news = state.news.pop_front();
        state.telling = news.is_some();
        news
    }
}

/// The loop of the thread. It holds the app only for short reads and writes.
fn run(shared: &Weak<Shared>, gate: &Gate) {
    while let Some(job) = gate.next_job() {
        // What was tried is noted before: a panic does not repeat it at once.
        let done = catch_unwind(AssertUnwindSafe(|| perform(shared, gate, job)));
        if matches!(done, Ok(None)) {
            return;
        }
    }
}

/// Does one thing; `None` once the app is closed or gone.
fn perform(shared: &Weak<Shared>, gate: &Gate, job: Job) -> Option<()> {
    match job {
        Job::Over(share, how) => shared.upgrade()?.live_ended(share, how),
        Job::Store => {
            let app = shared.upgrade()?;
            app.keep_live(&mut app.inner().storage);
            app.tell_live();
        }
        Job::End { user, share, limit } => {
            let client = shared.upgrade()?.live_client(user);
            // Without access there is nothing to ask with; tried again later.
            let Ok((client, _)) = client else {
                return Some(());
            };
            let answer = client.with_call_limit(limit).live_end(share);
            if gate.state().closed {
                return None;
            }
            shared.upgrade()?.live_end_answered(share, &answer);
        }
        Job::Report {
            user,
            report,
            limit,
        } => {
            let client = shared.upgrade()?.live_client(user);
            // Ended while the access was read: not sent.
            if !gate.state().runs(report.share) {
                return Some(());
            }
            let (token, answer) = match client {
                Ok((client, token)) => {
                    let answer = client.with_call_limit(limit).live_report(&report);
                    (Some(token), answer.map_err(Failed::Refused))
                }
                Err(problem) => (None, Err(Failed::NoAccess(problem))),
            };
            // The app may be open anew: what is stored is no longer ours.
            if gate.state().closed {
                return None;
            }
            let place = (report.lat, report.lon);
            let app = shared.upgrade()?;
            app.live_answered(user, report.share, place, token.as_deref(), answer);
        }
        Job::Tell => shared.upgrade()?.tell_live(),
        Job::Look { user, turn, limit } => {
            let client = shared.upgrade()?.live_client(user);
            // Hidden or signed out while the access was read: not sent.
            if !gate.state().look.holds(turn) {
                return Some(());
            }
            let answer = client.map_err(Failed::NoAccess).and_then(|(client, _)| {
                let seen = client.with_call_limit(limit).live_seen();
                seen.map_err(Failed::Refused)
            });
            // Its times count from now on.
            let answer = Answer::of(answer);
            if gate.state().closed {
                return None;
            }
            shared.upgrade()?.live_looked(turn, answer);
        }
    }
    Some(())
}

/// Why a report did not arrive, or a look found out nothing.
enum Failed {
    /// It was not sent.
    NoAccess(SyncProblem),
    Refused(SyncError),
}

impl Shared {
    /// A client with the access of `user`, and the token it uses, or why
    /// there is none.
    fn live_client(&self, user: Uuid) -> Result<(SyncClient, String), SyncProblem> {
        let access = access_of(&self.inner(), user).map_err(|_| SyncProblem::Internal)?;
        let (server, token) = access.map_err(|e| e.unwrap_or(SyncProblem::SignedOut))?;
        let client = SyncClient::new(&server, &token);
        let client = client.map_err(|e| problem_of(&RoundError::Sync(e)))?;
        Ok((client, token))
    }

    /// Takes in the answer to a report of `user` made with `token`, if its
    /// share still runs.
    fn live_answered(
        &self,
        user: Uuid,
        share: Uuid,
        place: (f64, f64),
        token: Option<&str>,
        answer: Result<(), Failed>,
    ) {
        let problem = match answer {
            Ok(()) => None,
            Err(Failed::Refused(SyncError::LiveEnded)) => {
                let how = match self.live.state().active() {
                    Some(running) => running.refused(),
                    None => return,
                };
                return self.live_ended(share, how);
            }
            Err(Failed::Refused(SyncError::NoRecipient)) => {
                return self.live_ended(share, LiveEnd::NoRecipient);
            }
            Err(Failed::Refused(error)) => Some(problem_of(&RoundError::Sync(error))),
            Err(Failed::NoAccess(problem)) => Some(problem),
        };
        // The server signed this device out, and ended the share with it;
        // but if the account signed in anew meanwhile, the next fix goes
        // with the new access.
        if problem == Some(SyncProblem::SignedOut) {
            {
                let mut inner = self.inner();
                let row = inner.storage.account(user).ok().flatten();
                if row.and_then(|row| row.token).as_deref() != token {
                    return;
                }
                let this = |running: &Share| running.share == share;
                let _ = self.end_live(&mut inner, LiveEnd::SignedOut, this);
            }
            return self.live_changed();
        }
        let store = {
            let mut state = self.live.state();
            if !state.runs(share) {
                return;
            }
            let Some(running) = state.active_mut() else {
                return;
            };
            let changed = running.problem != problem;
            running.problem = problem;
            match (&mut running.tried, problem) {
                (Some(tried), None) => tried.place = Some(place),
                // The pause counts from the failure.
                (Some(tried), Some(_)) => tried.at = Instant::now(),
                (None, _) => {}
            }
            let store = problem.is_none() && running.taken();
            if problem.is_none() {
                running.last_sent_ms = Some(now_ms());
            } else if !changed {
                return;
            }
            state.tell_status();
            store
        };
        if store {
            self.keep_live(&mut self.inner().storage);
        }
        self.tell_live();
    }

    /// Takes in what the server said to the end of `share`. Call with no lock
    /// held.
    fn live_end_answered(&self, share: Uuid, answer: &Result<(), SyncError>) {
        // A server that does not know the device any more ended the share with it.
        let known = matches!(answer, Ok(()) | Err(SyncError::SignedOut));
        {
            let mut inner = self.inner();
            let mut state = self.live.state();
            if known {
                state.keep_ends(|e| e.ended.share != share);
                drop(state);
                self.keep_live(&mut inner.storage);
            } else if let Some(ending) = state.ending.iter_mut().find(|e| e.ended.share == share) {
                // The answer may have taken longer than the pause.
                ending.next = ending.next.max(Instant::now() + END_RETRY_FIRST);
            }
        }
        self.tell_live();
    }

    /// Ends `share` if it still runs, on the thread.
    fn live_ended(&self, share: Uuid, how: LiveEnd) {
        let ended = {
            let mut inner = self.inner();
            self.end_live(&mut inner, how, |running| running.share == share)
        };
        self.live_changed();
        // What could not be stored is gone all the same; nobody asked for it here.
        if matches!(ended, Ok(true)) {
            self.message_waiting();
        }
    }

    /// Ends the share of the open account if it is one `which` names: at
    /// once, then stored with its messages. Returns whether there was one,
    /// also if an error follows. Once `inner` is free, the caller calls
    /// [`Shared::live_changed`].
    fn end_live(
        &self,
        inner: &mut Inner,
        how: LiveEnd,
        which: impl FnOnce(&Share) -> bool,
    ) -> Result<bool, AppError> {
        self.end_live_telling(inner, how, which, |_| true)
    }

    /// As [`Shared::end_live`], but only the recipients `told` names get the
    /// message that it ended.
    fn end_live_telling(
        &self,
        inner: &mut Inner,
        how: LiveEnd,
        which: impl FnOnce(&Share) -> bool,
        told: impl Fn(&Uuid) -> bool,
    ) -> Result<bool, AppError> {
        let (ended, kept) = {
            let mut state = self.live.state();
            if !state.active().is_some_and(|running| which(&running.share)) {
                return Ok(false);
            }
            (state.end(how, false), state.kept())
        };
        match ended {
            Some((mut share, how)) => {
                share.recipients.retain(|peer| told(peer));
                let stored = store_end(&mut inner.storage, &share, how, &kept);
                self.live.state().stored(stored.is_ok());
                stored.map(|()| true)
            }
            None => Ok(false),
        }
    }

    /// The access of `user` is gone or about to go: its share ends, and it
    /// sees nobody. `inner` as for [`Shared::end_live`].
    pub(crate) fn live_access_gone(&self, inner: &mut Inner, user: Uuid) {
        // Ended in any case; the messages are the only thing that can fail.
        let _ = self.end_live(inner, LiveEnd::SignedOut, |share| share.user == user);
        let hidden = self.live.state().hide_ends(user);
        if hidden {
            self.keep_live(&mut inner.storage);
        }
        self.look_access_gone(user);
    }

    /// The scope changes to `scope`; called before, with `inner` held. The
    /// share of another account ends, also one left by an earlier run of the
    /// program as soon as somebody else signs in; that of the account goes
    /// on. Afterwards as for [`Shared::end_live`].
    pub(crate) fn live_scope_changed(&self, inner: &mut Inner, scope: Scope) {
        let owner = match scope {
            Scope::Owner(user) => Some(user),
            Scope::Unowned | Scope::Nobody => None,
        };
        let mut state = self.live.state();
        let ended = state.scope_changed(owner);
        let kept = state.kept();
        drop(state);
        // Neither keeps the account from being changed.
        if let Some((share, how)) = ended {
            let stored = store_end(&mut inner.storage, &share, how, &kept);
            self.live.state().stored(stored.is_ok());
        }
    }

    /// `user` is removed from this device: nothing of its shares stays.
    /// `inner` as for [`Shared::end_live`].
    pub(crate) fn forget_live(&self, inner: &mut Inner, user: Uuid) {
        {
            let mut state = self.live.state();
            if state.running.as_ref().is_some_and(|r| r.share.user == user) {
                state.end(LiveEnd::SignedOut, false);
            }
            state.ending.retain(|e| e.ended.user != user);
        }
        self.keep_live(&mut inner.storage);
    }

    /// Stores what runs and what the server is still to be told. If that
    /// fails, the thread tries again.
    fn keep_live(&self, storage: &mut Storage) {
        let kept = self.live.state().kept();
        let stored = kept.write(storage);
        self.live.state().stored(stored.is_ok());
    }

    /// Something changed: wakes the thread and tells the listener. Call with
    /// no lock held.
    pub(crate) fn live_changed(&self) {
        self.live.wake();
        self.tell_live();
    }

    /// Hands the listener what it has not heard, in the order it happened.
    /// Whoever comes while somebody else does so leaves it to them.
    fn tell_live(&self) {
        while let Some(news) = self.live.next_news() {
            let told = catch_unwind(AssertUnwindSafe(|| match news {
                News::Own { status, ended } => self.listener.on_live(status.as_ref(), ended),
                News::Seen => self.listener.on_live_positions(),
            }));
            drop(told);
            self.live.state().telling = false;
        }
    }
}

/// What has to be the same before and after the server was asked.
#[derive(PartialEq)]
struct Asked {
    me: Uuid,
    server: String,
    token: String,
    scope_changes: u64,
}

impl App {
    /// Sends the own live position to `recipients` for `lasts`, or until it
    /// is stopped; each of them gets a message that says so. Asks the server
    /// first, so not on the main thread. One that runs already ends as by
    /// [`App::live_stop`]. Nothing has begun on an error:
    /// [`AppError::NotSignedIn`] without an account with access to the server
    /// that is set, [`AppError::NoSuchContact`] without recipients or for one
    /// the server does not list, [`StorageError::Invalid`] for more than 50
    /// of them or more than a day, [`AppError::LiveUnsupported`] for a server
    /// that cannot do it, [`AppError::LiveCancelled`] if it was stopped or
    /// started anew before the server answered, else what kept the server
    /// from answering.
    pub fn live_start(
        &self,
        recipients: &[Uuid],
        lasts: Option<Duration>,
    ) -> Result<LiveStatus, AppError> {
        let mut to: Vec<Uuid> = Vec::with_capacity(recipients.len());
        for peer in recipients {
            if !to.contains(peer) {
                to.push(*peer);
            }
        }
        if lasts.is_some_and(|lasts| lasts > millis(LONGEST_MS)) {
            return Err(StorageError::Invalid("too long".into()).into());
        }
        let order = self.shared.live.order();
        let asked = self.may_go_live(&self.shared.inner(), &to)?;
        let client = AccountClient::new(&asked.server).map_err(AppError::Sync)?;
        if !client.status().map_err(AppError::Sync)?.live {
            return Err(AppError::LiveUnsupported);
        }
        if !self.shared.live.start_thread() {
            return Err(TransferError::Internal.into());
        }
        let begun = {
            let mut inner = self.shared.inner();
            self.begin_live(&mut inner, &asked, order, to, lasts)
        };
        // Also if only the one before ended.
        self.shared.live_changed();
        self.shared.message_waiting();
        begun
    }

    /// The open account with its access, if it can write to all of `to`.
    fn may_go_live(&self, inner: &Inner, to: &[Uuid]) -> Result<Asked, AppError> {
        let me = owner(&inner.storage).ok_or(AppError::NotSignedIn)?;
        let (server, token) = access_of(inner, me)?.map_err(|problem| match problem {
            Some(SyncProblem::NoServerAddress) => AppError::NoServerAddress,
            _ => AppError::NotSignedIn,
        })?;
        if to.is_empty() {
            return Err(AppError::NoSuchContact);
        }
        if to.len() > MAX_RECIPIENTS {
            return Err(StorageError::Invalid("too many recipients".into()).into());
        }
        for peer in to {
            recipient(&inner.storage, *peer)?;
        }
        Ok(Asked {
            me,
            server,
            token,
            scope_changes: self.shared.scope_changes.load(Ordering::SeqCst),
        })
    }

    fn begin_live(
        &self,
        inner: &mut Inner,
        asked: &Asked,
        order: u64,
        recipients: Vec<Uuid>,
        lasts: Option<Duration>,
    ) -> Result<LiveStatus, AppError> {
        // Signed out or changed while the server was asked.
        if self.may_go_live(inner, &recipients)? != *asked {
            return Err(AppError::NotSignedIn);
        }
        if self.shared.live.state().orders != order {
            return Err(AppError::LiveCancelled);
        }
        // Who stays learns of the new end from the new start alone.
        let left = |peer: &Uuid| !recipients.contains(peer);
        self.shared
            .end_live_telling(inner, LiveEnd::Stopped, |_| true, left)?;
        let began_at_ms = now_ms();
        let share = Share {
            user: asked.me,
            share: Uuid::now_v7(),
            recipients,
            began_at_ms,
            until_ms: lasts.map(|lasts| {
                let lasts = i64::try_from(lasts.as_millis()).unwrap_or(i64::MAX);
                began_at_ms.saturating_add(lasts)
            }),
            last_taken_ms: None,
        };
        let kept = Kept {
            running: Some(share.clone()),
            ..self.shared.live.state().kept()
        };
        store_messages(&mut inner.storage, &share, true, &kept)?;
        let running = Running::new(share, lasts);
        let status = running.status();
        let mut state = self.shared.live.state();
        state.running = Some(running);
        state.stored(true);
        state.leave_stale_fix();
        state.tell_status();
        Ok(status)
    }

    /// Stops sending the own live position: here at once, at the server as
    /// soon as it can be reached. Each recipient gets a message. A start that
    /// still waits for the server begins nothing. Nothing else happens if
    /// none is sent. On an error it has ended all the same, only
    /// the messages are missing.
    pub fn live_stop(&self) -> Result<(), AppError> {
        self.shared.live.order();
        let ended = {
            let mut inner = self.shared.inner();
            self.shared.end_live(&mut inner, LiveEnd::Stopped, |_| true)
        };
        self.shared.live_changed();
        if ended? {
            self.shared.message_waiting();
        }
        Ok(())
    }

    /// The own live position, while it is sent.
    pub fn live_status(&self) -> Result<Option<LiveStatus>, AppError> {
        let state = self.shared.live.state();
        let running = state.active().filter(|running| !running.over());
        Ok(running.map(Running::status))
    }

    /// Whether the server does not know yet that a share of the open account
    /// ended, so that the recipients may still see its last position. Not
    /// for one that ended by itself. `AppListener::on_live` tells when that
    /// is through; it is tried again until then, and at once with
    /// [`App::live_watch`].
    pub fn live_ending(&self) -> bool {
        self.shared.live.state().ending_shown(Instant::now())
    }

    /// The device is about to give up the access of the open account: ends
    /// its share and tells the server once, within [`CALL_LIMIT`], while that
    /// is still possible. Call with no lock held.
    pub(crate) fn end_live_before_sign_out(&self) {
        let ended = {
            let mut inner = self.shared.inner();
            let Some(user) = owner(&inner.storage) else {
                return;
            };
            self.shared.live_access_gone(&mut inner, user);
            let mut state = self.shared.live.state();
            let mut ending = state.ending.iter_mut().rev();
            ending.find(|e| e.ended.user == user).map(|last| {
                // Tried here first, not by the thread.
                last.next = Instant::now() + CALL_LIMIT;
                last.tried = true;
                (user, last.ended.share)
            })
        };
        self.shared.live_changed();
        let Some((user, share)) = ended else {
            return;
        };
        if let Ok((client, _)) = self.shared.live_client(user) {
            let answer = client.with_call_limit(CALL_LIMIT).live_end(share);
            self.shared.live_end_answered(share, &answer);
        }
    }
}
