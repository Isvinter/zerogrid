//! What runs, what is due next ([`State::next`]) and what of it is stored.
//! Nothing here asks the server, calls the listener or takes a lock.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use core_storage::{NewMessage, Scope, Storage, StorageError};
use core_sync::chat::chat_id;
use core_sync::content::Attachment;
use core_sync::wire::{LIVE_LONGEST_S, LIVE_SILENT_S, LiveReport};
use core_track::geo::haversine_m;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::look::Look;
use super::{CALL_LIMIT, LiveEnd, LiveStatus, LiveTiming};
use crate::app::now_ms;
use crate::attachments::to_json;
use crate::{AppError, SyncProblem};

/// Settings key of the share that runs and the ends the server does not know.
const SETTING: &str = "live.share";
/// A share is over, here, at the server and for whoever sees it, this long
/// after the server last took a report of it.
pub(crate) const SILENT_LIMIT_MS: i64 = LIVE_SILENT_S as i64 * 1000;
/// No end of a share is further off.
pub(crate) const LONGEST_MS: i64 = LIVE_LONGEST_S as i64 * 1000;
/// The server's twelve hours begin a moment before those counted here: a
/// share it refuses this close to their end ended by them.
const SILENT_SOON: Duration = Duration::from_secs(5 * 60);
/// That the server took a report is stored this often at most. After a
/// restart a share ends by silence that much too early at worst.
const KEEP_TAKEN_MS: i64 = 10 * 60 * 1000;
/// A report on its way may reach the server this much after an end here.
const LATE_MS: i64 = 60_000;
/// A fix known when a share begins is reported only if it is younger.
const FRESH: Duration = Duration::from_secs(60);
/// The pauses after an end the server did not take, doubled each time.
pub(super) const END_RETRY_FIRST: Duration = Duration::from_secs(5);
const END_RETRY_MAX: Duration = Duration::from_secs(60);
/// While there is a share or a position of others, the clock is looked at
/// this often: it may have been set, and `Instant` may stand still while the
/// device sleeps.
pub(super) const CLOCK_LOOK: Duration = Duration::from_secs(15);

/// A share as it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Share {
    pub(super) user: Uuid,
    pub(super) share: Uuid,
    pub(super) recipients: Vec<Uuid>,
    pub(super) began_at_ms: i64,
    pub(super) until_ms: Option<i64>,
    /// When the server last took a report; what is stored of it may be up to
    /// [`KEEP_TAKEN_MS`] older. Missing in what earlier versions stored.
    #[serde(default)]
    pub(super) last_taken_ms: Option<i64>,
}

/// An end the server does not know yet, as it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct EndedShare {
    pub(super) user: Uuid,
    pub(super) share: Uuid,
    /// From then on the server has forgotten it by itself.
    gone_at_ms: i64,
    /// Until shortly before then the server may show the last position,
    /// although the sender ended it.
    #[serde(default)]
    shown: bool,
}

/// What `live.share` holds.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub(super) running: Option<Share>,
    pub(super) ending: Vec<EndedShare>,
}

impl Kept {
    /// Nothing for a value that cannot be read.
    pub(crate) fn read(storage: &Storage) -> Result<Kept, StorageError> {
        let value = storage.setting(SETTING)?;
        let kept = value.and_then(|json| serde_json::from_str(&json).ok());
        Ok(kept.unwrap_or_default())
    }

    pub(super) fn write(&self, storage: &mut Storage) -> Result<(), AppError> {
        match self.running.is_none() && self.ending.is_empty() {
            true => storage.delete_setting(SETTING)?,
            false => storage.set_setting(SETTING, &to_json(self)?, now_ms())?,
        }
        Ok(())
    }
}

/// The last report that was tried.
pub(super) struct Tried {
    /// The number of its fix.
    fix: u64,
    pub(super) at: Instant,
    /// Where the server has the device, if it took the report.
    pub(super) place: Option<(f64, f64)>,
}

