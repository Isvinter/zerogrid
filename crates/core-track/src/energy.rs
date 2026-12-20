//! Building blocks of the energy expenditure of a tour section.
//!
//! Each section with a model yields two numbers of metabolic energy above rest:
//! one per kg of moved mass and one independent of it (air drag). Body data turn
//! them into kcal later; the blocks themselves depend only on the points. The
//! formulas and their sources are in `docs/ALGORITHMEN.md`, section 14.

use serde::{Deserialize, Serialize};

use crate::filter::filter_segment;
use crate::stats::{
    SegmentWay, SpeedEstimate, gap_chunks, moving_intervals, point_speeds, run_times,
    smooth_by_distance,
};
use crate::{Activity, Segment, StatsParams, Track};

/// Metabolic energy above rest of one section, in joules.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnergyBlocks {
    /// Per kg of moved mass (body, bike, extra load).
    pub per_kg_j: f64,
    /// Independent of the mass: air drag.
    pub fixed_j: f64,
}

impl EnergyBlocks {
    const ZERO: EnergyBlocks = EnergyBlocks {
        per_kg_j: 0.0,
        fixed_j: 0.0,
    };

    /// Whether both numbers are finite and not negative.
    pub fn is_sound(&self) -> bool {
        let ok = |x: f64| x.is_finite() && x >= 0.0;
        ok(self.per_kg_j) && ok(self.fixed_j)
    }
}

/// Whether the energy of an activity is estimated at all.
pub fn has_model(activity: Activity) -> bool {
    matches!(
        activity,
        Activity::Bike | Activity::Mtb | Activity::Hike | Activity::SkiTour
    )
}

/// The building blocks of every section (segment) of a track, each with the
/// parameters of its own activity, like [`crate::compute_section_stats`]. One
/// entry per segment; `None` for a rest, an activity without model, a section
/// without times (except hiking, which counts by distance alone) and a sum
/// that is not sound.
pub fn section_blocks(
    track: &Track,
    params_of: impl Fn(Activity) -> StatsParams,
) -> Vec<Option<EnergyBlocks>> {
    track
        .segments
        .iter()
        .enumerate()
        .map(|(i, segment)| {
            let activity = track.segment_activity(i);
            if segment.is_rest() || !has_model(activity) {
                return None;
            }
            segment_blocks(segment, activity, &params_of(activity))
        })
        .collect()
}

/// Length of way over which the grade of a leg is taken, at least.
const GRADE_WINDOW_M: f64 = 30.0;

/// Standard gravity, m/s².
const G: f64 = 9.81;
/// Grade range of the walking formula (Minetti et al. 2002).
const WALK_GRADE_LIMIT: f64 = 0.45;
/// Ski tour: walking cost factor uphill and on the flat (snow, skis).
const SKI_UP_FACTOR: f64 = 1.3;
/// Ski tour: steeper than this downhill counts by time.
const SKI_DOWN_GRADE: f64 = -0.03;
/// Ski tour downhill, J per kg and second (about 4 MET above rest).
const SKI_DOWN_J_PER_KG_S: f64 = 4.65;
/// Grade range of the cycling formula.
const BIKE_GRADE_LIMIT: f64 = 0.25;
/// Mass that decides whether a leg rolls by itself (downhill rule), kg.
const BIKE_REFERENCE_MASS_KG: f64 = 110.0;
/// Drivetrain efficiency times muscle efficiency: mechanical to metabolic.
const BIKE_EFFICIENCY: f64 = 0.97 * 0.24;
/// Moving the legs without load, J per kg and second (about 1 MET).
const PEDAL_J_PER_KG_S: f64 = 1.2;
/// Speed rise, m/s, from the last low before an acceleration counts (and
/// fall from the last high before a new low is taken): GPS noise in the speed
/// must not add kinetic energy. Starting from a stop counts in full.
const KINETIC_HYSTERESIS_MPS: f64 = 3.0;
/// Air density at sea level, kg/m³, and its scale height, m.
const AIR_DENSITY: f64 = 1.225;
const AIR_SCALE_HEIGHT_M: f64 = 8400.0;

/// Rolling resistance coefficient and drag area (m²) of a bike activity.
fn bike_coefficients(activity: Activity) -> (f64, f64) {
    match activity {
        Activity::Mtb => (0.015, 0.60),
        _ => (0.008, 0.55),
    }
}

