//! The own live position: who sees it, when it is reported, and when that is
//! over. The app only hands over its fixes and shows the state.
//!
//! One share runs at most, for the open account. It is stored in the
//! settings (`live.share`, with its account, never a place), so it goes on
//! when the app is opened again. It ends when asked, when its time is over,
//! when another device of the account takes over, when nobody can see it any
//! more, and with the access or the account it belongs to. An end counts here
//! at once; the server hears of it as soon as it can be reached, until it
//! would have forgotten the share by itself.
//!
//! # The thread
//!
//! The thread `live` sleeps until something is due and does one thing at a
//! time, in this order ([`State::next`]): end a share whose time is over, tell
//! the server of an end, report the position. Only the newest fix counts;
//! nothing is made up for.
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

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use core_location::Fix;
use core_storage::{NewMessage, Scope, Storage, StorageError};
use core_sync::chat::chat_id;
use core_sync::client::AccountClient;
use core_sync::content::Attachment;
use core_sync::error::SyncError;
use core_sync::round::RoundError;
use core_sync::sync_client::SyncClient;
use core_sync::wire::LiveReport;
use core_track::geo::haversine_m;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app::{Inner, Shared, now_ms};
use crate::attachments::to_json;
use crate::messages::{owner, recipient};
use crate::sync::{access_of, problem_of};
use crate::{App, AppError, SyncProblem, TransferError};

/// Settings key of the share that runs and the ends the server does not know.
const SETTING: &str = "live.share";
/// A share without an end is over at the server, and for whoever sees its
/// message, this long after it was last heard of.
pub(crate) const SILENT_LIMIT_MS: i64 = 12 * 3600 * 1000;
/// A report on its way may reach the server this much after an end here.
const LATE_MS: i64 = 60_000;
/// Recipients a server takes at most.
const MAX_RECIPIENTS: usize = 50;
/// A fix known when a share begins is reported only if it is younger.
const FRESH: Duration = Duration::from_secs(60);
/// A request of this module takes at most this long.
const CALL_LIMIT: Duration = Duration::from_secs(20);
/// The pauses after an end the server did not take, doubled each time.
const END_RETRY_FIRST: Duration = Duration::from_secs(5);
const END_RETRY_MAX: Duration = Duration::from_secs(5 * 60);
/// While a share has an end, the clock is looked at this often: it may have
/// been set, and `Instant` may stand still while the device sleeps.
const CLOCK_LOOK: Duration = Duration::from_secs(15);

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
    /// Another device of the account sends now, or ended it.
    Elsewhere,
    /// None of the recipients can see it any more.
    NoRecipient,
    /// The account was signed out, locked or changed.
    SignedOut,
}

/// A share as it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Share {
    user: Uuid,
    share: Uuid,
    recipients: Vec<Uuid>,
    began_at_ms: i64,
    until_ms: Option<i64>,
}

/// An end the server does not know yet, as it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EndedShare {
    user: Uuid,
    share: Uuid,
    /// From then on the server has forgotten it by itself.
    gone_at_ms: i64,
}

/// What `live.share` holds.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Kept {
    running: Option<Share>,
    ending: Vec<EndedShare>,
}

impl Kept {
    /// Nothing for a value that cannot be read.
    pub(crate) fn read(storage: &Storage) -> Result<Kept, StorageError> {
        let value = storage.setting(SETTING)?;
        let kept = value.and_then(|json| serde_json::from_str(&json).ok());
        Ok(kept.unwrap_or_default())
    }

    fn write(&self, storage: &mut Storage) -> Result<(), AppError> {
        match self.running.is_none() && self.ending.is_empty() {
            true => storage.delete_setting(SETTING)?,
            false => storage.set_setting(SETTING, &to_json(self)?, now_ms())?,
        }
        Ok(())
    }
}

/// The last report that was tried.
struct Tried {
    /// The number of its fix.
    fix: u64,
    at: Instant,
    /// Where the server has the device, if it took the report.
    place: Option<(f64, f64)>,
}

