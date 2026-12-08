//! Trip figures for the screen while on the way: from the recording if there
//! is one, else from the guidance, else only speed and elevation.

use core_location::Fix;
use core_track::{
    Activity, Recorder, SegmentReason, StatsParams, TrackStats, compute_section_stats,
};

use crate::app::{App, GAP_MS, INTERVAL_TOLERANCE};

/// A fix older than this (ms) tells nothing about the speed now.
const SPEED_MAX_AGE_MS: i64 = 10_000;
/// Below this much time in motion (s) there is no average speed.
const MIN_MOVING_S: f64 = 1.0;

/// Where the figures of a trip come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TripSource {
    /// Neither a recording nor a guidance: only speed and elevation.
    None,
    Recording,
    Guidance,
}

/// Figures of the trip so far, see [`App::trip_status`].
#[derive(Debug, Clone, PartialEq)]
pub struct TripStatus {
    pub source: TripSource,
    /// Of the last fix, if it is young and has a speed.
    pub speed_mps: Option<f64>,
    /// Of the last fix.
    pub ele_m: Option<f64>,
    pub distance_m: f64,
    pub elapsed_s: f64,
    pub moving_s: f64,
    pub ascent_m: Option<f64>,
    pub descent_m: Option<f64>,
    /// `None` while there is hardly any time in motion.
    pub avg_moving_speed_mps: Option<f64>,
    /// Only while guiding.
    pub to_destination_m: Option<f64>,
    /// Now plus the time still to go; only while guiding along a route with times.
    pub arrival_ms: Option<i64>,
}

/// The figures of a guidance that is not recorded: kept in memory, never stored.
pub(crate) struct GuidanceTrip {
    recorder: Recorder,
    last_recorded_ms: Option<i64>,
}

impl GuidanceTrip {
    pub(crate) fn new() -> Self {
        Self {
            recorder: Recorder::start(Activity::Other),
            last_recorded_ms: None,
        }
    }

    pub(crate) fn add(&mut self, fix: &Fix) {
        take_fix(&mut self.recorder, &mut self.last_recorded_ms, fix);
    }

    fn stats(&self) -> TrackStats {
        compute_section_stats(self.recorder.track(), StatsParams::for_activity).0
    }
}

/// Adds `fix` to `recorder` unless it follows the previous one too closely;
/// a long silence begins a new section. True if the point was taken.
pub(crate) fn take_fix(
    recorder: &mut Recorder,
    last_recorded_ms: &mut Option<i64>,
    fix: &Fix,
) -> bool {
    let min_gap = f64::from(recorder.activity().location_interval_ms()) * INTERVAL_TOLERANCE;
    if last_recorded_ms.is_some_and(|last| ((fix.time_ms - last) as f64) < min_gap) {
        return false;
    }
    if !recorder.resting() && last_recorded_ms.is_some_and(|last| fix.time_ms - last > GAP_MS) {
        recorder.break_segment(SegmentReason::Gap);
    }
    if !recorder.add_point(fix.to_track_point()) {
        return false;
    }
    *last_recorded_ms = Some(fix.time_ms);
    true
}

