//! The live position of each user, held in memory only. A position is never
//! written to disk or to a log; it is gone when the server stops. Only time
//! spans come in and go out: the age of a position and the time until a
//! sharing ends. The server measures them with its own `Instant`s, so a
//! clock that is wrong on a device changes nothing here.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use core_sync::wire::{LIVE_LONGEST_S, LIVE_SILENT_S, LiveReport, LiveSeen};
use uuid::Uuid;

use crate::accounts::Caller;

/// Any sharing goes this long after its last report, also before its end.
const SILENT_LIMIT: Duration = Duration::from_secs(LIVE_SILENT_S as u64);
/// Recipients of one sharing at most.
pub(crate) const MAX_RECIPIENTS: usize = 50;
/// Shares per account the server remembers as over.
const REMEMBERED: usize = 16;

/// Why a report is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiveError {
    /// The report is out of range; see `check`.
    Invalid,
    /// Nobody is left to see it.
    NoRecipient,
    /// The sharing was ended or replaced.
    Ended,
}

/// What the server holds of one running sharing.
struct Running {
    share: Uuid,
    device: Uuid,
    recipients: Vec<Uuid>,
    lat: f64,
    lon: f64,
    accuracy_m: Option<f32>,
    course_deg: Option<f32>,
    /// When the position was taken.
    taken: Instant,
    /// When the sharing ends, if the sender said so.
    ends: Option<Instant>,
    last_report: Instant,
}

impl Running {
    fn expires(&self) -> Instant {
        let silent = self.last_report + SILENT_LIMIT;
        self.ends.map_or(silent, |ends| ends.min(silent))
    }

    fn expired(&self, now: Instant) -> bool {
        now >= self.expires()
    }
}

#[derive(Default)]
struct Account {
    running: Option<Running>,
    /// Replaced and ended shares, the oldest first.
    over: VecDeque<Uuid>,
}

impl Account {
    fn remember(&mut self, share: Uuid) {
        if self.over.contains(&share) {
            return;
        }
        if self.over.len() == REMEMBERED {
            self.over.pop_front();
        }
        self.over.push_back(share);
    }

    /// Ends the running share, if it is `share` or (`None`) any.
    fn retire(&mut self, share: Option<Uuid>) {
        if let Some(running) = self.running.take_if(|r| share.is_none_or(|s| s == r.share)) {
            self.remember(running.share);
        }
    }
}

#[derive(Default)]
pub(crate) struct Live {
    accounts: Mutex<HashMap<Uuid, Account>>,
}

/// Whether place and end are in range and there are 1 to 50 recipients. Apart
/// from `Live::put` because the caller checks before it filters the
/// recipients; `put` then takes what is left, even nobody.
pub(crate) fn check(report: &LiveReport) -> Result<(), LiveError> {
    if report.recipients.is_empty() {
        return Err(LiveError::Invalid);
    }
    check_ranges(report)
}

/// Whether place and end are in range and there are no more than 50 recipients.
fn check_ranges(report: &LiveReport) -> Result<(), LiveError> {
    let place = report.lat.is_finite()
        && report.lon.is_finite()
        && report.lat.abs() <= 90.0
        && report.lon.abs() <= 180.0;
    let end = report.ends_in_s.is_none_or(|s| s <= LIVE_LONGEST_S.into());
    if place && end && report.recipients.len() <= MAX_RECIPIENTS {
        Ok(())
    } else {
        Err(LiveError::Invalid)
    }
}

impl Live {
    fn lock(&self) -> MutexGuard<'_, HashMap<Uuid, Account>> {
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a report of the caller's device. A share the server does not
    /// know replaces the running one of the account, so the device that
    /// started last wins; the replaced one and the ended ones are refused
    /// from then on. The recipients must be users that may see it already.
    pub(crate) fn put(
        &self,
        caller: &Caller,
        report: LiveReport,
        now: Instant,
    ) -> Result<(), LiveError> {
        check_ranges(&report)?;
        let me = caller.user.id;
        let mut recipients: Vec<Uuid> = Vec::new();
        for user in &report.recipients {
            if *user != me && !recipients.contains(user) {
                recipients.push(*user);
            }
        }
        let mut accounts = self.lock();
        let account = accounts.entry(me).or_default();
        if let Some(old) = account.running.take_if(|r| r.expired(now)) {
            account.remember(old.share);
        }
        if account.over.contains(&report.share) {
            return Err(LiveError::Ended);
        }
        if report.ends_in_s == Some(0) {
            account.retire(Some(report.share));
            account.remember(report.share);
            return Err(LiveError::Ended);
        }
        if recipients.is_empty() {
            // Whoever saw the position must not keep seeing the last one.
            account.retire(Some(report.share));
            account.remember(report.share);
            return Err(LiveError::NoRecipient);
        }
        if account
            .running
            .as_ref()
            .is_some_and(|r| r.share != report.share)
        {
            account.retire(None);
        }
        let age = Duration::from_millis(report.age_ms);
        account.running = Some(Running {
            share: report.share,
            device: caller.device,
            recipients,
            lat: report.lat,
            lon: report.lon,
            accuracy_m: report.accuracy_m,
            course_deg: report.course_deg,
            taken: now.checked_sub(age).unwrap_or(now),
            ends: report
                .ends_in_s
                .and_then(|s| now.checked_add(Duration::from_secs(s))),
            last_report: now,
        });
        Ok(())
    }

