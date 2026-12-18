//! Synthetic flights built from segments with known climb rates.
//!
//! Everything is computed with closed formulas, so the true altitude, climb rate and
//! vertical acceleration are known exactly at every instant. That makes these flights the
//! reference for testing the vario filter. (Closed formulas hold for flights without a
//! [`Thermal`]; a thermal's lift depends on where the glider is, so its altitude gain is
//! summed up in a table when the flight is built.)

use std::f64::consts::TAU;

use flight_core::geo::offset_position;

use crate::trajectory::{Trajectory, TruthState};

/// One leg of a synthetic flight with constant target climb rate, air speed and turn
/// rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub duration_s: f64,
    /// Climb rate in m/s the glider settles on, upwards positive.
    pub climb_rate_mps: f64,
    /// Speed through the air (not over the ground; wind comes on top of it). On the
    /// ground: the speed over ground.
    pub airspeed_mps: f64,
    /// Seconds per full circle; positive turns right, negative left. `None` flies
    /// straight ahead.
    pub turn_period_s: Option<f64>,
    /// Standing, walking or driving on the ground: not carried by the wind.
    pub on_ground: bool,
}

impl Segment {
    /// Straight flight at a typical paraglider trim speed.
    pub fn straight(duration_s: f64, climb_rate_mps: f64) -> Self {
        Segment {
            duration_s,
            climb_rate_mps,
            airspeed_mps: 10.0,
            turn_period_s: None,
            on_ground: false,
        }
    }

    /// Right-hand circles, slightly slower than trim speed as when thermalling.
    pub fn circling(duration_s: f64, climb_rate_mps: f64, turn_period_s: f64) -> Self {
        Segment {
            duration_s,
            climb_rate_mps,
            airspeed_mps: 8.0,
            turn_period_s: Some(turn_period_s),
            on_ground: false,
        }
    }

    /// On the ground, moving straight along the heading at `speed_mps` over ground
    /// (0 = standing) at constant altitude: waiting at launch, walking, driving, or
    /// standing after the landing. The wind does not move it.
    pub fn on_ground(duration_s: f64, speed_mps: f64) -> Self {
        Segment {
            duration_s,
            climb_rate_mps: 0.0,
            airspeed_mps: speed_mps,
            turn_period_s: None,
            on_ground: true,
        }
    }
}

/// A thermal as a field of lift in the air mass (it drifts with the wind).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thermal {
    /// Core position relative to the start of the flight, in the air-mass frame, metres.
    pub north_m: f64,
    pub east_m: f64,
    /// Lift in the core in m/s, added to the segment's climb rate.
    pub peak_mps: f64,
    /// Distance from the core at which the lift has dropped to exp(-1/2) of the peak.
    pub radius_m: f64,
}

impl Thermal {
    /// Lift in m/s at a position given in the air-mass frame: a Gaussian bell around
    /// the core, `peak * exp(-d^2 / (2 * radius^2))`.
    fn lift_mps(&self, north_m: f64, east_m: f64) -> f64 {
        let d_squared = (north_m - self.north_m).powi(2) + (east_m - self.east_m).powi(2);
        self.peak_mps * (-d_squared / (2.0 * self.radius_m * self.radius_m)).exp()
    }
}

/// Step in seconds of the table that sums up the altitude a thermal adds. 0.05 s keeps
/// the trapezoid rule's error far below a centimetre for lift that changes over seconds.
const LIFT_TABLE_STEP_S: f64 = 0.05;

/// Builds a [`SyntheticFlight`] segment by segment.
#[derive(Debug, Clone)]
pub struct SyntheticFlightBuilder {
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_m: f64,
    heading_deg: f64,
    wind_from_deg: f64,
    wind_speed_mps: f64,
    transition_s: f64,
    segments: Vec<Segment>,
    thermal: Option<Thermal>,
}

