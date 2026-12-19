//! Memory of the thermals of the current flight: every full circle that climbed well is
//! filed under a thermal; circles close in time belong to the same one. The remembered
//! positions drift with the wind, because a thermal moves with the air.
//!
//! Time only comes from the arguments (seconds, any common zero), never from the clock.

use std::collections::VecDeque;

use crate::geo;
use crate::thermal::{CircleSummary, Drift};

/// Smallest mean climb (m/s) of a full circle for it to count as a thermal. Weaker circles
/// are just zero air, not worth coming back to.
const MIN_MEAN_CLIMB_MPS: f64 = 0.5;
/// Pause (seconds) after the last counted circle from which a new circle opens a new
/// thermal: the pilot left the lift and found another (or the same one) later.
const NEW_THERMAL_S: f64 = 120.0;
/// Age (seconds) after which a thermal is forgotten: after 30 minutes the air has changed.
const MAX_AGE_S: f64 = 1800.0;
/// Most thermals kept; the oldest falls out first. Bounds the memory of a long flight.
const MAX_THERMALS: usize = 20;

/// A thermal of this flight, at its position drifted to the time asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RememberedThermal {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
    /// Height gained divided by the time from its first to its last counted circle;
    /// the mean climb of the circle if there is only one.
    pub mean_climb_mps: f64,
    /// Seconds since its last counted circle.
    pub age_s: f64,
}

/// What is kept of one thermal.
#[derive(Debug, Clone, Copy)]
struct Entry {
    first_time_s: f64,
    first_altitude_m: f64,
    last_time_s: f64,
    /// Time up to which the position has been moved with the wind.
    moved_to_s: f64,
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_m: f64,
    /// Mean climb of the last circle, used while the thermal has only one circle.
    last_circle_climb_mps: f64,
}

/// The thermals of the current flight.
///
/// `Default` is the empty memory (Rust fills every field with its default value).
#[derive(Debug, Clone, Default)]
pub struct ThermalMemory {
    /// Oldest first. `VecDeque` is a queue that can drop at the front cheaply.
    entries: VecDeque<Entry>,
    /// Newest time seen so far (from circles and `advance`); the "now" for the ages.
    now_s: f64,
}

impl ThermalMemory {
    pub fn new() -> Self {
        Self::default()
    }

    /// A completed circle; counted if its mean climb is at least 0.5 m/s. Returns whether
    /// it was counted (filed under a thermal).
    pub fn note_circle(&mut self, circle: CircleSummary) -> bool {
        if circle.mean_climb_mps < MIN_MEAN_CLIMB_MPS {
            return false;
        }
        self.now_s = self.now_s.max(circle.time_s);
        // `back_mut` gives the newest entry, if there is one, as a mutable reference.
        match self.entries.back_mut() {
            Some(entry) if circle.time_s - entry.last_time_s <= NEW_THERMAL_S => {
                entry.last_time_s = circle.time_s;
                entry.moved_to_s = circle.time_s;
                entry.latitude_deg = circle.latitude_deg;
                entry.longitude_deg = circle.longitude_deg;
                entry.altitude_m = circle.altitude_m;
                entry.last_circle_climb_mps = circle.mean_climb_mps;
            }
            _ => {
                self.entries.push_back(Entry {
                    first_time_s: circle.time_s,
                    first_altitude_m: circle.altitude_m,
                    last_time_s: circle.time_s,
                    moved_to_s: circle.time_s,
                    latitude_deg: circle.latitude_deg,
                    longitude_deg: circle.longitude_deg,
                    altitude_m: circle.altitude_m,
                    last_circle_climb_mps: circle.mean_climb_mps,
                });
                if self.entries.len() > MAX_THERMALS {
                    self.entries.pop_front();
                }
            }
        }
        true
    }

    /// Moves the remembered positions with the wind up to `now_s` and drops thermals
    /// older than 30 minutes. Call once per fix.
    ///
    /// A time that is not later than the newest one seen changes nothing (repeated GPS
    /// timestamps).
    pub fn advance(&mut self, now_s: f64, drift: Option<Drift>) {
        if now_s <= self.now_s {
            return;
        }
        self.now_s = now_s;
        if let Some(drift) = drift {
            for entry in self.entries.iter_mut() {
                let dt = now_s - entry.moved_to_s;
                if dt > 0.0 {
                    let (lat, lon) = geo::offset_position(
                        entry.latitude_deg,
                        entry.longitude_deg,
                        drift.north_mps * dt,
                        drift.east_mps * dt,
                    );
                    entry.latitude_deg = lat;
                    entry.longitude_deg = lon;
                }
            }
        }
        for entry in self.entries.iter_mut() {
            entry.moved_to_s = entry.moved_to_s.max(now_s);
        }
        // `retain` keeps only the entries for which the closure says true.
        self.entries
            .retain(|entry| now_s - entry.last_time_s <= MAX_AGE_S);
    }

    /// All thermals, newest first.
    pub fn thermals(&self) -> Vec<RememberedThermal> {
        self.entries
            .iter()
            .rev()
            .map(|e| self.remembered(e))
            .collect()
    }