impl App {
    /// The figures of the trip at `now_ms`: those of the recording, else of
    /// the guidance, else only speed and elevation of the last fix.
    pub fn trip_status(&self, now_ms: i64) -> TripStatus {
        // The guide is taken before `inner`, see the guide's module.
        let guiding = self.guidance_status();
        let inner = self.shared.inner();
        let last = inner.last_fix;
        let (source, stats) = match (inner.recording_stats(), &inner.guidance_trip) {
            (Some(stats), _) => (TripSource::Recording, Some(stats)),
            (None, Some(trip)) => (TripSource::Guidance, Some(trip.stats())),
            (None, None) => (TripSource::None, None),
        };
        let counted = stats.as_ref();
        let moving_s = counted.map_or(0.0, |s| s.moving_time_s);
        TripStatus {
            source,
            speed_mps: last
                .filter(|f| now_ms - f.time_ms <= SPEED_MAX_AGE_MS)
                .and_then(|f| f.speed_mps)
                .filter(|v| *v >= 0.0)
                .map(f64::from),
            ele_m: last.and_then(|f| f.ele),
            distance_m: counted.map_or(0.0, |s| s.distance_m),
            elapsed_s: counted.map_or(0.0, |s| s.total_time_s),
            moving_s,
            ascent_m: counted.map(|s| s.ascent_m),
            descent_m: counted.map(|s| s.descent_m),
            avg_moving_speed_mps: counted
                .filter(|_| moving_s >= MIN_MOVING_S)
                .map(|s| s.avg_moving_speed_mps),
            to_destination_m: guiding.as_ref().map(|g| g.to_destination.distance_m),
            arrival_ms: guiding
                .and_then(|g| g.to_destination.time_s)
                .map(|t| now_ms + (t * 1000.0).round() as i64),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use core_location::{Fix, SourceStatus};
    use core_routing::LatLon;
    use core_track::Activity;

    use super::*;
    use crate::guide::testing::{east, plan_along};
    use crate::{App, AppListener, RecordingStatus};

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    fn app(name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("core-app-trip-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap()
    }

    const START: LatLon = LatLon {
        lat: 48.0,
        lon: 11.0,
    };
    /// Time of fix 0: a while ago.
    fn t0() -> i64 {
        crate::app::now_ms() - 600_000
    }

    /// Fix `i` of a walk east at 5 m/s, one fix per second, 800 m high.
    fn fix(i: usize) -> Fix {
        let p = east(START, 5.0 * i as f64);
        Fix {
            lat: p.lat,
            lon: p.lon,
            ele: Some(800.0),
            time_ms: t0() + 1000 * i as i64,
            h_accuracy_m: Some(5.0),
            speed_mps: Some(5.0),
            course_deg: None,
        }
    }

    fn feed(app: &App, range: std::ops::Range<usize>) {
        for i in range {
            app.handle_fix(fix(i));
        }
    }

    /// 1000 m of route east.
    fn plan_route(app: &App) {
        let points: Vec<LatLon> = (0..=200).map(|i| east(START, 5.0 * f64::from(i))).collect();
        app.shared
            .routing
            .set_planned(Some(plan_along(&points, &[], Vec::new())));
    }

    #[test]
    fn idle_has_speed_and_elevation_only() {
        let app = app("idle");
        let mut f = fix(0);
        f.speed_mps = Some(1.5);
        f.ele = Some(800.0);
        app.handle_fix(f);
        let trip = app.trip_status(f.time_ms + 1_000);
        assert_eq!(trip.source, TripSource::None);
        assert_eq!(trip.speed_mps, Some(1.5));
        assert_eq!(trip.ele_m, Some(800.0));
        assert_eq!(trip.distance_m, 0.0);
        assert_eq!(trip.ascent_m, None);
        assert_eq!(trip.descent_m, None);
        assert_eq!(trip.avg_moving_speed_mps, None);
        assert_eq!(trip.to_destination_m, None);
        assert_eq!(trip.arrival_ms, None);
    }

    #[test]
    fn stale_fix_has_no_speed() {
        let app = app("stale");
        let f = fix(0);
        app.handle_fix(f);
        let trip = app.trip_status(f.time_ms + 10_001);
        assert_eq!(trip.speed_mps, None);
        assert_eq!(trip.ele_m, Some(800.0));
        assert_eq!(app.trip_status(f.time_ms + 10_000).speed_mps, Some(5.0));
    }

    #[test]
    fn recording_counts_from_its_start() {
        let app = app("recording");
        app.start_recording(Activity::Bike).unwrap();
        for i in 0..60 {
            let mut f = fix(i);
            f.ele = Some(800.0 - 20.0 * i as f64 / 59.0);
            app.handle_fix(f);
        }
        let trip = app.trip_status(fix(59).time_ms);
        let stats = app.recording_status().stats.unwrap();
        assert_eq!(trip.source, TripSource::Recording);
        assert_eq!(trip.distance_m, stats.distance_m);
        assert_eq!(trip.moving_s, stats.moving_time_s);
        assert_eq!(trip.elapsed_s, stats.total_time_s);
        assert_eq!(trip.ascent_m, Some(stats.ascent_m));
        assert!(trip.distance_m > 250.0, "{}", trip.distance_m);
        assert!(trip.descent_m.unwrap() >= 15.0, "{:?}", trip.descent_m);
        let avg = trip.avg_moving_speed_mps.unwrap();
        assert!((avg - trip.distance_m / trip.moving_s).abs() < 0.01);
        assert_eq!(trip.to_destination_m, None);
    }

    #[test]
    fn guidance_without_recording_counts_from_its_start() {
        let app = app("guidance");
        plan_route(&app);
        app.start_guidance().unwrap();
        feed(&app, 0..30);
        let now = fix(29).time_ms;
        let trip = app.trip_status(now);
        let to_destination = app.guidance_status().unwrap().to_destination;
        assert_eq!(trip.source, TripSource::Guidance);
        assert!(trip.distance_m > 100.0, "{}", trip.distance_m);
        assert!(trip.ascent_m.is_some());
        assert_eq!(trip.to_destination_m, Some(to_destination.distance_m));
        let time_s = to_destination.time_s.unwrap();
        assert_eq!(
            trip.arrival_ms,
            Some(now + (time_s * 1000.0).round() as i64)
        );
        assert!(app.list_tracks().unwrap().is_empty());
    }

    #[test]
    fn recording_takes_over_and_guidance_resumes() {
        let app = app("takeover");
        plan_route(&app);
        app.start_guidance().unwrap();
        feed(&app, 0..30);
        app.start_recording(Activity::Bike).unwrap();
        feed(&app, 30..60);
        let now = fix(59).time_ms;
        let trip = app.trip_status(now);
        assert_eq!(trip.source, TripSource::Recording);
        assert!(
            (trip.distance_m - 145.0).abs() < 14.5,
            "{}",
            trip.distance_m
        );
        assert!(trip.to_destination_m.is_some());
        app.stop_recording().unwrap();
        let trip = app.trip_status(now);
        assert_eq!(trip.source, TripSource::Guidance);
        assert!(
            (trip.distance_m - 295.0).abs() < 29.5,
            "{}",
            trip.distance_m
        );
    }

    #[test]
    fn stopping_guidance_clears_its_counters() {
        let app = app("stop");
        plan_route(&app);
        app.start_guidance().unwrap();
        feed(&app, 0..30);
        app.stop_guidance();
        let trip = app.trip_status(fix(29).time_ms);
        assert_eq!(trip.source, TripSource::None);
        assert_eq!(trip.distance_m, 0.0);
        assert_eq!(trip.to_destination_m, None);
    }

    #[test]
    fn guide_from_waypoint_keeps_counters() {
        let app = app("waypoint");
        plan_route(&app);
        app.start_guidance().unwrap();
        feed(&app, 0..30);
        let before = app.trip_status(fix(29).time_ms).distance_m;
        assert!(before > 100.0);
        app.guide_from_waypoint(1).unwrap();
        assert_eq!(app.trip_status(fix(29).time_ms).distance_m, before);
    }

    #[test]
    fn arrival_ends_the_counters() {
        let app = app("arrival");
        plan_route(&app);
        app.start_guidance().unwrap();
        feed(&app, 0..201);
        assert!(app.guidance_status().is_none());
        assert_eq!(app.trip_status(fix(200).time_ms).source, TripSource::None);
    }
}