impl SyntheticFlightBuilder {
    /// Start position and altitude. Defaults to 47°N 11°E at 1500 m.
    pub fn start(mut self, latitude_deg: f64, longitude_deg: f64, altitude_m: f64) -> Self {
        self.latitude_deg = latitude_deg;
        self.longitude_deg = longitude_deg;
        self.altitude_m = altitude_m;
        self
    }

    /// Initial heading in degrees. Defaults to 0 (north).
    pub fn heading(mut self, heading_deg: f64) -> Self {
        self.heading_deg = heading_deg;
        self
    }

    /// Constant wind: the direction it blows *from* (aviation convention, 270 = from the
    /// west) and its speed. Defaults to calm. The whole air mass, and so the glider,
    /// drifts with it.
    pub fn wind(mut self, from_deg: f64, speed_mps: f64) -> Self {
        self.wind_from_deg = from_deg;
        self.wind_speed_mps = speed_mps;
        self
    }

    /// Time the climb rate takes to change smoothly from one segment's value to the
    /// next. Defaults to 2 s. A real glider cannot change its climb rate instantly, and
    /// an instant change would mean infinite acceleration.
    pub fn transition(mut self, seconds: f64) -> Self {
        self.transition_s = seconds;
        self
    }

    pub fn segment(mut self, segment: Segment) -> Self {
        self.segments.push(segment);
        self
    }

    /// Adds a thermal (at most one per flight; a second call replaces the first). It
    /// lifts the glider only in the air, never in an `on_ground` segment.
    pub fn thermal(mut self, thermal: Thermal) -> Self {
        self.thermal = Some(thermal);
        self
    }

    /// # Panics
    ///
    /// Panics if there is no segment or a segment has a non-positive duration or a zero
    /// turn period. These are programming errors, not runtime conditions.
    pub fn build(self) -> SyntheticFlight {
        assert!(!self.segments.is_empty(), "a flight needs a segment");

        let mut legs = Vec::with_capacity(self.segments.len());
        let mut state = LegStart {
            time_s: 0.0,
            altitude_m: self.altitude_m,
            // The flight starts already settled on the first segment's climb rate.
            climb_rate_mps: self.segments[0].climb_rate_mps,
            north_m: 0.0,
            east_m: 0.0,
            heading_rad: self.heading_deg.to_radians(),
            airborne_s: 0.0,
        };

        for segment in self.segments {
            assert!(
                segment.duration_s > 0.0,
                "segment duration must be positive"
            );
            assert!(
                segment.turn_period_s != Some(0.0),
                "turn period must not be zero"
            );
            let leg = Leg {
                start: state,
                segment,
                transition_s: self.transition_s.clamp(0.0, segment.duration_s),
            };
            state = leg.end();
            legs.push(leg);
        }

        let mut flight = SyntheticFlight {
            latitude_deg: self.latitude_deg,
            longitude_deg: self.longitude_deg,
            // Wind vector pointing where the air moves to, as (north, east) in m/s.
            wind_north_mps: -self.wind_from_deg.to_radians().cos() * self.wind_speed_mps,
            wind_east_mps: -self.wind_from_deg.to_radians().sin() * self.wind_speed_mps,
            duration_s: state.time_s,
            legs,
            thermal: self.thermal,
            lift_gain_m: Vec::new(),
        };
        flight.sum_up_lift_gain();
        flight
    }
}

/// A flight made of [`Segment`]s. Create one with [`SyntheticFlight::builder`] or one of
/// the ready-made profiles.
#[derive(Debug, Clone)]
pub struct SyntheticFlight {
    latitude_deg: f64,
    longitude_deg: f64,
    wind_north_mps: f64,
    wind_east_mps: f64,
    duration_s: f64,
    legs: Vec<Leg>,
    thermal: Option<Thermal>,
    /// Altitude in metres the thermal has added since the start, at every
    /// `LIFT_TABLE_STEP_S`. Empty without a thermal.
    lift_gain_m: Vec<f64>,
}

