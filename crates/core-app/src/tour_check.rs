//! Looks for tours whose pace does not fit their sport, keeps what the user
//! said about them, and changes the sport of many tours at once.

use std::collections::{BTreeSet, HashSet};
use std::time::Duration;

use core_storage::{Scope, Storage, StorageError};
use core_track::{Activity, Hint, Track, hint, pace};
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::app::{App, no_flight, now_ms};
use crate::flights::day_of;
use crate::sync::points_not_here;
use crate::{AppError, account_setting};

/// Settings key holding [`Settings`] as JSON for the tours without owner; an
/// account's key adds its id, see [`account_setting::key`].
const SETTINGS_KEY: &str = "tour_check";
/// Without the lock after each tour changed: a `Mutex` is not fair, and a round
/// or a change of account would wait until nearly all tours are done.
const PAUSE: Duration = Duration::from_millis(1);

/// A tour whose pace does not fit its sport.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suspect {
    pub id: Uuid,
    pub hint: Hint,
    /// The one it is stored with.
    pub activity: Activity,
    pub distance_m: f64,
    pub median_kmh: f64,
    /// Way of the stretches that only a car explains.
    pub car_m: f64,
}

/// What [`App::check_tours`] found.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TourCheck {
    /// Newest first.
    pub suspects: Vec<Suspect>,
    /// The day of the first longboard tour, "2026-06-01"; without it none is
    /// looked for.
    pub longboard_since: Option<String>,
    /// Tours that were judged, and those the user marked as fine.
    pub checked: u32,
    /// Tours whose points are not here or that cannot be read.
    pub waiting: u32,
}

/// What [`App::set_tours_activity`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SportsChanged {
    /// Tours that have the sport now, also those that had it before.
    pub changed: Vec<Uuid>,
    pub failed: u32,
}

/// What the user said about the tours of an account.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    longboard_since: Option<String>,
    /// Tours that are no suspects, whatever their pace.
    fine: BTreeSet<Uuid>,
}

/// What a tour to be judged turned out to be.
enum Look {
    Here(Track),
    /// Marked as fine; not loaded.
    Fine,
    Waiting,
    /// Deleted meanwhile, or being recorded.
    Skipped,
}

impl App {
    /// Judges the pace of all tours of the account that are not marked as
    /// fine. Changes nothing. If another account is opened meanwhile:
    /// [`AppError::NotSignedIn`].
    pub fn check_tours(&self) -> Result<TourCheck, AppError> {
        self.check_tours_with(|| {})
    }

    /// Sets the day from which on tours may be longboard tours, as
    /// "2026-06-01"; `None`: none is.
    pub fn set_longboard_since(&self, day: Option<&str>) -> Result<(), AppError> {
        if day.is_some_and(|day| day_of(day).is_none()) {
            return Err(StorageError::Invalid("no such day".into()).into());
        }
        self.change_check_settings(|settings| settings.longboard_since = day.map(str::to_owned))
    }

    /// Marks tours as fine: they are no suspects from now on.
    pub fn tour_is_fine(&self, ids: &[Uuid]) -> Result<(), AppError> {
        self.change_check_settings(|settings| settings.fine.extend(ids))
    }

    /// Like [`App::set_track_activity`] for many tours. One that cannot be
    /// changed is counted, and the others go on. If another account is opened
    /// meanwhile, the rest stays as it is: [`AppError::NotSignedIn`].
    pub fn set_tours_activity(
        &self,
        ids: &[Uuid],
        activity: Activity,
    ) -> Result<SportsChanged, AppError> {
        self.set_tours_activity_with(ids, activity, || {})
    }

    /// Takes the app's lock tour by tour, so that a recording goes on
    /// meanwhile. `before_each` runs before each of them, without the lock.
    fn check_tours_with(&self, mut before_each: impl FnMut()) -> Result<TourCheck, AppError> {
        let (scope, settings, ids) = {
            let mut inner = self.shared.inner();
            let settings = read_settings(&mut inner.storage)?;
            (
                inner.storage.scope(),
                settings,
                inner.storage.finished_tours()?,
            )
        };
        let since = settings.longboard_since.as_deref().and_then(day_of);
        let mut done = TourCheck {
            longboard_since: settings.longboard_since,
            ..TourCheck::default()
        };
        let mut found = Vec::new();
        for id in ids {
            before_each();
            match self.look_at(id, scope, settings.fine.contains(&id))? {
                Look::Skipped => {}
                Look::Waiting => done.waiting += 1,
                Look::Fine => done.checked += 1,
                Look::Here(track) => {
                    done.checked += 1;
                    let suspect = judge(id, &track, since);
                    found.extend(suspect.map(|suspect| (begin_ms(&track), suspect)));
                }
            }
        }
        // Not shown to an account opened since the last tour.
        if self.shared.inner().storage.scope() != scope {
            return Err(AppError::NotSignedIn);
        }
        found.sort_by_key(|(begin, suspect)| std::cmp::Reverse((*begin, suspect.id)));
        done.suspects = found.into_iter().map(|(_, suspect)| suspect).collect();
        Ok(done)
    }

