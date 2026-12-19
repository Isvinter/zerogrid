//! Desktop only: feeds a simulated flight into the sensor channel, in place of the
//! native sensors.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flight_core::geo;
use flight_core::terrain::Terrain;
use flight_core::time::UtcDateTime;
use sensor_sim::clock::Pacer;
use sensor_sim::synthetic::{Segment, SyntheticFlight, Thermal};
use sensor_sim::{SimConfig, Simulation};

pub struct Simulator {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Simulator {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("vario-simulator".to_owned())
            .spawn(move || run(&thread_stop))
            .ok();
        Simulator { stop, thread }
    }
}

impl Drop for Simulator {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(stop: &AtomicBool) {
    let unix_now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    let config = SimConfig {
        // Phone-like sensor noise.
        pressure_noise_pa: 3.0,
        accel_noise_mps2: 0.15,
        accel_bias_mps2: 0.15,
        ..SimConfig::default()
    };
    let mut simulation = Simulation::synthetic(
        long_flight(),
        UtcDateTime::from_unix_seconds(unix_now),
        &config,
    );

    let pacer = Pacer::start(simulation.clock.clone(), 1.0);
    while !stop.load(Ordering::Relaxed) && !simulation.finished() {
        pacer.update();
        while let Some(event) = simulation.sensors.next_event() {
            sensor_bridge::push(event);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A whole flight of about 20 minutes, from launch to landing: 20 s standing at a
/// launch just east of the Brauneck summit near Lenggries (a public launch site), a
/// thermal, two rounds of glides, thermals and sink, a spiral down and a final glide
/// into the Isar valley south of Lenggries, then 60 s standing in the landing field.
/// All of it lies inside ZeroGrid Base's test map region, so the offline map and the
/// takeoff and landing detection can be tried on the desktop. A constant wind of
/// 4 m/s (about 14 km/h) from the west blows throughout.
///
/// The heights come from the test region's elevation tiles (`dem.pmtiles`, zoom 13),
/// looked up once with a throwaway program: ground 1470.9 m at the launch, 719.6 m
/// where the final glide (87.1 s) touches down at 47.6542 N 11.5703 E. The phone starts
/// 1 m above the ground of the launch (1471.9 m); the flight ends at 719.38 m, 0.22 m
/// below the ground of the tile there, well within its accuracy. Profile and wind were
/// chosen so that the glider stays above the terrain all the way.
///
/// The first thermal is a real field of lift (a [`Thermal`]), so that the thermal
/// assistant has something to centre on: its core lies 20 m east of the circles'
/// centre. In the air-mass frame (positions without the wind drift) the circles start
/// after 30 s of gliding east at north 0, east 300 m and turn right with a radius of
/// 8 m/s · 20 s / 2π = 25.46 m, so their centre is at north -25.46 m, east 300 m and the
/// core at north -25.46 m, east 320 m. The lift (2 m/s peak) also reaches the glides
/// just before and after the circles, so the base climb of the circling segment was
/// lowered from 2.5 to 0.751 m/s to keep everything from about 280 s on as before: a
/// throwaway test built the flight with base climbs of 0 and 1 m/s, the end altitude
/// grows linearly with it (200 m per m/s), and solving for the end altitude of the
/// flight without the thermal (719.38 m) gave 0.7514 m/s; 0.751 ends 7 cm lower. The
/// climb per circle is now 2.39 m/s on average instead of 2.5 m/s, and the altitude at
/// the end of the circles 12.7 m lower than before, which the glide after them makes up
/// while it still crosses the lift.
fn long_flight() -> SyntheticFlight {
    let mut builder = SyntheticFlight::builder()
        .start(LAUNCH_LATITUDE_DEG, LAUNCH_LONGITUDE_DEG, 1471.9)
        .heading(90.0)
        .wind(270.0, 4.0)
        .segment(Segment::on_ground(20.0, 0.0))
        .segment(Segment::straight(30.0, -1.2))
        .segment(Segment::circling(200.0, 0.751, 20.0))
        .thermal(Thermal {
            north_m: -25.46,
            east_m: 320.0,
            peak_mps: 2.0,
            radius_m: 50.0,
        });
    for _ in 0..2 {
        builder = builder
            .segment(Segment::straight(30.0, -1.2))
            .segment(Segment::circling(40.0, 1.0, 20.0))
            .segment(Segment::circling(60.0, 3.0, 18.0))
            .segment(Segment::straight(30.0, -1.2))
            .segment(Segment::straight(20.0, -3.5))
            .segment(Segment::straight(88.0, -1.0));
    }
    builder
        .segment(Segment::circling(273.0, -4.0, 20.0))
        .segment(Segment::straight(87.1, -1.2))
        .segment(Segment::on_ground(60.0, 0.0))
        .build()
}

/// The launch of [`long_flight`], just east of the Brauneck summit.
const LAUNCH_LATITUDE_DEG: f64 = 47.6640;
const LAUNCH_LONGITUDE_DEG: f64 = 11.5270;
/// Ground at the launch (m), from the test region's elevation tiles (see [`long_flight`]).
const LAUNCH_GROUND_M: f64 = 1470.9;
/// Ground where the final glide touches down (m), from the same tiles.
const VALLEY_GROUND_M: f64 = 719.6;
/// How steeply the made-up ground falls away from the launch (m per m, about 27°, like
/// the east face of the Brauneck). It reaches the valley 1.5 km from the launch.
const SLOPE: f64 = 0.5;

/// The ground of the desktop self-test. An empty `HOME` has no region, and without any
/// ground the engine shows no landing point and no thermal point (rather none than a
/// wrong one), so the self-test could not check them. Where an installed region knows the
/// ground, that is used; everywhere else a made-up ground that fits [`long_flight`]: a
/// slope falling from the launch (1470.9 m, so the phone stands 1 m above it) at
/// [`SLOPE`] down to a flat valley at the height of the landing field (719.6 m, where
/// the flight ends 0.22 m below, as on the real tiles). The glider stays above it all the
/// way, as over the real ground (`the_smoke_ground_lies_under_the_flight`). Only the
/// self-test uses it, never the app.
pub struct SmokeGround {
    // `Option<Arc<dyn Terrain>>`: maybe a shared terrain of any type (the regions).
    pub regions: Option<Arc<dyn Terrain>>,
}

impl Terrain for SmokeGround {
    fn elevation_m(&self, lat_deg: f64, lon_deg: f64) -> Option<f64> {
        let from_regions = self
            .regions
            .as_ref()
            .and_then(|regions| regions.elevation_m(lat_deg, lon_deg));
        from_regions.or_else(|| made_up_ground_m(lat_deg, lon_deg))
    }
}

/// The made-up ground of [`SmokeGround`]; `None` for a position that is not finite.
fn made_up_ground_m(lat_deg: f64, lon_deg: f64) -> Option<f64> {
    let from_launch = geo::distance_m(LAUNCH_LATITUDE_DEG, LAUNCH_LONGITUDE_DEG, lat_deg, lon_deg);
    from_launch
        .is_finite()
        .then(|| (LAUNCH_GROUND_M - SLOPE * from_launch).max(VALLEY_GROUND_M))
}

#[cfg(test)]
mod tests {
    use super::*;
    // `Trajectory` is the trait that gives a flight `state_at` and `duration_s`; a trait's
    // methods can only be called where the trait is in scope.
    use sensor_sim::trajectory::Trajectory;

    #[test]
    fn the_long_flight_still_ends_on_the_ground_it_was_made_for() {
        let flight = long_flight();
        // Meant as 1 m above the ground of 719.6 m at the touchdown (see long_flight), but
        // the flight as tuned before the thermal ended at 719.38 m: its climb rates times
        // durations add up to exactly that (the smooth changes between the segments cancel
        // out, the flight starts and ends at 0 m/s). Takeoff and landing detection were
        // tried with that flight, so its measured end altitude is the one to keep.
        assert!((flight.state_at(flight.duration_s()).altitude_m - 719.38).abs() < 0.3);
    }

    /// The ground position of the flight at `t_s` seconds.
    fn at(flight: &SyntheticFlight, t_s: f64) -> (f64, f64, f64) {
        let state = flight.state_at(t_s);
        (state.latitude_deg, state.longitude_deg, state.altitude_m)
    }

    /// Every second of the flight from `from_s` to `to_s`.
    fn seconds(from_s: u32, to_s: u32) -> impl Iterator<Item = f64> {
        (from_s..=to_s).map(f64::from)
    }

    #[test]
    fn the_smoke_ground_lies_under_the_flight() {
        let flight = long_flight();
        let ground = SmokeGround { regions: None };
        let ground_at = |t_s: f64| {
            let (lat, lon, _) = at(&flight, t_s);
            ground.elevation_m(lat, lon).expect("ground everywhere")
        };
        // The phone stands 1 m above the launch and ends where it was made to.
        assert!((ground_at(0.0) - LAUNCH_GROUND_M).abs() < 1e-6);
        assert!((ground_at(flight.duration_s()) - VALLEY_GROUND_M).abs() < 1e-6);
        let end = flight.duration_s() as u32;
        for t_s in seconds(0, end) {
            let above = at(&flight, t_s).2 - ground_at(t_s);
            // Never below the ground (the end lies 0.22 m below it, as on the real tiles).
            assert!(above > -0.3, "{above} m at {t_s} s");
            // Clearly in the air from 10 s after the launch to shortly before the
            // touchdown (1147 s), so the takeoff is found by the height.
            if (30.0..=1100.0).contains(&t_s) {
                assert!(above >= 30.0, "only {above} m above the ground at {t_s} s");
            }
        }
        // An installed region wins where it knows the ground.
        let with_region = SmokeGround {
            regions: Some(Arc::new(flight_core::terrain::FlatTerrain(500.0))),
        };
        assert_eq!(with_region.elevation_m(47.66, 11.53), Some(500.0));
        assert_eq!(ground.elevation_m(f64::NAN, 11.53), None);
    }

    #[test]
    fn the_test_points_lie_as_the_self_test_needs() {
        use crate::hotspot_store::{SMOKE_POINTS, smoke_point_name};
        use flight_core::hotspots::{
            CIRCLED_RADIUS_M, DEFAULT_AIRSPEED_MPS, DEFAULT_SINK_MPS, GlideModel, Hotspot,
            MAX_DISTANCE_M, MIN_DISTANCE_M, MIN_PROBABILITY, OWN_THERMAL_RADIUS_M, PASSED_RADIUS_M,
            Performance, Position, arrival_height_m,
        };
        use flight_core::thermal::Drift;

        let flight = long_flight();
        // The self-test fetches standing at the launch: that is the middle of the rectangle.
        let point = |name: &str| {
            let point = SMOKE_POINTS.iter().find(|p| p.name == name).expect(name);
            let (latitude_deg, longitude_deg) = geo::offset_position(
                LAUNCH_LATITUDE_DEG,
                LAUNCH_LONGITUDE_DEG,
                point.north_m,
                point.east_m,
            );
            Hotspot {
                latitude_deg,
                longitude_deg,
                probability: point.probability,
            }
        };
        let (reachable, weak, own) = (point("reachable"), point("weak"), point("own thermal"));
        let from = |t_s: f64, p: &Hotspot| {
            let (lat, lon, _) = at(&flight, t_s);
            geo::distance_m(lat, lon, p.latitude_deg, p.longitude_deg)
        };
        let nearest = |p: &Hotspot, from_s: u32, to_s: u32| {
            seconds(from_s, to_s)
                .map(|t_s| from(t_s, p))
                .fold(f64::INFINITY, f64::min)
        };
        // Each probability names one point.
        for p in [&reachable, &weak, &own] {
            assert!(smoke_point_name(p.probability).is_some());
        }
        assert!(reachable.probability >= 0.3);
        assert!(weak.probability < MIN_PROBABILITY);
        assert!(own.probability >= MIN_PROBABILITY);

        // The circles (their centres lie within 26 m of every fix of a circle).
        let first_thermal = (50, 250);
        let all_circles = [first_thermal, (285, 325), (325, 385)];
        const CIRCLE_RADIUS_M: f64 = 26.0;
        // The own-thermal point is the same lift as the first thermal, but neither
        // circled nor passed close enough to be ticked off.
        assert!(
            nearest(&own, first_thermal.0, first_thermal.1) + CIRCLE_RADIUS_M
                < OWN_THERMAL_RADIUS_M
        );
        assert!(nearest(&own, 0, 450) > CIRCLED_RADIUS_M.max(PASSED_RADIUS_M));
        // The other two are no thermal of the flight, and never ticked off up to 450 s.
        for p in [&reachable, &weak] {
            for (from_s, to_s) in all_circles {
                assert!(nearest(p, from_s, to_s) - CIRCLE_RADIUS_M > OWN_THERMAL_RADIUS_M);
            }
            assert!(nearest(p, 0, 450) > CIRCLED_RADIUS_M.max(PASSED_RADIUS_M));
        }

        // Where the self-test looks, the two that must never be shown are nearer, and the
        // reachable one arrives with more than the largest reserve (300 m) in a school
        // glider's glide in the wind of the flight (4 m/s from the west).
        let model = GlideModel::Wind {
            performance: Performance {
                airspeed_mps: DEFAULT_AIRSPEED_MPS,
                sink_mps: DEFAULT_SINK_MPS,
            },
            drift: Drift {
                east_mps: 4.0,
                north_mps: 0.0,
            },
        };
        let ground = SmokeGround { regions: None };
        for t_s in seconds(255, 285).chain(seconds(385, 450)) {
            let distance = from(t_s, &reachable);
            assert!((MIN_DISTANCE_M..=MAX_DISTANCE_M).contains(&distance));
            assert!(from(t_s, &weak) < distance, "weak farther at {t_s} s");
            assert!(from(t_s, &own) < distance, "own thermal farther at {t_s} s");
            let (latitude_deg, longitude_deg, altitude_m) = at(&flight, t_s);
            let position = Position {
                latitude_deg,
                longitude_deg,
                altitude_m,
            };
            let arrival = arrival_height_m(&position, &reachable, &model, &ground);
            assert!(
                arrival.is_some_and(|m| m >= 300.0),
                "{arrival:?} at {t_s} s"
            );
        }
    }
}
