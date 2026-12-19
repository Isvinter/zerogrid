//! Thermal points (hotspots): how far the glider gets towards a point, and how high
//! above the ground it would arrive. Pure maths, the ground comes in through [`Terrain`].

use std::collections::HashMap;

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

/// The school glider (EN-A): what the reach is computed with until a better value is
/// known, and what it is never better than (see [`ratio_towards`]).
const SCHOOL_GLIDER: Performance = Performance {
    airspeed_mps: DEFAULT_AIRSPEED_MPS,
    sink_mps: DEFAULT_SINK_MPS,
};

/// Glide ratio over ground towards `bearing` (degrees), capped at [`MAX_REACH_RATIO`].
/// `None`: no progress against the wind, outside the cone, or values that are not finite.
///
/// With wind, the ratio is never better than the school glider's in the same wind: a
/// measured performance (a fast glide, a glide through rising air) can only make the reach
/// smaller. Where the school glider makes no headway, nothing is reachable.
pub fn ratio_towards(model: &GlideModel, bearing: f64) -> Option<f64> {
    let ratio = match *model {
        GlideModel::Wind { performance, drift } => {
            let measured = ratio_in_wind(performance, drift, bearing)?;
            let school = ratio_in_wind(SCHOOL_GLIDER, drift, bearing)?;
            measured.min(school)
        }
        GlideModel::Measured { ratio, course_deg } => {
            if !ratio.is_finite() || ratio <= 0.0 || !course_deg.is_finite() {
                return None;
            }
            // Smallest angle between the two bearings, 0 to 180 degrees.
            let diff = ((bearing - course_deg + 180.0).rem_euclid(360.0) - 180.0).abs();
            if !diff.is_finite() || diff > NO_WIND_CONE_DEG {
                return None;
            }
            ratio
        }
    };
    Some(ratio.min(MAX_REACH_RATIO))
}

/// Glide ratio over ground towards `bearing` for this performance in this wind, without
/// cap. `None`: no progress against the wind or values that are not finite.
fn ratio_in_wind(performance: Performance, drift: Drift, bearing: f64) -> Option<f64> {
    let (air, sink) = (performance.airspeed_mps, performance.sink_mps);
    let all_finite = [air, sink, drift.east_mps, drift.north_mps, bearing]
        .iter()
        .all(|v| v.is_finite());
    if !all_finite || sink <= 0.0 || air <= 0.0 {
        return None;
    }
    // Unit vector (east, north) of the wanted direction.
    let (east, north) = (bearing.to_radians().sin(), bearing.to_radians().cos());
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
    Some(over_ground / sink)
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
    if !from.altitude_m.is_finite() {
        return None;
    }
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

/// Points with a lower probability (0 to 1) are not worth a detour.
pub const MIN_PROBABILITY: f64 = 0.15;
/// Closer points (m) are about where the glider already is: nothing to fly towards.
pub const MIN_DISTANCE_M: f64 = 300.0;
/// Farther points (m) are beyond any glide that matters, and the reach would be a guess.
pub const MAX_DISTANCE_M: f64 = 15_000.0;
/// A point closer than this (m) to a thermal noted in this flight is the same lift;
/// „Zurück zum Bart“ already leads there.
pub const OWN_THERMAL_RADIUS_M: f64 = 500.0;
/// Flying this close (m) past a point means it was reached. The same value as
/// [`MIN_DISTANCE_M`] on purpose: a point that leaves the candidates by coming closer is
/// ticked off at the same moment, so it cannot come back as the nearest point once it
/// is behind the glider (or flicker in and out around that distance).
pub const PASSED_RADIUS_M: f64 = 300.0;
/// Circling closer than this (m) to a point means it was tried, even in weak lift.
pub const CIRCLED_RADIUS_M: f64 = 300.0;
/// A tried point is no candidate for this long (s, 10 min).
pub const TICKED_OFF_S: f64 = 600.0;
/// Another point replaces the shown one only at this share of its distance or less,
/// i.e. at least 20 % closer, so two points at about the same distance do not alternate.
pub const SWITCH_CLOSER_FACTOR: f64 = 0.8;
/// No calm switch earlier than this (s) after the last change of the shown point.
pub const SWITCH_MIN_S: f64 = 10.0;
/// A shown point that became unreachable stays out this long (s) against flicker at
/// the reserve.
pub const DROPPED_OUT_S: f64 = 30.0;
/// Without a full choice (no glide model or no usable fix) the shown point is remembered
/// this long (s), so a short gap does not let another point skip the calm switch rules.
/// After that the next choice starts fresh.
pub const SHOWN_KEPT_S: f64 = 30.0;
/// Circling notes closer than this (m) to an earlier one not yet used are merged into it,
/// so a long climb without a choice in between does not pile up notes. Small against
/// [`CIRCLED_RADIUS_M`].
const CIRCLING_MERGE_M: f64 = 50.0;

/// What the chooser needs for one choice. `'a` is a lifetime: the input only borrows the
/// list of points, it does not copy it.
pub struct ChooserInput<'a> {
    pub now_s: f64,
    pub position: Position,
    /// None: no glide model right now (then nothing is shown).
    pub model: Option<GlideModel>,
    pub reserve_m: f64,
    pub hotspots: &'a [Hotspot],
}

/// The point to show, with its ground distance (m) and arrival height above the ground (m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chosen {
    pub hotspot: Hotspot,
    pub distance_m: f64,
    pub arrival_height_m: f64,
}

/// A place with the time (s) something began there.
#[derive(Debug, Clone, Copy)]
struct Mark {
    latitude_deg: f64,
    longitude_deg: f64,
    since_s: f64,
}

