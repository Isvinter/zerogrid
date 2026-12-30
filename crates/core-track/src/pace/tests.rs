use super::*;
use crate::geo::EARTH_RADIUS_M;
use crate::{Segment, SegmentReason, Track, TrackPoint};

const STEP_S: i64 = 5;

/// Goes on northwards from the last point, a fix every 5 s.
fn add(points: &mut Vec<TrackPoint>, kmh: f64, minutes: i64, climb_per_km: f64) {
    if points.is_empty() {
        let mut start = TrackPoint::new(47.0, 11.0);
        start.ele = Some(1000.0);
        start.time_ms = Some(0);
        points.push(start);
    }
    let step_m = kmh / 3.6 * STEP_S as f64;
    for _ in 0..minutes * 60 / STEP_S {
        let mut p = points[points.len() - 1];
        p.lat += (step_m / EARTH_RADIUS_M).to_degrees();
        p.ele = p.ele.map(|e| e + climb_per_km * step_m / 1000.0);
        p.time_ms = p.time_ms.map(|t| t + STEP_S * 1000);
        points.push(p);
    }
}

fn track(points: Vec<TrackPoint>) -> Track {
    Track {
        segments: vec![Segment {
            points,
            ..Segment::default()
        }],
        ..Track::default()
    }
}

/// One section with each of the speeds for `minutes_each`.
fn ride(kmh: &[f64], minutes_each: i64, climb_per_km: f64) -> Track {
    let mut points = Vec::new();
    for &v in kmh {
        add(&mut points, v, minutes_each, climb_per_km);
    }
    track(points)
}

fn hint_of(track: &Track, activity: Activity, longboard: bool) -> Option<Hint> {
    hint(&pace(track).expect("a pace"), activity, longboard)
}

#[test]
fn a_flat_steady_ride_at_14_kmh_is_a_longboard() {
    let t = ride(&[14.0], 30, 0.0);
    for a in [Activity::Hike, Activity::Bike, Activity::Other] {
        assert_eq!(hint_of(&t, a, true), Some(Hint::Longboard), "{a:?}");
    }
    assert_eq!(hint_of(&t, Activity::Hike, false), Some(Hint::Bike));
    assert_eq!(hint_of(&t, Activity::Bike, false), None);
    assert_eq!(hint_of(&t, Activity::Other, false), None);
    assert_eq!(hint_of(&t, Activity::Longboard, true), None);
}

/// A pace well inside what a longboard tour looks like.
const ROLLING: Pace = Pace {
    distance_m: 5000.0,
    median_kmh: 14.0,
    fast_kmh: 16.0,
    climb_per_km: 0.0,
    car_m: 0.0,
};

#[test]
fn the_bounds_of_a_longboard() {
    // Stored as a ride, so that the bike hint cannot stand in.
    let check = |change: fn(&mut Pace, f64), value: f64, inside: bool| {
        let mut p = ROLLING;
        change(&mut p, value);
        let expected = inside.then_some(Hint::Longboard);
        assert_eq!(hint(&p, Activity::Bike, true), expected, "{p:?}");
    };
    let distance = |p: &mut Pace, v| p.distance_m = v;
    check(distance, 1001.0, true);
    check(distance, 999.0, false);
    let median = |p: &mut Pace, v| p.median_kmh = v;
    check(median, 11.5, true);
    check(median, 11.49, false);
    check(median, 16.5, true);
    check(median, 16.51, false);
    let fast = |p: &mut Pace, v| p.fast_kmh = v;
    check(fast, 14.0, true);
    check(fast, 13.99, false);
    check(fast, 18.6, true);
    check(fast, 18.61, false);
    let climb = |p: &mut Pace, v| p.climb_per_km = v;
    check(climb, 2.99, true);
    check(climb, 3.0, false);
}

#[test]
fn the_bounds_of_a_bike() {
    let check = |change: fn(&mut Pace, f64), value: f64, inside: bool| {
        let mut p = Pace {
            median_kmh: 20.0,
            fast_kmh: 30.0,
            ..ROLLING
        };
        change(&mut p, value);
        let expected = inside.then_some(Hint::Bike);
        assert_eq!(hint(&p, Activity::Hike, false), expected, "{p:?}");
    };
    let median = |p: &mut Pace, v| p.median_kmh = v;
    check(median, 12.01, true);
    check(median, 12.0, false);
    let fast = |p: &mut Pace, v| p.fast_kmh = v;
    check(fast, 40.0, true);
    check(fast, 40.01, false);
    let climb = |p: &mut Pace, v| p.climb_per_km = v;
    check(climb, 29.99, true);
    check(climb, 30.0, false);
}

#[test]
fn half_of_the_way_by_car_makes_a_drive() {
    let of = |car_m| hint(&Pace { car_m, ..ROLLING }, Activity::Bike, false);
    assert_eq!(of(2500.0), Some(Hint::Car));
    assert_eq!(of(2499.0), Some(Hint::PartlyCar));
}

#[test]
fn a_walk_is_a_walk() {
    assert_eq!(hint_of(&ride(&[5.0], 30, 0.0), Activity::Hike, true), None);
}

#[test]
fn a_ride_stored_as_a_walk_is_a_bike() {
    let t = ride(&[25.0], 30, 0.0);
    assert_eq!(hint_of(&t, Activity::Hike, true), Some(Hint::Bike));
    assert_eq!(hint_of(&t, Activity::Bike, true), None);
}