    /// Ends the running share of `user` if it is `share`; either way `share`
    /// is remembered, so that a late report of it does not start it.
    pub(crate) fn end(&self, user: Uuid, share: Uuid) {
        let mut accounts = self.lock();
        let account = accounts.entry(user).or_default();
        account.retire(Some(share));
        account.remember(share);
    }

    /// Ends what `device` shared, when the device is signed out.
    pub(crate) fn device_gone(&self, device: Uuid) {
        for account in self.lock().values_mut() {
            if account.running.as_ref().is_some_and(|r| r.device == device) {
                account.retire(None);
            }
        }
    }

    /// The positions `user` may see, never one that is over, whether or not
    /// `prune` has run. The caller leaves out the senders that are disabled.
    pub(crate) fn seen_by(&self, user: Uuid, now: Instant) -> Vec<LiveSeen> {
        let accounts = self.lock();
        let mut seen: Vec<LiveSeen> = accounts
            .iter()
            .filter_map(|(sender, account)| {
                let r = account.running.as_ref()?;
                if r.expired(now) || !r.recipients.contains(&user) {
                    return None;
                }
                Some(LiveSeen {
                    user: *sender,
                    lat: r.lat,
                    lon: r.lon,
                    accuracy_m: r.accuracy_m,
                    course_deg: r.course_deg,
                    age_ms: millis(now.saturating_duration_since(r.taken)),
                    ends_in_s: r.ends.map(|ends| {
                        ends.saturating_duration_since(now).as_secs_f64().ceil() as u64
                    }),
                })
            })
            .collect();
        seen.sort_by_key(|s| s.user);
        seen
    }

    /// Drops what is over.
    pub(crate) fn prune(&self, now: Instant) {
        let mut accounts = self.lock();
        for account in accounts.values_mut() {
            if let Some(running) = account.running.take_if(|r| r.expired(now)) {
                account.remember(running.share);
            }
        }
        accounts.retain(|_, account| account.running.is_some() || !account.over.is_empty());
    }
}

