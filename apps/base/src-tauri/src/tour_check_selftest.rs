//! What stands behind the self-test of "Touren prüfen" and of the sport of many tours
//! (`OUTDOOR_SELFTEST_TOUR_CHECK`, the page drives it, see docs/ENTWICKELN.md): invented
//! tours, most of them stored with a sport that does not fit their pace, and the region
//! `mini` around them, whose terrain gives them values only the background refresh brings.

use std::path::{Path, PathBuf};

use core_app::App;
use core_gpx::{GpxDocument, write_gpx};
use core_track::{Activity, Segment, SegmentReason, Track, TrackPoint};
use uuid::Uuid;

use crate::DATA_DIR_ENV;
use crate::book_selftest::refuse_used;
use crate::commands::copy_mini_region;
use crate::error::{CommandError, CommandResult};
use crate::selftest::{FIXTURES, check};

/// Set to look through invented tours for wrong sports, report and exit (see
/// docs/ENTWICKELN.md).
pub(crate) const SELFTEST_TOUR_CHECK_ENV: &str = "OUTDOOR_SELFTEST_TOUR_CHECK";

/// 2026-06-10 09:00:00 UTC: the same day in all of Europe.
const FIRST_MS: i64 = 1_781_082_000_000;
const DAY_MS: i64 = 86_400_000;

/// A tour: its name, the sport it is stored with, and its speeds in km/h, each with
/// the minutes it was held.
pub(crate) type Plan = (&'static str, Activity, &'static [(f64, i64)]);

/// One a day. The page knows them by their names, and what each of them looks like.
const TOURS: [Plan; 10] = [
    // On a longboard.
    ("Uferrunde", Activity::Hike, &[(15.0, 20)]),
    ("Dammrunde", Activity::Hike, &[(15.0, 24)]),
    ("Hafenrunde", Activity::Hike, &[(15.0, 28)]),
    ("Parkrunde", Activity::Bike, &[(15.0, 22)]),
    // On a bike.
    ("Feldrunde", Activity::Hike, &[(22.0, 30)]),
    ("Waldrunde", Activity::Hike, &[(20.0, 30)]),
    // In a car, all of it and the way home.
    ("Fernfahrt", Activity::Bike, &[(90.0, 20)]),
    ("Heimweg", Activity::Bike, &[(25.0, 60), (90.0, 5)]),
    // Walks.
    ("Moosweg", Activity::Hike, &[(5.0, 60)]),
    ("Quellweg", Activity::Hike, &[(4.0, 45)]),
];

/// To the north and back again, again and again: within the region `mini`.
const SOUTH: f64 = 47.571;
const NORTH: f64 = 47.579;
const LON: f64 = 11.55;

pub(crate) fn is_on() -> bool {
    std::env::var_os(SELFTEST_TOUR_CHECK_ENV).is_some()
}

/// An error if the test must not run in its folder. Once, before anything is opened.
pub fn check_folder() -> Result<(), String> {
    if !is_on() {
        return Ok(());
    }
    refuse_used(&PathBuf::from(
        std::env::var_os(DATA_DIR_ENV).unwrap_or_default(),
    ))
}

/// Before the core opens `data`: it reads the regions only then.
pub fn selftest_tour_check_region(data: &Path) -> Result<(), String> {
    if !is_on() {
        return Ok(());
    }
    check()?;
    copy_mini_region(Path::new(FIXTURES), data)
}

/// Makes the tours.
pub fn start(app: &App) -> Result<(), String> {
    if !is_on() {
        return Ok(());
    }
    check()?;
    tracks().try_for_each(|track| import(app, track).map(|_| ()))
}

/// Stores a tour, as if it had been imported; returns its id.
fn import(app: &App, track: Track) -> Result<Uuid, String> {
    let failed = |e: &dyn std::fmt::Display| format!("the tours: {e}");
    let document = GpxDocument {
        name: None,
        waypoints: Vec::new(),
        tracks: vec![track],
    };
    let xml = write_gpx(&document).map_err(|e| failed(&e))?;
    let tours = app.import_gpx(&xml, None).map_err(|e| failed(&e))?;
    let tour = tours.first().ok_or("the tours: none was imported")?;
    Ok(tour.id)
}

/// Makes one tour, for other self-tests too.
pub(crate) fn make_tour(app: &App, plan: Plan, start_ms: i64) -> Result<Uuid, String> {
    import(app, track(plan, start_ms))
}

fn tracks() -> impl Iterator<Item = Track> {
    let begins = (0..).map(|day| FIRST_MS + day * DAY_MS);
    TOURS
        .into_iter()
        .zip(begins)
        .map(|(plan, ms)| track(plan, ms))
}

fn track((name, activity, speeds): Plan, start_ms: i64) -> Track {
    Track {
        name: Some(name.to_owned()),
        activity: Some(activity),
        segments: vec![Segment {
            points: points(start_ms, speeds),
            activity: Some(activity),
            reason: SegmentReason::Start,
        }],
    }
}

/// A point every 5 s. The receiver says that all of it is flat; the terrain is not.
fn points(start_ms: i64, speeds: &[(f64, i64)]) -> Vec<TrackPoint> {
    let mut p = TrackPoint::new(SOUTH, LON);
    p.ele = Some(800.0);
    p.time_ms = Some(start_ms);
    let mut points = vec![p];
    let mut way = 1.0;
    for &(kmh, minutes) in speeds {
        let step = kmh / 3.6 * 5.0 / 111_195.0;
        for _ in 0..minutes * 12 {
            if !(SOUTH..=NORTH).contains(&(p.lat + way * step)) {
                way = -way;
            }
            p.lat += way * step;
            p.time_ms = p.time_ms.map(|time| time + 5000);
            points.push(p);
        }
    }
    points
}

/// Whether the page is to run it.
#[tauri::command]
pub fn selftest_tour_check() -> CommandResult<bool> {
    if is_on() {
        check().map_err(|reason| CommandError::task(&reason))?;
    }
    Ok(is_on())
}

#[cfg(test)]
mod tests {
    use core_track::{Hint, hint, pace};

    use super::*;

    #[test]
    fn the_tours_look_as_the_page_expects() {
        let hints = |longboard| -> Vec<_> {
            let of =
                |track: Track| hint(&pace(&track).unwrap(), track.activity.unwrap(), longboard);
            tracks().map(of).collect()
        };
        let (board, bike) = (Some(Hint::Longboard), Some(Hint::Bike));
        let rest = [
            bike,
            bike,
            Some(Hint::Car),
            Some(Hint::PartlyCar),
            None,
            None,
        ];
        assert_eq!(hints(true), [&[board; 4][..], &rest].concat());
        // Without the date those stored as walks look like rides.
        let without = [bike, bike, bike, None];
        assert_eq!(hints(false), [&without[..], &rest].concat());
    }

    #[test]
    fn the_tours_lie_in_the_region() {
        let manifest = Path::new(FIXTURES).join("regions/mini/manifest.json");
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
        let bbox: Vec<f64> = serde_json::from_value(json["bbox"].clone()).unwrap();
        assert!(bbox[0] < LON && LON < bbox[2]);
        for point in tracks().flat_map(|track| track.segments[0].points.clone()) {
            assert!(bbox[1] < point.lat && point.lat < bbox[3], "{point:?}");
        }
    }
}