/// The share that runs, or waits for its account to be opened again.
struct Running {
    share: Share,
    /// `Share::until_ms` by the clock that nobody sets.
    until: Option<Instant>,
    /// The number of a fix too old to begin with.
    stale: Option<u64>,
    tried: Option<Tried>,
    last_sent_ms: Option<i64>,
    problem: Option<SyncProblem>,
}

impl Running {
    /// `lasts`: from now on, at most.
    fn new(share: Share, lasts: Option<Duration>) -> Running {
        Running {
            share,
            until: lasts.and_then(|lasts| Instant::now().checked_add(lasts)),
            stale: None,
            tried: None,
            last_sent_ms: None,
            problem: None,
        }
    }

    /// One of an earlier run of the program. A clock set back meanwhile does
    /// not give it more than the whole time once chosen.
    fn kept(share: Share) -> Running {
        let lasts = share.until_ms.map(|until| {
            let left = until.saturating_sub(now_ms());
            millis(left.min(until.saturating_sub(share.began_at_ms)))
        });
        Running::new(share, lasts)
    }

    /// How long it still runs, by the clock of the device and by `Instant`,
    /// whichever says less; `None` without an end.
    fn left(&self, now: Instant) -> Option<Duration> {
        let by_clock = millis(self.share.until_ms?.saturating_sub(now_ms()));
        let left = self.until.map(|until| until.saturating_duration_since(now));
        Some(left.map_or(by_clock, |left| left.min(by_clock)))
    }

    fn over(&self) -> bool {
        self.left(Instant::now()).is_some_and(|left| left.is_zero())
    }

    fn status(&self) -> LiveStatus {
        LiveStatus {
            recipients: self.share.recipients.clone(),
            began_at_ms: self.share.began_at_ms,
            until_ms: self.share.until_ms,
            last_sent_ms: self.last_sent_ms,
            problem: self.problem,
        }
    }

    /// When `fix`, the newest one, is to be reported.
    fn report_at(&self, fix: &Newest, timing: &LiveTiming) -> Instant {
        let Some(tried) = &self.tried else {
            return fix.at;
        };
        let moved = match tried.place {
            Some((lat, lon)) => haversine_m(lat, lon, fix.lat, fix.lon) >= timing.moved_m,
            // That report failed: the next fix counts, wherever it is.
            None => true,
        };
        let pause = match fix.number != tried.fix && moved {
            true => timing.moving,
            false => timing.still,
        };
        tried.at + pause
    }
}

/// An end the server is to be told of.
struct Ending {
    ended: EndedShare,
    next: Instant,
    /// Between the next try and the one after it.
    pause: Duration,
    /// Its account was left just now: tried once all the same.
    farewell: bool,
}

impl Ending {
    fn new(ended: EndedShare, farewell: bool) -> Ending {
        Ending {
            ended,
            next: Instant::now(),
            pause: END_RETRY_FIRST,
            farewell,
        }
    }
}

/// The newest fix.
struct Newest {
    /// Fixes are counted from 1.
    number: u64,
    lat: f64,
    lon: f64,
    accuracy_m: Option<f32>,
    course_deg: Option<f32>,
    /// How old it was when it arrived.
    age: Duration,
    at: Instant,
}

impl Newest {
    fn age(&self, now: Instant) -> Duration {
        self.age
            .saturating_add(now.saturating_duration_since(self.at))
    }
}

/// What the listener is to hear.
struct News {
    status: Option<LiveStatus>,
    ended: Option<LiveEnd>,
}

/// What the thread does next.
enum Job {
    /// The time of this share is over.
    Over(Uuid),
    /// The server forgot an end by itself: what is stored changed.
    Store,
    /// Tell the server that `share` ended.
    End {
        user: Uuid,
        share: Uuid,
        limit: Duration,
    },
    Report {
        user: Uuid,
        report: LiveReport,
        limit: Duration,
    },
}

struct State {
    timing: LiveTiming,
    /// The thread was started.
    thread: bool,
    closed: bool,
    /// The open account.
    owner: Option<Uuid>,
    running: Option<Running>,
    ending: Vec<Ending>,
    newest: Option<Newest>,
    news: VecDeque<News>,
    /// Somebody is at the listener and will hand over what comes meanwhile.
    telling: bool,
}

