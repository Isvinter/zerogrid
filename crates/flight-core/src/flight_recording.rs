//! A flight read from an IGC file written by any app: cleaned-up points and the header
//! values that matter for a logbook.
//!
//! Other apps write files that are not as clean as ours, so damaged lines and times that
//! jump are skipped instead of rejecting the file.

use thiserror::Error;

use crate::igc::{IgcFile, IgcFix, NO_TAKEOFF_MARK, Record};
use crate::time::SECONDS_PER_DAY;

/// A time further back than this means that the clock passed midnight.
const MIDNIGHT_GAP_S: i64 = 12 * 3600;

/// One position of the flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightPoint {
    /// Unix time in milliseconds, UTC.
    pub time_ms: i64,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub pressure_altitude_m: i32,
    pub gps_altitude_m: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlightRecording {
    /// Strictly increasing times, at least 2.
    pub points: Vec<FlightPoint>,
    pub pilot: Option<String>,
    pub glider: Option<String>,
    pub device: Option<String>,
    /// Written by Sky.
    pub from_sky: bool,
    /// Sky saved the session without a detected takeoff.
    pub no_takeoff_mark: bool,
    /// The file says its GPS altitude is above the ellipsoid, not above sea level.
    pub gps_is_ellipsoid: bool,
    /// B records that could not be read.
    pub damaged: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RecordingError {
    #[error("the file has no valid date")]
    NoDate,
    #[error("the file has fewer than two usable points")]
    TooFewPoints,
}

impl FlightRecording {
    pub fn read(bytes: &[u8]) -> Result<Self, RecordingError> {
        let (file, damaged) = IgcFile::parse_lenient(bytes);
        let date = file.date().ok_or(RecordingError::NoDate)?;

        let all: Vec<&IgcFix> = file.fixes().collect();
        let fixes: Vec<&IgcFix> = if all.iter().any(|fix| fix.fix_3d) {
            all.into_iter().filter(|fix| fix.fix_3d).collect()
        } else {
            all
        };
        let seconds: Vec<i64> = fixes
            .iter()
            .map(|fix| i64::from(fix.time.seconds_since_midnight()))
            .collect();

        let base = date.days_since_unix_epoch() * i64::from(SECONDS_PER_DAY);
        let points: Vec<FlightPoint> = increasing_times(&seconds)
            .into_iter()
            .map(|(index, time)| {
                let fix = fixes[index];
                FlightPoint {
                    time_ms: (base + time) * 1000,
                    latitude_deg: fix.latitude_deg,
                    longitude_deg: fix.longitude_deg,
                    pressure_altitude_m: fix.pressure_altitude_m,
                    gps_altitude_m: fix.gps_altitude_m,
                }
            })
            .collect();
        if points.len() < 2 {
            return Err(RecordingError::TooFewPoints);
        }

        let mut recording = FlightRecording {
            points,
            pilot: None,
            glider: None,
            device: None,
            from_sky: false,
            no_takeoff_mark: false,
            gps_is_ellipsoid: false,
            damaged,
        };
        for record in &file.records {
            if let Record::Other(line) = record {
                recording.read_header_line(line);
            }
        }
        Ok(recording)
    }

    pub fn has_gps_altitude(&self) -> bool {
        self.points.iter().any(|p| p.gps_altitude_m != 0)
    }

    pub fn has_pressure_altitude(&self) -> bool {
        self.points.iter().any(|p| p.pressure_altitude_m != 0)
    }

    fn read_header_line(&mut self, line: &str) {
        if line == NO_TAKEOFF_MARK {
            self.no_takeoff_mark = true;
        }
        if line == "HFFTYFRTYPE:ZeroGrid,Sky" {
            self.from_sky = true;
        }
        if !line.starts_with('H') {
            return;
        }
        let Some(code) = line.get(2..5) else { return };
        let value = line
            .split_once(':')
            .map(|(_, value)| value.trim())
            .filter(|value| !value.is_empty());
        let slot = match code {
            "PLT" => &mut self.pilot,
            "GTY" => &mut self.glider,
            "FTY" => &mut self.device,
            "ALG" => {
                if value.is_some_and(|v| v.to_ascii_uppercase().contains("ELL")) {
                    self.gps_is_ellipsoid = true;
                }
                return;
            }
            _ => return,
        };
        if slot.is_none() {
            *slot = value.map(str::to_owned);
        }
    }
}

/// The points to keep as `(index, seconds since the start of the file's date)`, with the
/// days added after midnight. Times that jump are dropped:
///
/// * a time more than 12 h before the last kept one is midnight if the following point
///   confirms it (or none follows), otherwise it is dropped;
/// * a time not after the last kept one is dropped;
/// * a time is dropped if the next one lies before it but after the last kept one;
/// * the first time is dropped if the next two both lie before it (and that is no
///   midnight).
fn increasing_times(seconds: &[i64]) -> Vec<(usize, i64)> {
    let day = i64::from(SECONDS_PER_DAY);
    let mut kept: Vec<(usize, i64)> = Vec::new();
    let mut days = 0;
    for (index, &time) in seconds.iter().enumerate() {
        let next = seconds.get(index + 1).copied();
        let Some(&(_, last)) = kept.last() else {
            let after_next = seconds.get(index + 2).copied();
            let drop = match (next, after_next) {
                (Some(next), Some(after_next)) if next < time && after_next < time => {
                    let midnight =
                        time - next > MIDNIGHT_GAP_S && time - after_next > MIDNIGHT_GAP_S;
                    !midnight
                }
                _ => false,
            };
            if !drop {
                kept.push((index, time));
            }
            continue;
        };
        let mut absolute = days * day + time;
        if last - absolute > MIDNIGHT_GAP_S {
            let confirmed = next.is_none_or(|next| last - (days * day + next) > MIDNIGHT_GAP_S);
            if confirmed {
                days += 1;
                absolute += day;
                kept.push((index, absolute));
            }
            continue;
        }
        if absolute <= last {
            continue;
        }
        if next.is_some_and(|next| {
            let next = days * day + next;
            next < absolute && next > last
        }) {
            continue;
        }
        kept.push((index, absolute));
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::igc::IgcFile;

    /// A file from a header and `(time HHMMSS, 3D fix, pressure altitude, GPS altitude)`.
    fn igc(header: &[&str], fixes: &[(&str, bool, i32, i32)]) -> Vec<u8> {
        let mut text = String::new();
        for line in header {
            text.push_str(line);
            text.push_str("\r\n");
        }
        for (time, fix_3d, pressure, gps) in fixes {
            let validity = if *fix_3d { 'A' } else { 'V' };
            text.push_str(&format!(
                "B{time}4530000N02000000W{validity}{pressure:05}{gps:05}\r\n"
            ));
        }
        text.into_bytes()
    }

    const DATE: &str = "HFDTEDATE:141126,01";

    fn times(times: &[&str]) -> Result<FlightRecording, RecordingError> {
        let fixes: Vec<_> = times.iter().map(|t| (*t, true, 0, 100)).collect();
        FlightRecording::read(&igc(&[DATE], &fixes))
    }

    fn span(recording: &FlightRecording) -> i64 {
        recording.points.last().unwrap().time_ms - recording.points[0].time_ms
    }

    #[test]
    fn lenient_skips_and_counts() {
        let good = "B1400054530000N02000000WA0000000100";
        let bad = "B14000645300";
        let text = format!("{DATE}\r\n{good}\r\n{bad}\r\n{good}\r\n{bad}\r\n{good}\r\n");
        let (file, damaged) = IgcFile::parse_lenient(text.as_bytes());
        assert_eq!(file.fixes().count(), 3);
        assert_eq!(damaged, 2);
        assert!(IgcFile::parse_bytes(text.as_bytes()).is_err());
    }

    #[test]
    fn one_late_time_drops_one_point() {
        let recording = times(&["140005", "200000", "140006", "140007"]).unwrap();
        assert_eq!(recording.points.len(), 3);
        assert_eq!(span(&recording), 2000);
    }

    #[test]
    fn a_late_first_time_is_dropped() {
        let recording = times(&["200000", "140005", "140006"]).unwrap();
        assert_eq!(recording.points.len(), 2);
        // 2026-11-14 14:00:05 UTC
        assert_eq!(recording.points[0].time_ms, 1_794_664_805_000);
    }

    #[test]
    fn a_step_back_is_skipped() {
        let recording = times(&["140005", "135900", "140006"]).unwrap();
        assert_eq!(recording.points.len(), 2);
        assert_eq!(span(&recording), 1000);
    }

    #[test]
    fn midnight_adds_a_day() {
        let recording = times(&["235959", "000000", "000001"]).unwrap();
        assert_eq!(recording.points.len(), 3);
        assert_eq!(span(&recording), 2000);

        let recording = times(&["235959", "000000"]).unwrap();
        assert_eq!(recording.points.len(), 2);

        let recording = times(&["230000", "010000", "230001"]).unwrap();
        assert_eq!(recording.points.len(), 2);
        assert_eq!(span(&recording), 1000);
    }

    #[test]
    fn needs_a_date_and_two_points() {
        let fixes = [("140000", true, 0, 100), ("140001", true, 0, 100)];
        assert_eq!(
            FlightRecording::read(&igc(&[], &fixes)).unwrap_err(),
            RecordingError::NoDate
        );
        assert_eq!(
            FlightRecording::read(&igc(&[DATE], &fixes[..1])).unwrap_err(),
            RecordingError::TooFewPoints
        );
        assert_eq!(
            times(&["140000", "140000"]).unwrap_err(),
            RecordingError::TooFewPoints
        );
    }

    #[test]
    fn only_3d_points_count_if_there_are_any() {
        let fixes = [
            ("140000", true, 0, 100),
            ("140001", false, 0, 100),
            ("140002", true, 0, 100),
        ];
        let recording = FlightRecording::read(&igc(&[DATE], &fixes)).unwrap();
        assert_eq!(recording.points.len(), 2);

        let fixes = [("140000", false, 0, 100), ("140001", false, 0, 100)];
        let recording = FlightRecording::read(&igc(&[DATE], &fixes)).unwrap();
        assert_eq!(recording.points.len(), 2);
    }

    #[test]
    fn header_values() {
        let fixes = [("140000", true, 5, 100), ("140001", true, 6, 100)];
        let header = [
            DATE,
            "HFPLTPILOTINCHARGE: Jörg  ",
            "HFGTYGLIDERTYPE:Muster 2",
            "HFFTYFRTYPE:Flymaster,Test",
        ];
        let mut bytes = igc(&header, &fixes);
        // The "ö" as a single Latin-1 byte.
        let position = bytes.windows(2).position(|w| w == "ö".as_bytes()).unwrap();
        bytes.splice(position..position + 2, [0xF6]);
        let recording = FlightRecording::read(&bytes).unwrap();
        assert_eq!(recording.pilot.as_deref(), Some("Jörg"));
        assert_eq!(recording.glider.as_deref(), Some("Muster 2"));
        assert_eq!(recording.device.as_deref(), Some("Flymaster,Test"));
        assert!(!recording.from_sky);
        assert!(recording.has_pressure_altitude());
        assert!(recording.has_gps_altitude());

        let empty = igc(&[DATE, "HFPLTPILOTINCHARGE:"], &fixes);
        assert_eq!(FlightRecording::read(&empty).unwrap().pilot, None);

        let ellipsoid = igc(&[DATE, "HFALGALTGPS:ELL"], &fixes);
        assert!(FlightRecording::read(&ellipsoid).unwrap().gps_is_ellipsoid);
        let geoid = igc(&[DATE, "HFALGALTGPS:GEO"], &fixes);
        assert!(!FlightRecording::read(&geoid).unwrap().gps_is_ellipsoid);
    }

    #[test]
    fn fixtures_are_read() {
        let damaged = include_bytes!("../../../fixtures/flights/damaged.igc");
        assert_eq!(FlightRecording::read(damaged).unwrap().damaged, 3);

        let gaggle = include_bytes!("../../../fixtures/flights/gaggle.igc");
        let gaggle = FlightRecording::read(gaggle).unwrap();
        assert!(!gaggle.has_pressure_altitude());
        assert!(!gaggle.from_sky);
        assert_eq!(gaggle.points.len(), 768);

        let sky = include_bytes!("../../../fixtures/flights/sky.igc");
        let sky = FlightRecording::read(sky).unwrap();
        assert!(sky.from_sky);
        assert!(!sky.no_takeoff_mark);

        let none = include_bytes!("../../../fixtures/flights/sky-no-takeoff.igc");
        let none = FlightRecording::read(none).unwrap();
        assert!(none.from_sky);
        assert!(none.no_takeoff_mark);
    }
}