/// Timing of a leg: duration, mean speed and the kinetic energy gained on it.
#[derive(Clone, Copy)]
struct Timing {
    dt_s: f64,
    v_mps: f64,
    /// Rise of v²/2 counted on this leg, J per kg (see [`kinetic_gains`]).
    kinetic_j_per_kg: f64,
}

/// The way between two consecutive fixes.
struct Leg {
    distance_m: f64,
    grade: f64,
    /// Elevation for the air density, 0 without elevations.
    ele_m: f64,
    timing: Option<Timing>,
}

/// Sum over the legs of one segment that count; see [`section_blocks`].
fn segment_blocks(
    segment: &Segment,
    activity: Activity,
    params: &StatsParams,
) -> Option<EnergyBlocks> {
    let runs = filter_segment(&segment.points, params);

    // Way along the segment and its elevation profile, built as for its ascent.
    let way = SegmentWay::new(&runs, params.min_move_m);
    let smoothed = smooth_by_distance(&way.profile, params.ele_smooth_m);
    let heights = Heights(way.profile.iter().map(|(d, _)| *d).zip(smoothed).collect());

    let mut sum = EnergyBlocks::ZERO;
    let mut add = |along: &[f64], k: usize, timing: Option<Timing>| {
        let (from, to) = (along[k - 1], along[k]);
        let leg = Leg {
            distance_m: to - from,
            grade: heights.grade(from, to),
            ele_m: heights.at((from + to) / 2.0).unwrap_or(0.0),
            timing,
        };
        if let Some(b) = leg_blocks(activity, &leg) {
            sum.per_kg_j += b.per_kg_j;
            sum.fixed_j += b.fixed_j;
        }
    };

    let mut timed = false;
    for (run, along) in runs.iter().zip(&way.along) {
        match run_times(run) {
            Some(t) => {
                timed = true;
                for (chunk, _) in gap_chunks(&t, params.max_gap_s) {
                    let (points, times) = (&run[chunk.clone()], &t[chunk.clone()]);
                    let net = SpeedEstimate::NetDisplacement;
                    let moving = point_speeds(points, times, params.move_window_s, net);
                    // Like the maximum speed: wrong timestamps cannot raise it.
                    let median = SpeedEstimate::MedianOfIntervals;
                    let speeds = point_speeds(points, times, params.speed_window_s, median);
                    let gains = kinetic_gains(&speeds);
                    let along = &along[chunk];
                    moving_intervals(times, &moving, params, |ks| {
                        for k in ks {
                            let timing = Timing {
                                dt_s: (times[k] - times[k - 1]) as f64 / 1000.0,
                                v_mps: (speeds[k - 1] + speeds[k]) / 2.0,
                                kinetic_j_per_kg: gains[k],
                            };
                            add(along, k, Some(timing));
                        }
                    });
                }
            }
            // Walking costs by distance; without times every leg counts.
            None if activity == Activity::Hike => {
                for k in 1..run.len() {
                    add(along, k, None);
                }
            }
            None => {}
        }
    }
    if !timed && activity != Activity::Hike {
        return None;
    }
    sum.is_sound().then_some(sum)
}

/// Kinetic energy gained per kg on each leg `k` (from fix `k - 1` to fix `k`;
/// entry 0 is 0) of a stretch with speeds `v`. Only real accelerations count:
/// with hysteresis like the ascent, a rise counts once the speed is
/// [`KINETIC_HYSTERESIS_MPS`] above the last low, then each new high adds to
/// the leg that reached it; a new low is taken only after a fall of as much.
/// Wiggles of a noisy speed around a steady pace add nothing.
fn kinetic_gains(v: &[f64]) -> Vec<f64> {
    enum Trend {
        Unknown { low: f64, high: f64 },
        Up { high: f64 },
        Down { low: f64 },
    }
    let energy = |v: f64| v * v / 2.0;
    let th = KINETIC_HYSTERESIS_MPS;
    let mut gains = vec![0.0; v.len()];
    let Some(&first) = v.first() else {
        return gains;
    };
    let mut trend = Trend::Unknown {
        low: first,
        high: first,
    };
    for (k, &x) in v.iter().enumerate().skip(1) {
        trend = match trend {
            Trend::Unknown { low, high } => {
                if x - low >= th {
                    gains[k] = energy(x) - energy(low);
                    Trend::Up { high: x }
                } else if high - x >= th {
                    Trend::Down { low: x }
                } else {
                    Trend::Unknown {
                        low: low.min(x),
                        high: high.max(x),
                    }
                }
            }
            Trend::Up { high } => {
                if x > high {
                    gains[k] = energy(x) - energy(high);
                    Trend::Up { high: x }
                } else if high - x >= th {
                    Trend::Down { low: x }
                } else {
                    Trend::Up { high }
                }
            }
            Trend::Down { low } => {
                if x < low {
                    Trend::Down { low: x }
                } else if x - low >= th {
                    gains[k] = energy(x) - energy(low);
                    Trend::Up { high: x }
                } else {
                    Trend::Down { low }
                }
            }
        };
    }
    gains
}