impl State {
    /// The share of the open account.
    fn active(&self) -> Option<&Running> {
        let running = self.running.as_ref();
        running.filter(|running| Some(running.share.user) == self.owner)
    }

    fn active_mut(&mut self) -> Option<&mut Running> {
        let owner = self.owner;
        let running = self.running.as_mut();
        running.filter(|running| Some(running.share.user) == owner)
    }

    fn runs(&self, share: Uuid) -> bool {
        self.active().is_some_and(|r| r.share.share == share)
    }

    fn kept(&self) -> Kept {
        Kept {
            running: self.running.as_ref().map(|r| r.share.clone()),
            ending: self.ending.iter().map(|e| e.ended.clone()).collect(),
        }
    }

    fn tell_status(&mut self) {
        let status = self.active().map(Running::status);
        self.news.push_back(News {
            status,
            ended: None,
        });
    }

    /// The share that begins to run now does not begin with an old fix.
    fn leave_stale_fix(&mut self) {
        let old = |fix: &&Newest| fix.age(Instant::now()) >= FRESH;
        let stale = self.newest.as_ref().filter(old).map(|fix| fix.number);
        if let Some(running) = self.active_mut() {
            running.stale = stale;
        }
    }

    /// Takes out the share, whoever's it is: from here on nothing reports it.
    /// One whose time was over anyway ended by that. `farewell` as in [`Ending`].
    fn end(&mut self, how: LiveEnd, farewell: bool) -> Option<(Share, LiveEnd)> {
        let shown = self.active().is_some();
        let running = self.running.take()?;
        let how = if running.over() { LiveEnd::Over } else { how };
        let share = running.share;
        // Those two the server ended. After its time it has ended it too,
        // unless a clock ran wrong.
        if !matches!(how, LiveEnd::Elsewhere | LiveEnd::NoRecipient) {
            let silent = now_ms().saturating_add(SILENT_LIMIT_MS);
            let gone = share.until_ms.unwrap_or(silent);
            let ended = EndedShare {
                user: share.user,
                share: share.share,
                gone_at_ms: gone.saturating_add(LATE_MS),
            };
            self.ending.push(Ending::new(ended, farewell));
        }
        if shown {
            self.news.push_back(News {
                status: None,
                ended: Some(how),
            });
        }
        Some((share, how))
    }