fn millis(span: Duration) -> u64 {
    u64::try_from(span.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use core_sync::wire::UserInfo;

    use super::*;

    fn caller(n: u128) -> Caller {
        Caller {
            user: UserInfo {
                id: Uuid::from_u128(n),
                login: format!("u{n}"),
                display: format!("U{n}"),
            },
            device: Uuid::from_u128(n + 1000),
        }
    }

    fn report(share: u128, to: u128) -> LiveReport {
        LiveReport {
            share: Uuid::from_u128(share),
            recipients: vec![Uuid::from_u128(to)],
            lat: 51.0,
            lon: 13.0,
            accuracy_m: None,
            course_deg: None,
            age_ms: 0,
            ends_in_s: None,
        }
    }

    #[test]
    fn it_goes_when_its_time_is_over() {
        let live = Live::default();
        let now = Instant::now();
        let mut r = report(1, 2);
        r.ends_in_s = Some(60);
        live.put(&caller(1), r, now).unwrap();
        let seen = live.seen_by(Uuid::from_u128(2), now + Duration::from_secs(59));
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].ends_in_s, Some(1));
        let late = now + Duration::from_secs(60);
        assert!(live.seen_by(Uuid::from_u128(2), late).is_empty());
        live.prune(late);
        assert!(live.seen_by(Uuid::from_u128(2), now).is_empty());
    }

    #[test]
    fn it_goes_twelve_hours_after_the_last_report() {
        let live = Live::default();
        let now = Instant::now();
        live.put(&caller(1), report(1, 2), now).unwrap();
        let later = now + Duration::from_secs(6 * 3600);
        live.put(&caller(1), report(1, 2), later).unwrap();
        let almost = later + Duration::from_secs(12 * 3600 - 1);
        assert_eq!(live.seen_by(Uuid::from_u128(2), almost).len(), 1);
        let over = later + Duration::from_secs(12 * 3600);
        assert!(live.seen_by(Uuid::from_u128(2), over).is_empty());
    }

    /// `ends_in_s`: an end further off changes nothing about it.
    #[test]
    fn twelve_silent_hours_end_it_for_good() {
        for ends_in_s in [None, Some(20 * 3600)] {
            for pruned in [false, true] {
                let live = Live::default();
                let now = Instant::now();
                let mut r = report(1, 2);
                r.ends_in_s = ends_in_s;
                live.put(&caller(1), r.clone(), now).unwrap();
                let almost = now + Duration::from_secs(12 * 3600 - 1);
                assert_eq!(live.seen_by(Uuid::from_u128(2), almost).len(), 1);
                let over = now + Duration::from_secs(12 * 3600);
                assert!(live.seen_by(Uuid::from_u128(2), over).is_empty());
                if pruned {
                    live.prune(over);
                }
                assert_eq!(live.put(&caller(1), r, over), Err(LiveError::Ended));
                assert!(live.seen_by(Uuid::from_u128(2), over).is_empty());
            }
        }
    }

    #[test]
    fn the_age_grows_at_the_server() {
        let live = Live::default();
        let now = Instant::now();
        let mut r = report(1, 2);
        r.age_ms = 2000;
        live.put(&caller(1), r, now).unwrap();
        let seen = live.seen_by(Uuid::from_u128(2), now);
        assert_eq!(seen[0].age_ms, 2000);
        let seen = live.seen_by(Uuid::from_u128(2), now + Duration::from_secs(10));
        assert_eq!(seen[0].age_ms, 12_000);
    }

    #[test]
    fn a_new_share_replaces_the_old_one() {
        let live = Live::default();
        let now = Instant::now();
        live.put(&caller(1), report(1, 2), now).unwrap();
        let mut other = report(2, 3);
        other.lat = 52.0;
        live.put(&caller(1), other, now).unwrap();
        assert!(live.seen_by(Uuid::from_u128(2), now).is_empty());
        let seen = live.seen_by(Uuid::from_u128(3), now);
        assert_eq!((seen.len(), seen[0].lat), (1, 52.0));
        // The replaced one is over for good.
        assert_eq!(
            live.put(&caller(1), report(1, 2), now),
            Err(LiveError::Ended)
        );
        assert!(live.seen_by(Uuid::from_u128(2), now).is_empty());
    }

    #[test]
    fn a_share_that_ran_out_is_refused_afterwards() {
        let live = Live::default();
        let now = Instant::now();
        let mut r = report(1, 2);
        r.ends_in_s = Some(60);
        live.put(&caller(1), r.clone(), now).unwrap();
        let late = now + Duration::from_secs(61);
        // Not yet pruned.
        assert_eq!(live.put(&caller(1), r, late), Err(LiveError::Ended));
        // Pruned after its time ran out.
        let mut other = report(3, 2);
        other.ends_in_s = Some(10);
        live.put(&caller(1), other.clone(), late).unwrap();
        let later = late + Duration::from_secs(11);
        live.prune(later);
        assert_eq!(live.put(&caller(1), other, later), Err(LiveError::Ended));
    }

    #[test]
    fn nobody_left_ends_the_running_share() {
        let live = Live::default();
        let now = Instant::now();
        live.put(&caller(1), report(1, 2), now).unwrap();
        let mut none = report(1, 2);
        none.recipients.clear();
        assert_eq!(live.put(&caller(1), none, now), Err(LiveError::NoRecipient));
        assert!(live.seen_by(Uuid::from_u128(2), now).is_empty());
        assert_eq!(
            live.put(&caller(1), report(1, 2), now),
            Err(LiveError::Ended)
        );
        // Another share that is not running leaves the running one alone.
        live.put(&caller(1), report(2, 2), now).unwrap();
        let mut none = report(3, 2);
        none.recipients.clear();
        assert_eq!(live.put(&caller(1), none, now), Err(LiveError::NoRecipient));
        assert_eq!(live.seen_by(Uuid::from_u128(2), now).len(), 1);
    }

    #[test]
    fn only_the_last_sixteen_are_remembered() {
        let live = Live::default();
        let now = Instant::now();
        for share in 1..=18 {
            live.put(&caller(1), report(share, 2), now).unwrap();
        }
        // Only 1 fell out of memory; 2 to 17 are still known.
        assert_eq!(
            live.put(&caller(1), report(3, 2), now),
            Err(LiveError::Ended)
        );
        assert!(live.put(&caller(1), report(1, 2), now).is_ok());
    }
}