/// Picks the thermal point to show: the nearest reachable one, kept calm. Remembers what
/// it needs between choices (shown point, ticked-off points, own thermals); the fields
/// are private, only the methods below change them.
#[derive(Debug, Clone, Default)]
pub struct HotspotChooser {
    /// Ground positions of the thermals noted in this flight.
    own_thermals: Vec<(f64, f64)>,
    /// Circling noted since the last choice; turned into ticked-off points there,
    /// because only `choose` knows the points.
    circling: Vec<Mark>,
    /// Tried points (by their position) and since when.
    ticked_off: Vec<Mark>,
    /// Shown points that became unreachable, and since when.
    dropped_out: Vec<Mark>,
    /// The point shown after the last choice.
    shown: Option<Hotspot>,
    /// When the shown point last changed (a point appeared or replaced another).
    last_switch_s: Option<f64>,
    /// When the current run of choices without a usable fix or glide model began;
    /// `None` after a full choice.
    gap_since_s: Option<f64>,
    /// The ground at each point (by its position, as the bits of latitude and longitude),
    /// read once: the points do not move. `None` where the ground is unknown. Forgotten
    /// with [`HotspotChooser::forget_ground`] when the ground or the points change.
    point_ground: HashMap<(u64, u64), Option<f64>>,
    /// Only the tests set it, to compare the choices with and without the pre-check.
    no_precheck: bool,
}

impl HotspotChooser {
    pub fn new() -> Self {
        Self::default()
    }

    /// A thermal of this flight was noted here (ground position of the circle). Kept for the flight.
    pub fn note_own_thermal(&mut self, latitude_deg: f64, longitude_deg: f64) {
        if latitude_deg.is_finite() && longitude_deg.is_finite() {
            self.own_thermals.push((latitude_deg, longitude_deg));
        }
    }

    /// The glider is circling here now (any circling, also in weak lift).
    pub fn note_circling(&mut self, now_s: f64, latitude_deg: f64, longitude_deg: f64) {
        if !(now_s.is_finite() && latitude_deg.is_finite() && longitude_deg.is_finite()) {
            return;
        }
        // `iter_mut` walks the list with the right to change each entry.
        for mark in self.circling.iter_mut() {
            let apart = distance_m(
                mark.latitude_deg,
                mark.longitude_deg,
                latitude_deg,
                longitude_deg,
            );
            if apart < CIRCLING_MERGE_M {
                mark.since_s = mark.since_s.max(now_s);
                return;
            }
        }
        self.circling.push(Mark {
            latitude_deg,
            longitude_deg,
            since_s: now_s,
        });
    }

    /// The point to show now, or `None`. Call at most about once a second: it checks the
    /// ground along the glide path (expensive) for the nearest points until one is
    /// reachable, plus the point shown so far. A point too low already at its own place
    /// is thrown out before that walk (see `may_arrive`), with the same result.
    pub fn choose(&mut self, input: &ChooserInput, terrain: &dyn Terrain) -> Option<Chosen> {
        let now = input.now_s;
        let here = input.position;
        let usable = [
            now,
            here.latitude_deg,
            here.longitude_deg,
            here.altitude_m,
            input.reserve_m,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !usable {
            // Rather no point than a wrong one. The shown point is kept for the next
            // choice, which checks it again against all conditions.
            if now.is_finite() {
                self.note_gap(now);
            }
            return None;
        }

        self.tick_off(now, &here, input.hotspots);
        // `retain_mut` keeps only the entries for which the closure says `true`.
        self.ticked_off
            .retain_mut(|m| still_running(&mut m.since_s, now, TICKED_OFF_S));
        self.dropped_out
            .retain_mut(|m| still_running(&mut m.since_s, now, DROPPED_OUT_S));

        let Some(model) = input.model else {
            // As above: nothing now, but the shown point is kept for the next choice.
            self.note_gap(now);
            return None;
        };
        // After a long gap without a full choice, start fresh. `take` reads the value
        // and leaves `None` behind; `is_some_and` is true only for `Some` that passes.
        let gap_too_long = self
            .gap_since_s
            .take()
            .is_some_and(|mut since| !still_running(&mut since, now, SHOWN_KEPT_S));
        if gap_too_long {
            self.shown = None;
        }

        // Cheap conditions first, then nearest first. A tuple `(distance, point)`.
        let mut candidates: Vec<(f64, Hotspot)> = input
            .hotspots
            .iter()
            .filter_map(|h| {
                let d = distance_m(
                    here.latitude_deg,
                    here.longitude_deg,
                    h.latitude_deg,
                    h.longitude_deg,
                );
                let ok = h.probability.is_finite()
                    && h.probability >= MIN_PROBABILITY
                    && d.is_finite()
                    && (MIN_DISTANCE_M..=MAX_DISTANCE_M).contains(&d)
                    && !contains(&self.ticked_off, h)
                    && !contains(&self.dropped_out, h)
                    && !self.own_thermals.iter().any(|&(lat, lon)| {
                        distance_m(lat, lon, h.latitude_deg, h.longitude_deg) < OWN_THERMAL_RADIUS_M
                    });
                ok.then_some((d, *h))
            })
            .collect();
        // `total_cmp` orders floating point numbers without failing (all are finite here).
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));