    /// What is due now, or when to look again; `None` once something changes.
    fn next(&mut self, now: Instant) -> Result<Job, Option<Instant>> {
        let mut wake: Option<Instant> = None;
        let mut look_at = |at: Instant| wake = Some(wake.map_or(at, |wake| wake.min(at)));
        let mut limit = CALL_LIMIT;
        if let Some(running) = self.active()
            && let Some(left) = running.left(now)
        {
            if left.is_zero() {
                return Ok(Job::Over(running.share.share));
            }
            look_at(now + left.min(CLOCK_LOOK));
            // A request does not keep the end waiting.
            limit = left.clamp(Duration::from_secs(1), CALL_LIMIT);
        }

        let (clock, ends) = (now_ms(), self.ending.len());
        self.ending.retain(|ending| ending.ended.gone_at_ms > clock);
        if self.ending.len() != ends {
            return Ok(Job::Store);
        }
        for ending in &mut self.ending {
            if !ending.farewell && Some(ending.ended.user) != self.owner {
                continue;
            }
            if ending.next > now {
                look_at(ending.next);
                continue;
            }
            ending.farewell = false;
            ending.next = now + ending.pause;
            ending.pause = ending.pause.saturating_mul(2).min(END_RETRY_MAX);
            return Ok(Job::End {
                user: ending.ended.user,
                share: ending.ended.share,
                limit,
            });
        }

        let owner = self.owner;
        if let Some(fix) = &self.newest
            && let Some(running) = &mut self.running
            && Some(running.share.user) == owner
            && running.stale != Some(fix.number)
        {
            let at = running.report_at(fix, &self.timing);
            if at > now {
                look_at(at);
                return Err(wake);
            }
            running.tried = Some(Tried {
                fix: fix.number,
                at: now,
                place: None,
            });
            let whole = |left: Duration| left.as_secs() + u64::from(left.subsec_nanos() > 0);
            let report = LiveReport {
                share: running.share.share,
                recipients: running.share.recipients.clone(),
                lat: fix.lat,
                lon: fix.lon,
                accuracy_m: fix.accuracy_m,
                course_deg: fix.course_deg,
                age_ms: u64::try_from(fix.age(now).as_millis()).unwrap_or(u64::MAX),
                ends_in_s: running.left(now).map(|left| whole(left).max(1)),
            };
            return Ok(Job::Report {
                user: running.share.user,
                report,
                limit,
            });
        }
        Err(wake)
    }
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
        let ending = kept.ending.into_iter();
        let state = State {
            timing: LiveTiming::default(),
            thread: false,
            closed: false,
            owner: None,
            running: kept.running.map(Running::kept),
            ending: ending.map(|ended| Ending::new(ended, false)).collect(),
            newest: None,
            news: VecDeque::new(),
            telling: false,
        };
        Live {
            shared,
            gate: Arc::new(Gate {
                state: Mutex::new(state),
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

    /// Lets the thread look at what changed.
    fn wake(&self) {
        let busy = {
            let state = self.state();
            state.active().is_some() || !state.ending.is_empty()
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
        Job::Over(share) => shared.upgrade()?.live_ended(share, LiveEnd::Over),
        Job::Store => {
            let app = shared.upgrade()?;
            app.keep_live(&mut app.inner().storage);
        }
        Job::End { user, share, limit } => {
            let client = shared.upgrade()?.live_client(user);
            // Without access there is nothing to ask with; tried again later.
            let Ok(client) = client else {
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
            let answer = client.map(|client| client.with_call_limit(limit).live_report(&report));
            // The app may be open anew: what is stored is no longer ours.
            if gate.state().closed {
                return None;
            }
            let place = (report.lat, report.lon);
            let app = shared.upgrade()?;
            app.live_answered(report.share, place, answer);
        }
    }
    Some(())
}

impl Shared {
    /// A client with the access of `user`, or why there is none.
    fn live_client(&self, user: Uuid) -> Result<SyncClient, SyncProblem> {
        let access = access_of(&self.inner(), user).map_err(|_| SyncProblem::Internal)?;
        let (server, token) = access.map_err(|e| e.unwrap_or(SyncProblem::SignedOut))?;
        SyncClient::new(&server, &token).map_err(|e| problem_of(&RoundError::Sync(e)))
    }

    /// Takes in the answer to a report, if its share still runs.
    fn live_answered(
        &self,
        share: Uuid,
        place: (f64, f64),
        answer: Result<Result<(), SyncError>, SyncProblem>,
    ) {
        let problem = match answer {
            Ok(Ok(())) => None,
            Ok(Err(SyncError::LiveEnded)) => return self.live_ended(share, LiveEnd::Elsewhere),
            Ok(Err(SyncError::NoRecipient)) => return self.live_ended(share, LiveEnd::NoRecipient),
            Ok(Err(error)) => Some(problem_of(&RoundError::Sync(error))),
            Err(problem) => Some(problem),
        };
        // The server signed this device out, and ended the share with it.
        if problem == Some(SyncProblem::SignedOut) {
            return self.live_ended(share, LiveEnd::SignedOut);
        }
        {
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
            if problem.is_none() {
                running.last_sent_ms = Some(now_ms());
            } else if !changed {
                return;
            }
            state.tell_status();
        }
        self.tell_live();
    }

    /// Takes in what the server said to the end of `share`.
    fn live_end_answered(&self, share: Uuid, answer: &Result<(), SyncError>) {
        // A server that does not know the device any more ended the share with it.
        let known = matches!(answer, Ok(()) | Err(SyncError::SignedOut));
        let mut inner = self.inner();
        let mut state = self.live.state();
        if known {
            state.ending.retain(|e| e.ended.share != share);
            drop(state);
            self.keep_live(&mut inner.storage);
        } else if let Some(ending) = state.ending.iter_mut().find(|e| e.ended.share == share) {
            // The answer may have taken longer than the pause.
            ending.next = ending.next.max(Instant::now() + END_RETRY_FIRST);
        }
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
        let (ended, kept) = {
            let mut state = self.live.state();
            if !state.active().is_some_and(|running| which(&running.share)) {
                return Ok(false);
            }
            (state.end(how, false), state.kept())
        };
        match ended {
            Some((share, how)) => store_end(&mut inner.storage, &share, how, &kept).map(|()| true),
            None => Ok(false),
        }
    }

    /// The access of `user` is gone: its share ends. `inner` as for [`Shared::end_live`].
    pub(crate) fn live_access_gone(&self, inner: &mut Inner, user: Uuid) {
        // Ended in any case; the messages are the only thing that can fail.
        let _ = self.end_live(inner, LiveEnd::SignedOut, |share| share.user == user);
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
        let before = state.owner;
        let user = state.running.as_ref().map(|running| running.share.user);
        let left = user.is_some() && user != owner && (user == before || owner.is_some());
        let ended = match left {
            true => state.end(LiveEnd::SignedOut, true),
            false => None,
        };
        state.owner = owner;
        let mut expired = false;
        if before != owner {
            if state.active().is_some_and(Running::over) {
                // Over while the app was closed: it does not come back.
                state.running = None;
                expired = true;
            } else if state.active().is_some() {
                state.leave_stale_fix();
                state.tell_status();
            }
        }
        // Perhaps with a new access.
        for ending in &mut state.ending {
            if Some(ending.ended.user) == owner {
                ending.next = Instant::now();
                ending.pause = END_RETRY_FIRST;
            }
        }
        let kept = state.kept();
        drop(state);
        // Neither keeps the account from being changed.
        if let Some((share, how)) = ended {
            let _ = store_end(&mut inner.storage, &share, how, &kept);
        } else if expired {
            let _ = kept.write(&mut inner.storage);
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
    /// fails, it is done with the next change.
    fn keep_live(&self, storage: &mut Storage) {
        let kept = self.live.state().kept();
        let _ = kept.write(storage);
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
            let told = catch_unwind(AssertUnwindSafe(|| {
                self.listener.on_live(news.status.as_ref(), news.ended);
            }));
            drop(told);
            self.live.state().telling = false;
        }
    }
}

/// Stores that `share` ended by `how`, with a message to each recipient
/// unless it was over or nobody could see it. `kept` is stored even if the
/// messages cannot be.
fn store_end(
    storage: &mut Storage,
    share: &Share,
    how: LiveEnd,
    kept: &Kept,
) -> Result<(), AppError> {
    let silent = matches!(how, LiveEnd::Over | LiveEnd::NoRecipient);
    if silent {
        return kept.write(storage);
    }
    let stored = store_messages(storage, share, false, kept);
    if stored.is_err() {
        let _ = kept.write(storage);
    }
    stored
}

/// Writes the message that `share` begins or ends to each recipient, as its
/// account, and stores `kept`: all or nothing.
fn store_messages(
    storage: &mut Storage,
    share: &Share,
    begins: bool,
    kept: &Kept,
) -> Result<(), AppError> {
    let attachment = to_json(&Attachment::Live {
        share: share.share,
        begins,
        until_ms: share.until_ms.filter(|_| begins),
    })?;
    let sent_at_ms = if begins { share.began_at_ms } else { now_ms() };
    // The share of an account that is being left is still that account's.
    let scope = storage.scope();
    storage.set_scope(Scope::Owner(share.user));
    let stored = storage.transaction(|storage| {
        for peer in &share.recipients {
            storage.add_message(&NewMessage {
                id: Uuid::now_v7(),
                chat: chat_id(share.user, *peer),
                peer: *peer,
                sent_at_ms,
                text: String::new(),
                attachment_json: Some(attachment.clone()),
            })?;
        }
        kept.write(storage)
    });
    storage.set_scope(scope);
    stored.map_err(|aborted| aborted.error)
}

/// A span of the clock; zero for one that is over.
fn millis(span_ms: i64) -> Duration {
    Duration::from_millis(u64::try_from(span_ms).unwrap_or(0))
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
    /// the server does not list, [`AppError::LiveUnsupported`] for a server
    /// that cannot do it, else what kept the server from answering.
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
            self.begin_live(&mut inner, &asked, to, lasts)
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
        recipients: Vec<Uuid>,
        lasts: Option<Duration>,
    ) -> Result<LiveStatus, AppError> {
        // Signed out or changed while the server was asked.
        if self.may_go_live(inner, &recipients)? != *asked {
            return Err(AppError::NotSignedIn);
        }
        self.shared.end_live(inner, LiveEnd::Stopped, |_| true)?;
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
        state.leave_stale_fix();
        state.tell_status();
        Ok(status)
    }

    /// Stops sending the own live position: here at once, at the server as
    /// soon as it can be reached. Each recipient gets a message. Nothing
    /// happens if none is sent. On an error it has ended all the same, only
    /// the messages are missing.
    pub fn live_stop(&self) -> Result<(), AppError> {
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

    /// The device is about to give up the access of the open account: ends
    /// its share and tells the server once, within [`CALL_LIMIT`], while that
    /// is still possible. Call with no lock held.
    pub(crate) fn end_live_before_sign_out(&self) {
        let (user, share) = {
            let mut inner = self.shared.inner();
            let Some(user) = owner(&inner.storage) else {
                return;
            };
            self.shared.live_access_gone(&mut inner, user);
            let mut state = self.shared.live.state();
            let mut ending = state.ending.iter_mut().rev();
            let Some(last) = ending.find(|e| e.ended.user == user) else {
                return;
            };
            // Tried here first, not by the thread.
            last.next = Instant::now() + CALL_LIMIT;
            (user, last.ended.share)
        };
        self.shared.live_changed();
        if let Ok(client) = self.shared.live_client(user) {
            let answer = client.with_call_limit(CALL_LIMIT).live_end(share);
            self.shared.live_end_answered(share, &answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    /// A share that began `ago_ms` ago and lasts `lasts_ms`.
    fn share(ago_ms: i64, lasts_ms: Option<i64>) -> Share {
        let began_at_ms = now_ms() - ago_ms;
        Share {
            user: Uuid::from_u128(1),
            share: Uuid::from_u128(2),
            recipients: vec![Uuid::from_u128(3)],
            began_at_ms,
            until_ms: lasts_ms.map(|lasts| began_at_ms + lasts),
        }
    }

    fn left(running: &Running) -> Option<u64> {
        // Rounded: a moment passed since it was made.
        let left = running.left(Instant::now());
        left.map(|left| (left.as_secs() + 5) / 10 * 10)
    }

    #[test]
    fn the_end_that_comes_first_counts() {
        // The clock was set ahead: less is left by it than by `Instant`.
        let ahead = Running::new(
            share(50 * MINUTE, Some(60 * MINUTE)),
            Some(millis(60 * MINUTE)),
        );
        assert_eq!(left(&ahead), Some(600));
        // It was set back.
        let back = Running::new(share(0, Some(60 * MINUTE)), Some(millis(10 * MINUTE)));
        assert_eq!(left(&back), Some(600));
        assert!(Running::new(share(0, Some(60 * MINUTE)), Some(Duration::ZERO)).over());
        assert!(Running::new(share(MINUTE, Some(MINUTE)), Some(millis(MINUTE))).over());
        assert_eq!(left(&Running::new(share(MINUTE, None), None)), None);
    }

    #[test]
    fn a_clock_set_back_before_a_restart_gives_no_more_than_the_whole_time() {
        let running = Running::kept(share(10 * MINUTE, Some(60 * MINUTE)));
        assert_eq!(left(&running), Some(3000));
        // By the clock it begins only in a day.
        let running = Running::kept(share(-24 * 60 * MINUTE, Some(60 * MINUTE)));
        assert_eq!(left(&running), Some(3600));
    }

    #[test]
    fn what_is_stored_names_no_place() {
        let kept = Kept {
            running: Some(share(0, None)),
            ending: Vec::new(),
        };
        let json = serde_json::to_value(&kept).unwrap();
        let running = json["running"].as_object().unwrap();
        let mut names: Vec<&str> = running.keys().map(String::as_str).collect();
        names.sort_unstable();
        let known = ["began_at_ms", "recipients", "share", "until_ms", "user"];
        assert_eq!(names, known);
    }
}
