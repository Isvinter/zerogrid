#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_track::{
    Activity, EnergyBlocks, RulesVersion, SECTION_RULES_VERSION, Segment, SegmentReason,
    StatsParams, TourSections, TourValues, Track, TrackPoint, TrackStats, section_blocks,
    tour_values,
};

const M_PER_DEG_LAT: f64 = 111_195.08;
const T0: i64 = 1_700_000_000_000;

/// `n` points heading north, `step_m` apart, `dt_s` seconds apart, climbing
/// `climb_m` per point.
fn line(
    start_lat: f64,
    n: usize,
    step_m: f64,
    t0_ms: i64,
    dt_s: f64,
    climb_m: f64,
) -> Vec<TrackPoint> {
    (0..n)
        .map(|i| {
            let mut p = TrackPoint::new(start_lat + i as f64 * step_m / M_PER_DEG_LAT, 11.0);
            p.time_ms = Some(t0_ms + (i as f64 * dt_s * 1000.0) as i64);
            p.ele = Some(500.0 + i as f64 * climb_m);
            p
        })
        .collect()
}

fn segment(points: Vec<TrackPoint>, activity: Option<Activity>, reason: SegmentReason) -> Segment {
    Segment {
        points,
        activity,
        reason,
    }
}

/// Bike section, a rest, then a hike section.
fn mixed_tour() -> Track {
    let bike = line(47.0, 101, 5.0, T0, 1.0, 0.5);
    let end_lat = 47.0 + 500.0 / M_PER_DEG_LAT;
    let rest: Vec<TrackPoint> = (0..60)
        .map(|i| {
            let mut p = TrackPoint::new(end_lat, 11.0);
            p.time_ms = Some(T0 + 101_000 + i * 5_000);
            p.ele = Some(550.0);
            p
        })
        .collect();
    let hike = line(end_lat, 101, 1.5, T0 + 500_000, 1.0, 0.3);
    Track {
        name: None,
        activity: Some(Activity::Bike),
        segments: vec![
            segment(bike, Some(Activity::Bike), SegmentReason::Start),
            segment(rest, Some(Activity::Bike), SegmentReason::Rest),
            segment(hike, Some(Activity::Hike), SegmentReason::RestEnd),
        ],
    }
}

fn sample_sections() -> TourSections {
    tour_values(&mixed_tour()).sections
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-6, "{what}: {a} vs {b}");
}

#[test]
fn sections_sum_to_the_total() {
    let t = mixed_tour();
    let v = tour_values(&t);
    assert_eq!(v.sections.v, SECTION_RULES_VERSION);
    assert_eq!(v.sections.sections.len(), t.segments.len());
    let s = &v.sections.sections;
    close(
        s.iter().map(|x| x.distance_m).sum(),
        v.stats.distance_m,
        "distance",
    );
    close(
        s.iter().map(|x| x.ascent_m).sum(),
        v.stats.ascent_m,
        "ascent",
    );
    close(
        s.iter().map(|x| x.total_time_s).sum(),
        v.stats.total_time_s,
        "total time",
    );
    close(
        s.iter().map(|x| x.moving_time_s).sum(),
        v.stats.moving_time_s,
        "moving time",
    );
    assert!(v.stats.distance_m > 0.0 && v.stats.ascent_m > 0.0);
}

#[test]
fn a_rest_is_marked_and_has_only_time() {
    let s = sample_sections();
    let r = &s.sections[1];
    assert!(r.rest);
    assert!(!s.sections[0].rest);
    assert_eq!(r.distance_m, 0.0);
    assert_eq!(r.moving_time_s, 0.0);
    assert!(r.total_time_s > 0.0);
}

#[test]
fn a_section_takes_the_activity_of_the_tour_without_its_own() {
    let mut t = mixed_tour();
    t.activity = Some(Activity::Mtb);
    t.segments[0].activity = None;
    let s = tour_values(&t).sections;
    assert_eq!(s.sections[0].activity, Activity::Mtb);
    assert_eq!(s.sections[2].activity, Activity::Hike);
}

#[test]
fn start_is_the_first_fix_with_a_time() {
    let mut t = mixed_tour();
    assert_eq!(tour_values(&t).sections.sections[0].start_ms, Some(T0));
    t.segments[0].points[0].time_ms = None;
    assert_eq!(
        tour_values(&t).sections.sections[0].start_ms,
        Some(T0 + 1_000)
    );
    for seg in &mut t.segments {
        for p in &mut seg.points {
            p.time_ms = None;
        }
    }
    assert!(
        tour_values(&t)
            .sections
            .sections
            .iter()
            .all(|x| x.start_ms.is_none())
    );
}

fn dem_stats(ascent: f64, descent: f64) -> TrackStats {
    TrackStats {
        ascent_m: ascent,
        descent_m: descent,
        ..Default::default()
    }
}

