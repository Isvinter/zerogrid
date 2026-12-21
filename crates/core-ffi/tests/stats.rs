//! The statistics of the tours over the FFI.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use outdoor_core::{
    CoreApp, CoreListener, FixInput, GuidanceInfo, RecordingInfo, StatsQuery, StatsSpan,
};

struct Quiet;
impl CoreListener for Quiet {
    fn on_error(&self, _message: String) {}
    fn on_region_progress(&self, _region: String, _done: u64, _total: u64) {}
    fn on_recording(&self, _status: RecordingInfo) {}
    fn on_guidance(&self, _status: Option<GuidanceInfo>) {}
    fn on_sync(&self, _status: outdoor_core::SyncInfo) {}
    fn on_tours_changed(&self, _tracks: Vec<String>) {}
    fn on_routes_changed(&self, _routes: Vec<String>) {}
    fn on_pack_changed(&self) {}
    fn on_messages_changed(&self) {}
    fn on_live(&self, _status: Option<outdoor_core::LiveInfo>, _ended: String) {}
    fn on_live_positions(&self) {}
    fn on_body_changed(&self) {}
}

fn setup(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("core-ffi-stats-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let data = base.join("data");
    fs::create_dir_all(&data).unwrap();
    data
}

fn open(data: &Path) -> Arc<CoreApp> {
    CoreApp::open(data.display().to_string(), Arc::new(Quiet)).unwrap()
}

fn fix(i: i64) -> FixInput {
    FixInput {
        lat: 47.572 + i as f64 * 0.0002,
        lon: 11.543 + i as f64 * 0.0002,
        ele: Some(800.0 + i as f64),
        time_ms: 1_700_000_000_000 + i * 4000,
        h_accuracy_m: Some(5.0),
        speed_mps: Some(1.4),
        course_deg: Some(45.0),
    }
}

/// An account with one recorded hike.
fn with_tour(name: &str) -> Arc<CoreApp> {
    let core = open(&setup(name));
    core.start_recording("hike".into()).unwrap();
    for i in 0..20 {
        core.handle_fix(fix(i));
    }
    core.stop_recording().unwrap().unwrap();
    core
}

fn span(from_ms: i64, to_ms: i64) -> StatsSpan {
    StatsSpan {
        from_ms,
        to_ms,
        from_day: "x".into(),
        to_day: "y".into(),
    }
}

fn query(period: Option<StatsSpan>, bars: Vec<StatsSpan>) -> StatsQuery {
    StatsQuery {
        period,
        previous: None,
        bars,
        metric: "time".into(),
    }
}

#[test]
fn statistics_of_a_recorded_tour() {
    let core = with_tour("one");
    let tour = core.list_tracks().unwrap().remove(0);
    let day = span(1_699_000_000_000, 1_701_000_000_000);
    let stats = core.tour_statistics(query(None, vec![day])).unwrap();
    assert_eq!(stats.sums.tours, 1);
    assert!((stats.sums.distance_m - tour.distance_m).abs() < 1e-6);
    assert_eq!(stats.bars.len(), 1);
    assert!((stats.bars[0].distance_m - tour.distance_m).abs() < 1e-6);
    let longest = stats
        .records
        .iter()
        .find(|r| r.kind == "longest_tour" && r.activity.is_none())
        .unwrap();
    assert_eq!(longest.tour, tour.id);
    assert_eq!(longest.name, tour.name);
    assert_eq!(longest.started_ms, Some(tour.started_ms));
    assert_eq!(stats.first_tour_ms, Some(tour.started_ms));
    assert_eq!(stats.waiting, 0);
    assert_eq!(stats.sports.len(), 1);
    assert_eq!(stats.sports[0].activity, "hike");
}

#[test]
fn a_span_outside_counts_nothing() {
    let core = with_tour("outside");
    let stats = core
        .tour_statistics(query(Some(span(1_000_000, 2_000_000)), vec![]))
        .unwrap();
    assert_eq!(stats.sums.tours, 0);
    assert!(!stats.records.is_empty());
}

#[test]
fn milestones_name_their_ladder() {
    let core = with_tour("ladders");
    let stats = core.tour_statistics(query(None, vec![])).unwrap();
    for name in ["ascent", "distance"] {
        let m = stats
            .milestones
            .iter()
            .find(|m| m.ladder == name)
            .expect(name);
        assert_eq!(m.activity, None);
        let (next, remaining) = (m.next.unwrap(), m.remaining.unwrap());
        assert!((remaining - (next - m.current)).abs() < 1e-6);
    }
    assert!(
        stats
            .milestones
            .iter()
            .all(|m| m.ladder != "flights" && m.ladder != "flight_hours")
    );
}

#[test]
fn unknown_metric_is_an_error() {
    let core = with_tour("metric");
    let mut q = query(None, vec![]);
    q.metric = "speed".into();
    let error = core.tour_statistics(q).unwrap_err();
    assert_eq!(error.code(), "unknown_activity");
}

#[test]
fn refresh_reports_and_is_repeatable() {
    let core = with_tour("refresh");
    core.refresh_tour_values().unwrap();
    let again = core.refresh_tour_values().unwrap();
    assert_eq!(again.recomputed, 0);
    assert_eq!(again.terrain, 0);
}

#[test]
fn empty_account_is_empty() {
    let core = open(&setup("empty"));
    let stats = core.tour_statistics(query(None, vec![])).unwrap();
    assert_eq!(stats.sums.tours, 0);
    assert!(stats.records.is_empty());
    assert_eq!(stats.first_tour_ms, None);
    assert!(stats.milestones.iter().any(|m| m.ladder == "ascent"));
    assert!(stats.milestones.iter().any(|m| m.ladder == "distance"));
}

#[test]
fn energy_metric_is_known() {
    let core = with_tour("energy-metric");
    let mut q = query(None, vec![]);
    q.metric = "energy".into();
    core.tour_statistics(q).unwrap();
}

#[test]
fn tour_stats_carry_energy() {
    // A tour without body data: no energy, one tour without a value.
    let core = with_tour("energy");
    let stats = core.tour_statistics(query(None, vec![])).unwrap();
    assert_eq!(stats.sums.energy_kcal, None);
    assert_eq!(stats.sums.energy_missing, 1);
    assert!(!stats.body);
    assert!(stats.sports.iter().all(|s| s.energy_kcal.is_none()));
    let day = span(1_699_000_000_000, 1_701_000_000_000);
    let stats = core.tour_statistics(query(None, vec![day])).unwrap();
    assert_eq!(stats.bars[0].energy_kcal, 0.0);
}

#[test]
fn debug_shows_no_energy() {
    // The energy fields stay out of logs and `{:?}` output.
    let sums = outdoor_core::StatsSums {
        distance_m: 1.0,
        ascent_m: 2.0,
        descent_m: 3.0,
        moving_s: 4.0,
        pause_s: 5.0,
        tours: 6,
        energy_kcal: Some(48_317.0),
        energy_missing: 7,
    };
    let sport = outdoor_core::StatsSport {
        activity: "hike".into(),
        distance_m: 1.0,
        ascent_m: 2.0,
        descent_m: 3.0,
        moving_s: 4.0,
        energy_kcal: Some(48_317.0),
    };
    let bar = outdoor_core::StatsBar {
        moving_s: 1.0,
        distance_m: 2.0,
        ascent_m: 3.0,
        energy_kcal: 48_317.0,
    };
    for text in [
        format!("{sums:?}"),
        format!("{sport:?}"),
        format!("{bar:?}"),
    ] {
        assert!(!text.contains("energy"), "{text}");
        assert!(!text.contains("48317"), "{text}");
    }
}
