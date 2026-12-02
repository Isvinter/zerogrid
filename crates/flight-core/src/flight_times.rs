//! Takeoff and landing of a finished recording.
//!
//! Files of other apps go through the same [`FlightPhaseDetector`] that Sky uses live. It
//! expects about one sample per second with speed and climb rate. A file has neither, so
//! both are computed from the points around each second.

use serde::{Deserialize, Serialize};

use crate::flight_data::{AltitudeSource, climb_source};
use crate::flight_phase::{
    DEFAULT_TAKEOFF_SPEED_MPS, FlightPhaseDetector, MAX_GAP_S, PhaseEvent, PhaseSample,
};
use crate::flight_recording::{FlightPoint, FlightRecording};
use crate::geo::distance_m;
use crate::terrain::Terrain;

/// The speed is the straight line over this time, in seconds, so that the jitter of the
/// GPS does not count as movement.
pub const SPEED_WINDOW_S: f64 = 4.0;
/// The climb rate is the change of altitude over this time, in seconds.
pub const CLIMB_WINDOW_S: f64 = 10.0;
/// How long a rest at the end of the file must be to count as the landing, in seconds.
pub const END_REST_S: f64 = 10.0;
/// Windows get shorter at gaps and at both ends; below this, in seconds, there is no value.
const MIN_WINDOW_S: f64 = 2.0;
/// Upper bound of [`gap_limit_s`].
const MAX_GAP_LIMIT_S: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimesNote {
    Detected,
    /// No takeoff found: the times cover the whole recording.
    NoTakeoff,
    /// From the first takeoff to the last landing.
    SeveralTakeoffs,
    /// Sky marked the file as a session without a takeoff.
    MarkedNoTakeoff,
}

/// Times of two points of the recording, in Unix milliseconds (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectedTimes {
    pub start_ms: i64,
    pub end_ms: i64,
    pub note: TimesNote,
}

/// Longest step between points that is no gap: twice the median step, at least
/// [`MAX_GAP_S`], at most 12 s.
pub fn gap_limit_s(points: &[FlightPoint]) -> f64 {
    let mut steps: Vec<i64> = points
        .windows(2)
        .map(|pair| pair[1].time_ms - pair[0].time_ms)
        .collect();
    if steps.is_empty() {
        return MAX_GAP_S;
    }
    steps.sort_unstable();
    // The two middle steps (the same one for an odd count) add up to twice the median.
    let twice_median = steps[(steps.len() - 1) / 2] + steps[steps.len() / 2];
    (twice_median as f64 / 1000.0).clamp(MAX_GAP_S, MAX_GAP_LIMIT_S)
}

/// Splits the points at every step longer than `limit_s`. No section is empty.
pub(crate) fn sections(
    points: &[FlightPoint],
    limit_s: f64,
) -> impl Iterator<Item = &[FlightPoint]> {
    points.chunk_by(move |a, b| (b.time_ms - a.time_ms) as f64 / 1000.0 <= limit_s)
}

/// A value at any time from the first to the last point of a section, interpolated
/// between the two points around it.
pub(crate) fn value_at(
    section: &[FlightPoint],
    time_ms: i64,
    value: impl Fn(&FlightPoint) -> f64,
) -> f64 {
    let next = section.partition_point(|point| point.time_ms < time_ms);
    let after = &section[next];
    if next == 0 || after.time_ms == time_ms {
        return value(after);
    }
    let before = &section[next - 1];
    let share = (time_ms - before.time_ms) as f64 / (after.time_ms - before.time_ms) as f64;
    value(before) + (value(after) - value(before)) * share
}

/// Finds takeoff and landing. Both are times of real points, and the landing is always
/// after the takeoff.
pub fn detect(recording: &FlightRecording, terrain: &dyn Terrain) -> DetectedTimes {
    let points = &recording.points;
    let first_ms = points[0].time_ms;
    let last_ms = points[points.len() - 1].time_ms;
    let everything = |note| DetectedTimes {
        start_ms: first_ms,
        end_ms: last_ms,
        note,
    };
    let sampler = Sampler {
        sections: sections(points, gap_limit_s(points)).collect(),
        first_ms,
        climb_source: climb_source(recording),
        terrain: (recording.has_gps_altitude() && !recording.gps_is_ellipsoid).then_some(terrain),
    };

    let (start_ms, landing_ms, note) = if recording.from_sky {
        if recording.no_takeoff_mark {
            return everything(TimesNote::MarkedNoTakeoff);
        }
        let landing_ms = sampler.rest_at_end(first_ms);
        (first_ms, landing_ms, TimesNote::Detected)
    } else {
        let Some(found) = sampler.run_detector() else {
            return everything(TimesNote::NoTakeoff);
        };
        found
    };
    let start_ms = nearest_point_ms(points, start_ms);
    let end_ms = nearest_point_ms(points, landing_ms.unwrap_or(last_ms));
    if end_ms <= start_ms {
        return everything(TimesNote::NoTakeoff);
    }
    DetectedTimes {
        start_ms,
        end_ms,
        note,
    }
}