    /// The thermal circled last, if any.
    pub fn latest(&self) -> Option<RememberedThermal> {
        self.entries.back().map(|e| self.remembered(e))
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn remembered(&self, entry: &Entry) -> RememberedThermal {
        let span_s = entry.last_time_s - entry.first_time_s;
        let mean_climb_mps = if span_s > 0.0 {
            (entry.altitude_m - entry.first_altitude_m) / span_s
        } else {
            entry.last_circle_climb_mps
        };
        RememberedThermal {
            latitude_deg: entry.latitude_deg,
            longitude_deg: entry.longitude_deg,
            altitude_m: entry.altitude_m,
            mean_climb_mps,
            age_s: self.now_s - entry.last_time_s,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAT: f64 = 47.0;
    const LON: f64 = 11.0;

    fn circle(time_s: f64, altitude_m: f64, mean_climb_mps: f64) -> CircleSummary {
        CircleSummary {
            time_s,
            latitude_deg: LAT,
            longitude_deg: LON,
            altitude_m,
            mean_climb_mps,
        }
    }

    #[test]
    fn a_sinking_circle_is_not_a_thermal() {
        let mut memory = ThermalMemory::new();
        assert!(!memory.note_circle(circle(20.0, 1000.0, 0.4)));
        assert!(memory.thermals().is_empty());
        assert_eq!(memory.latest(), None);
    }

    #[test]
    fn circles_within_120_s_are_one_thermal() {
        let mut memory = ThermalMemory::new();
        assert!(memory.note_circle(circle(20.0, 1000.0, 1.5)));
        assert!(memory.note_circle(circle(40.0, 1030.0, 1.5)));
        let mut last = circle(60.0, 1060.0, 1.5);
        last.latitude_deg = LAT + 0.001;
        memory.note_circle(last);
        let thermals = memory.thermals();
        assert_eq!(thermals.len(), 1);
        let t = thermals[0];
        assert_eq!(t.latitude_deg, LAT + 0.001);
        assert_eq!(t.longitude_deg, LON);
        assert_eq!(t.altitude_m, 1060.0);
        assert!((t.mean_climb_mps - 1.5).abs() < 1e-9);
        assert_eq!(t.age_s, 0.0);
    }

    #[test]
    fn a_circle_after_more_than_120_s_opens_a_new_thermal() {
        let mut memory = ThermalMemory::new();
        memory.note_circle(circle(60.0, 1000.0, 1.0));
        memory.note_circle(circle(181.0, 1100.0, 2.0));
        let thermals = memory.thermals();
        assert_eq!(thermals.len(), 2);
        assert_eq!(thermals[0].altitude_m, 1100.0);
        assert_eq!(thermals[1].altitude_m, 1000.0);
        assert_eq!(memory.latest(), Some(thermals[0]));
    }

    #[test]
    fn a_single_circle_keeps_its_own_mean_climb() {
        let mut memory = ThermalMemory::new();
        memory.note_circle(circle(20.0, 1000.0, 2.3));
        assert_eq!(memory.thermals()[0].mean_climb_mps, 2.3);
    }

    #[test]
    fn remembered_thermals_drift_with_the_wind() {
        let mut memory = ThermalMemory::new();
        memory.note_circle(circle(0.0, 1000.0, 1.0));
        memory.advance(
            100.0,
            Some(Drift {
                east_mps: 4.0,
                north_mps: 0.0,
            }),
        );
        let t = memory.thermals()[0];
        let moved = geo::distance_m(LAT, LON, t.latitude_deg, t.longitude_deg);
        assert!((moved - 400.0).abs() < 1.0, "moved {moved} m");
        assert!(t.longitude_deg > LON);
        assert!((t.latitude_deg - LAT).abs() < 1e-9);
        assert_eq!(t.age_s, 100.0);
    }

    #[test]
    fn without_a_drift_they_stay() {
        let mut memory = ThermalMemory::new();
        memory.note_circle(circle(0.0, 1000.0, 1.0));
        memory.advance(100.0, None);
        let t = memory.thermals()[0];
        assert_eq!((t.latitude_deg, t.longitude_deg), (LAT, LON));
        assert_eq!(t.age_s, 100.0);
    }

    #[test]
    fn thermals_older_than_30_minutes_are_dropped() {
        let mut memory = ThermalMemory::new();
        memory.note_circle(circle(0.0, 1000.0, 1.0));
        memory.advance(1800.0, None);
        assert_eq!(memory.thermals().len(), 1);
        memory.advance(1801.0, None);
        assert!(memory.thermals().is_empty());
    }

    #[test]
    fn only_the_newest_20_are_kept() {
        let mut memory = ThermalMemory::new();
        for i in 0..25 {
            memory.note_circle(circle(f64::from(i) * 200.0, 1000.0 + f64::from(i), 1.0));
        }
        let thermals = memory.thermals();
        assert_eq!(thermals.len(), 20);
        assert_eq!(thermals[0].altitude_m, 1024.0);
        assert_eq!(thermals[19].altitude_m, 1005.0);
    }

    #[test]
    fn reset_forgets_all() {
        let mut memory = ThermalMemory::new();
        memory.note_circle(circle(20.0, 1000.0, 1.0));
        memory.reset();
        assert!(memory.thermals().is_empty());
        assert_eq!(memory.latest(), None);
    }

    #[test]
    fn an_earlier_or_equal_time_changes_nothing() {
        let mut memory = ThermalMemory::new();
        memory.note_circle(circle(0.0, 1000.0, 1.0));
        let drift = Some(Drift {
            east_mps: 4.0,
            north_mps: 1.0,
        });
        memory.advance(100.0, drift);
        let before = memory.thermals();
        memory.advance(100.0, drift);
        memory.advance(50.0, drift);
        assert_eq!(memory.thermals(), before);
    }
}
