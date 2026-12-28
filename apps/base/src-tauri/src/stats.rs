//! Tauri commands of the statistics, and the background run that brings the
//! stored values of tours up to date (see "Nachrechnen" in
//! `docs/superpowers/specs/2026-12-10-statistik-design.md`).
//!
//! The run is started after Base is ready, after every finished sync round
//! and after tours were imported or arrived. It never runs on the UI thread
//! and no command waits for it. Runs never pile up: a trigger while one runs
//! makes exactly one more run follow it.

use std::sync::{Mutex, MutexGuard, PoisonError};

use core_app::{App, StatisticsExtent, TourStatisticsView};
use core_stats::{FlightStatistics, Query};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::account::run_read;
use crate::commands::{blocking, blocking_job};
use crate::error::CommandResult;

/// Sent when stored tour values were computed anew or got terrain elevation.
pub const CHANGED_EVENT: &str = "stats:changed";

#[tauri::command]
pub async fn tour_statistics(handle: AppHandle, query: Query) -> CommandResult<TourStatisticsView> {
    blocking(handle, move |app| app.tour_statistics(&query)).await
}

#[tauri::command]
pub async fn flight_statistics(handle: AppHandle, query: Query) -> CommandResult<FlightStatistics> {
    blocking(handle, move |app| app.flight_statistics(&query)).await
}

#[tauri::command]
pub async fn statistics_extent(handle: AppHandle) -> CommandResult<StatisticsExtent> {
    blocking(handle, |app| app.statistics_extent()).await
}

/// Whether a tour taken over from a message counts in statistics and records.
#[tauri::command]
pub async fn track_set_counts(handle: AppHandle, track: Uuid, counts: bool) -> CommandResult<()> {
    blocking_job(handle.clone(), move |app| {
        app.set_track_counts(track, counts)
    })
    .await?;
    // One that did not count has not been looked at by the refresh yet.
    refresh_in_background(&handle);
    Ok(())
}

/// Starts a refresh in the background and returns at once.
#[tauri::command]
pub async fn refresh_tour_values(handle: AppHandle) -> CommandResult<()> {
    refresh_in_background(&handle);
    Ok(())
}

/// Whether a refresh runs and whether another one is to follow it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum RunState {
    #[default]
    Idle,
    Running,
    /// Running, and asked for again meanwhile.
    RunningAgain,
}

/// Coalesces the triggers of the background refresh.
#[derive(Debug, Default)]
pub struct Refresher {
    state: Mutex<RunState>,
}

impl Refresher {
    fn state(&self) -> MutexGuard<'_, RunState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A trigger. Returns whether the caller is to start a run; otherwise
    /// the running one is followed by one more.
    pub fn request(&self) -> bool {
        let mut state = self.state();
        let (next, start) = match *state {
            RunState::Idle => (RunState::Running, true),
            RunState::Running | RunState::RunningAgain => (RunState::RunningAgain, false),
        };
        *state = next;
        start
    }

    /// Does the work, and once more as often as it was asked for meanwhile.
    /// If it panics, the next trigger starts a run again.
    pub fn run(&self, mut work: impl FnMut()) {
        struct Reset<'a>(&'a Refresher);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    *self.0.state() = RunState::Idle;
                }
            }
        }
        let _reset = Reset(self);
        loop {
            work();
            if !self.finished() {
                break;
            }
        }
    }

    /// A run ended. Returns whether another one is to follow.
    pub fn finished(&self) -> bool {
        let mut state = self.state();
        let (next, again) = match *state {
            RunState::RunningAgain => (RunState::Running, true),
            RunState::Idle | RunState::Running => (RunState::Idle, false),
        };
        *state = next;
        again
    }
}

/// Brings the stored values of the open account's tours up to date in the
/// background. Does nothing before Base is set up.
pub fn refresh_in_background(handle: &AppHandle) {
    let Some(refresher) = handle.try_state::<Refresher>() else {
        return;
    };
    if !refresher.request() {
        return;
    }
    let handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let refresher = handle.state::<Refresher>();
        refresher.run(|| refresh_once(&handle));
    });
}