/// The share that runs, or waits for its account to be opened again.
pub(super) struct Running {
    pub(super) share: Share,
    /// `Share::until_ms` by the clock that nobody sets.
    until: Option<Instant>,
    /// [`Running::silent_ms`] by the clock that nobody sets.
    silent: Instant,
    /// `Share::last_taken_ms` as it was stored last.
    stored_taken_ms: Option<i64>,
    /// The server may have a position of it.
    reported: bool,
    /// The number of a fix too old to begin with.
    stale: Option<u64>,
    pub(super) tried: Option<Tried>,
    pub(super) last_sent_ms: Option<i64>,
    pub(super) problem: Option<SyncProblem>,
}

impl Running {
    /// `lasts`: from now on, at most.
    pub(super) fn new(share: Share, lasts: Option<Duration>) -> Running {
        let now = Instant::now();
        Running {
            until: lasts.and_then(|lasts| now.checked_add(lasts)),
            silent: now + millis(SILENT_LIMIT_MS),
            stored_taken_ms: share.last_taken_ms,
            reported: false,
            share,
            stale: None,
            tried: None,
            last_sent_ms: None,
            problem: None,
        }
    }

    /// One of an earlier run of the program. A clock set back meanwhile does
    /// not give it more than the whole time once chosen.
    pub(super) fn kept(share: Share) -> Running {
        let lasts = share.until_ms.map(|until| {
            let left = until.saturating_sub(now_ms());
            millis(left.min(until.saturating_sub(share.began_at_ms)))
        });
        let mut running = Running::new(share, lasts);
        let silent = running.silent_ms().saturating_sub(now_ms());
        running.silent = Instant::now() + millis(silent.min(SILENT_LIMIT_MS));
        running.reported = true;
        running
    }

    /// When it ends unless the server takes another report before.
    fn silent_ms(&self) -> i64 {
        let heard = self.share.last_taken_ms.unwrap_or(self.share.began_at_ms);
        heard.saturating_add(SILENT_LIMIT_MS)
    }

    /// The server took a report just now. Returns whether that is to be
    /// stored.
    pub(super) fn taken(&mut self) -> bool {
        let now = now_ms();
        self.share.last_taken_ms = Some(now);
        self.silent = Instant::now() + millis(SILENT_LIMIT_MS);
        let stored = self.stored_taken_ms;
        let store = stored.is_none_or(|stored| now.abs_diff(stored) >= KEEP_TAKEN_MS as u64);
        if store {
            self.stored_taken_ms = Some(now);
        }
        store
    }

    /// How long it still runs by its own end, by the clock of the device and
    /// by `Instant`, whichever says less; `None` without an end.
    fn until_left(&self, now: Instant) -> Option<Duration> {
        let by_clock = millis(self.share.until_ms?.saturating_sub(now_ms()));
        let left = self.until.map(|until| until.saturating_duration_since(now));
        Some(left.map_or(by_clock, |left| left.min(by_clock)))
    }

    /// How long the server may still stay silent, measured like that.
    fn silent_left(&self, now: Instant) -> Duration {
        let by_clock = millis(self.silent_ms().saturating_sub(now_ms()));
        by_clock.min(self.silent.saturating_duration_since(now))
    }

    /// How long it still runs.
    fn left(&self, now: Instant) -> Duration {
        let silent = self.silent_left(now);
        self.until_left(now).map_or(silent, |left| left.min(silent))
    }

    /// How long the server may go on showing it after it ended here by
    /// `how`: what the clock that says more has left, as one of them may have
    /// been set. Whether the server took a report whose answer got lost is
    /// not known, so without an end it is the whole time.
    fn at_server(&self, how: LiveEnd) -> Duration {
        let (end_ms, end) = match (how, self.share.until_ms) {
            (LiveEnd::Silent, _) => (self.silent_ms(), Some(self.silent)),
            (_, Some(until_ms)) => (until_ms, self.until),
            (_, None) => return millis(SILENT_LIMIT_MS),
        };
        let by_clock = millis(end_ms.saturating_sub(now_ms()));
        let left = end.map(|end| end.saturating_duration_since(Instant::now()));
        left.map_or(by_clock, |left| left.max(by_clock))
    }

    pub(super) fn over(&self) -> bool {
        self.ended().is_some()
    }