/// Time of the point closest to `time_ms`, the earlier one if two are equally close.
fn nearest_point_ms(points: &[FlightPoint], time_ms: i64) -> i64 {
    let next = points.partition_point(|point| point.time_ms < time_ms);
    // The point before `time_ms` and the first one that is not.
    points[next.saturating_sub(1)..]
        .iter()
        .take(2)
        .map(|point| point.time_ms)
        .min_by_key(|point_ms| (point_ms - time_ms).abs())
        .unwrap_or(time_ms)
}

/// Every second of a section, starting with its first point.
fn seconds(section: &[FlightPoint]) -> impl DoubleEndedIterator<Item = i64> + use<> {
    let first_ms = section[0].time_ms;
    let count = (section[section.len() - 1].time_ms - first_ms) / 1000;
    (0..=count).map(move |second| first_ms + second * 1000)
}

/// Computes what [`FlightPhaseDetector`] needs from the points of a recording.
struct Sampler<'a> {
    /// The points between the gaps.
    sections: Vec<&'a [FlightPoint]>,
    /// The times of the samples count from here.
    first_ms: i64,
    climb_source: Option<AltitudeSource>,
    /// `None` if the GPS altitude cannot be compared with the terrain.
    terrain: Option<&'a dyn Terrain>,
}

impl Sampler<'_> {
    /// The first takeoff, the last landing (`None` without one after the last takeoff)
    /// and whether there were several takeoffs. `None` without a takeoff.
    fn run_detector(&self) -> Option<(i64, Option<i64>, TimesNote)> {
        let mut detector = FlightPhaseDetector::new(DEFAULT_TAKEOFF_SPEED_MPS);
        let mut first_takeoff_s = None;
        let mut note = TimesNote::Detected;
        for section in &self.sections {
            for time_ms in seconds(section) {
                let event = detector.push(self.sample(section, time_ms));
                if let Some(PhaseEvent::Takeoff { time_s, .. }) = event {
                    if first_takeoff_s.is_some() {
                        note = TimesNote::SeveralTakeoffs;
                    }
                    first_takeoff_s.get_or_insert(time_s);
                }
            }
        }
        let to_ms = |time_s: f64| self.first_ms + (time_s * 1000.0).round() as i64;
        let last_takeoff_ms = to_ms(detector.takeoff_time_s()?);
        let landing_ms = detector
            .landing_time_s()
            .map(to_ms)
            .or_else(|| self.rest_at_end(last_takeoff_ms));
        Some((to_ms(first_takeoff_s?), landing_ms, note))
    }

    /// Start of the calm samples that last until the end of the recording, if there are
    /// [`END_REST_S`] of them and they begin after `takeoff_ms`.
    fn rest_at_end(&self, takeoff_ms: i64) -> Option<i64> {
        let section = self.sections.last()?;
        let rest_ms = seconds(section)
            .rev()
            .take_while(|&time_ms| self.sample(section, time_ms).is_calm())
            .last()?;
        let end_ms = seconds(section).next_back()?;
        let long_enough = (end_ms - rest_ms) as f64 / 1000.0 >= END_REST_S;
        (long_enough && rest_ms > takeoff_ms).then_some(rest_ms)
    }

    fn sample(&self, section: &[FlightPoint], time_ms: i64) -> PhaseSample {
        let position = |time_ms| {
            (
                value_at(section, time_ms, |point| point.latitude_deg),
                value_at(section, time_ms, |point| point.longitude_deg),
            )
        };
        let (latitude_deg, longitude_deg) = position(time_ms);
        let ground_speed_mps =
            window(section, time_ms, SPEED_WINDOW_S).map(|(from_ms, to_ms, length_s)| {
                let (from_lat, from_lon) = position(from_ms);
                let (to_lat, to_lon) = position(to_ms);
                distance_m(from_lat, from_lon, to_lat, to_lon) / length_s
            });
        let climb_rate_mps = self.climb_source.and_then(|source| {
            let (from_ms, to_ms, length_s) = window(section, time_ms, CLIMB_WINDOW_S)?;
            let altitude = |time_ms| value_at(section, time_ms, |p| source.altitude_m(p).into());
            Some((altitude(to_ms) - altitude(from_ms)) / length_s)
        });
        let height_above_terrain_m = self
            .terrain
            .and_then(|terrain| terrain.elevation_m(latitude_deg, longitude_deg))
            .map(|ground_m| {
                value_at(section, time_ms, |point| point.gps_altitude_m.into()) - ground_m
            });
        PhaseSample {
            time_s: (time_ms - self.first_ms) as f64 / 1000.0,
            latitude_deg,
            longitude_deg,
            ground_speed_mps,
            climb_rate_mps,
            height_above_terrain_m,
        }
    }
}