impl SyntheticFlight {
    pub fn builder() -> SyntheticFlightBuilder {
        SyntheticFlightBuilder {
            latitude_deg: 47.0,
            longitude_deg: 11.0,
            altitude_m: 1500.0,
            heading_deg: 0.0,
            wind_from_deg: 0.0,
            wind_speed_mps: 0.0,
            transition_s: 2.0,
            segments: Vec::new(),
            thermal: None,
        }
    }

    /// The leg that is flown at `t` and the leg's state there (`t` is clamped to the
    /// flight).
    fn leg_state_at(&self, t: f64) -> (&Leg, LegState) {
        let t = t.clamp(0.0, self.duration_s);
        // Index of the last leg that starts at or before `t`.
        let index = self
            .legs
            .partition_point(|leg| leg.start.time_s <= t)
            .saturating_sub(1);
        let leg = &self.legs[index];
        (leg, leg.at(t - leg.start.time_s))
    }

    /// Lift of the thermal in m/s at time `t`: zero without a thermal and on the ground.
    fn lift_at(&self, t: f64) -> f64 {
        match self.thermal {
            Some(thermal) => {
                let (leg, local) = self.leg_state_at(t);
                if leg.segment.on_ground {
                    0.0
                } else {
                    thermal.lift_mps(local.north_m, local.east_m)
                }
            }
            None => 0.0,
        }
    }

    /// Fills `lift_gain_m` with the trapezoid rule: the altitude a thermal adds depends
    /// on the path through its field, so it has no closed formula.
    fn sum_up_lift_gain(&mut self) {
        if self.thermal.is_none() {
            return;
        }
        let steps = (self.duration_s / LIFT_TABLE_STEP_S).ceil() as usize + 1;
        let mut table = Vec::with_capacity(steps + 1);
        let mut gain = 0.0;
        let mut previous = self.lift_at(0.0);
        table.push(gain);
        for step in 1..=steps {
            let lift = self.lift_at(step as f64 * LIFT_TABLE_STEP_S);
            gain += 0.5 * (previous + lift) * LIFT_TABLE_STEP_S;
            table.push(gain);
            previous = lift;
        }
        self.lift_gain_m = table;
    }

    /// Altitude the thermal has added at `t`, read linearly between table entries.
    fn lift_gain_at(&self, t: f64) -> f64 {
        if self.lift_gain_m.is_empty() {
            return 0.0;
        }
        let position = t / LIFT_TABLE_STEP_S;
        let index = (position.floor() as usize).min(self.lift_gain_m.len() - 2);
        let fraction = position - index as f64;
        self.lift_gain_m[index] * (1.0 - fraction) + self.lift_gain_m[index + 1] * fraction
    }

    /// Straight flight with a constant climb (or sink) rate.
    pub fn steady_climb(climb_rate_mps: f64, duration_s: f64) -> Self {
        Self::builder()
            .segment(Segment::straight(duration_s, climb_rate_mps))
            .build()
    }

    /// Circling in a thermal: one full circle every 20 seconds.
    pub fn thermal_circles(climb_rate_mps: f64, duration_s: f64) -> Self {
        Self::builder()
            .segment(Segment::circling(duration_s, climb_rate_mps, 20.0))
            .build()
    }

    /// Normal glide followed by strong sink, as when flying into heavy lee-side sink.
    pub fn strong_sink(sink_rate_mps: f64, duration_s: f64) -> Self {
        Self::builder()
            .segment(Segment::straight(10.0, -1.2))
            .segment(Segment::straight(duration_s, -sink_rate_mps.abs()))
            .build()
    }

    /// A short flight touching every vario tone range: glide, weak and strong thermal,
    /// glide, strong sink, glide. About four minutes.
    pub fn demo() -> Self {
        Self::builder()
            .segment(Segment::straight(30.0, -1.2))
            .segment(Segment::circling(40.0, 1.0, 20.0))
            .segment(Segment::circling(60.0, 3.0, 18.0))
            .segment(Segment::straight(30.0, -1.2))
            .segment(Segment::straight(20.0, -3.5))
            .segment(Segment::straight(40.0, -1.0))
            .build()
    }
}

impl Trajectory for SyntheticFlight {
    fn duration_s(&self) -> f64 {
        self.duration_s
    }

