//! The values a logbook shows for a flight, computed from its original points.

use serde::{Deserialize, Serialize};

use crate::flight_recording::{FlightPoint, FlightRecording};
use crate::flight_times::{gap_limit_s, sections, value_at};
use crate::geo::distance_m;

/// Time over which climb and sink are averaged, in milliseconds. The GPS altitude is
/// noisier and needs longer.
const PRESSURE_CLIMB_MS: i64 = 10_000;
const GPS_CLIMB_MS: i64 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AltitudeSource {
    Gps,
    Pressure,
}

impl AltitudeSource {
    pub(crate) fn altitude_m(self, point: &FlightPoint) -> i32 {
        match self {
            AltitudeSource::Gps => point.gps_altitude_m,
            AltitudeSource::Pressure => point.pressure_altitude_m,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlightData {
    pub start_ms: i64,
    pub end_ms: i64,
    pub duration_s: f64,
    pub altitude_source: Option<AltitudeSource>,
    pub start_altitude_m: Option<i32>,
    pub end_altitude_m: Option<i32>,
    pub max_altitude_m: Option<i32>,
    /// Sum of the distances between the points.
    pub distance_m: f64,
    /// Straight line from the first to the last point.
    pub straight_distance_m: f64,
    pub avg_speed_mps: f64,
    pub climb_source: Option<AltitudeSource>,
    /// Largest mean climb rate; negative if the flight only sinks.
    pub max_climb_mps: Option<f64>,
    /// Smallest mean climb rate, the strongest sink.
    pub min_climb_mps: Option<f64>,
}

/// The altitude used for the whole recording; never mixed.
pub fn altitude_source(recording: &FlightRecording) -> Option<AltitudeSource> {
    if recording.has_gps_altitude() {
        Some(AltitudeSource::Gps)
    } else if recording.has_pressure_altitude() {
        Some(AltitudeSource::Pressure)
    } else {
        None
    }
}

/// The altitude used for climb and sink: pressure is smoother, so it comes first here.
pub(crate) fn climb_source(recording: &FlightRecording) -> Option<AltitudeSource> {
    if recording.has_pressure_altitude() {
        Some(AltitudeSource::Pressure)
    } else {
        altitude_source(recording)
    }
}

/// `None` with fewer than two points from `start_ms` to `end_ms` (both included).
pub fn flight_data(recording: &FlightRecording, start_ms: i64, end_ms: i64) -> Option<FlightData> {
    let all = &recording.points;
    let from = all.partition_point(|point| point.time_ms < start_ms);
    let to = all.partition_point(|point| point.time_ms <= end_ms);
    // `get` gives `None` if the end lies before the start.
    let points = all.get(from..to)?;
    let [first, _, ..] = points else {
        return None;
    };
    let last = &points[points.len() - 1];

    let duration_s = (end_ms - start_ms) as f64 / 1000.0;
    let distance_m = points
        .windows(2)
        .map(|pair| between_m(&pair[0], &pair[1]))
        .sum::<f64>();
    let altitude_source = altitude_source(recording);
    let altitude = |point| altitude_source.map(|source| source.altitude_m(point));
    let climb_source = climb_source(recording);
    let climb_range = climb_source.and_then(|source| climb_range(points, source, gap_limit_s(all)));
    Some(FlightData {
        start_ms,
        end_ms,
        duration_s,
        altitude_source,
        start_altitude_m: altitude(first),
        end_altitude_m: altitude(last),
        max_altitude_m: points.iter().filter_map(altitude).max(),
        distance_m,
        straight_distance_m: between_m(first, last),
        avg_speed_mps: distance_m / duration_s,
        climb_source,
        max_climb_mps: climb_range.map(|(_, max)| max),
        min_climb_mps: climb_range.map(|(min, _)| min),
    })
}

fn between_m(a: &FlightPoint, b: &FlightPoint) -> f64 {
    distance_m(
        a.latitude_deg,
        a.longitude_deg,
        b.latitude_deg,
        b.longitude_deg,
    )
}

/// Smallest and largest mean climb rate over windows that start at each point and
/// contain no gap. `None` if no window fits.
fn climb_range(
    points: &[FlightPoint],
    source: AltitudeSource,
    gap_limit_s: f64,
) -> Option<(f64, f64)> {
    let window_ms = match source {
        AltitudeSource::Pressure => PRESSURE_CLIMB_MS,
        AltitudeSource::Gps => GPS_CLIMB_MS,
    };
    let altitude = |point: &FlightPoint| f64::from(source.altitude_m(point));
    sections(points, gap_limit_s)
        .flat_map(|section| {
            let last_ms = section[section.len() - 1].time_ms;
            section
                .iter()
                .map(move |start| (section, start, start.time_ms + window_ms))
                .take_while(move |&(_, _, end_ms)| end_ms <= last_ms)
        })
        .map(|(section, start, end_ms)| {
            let change_m = value_at(section, end_ms, altitude) - altitude(start);
            change_m / (window_ms as f64 / 1000.0)
        })
        .fold(None, |range, climb| {
            let (min, max) = range.unwrap_or((climb, climb));
            Some((climb.min(min), climb.max(max)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight_recording::FlightPoint;
    use crate::geo::offset_position;

    /// One point per second: `(metres to the north, pressure altitude, GPS altitude)`.
    fn recording(points: impl IntoIterator<Item = (f64, i32, i32)>) -> FlightRecording {
        let points = points
            .into_iter()
            .enumerate()
            .map(|(t, (north_m, pressure, gps))| {
                let (latitude_deg, longitude_deg) = offset_position(45.5, -20.0, north_m, 0.0);
                FlightPoint {
                    // 2026-11-14 13:00:00 UTC
                    time_ms: 1_794_661_200_000 + t as i64 * 1000,
                    latitude_deg,
                    longitude_deg,
                    pressure_altitude_m: pressure,
                    gps_altitude_m: gps,
                }
            })
            .collect();
        FlightRecording {
            points,
            pilot: None,
            glider: None,
            device: None,
            from_sky: false,
            no_takeoff_mark: false,
            gps_is_ellipsoid: false,
            damaged: 0,
        }
    }

    fn all(recording: &FlightRecording) -> FlightData {
        let points = &recording.points;
        flight_data(recording, points[0].time_ms, points.last().unwrap().time_ms).unwrap()
    }

    #[track_caller]
    fn assert_climb(data: &FlightData, max: f64, min: f64) {
        assert!(
            (data.max_climb_mps.unwrap() - max).abs() <= 0.05,
            "{data:?}"
        );
        assert!(
            (data.min_climb_mps.unwrap() - min).abs() <= 0.05,
            "{data:?}"
        );
    }

    #[test]
    fn never_mixes_altitudes() {
        let pressure = recording((0..30).map(|t| (0.0, 500 - t, 0)));
        assert_eq!(altitude_source(&pressure), Some(AltitudeSource::Pressure));
        let data = all(&pressure);
        assert_eq!(data.altitude_source, Some(AltitudeSource::Pressure));
        assert_eq!(data.start_altitude_m, Some(500));
        assert_eq!(data.end_altitude_m, Some(471));
        assert_eq!(data.max_altitude_m, Some(500));

        // One GPS altitude, outside of the flight.
        let mut gps = pressure.clone();
        gps.points[29].gps_altitude_m = 7;
        let data = flight_data(&gps, gps.points[0].time_ms, gps.points[20].time_ms).unwrap();
        assert_eq!(data.altitude_source, Some(AltitudeSource::Gps));
        assert_eq!(data.start_altitude_m, Some(0));
        assert_eq!(data.end_altitude_m, Some(0));
        assert_eq!(data.max_altitude_m, Some(0));

        let data = all(&recording((0..30).map(|_| (0.0, 0, 0))));
        assert_eq!(data.altitude_source, None);
        assert_eq!(data.start_altitude_m, None);
        assert_eq!(data.end_altitude_m, None);
        assert_eq!(data.max_altitude_m, None);
        assert_eq!(data.climb_source, None);
        assert_eq!(data.max_climb_mps, None);
        assert_eq!(data.min_climb_mps, None);
    }

    #[test]
    fn climb_over_ten_seconds_from_pressure() {
        // 20 s up with 2 m/s, then 20 s down with 3 m/s.
        let altitude = |t: i32| 500 + 2 * t.min(20) - 3 * (t - 20).max(0);
        let data = all(&recording((0..=40).map(|t| (0.0, altitude(t), 600))));
        assert_eq!(data.climb_source, Some(AltitudeSource::Pressure));
        assert_climb(&data, 2.0, -3.0);

        let data = all(&recording((0..=40).map(|t| (0.0, 0, altitude(t)))));
        assert_eq!(data.climb_source, Some(AltitudeSource::Gps));
        assert_climb(&data, 2.0, -3.0);

        let data = all(&recording((0..=15).map(|t| (0.0, 0, altitude(t)))));
        assert_eq!(data.climb_source, Some(AltitudeSource::Gps));
        assert_eq!(data.max_climb_mps, None);
        assert_eq!(data.min_climb_mps, None);

        let data = all(&recording((0..=15).map(|t| (0.0, altitude(t), 0))));
        assert_climb(&data, 2.0, 2.0);
    }

    #[test]
    fn climb_between_points() {
        // A point every 4 s: the windows end between two points.
        let mut recording = recording((0..=40).map(|t| (0.0, 500 - 2 * t, 0)));
        recording.points = recording.points.into_iter().step_by(4).collect();
        assert_climb(&all(&recording), -2.0, -2.0);
    }

    #[test]
    fn no_mean_across_a_gap() {
        let mut recording = recording((0..=90).map(|t| (0.0, if t < 45 { 500 } else { 800 }, 0)));
        let first_ms = recording.points[0].time_ms;
        recording.points.retain(|point| {
            let t = (point.time_ms - first_ms) / 1000;
            t <= 30 || t >= 60
        });
        let data = all(&recording);
        assert_eq!(data.max_climb_mps, Some(0.0));
        assert_eq!(data.min_climb_mps, Some(0.0));
    }

    #[test]
    fn only_sink() {
        let data = all(&recording((0..=60).map(|t| (0.0, 500 - t, 0))));
        assert_climb(&data, -1.0, -1.0);
    }

    #[test]
    fn distances_and_speed() {
        let north = |t: i32| 10.0 * f64::from(t.min(200 - t));
        let data = all(&recording((0..=200).map(|t| (north(t), 0, 500))));
        assert_eq!(data.duration_s, 200.0);
        assert!((data.distance_m - 2000.0).abs() <= 20.0, "{data:?}");
        assert!(data.straight_distance_m < 1.0, "{data:?}");
        assert!((data.avg_speed_mps - 10.0).abs() <= 0.1, "{data:?}");
    }

    #[test]
    fn needs_two_points() {
        let recording = recording((0..10).map(|_| (0.0, 0, 500)));
        let at = |index: usize| recording.points[index].time_ms;
        assert_eq!(flight_data(&recording, at(3), at(3)), None);
        assert_eq!(flight_data(&recording, at(3) + 1, at(5) - 1), None);
        assert_eq!(flight_data(&recording, at(5), at(3)), None);
        assert!(flight_data(&recording, at(3), at(4)).is_some());
    }
}