        // `Some(chosen)` if the point arrives at or above the reserve. The pre-check first
        // throws out points too low at the point itself, without walking the path.
        // `&mut self.point_ground`: only this field is borrowed, the others stay usable.
        let point_ground = &mut self.point_ground;
        let precheck = !self.no_precheck;
        let mut reach = |distance_m: f64, hotspot: Hotspot| -> Option<Chosen> {
            if precheck
                && !may_arrive(
                    &here,
                    &hotspot,
                    distance_m,
                    &model,
                    input.reserve_m,
                    point_ground,
                    terrain,
                )
            {
                return None;
            }
            let arrival = arrival_height_m(&here, &hotspot, &model, terrain)?;
            (arrival >= input.reserve_m).then_some(Chosen {
                hotspot,
                distance_m,
                arrival_height_m: arrival,
            })
        };

        // The point shown so far, if it is still a candidate. Unreachable: out at once,
        // and out for a while.
        let previous = self.shown.take();
        let mut previous_unreachable = false;
        let kept = previous.and_then(|p| {
            let &(d, h) = candidates.iter().find(|(_, h)| same_point(h, &p))?;
            let chosen = reach(d, h);
            previous_unreachable = chosen.is_none();
            chosen
        });
        if let (Some(p), true) = (previous, previous_unreachable) {
            mark(&mut self.dropped_out, &p, now);
        }

        // The nearest reachable candidate; the ground check stops at the first one.
        let nearest = candidates.iter().find_map(|&(d, h)| match previous {
            Some(p) if same_point(&h, &p) => kept,
            _ => reach(d, h),
        });

        let chosen = match (kept, nearest) {
            (Some(k), Some(n))
                if !same_point(&k.hotspot, &n.hotspot)
                    && n.distance_m <= SWITCH_CLOSER_FACTOR * k.distance_m
                    && self.switch_allowed(now) =>
            {
                self.last_switch_s = Some(now);
                Some(n)
            }
            (Some(k), _) => Some(k),
            // Nothing shown (or it just dropped out): the nearest one at once.
            (None, Some(n)) => {
                self.last_switch_s = Some(now);
                Some(n)
            }
            (None, None) => None,
        };
        self.shown = chosen.map(|c| c.hotspot);
        chosen
    }

    /// Forgets everything (takeoff, landing, switched off).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Forgets the ground remembered at the points: call it when the ground (the terrain)
    /// or the list of points changes.
    pub fn forget_ground(&mut self) {
        self.point_ground.clear();
    }

    /// Ticks off the points circled near since the last choice and those passed now.
    fn tick_off(&mut self, now: f64, here: &Position, hotspots: &[Hotspot]) {
        // `std::mem::take` moves the list out and leaves an empty one in its place.
        let circling = std::mem::take(&mut self.circling);
        for h in hotspots {
            for c in &circling {
                let d = distance_m(
                    c.latitude_deg,
                    c.longitude_deg,
                    h.latitude_deg,
                    h.longitude_deg,
                );
                if d < CIRCLED_RADIUS_M {
                    mark(&mut self.ticked_off, h, c.since_s);
                }
            }
            let d = distance_m(
                here.latitude_deg,
                here.longitude_deg,
                h.latitude_deg,
                h.longitude_deg,
            );
            if d <= PASSED_RADIUS_M {
                mark(&mut self.ticked_off, h, now);
            }
        }
    }

    /// Notes that a choice could not run, from `now` on if this starts a gap.
    fn note_gap(&mut self, now: f64) {
        self.gap_since_s.get_or_insert(now);
    }

    /// Whether a calm switch may happen now (not within [`SWITCH_MIN_S`] of the last one).
    fn switch_allowed(&mut self, now: f64) -> bool {
        match self.last_switch_s.as_mut() {
            Some(since) => !still_running(since, now, SWITCH_MIN_S),
            None => true,
        }
    }
}

/// Slack (m) of the pre-check: the walk reads the ground at the end of the glide path,
/// which lies within a hair of the point but not exactly on it (rounding). Only points
/// lower than the reserve by more than this are thrown out before the walk, so the
/// choice is the same as with the walk alone.
const PRECHECK_SLACK_M: f64 = 1.0;

/// Cheap test before [`arrival_height_m`] walks the glide path: `false` if the point is
/// out of reach anyway — no glide ratio towards it, or over the ground at the point alone
/// the glider would arrive lower than the reserve (less [`PRECHECK_SLACK_M`]). `true`
/// means only "walk the path". The ground at the point is read once and kept in
/// `point_ground`. Unknown ground at the point is out as well: the walk ends with a read
/// at the point and gives nothing there either.
fn may_arrive(
    from: &Position,
    to: &Hotspot,
    distance: f64,
    model: &GlideModel,
    reserve_m: f64,
    point_ground: &mut HashMap<(u64, u64), Option<f64>>,
    terrain: &dyn Terrain,
) -> bool {
    if distance <= 0.0 {
        return true;
    }
    let bearing = bearing_deg(
        from.latitude_deg,
        from.longitude_deg,
        to.latitude_deg,
        to.longitude_deg,
    );
    // No ratio: the walk would give nothing either, and reads no ground for it.
    let Some(ratio) = ratio_towards(model, bearing) else {
        return false;
    };
    // `entry(..).or_insert_with`: the stored value, or read and store it the first time.
    let ground = *point_ground
        .entry((to.latitude_deg.to_bits(), to.longitude_deg.to_bits()))
        .or_insert_with(|| terrain.elevation_m(to.latitude_deg, to.longitude_deg));
    // `is_some_and`: false for `None`.
    ground.is_some_and(|ground| {
        from.altitude_m - distance / ratio - ground >= reserve_m - PRECHECK_SLACK_M
    })
}

/// Two points are the same if latitude and longitude are equal.
fn same_point(a: &Hotspot, b: &Hotspot) -> bool {
    a.latitude_deg == b.latitude_deg && a.longitude_deg == b.longitude_deg
}