    fn state_at(&self, t: f64) -> TruthState {
        let t = t.clamp(0.0, self.duration_s);
        let (leg, local) = self.leg_state_at(t);

        // The legs describe the path through the air; the wind carries the whole air
        // mass along, so its drift grows with the time spent in the air so far. On the
        // ground the wind moves nothing.
        let (wind_north, wind_east) = if leg.segment.on_ground {
            (0.0, 0.0)
        } else {
            (self.wind_north_mps, self.wind_east_mps)
        };
        let airborne_s = leg.start.airborne_s
            + if leg.segment.on_ground {
                0.0
            } else {
                t - leg.start.time_s
            };
        let (latitude_deg, longitude_deg) = offset_position(
            self.latitude_deg,
            self.longitude_deg,
            local.north_m + self.wind_north_mps * airborne_s,
            local.east_m + self.wind_east_mps * airborne_s,
        );
        // Ground velocity = velocity through the air along the heading + wind.
        let air_north = leg.segment.airspeed_mps * local.heading_rad.cos();
        let air_east = leg.segment.airspeed_mps * local.heading_rad.sin();
        let ground_north = air_north + wind_north;
        let ground_east = air_east + wind_east;
        // Without a thermal the values stay exactly the closed formulas.
        let (altitude_m, vertical_speed_mps, vertical_accel_mps2) = if self.thermal.is_some() {
            let h = LIFT_TABLE_STEP_S;
            (
                local.altitude_m + self.lift_gain_at(t),
                local.climb_rate_mps + self.lift_at(t),
                local.vertical_accel_mps2 + (self.lift_at(t + h) - self.lift_at(t - h)) / (2.0 * h),
            )
        } else {
            (
                local.altitude_m,
                local.climb_rate_mps,
                local.vertical_accel_mps2,
            )
        };
        TruthState {
            latitude_deg,
            longitude_deg,
            altitude_m,
            vertical_speed_mps,
            vertical_accel_mps2,
            ground_speed_mps: ground_north.hypot(ground_east),
            course_deg: ground_east
                .atan2(ground_north)
                .to_degrees()
                .rem_euclid(360.0),
        }
    }
}

/// State at the beginning of a leg, relative to the start position of the flight.
#[derive(Debug, Clone, Copy)]
struct LegStart {
    time_s: f64,
    altitude_m: f64,
    climb_rate_mps: f64,
    north_m: f64,
    east_m: f64,
    heading_rad: f64,
    /// Seconds spent in the air before this leg; the wind drift grows only with them.
    airborne_s: f64,
}

#[derive(Debug, Clone, Copy)]
struct LegState {
    altitude_m: f64,
    climb_rate_mps: f64,
    vertical_accel_mps2: f64,
    north_m: f64,
    east_m: f64,
    heading_rad: f64,
}

#[derive(Debug, Clone, Copy)]
struct Leg {
    start: LegStart,
    segment: Segment,
    transition_s: f64,
}

impl Leg {
    /// State `s` seconds into the leg.
    fn at(&self, s: f64) -> LegState {
        let v0 = self.start.climb_rate_mps;
        let dv = self.segment.climb_rate_mps - v0;
        let tau = self.transition_s;

        // The climb rate blends from v0 to the target with the "smoothstep" curve
        // 3u² - 2u³, which starts and ends with zero slope, so the acceleration is
        // continuous. Altitude is the exact integral of the climb rate.
        let (blend, blend_integral, blend_slope) = if s < tau {
            let u = s / tau;
            (
                3.0 * u * u - 2.0 * u * u * u,
                tau * (u * u * u - 0.5 * u * u * u * u),
                6.0 * u * (1.0 - u) / tau,
            )
        } else {
            (1.0, 0.5 * tau + (s - tau), 0.0)
        };

        let speed = self.segment.airspeed_mps;
        let h0 = self.start.heading_rad;
        let (heading_rad, north, east) = match self.segment.turn_period_s {
            Some(period) => {
                // Constant turn rate: the path is an arc of a circle.
                let omega = TAU / period;
                let h = h0 + omega * s;
                (
                    h,
                    speed / omega * (h.sin() - h0.sin()),
                    -speed / omega * (h.cos() - h0.cos()),
                )
            }
            None => (h0, speed * h0.cos() * s, speed * h0.sin() * s),
        };

        LegState {
            altitude_m: self.start.altitude_m + v0 * s + dv * blend_integral,
            climb_rate_mps: v0 + dv * blend,
            vertical_accel_mps2: dv * blend_slope,
            north_m: self.start.north_m + north,
            east_m: self.start.east_m + east,
            heading_rad,
        }
    }