    /// How it ended by itself, if it did.
    pub(super) fn ended(&self) -> Option<LiveEnd> {
        let now = Instant::now();
        if self.until_left(now).is_some_and(|left| left.is_zero()) {
            return Some(LiveEnd::Over);
        }
        let silent = self.silent_left(now).is_zero();
        silent.then_some(LiveEnd::Silent)
    }

    /// Why the server says that it is over.
    pub(super) fn refused(&self) -> LiveEnd {
        match self.silent_left(Instant::now()) <= SILENT_SOON {
            true => LiveEnd::Silent,
            false => LiveEnd::Elsewhere,
        }
    }

    pub(super) fn status(&self) -> LiveStatus {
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
pub(super) struct Ending {
    pub(super) ended: EndedShare,
    pub(super) next: Instant,
    /// Between the next try and the one after it.
    pub(super) pause: Duration,
    /// Its account was left just now: tried once all the same.
    farewell: bool,
    /// `EndedShare::gone_at_ms` by the clock that nobody sets.
    gone: Option<Instant>,
    pub(super) tried: bool,
}

impl Ending {
    pub(super) fn new(ended: EndedShare, farewell: bool) -> Ending {
        let gone_in = millis(ended.gone_at_ms.saturating_sub(now_ms()));
        Ending {
            gone: Instant::now().checked_add(gone_in),
            tried: false,
            ended,
            next: Instant::now(),
            pause: END_RETRY_FIRST,
            farewell,
        }
    }

    /// Nothing is left to tell the server: it was tried, and by both clocks
    /// the server has forgotten the share by itself.
    fn done(&self, now: Instant) -> bool {
        let gone = self.gone.is_some_and(|gone| gone <= now);
        self.tried && gone && self.ended.gone_at_ms <= now_ms()
    }

    /// By one of the clocks the server may still show the last position.
    fn shown(&self, now: Instant) -> bool {
        let late = millis(LATE_MS);
        let gone = self.gone.is_some_and(|gone| gone <= now + late);
        let shown = !gone || self.ended.gone_at_ms > now_ms().saturating_add(LATE_MS);
        self.ended.shown && shown
    }
}

/// The newest fix.
pub(super) struct Newest {
    /// Fixes are counted from 1.
    pub(super) number: u64,
    pub(super) lat: f64,
    pub(super) lon: f64,
    pub(super) accuracy_m: Option<f32>,
    pub(super) course_deg: Option<f32>,
    /// How old it was when it arrived.
    pub(super) age: Duration,
    pub(super) at: Instant,
}

impl Newest {
    fn age(&self, now: Instant) -> Duration {
        self.age
            .saturating_add(now.saturating_duration_since(self.at))
    }
}

/// What the listener is to hear.
#[derive(PartialEq)]
pub(super) enum News {
    /// Of the own position.
    Own {
        status: Option<LiveStatus>,
        ended: Option<LiveEnd>,
    },
    /// The positions of others changed.
    Seen,
}

/// What the thread does next.
pub(super) enum Job {
    /// This share is over by itself, and how.
    Over(Uuid, LiveEnd),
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
    /// A position of others is over: there is news to tell.
    Tell,
    /// Ask for the positions of others; `turn` as for [`Look::holds`].
    Look {
        user: Uuid,
        turn: u64,
        limit: Duration,
    },
}

pub(super) struct State {
    pub(super) timing: LiveTiming,
    /// The thread was started.
    pub(super) thread: bool,
    pub(super) closed: bool,
    /// The open account.
    pub(super) owner: Option<Uuid>,
    pub(super) running: Option<Running>,
    pub(super) ending: Vec<Ending>,
    pub(super) newest: Option<Newest>,
    pub(super) news: VecDeque<News>,
    /// Somebody is at the listener and will hand over what comes meanwhile.
    pub(super) telling: bool,
    /// Raised by every start and stop: a start that waits for the server
    /// counts only if it is still the last one.
    pub(super) orders: u64,
    /// [`State::kept`] could not be stored: when that is tried again, and the
    /// pause after it.
    pub(super) unsaved: Option<(Instant, Duration)>,
    /// The positions of others.
    pub(super) look: Look,
}

impl State {
    /// With what an earlier run of the program left.
    pub(super) fn new(kept: Kept) -> State {
        let ending = kept.ending.into_iter();
        State {
            timing: LiveTiming::default(),
            thread: false,
            closed: false,
            owner: None,
            running: kept.running.map(Running::kept),
            ending: ending.map(|ended| Ending::new(ended, false)).collect(),
            newest: None,
            news: VecDeque::new(),
            telling: false,
            orders: 0,
            unsaved: None,
            look: Look::new(),
        }
    }

    /// The share of the open account.
    pub(super) fn active(&self) -> Option<&Running> {
        let running = self.running.as_ref();
        running.filter(|running| Some(running.share.user) == self.owner)
    }

    pub(super) fn active_mut(&mut self) -> Option<&mut Running> {
        let owner = self.owner;
        let running = self.running.as_mut();
        running.filter(|running| Some(running.share.user) == owner)
    }

    pub(super) fn runs(&self, share: Uuid) -> bool {
        self.active().is_some_and(|r| r.share.share == share)
    }

    pub(super) fn kept(&self) -> Kept {
        Kept {
            running: self.running.as_ref().map(|r| r.share.clone()),
            ending: self.ending.iter().map(|e| e.ended.clone()).collect(),
        }
    }

    /// Whether [`State::kept`] is stored now.
    pub(super) fn stored(&mut self, stored: bool) {
        let soon = (Instant::now() + END_RETRY_FIRST, END_RETRY_FIRST);
        self.unsaved = match stored {
            true => None,
            false => self.unsaved.or(Some(soon)),
        };
    }

    /// Whether the server may still show the position of an ended share of
    /// the open account, because it does not know of the end yet.
    pub(super) fn ending_shown(&self, now: Instant) -> bool {
        let mut own = self.ending.iter();
        own.any(|ending| Some(ending.ended.user) == self.owner && ending.shown(now))
    }

    /// The ends of the open account the server does not know are tried again
    /// at once.
    pub(super) fn retry_ends(&mut self) {
        for ending in &mut self.ending {
            if Some(ending.ended.user) == self.owner {
                ending.next = Instant::now();
                ending.pause = END_RETRY_FIRST;
            }
        }
    }

    /// `user` has no access any more: a removed device shows nothing at the
    /// server, and after a sign-out no network helps. So nobody is told to
    /// wait for an end to get through. Returns whether that changed any.
    pub(super) fn hide_ends(&mut self, user: Uuid) -> bool {
        let mut hidden = false;
        for ending in self.ending.iter_mut().filter(|e| e.ended.user == user) {
            hidden |= std::mem::take(&mut ending.ended.shown);
        }
        if hidden && self.owner == Some(user) {
            self.tell_status();
        }
        hidden
    }

    /// Keeps the ends `which` names. If that leaves none of the open account,
    /// the listener hears it: [`State::ending_shown`] may have changed.
    /// Returns whether any went.
    pub(super) fn keep_ends(&mut self, which: impl Fn(&Ending) -> bool) -> bool {
        let owner = self.owner;
        let own = |ending: &Ending| Some(ending.ended.user) == owner;
        let (ends, waited) = (self.ending.len(), self.ending.iter().any(own));
        self.ending.retain(which);
        if waited && !self.ending.iter().any(own) {
            self.tell_status();
        }
        self.ending.len() != ends
    }

    pub(super) fn tell_status(&mut self) {
        let status = self.active().map(Running::status);
        self.news.push_back(News::Own {
            status,
            ended: None,
        });
    }

    /// The positions of others changed; once is enough for what the listener
    /// has not heard yet.
    pub(super) fn tell_seen(&mut self) {
        if !self.news.iter().any(|news| matches!(news, News::Seen)) {
            self.news.push_back(News::Seen);
        }
    }

    /// The share that begins to run now does not begin with an old fix.
    pub(super) fn leave_stale_fix(&mut self) {
        let old = |fix: &&Newest| fix.age(Instant::now()) >= FRESH;
        let stale = self.newest.as_ref().filter(old).map(|fix| fix.number);
        if let Some(running) = self.active_mut() {
            running.stale = stale;
        }
    }

    /// The account `owner` is open from now on, perhaps with a new access.
    /// Returns the share that ended by that: one of another account, also one
    /// left by an earlier run of the program as soon as somebody signs in, or
    /// the own one if its time was over while the app was closed.
    pub(super) fn scope_changed(&mut self, owner: Option<Uuid>) -> Option<(Share, LiveEnd)> {
        let before = self.owner;
        let user = self.running.as_ref().map(|running| running.share.user);
        let left = user.is_some() && user != owner && (user == before || owner.is_some());
        // Not shown yet, so the listener does not hear of it.
        let expired =
            before != owner && user == owner && self.running.as_ref().is_some_and(Running::over);
        let ended = match left || expired {
            true => self.end(LiveEnd::SignedOut, left),
            false => None,
        };
        self.owner = owner;
        if before != owner && self.active().is_some() {
            self.leave_stale_fix();
            self.tell_status();
        }
        if self.look.scope_changed(before != owner) {
            self.tell_seen();
        }
        self.retry_ends();
        ended
    }

    /// Takes out the share, whoever's it is: from here on nothing reports it.
    /// One whose time was over anyway ended by that, unless it was stopped:
    /// it was still shown as running. `farewell` as in [`Ending`].
    pub(super) fn end(&mut self, how: LiveEnd, farewell: bool) -> Option<(Share, LiveEnd)> {
        let shown = self.active().is_some();
        let running = self.running.take()?;
        let how = match running.ended() {
            Some(itself) if how != LiveEnd::Stopped => itself,
            _ => how,
        };
        let at_server = i64::try_from(running.at_server(how).as_millis()).unwrap_or(i64::MAX);
        let share = running.share;
        // Those two the server ended. After its time it has ended it too,
        // unless a clock ran wrong.
        if !matches!(how, LiveEnd::Elsewhere | LiveEnd::NoRecipient) {
            let ended = EndedShare {
                user: share.user,
                share: share.share,
                gone_at_ms: now_ms().saturating_add(at_server).saturating_add(LATE_MS),
                shown: running.reported && !matches!(how, LiveEnd::Over | LiveEnd::Silent),
            };
            self.ending.push(Ending::new(ended, farewell));
        }
        if shown {
            self.news.push_back(News::Own {
                status: None,
                ended: Some(how),
            });
        }
        Some((share, how))
    }

    /// What is due now, or when to look again; `None` once something changes.
    pub(super) fn next(&mut self, now: Instant) -> Result<Job, Option<Instant>> {
        let mut wake: Option<Instant> = None;
        let mut look_at = |at: Instant| wake = Some(wake.map_or(at, |wake| wake.min(at)));
        let mut limit = CALL_LIMIT;
        if let Some(running) = self.active() {
            if let Some(how) = running.ended() {
                return Ok(Job::Over(running.share.share, how));
            }
            let left = running.left(now);
            look_at(now + left.min(CLOCK_LOOK));
            // A request does not keep the end waiting.
            limit = left.clamp(Duration::from_secs(1), CALL_LIMIT);
        }

        if self.keep_ends(|ending| !ending.done(now)) {
            return Ok(Job::Store);
        }
        if let Some((at, pause)) = self.unsaved {
            if at <= now {
                let longer = pause.saturating_mul(2).min(END_RETRY_MAX);
                self.unsaved = Some((now + pause, longer));
                return Ok(Job::Store);
            }
            look_at(at);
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
            ending.tried = true;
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
            } else {
                running.reported = true;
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
                    ends_in_s: running.until_left(now).map(|left| whole(left).max(1)),
                };
                return Ok(Job::Report {
                    user: running.share.user,
                    report,
                    limit,
                });
            }
        }

        if self.look.drop_over(now) {
            self.tell_seen();
            return Ok(Job::Tell);
        }
        if let Some(at) = self.look.over_at(now) {
            look_at(at);
        }
        if let Some(user) = owner
            && let Some(at) = self.look.due(now)
        {
            if at <= now {
                let turn = self.look.begin(now, &self.timing);
                return Ok(Job::Look { user, turn, limit });
            }
            look_at(at);
        }
        Err(wake)
    }
}