fn contains(marks: &[Mark], h: &Hotspot) -> bool {
    marks
        .iter()
        .any(|m| m.latitude_deg == h.latitude_deg && m.longitude_deg == h.longitude_deg)
}

/// Notes `h` in `marks` from `since_s` on; if it is there already, the later time counts.
fn mark(marks: &mut Vec<Mark>, h: &Hotspot, since_s: f64) {
    match marks
        .iter_mut()
        .find(|m| m.latitude_deg == h.latitude_deg && m.longitude_deg == h.longitude_deg)
    {
        Some(m) => m.since_s = m.since_s.max(since_s),
        None => marks.push(Mark {
            latitude_deg: h.latitude_deg,
            longitude_deg: h.longitude_deg,
            since_s,
        }),
    }
}

/// Whether a period of `length_s` that began at `since_s` still runs at `now_s` (finite).
/// If time went backwards, the period starts again now, so it never lasts longer than
/// `length_s` after the jump. `&mut f64`: the function may change the caller's value.
fn still_running(since_s: &mut f64, now_s: f64, length_s: f64) -> bool {
    if now_s < *since_s {
        *since_s = now_s;
    }
    now_s - *since_s < length_s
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

    /// A wind model with this airspeed and sink, the air moving east at `east` m/s.
    fn measured_in_wind(airspeed: f64, sink: f64, east: f64) -> GlideModel {
        GlideModel::Wind {
            performance: Performance {
                airspeed_mps: airspeed,
                sink_mps: sink,
            },
            drift: Drift {
                east_mps: east,
                north_mps: 0.0,
            },
        }
    }

    #[test]
    fn a_measured_performance_never_reaches_farther_than_the_school_glider() {
        let school = measured_in_wind(DEFAULT_AIRSPEED_MPS, DEFAULT_SINK_MPS, 5.0);
        let fast = measured_in_wind(13.0, 1.2, 5.0);
        // Into the 5 m/s headwind (west): (10 - 5) / 1.2, not (13 - 5) / 1.2 = 6.7.
        near(ratio_towards(&fast, 270.0), 5.0 / 1.2);
        // Every other direction (downwind, across, in between): never above the school glider.
        for bearing in (0..360).step_by(15).map(f64::from) {
            let (f, s) = (
                ratio_towards(&fast, bearing),
                ratio_towards(&school, bearing),
            );
            assert!(f.unwrap() <= s.unwrap() + 1e-12, "{bearing}: {f:?} {s:?}");
        }
        // A worse glider stays worse: 8 m/s, sinking 2 m/s.
        let worse = measured_in_wind(8.0, 2.0, 5.0);
        near(ratio_towards(&worse, 270.0), 1.5);
        for bearing in (0..360).step_by(15).map(f64::from) {
            let (w, s) = (
                ratio_towards(&worse, bearing),
                ratio_towards(&school, bearing),
            );
            assert!(w.unwrap() < s.unwrap(), "{bearing}: {w:?} {s:?}");
        }
        // 11 m/s headwind: the school glider makes no headway, so nothing upwind is
        // reachable, even with a remembered 15 m/s.
        assert_eq!(
            ratio_towards(&measured_in_wind(15.0, 1.2, 11.0), 270.0),
            None
        );
        // Downwind it still goes (capped at 9).
        near(ratio_towards(&measured_in_wind(15.0, 1.2, 11.0), 90.0), 9.0);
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

    #[test]
    fn a_start_height_that_is_not_a_number_gives_nothing() {
        let from = Position {
            altitude_m: f64::NAN,
            ..start()
        };
        let m = wind_model(0.0, 0.0, 1.25);
        let ground = TestGround(|_| Some(1000.0));
        assert_eq!(
            arrival_height_m(&from, &point_north(4000.0), &m, &ground),
            None
        );
        // Also when the point is right at the start.
        assert_eq!(
            arrival_height_m(&from, &point_north(0.0), &m, &ground),
            None
        );
    }

    // ---- Choosing the shown point ----
    // Unless a test says otherwise: flat ground at 1000 m, no wind, glide ratio 8,
    // reserve 150 m, glider at 2000 m.

    /// Latitude and longitude `north` and `east` metres from the start (negative: south, west).
    fn offset(north: f64, east: f64) -> (f64, f64) {
        let (lat, lon) = destination(LAT, LON, if north < 0.0 { 180.0 } else { 0.0 }, north.abs());
        destination(lat, lon, if east < 0.0 { 270.0 } else { 90.0 }, east.abs())
    }

    fn spot(north: f64, east: f64) -> Hotspot {
        let (latitude_deg, longitude_deg) = offset(north, east);
        Hotspot {
            latitude_deg,
            longitude_deg,
            probability: 0.5,
        }
    }

    fn glider(north: f64, east: f64, altitude_m: f64) -> Position {
        let (latitude_deg, longitude_deg) = offset(north, east);
        Position {
            latitude_deg,
            longitude_deg,
            altitude_m,
        }
    }

    fn input(now_s: f64, position: Position, hotspots: &[Hotspot]) -> ChooserInput<'_> {
        ChooserInput {
            now_s,
            position,
            model: Some(wind_model(0.0, 0.0, 1.25)),
            reserve_m: 150.0,
            hotspots,
        }
    }

    fn flat() -> TestGround<impl Fn(f64) -> Option<f64> + Send + Sync> {
        TestGround(|_| Some(1000.0))
    }

    /// Chooses with a fresh chooser at 2000 m above the start.
    fn choose_once(hotspots: &[Hotspot]) -> Option<Chosen> {
        HotspotChooser::new().choose(&input(0.0, glider(0.0, 0.0, 2000.0), hotspots), &flat())
    }

    #[test]
    fn the_nearest_reachable_point_is_chosen() {
        let points = [spot(4000.0, 0.0), spot(-2000.0, 0.0), spot(0.0, 7000.0)];
        let chosen = choose_once(&points).expect("a point");
        assert_eq!(chosen.hotspot, points[1]);
        assert!((chosen.distance_m - 2000.0).abs() < 1.0, "{chosen:?}");
        assert!((chosen.arrival_height_m - 750.0).abs() < 1.0, "{chosen:?}");
    }

    #[test]
    fn weak_far_near_and_unreachable_points_are_no_candidates() {
        let with_probability = |p: f64| Hotspot {
            probability: p,
            ..spot(2000.0, 0.0)
        };
        assert_eq!(choose_once(&[with_probability(0.14)]), None);
        assert!(choose_once(&[with_probability(0.15)]).is_some());

        assert_eq!(choose_once(&[spot(250.0, 0.0)]), None);
        // The limits themselves count; a millimetre inside against rounding in the distance.
        assert!(choose_once(&[spot(300.001, 0.0)]).is_some());

        // High enough to reach 15 km on flat ground: 4000 - 15000 / 8 - 1000 = 1125 m.
        let high = |hotspots: &[Hotspot]| {
            HotspotChooser::new().choose(&input(0.0, glider(0.0, 0.0, 4000.0), hotspots), &flat())
        };
        assert_eq!(high(&[spot(15_500.0, 0.0)]), None);
        assert!(high(&[spot(14_999.999, 0.0)]).is_some());

        // Point in 4 km: arrival = start height - 500 - 1000.
        let at_height = |altitude_m: f64| {
            HotspotChooser::new().choose(
                &input(0.0, glider(0.0, 0.0, altitude_m), &[spot(4000.0, 0.0)]),
                &flat(),
            )
        };
        assert_eq!(at_height(1649.0), None);
        // 150 m exactly, plus a millimetre against rounding in the distance.
        assert!(at_height(1650.001).is_some());
    }

    #[test]
    fn without_a_model_nothing_is_chosen() {
        let points = [spot(2000.0, 0.0)];
        let mut no_model = input(0.0, glider(0.0, 0.0, 2000.0), &points);
        no_model.model = None;
        assert_eq!(HotspotChooser::new().choose(&no_model, &flat()), None);
    }

    #[test]
    fn a_point_at_an_own_thermal_is_no_candidate() {
        let points = [spot(2000.0, 0.0)];
        let (lat, lon) = offset(2000.0, 400.0);
        let mut chooser = HotspotChooser::new();
        chooser.note_own_thermal(lat, lon);
        let start = input(0.0, glider(0.0, 0.0, 2000.0), &points);
        assert_eq!(chooser.choose(&start, &flat()), None);

        let (lat, lon) = offset(2000.0, 600.0);
        let mut chooser = HotspotChooser::new();
        chooser.note_own_thermal(lat, lon);
        assert!(chooser.choose(&start, &flat()).is_some());
    }

    #[test]
    fn the_shown_point_stays_until_another_is_20_percent_closer() {
        let a = spot(2000.0, 0.0);
        let b_near = spot(-1700.0, 0.0);
        let b_closer = spot(0.0, 1590.0);
        let here = glider(0.0, 0.0, 2000.0);
        let mut chooser = HotspotChooser::new();
        let shown = |c: Option<Chosen>| c.expect("a point").hotspot;

        assert_eq!(shown(chooser.choose(&input(0.0, here, &[a]), &flat())), a);
        assert_eq!(
            shown(chooser.choose(&input(1.0, here, &[a, b_near]), &flat())),
            a
        );
        // 20 % closer, but only 5 s after A appeared.
        assert_eq!(
            shown(chooser.choose(&input(5.0, here, &[a, b_closer]), &flat())),
            a
        );
        assert_eq!(
            shown(chooser.choose(&input(10.0, here, &[a, b_closer]), &flat())),
            b_closer
        );
    }

    #[test]
    fn two_points_at_about_the_same_distance_do_not_alternate() {
        let points = [spot(0.0, 2000.0), spot(0.0, -2000.0)];
        let mut chooser = HotspotChooser::new();
        let mut switches = 0;
        let mut last = None;
        for second in 0..60 {
            // 30 m east or west: one point 1.5 % closer, the other 1.5 % farther.
            let east = if second % 2 == 0 { 30.0 } else { -30.0 };
            let here = glider(0.0, east, 2000.0);
            let chosen = chooser
                .choose(&input(second as f64, here, &points), &flat())
                .expect("a point")
                .hotspot;
            if last.is_some_and(|l| l != chosen) {
                switches += 1;
            }
            last = Some(chosen);
        }
        assert!(switches <= 1, "{switches} switches");
    }

    #[test]
    fn a_point_below_the_reserve_goes_at_once_and_stays_out_for_30_s() {
        // Point in 4 km: arrival = height - 1500.
        let points = [spot(4000.0, 0.0)];
        let mut chooser = HotspotChooser::new();
        let mut at = |now_s: f64, altitude_m: f64| {
            chooser.choose(
                &input(now_s, glider(0.0, 0.0, altitude_m), &points),
                &flat(),
            )
        };
        assert!(at(0.0, 2000.0).is_some());
        assert_eq!(at(10.0, 1649.0), None);
        assert_eq!(at(30.0, 1700.0), None);
        assert_eq!(at(39.0, 1700.0), None);
        assert_eq!(at(40.0, 1700.0).expect("back").hotspot, points[0]);
    }

    #[test]
    fn when_the_shown_point_drops_out_the_next_takes_over_at_once() {
        // A in 2 km north on a hill of 1599 m, B in 3 km south on flat ground.
        let hill = TestGround(|n: f64| Some(if n > 1990.0 { 1599.0 } else { 1000.0 }));
        let (a, b, c) = (spot(2000.0, 0.0), spot(-3000.0, 0.0), spot(0.0, 2300.0));
        let mut chooser = HotspotChooser::new();
        let mut at = |now_s: f64, altitude_m: f64, points: &[Hotspot]| {
            chooser
                .choose(&input(now_s, glider(0.0, 0.0, altitude_m), points), &hill)
                .map(|c| c.hotspot)
        };
        // A arrives at 2000 - 250 - 1599 = 151 m.
        assert_eq!(at(0.0, 2000.0, &[a, b]), Some(a));
        // 1 s later A arrives at 141 m, below the reserve: B at once, the 10 s do not hold it back.
        assert_eq!(at(1.0, 1990.0, &[a, b]), Some(b));
        // B counts as just switched to: C (23 % closer) waits 10 s from B's start.
        assert_eq!(at(5.0, 1990.0, &[a, b, c]), Some(b));
        assert_eq!(at(11.0, 1990.0, &[a, b, c]), Some(c));
    }

    #[test]
    fn passing_a_point_within_300_m_ticks_it_off_for_10_minutes() {
        // At 3000 m both points are within reach from everywhere in this test.
        let points = [spot(2000.0, 0.0), spot(-6000.0, 0.0)];
        let mut chooser = HotspotChooser::new();
        let mut at = |now_s: f64, position: Position| {
            chooser
                .choose(&input(now_s, position, &points), &flat())
                .map(|c| c.hotspot)
        };
        assert_eq!(at(0.0, glider(0.0, 0.0, 3000.0)), Some(points[0]));
        // Fly past 350 m beside it: not ticked off, still the nearest.
        assert_eq!(at(100.0, glider(2000.0, 350.0, 3000.0)), Some(points[0]));
        assert_eq!(at(110.0, glider(0.0, 0.0, 3000.0)), Some(points[0]));
        // Fly past 250 m beside it: ticked off, also once far away again.
        assert_eq!(at(200.0, glider(2000.0, 250.0, 3000.0)), Some(points[1]));
        assert_eq!(at(210.0, glider(0.0, 0.0, 3000.0)), Some(points[1]));
        assert_eq!(at(799.0, glider(0.0, 0.0, 3000.0)), Some(points[1]));
        // 10 minutes after passing it counts again (and is 20 % closer than the other).
        assert_eq!(at(800.0, glider(0.0, 0.0, 3000.0)), Some(points[0]));
    }

    #[test]
    fn flying_past_a_point_at_200_m_does_not_turn_the_display_back() {
        // A in 2 km north, B in 5 km south; at 3000 m both stay within reach.
        let (a, b) = (spot(2000.0, 0.0), spot(-5000.0, 0.0));
        let points = [a, b];
        let mut chooser = HotspotChooser::new();
        let mut passed = false;
        // Fly north 200 m east of A at 100 m/s, then stay 2 km beyond it. A is within
        // 300 m from second 18 to 22, so it stays ticked off until second 622.
        for second in 0..622 {
            let north = (second as f64 * 100.0).min(4000.0);
            let here = glider(north, 200.0, 3000.0);
            let shown = chooser
                .choose(&input(second as f64, here, &points), &flat())
                .map(|c| c.hotspot);
            passed |= north >= 2000.0;
            if passed {
                assert_eq!(shown, Some(b), "second {second}");
            }
        }
    }

    #[test]
    fn hovering_about_300_m_from_a_point_does_not_alternate() {
        // Headwind, no progress: 300 m south of A, the distance jitters by ± 20 m.
        let (a, b) = (spot(2000.0, 0.0), spot(-5000.0, 0.0));
        let points = [a, b];
        let mut chooser = HotspotChooser::new();
        let mut changes = 0;
        let mut last = None;
        for second in 0..120 {
            let north = if second % 2 == 0 { 1680.0 } else { 1720.0 };
            let shown = chooser
                .choose(
                    &input(second as f64, glider(north, 0.0, 3000.0), &points),
                    &flat(),
                )
                .map(|c| c.hotspot);
            if second > 0 && shown != last {
                changes += 1;
            }
            last = shown;
        }
        assert!(changes <= 1, "{changes} changes");
    }

    #[test]
    fn a_shown_point_ticked_off_by_circling_is_replaced_at_once() {
        let (a, b) = (spot(2000.0, 0.0), spot(-3000.0, 0.0));
        let points = [a, b];
        let here = glider(0.0, 0.0, 2000.0);
        let mut chooser = HotspotChooser::new();
        let shown = |c: Option<Chosen>| c.map(|c| c.hotspot);
        assert_eq!(
            shown(chooser.choose(&input(0.0, here, &points), &flat())),
            Some(a)
        );
        let (lat, lon) = offset(2000.0, 250.0);
        chooser.note_circling(1.0, lat, lon);
        // Only 2 s after A appeared: B anyway, because A is no candidate any more.
        assert_eq!(
            shown(chooser.choose(&input(2.0, here, &points), &flat())),
            Some(b)
        );
    }

    #[test]
    fn a_short_gap_without_a_model_keeps_the_shown_point() {
        // B is only 5 % closer than A.
        let (a, b) = (spot(2000.0, 0.0), spot(-1900.0, 0.0));
        let here = glider(0.0, 0.0, 2000.0);
        let mut chooser = HotspotChooser::new();
        let shown = |c: Option<Chosen>| c.map(|c| c.hotspot);
        let without_model = |now_s: f64| {
            let mut i = input(now_s, here, &[]);
            i.model = None;
            i
        };
        assert_eq!(
            shown(chooser.choose(&input(0.0, here, &[a]), &flat())),
            Some(a)
        );
        assert_eq!(chooser.choose(&without_model(1.0), &flat()), None);
        assert_eq!(
            shown(chooser.choose(&input(2.0, here, &[a, b]), &flat())),
            Some(a)
        );
        // 40 s without a model: the next choice starts fresh with the nearest.
        for second in 3..43 {
            assert_eq!(chooser.choose(&without_model(second as f64), &flat()), None);
        }
        assert_eq!(
            shown(chooser.choose(&input(43.0, here, &[a, b]), &flat())),
            Some(b)
        );
    }

    #[test]
    fn circling_within_300_m_ticks_it_off() {
        let points = [spot(2000.0, 0.0)];
        let here = glider(0.0, 0.0, 2000.0);

        let (lat, lon) = offset(2000.0, 350.0);
        let mut chooser = HotspotChooser::new();
        chooser.note_circling(0.0, lat, lon);
        assert!(
            chooser
                .choose(&input(1.0, here, &points), &flat())
                .is_some()
        );

        let (lat, lon) = offset(2000.0, 250.0);
        let mut chooser = HotspotChooser::new();
        chooser.note_circling(0.0, lat, lon);
        assert_eq!(chooser.choose(&input(1.0, here, &points), &flat()), None);
        assert_eq!(chooser.choose(&input(599.0, here, &points), &flat()), None);
        assert!(
            chooser
                .choose(&input(600.0, here, &points), &flat())
                .is_some()
        );
    }

    #[test]
    fn reset_forgets_ticked_off_points_and_own_thermals() {
        let points = [spot(2000.0, 0.0), spot(-3000.0, 0.0)];
        let mut chooser = HotspotChooser::new();
        let (lat, lon) = offset(2000.0, 100.0);
        chooser.note_own_thermal(lat, lon);
        let (lat, lon) = offset(-3000.0, 100.0);
        chooser.note_circling(0.0, lat, lon);
        let here = glider(0.0, 0.0, 2000.0);
        assert_eq!(chooser.choose(&input(1.0, here, &points), &flat()), None);
        chooser.reset();
        let chosen = chooser.choose(&input(2.0, here, &points), &flat());
        assert_eq!(chosen.expect("a point").hotspot, points[0]);
    }

    #[test]
    fn non_finite_points_are_skipped() {
        let good = spot(3000.0, 0.0);
        let bad = [
            Hotspot {
                latitude_deg: f64::NAN,
                ..spot(1000.0, 0.0)
            },
            Hotspot {
                longitude_deg: f64::INFINITY,
                ..spot(1000.0, 0.0)
            },
            Hotspot {
                probability: f64::NAN,
                ..spot(1000.0, 0.0)
            },
        ];
        assert_eq!(choose_once(&bad), None);
        let mut all = bad.to_vec();
        all.push(good);
        assert_eq!(choose_once(&all).expect("a point").hotspot, good);
    }

    #[test]
    fn odd_time_and_position_do_not_panic() {
        let points = [spot(2000.0, 0.0)];
        let here = glider(0.0, 0.0, 2000.0);
        let mut chooser = HotspotChooser::new();
        assert!(
            chooser
                .choose(&input(100.0, here, &points), &flat())
                .is_some()
        );
        // Time stands still, jumps back, is not a number, jumps far ahead.
        for now_s in [100.0, 100.0, 5.0, f64::NAN, f64::INFINITY, 1e12] {
            let c = chooser.choose(&input(now_s, here, &points), &flat());
            if let Some(c) = c {
                assert!(c.distance_m.is_finite() && c.arrival_height_m.is_finite());
            }
        }
        // A position that is not a number gives nothing.
        let lost = Position {
            latitude_deg: f64::NAN,
            ..here
        };
        assert_eq!(
            chooser.choose(&input(1e12 + 1.0, lost, &points), &flat()),
            None
        );
        // A NaN circling or own thermal note does not tick anything off.
        chooser.note_circling(f64::NAN, f64::NAN, 0.0);
        chooser.note_own_thermal(f64::NAN, f64::NAN);
        assert!(
            chooser
                .choose(&input(1e12 + 2.0, here, &points), &flat())
                .is_some()
        );
    }

    // ---- The pre-check before the walk along the glide path ----

    /// Ground made from a function of metres north and east of (LAT, LON).
    struct Ground2D<F: Fn(f64, f64) -> Option<f64>>(F);

    impl<F: Fn(f64, f64) -> Option<f64> + Send + Sync> Terrain for Ground2D<F> {
        fn elevation_m(&self, lat_deg: f64, lon_deg: f64) -> Option<f64> {
            let north_m = (lat_deg - LAT).to_radians() * 6_371_000.0;
            let east_m = (lon_deg - LON).to_radians() * 6_371_000.0 * LAT.to_radians().cos();
            (self.0)(north_m, east_m)
        }
    }

    /// Counts the reads of the ground.
    struct Counting<T: Terrain> {
        inner: T,
        reads: std::sync::atomic::AtomicUsize,
    }

    impl<T: Terrain> Counting<T> {
        fn new(inner: T) -> Self {
            Counting {
                inner,
                reads: std::sync::atomic::AtomicUsize::new(0),
            }
        }

        fn reads(&self) -> usize {
            self.reads.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl<T: Terrain> Terrain for Counting<T> {
        fn elevation_m(&self, lat_deg: f64, lon_deg: f64) -> Option<f64> {
            self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.elevation_m(lat_deg, lon_deg)
        }
    }

    /// A valley 3 km wide running north at 1000 m, with ridges rising to 1900 m east and
    /// west of it, a hill north and a patch without known ground in the south-east.
    fn valley(north: f64, east: f64) -> Option<f64> {
        if north < -3000.0 && east > 2000.0 {
            return None;
        }
        let ridge = ((east.abs() - 1500.0) / 1000.0).clamp(0.0, 1.0) * 900.0;
        let hill = if (north - 4000.0).hypot(east) < 800.0 {
            300.0
        } else {
            0.0
        };
        Some(1000.0 + ridge + hill)
    }

    #[test]
    fn the_pre_check_changes_no_choice() {
        let mut points = Vec::new();
        for n in -6..=6 {
            for e in -6..=6 {
                // Off the grid a little, so the points do not line up with the glide.
                points.push(spot(
                    n as f64 * 900.0 + 37.0 * e as f64,
                    e as f64 * 700.0 - 23.0 * n as f64,
                ));
            }
        }
        let models = [
            wind_model(0.0, 0.0, 1.25),
            wind_model(4.0, 0.0, 1.2),
            wind_model(-3.0, 5.0, 1.6),
            GlideModel::Measured {
                ratio: 7.0,
                course_deg: 0.0,
            },
            GlideModel::Measured {
                ratio: 9.0,
                course_deg: 100.0,
            },
        ];
        let mut cases = 0;
        let mut shown = 0;
        let ground_fns: [fn(f64, f64) -> Option<f64>; 2] = [|_, _| Some(1000.0), valley];
        for ground in ground_fns {
            let ground = Ground2D(ground);
            for altitude in [1100.0, 1300.0, 1500.0, 1800.0, 2200.0, 2600.0] {
                for model in models {
                    for reserve_m in [100.0, 150.0, 300.0] {
                        let mut with = HotspotChooser::new();
                        let mut without = HotspotChooser::new();
                        without.no_precheck = true;
                        // A glide north, 40 m a second, sinking 5 m a second.
                        for step in 0..12 {
                            let input = ChooserInput {
                                now_s: step as f64,
                                position: glider(
                                    40.0 * step as f64,
                                    0.0,
                                    altitude - 5.0 * step as f64,
                                ),
                                model: Some(model),
                                reserve_m,
                                hotspots: &points,
                            };
                            let a = with.choose(&input, &ground);
                            let b = without.choose(&input, &ground);
                            assert_eq!(a, b, "{altitude} {model:?} {reserve_m} step {step}");
                            cases += 1;
                            shown += usize::from(a.is_some());
                        }
                    }
                }
            }
        }
        // Both outcomes occur often enough to mean something.
        assert!(
            shown > cases / 5 && shown < cases * 4 / 5,
            "{shown} of {cases}"
        );

        // Right at the reserve: 1300 m north at ratio 8 costs 162.5 m, so over flat ground
        // at 1687.5 m - delta the point is reached with 150 m + delta from 2000 m.
        let point = [spot(1300.0, 0.0)];
        for delta in [-1.5, -1.0, -0.5, -0.01, 0.0, 0.01, 0.5, 1.0, 1.5] {
            let ground = TestGround(move |_| Some(1687.5 - delta));
            let input = input(0.0, glider(0.0, 0.0, 2000.0), &point);
            let mut without = HotspotChooser::new();
            without.no_precheck = true;
            let expected = without.choose(&input, &ground);
            if delta.abs() >= 0.5 {
                assert_eq!(expected.is_some(), delta > 0.0, "{delta}");
            }
            assert_eq!(HotspotChooser::new().choose(&input, &ground), expected);
        }
    }

    #[test]
    fn the_pre_check_reads_the_ground_once_per_unreachable_point() {
        // Mid-valley at 1500 m, the points on the ridges (1900 m): none in reach.
        let mut points = Vec::new();
        for n in -4..=4 {
            points.push(spot(n as f64 * 1000.0, 3000.0));
            points.push(spot(n as f64 * 1000.0, -3000.0));
        }
        let here = glider(0.0, 0.0, 1500.0);
        let ground = Counting::new(Ground2D(valley));
        let mut chooser = HotspotChooser::new();
        assert_eq!(chooser.choose(&input(0.0, here, &points), &ground), None);
        assert_eq!(ground.reads(), points.len());
        // The ground at the points is known now: the next choices read nothing.
        assert_eq!(chooser.choose(&input(1.0, here, &points), &ground), None);
        assert_eq!(chooser.choose(&input(2.0, here, &points), &ground), None);
        assert_eq!(ground.reads(), points.len());

        // Without the pre-check every path is walked, every second.
        let ground = Counting::new(Ground2D(valley));
        let mut walking = HotspotChooser::new();
        walking.no_precheck = true;
        assert_eq!(walking.choose(&input(0.0, here, &points), &ground), None);
        assert!(ground.reads() > 20 * points.len(), "{}", ground.reads());

        // Other ground, all at 1000 m, and the glider higher: in reach, but only once the
        // remembered heights of the ridges are forgotten.
        let lower = Ground2D(|_, _| Some(1000.0));
        let higher = glider(0.0, 0.0, 2000.0);
        let mut stale = chooser.clone();
        assert_eq!(stale.choose(&input(3.0, higher, &points), &lower), None);
        chooser.forget_ground();
        assert!(
            chooser
                .choose(&input(3.0, higher, &points), &lower)
                .is_some()
        );
    }
}
