//! The positions of others: when the server is asked for them, what it said
//! last, and when that is over.
//!
//! The server is asked only while the app says that its map shows
//! ([`App::live_watch`]) and an account is open: at once, when the map is
//! shown, the account is opened or a round brought a message that a live
//! position begins or ends; then often while there is something to see or the
//! messages say that somebody still shares, else rarely.
//!
//! The positions are kept in memory only, and only those of the open
//! account. An answer counts only if neither the map was hidden nor the
//! account changed since it was asked for ([`Look::holds`]).

use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, Instant};

use core_sync::error::SyncError;
use core_sync::wire::LiveSeen;
use serde::Serialize;
use uuid::Uuid;

use super::state::{CLOCK_LOOK, SILENT_LIMIT_MS, millis};
use super::{Failed, LiveTiming};
use crate::app::{Shared, now_ms};
use crate::attachments::others_share;
use crate::{App, AppError, SyncProblem};

/// Times of two answers that differ by less are the same: the way there and
/// back takes its time, and an end travels in whole seconds.
const SAME_MS: u64 = 5000;

/// Where somebody is who shares the position with the open account.
#[derive(Clone, PartialEq, Serialize)]
pub struct LivePosition {
    pub user: Uuid,
    /// Their name among the contacts; empty if they are none of them.
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub accuracy_m: Option<f32>,
    pub course_deg: Option<f32>,
    /// When it was taken, by the clock of this device.
    pub at_ms: i64,
    /// When it ends, by the clock of this device; `None`: until it is stopped.
    pub until_ms: Option<i64>,
}

// By hand: the place may not show up in a log.
impl fmt::Debug for LivePosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LivePosition")
            .field("user", &self.user)
            .field("at_ms", &self.at_ms)
            .field("until_ms", &self.until_ms)
            .finish_non_exhaustive()
    }
}

/// A position as the server told it, with its times by the clock of this
/// device.
#[derive(Clone)]
pub(super) struct Seen {
    told: LiveSeen,
    at_ms: i64,
    until_ms: Option<i64>,
    /// [`Seen::over_at_ms`] by the clock that nobody sets.
    over: Option<Instant>,
}

impl Seen {
    /// From an answer that came just now.
    pub(super) fn new(told: LiveSeen) -> Seen {
        let span = |span: u64| i64::try_from(span).unwrap_or(i64::MAX);
        let now = now_ms();
        let mut seen = Seen {
            at_ms: now.saturating_sub(span(told.age_ms)),
            until_ms: told
                .ends_in_s
                .map(|s| now.saturating_add(span(s).saturating_mul(1000))),
            over: None,
            told,
        };
        let left = millis(seen.over_at_ms().saturating_sub(now));
        seen.over = Instant::now().checked_add(left);
        seen
    }

    /// At its end; without one when nobody heard of it for too long.
    fn over_at_ms(&self) -> i64 {
        let silent = self.at_ms.saturating_add(SILENT_LIMIT_MS);
        self.until_ms.unwrap_or(silent)
    }

    /// How long it still counts, by the clock of the device and by
    /// `Instant`, whichever says less.
    fn left(&self, now: Instant) -> Duration {
        let by_clock = millis(self.over_at_ms().saturating_sub(now_ms()));
        let left = self.over.map(|over| over.saturating_duration_since(now));
        left.map_or(by_clock, |left| left.min(by_clock))
    }

    fn is_over(&self, now: Instant) -> bool {
        self.left(now).is_zero()
    }

    /// Whether `other` shows the same: only time has passed since.
    fn same(&self, other: &Seen) -> bool {
        let shown = |seen: &Seen| {
            let told = &seen.told;
            let place = (told.lat, told.lon, told.accuracy_m, told.course_deg);
            (told.user, place)
        };
        let near = |a: i64, b: i64| a.abs_diff(b) < SAME_MS;
        let ends = match (self.until_ms, other.until_ms) {
            (Some(a), Some(b)) => near(a, b),
            (a, b) => a == b,
        };
        shown(self) == shown(other) && near(self.at_ms, other.at_ms) && ends
    }
}

/// What came of asking.
pub(super) enum Answer {
    Seen(Vec<Seen>),
    /// The server knows nothing of live positions, or not this device, or
    /// the account is locked.
    Nothing,
    /// Nobody knows; what was seen stays.
    Failed,
}

