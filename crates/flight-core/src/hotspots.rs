//! Thermal points (hotspots): how far the glider gets towards a point, and how high
//! above the ground it would arrive. Pure maths, the ground comes in through [`Terrain`].

use crate::geo::{bearing_deg, destination, distance_m};
use crate::terrain::Terrain;
use crate::thermal::Drift;

/// Highest glide ratio over ground ever used for reach; a better ratio is a measuring
/// error or a tailwind that is not reliable (the school glider reaches about 8).
pub const MAX_REACH_RATIO: f64 = 9.0;
/// The glide path must stay at least this far above the ground (m) before the point,
/// as a safety margin against terrain errors.
pub const PATH_CLEARANCE_M: f64 = 50.0;
/// Distance between two ground checks along the glide path (m); the same step as the
/// landing search in `landing.rs`.
pub const PATH_STEP_M: f64 = 50.0;
/// Speed through the air of a school glider in m/s (36 km/h), used until a better value
/// is known.
pub const DEFAULT_AIRSPEED_MPS: f64 = 10.0;
/// Sink rate of a school glider in m/s, used until a better value is known.
pub const DEFAULT_SINK_MPS: f64 = 1.2;
/// Without a wind estimate the measured glide only holds this far (degrees) either side
/// of the course it was measured on.
pub const NO_WIND_CONE_DEG: f64 = 30.0;

/// A thermal point with its probability (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hotspot {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub probability: f64,
}

/// The glider's performance through the air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Performance {
    pub airspeed_mps: f64,
    pub sink_mps: f64,
}

/// How far the glider gets per metre of height, depending on the direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GlideModel {
    /// Wind known: speed through the air, sink, and where the air moves.
    Wind {
        performance: Performance,
        drift: Drift,
    },
    /// No wind estimate: only the glide just measured, valid near its course.
    Measured { ratio: f64, course_deg: f64 },
}

/// A position with height above mean sea level (GPS altitude), like the terrain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
}

/// Glide ratio over ground towards `bearing_deg`, capped at [`MAX_REACH_RATIO`].
/// `None`: no progress against the wind, outside the cone, or values that are not finite.
pub fn ratio_towards(model: &GlideModel, bearing_deg: f64) -> Option<f64> {
    let ratio = match *model {
        GlideModel::Wind { performance, drift } => {
            let (air, sink) = (performance.airspeed_mps, performance.sink_mps);
            let all_finite = [air, sink, drift.east_mps, drift.north_mps, bearing_deg]
                .iter()
                .all(|v| v.is_finite());
            if !all_finite || sink <= 0.0 || air <= 0.0 {
                return None;
            }
            // Unit vector (east, north) of the wanted direction.
            let (east, north) = (
                bearing_deg.to_radians().sin(),
                bearing_deg.to_radians().cos(),
            );
            // Wind along the direction (positive = tailwind) and across it.
            let along = drift.east_mps * east + drift.north_mps * north;
            let across = drift.east_mps * north - drift.north_mps * east;
            // The glider must cancel the cross wind with part of its airspeed.
            let rest = air * air - across * across;
            if rest < 0.0 {
                return None;
            }
            let over_ground = along + rest.sqrt();
            if over_ground <= 0.0 {
                return None;
            }
            over_ground / sink
        }
        GlideModel::Measured { ratio, course_deg } => {
            if !ratio.is_finite() || ratio <= 0.0 || !course_deg.is_finite() {
                return None;
            }
            // Smallest angle between the two bearings, 0 to 180 degrees.
            let diff = ((bearing_deg - course_deg + 180.0).rem_euclid(360.0) - 180.0).abs();
            if !diff.is_finite() || diff > NO_WIND_CONE_DEG {
                return None;
            }
            ratio
        }
    };
    Some(ratio.min(MAX_REACH_RATIO))
}