    fn end(&self) -> LegStart {
        let state = self.at(self.segment.duration_s);
        LegStart {
            time_s: self.start.time_s + self.segment.duration_s,
            altitude_m: state.altitude_m,
            climb_rate_mps: state.climb_rate_mps,
            north_m: state.north_m,
            east_m: state.east_m,
            heading_rad: state.heading_rad,
            airborne_s: self.start.airborne_s
                + if self.segment.on_ground {
                    0.0
                } else {
                    self.segment.duration_s
                },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_core::geo::distance_m;

    const R: f64 = 8.0 * 20.0 / std::f64::consts::TAU; // circle radius

    fn offset_thermal_flight(wind: f64) -> SyntheticFlight {
        // The core lies 20 m east of the circle's centre.
        SyntheticFlight::builder()
            .wind(270.0, wind)
            .segment(Segment::circling(120.0, -1.0, 20.0))
            .thermal(Thermal {
                north_m: 0.0,
                east_m: R + 20.0,
                peak_mps: 3.0,
                radius_m: 50.0,
            })
            .build()
    }

    #[test]
    fn a_thermal_lifts_most_on_the_side_of_its_core() {
        let flight = offset_thermal_flight(0.0);
        // Half a circle after each start (10 s into every 20 s) the glider is at the east
        // side, a whole circle after it at the west side.
        let east = flight.state_at(50.0).vertical_speed_mps;
        let west = flight.state_at(60.0).vertical_speed_mps;
        assert!(east > west + 0.5, "{east} {west}");
        assert!(
            (east - (-1.0 + 3.0 * (-(5.46f64 * 5.46) / 5000.0).exp())).abs() < 0.01,
            "{east}"
        );
    }

    #[test]
    fn altitude_is_the_integral_of_the_climb_rate_in_a_thermal() {
        let flight = offset_thermal_flight(4.0);
        let mut altitude = flight.state_at(0.0).altitude_m;
        let dt = 0.01;
        for step in 0..12_000 {
            altitude += flight.state_at((step as f64 + 0.5) * dt).vertical_speed_mps * dt;
        }
        assert!((altitude - flight.state_at(120.0).altitude_m).abs() < 0.1);
    }

    #[test]
    fn the_thermal_drifts_with_the_wind() {
        // Same lift with and without wind: the field moves along with the glider.
        let calm = offset_thermal_flight(0.0).state_at(50.0).vertical_speed_mps;
        let windy = offset_thermal_flight(4.0).state_at(50.0).vertical_speed_mps;
        assert!((calm - windy).abs() < 1e-9);
    }

    #[test]
    fn no_lift_on_the_ground() {
        let flight = SyntheticFlight::builder()
            .segment(Segment::on_ground(30.0, 0.0))
            .thermal(Thermal {
                north_m: 0.0,
                east_m: 0.0,
                peak_mps: 3.0,
                radius_m: 50.0,
            })
            .build();
        assert_eq!(flight.state_at(20.0).vertical_speed_mps, 0.0);
        assert_eq!(
            flight.state_at(30.0).altitude_m,
            flight.state_at(0.0).altitude_m
        );
    }

    #[test]
    fn standing_on_the_ground_does_not_drift_with_the_wind() {
        let flight = SyntheticFlight::builder()
            .wind(270.0, 6.0)
            .segment(Segment::on_ground(30.0, 0.0))
            .build();
        let start = flight.state_at(0.0);
        let end = flight.state_at(30.0);
        assert_eq!(
            (start.latitude_deg, start.longitude_deg),
            (end.latitude_deg, end.longitude_deg)
        );
        assert_eq!(end.ground_speed_mps, 0.0);
        assert_eq!(end.altitude_m, start.altitude_m);
    }

    #[test]
    fn driving_moves_at_the_given_speed_regardless_of_wind() {
        let flight = SyntheticFlight::builder()
            .heading(90.0)
            .wind(270.0, 6.0)
            .segment(Segment::on_ground(10.0, 14.0))
            .build();
        let state = flight.state_at(5.0);
        assert!((state.ground_speed_mps - 14.0).abs() < 1e-9);
        assert!((state.course_deg - 90.0).abs() < 1e-9);
    }

    #[test]
    fn wind_drift_starts_only_when_airborne() {
        // 20 s standing, then 10 s straight in 4 m/s wind from the west, heading north:
        // the drift east is 40 m, not 120 m.
        let flight = SyntheticFlight::builder()
            .wind(270.0, 4.0)
            .segment(Segment::on_ground(20.0, 0.0))
            .segment(Segment::straight(10.0, -1.0))
            .build();
        let start = flight.state_at(0.0);
        let end = flight.state_at(30.0);
        let east = distance_m(
            start.latitude_deg,
            start.longitude_deg,
            start.latitude_deg,
            end.longitude_deg,
        );
        assert!((east - 40.0).abs() < 0.5, "{east}");
    }

    #[test]
    fn landing_stops_the_drift() {
        // Airborne 10 s in the wind, then standing: the position stays where it landed.
        let flight = SyntheticFlight::builder()
            .wind(270.0, 4.0)
            .segment(Segment::straight(10.0, -1.0))
            .segment(Segment::on_ground(30.0, 0.0))
            .build();
        let landed = flight.state_at(12.0);
        let later = flight.state_at(40.0);
        assert!(
            distance_m(
                landed.latitude_deg,
                landed.longitude_deg,
                later.latitude_deg,
                later.longitude_deg
            ) < 1e-6
        );
    }

    #[test]
    fn steady_climb_gains_rate_times_time() {
        let flight = SyntheticFlight::steady_climb(2.0, 60.0);
        assert_eq!(flight.duration_s(), 60.0);
        let state = flight.state_at(30.0);
        assert!((state.altitude_m - 1560.0).abs() < 1e-9);
        assert_eq!(state.vertical_speed_mps, 2.0);
        assert_eq!(state.vertical_accel_mps2, 0.0);
    }

    #[test]
    fn straight_flight_covers_speed_times_time() {
        let flight = SyntheticFlight::builder()
            .heading(90.0)
            .segment(Segment::straight(100.0, 0.0))
            .build();
        let end = flight.state_at(100.0);
        let d = distance_m(47.0, 11.0, end.latitude_deg, end.longitude_deg);
        assert!((d - 1000.0).abs() < 1.0, "{d}");
        assert!((end.latitude_deg - 47.0).abs() < 1e-9);
        assert!(end.longitude_deg > 11.0);
        assert!((end.course_deg - 90.0).abs() < 1e-9);
    }

    #[test]
    fn a_full_circle_returns_to_its_start() {
        let flight = SyntheticFlight::thermal_circles(2.0, 60.0);
        let start = flight.state_at(0.0);
        let half = flight.state_at(10.0);
        let full = flight.state_at(20.0);

        let closed = distance_m(
            start.latitude_deg,
            start.longitude_deg,
            full.latitude_deg,
            full.longitude_deg,
        );
        assert!(closed < 0.01, "{closed}");

        // Circumference 8 m/s * 20 s = 160 m, so the diameter is 160/pi = 50.9 m.
        let diameter = distance_m(
            start.latitude_deg,
            start.longitude_deg,
            half.latitude_deg,
            half.longitude_deg,
        );
        assert!(
            (diameter - 160.0 / std::f64::consts::PI).abs() < 0.1,
            "{diameter}"
        );
        assert!((half.course_deg - 180.0).abs() < 1e-6);
    }

    #[test]
    fn climb_rate_changes_smoothly_between_segments() {
        let flight = SyntheticFlight::builder()
            .transition(2.0)
            .segment(Segment::straight(10.0, -1.0))
            .segment(Segment::straight(10.0, 3.0))
            .build();

        assert_eq!(flight.state_at(9.99).vertical_speed_mps, -1.0);
        let mid = flight.state_at(11.0);
        assert!((mid.vertical_speed_mps - 1.0).abs() < 1e-9);
        // Peak acceleration of a smoothstep over 2 s spanning 4 m/s: 1.5 * 4 / 2.
        assert!((mid.vertical_accel_mps2 - 3.0).abs() < 1e-9);
        assert_eq!(flight.state_at(12.0).vertical_speed_mps, 3.0);
        assert_eq!(flight.state_at(12.0).vertical_accel_mps2, 0.0);
    }

    #[test]
    fn altitude_speed_and_acceleration_are_consistent() {
        // Check numerically that speed is the derivative of altitude and acceleration
        // the derivative of speed, across all segment boundaries of the demo flight.
        let flight = SyntheticFlight::demo();
        let h = 1e-4;
        let mut t = 0.5;
        while t < flight.duration_s() - 0.5 {
            let before = flight.state_at(t - h);
            let here = flight.state_at(t);
            let after = flight.state_at(t + h);

            let speed = (after.altitude_m - before.altitude_m) / (2.0 * h);
            assert!(
                (speed - here.vertical_speed_mps).abs() < 1e-5,
                "speed at {t}"
            );
            let accel = (after.vertical_speed_mps - before.vertical_speed_mps) / (2.0 * h);
            assert!(
                (accel - here.vertical_accel_mps2).abs() < 1e-3,
                "acceleration at {t}"
            );
            t += 0.37;
        }
    }

    #[test]
    fn times_outside_the_flight_are_clamped() {
        let flight = SyntheticFlight::steady_climb(1.0, 10.0);
        assert_eq!(flight.state_at(-5.0), flight.state_at(0.0));
        assert_eq!(flight.state_at(99.0), flight.state_at(10.0));
    }

    #[test]
    fn wind_drifts_a_full_circle_downwind() {
        // 4 m/s from the west: after one 20 s circle the glider is 80 m further east.
        let flight = SyntheticFlight::builder()
            .wind(270.0, 4.0)
            .segment(Segment::circling(20.0, 0.0, 20.0))
            .build();
        let start = flight.state_at(0.0);
        let end = flight.state_at(20.0);
        let east = distance_m(
            start.latitude_deg,
            start.longitude_deg,
            start.latitude_deg,
            end.longitude_deg,
        );
        assert!((east - 80.0).abs() < 0.5, "{east}");
        assert!((distance_m(start.latitude_deg, 0.0, end.latitude_deg, 0.0)).abs() < 0.5);
    }

    #[test]
    fn ground_speed_is_air_speed_plus_wind_along_the_course() {
        let flight = SyntheticFlight::builder()
            .heading(90.0) // flying east, downwind
            .wind(270.0, 4.0)
            .segment(Segment::straight(10.0, -1.0))
            .build();
        let state = flight.state_at(5.0);
        assert!((state.ground_speed_mps - 14.0).abs() < 1e-9);
        assert!((state.course_deg - 90.0).abs() < 1e-9);
    }

    #[test]
    fn headwind_stronger_than_airspeed_flies_backwards() {
        let flight = SyntheticFlight::builder()
            .heading(0.0)
            .wind(0.0, 12.0) // from the north, faster than the 10 m/s trim speed
            .segment(Segment::straight(10.0, -1.0))
            .build();
        let state = flight.state_at(5.0);
        assert!((state.ground_speed_mps - 2.0).abs() < 1e-9);
        assert!((state.course_deg - 180.0).abs() < 1e-9);
    }
}