/// The blocks of one leg, `None` if it does not count.
fn leg_blocks(activity: Activity, leg: &Leg) -> Option<EnergyBlocks> {
    match activity {
        Activity::Hike => Some(EnergyBlocks {
            per_kg_j: walking_cost(leg.grade) * leg.distance_m,
            fixed_j: 0.0,
        }),
        Activity::SkiTour => {
            let per_kg_j = if leg.grade < SKI_DOWN_GRADE {
                SKI_DOWN_J_PER_KG_S * leg.timing?.dt_s
            } else {
                SKI_UP_FACTOR * walking_cost(leg.grade) * leg.distance_m
            };
            Some(EnergyBlocks {
                per_kg_j,
                fixed_j: 0.0,
            })
        }
        Activity::Bike | Activity::Mtb => {
            let Timing {
                dt_s,
                v_mps: v,
                kinetic_j_per_kg,
            } = leg.timing?;
            let (crr, cda) = bike_coefficients(activity);
            let grade = leg.grade.clamp(-BIKE_GRADE_LIMIT, BIKE_GRADE_LIMIT);
            let mass_per_kg = G * (crr + grade) * leg.distance_m + kinetic_j_per_kg;
            let density =
                AIR_DENSITY * (-leg.ele_m.clamp(-500.0, 9000.0) / AIR_SCALE_HEIGHT_M).exp();
            let air = 0.5 * density * cda * v * v * leg.distance_m;
            // Rolls by itself: no pedalling, nothing counts.
            if mass_per_kg * BIKE_REFERENCE_MASS_KG + air <= 0.0 {
                return None;
            }
            Some(EnergyBlocks {
                per_kg_j: mass_per_kg / BIKE_EFFICIENCY + PEDAL_J_PER_KG_S * dt_s,
                fixed_j: air / BIKE_EFFICIENCY,
            })
        }
        Activity::Longboard | Activity::Other | Activity::Flight => None,
    }
}

/// Metabolic cost of walking in J per kg and metre at `grade` (rise per metre),
/// after Minetti et al. 2002, J Appl Physiol 93: 1039.
fn walking_cost(grade: f64) -> f64 {
    let i = grade.clamp(-WALK_GRADE_LIMIT, WALK_GRADE_LIMIT);
    ((((280.5 * i - 58.7) * i - 76.8) * i + 51.9) * i + 19.6) * i + 2.5
}

/// Smoothed elevation profile of a segment: `(way along the segment, elevation)`,
/// way not decreasing.
struct Heights(Vec<(f64, f64)>);

impl Heights {
    /// Elevation at way `x`, linear between profile points, the nearest end
    /// outside them; `None` without elevations.
    fn at(&self, x: f64) -> Option<f64> {
        let (first, last) = (self.0.first()?, self.0.last()?);
        let i = self.0.partition_point(|(d, _)| *d <= x);
        Some(match i {
            0 => first.1,
            i if i == self.0.len() => last.1,
            i => {
                let ((x0, e0), (x1, e1)) = (self.0[i - 1], self.0[i]);
                e0 + (e1 - e0) * (x - x0) / (x1 - x0)
            }
        })
    }