/// Start, end and length in seconds of the window around `time_ms`, cut off at the ends
/// of the section. `None` if less than [`MIN_WINDOW_S`] is left.
fn window(section: &[FlightPoint], time_ms: i64, length_s: f64) -> Option<(i64, i64, f64)> {
    let half_ms = (length_s * 500.0) as i64;
    let from_ms = (time_ms - half_ms).max(section[0].time_ms);
    let to_ms = (time_ms + half_ms).min(section[section.len() - 1].time_ms);
    let length_s = (to_ms - from_ms) as f64 / 1000.0;
    (length_s >= MIN_WINDOW_S).then_some((from_ms, to_ms, length_s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::offset_position;
    use crate::igc::{IgcFile, IgcFix, Record};
    use crate::terrain::{FlatTerrain, NoTerrain};
    use crate::time::TimeOfDay;

    const GAGGLE: &[u8] = include_bytes!("../../../fixtures/flights/gaggle.igc");
    const SKY: &[u8] = include_bytes!("../../../fixtures/flights/sky.igc");
    const SKY_NO_TAKEOFF: &[u8] = include_bytes!("../../../fixtures/flights/sky-no-takeoff.igc");

    fn read(bytes: &[u8]) -> FlightRecording {
        FlightRecording::read(bytes).unwrap()
    }

    /// One point per second on 500 m, through the text of an IGC file. The legs are
    /// `(seconds, speed to the north)`.
    fn flight(altitude_line: &str, legs: &[(u32, f64)]) -> FlightRecording {
        let mut speeds = vec![0.0];
        for &(seconds, speed) in legs {
            speeds.extend((0..seconds).map(|_| speed));
        }
        let mut records = vec![
            Record::Other("HFDTEDATE:141126,01".to_owned()),
            Record::Other(altitude_line.to_owned()),
        ];
        let mut north_m = 0.0;
        for (t, speed) in speeds.into_iter().enumerate() {
            north_m += speed;
            let (latitude_deg, longitude_deg) = offset_position(45.5, -20.0, north_m, 0.0);
            records.push(Record::Fix(IgcFix {
                time: TimeOfDay::from_seconds_since_midnight(13 * 3600 + t as u32).unwrap(),
                latitude_deg,
                longitude_deg,
                fix_3d: true,
                pressure_altitude_m: 0,
                gps_altitude_m: 500,
                extension: String::new(),
            }));
        }
        read(IgcFile { records }.to_string().as_bytes())
    }

    /// Start and end in seconds after the first point, and the note.
    fn detect_s(recording: &FlightRecording, terrain: &dyn Terrain) -> (f64, f64, TimesNote) {
        let times = detect(recording, terrain);
        for time_ms in [times.start_ms, times.end_ms] {
            assert!(recording.points.iter().any(|p| p.time_ms == time_ms));
        }
        (
            since_start_s(recording, times.start_ms),
            since_start_s(recording, times.end_ms),
            times.note,
        )
    }

    fn since_start_s(recording: &FlightRecording, time_ms: i64) -> f64 {
        (time_ms - recording.points[0].time_ms) as f64 / 1000.0
    }

    fn last_s(recording: &FlightRecording) -> f64 {
        since_start_s(recording, recording.points.last().unwrap().time_ms)
    }

    #[track_caller]
    fn assert_near(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} instead of {expected}"
        );
    }

    #[test]
    fn gaggle_file() {
        let recording = read(GAGGLE);
        let (start, end, note) = detect_s(&recording, &NoTerrain);
        assert_near(start, 107.0, 5.0);
        assert_near(end, 742.0, 5.0);
        assert_eq!(note, TimesNote::Detected);

        // The launch site is more than 20 m above this terrain.
        let (start, end, note) = detect_s(&recording, &FlatTerrain(720.0));
        assert_eq!(start, 0.0);
        assert_near(end, 742.0, 5.0);
        assert_eq!(note, TimesNote::Detected);
    }

    #[test]
    fn rest_of_nine_seconds_is_no_landing() {
        let short = flight("", &[(30, 0.0), (200, 9.0), (9, 0.0)]);
        let (_, end, note) = detect_s(&short, &NoTerrain);
        assert_eq!(end, last_s(&short));
        assert_eq!(note, TimesNote::Detected);

        let mut gap = flight("", &[(30, 0.0), (200, 9.0), (29, 0.0)]);
        let (_, end, _) = detect_s(&gap, &NoTerrain);
        assert_near(end, 230.0, 5.0);

        // 7 s rest, 15 s without points, 7 s rest.
        let first_ms = gap.points[0].time_ms;
        gap.points.retain(|point| {
            let t = (point.time_ms - first_ms) / 1000;
            t <= 237 || t >= 252
        });
        let (_, end, _) = detect_s(&gap, &NoTerrain);
        assert_eq!(end, last_s(&gap));
    }

    #[test]
    fn sky_file_ends_at_rest() {
        let mut sky = read(SKY);
        let (start, end, note) = detect_s(&sky, &NoTerrain);
        assert_eq!(start, 0.0);
        assert_near(end, last_s(&sky) - 12.0, 5.0);
        assert_eq!(note, TimesNote::Detected);

        sky.points.truncate(589);
        assert_eq!(
            detect_s(&sky, &NoTerrain),
            (0.0, 588.0, TimesNote::Detected)
        );

        let marked = read(SKY_NO_TAKEOFF);
        assert_eq!(
            detect_s(&marked, &NoTerrain),
            (0.0, 300.0, TimesNote::MarkedNoTakeoff)
        );
    }

    #[test]
    fn points_every_five_seconds() {
        let mut recording = read(GAGGLE);
        let last = *recording.points.last().unwrap();
        // 767 s are there, 742 s + 90 s are needed.
        recording.points.extend((1..=68).map(|s| FlightPoint {
            time_ms: last.time_ms + s * 1000,
            ..last
        }));
        recording.points = recording.points.into_iter().step_by(5).collect();
        let (start, end, note) = detect_s(&recording, &NoTerrain);
        assert_near(start, 107.0, 10.0);
        assert_near(end, 742.0, 10.0);
        assert_eq!(note, TimesNote::Detected);
    }

    #[test]
    fn ellipsoid_altitude_still_lands() {
        let legs = [(30, 0.0), (200, 9.0), (60, 0.0)];
        let terrain = FlatTerrain(450.0);
        let ellipsoid = flight("HFALGALTGPS:ELL", &legs);
        let (start, end, _) = detect_s(&ellipsoid, &terrain);
        assert_near(start, 30.0, 5.0);
        assert_near(end, 230.0, 5.0);

        let geoid = flight("HFALGALTGPS:GEO", &legs);
        let (_, end, _) = detect_s(&geoid, &terrain);
        assert_eq!(end, last_s(&geoid));
    }

    #[test]
    fn soaring_is_no_rest() {
        let recording = flight("", &[(30, 0.0), (200, 9.0), (40, 0.5)]);
        let (_, end, _) = detect_s(&recording, &FlatTerrain(420.0));
        assert_eq!(end, last_s(&recording));

        // Only the height above the terrain tells it from standing on the ground.
        let (_, end, _) = detect_s(&recording, &NoTerrain);
        assert_near(end, 230.0, 5.0);
    }

    #[test]
    fn several_takeoffs() {
        let legs = [(30, 0.0), (200, 9.0), (120, 0.0), (200, 9.0), (90, 0.0)];
        let (start, end, note) = detect_s(&flight("", &legs), &NoTerrain);
        assert_near(start, 30.0, 5.0);
        assert_near(end, 550.0, 5.0);
        assert_eq!(note, TimesNote::SeveralTakeoffs);

        // The second flight has not landed for the detector, only rests at the end.
        let legs = [&legs[..4], &[(20, 0.0)]].concat();
        let (start, end, note) = detect_s(&flight("", &legs), &NoTerrain);
        assert_near(start, 30.0, 5.0);
        assert_near(end, 550.0, 5.0);
        assert_eq!(note, TimesNote::SeveralTakeoffs);
    }

    #[test]
    fn no_takeoff_uses_everything() {
        let recording = flight("", &[(300, 1.5)]);
        assert_eq!(
            detect_s(&recording, &NoTerrain),
            (0.0, 300.0, TimesNote::NoTakeoff)
        );
    }

    #[test]
    fn landing_is_always_after_the_start() {
        // Points every 2 s. The rest begins after 1 s, so its closest point is the first.
        let mut recording = flight("", &[(2, 1.75), (30, 0.0)]);
        recording.points = recording.points.into_iter().step_by(2).collect();
        recording.from_sky = true;
        assert_eq!(
            detect_s(&recording, &NoTerrain),
            (0.0, 32.0, TimesNote::NoTakeoff)
        );
    }

    #[test]
    fn gap_limit_follows_the_usual_step() {
        let every = |step_s: usize| {
            let recording = flight("", &[(200, 0.0)]);
            let points: Vec<_> = recording.points.into_iter().step_by(step_s).collect();
            gap_limit_s(&points)
        };
        assert_eq!(every(1), 3.0);
        assert_eq!(every(5), 10.0);
        assert_eq!(every(20), 12.0);
    }
}