    fn look_at(&self, id: Uuid, scope: Scope, fine: bool) -> Result<Look, AppError> {
        let inner = self.shared.inner();
        let storage = &inner.storage;
        if storage.scope() != scope {
            return Err(AppError::NotSignedIn);
        }
        if inner.recording_track() == Some(id) {
            return Ok(Look::Skipped);
        }
        let track = match storage.track(id) {
            Err(StorageError::NotFound(_)) => return Ok(Look::Skipped),
            _ if fine => return Ok(Look::Fine),
            Ok(_) if matches!(points_not_here(storage, id), Ok(false)) => storage.load_track(id),
            _ => return Ok(Look::Waiting),
        };
        // A damaged tour waits; the others go on.
        Ok(track.map_or(Look::Waiting, Look::Here))
    }

    fn set_tours_activity_with(
        &self,
        ids: &[Uuid],
        activity: Activity,
        mut before_each: impl FnMut(),
    ) -> Result<SportsChanged, AppError> {
        no_flight(activity)?;
        let scope = self.shared.inner().storage.scope();
        if scope == Scope::Nobody {
            return Err(StorageError::NoOwner.into());
        }
        let mut done = SportsChanged::default();
        let (mut written, mut pause) = (false, false);
        for &id in ids {
            if std::mem::take(&mut pause) {
                std::thread::sleep(PAUSE);
            }
            before_each();
            let mut inner = self.shared.inner();
            // What was changed until now is marked in its rows, and goes up
            // when its account is opened again.
            if inner.storage.scope() != scope {
                return Err(AppError::NotSignedIn);
            }
            let changed = inner.changeable_track(id).and_then(|track| {
                let differs = !has_activity(&track, activity);
                if differs {
                    inner.give_activity(id, track, activity)?;
                }
                Ok(differs)
            });
            match changed {
                Ok(differs) => {
                    pause = differs;
                    written |= differs;
                    done.changed.push(id);
                }
                Err(_) => done.failed += 1,
            }
        }
        // Not for an account opened since the last tour.
        let inner = self.shared.inner();
        if written && inner.storage.scope() == scope {
            self.shared.changed_locally();
        }
        Ok(done)
    }

    /// Changes the settings of the current account; signed out it fails with
    /// `StorageError::NoOwner`.
    fn change_check_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<(), AppError> {
        let mut inner = self.shared.inner();
        let storage = &mut inner.storage;
        let key = settings_key(storage.scope()).ok_or(StorageError::NoOwner)?;
        let mut settings = read_settings(storage)?;
        change(&mut settings);
        let there: HashSet<Uuid> = storage.finished_tours()?.into_iter().collect();
        settings.fine.retain(|id| there.contains(id));
        let json = serde_json::to_string(&settings)
            .map_err(|e| StorageError::Invalid(format!("settings of the tour check: {e}")))?;
        Ok(storage.set_setting(&key, &json, now_ms())?)
    }
}

/// The settings key of the tour check of `scope`; `None` signed out.
pub(crate) fn settings_key(scope: Scope) -> Option<String> {
    account_setting::key(SETTINGS_KEY, scope)
}

/// The settings of the scope's account; empty if there are none or they
/// cannot be read.
fn read_settings(storage: &mut Storage) -> Result<Settings, StorageError> {
    let owners = Storage::tour_owners_of_all_owners;
    let json = account_setting::read(storage, SETTINGS_KEY, owners)?;
    let settings = json.and_then(|json| serde_json::from_str::<Settings>(&json).ok());
    let mut settings = settings.unwrap_or_default();
    settings.longboard_since = settings.longboard_since.filter(|d| day_of(d).is_some());
    Ok(settings)
}

fn judge(id: Uuid, track: &Track, since: Option<Date>) -> Option<Suspect> {
    let pace = pace(track)?;
    let activity = track.activity.unwrap_or(Activity::Other);
    let begin = begin_ms(track).and_then(utc_day);
    let longboard = since
        .zip(begin)
        .is_some_and(|(since, begin)| begin >= since);
    let hint = hint(&pace, activity, longboard)?;
    // The pace of several sports together says nothing about one of them.
    if has_different_sports(track) && !matches!(hint, Hint::Car | Hint::PartlyCar) {
        return None;
    }
    Some(Suspect {
        id,
        hint,
        activity,
        distance_m: pace.distance_m,
        median_kmh: pace.median_kmh,
        car_m: pace.car_m,
    })
}

/// The sports of the sections of a track, without its rests.
fn sports(track: &Track) -> impl Iterator<Item = Activity> {
    let moving = |seq: &usize| !track.segments[*seq].is_rest();
    let sections = (0..track.segments.len()).filter(moving);
    sections.map(|seq| track.segment_activity(seq))
}

fn has_different_sports(track: &Track) -> bool {
    let mut sports = sports(track);
    let first = sports.next();
    sports.any(|sport| Some(sport) != first)
}

fn has_activity(track: &Track, activity: Activity) -> bool {
    track.activity == Some(activity) && sports(track).all(|sport| sport == activity)
}

/// The time of the first point that has one.
fn begin_ms(track: &Track) -> Option<i64> {
    let mut points = track.segments.iter().flat_map(|s| &s.points);
    points.find_map(|p| p.time_ms)
}

fn utc_day(ms: i64) -> Option<Date> {
    let time = OffsetDateTime::from_unix_timestamp(ms.div_euclid(1000)).ok()?;
    Some(time.date())
}

#[cfg(test)]
mod tests;