/// Stores that `share` ended by `how`, with a message to each recipient
/// unless it was over or nobody could see it. `kept` is stored even if the
/// messages cannot be.
pub(super) fn store_end(
    storage: &mut Storage,
    share: &Share,
    how: LiveEnd,
    kept: &Kept,
) -> Result<(), AppError> {
    let unsaid = matches!(how, LiveEnd::Over | LiveEnd::Silent | LiveEnd::NoRecipient);
    if unsaid {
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
pub(super) fn store_messages(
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
pub(super) fn millis(span_ms: i64) -> Duration {
    Duration::from_millis(u64::try_from(span_ms).unwrap_or(0))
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
            last_taken_ms: None,
        }
    }

    /// Rounded: a moment passed since it was made.
    fn rounded(left: Duration) -> u64 {
        (left.as_secs() + 5) / 10 * 10
    }

    fn left(running: &Running) -> u64 {
        rounded(running.left(Instant::now()))
    }

    #[test]
    fn the_end_that_comes_first_counts() {
        // The clock was set ahead: less is left by it than by `Instant`.
        let ahead = Running::new(
            share(50 * MINUTE, Some(60 * MINUTE)),
            Some(millis(60 * MINUTE)),
        );
        assert_eq!(left(&ahead), 600);
        // It was set back.
        let back = Running::new(share(0, Some(60 * MINUTE)), Some(millis(10 * MINUTE)));
        assert_eq!(left(&back), 600);
        assert!(Running::new(share(0, Some(60 * MINUTE)), Some(Duration::ZERO)).over());
        assert!(Running::new(share(MINUTE, Some(MINUTE)), Some(millis(MINUTE))).over());
        let open = Running::new(share(MINUTE, None), None);
        assert_eq!(open.until_left(Instant::now()), None);
    }

    #[test]
    fn a_clock_set_back_before_a_restart_gives_no_more_than_the_whole_time() {
        let running = Running::kept(share(10 * MINUTE, Some(60 * MINUTE)));
        assert_eq!(left(&running), 3000);
        // By the clock it begins only in a day.
        let running = Running::kept(share(-24 * 60 * MINUTE, Some(60 * MINUTE)));
        assert_eq!(left(&running), 3600);
    }

    const HOUR: i64 = 60 * MINUTE;

    #[test]
    fn twelve_hours_without_a_taken_report_end_it() {
        // Never taken: from the begin, whatever its end.
        for lasts in [None, Some(20 * HOUR)] {
            let running = Running::kept(share(11 * HOUR, lasts));
            assert_eq!((left(&running), running.ended()), (3600, None));
            let running = Running::kept(share(12 * HOUR, lasts));
            assert_eq!(running.ended(), Some(LiveEnd::Silent));
        }
        // Taken since: from then, also after a restart.
        let mut taken = share(30 * HOUR, None);
        taken.last_taken_ms = Some(now_ms() - 2 * HOUR);
        assert_eq!(left(&Running::kept(taken.clone())), 10 * 3600);
        taken.last_taken_ms = Some(now_ms() - 12 * HOUR);
        assert_eq!(Running::kept(taken).ended(), Some(LiveEnd::Silent));
        // Its own end comes first.
        let running = Running::kept(share(13 * HOUR, Some(HOUR)));
        assert_eq!(running.ended(), Some(LiveEnd::Over));
        // A clock set back does not give it more.
        let running = Running::kept(share(-5 * HOUR, None));
        assert_eq!(left(&running), 12 * 3600);

        // A taken report begins the twelve hours anew, by both clocks.
        let mut running = Running::kept(share(11 * HOUR, None));
        running.silent = Instant::now();
        assert!(running.ended().is_some());
        assert!(running.taken());
        assert_eq!(left(&running), 12 * 3600);
        // It is stored now and then only.
        assert!(!running.taken());
        running.stored_taken_ms = Some(now_ms() - KEEP_TAKEN_MS);
        assert!(running.taken());
    }

    #[test]
    fn a_share_of_before_is_still_read() {
        let mut json = serde_json::to_value(Kept {
            running: Some(share(0, None)),
            ending: vec![EndedShare {
                user: Uuid::from_u128(1),
                share: Uuid::from_u128(4),
                gone_at_ms: 5,
                shown: true,
            }],
        })
        .unwrap();
        let removed = json["running"].as_object_mut().unwrap();
        assert!(removed.remove("last_taken_ms").is_some());
        let removed = json["ending"][0].as_object_mut().unwrap();
        assert!(removed.remove("shown").is_some());
        let kept: Kept = serde_json::from_value(json).unwrap();
        assert_eq!(kept.running.unwrap().last_taken_ms, None);
        assert!(!kept.ending[0].shown);
    }

    #[test]
    fn silence_ends_like_the_time() {
        let mut state = State::new(Kept::default());
        state.scope_changed(Some(Uuid::from_u128(1)));
        state.running = Some(Running::kept(share(12 * HOUR, None)));
        let job = state.next(Instant::now());
        assert!(matches!(job, Ok(Job::Over(_, LiveEnd::Silent))));
        // Also if something else ends it at that moment.
        let (_, how) = state.end(LiveEnd::Elsewhere, false).unwrap();
        assert_eq!(how, LiveEnd::Silent);
        // The server is told once, and nobody waits for that.
        assert!(!state.ending_shown(Instant::now()));
        let now = Instant::now();
        assert!(matches!(state.next(now), Ok(Job::End { .. })));
        assert!(state.ending[0].ended.gone_at_ms <= now_ms() + LATE_MS);
    }

    /// Ended by `how` after a report, if `reported`.
    fn ended(how: LiveEnd, reported: bool) -> State {
        let mut state = State::new(Kept::default());
        state.scope_changed(Some(Uuid::from_u128(1)));
        let mut running = Running::new(share(0, None), None);
        running.reported = reported;
        state.running = Some(running);
        state.end(how, false);
        state
    }

    #[test]
    fn an_end_waits_only_while_the_server_may_show_the_place() {
        let now = Instant::now();
        assert!(ended(LiveEnd::Stopped, true).ending_shown(now));
        assert!(!ended(LiveEnd::Stopped, false).ending_shown(now));
        assert!(!ended(LiveEnd::Elsewhere, true).ending_shown(now));
        assert!(!ended(LiveEnd::Over, true).ending_shown(now));

        // Also after a restart, and only for the account that is open.
        let mut state = State::new(ended(LiveEnd::Stopped, true).kept());
        assert!(!state.ending_shown(now));
        state.scope_changed(Some(Uuid::from_u128(1)));
        assert!(state.ending_shown(now));
        state.scope_changed(Some(Uuid::from_u128(9)));
        assert!(!state.ending_shown(now));

        // Until the server has forgotten it by itself; that is told.
        let mut state = ended(LiveEnd::Stopped, true);
        state.ending[0].ended.gone_at_ms = now_ms() + LATE_MS;
        state.ending[0].gone = Instant::now().checked_add(millis(LATE_MS));
        assert!(!state.ending_shown(Instant::now()));
        state.news.clear();
        state.ending[0].ended.gone_at_ms = now_ms();
        state.ending[0].tried = true;
        let later = Instant::now() + millis(LATE_MS);
        assert!(matches!(state.next(later), Ok(Job::Store)));
        let news = state.news.pop_front();
        let through = News::Own {
            status: None,
            ended: None,
        };
        assert!(news == Some(through));
    }

    #[test]
    fn an_end_that_waits_is_tried_at_once_when_asked() {
        let mut state = ended(LiveEnd::Stopped, true);
        let now = Instant::now();
        for _ in 0..8 {
            let next = state.ending[0].next.max(now);
            assert!(matches!(state.next(next), Ok(Job::End { .. })));
            assert!(state.ending[0].pause <= END_RETRY_MAX);
        }
        assert!(matches!(state.next(now), Err(Some(_))));
        state.retry_ends();
        assert!(matches!(state.next(Instant::now()), Ok(Job::End { .. })));
        assert_eq!(state.ending[0].pause, END_RETRY_FIRST * 2);
    }

    /// Shown as running, with ten minutes left by `Instant`; but the clock was
    /// set ahead, and by it the time is over.
    fn after_a_jump() -> State {
        let mut state = State::new(Kept::default());
        state.scope_changed(Some(Uuid::from_u128(1)));
        let share = share(50 * MINUTE, Some(10 * MINUTE));
        state.running = Some(Running::new(share, Some(millis(10 * MINUTE))));
        state
    }

    /// The server is told of the end, and again: it may still show the place.
    fn assert_told_until_the_server_is_done(state: &mut State) {
        let now = Instant::now();
        assert!(matches!(state.next(now), Ok(Job::End { .. })));
        assert!(matches!(state.next(now), Err(Some(_))));
        let later = now + END_RETRY_FIRST;
        assert!(matches!(state.next(later), Ok(Job::End { .. })));
    }

    #[test]
    fn a_clock_set_ahead_ends_it_at_the_server_too() {
        let mut state = after_a_jump();
        assert!(matches!(
            state.next(Instant::now()),
            Ok(Job::Over(_, LiveEnd::Over))
        ));
        let (_, how) = state.end(LiveEnd::Over, false).unwrap();
        assert_eq!(how, LiveEnd::Over);
        assert_told_until_the_server_is_done(&mut state);
    }

    #[test]
    fn a_stop_after_the_clock_was_set_ahead_is_a_stop() {
        let mut state = after_a_jump();
        let (_, how) = state.end(LiveEnd::Stopped, false).unwrap();
        assert_eq!(how, LiveEnd::Stopped);
        let news = state.news.pop_front().unwrap();
        let stopped = matches!(
            news,
            News::Own {
                status: None,
                ended: Some(LiveEnd::Stopped)
            }
        );
        assert!(stopped);
        assert_told_until_the_server_is_done(&mut state);
    }

    #[test]
    fn one_found_over_on_reopening_ends_at_the_server_silently() {
        let mut state = State::new(Kept {
            running: Some(share(50 * MINUTE, Some(10 * MINUTE))),
            ending: Vec::new(),
        });
        let (_, how) = state.scope_changed(Some(Uuid::from_u128(1))).unwrap();
        assert_eq!(how, LiveEnd::Over);
        assert!(state.running.is_none() && state.news.is_empty());
        assert_eq!(state.kept().ending.len(), 1);
        assert!(matches!(state.next(Instant::now()), Ok(Job::End { .. })));
    }

    #[test]
    fn locking_without_a_share_closes_the_account_too() {
        let mut state = State::new(Kept::default());
        state.scope_changed(Some(Uuid::from_u128(1)));
        assert!(state.scope_changed(None).is_none());
        assert_eq!(state.owner, None);
    }

    #[test]
    fn an_end_is_dropped_only_after_a_try() {
        let mut state = State::new(Kept {
            running: None,
            ending: vec![EndedShare {
                user: Uuid::from_u128(1),
                share: Uuid::from_u128(2),
                gone_at_ms: now_ms() - 1,
                shown: false,
            }],
        });
        assert!(matches!(state.next(Instant::now()), Err(None)));
        state.scope_changed(Some(Uuid::from_u128(1)));
        assert!(matches!(state.next(Instant::now()), Ok(Job::End { .. })));
        assert!(matches!(state.next(Instant::now()), Ok(Job::Store)));
        assert!(state.ending.is_empty());
    }

    #[test]
    fn an_end_and_a_report_go_before_a_look() {
        let mut state = State::new(Kept {
            running: Some(share(0, Some(10 * MINUTE))),
            ending: vec![EndedShare {
                user: Uuid::from_u128(1),
                share: Uuid::from_u128(4),
                gone_at_ms: now_ms() + MINUTE,
                shown: false,
            }],
        });
        state.look.watch(true);
        // Nobody is signed in yet.
        assert!(matches!(state.next(Instant::now()), Err(None)));
        state.scope_changed(Some(Uuid::from_u128(1)));
        state.newest = Some(Newest {
            number: 1,
            lat: 47.0,
            lon: 11.0,
            accuracy_m: None,
            course_deg: None,
            age: Duration::ZERO,
            at: Instant::now(),
        });
        let now = Instant::now();
        assert!(matches!(state.next(now), Ok(Job::End { .. })));
        assert!(matches!(state.next(now), Ok(Job::Report { .. })));
        assert!(matches!(state.next(now), Ok(Job::Look { .. })));
        assert!(matches!(state.next(now), Err(Some(_))));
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
        let known = [
            "began_at_ms",
            "last_taken_ms",
            "recipients",
            "share",
            "until_ms",
            "user",
        ];
        assert_eq!(names, known);
    }
}