    /// Grade of the way from `from` to `to`, as the elevation difference across
    /// a window of at least [`GRADE_WINDOW_M`] centred on it, shortened to the
    /// profile; 0 without elevations.
    fn grade(&self, from: f64, to: f64) -> f64 {
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else {
            return 0.0;
        };
        let mid = (from + to) / 2.0;
        let a = from.min(mid - GRADE_WINDOW_M / 2.0).max(first.0);
        let b = to.max(mid + GRADE_WINDOW_M / 2.0).min(last.0);
        match (self.at(a), self.at(b)) {
            (Some(ea), Some(eb)) if b > a => (eb - ea) / (b - a),
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::{Segment, SegmentReason, TrackPoint};

    const M_PER_DEG_LAT: f64 = 111_195.08;
    const T0: i64 = 1_700_000_000_000;

    /// A straight track heading north, `length_m` long at `speed_mps`, rising
    /// `grade` metres per metre from 0 m, a fix every `step_m`.
    fn line(length_m: f64, speed_mps: f64, grade: f64, step_m: f64) -> Vec<TrackPoint> {
        let n = (length_m / step_m).round() as usize;
        (0..=n)
            .map(|i| {
                let d = i as f64 * step_m;
                let mut p = TrackPoint::new(47.0 + d / M_PER_DEG_LAT, 11.0);
                p.time_ms = Some(T0 + (d / speed_mps * 1000.0).round() as i64);
                p.ele = Some(grade * d);
                p
            })
            .collect()
    }

    fn without_times(points: Vec<TrackPoint>) -> Vec<TrackPoint> {
        points
            .into_iter()
            .map(|p| TrackPoint { time_ms: None, ..p })
            .collect()
    }

    fn without_elevation(points: Vec<TrackPoint>) -> Vec<TrackPoint> {
        points
            .into_iter()
            .map(|p| TrackPoint { ele: None, ..p })
            .collect()
    }

    fn track(activity: Activity, reason: SegmentReason, points: Vec<TrackPoint>) -> Track {
        Track {
            name: None,
            activity: Some(activity),
            segments: vec![Segment {
                points,
                activity: None,
                reason,
            }],
        }
    }

    fn blocks(activity: Activity, points: Vec<TrackPoint>) -> Option<EnergyBlocks> {
        let t = track(activity, SegmentReason::Start, points);
        let all = section_blocks(&t, StatsParams::for_activity);
        assert_eq!(all.len(), 1);
        all[0]
    }

    fn within(value: f64, expected: f64, tolerance: f64) {
        assert!(
            (value - expected).abs() <= expected * tolerance,
            "{value} not within {tolerance} of {expected}"
        );
    }

    #[test]
    fn flat_walk_matches_minetti() {
        let b = blocks(Activity::Hike, line(5000.0, 1.25, 0.0, 3.75)).unwrap();
        within(b.per_kg_j, 5000.0 * 2.5, 0.03);
        assert_eq!(b.fixed_j, 0.0);
    }

    #[test]
    fn steep_walk_costs_at_least_2_5_times_flat() {
        let flat = blocks(Activity::Hike, line(5000.0, 1.25, 0.0, 3.75)).unwrap();
        let steep = blocks(Activity::Hike, line(5000.0, 1.25, 0.2, 3.75)).unwrap();
        assert!(
            steep.per_kg_j >= 2.5 * flat.per_kg_j,
            "{} vs {}",
            steep.per_kg_j,
            flat.per_kg_j
        );
    }

    #[test]
    fn walk_without_times_still_counts() {
        let b = blocks(Activity::Hike, without_times(line(5000.0, 1.25, 0.0, 3.75))).unwrap();
        within(b.per_kg_j, 5000.0 * 2.5, 0.03);
    }

    #[test]
    fn bike_without_times_has_none() {
        let points = without_times(line(10_000.0, 5.0, 0.0, 5.0));
        assert_eq!(blocks(Activity::Bike, points), None);
    }

    #[test]
    fn flat_ride_18_kmh() {
        let b = blocks(Activity::Bike, line(10_000.0, 5.0, 0.0, 5.0)).unwrap();
        let kcal = (b.per_kg_j * 89.0 + b.fixed_j) / 4184.0;
        assert!((180.0..=250.0).contains(&kcal), "{kcal} kcal");
    }

    #[test]
    fn long_descent_costs_nothing() {
        let v = 30.0 / 3.6;
        let b = blocks(Activity::Bike, line(5000.0, v, -0.08, v)).unwrap();
        assert_eq!(b.per_kg_j, 0.0);
        assert_eq!(b.fixed_j, 0.0);
    }

    #[test]
    fn faster_ride_costs_more_per_km() {
        let (slow, fast) = (15.0 / 3.6, 30.0 / 3.6);
        let slow = blocks(Activity::Bike, line(5000.0, slow, 0.0, slow)).unwrap();
        let fast = blocks(Activity::Bike, line(5000.0, fast, 0.0, fast)).unwrap();
        assert!(fast.fixed_j > slow.fixed_j, "{fast:?} vs {slow:?}");
    }

    #[test]
    fn mtb_rolls_harder_than_bike() {
        let v = 15.0 / 3.6;
        let bike = blocks(Activity::Bike, line(5000.0, v, 0.0, v)).unwrap();
        let mtb = blocks(Activity::Mtb, line(5000.0, v, 0.0, v)).unwrap();
        assert!(mtb.per_kg_j > bike.per_kg_j, "{mtb:?} vs {bike:?}");
    }

    #[test]
    fn ski_tour_descent_counts_by_time() {
        let b = blocks(Activity::SkiTour, line(3000.0, 5.0, -0.2, 5.0)).unwrap();
        within(b.per_kg_j, 600.0 * 4.65, 0.05);
        assert_eq!(b.fixed_j, 0.0);
    }

    #[test]
    fn rest_and_longboard_have_none() {
        let rest = track(
            Activity::Hike,
            SegmentReason::Rest,
            line(100.0, 1.0, 0.0, 1.0),
        );
        assert_eq!(section_blocks(&rest, StatsParams::for_activity), vec![None]);
        for activity in [Activity::Longboard, Activity::Other, Activity::Flight] {
            assert!(!has_model(activity));
            assert_eq!(blocks(activity, line(1000.0, 5.0, 0.0, 5.0)), None);
        }
        for activity in [
            Activity::Bike,
            Activity::Mtb,
            Activity::Hike,
            Activity::SkiTour,
        ] {
            assert!(has_model(activity));
        }
    }

    #[test]
    fn section_without_elevation_counts_as_flat() {
        for (activity, v) in [(Activity::Hike, 1.25), (Activity::Bike, 5.0)] {
            let flat = blocks(activity, line(2000.0, v, 0.0, v)).unwrap();
            let bare = blocks(activity, without_elevation(line(2000.0, v, 0.0, v))).unwrap();
            within(bare.per_kg_j, flat.per_kg_j, 1e-9);
            within(bare.fixed_j, flat.fixed_j, 1e-9);
        }
    }

    #[test]
    fn wild_points_stay_sound() {
        let mut points = line(2000.0, 5.0, 0.05, 5.0);
        points[100].lat += 5000.0 / M_PER_DEG_LAT;
        points[200].time_ms = points[150].time_ms;
        points[300].ele = Some(f64::NAN);
        points[310].ele = Some(f64::INFINITY);
        for activity in Activity::ALL {
            let t = track(activity, SegmentReason::Start, points.clone());
            for b in section_blocks(&t, StatsParams::for_activity) {
                assert!(b.is_none_or(|b| b.is_sound()), "{activity:?}: {b:?}");
            }
        }
    }

    /// Small deterministic generator of standard normal numbers.
    struct Noise(u64);

    impl Noise {
        fn uniform(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        }

        fn normal(&mut self) -> f64 {
            let (u, v) = (self.uniform(), self.uniform());
            (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
        }
    }

    /// Adds position noise of `sigma_m` per axis, correlated over `tau_s` like
    /// GPS errors (first-order process), and, with `doppler_sigma_mps`, a
    /// reported speed with that noise around the true `speed_mps`.
    fn noisy(
        points: Vec<TrackPoint>,
        sigma_m: f64,
        tau_s: f64,
        speed_mps: f64,
        doppler_sigma_mps: Option<f64>,
        seed: u64,
    ) -> Vec<TrackPoint> {
        let mut noise = Noise(seed);
        let (mut north, mut east) = (sigma_m * noise.normal(), sigma_m * noise.normal());
        let mut last_ms = points.first().and_then(|p| p.time_ms).unwrap_or(T0);
        let m_per_deg_lon = M_PER_DEG_LAT * 47.0_f64.to_radians().cos();
        points
            .into_iter()
            .map(|p| {
                let t = p.time_ms.unwrap_or(last_ms);
                let phi = (-((t - last_ms) as f64 / 1000.0) / tau_s).exp();
                let keep = (1.0 - phi * phi).sqrt() * sigma_m;
                north = phi * north + keep * noise.normal();
                east = phi * east + keep * noise.normal();
                last_ms = t;
                TrackPoint {
                    lat: p.lat + north / M_PER_DEG_LAT,
                    lon: p.lon + east / m_per_deg_lon,
                    speed_mps: doppler_sigma_mps
                        .map(|s| (speed_mps + s * noise.normal()).max(0.0) as f32),
                    ..p
                }
            })
            .collect()
    }

    /// The kinetic part of a bike section's `per_kg_j` (metabolic J/kg): what is
    /// left after rolling on the counted way and pedalling over the moving time.
    /// For tracks without elevation.
    fn kinetic_j_per_kg(points: Vec<TrackPoint>) -> (f64, EnergyBlocks) {
        let points = without_elevation(points);
        let b = blocks(Activity::Bike, points.clone()).unwrap();
        let t = track(Activity::Bike, SegmentReason::Start, points);
        let (stats, _) = crate::compute_section_stats(&t, StatsParams::for_activity);
        let (crr, _) = bike_coefficients(Activity::Bike);
        let rolling = G * crr * stats.distance_m / BIKE_EFFICIENCY;
        let pedal = PEDAL_J_PER_KG_S * stats.moving_time_s;
        (b.per_kg_j - rolling - pedal, b)
    }

    #[test]
    fn gps_noise_on_a_steady_ride_adds_little_kinetic_energy() {
        let cases = [
            ("sigma 2 m", 2.0, 1.0, None),
            ("sigma 4 m", 4.0, 1.0, None),
            ("sigma 4 m, every 2 s", 4.0, 2.0, None),
            ("sigma 4 m, Doppler", 4.0, 1.0, Some(0.3)),
        ];
        let mut shares = Vec::new();
        for (name, sigma_m, every_s, doppler) in cases {
            for seed in 1..=3 {
                let clean = line(10_000.0, 5.0, 0.0, 5.0 * every_s);
                let points = noisy(clean, sigma_m, 10.0, 5.0, doppler, seed);
                let (kinetic, b) = kinetic_j_per_kg(points);
                shares.push((name, seed, kinetic / b.per_kg_j));
            }
        }
        assert!(shares.iter().all(|(_, _, s)| *s < 0.10), "{shares:.3?}");
    }

    /// A ride at `v` with `stops` stops: brake to 0 in 5 s, stand 15 s,
    /// accelerate back to `v` in 5 s, then 200 m at `v`. Fixes every second.
    fn stop_and_go(v: f64, stops: usize) -> Vec<TrackPoint> {
        let mut speeds = vec![v; 40];
        for _ in 0..stops {
            speeds.extend((0..5).map(|i| v * (4 - i) as f64 / 5.0));
            speeds.extend([0.0; 15]);
            speeds.extend((1..=5).map(|i| v * i as f64 / 5.0));
            speeds.extend(vec![v; (200.0 / v) as usize]);
        }
        let mut d = 0.0;
        speeds
            .iter()
            .enumerate()
            .map(|(i, speed)| {
                if i > 0 {
                    d += (speeds[i - 1] + speed) / 2.0;
                }
                let mut p = TrackPoint::new(47.0 + d / M_PER_DEG_LAT, 11.0);
                p.time_ms = Some(T0 + i as i64 * 1000);
                p
            })
            .collect()
    }

    #[test]
    fn stop_and_go_counts_its_accelerations() {
        let true_kinetic = 10.0 * 5.0 * 5.0 / 2.0 / BIKE_EFFICIENCY;
        let (kinetic, _) = kinetic_j_per_kg(stop_and_go(5.0, 10));
        let ratio = kinetic / true_kinetic;
        assert!(
            (0.6..=1.2).contains(&ratio),
            "{ratio:.3} of the true kinetic energy"
        );
        let noisy = noisy(stop_and_go(5.0, 10), 2.0, 10.0, 5.0, None, 7);
        let (kinetic, _) = kinetic_j_per_kg(noisy);
        let ratio = kinetic / true_kinetic;
        assert!(
            (0.6..=1.2).contains(&ratio),
            "noisy: {ratio:.3} of the true kinetic energy"
        );
    }
}