#[test]
fn terrain_replaces_receiver_elevation() {
    let mut s = sample_sections();
    let gps = s.sections[0].ascent_m;
    assert_eq!(s.sections[0].ascent(), gps);
    assert!(!s.has_terrain());
    let before = s.clone();
    assert!(!s.set_terrain(&[dem_stats(1.0, 2.0)], &[None]));
    assert_eq!(s, before);
    let dem = [
        dem_stats(11.0, 12.0),
        dem_stats(0.0, 0.0),
        dem_stats(21.0, 22.0),
    ];
    assert!(!s.set_terrain(&dem, &[None]));
    assert_eq!(s, before);

    let gps_energy = s.sections[0].blocks();
    assert!(gps_energy.is_some());
    assert!(s.set_terrain(&dem, &[Some(blocks(1.0, 2.0)), None, None]));
    assert_eq!(s.sections[0].ascent(), 11.0);
    assert_eq!(s.sections[0].descent(), 12.0);
    assert_eq!(s.sections[2].ascent(), 21.0);
    assert!(s.has_terrain());
    assert_eq!(s.sections[0].blocks(), Some(blocks(1.0, 2.0)));
    assert_eq!(s.sections[0].energy, gps_energy);
    assert_eq!(s.sections[2].blocks(), s.sections[2].energy);
}

fn blocks(per_kg_j: f64, fixed_j: f64) -> EnergyBlocks {
    EnergyBlocks { per_kg_j, fixed_j }
}

/// The sample values as rules 1 left them: no energy blocks, terrain values.
fn sections_of_rules_1() -> TourSections {
    let mut s = sample_sections();
    s.v = 1;
    for (i, x) in s.sections.iter_mut().enumerate() {
        x.energy = None;
        x.dem_ascent_m = Some(10.0 + i as f64);
        x.dem_descent_m = Some(20.0 + i as f64);
    }
    s
}

#[test]
fn upgrade_keeps_every_old_value() {
    let old = sections_of_rules_1();
    assert!(old.needs_upgrade(3));
    assert!(!old.needs_upgrade(2));
    assert!(!old.fits(3));
    let energy = section_blocks(&mixed_tour(), StatsParams::for_activity);
    assert!(energy[0].is_some() && energy[1].is_none() && energy[2].is_some());

    let mut s = old.clone();
    assert!(!s.upgrade(&energy[..2]));
    assert_eq!(s, old);
    assert!(s.upgrade(&energy));
    assert_eq!(s.v, SECTION_RULES_VERSION);
    assert!(s.fits(3) && !s.needs_upgrade(3));
    for (x, e) in s.sections.iter().zip(&energy) {
        assert_eq!(x.energy, *e);
        assert_eq!(x.dem_energy, None);
    }
    let mut back = s.clone();
    back.v = old.v;
    for x in &mut back.sections {
        x.energy = None;
    }
    assert_eq!(back, old);
}

#[test]
fn add_terrain_energy_fills_only_gaps() {
    let mut s = sections_of_rules_1();
    // Old values lack terrain blocks before the upgrade as well.
    assert!(s.lacks_terrain_energy());
    let energy = section_blocks(&mixed_tour(), StatsParams::for_activity);
    assert!(s.upgrade(&energy));
    s.sections[0].dem_energy = Some(blocks(1.0, 2.0));
    // The rest has neither blocks nor a model and lacks nothing.
    assert!(s.lacks_terrain_energy());

    let before = s.clone();
    let terrain = [Some(blocks(3.0, 4.0)), None, Some(blocks(5.0, 6.0))];
    assert!(!s.add_terrain_energy(&terrain[..1]));
    assert_eq!(s, before);
    assert!(s.add_terrain_energy(&terrain));
    assert!(!s.lacks_terrain_energy());
    assert_eq!(s.sections[0].dem_energy, Some(blocks(1.0, 2.0)));
    assert_eq!(s.sections[1].dem_energy, None);
    assert_eq!(s.sections[2].dem_energy, Some(blocks(5.0, 6.0)));
    assert_eq!(s.sections[2].blocks(), Some(blocks(5.0, 6.0)));
    for (x, b) in s.sections.iter().zip(&before.sections) {
        assert_eq!(x.energy, b.energy);
        assert_eq!(x.dem_ascent_m, b.dem_ascent_m);
        assert_eq!(x.dem_descent_m, b.dem_descent_m);
    }
}