impl Answer {
    pub(super) fn of(answer: Result<Vec<LiveSeen>, Failed>) -> Answer {
        match answer {
            Ok(seen) => Answer::Seen(seen.into_iter().map(Seen::new).collect()),
            Err(Failed::Refused(
                SyncError::NoSync
                | SyncError::AccountsOff
                | SyncError::SignedOut
                | SyncError::Disabled,
            )) => Answer::Nothing,
            Err(Failed::Refused(_) | Failed::NoAccess(SyncProblem::Internal)) => Answer::Failed,
            Err(Failed::NoAccess(_)) => Answer::Nothing,
        }
    }
}

/// What others share with the open account, as last heard.
pub(super) struct Look {
    /// The map shows.
    on: bool,
    /// Asked for since the last look began: due at once.
    again: bool,
    next: Instant,
    /// Raised when an answer on its way no longer counts.
    turn: u64,
    /// By user.
    seen: Vec<Seen>,
}

impl Look {
    pub(super) fn new() -> Look {
        Look {
            on: false,
            again: false,
            next: Instant::now(),
            turn: 0,
            seen: Vec::new(),
        }
    }

    pub(super) fn is_on(&self) -> bool {
        self.on
    }

    /// The map shows, or no longer does.
    pub(super) fn watch(&mut self, on: bool) {
        if self.on == on {
            return;
        }
        self.on = on;
        self.again = on;
        if !on {
            self.turn += 1;
        }
    }

    /// Whether an answer to the look `turn` still counts.
    pub(super) fn holds(&self, turn: u64) -> bool {
        self.turn == turn
    }

    /// An account was opened, perhaps the same one with a new access, or
    /// none is open now. `other`: not the one before. Returns whether what is
    /// seen changed.
    pub(super) fn scope_changed(&mut self, other: bool) -> bool {
        self.turn += 1;
        self.again = true;
        other && self.take(Vec::new())
    }

    /// The access is gone or about to go. It is not asked with for a while;
    /// after that only if the account stayed open after all. Returns whether
    /// what is seen changed.
    fn access_gone(&mut self, timing: &LiveTiming) -> bool {
        self.turn += 1;
        self.again = false;
        self.next = Instant::now() + timing.look_idle;
        self.take(Vec::new())
    }

    /// When to ask next, not before `now`; `None` while the map is hidden.
    pub(super) fn due(&self, now: Instant) -> Option<Instant> {
        self.on.then_some(match self.again {
            true => now,
            false => self.next.max(now),
        })
    }

    /// A look begins; returns its number for [`Look::holds`]. If nothing
    /// comes of it, the next one is rather late.
    pub(super) fn begin(&mut self, now: Instant, timing: &LiveTiming) -> u64 {
        self.again = false;
        self.next = now + timing.look_idle;
        self.turn
    }

    /// Takes in what came of a look that still counts. `shared`: the messages
    /// say that somebody still shares. Returns whether what is seen changed.
    fn looked(&mut self, answer: Answer, shared: bool, timing: &LiveTiming) -> bool {
        let now = Instant::now();
        let known = !matches!(answer, Answer::Nothing);
        let changed = match answer {
            Answer::Seen(seen) => self.take(seen),
            Answer::Nothing => self.take(Vec::new()),
            Answer::Failed => false,
        };
        let some = shared || self.seen.iter().any(|seen| !seen.is_over(now));
        self.next = now
            + match known && some {
                true => timing.look,
                false => timing.look_idle,
            };
        changed
    }

    /// Replaces what is seen; returns whether that shows anything else.
    fn take(&mut self, mut seen: Vec<Seen>) -> bool {
        let now = Instant::now();
        seen.retain(|seen| !seen.is_over(now));
        seen.sort_by_key(|seen| seen.told.user);
        let old = std::mem::replace(&mut self.seen, seen);
        let same = old.iter().zip(&self.seen).all(|(old, new)| old.same(new));
        old.len() != self.seen.len() || !same
    }

    /// Drops what is over; returns whether there was any.
    pub(super) fn drop_over(&mut self, now: Instant) -> bool {
        let before = self.seen.len();
        self.seen.retain(|seen| !seen.is_over(now));
        self.seen.len() != before
    }