#[test]
fn a_drive_is_a_car_whatever_the_sport() {
    let t = ride(&[100.0], 30, 0.0);
    for a in Activity::TOURS {
        assert_eq!(hint_of(&t, a, true), Some(Hint::Car), "{a:?}");
    }
    assert_eq!(hint_of(&t, Activity::Flight, true), None);
    // Overlapping windows count the way once.
    let p = pace(&t).unwrap();
    assert!((p.car_m - p.distance_m).abs() < 1.0, "{p:?}");
}

#[test]
fn a_drive_home_is_a_part() {
    let mut points = Vec::new();
    add(&mut points, 4.0, 120, 100.0);
    add(&mut points, 75.0, 4, -20.0);
    let t = track(points);
    assert_eq!(hint_of(&t, Activity::SkiTour, false), Some(Hint::PartlyCar));
    let car_m = pace(&t).unwrap().car_m;
    assert!((car_m - 5000.0).abs() < 250.0, "{car_m}");
}

#[test]
fn a_drive_without_elevation_counts_as_flat() {
    let mut t = ride(&[90.0], 5, -80.0);
    for p in &mut t.segments[0].points {
        p.ele = None;
    }
    assert_eq!(hint_of(&t, Activity::Bike, false), Some(Hint::Car));
}

#[test]
fn a_fast_descent_is_no_car() {
    let t = ride(&[90.0], 5, -80.0);
    assert_eq!(pace(&t).unwrap().car_m, 0.0);
    assert_eq!(hint_of(&t, Activity::Bike, false), None);
}

#[test]
fn a_road_bike_at_55_kmh_on_the_flat_is_no_car() {
    let t = ride(&[55.0], 30, 0.0);
    assert_eq!(pace(&t).unwrap().car_m, 0.0);
    assert_eq!(hint_of(&t, Activity::Bike, false), None);
}

#[test]
fn a_jump_of_the_receiver_is_no_car() {
    let mut t = ride(&[5.0], 30, 0.0);
    t.segments[0].points[100].lat += (3000.0 / EARTH_RADIUS_M).to_degrees();
    assert_eq!(pace(&t).unwrap().car_m, 0.0);
    assert_eq!(hint_of(&t, Activity::Hike, false), None);
}

#[test]
fn a_day_on_the_slope_is_no_bike() {
    let t = ride(&[10.0, 14.0, 20.0], 20, 110.0);
    let p = pace(&t).unwrap();
    assert!((p.median_kmh - 14.0).abs() < 0.1, "{p:?}");
    assert!((p.climb_per_km - 110.0).abs() < 2.0, "{p:?}");
    assert_eq!(hint(&p, Activity::Hike, true), None);
}

#[test]
fn small_waves_are_no_climb() {
    let mut t = ride(&[14.0], 30, 0.0);
    for (i, p) in t.segments[0].points.iter_mut().enumerate() {
        p.ele = Some(1000.0 + if i % 2 == 0 { 0.0 } else { 7.0 });
    }
    assert_eq!(pace(&t).unwrap().climb_per_km, 0.0);
}

#[test]
fn rests_and_slow_windows_do_not_slow_the_pace() {
    let mut points = Vec::new();
    add(&mut points, 14.0, 20, 0.0);
    // Standing about, longer than the ride.
    add(&mut points, 1.0, 40, 0.0);
    let mut t = track(points);
    let mut rest = ride(&[4.0], 60, 0.0).segments.remove(0);
    rest.reason = SegmentReason::Rest;
    t.segments.push(rest);
    let p = pace(&t).unwrap();
    assert!((p.median_kmh - 14.0).abs() < 0.1, "{p:?}");
    // 20 minutes at 14 km/h and 40 at 1 km/h, nothing of the rest.
    assert!((p.distance_m - 5333.3).abs() < 1.0, "{p:?}");
}

#[test]
fn a_hole_in_the_recording_is_no_slow_window() {
    // 20 windows at 14 km/h, then 30 fixes far apart, at 5 km/h between them.
    let median_with_fixes_every = |seconds: i64| {
        let mut points = Vec::new();
        add(&mut points, 14.0, 10, 0.0);
        for _ in 0..30 {
            let mut p = points[points.len() - 1];
            p.lat += (5.0 / 3.6 * seconds as f64 / EARTH_RADIUS_M).to_degrees();
            p.time_ms = p.time_ms.map(|t| t + seconds * 1000);
            points.push(p);
        }
        pace(&track(points)).unwrap().median_kmh
    };
    assert!((median_with_fixes_every(120) - 14.0).abs() < 0.1);
    assert!((median_with_fixes_every(115) - 5.0).abs() < 0.1);
}

#[test]
fn nothing_without_times() {
    let good = ride(&[14.0], 30, 0.0).segments.remove(0).points;
    let with = |time: fn(i64) -> Option<i64>| {
        let mut points = good.clone();
        for (i, p) in points.iter_mut().enumerate() {
            p.time_ms = time(i as i64);
        }
        track(points)
    };
    assert_eq!(pace(&with(|_| None)), None);
    assert_eq!(pace(&track(good[..1].to_vec())), None);
    assert_eq!(pace(&with(|_| Some(7))), None);
    assert_eq!(pace(&with(|i| Some(-i * 5000))), None);
    assert_eq!(pace(&Track::default()), None);
}