/// Height above the ground at `to` when gliding there from `from`. `None` if the glide
/// path comes closer than [`PATH_CLEARANCE_M`] to the ground before the point, the ground
/// is unknown anywhere on the way, or there is no ratio towards the point.
pub fn arrival_height_m(
    from: &Position,
    to: &Hotspot,
    model: &GlideModel,
    terrain: &dyn Terrain,
) -> Option<f64> {
    let distance = distance_m(
        from.latitude_deg,
        from.longitude_deg,
        to.latitude_deg,
        to.longitude_deg,
    );
    if distance <= 0.0 {
        // Already there: the height above the ground at the start.
        return Some(from.altitude_m - terrain.elevation_m(from.latitude_deg, from.longitude_deg)?);
    }
    let bearing = bearing_deg(
        from.latitude_deg,
        from.longitude_deg,
        to.latitude_deg,
        to.longitude_deg,
    );
    let ratio = ratio_towards(model, bearing)?;

    // Height of the glide path above the ground `along` metres from the start.
    let height_above_ground = |along: f64| -> Option<f64> {
        let (lat, lon) = destination(from.latitude_deg, from.longitude_deg, bearing, along);
        let ground = terrain.elevation_m(lat, lon)?;
        Some(from.altitude_m - along / ratio - ground)
    };

    // Every step before the point (the start included) needs the clearance.
    let mut along = 0.0;
    while along < distance {
        if height_above_ground(along)? < PATH_CLEARANCE_M {
            return None;
        }
        along += PATH_STEP_M;
    }
    // The last step is the point itself; the caller checks its reserve.
    height_above_ground(distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAT: f64 = 47.0;
    const LON: f64 = 11.0;

    fn wind_model(east: f64, north: f64, sink: f64) -> GlideModel {
        GlideModel::Wind {
            performance: Performance {
                airspeed_mps: 10.0,
                sink_mps: sink,
            },
            drift: Drift {
                east_mps: east,
                north_mps: north,
            },
        }
    }

    fn near(actual: Option<f64>, expected: f64) {
        let v = actual.expect("expected a ratio");
        assert!((v - expected).abs() < 0.01, "{v} vs {expected}");
    }

    #[test]
    fn no_wind_gives_the_same_ratio_everywhere() {
        let m = wind_model(0.0, 0.0, 1.25);
        for b in [0.0, 90.0, 180.0, 270.0, 33.0] {
            near(ratio_towards(&m, b), 8.0);
        }
    }

    #[test]
    fn headwind_and_tailwind() {
        let m = wind_model(4.0, 0.0, 1.25);
        near(ratio_towards(&m, 270.0), 4.8);
        // 14 m/s over ground would be 11.2, capped.
        near(ratio_towards(&m, 90.0), 9.0);
    }

    #[test]
    fn crosswind_is_crabbed_against() {
        let m = wind_model(6.0, 0.0, 1.25);
        near(ratio_towards(&m, 0.0), 6.4);
    }

    #[test]
    fn no_progress_against_a_strong_wind() {
        assert_eq!(ratio_towards(&wind_model(10.0, 0.0, 1.25), 270.0), None);
        assert_eq!(ratio_towards(&wind_model(12.0, 0.0, 1.25), 270.0), None);
    }

    #[test]
    fn bad_numbers_give_nothing() {
        assert_eq!(ratio_towards(&wind_model(0.0, 0.0, 0.0), 0.0), None);
        assert_eq!(ratio_towards(&wind_model(0.0, 0.0, -1.0), 0.0), None);
        assert_eq!(ratio_towards(&wind_model(0.0, 0.0, f64::NAN), 0.0), None);
        let m = GlideModel::Wind {
            performance: Performance {
                airspeed_mps: f64::NAN,
                sink_mps: 1.25,
            },
            drift: Drift {
                east_mps: 0.0,
                north_mps: 0.0,
            },
        };
        assert_eq!(ratio_towards(&m, 0.0), None);
    }

    #[test]
    fn measured_glide_holds_inside_the_cone() {
        let m = GlideModel::Measured {
            ratio: 7.0,
            course_deg: 350.0,
        };
        near(ratio_towards(&m, 15.0), 7.0);
        assert_eq!(ratio_towards(&m, 25.0), None);
        let flat = GlideModel::Measured {
            ratio: 14.0,
            course_deg: 350.0,
        };
        near(ratio_towards(&flat, 350.0), 9.0);
        for bad in [0.0, f64::NAN] {
            let m = GlideModel::Measured {
                ratio: bad,
                course_deg: 350.0,
            };
            assert_eq!(ratio_towards(&m, 350.0), None);
        }
    }

    /// Ground made from a function of the distance north of the start (the test points
    /// all lie due north); `None` where the function says so.
    struct TestGround<F: Fn(f64) -> Option<f64>>(F);

    impl<F: Fn(f64) -> Option<f64> + Send + Sync> Terrain for TestGround<F> {
        fn elevation_m(&self, lat_deg: f64, _lon_deg: f64) -> Option<f64> {
            let north_m = (lat_deg - LAT).to_radians() * 6_371_000.0;
            (self.0)(north_m)
        }
    }

    fn start() -> Position {
        Position {
            latitude_deg: LAT,
            longitude_deg: LON,
            altitude_m: 2000.0,
        }
    }

    fn point_north(distance: f64) -> Hotspot {
        let (lat, lon) = destination(LAT, LON, 0.0, distance);
        Hotspot {
            latitude_deg: lat,
            longitude_deg: lon,
            probability: 0.5,
        }
    }

    fn arrival(distance: f64, ground: impl Fn(f64) -> Option<f64> + Send + Sync) -> Option<f64> {
        arrival_height_m(
            &start(),
            &point_north(distance),
            &wind_model(0.0, 0.0, 1.25),
            &TestGround(ground),
        )
    }

    fn within(actual: Option<f64>, expected: f64) {
        let v = actual.expect("expected a height");
        assert!((v - expected).abs() < 1.0, "{v} vs {expected}");
    }

    #[test]
    fn flat_ground() {
        within(arrival(4000.0, |_| Some(1000.0)), 500.0);
    }

    #[test]
    fn point_on_a_hill() {
        within(
            arrival(4000.0, |n| Some(if n > 3900.0 { 1400.0 } else { 1000.0 })),
            100.0,
        );
    }

    #[test]
    fn ridge_on_the_way() {
        let ridge = |top: f64| {
            move |n: f64| {
                Some(if (1450.0..1550.0).contains(&n) {
                    top
                } else {
                    1000.0
                })
            }
        };
        // Glide path is at 1812.5 m there: 22.5 m clearance is too little.
        assert_eq!(arrival(4000.0, ridge(1790.0)), None);
        within(arrival(4000.0, ridge(1750.0)), 500.0);
    }

    #[test]
    fn unknown_ground_gives_nothing() {
        assert_eq!(
            arrival(4000.0, |n| if (2000.0..2100.0).contains(&n) {
                None
            } else {
                Some(1000.0)
            }),
            None
        );
        assert_eq!(
            arrival(4000.0, |n| if n > 3990.0 { None } else { Some(1000.0) }),
            None
        );
        assert_eq!(
            arrival(4000.0, |n| if n < 10.0 { None } else { Some(1000.0) }),
            None
        );
    }

    #[test]
    fn point_at_the_start() {
        within(arrival(0.0, |_| Some(1200.0)), 800.0);
    }

    #[test]
    fn clearance_only_counts_before_the_point() {
        // Ground at the point is 1480 m, path there is at 1500 m: 20 m left.
        within(
            arrival(4000.0, |n| Some(if n > 3990.0 { 1480.0 } else { 1000.0 })),
            20.0,
        );
    }

    #[test]
    fn no_ratio_towards_the_point_gives_nothing() {
        let m = wind_model(12.0, 0.0, 1.25);
        let (lat, lon) = destination(LAT, LON, 270.0, 1000.0);
        let to = Hotspot {
            latitude_deg: lat,
            longitude_deg: lon,
            probability: 0.5,
        };
        assert_eq!(
            arrival_height_m(&start(), &to, &m, &TestGround(|_| Some(1000.0))),
            None
        );
    }
}