    /// When [`Look::drop_over`] is due; the clock may be set meanwhile.
    pub(super) fn over_at(&self, now: Instant) -> Option<Instant> {
        let left = self.seen.iter().map(|seen| seen.left(now)).min()?;
        Some(now + left.min(CLOCK_LOOK))
    }

    /// What is seen at `now`.
    fn current(&self, now: Instant) -> Vec<Seen> {
        let current = self.seen.iter().filter(|seen| !seen.is_over(now));
        current.cloned().collect()
    }
}

impl Shared {
    /// Takes in the answer to the look `turn`, if it still counts.
    pub(super) fn live_looked(&self, turn: u64, answer: Answer) {
        {
            // The account changes only under this lock.
            let inner = self.inner();
            if !self.live.state().look.holds(turn) {
                return;
            }
            let shared = others_share(&inner.storage, now_ms()).unwrap_or(false);
            let mut state = self.live.state();
            // Hidden meanwhile.
            if !state.look.holds(turn) {
                return;
            }
            let timing = state.timing;
            if state.look.looked(answer, shared, &timing) {
                state.tell_seen();
            }
        }
        self.tell_live();
    }

    /// The access of `user` is gone or about to go: nobody is seen with it
    /// any more. Afterwards the caller calls `Shared::live_changed`.
    pub(super) fn look_access_gone(&self, user: Uuid) {
        let mut state = self.live.state();
        let timing = state.timing;
        if state.owner == Some(user) && state.look.access_gone(&timing) {
            state.tell_seen();
        }
    }

    /// A round of `user` brought a message of somebody else that a live
    /// position begins or ends. Call with no lock held.
    pub(crate) fn live_message_came(&self, user: Uuid) {
        {
            let mut state = self.live.state();
            if state.owner != Some(user) {
                return;
            }
            state.look.again = true;
        }
        self.live.wake();
    }
}

impl App {
    /// The app shows a map (`true`), or no longer does: the positions others
    /// share are fetched only meanwhile, for whichever account is open.
    /// Returns at once; `AppListener::on_live_positions` tells of changes.
    /// An end of the own one that the server does not know yet is tried again
    /// when the map comes back.
    pub fn live_watch(&self, on: bool) {
        {
            let mut state = self.shared.live.state();
            if on && !state.look.is_on() {
                state.retry_ends();
            }
            state.look.watch(on);
        }
        self.shared.live.wake();
    }