/// One run. Not a job of the account: the core checks the account tour by
/// tour and stops when another one is opened, so a switch need not wait for
/// a long first run.
fn refresh_once(handle: &AppHandle) {
    let Some(app) = handle.try_state::<App>() else {
        return;
    };
    match run_read(&app, |app| app.refresh_tour_values()) {
        Ok(done) => {
            if done.failed > 0 {
                eprintln!(
                    "error: terrain elevation of {} tours could not be read",
                    done.failed
                );
            }
            if done.recomputed + done.upgraded + done.terrain > 0
                && let Err(e) = handle.emit(CHANGED_EVENT, ())
            {
                eprintln!("error: cannot emit {CHANGED_EVENT}: {e}");
            }
        }
        Err(e) => eprintln!("error: tour values could not be brought up to date: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use core_app::TourStatisticsView;
    use core_stats::{Bar, Ladder, Metric, Milestone, Span, SportRow, Sums, TourStatistics};
    use core_track::Activity;

    use super::*;

    #[test]
    fn a_trigger_while_running_makes_exactly_one_more_run() {
        let refresher = Refresher::default();
        assert!(refresher.request(), "the first trigger starts a run");
        assert!(!refresher.request());
        assert!(!refresher.request());
        assert!(!refresher.request());
        assert!(refresher.finished(), "one more run follows");
        assert!(!refresher.finished(), "and no more");
        assert!(refresher.request(), "idle again: a trigger starts a run");
        assert!(!refresher.finished());
    }

    #[test]
    fn a_run_that_panics_does_not_stand_in_the_way_of_the_next() {
        let refresher = Refresher::default();
        for asked_again in [false, true] {
            assert!(refresher.request());
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                refresher.run(|| {
                    if asked_again {
                        refresher.request();
                    }
                    panic!("as a test wants it");
                });
            }));
            assert!(ran.is_err());
        }
        assert!(refresher.request());
        let mut runs = 0;
        refresher.run(|| {
            runs += 1;
            if runs == 1 {
                refresher.request();
            }
        });
        assert_eq!(runs, 2);
    }

    #[test]
    fn a_trigger_during_the_follow_up_run_makes_one_more() {
        let refresher = Refresher::default();
        assert!(refresher.request());
        assert!(!refresher.request());
        assert!(refresher.finished());
        assert!(!refresher.request());
        assert!(refresher.finished());
        assert!(!refresher.finished());
    }

    /// The page builds the query in `stats-periods.ts` and reads the
    /// milestones in `api.ts`: these shapes must match.
    #[test]
    fn query_and_ladder_have_the_shapes_of_api_ts() {
        let query: Query = serde_json::from_value(serde_json::json!({
            "period": { "from_ms": 0, "to_ms": 10, "from_day": "1970-01-01", "to_day": "1970-01-01" },
            "previous": null,
            "bars": [],
            "metric": "distance",
        }))
        .unwrap();
        assert_eq!(
            query.period,
            Some(Span {
                from_ms: 0,
                to_ms: 10,
                from_day: "1970-01-01".into(),
                to_day: "1970-01-01".into(),
            })
        );
        assert_eq!(query.metric, Metric::Distance);
        assert_eq!(
            serde_json::to_value(Ladder::DistanceOf(Activity::SkiTour)).unwrap(),
            serde_json::json!({ "distance_of": "ski_tour" })
        );
        assert_eq!(
            serde_json::to_value(Ladder::FlightHours).unwrap(),
            serde_json::json!("flight_hours")
        );
        let milestone = Milestone {
            ladder: Ladder::Flights,
            current: 12.0,
            reached: Some(10.0),
            reached_at_ms: None,
            next: Some(25.0),
            remaining: Some(13.0),
        };
        assert_eq!(
            serde_json::to_value(milestone).unwrap(),
            serde_json::json!({
                "ladder": "flights",
                "current": 12.0,
                "reached": 10.0,
                "reached_at_ms": null,
                "next": 25.0,
                "remaining": 13.0,
            })
        );
    }

    #[test]
    fn energy_metric_and_energy_keys_have_the_shapes_of_api_ts() {
        let query: Query = serde_json::from_value(serde_json::json!({
            "period": null, "previous": null, "bars": [], "metric": "energy",
        }))
        .unwrap();
        assert_eq!(query.metric, Metric::Energy);
        let view = TourStatisticsView {
            statistics: TourStatistics {
                sums: Sums {
                    energy_kcal: Some(430.0),
                    energy_missing: 2,
                    ..Sums::default()
                },
                previous: None,
                sports: vec![SportRow {
                    activity: Activity::Hike,
                    distance_m: 0.0,
                    ascent_m: 0.0,
                    descent_m: 0.0,
                    moving_s: 0.0,
                    energy_kcal: Some(430.0),
                }],
                bars: vec![Bar {
                    moving_s: 0.0,
                    distance_m: 0.0,
                    ascent_m: 0.0,
                    energy_kcal: 430.0,
                }],
                records: vec![],
                milestones: vec![],
            },
            waiting: 0,
            body: true,
        };
        let json = serde_json::to_value(view).unwrap();
        assert_eq!(json["sums"]["energy_kcal"], serde_json::json!(430.0));
        assert_eq!(json["sums"]["energy_missing"], serde_json::json!(2));
        assert_eq!(json["sports"][0]["energy_kcal"], serde_json::json!(430.0));
        assert_eq!(json["bars"][0]["energy_kcal"], serde_json::json!(430.0));
        assert_eq!(json["body"], serde_json::json!(true));
        let none = serde_json::to_value(Sums::default()).unwrap();
        assert!(none["energy_kcal"].is_null());
    }
}
