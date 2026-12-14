//! What runs, what is due next ([`State::next`]) and what of it is stored.
//! Nothing here asks the server, calls the listener or takes a lock.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use core_storage::{NewMessage, Scope, Storage, StorageError};
use core_sync::chat::chat_id;
use core_sync::content::Attachment;
use core_sync::wire::LiveReport;
use core_track::geo::haversine_m;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{CALL_LIMIT, LiveEnd, LiveStatus, LiveTiming};
use crate::app::now_ms;
use crate::attachments::to_json;
use crate::{AppError, SyncProblem};

/// Settings key of the share that runs and the ends the server does not know.
const SETTING: &str = "live.share";
/// A share without an end is over at the server, and for whoever sees its
/// message, this long after it was last heard of.
pub(crate) const SILENT_LIMIT_MS: i64 = 12 * 3600 * 1000;
/// A report on its way may reach the server this much after an end here.
const LATE_MS: i64 = 60_000;
/// A fix known when a share begins is reported only if it is younger.
const FRESH: Duration = Duration::from_secs(60);
/// The pauses after an end the server did not take, doubled each time.
pub(super) const END_RETRY_FIRST: Duration = Duration::from_secs(5);
const END_RETRY_MAX: Duration = Duration::from_secs(5 * 60);
/// While a share has an end, the clock is looked at this often: it may have
/// been set, and `Instant` may stand still while the device sleeps.
const CLOCK_LOOK: Duration = Duration::from_secs(15);

/// A share as it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Share {
    pub(super) user: Uuid,
    pub(super) share: Uuid,
    pub(super) recipients: Vec<Uuid>,
    pub(super) began_at_ms: i64,
    pub(super) until_ms: Option<i64>,
}

/// An end the server does not know yet, as it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct EndedShare {
    pub(super) user: Uuid,
    pub(super) share: Uuid,
    /// From then on the server has forgotten it by itself.
    gone_at_ms: i64,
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
    /// The number of a fix too old to begin with.
    stale: Option<u64>,
    pub(super) tried: Option<Tried>,
    pub(super) last_sent_ms: Option<i64>,
    pub(super) problem: Option<SyncProblem>,
}

impl Running {
    /// `lasts`: from now on, at most.
    pub(super) fn new(share: Share, lasts: Option<Duration>) -> Running {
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
    pub(super) fn kept(share: Share) -> Running {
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

    pub(super) fn over(&self) -> bool {
        self.left(Instant::now()).is_some_and(|left| left.is_zero())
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
}

impl Ending {
    pub(super) fn new(ended: EndedShare, farewell: bool) -> Ending {
        Ending {
            ended,
            next: Instant::now(),
            pause: END_RETRY_FIRST,
            farewell,
        }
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
pub(super) struct News {
    pub(super) status: Option<LiveStatus>,
    pub(super) ended: Option<LiveEnd>,
}

/// What the thread does next.
pub(super) enum Job {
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
}

impl State {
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

    pub(super) fn tell_status(&mut self) {
        let status = self.active().map(Running::status);
        self.news.push_back(News {
            status,
            ended: None,
        });
    }

    /// The share that begins to run now does not begin with an old fix.
    pub(super) fn leave_stale_fix(&mut self) {
        let old = |fix: &&Newest| fix.age(Instant::now()) >= FRESH;
        let stale = self.newest.as_ref().filter(old).map(|fix| fix.number);
        if let Some(running) = self.active_mut() {
            running.stale = stale;
        }
    }

    /// Takes out the share, whoever's it is: from here on nothing reports it.
    /// One whose time was over anyway ended by that. `farewell` as in [`Ending`].
    pub(super) fn end(&mut self, how: LiveEnd, farewell: bool) -> Option<(Share, LiveEnd)> {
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
    pub(super) fn next(&mut self, now: Instant) -> Result<Job, Option<Instant>> {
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
            } else {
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