#[test]
fn values_of_rules_1_read_without_blocks() {
    let json = r#"{"v":1,"sections":[{"activity":"hike","rest":false,"start_ms":5,
        "distance_m":1.0,"ascent_m":2.0,"descent_m":3.0,"dem_ascent_m":4.0,
        "dem_descent_m":5.0,"total_time_s":4.0,"moving_time_s":3.0,
        "max_speed_mps":5.0,"max_ele_m":600.0}]}"#;
    let s: TourSections = serde_json::from_str(json).unwrap();
    assert_eq!(s.v, 1);
    let x = &s.sections[0];
    assert_eq!((x.energy, x.dem_energy, x.blocks()), (None, None, None));
    assert_eq!(x.dem_ascent_m, Some(4.0));
    assert!(x.is_sound());
    assert!(s.needs_upgrade(1));
    // Written again, the values keep their old shape.
    let again = serde_json::to_string(&s).unwrap();
    assert!(!again.contains("energy"), "{again}");
    assert_eq!(serde_json::from_str::<TourSections>(&again).unwrap(), s);
}

#[test]
fn fits_checks_version_and_count() {
    let mut s = sample_sections();
    assert!(s.fits(3));
    assert!(!s.fits(2));
    // Values of newer rules count as they are; older ones are to be computed anew.
    s.v = SECTION_RULES_VERSION + 1;
    assert!(s.fits(3));
    assert!(!s.fits(2));
    s.v = SECTION_RULES_VERSION - 1;
    assert!(!s.fits(3));
}

#[test]
fn rules_version_tells_newer_rules_also_of_values_of_another_shape() {
    let version = |json: &str| serde_json::from_str::<RulesVersion>(json).unwrap();
    assert!(!version(&format!("{{\"v\":{SECTION_RULES_VERSION}}}")).is_newer());
    assert!(!version(r#"{"v":0,"sections":[]}"#).is_newer());
    let newer = SECTION_RULES_VERSION + 1;
    assert!(
        version(&format!(
            r#"{{"v":{newer},"sections":{{"other":"shape"}}}}"#
        ))
        .is_newer()
    );
    assert!(serde_json::from_str::<RulesVersion>(r#"{"v":"two"}"#).is_err());
}

#[test]
fn values_with_a_non_finite_total_or_an_unsound_section_are_not_sound() {
    let sound = TourValues {
        stats: TrackStats::default(),
        sections: sample_sections(),
    };
    assert!(sound.is_sound());
    let mut v = sound.clone();
    v.stats.avg_moving_speed_mps = f64::NAN;
    assert!(!v.is_sound());
    let mut v = sound.clone();
    v.stats.max_ele_m = Some(f64::INFINITY);
    assert!(!v.is_sound());
    let mut v = sound;
    v.sections.sections[1].moving_time_s = f64::NAN;
    assert!(!v.is_sound());
}

#[test]
fn empty_values_have_no_sections_under_the_current_rules() {
    let empty = TourValues::empty();
    assert_eq!(empty.stats, TrackStats::default());
    assert_eq!(empty.sections.v, SECTION_RULES_VERSION);
    assert!(empty.sections.sections.is_empty());
    assert!(empty.sections.fits(0));
}

#[test]
fn old_json_without_terrain_fields_reads() {
    let json = r#"{"v":1,"sections":[{"activity":"bike","rest":false,"start_ms":null,
        "distance_m":1.0,"ascent_m":2.0,"descent_m":3.0,"total_time_s":4.0,
        "moving_time_s":3.0,"max_speed_mps":5.0,"max_ele_m":null}]}"#;
    let s: TourSections = serde_json::from_str(json).unwrap();
    assert_eq!(s.sections[0].dem_ascent_m, None);
    assert_eq!(s.sections[0].dem_descent_m, None);
    assert_eq!(s.sections[0].pause_s(), 1.0);
}

#[test]
fn non_finite_values_are_not_sound() {
    let s = sample_sections();
    assert!(s.sections.iter().all(|x| x.is_sound()));
    let mut x = s.sections[0].clone();
    x.distance_m = f64::NAN;
    assert!(!x.is_sound());
    let mut x = s.sections[0].clone();
    x.ascent_m = -1.0;
    assert!(!x.is_sound());
    let mut x = s.sections[0].clone();
    x.dem_descent_m = Some(f64::INFINITY);
    assert!(!x.is_sound());
    let mut x = s.sections[0].clone();
    x.energy = Some(blocks(f64::NAN, 0.0));
    assert!(!x.is_sound());
    let mut x = s.sections[0].clone();
    x.dem_energy = Some(blocks(1.0, -1.0));
    assert!(!x.is_sound());
    // A gentle descent by bike: negative per kg, but nothing negative for 110 kg.
    let mut x = s.sections[0].clone();
    x.energy = Some(blocks(-500.0, 80_000.0));
    x.dem_energy = Some(blocks(-500.0, 55_000.0));
    assert!(x.is_sound());
    x.dem_energy = Some(blocks(-500.0, 54_999.0));
    assert!(!x.is_sound());
}