    /// Where those are who share their position with the open account, by
    /// name, as last heard; never one that is over, and nobody while signed
    /// out.
    pub fn live_positions(&self) -> Result<Vec<LivePosition>, AppError> {
        let inner = self.shared.inner();
        let seen = self.shared.live.state().look.current(Instant::now());
        if seen.is_empty() {
            return Ok(Vec::new());
        }
        let contacts = inner.storage.contacts()?.into_iter();
        drop(inner);
        let mut names: HashMap<Uuid, String> = contacts.map(|row| (row.id, row.display)).collect();
        let positions = seen.into_iter().map(|seen| LivePosition {
            user: seen.told.user,
            name: names.remove(&seen.told.user).unwrap_or_default(),
            lat: seen.told.lat,
            lon: seen.told.lon,
            accuracy_m: seen.told.accuracy_m,
            course_deg: seen.told.course_deg,
            at_ms: seen.at_ms,
            until_ms: seen.until_ms,
        });
        let mut positions: Vec<LivePosition> = positions.collect();
        positions.sort_by(|a, b| (&a.name, a.user).cmp(&(&b.name, b.user)));
        Ok(positions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(user: u128, age_ms: u64, ends_in_s: Option<u64>) -> LiveSeen {
        LiveSeen {
            user: Uuid::from_u128(user),
            lat: 47.0,
            lon: 11.0,
            accuracy_m: None,
            course_deg: None,
            age_ms,
            ends_in_s,
        }
    }

    fn answer(told: LiveSeen) -> Answer {
        Answer::of(Ok(vec![told]))
    }

    fn refused(error: SyncError) -> Answer {
        Answer::of(Err(Failed::Refused(error)))
    }

    /// The map shows; then each answer, whether somebody shares by the
    /// messages, whether that changed anything, and whether it goes on often.
    fn after(steps: Vec<(Answer, bool, bool, bool)>) -> Look {
        let timing = LiveTiming::default();
        let mut look = Look::new();
        look.watch(true);
        for (n, (answer, shared, changes, often)) in steps.into_iter().enumerate() {
            let now = Instant::now();
            look.begin(now, &timing);
            assert_eq!(look.looked(answer, shared, &timing), changes, "{n}");
            let pause = look.due(now).unwrap() - now;
            assert_eq!(pause < timing.look_idle, often, "{n}");
            assert!(pause >= timing.look, "{n}");
        }
        look
    }

    #[test]
    fn often_only_while_there_is_something_to_see() {
        let one = || answer(told(1, 0, None));
        let none = || Answer::Seen(Vec::new());
        let failed = || refused(SyncError::Unreachable);
        let old = || refused(SyncError::NoSync);
        let locked = || refused(SyncError::Disabled);
        after(vec![
            (none(), false, false, false),
            (none(), true, false, true),
            (failed(), false, false, false),
            (failed(), true, false, true),
            (one(), false, true, true),
            // What was seen stays after an error.
            (failed(), false, false, true),
            // A server without live positions, whatever the messages say.
            (old(), true, true, false),
            (old(), true, false, false),
            // Nor does a locked account see anybody.
            (one(), false, true, true),
            (locked(), true, true, false),
        ]);
    }

    #[test]
    fn only_what_shows_is_a_change() {
        const HOUR: Option<u64> = Some(3600);
        let mut moved = told(1, 0, HOUR);
        moved.lat = 47.1;
        let moved_on = LiveSeen {
            age_ms: 2000,
            ..moved.clone()
        };
        after(vec![
            (answer(told(1, 60_000, HOUR)), false, true, true),
            // The same report, looked at a moment later.
            (answer(told(1, 60_500, HOUR)), false, false, true),
            // Taken anew at the same place: it is not old any more.
            (answer(told(1, 0, HOUR)), false, true, true),
            (answer(moved), false, true, true),
            (answer(moved_on), false, false, true),
            (answer(told(1, 0, Some(7200))), false, true, true),
            (answer(told(1, 0, None)), false, true, true),
            (answer(told(2, 0, None)), false, true, true),
        ]);
    }

    #[test]
    fn without_an_end_it_goes_twelve_hours_after_it_was_taken() {
        let limit = u64::try_from(SILENT_LIMIT_MS).unwrap();
        let mut look = after(vec![
            (answer(told(1, limit - 60_000, None)), false, true, true),
            (refused(SyncError::Unreachable), false, false, true),
        ]);
        let now = Instant::now();
        let later = now + Duration::from_secs(60);
        assert_eq!((look.current(now).len(), look.current(later).len()), (1, 0));
        // The clock is looked at before that.
        assert!(look.over_at(now).unwrap() <= now + CLOCK_LOOK);
        assert!(!look.drop_over(now));
        assert!(look.drop_over(later));
        assert!(look.over_at(later).is_none());
        // One that is too old already is not shown at all.
        after(vec![(answer(told(1, limit, None)), false, false, false)]);
    }

    #[test]
    fn what_is_asked_for_during_a_look_follows_it_at_once() {
        let timing = LiveTiming::default();
        let mut look = Look::new();
        let now = Instant::now();
        assert!(look.due(now).is_none());
        look.watch(true);
        let turn = look.begin(now, &timing);
        look.again = true;
        assert!(look.holds(turn));
        look.looked(Answer::Seen(Vec::new()), false, &timing);
        assert_eq!(look.due(now), Some(now));

        // Hidden, or another account: the answer no longer counts.
        let turn = look.begin(now, &timing);
        look.watch(false);
        look.watch(true);
        assert!(!look.holds(turn));
        let turn = look.begin(now, &timing);
        look.scope_changed(false);
        assert!(!look.holds(turn));
        // Nor after a sign-out, and then nobody is asked for a while.
        let turn = look.begin(now, &timing);
        look.again = true;
        look.access_gone(&timing);
        assert!(!look.holds(turn));
        assert!(look.due(now).unwrap() >= now + timing.look_idle);
    }
}
