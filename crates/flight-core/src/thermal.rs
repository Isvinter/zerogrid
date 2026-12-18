//! Thermal assistant: recognises circling from the course over ground, draws the picture of
//! the last circle (one dot per GPS fix with its climb rate) and advises where to shift the
//! circle: towards the climb-weighted centre of the dots.
//!
//! The assistant keeps its own, more lenient circling state than the wind estimate in
//! [`crate::wind`]: straightening for a few seconds to shift the circle is exactly what it
//! asks for, so short pauses in turning do not end the circling.
//!
//! All places are computed in local metres around the newest fix (flat earth, fine for the
//! few hundred metres of a circle) and moved with the drift of the air into the air-mass
//! frame of the newest fix: a thermal drifts with the wind, so a dot measured 20 s ago lies
//! 20 s · wind further downwind now. Without a drift from the wind estimate the assistant
//! takes it from its own full circle: what the glider moved over ground during the last
//! 360° (see `compute`).

use std::collections::VecDeque;

use crate::geo;
use crate::wind::WindEstimate;

/// Turn rate (degrees per second) a fix needs to count as turning; weaker fixes are a pause.
const MIN_TURN_RATE_DEG_S: f64 = 4.0;
/// Course change (degrees, one direction, strong fixes only) from which the turn counts as
/// circling and the picture appears.
const CIRCLING_DEG: f64 = 270.0;
/// Longest pause in turning (seconds) that keeps the circling alive. Long enough to
/// straighten and shift the circle, short enough that leaving the thermal ends it soon.
const MAX_PAUSE_S: f64 = 8.0;
/// Time (seconds) between two fixes with a course above which the course change between
/// them is unknown: a gap. While a gap lies in the last 360° there is no advice.
const MAX_GAP_S: f64 = 3.0;
/// Strong turning (degrees) against the circling direction that ends the circling. Less is
/// just jiggling (correcting a gust) and does not end anything.
const RETURN_DEG: f64 = 60.0;
/// Course change (degrees, either direction) that brings back the circling while the
/// picture is held after circling, as a provisional turn (see [`Turn::provisional`]). Same
/// value as `TURNING_DEG` in `wind.rs`: the course of a glider circling in strong wind
/// still swings by more than this.
const RESUME_DEG: f64 = 60.0;
/// Longest window (seconds) for the last circle; slower turns never make a full circle.
const MAX_CIRCLE_S: f64 = 60.0;
/// Smallest difference (m/s) between the strongest and the weakest climb of a circle that
/// gives an advice; below it the circle is "centred" (the lift is about the same all round).
const MIN_CLIMB_SPREAD_MPS: f64 = 0.5;
/// Smallest shift as a share of the circle radius that gives an advice; below it the circle
/// is "centred".
const MIN_SHIFT_RATIO: f64 = 0.15;
/// Largest accepted climb lag (seconds); a bigger value is clamped. Keeps the buffer of
/// fixes bounded whatever the caller passes.
const MAX_CLIMB_LAG_S: f64 = 10.0;
/// Tolerance (degrees) when comparing summed course changes with 270° or 360°: sums of
/// floating point numbers are not exact (20 · 18° may come out as 359.999999…).
const EPS_DEG: f64 = 1e-6;
/// Fastest drift (m/s) the assistant believes when it takes the drift from its own window
/// (no drift given). Faster means the window is broken (a jump of the GPS, a circle that
/// was none): no advice. The strongest winds a paraglider circles in are far below.
const MAX_OWN_DRIFT_MPS: f64 = 25.0;

/// One GPS fix with the vario's climb rate at that moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalSample {
    pub time_s: f64,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
    pub climb_rate_mps: f64,
    /// `None` if the fix has no speed or course; such a fix only marks time.
    pub ground_speed_mps: Option<f64>,
    pub course_deg: Option<f64>,
}

/// Where the air moves to, in m/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    pub east_mps: f64,
    pub north_mps: f64,
}

impl From<WindEstimate> for Drift {
    /// The wind estimate says where the wind comes *from*; the air moves the other way.
    fn from(wind: WindEstimate) -> Self {
        let from = wind.from_deg.to_radians();
        Drift {
            east_mps: -wind.speed_mps * from.sin(),
            north_mps: -wind.speed_mps * from.cos(),
        }
    }
}

/// What the assistant advises.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Advice {
    /// No advice: no full circle yet, a GPS gap in it, or the picture is held.
    None,
    /// The lift is about the same all round: stay on the circle.
    Centred,
    /// Shift the circle this way: from the circle's centre to the climb-weighted centre.
    /// Only the direction is reliable, not the distance.
    Shift { east_m: f64, north_m: f64 },
}

/// One dot of the picture: where a climb rate was measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub east_m: f64,
    pub north_m: f64,
    pub climb_rate_mps: f64,
}

/// The picture of the last circle. All metres are relative to the circle's centre
/// (mean of the dots), in the air-mass frame of the newest sample.
#[derive(Debug, Clone, PartialEq)]
pub struct CircleView {
    /// `false` during the hold time after circling: frozen dots, no advice.
    pub circling: bool,
    /// Direction of flight through the air (ground velocity minus drift; the course
    /// over ground without a drift), degrees. "Up" in the picture.
    pub heading_deg: f64,
    /// Mean distance of the dots from the centre; 0 with fewer than 2 dots.
    pub radius_m: f64,
    pub dots: Vec<Dot>,
    pub own_east_m: f64,
    pub own_north_m: f64,
    pub advice: Advice,
    /// Mean climb of the last full circle; `None` without one.
    pub mean_climb_mps: Option<f64>,
}

/// A full circle that has just been completed, for the memory of thermals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircleSummary {
    pub time_s: f64,
    /// Climb-weighted centre of the circle at `time_s`.
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
    pub mean_climb_mps: f64,
}

/// Recognises circling and keeps the picture of the last circle.
///
/// Fed with one [`ThermalSample`] per GPS fix (and the drift of the air, if known); asked
/// for the picture with [`ThermalAssistant::view`].
#[derive(Debug, Clone)]
pub struct ThermalAssistant {
    view_hold_s: f64,
    climb_lag_s: f64,
    /// Time of the last accepted sample (with or without course).
    last_time_s: Option<f64>,
    /// Time and course of the last accepted sample with a course.
    last_course: Option<(f64, f64)>,
    /// Fixes with a course of the last minute (plus the climb lag), oldest first.
    /// `VecDeque` is a queue that can add at the back and drop at the front cheaply.
    fixes: VecDeque<Fix>,
    /// The turn in progress, if any.
    turn: Option<Turn>,
    /// Whether the turn in progress counts as circling (a full circling, not a provisional
    /// turn: see [`Turn::provisional`]).
    circling: bool,
    /// The picture computed at the newest fix while circling.
    picture: Option<Picture>,
    /// The frozen picture during the hold time after circling.
    hold: Option<Hold>,
}

/// A fix with a course, as kept for the window of the last circle.
#[derive(Debug, Clone, Copy)]
struct Fix {
    time_s: f64,
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_m: f64,
    climb_rate_mps: f64,
    /// Signed course change since the previous fix (positive right); 0 after a gap.
    turn_deg: f64,
    /// More than [`MAX_GAP_S`] passed since the previous fix with a course.
    after_gap: bool,
}

/// A turn in progress: course changes of strong fixes, measured in its direction.
#[derive(Debug, Clone, Copy)]
struct Turn {
    /// +1.0 for right turns, -1.0 for left turns.
    sign: f64,
    /// Net course change of the strong fixes in the turn's direction (turning back
    /// subtracts, so jiggling to and fro adds up to nothing).
    net_deg: f64,
    /// Largest `net_deg` so far; `peak_deg - net_deg` is how far the glider turned back.
    peak_deg: f64,
    /// Time of the fix the turn started from; the window of the last circle never reaches
    /// further back, so a resumed circling does not reuse the old circle.
    start_s: f64,
    /// Time of the last fix that turned further than ever before in this turn.
    last_progress_s: f64,
    /// Net course change at which the next [`CircleSummary`] is due.
    next_summary_deg: f64,
    /// A turn of at least [`RESUME_DEG`] begun during the hold (also the counter-turn of a
    /// reversal): it counts as circling, so the assist line does not flicker, but shows the
    /// frozen picture of the hold without advice until it has turned [`CIRCLING_DEG`].
    /// Ending before that, it leaves no trace: the hold goes on with its own end time and
    /// is never started or extended by it. So S-turns or soaring after a circle cannot
    /// keep the picture up.
    provisional: bool,
}

/// The view plus where its centre was, to place the own position while it is frozen.
#[derive(Debug, Clone)]
struct Picture {
    view: CircleView,
    centre_latitude_deg: f64,
    centre_longitude_deg: f64,
    time_s: f64,
    /// The drift the picture was drawn with (given, or taken from the window).
    drift: Option<Drift>,
}

/// The picture held after circling ended.
#[derive(Debug, Clone)]
struct Hold {
    picture: Picture,
    /// When the circling ended; the hold time counts from here.
    ended_s: f64,
}

impl ThermalAssistant {
    /// `view_hold_s`: how long the picture stays after circling ended.
    pub fn new(view_hold_s: f64) -> Self {
        Self {
            view_hold_s: view_hold_s.max(0.0),
            climb_lag_s: 0.0,
            last_time_s: None,
            last_course: None,
            fixes: VecDeque::new(),
            turn: None,
            circling: false,
            picture: None,
            hold: None,
        }
    }

    pub fn set_view_hold(&mut self, view_hold_s: f64) {
        self.view_hold_s = view_hold_s.max(0.0);
    }

    /// Delay of the climb rate behind the position in seconds (filter and damping).
    pub fn set_climb_lag(&mut self, lag_s: f64) {
        // `clamp` keeps the value in 0..=MAX_CLIMB_LAG_S; NaN becomes 0.
        self.climb_lag_s = if lag_s.is_finite() {
            lag_s.clamp(0.0, MAX_CLIMB_LAG_S)
        } else {
            0.0
        };
    }

    /// Feeds one fix. Returns a summary each time the turn passes another 360°.
    pub fn push(&mut self, sample: ThermalSample, drift: Option<Drift>) -> Option<CircleSummary> {
        let t = sample.time_s;
        // `is_some_and` is true if there is a value and the closure says yes to it.
        if !t.is_finite() || self.last_time_s.is_some_and(|last| t <= last) {
            return None;
        }
        self.last_time_s = Some(t);
        // A drift with NaN in it would spoil every dot; treat it as unknown.
        let drift = drift.filter(|d| d.east_mps.is_finite() && d.north_mps.is_finite());

        let valid = [
            sample.latitude_deg,
            sample.longitude_deg,
            sample.altitude_m,
            sample.climb_rate_mps,
        ]
        .iter()
        .all(|v| v.is_finite());
        let motion = match (sample.ground_speed_mps, sample.course_deg) {
            (Some(speed), Some(course)) if valid && speed.is_finite() && course.is_finite() => {
                Some((speed, course))
            }
            _ => None,
        };
        // `let … else`: take the value out of the `Some`, or run the `else` block, which
        // must leave the function.
        let Some((speed, course)) = motion else {
            self.mark_time(t);
            return None;
        };

        // Course change since the previous fix with a course. `Option::replace` stores the
        // new value and hands back the old one.
        let (turn_deg, after_gap, rate) = match self.last_course.replace((t, course)) {
            Some((prev_t, _)) if t - prev_t > MAX_GAP_S => (0.0, true, 0.0),
            Some((prev_t, prev_course)) => {
                let diff = wrap_deg(course - prev_course);
                (diff, false, diff / (t - prev_t))
            }
            None => (0.0, false, 0.0),
        };
        let previous_s = self.fixes.back().map_or(t, |f| f.time_s);
        self.fixes.push_back(Fix {
            time_s: t,
            latitude_deg: sample.latitude_deg,
            longitude_deg: sample.longitude_deg,
            altitude_m: sample.altitude_m,
            climb_rate_mps: sample.climb_rate_mps,
            turn_deg,
            after_gap,
        });
        self.trim(t);

        self.end_turn_after_pause(t);
        if !after_gap && rate.abs() >= MIN_TURN_RATE_DEG_S {
            self.strong_turn(t, previous_s, turn_deg);
        }
        // Before the turn is looked at: a hold whose time is over cannot take a new
        // provisional turn.
        self.expire_hold(t);
        // `as_mut` borrows the turn inside the `Option` for changing it in place.
        if let Some(turn) = self.turn.as_mut()
            && !self.circling
        {
            if turn.net_deg >= CIRCLING_DEG - EPS_DEG {
                // A real circle (also a provisional turn that got this far): the picture
                // is the new window from now on.
                turn.provisional = false;
                self.circling = true;
                self.hold = None;
            } else if self.hold.is_some() && turn.net_deg >= RESUME_DEG - EPS_DEG {
                // During the hold a shorter turn already counts, provisionally.
                turn.provisional = true;
            }
        }

        if self.circling {
            let (picture, summary) = self.compute(speed, course, drift);
            self.picture = Some(picture);
            return summary;
        }
        if let Some(hold) = self.hold.as_mut() {
            // Without a drift given, the one the held picture was drawn with.
            let drift = drift.or(hold.picture.drift);
            let heading_deg = heading_deg(speed, course, drift);
            hold.update_own(self.fixes.back().unwrap(), heading_deg, drift);
        }
        None
    }

    /// `true` while circling, also during a provisional turn (not during the hold time).
    pub fn is_circling(&self) -> bool {
        self.circling || self.is_provisional()
    }

    /// The picture, or `None` while it is not shown. During a provisional turn it is the
    /// frozen picture of the hold, marked as circling, without advice and mean climb.
    pub fn view(&self) -> Option<CircleView> {
        if self.circling {
            self.picture.as_ref().map(|p| p.view.clone())
        } else if self.is_provisional() {
            self.hold.as_ref().map(|h| CircleView {
                circling: true,
                advice: Advice::None,
                mean_climb_mps: None,
                ..h.picture.view.clone()
            })
        } else {
            self.hold.as_ref().map(|h| h.picture.view.clone())
        }
    }

    /// How long the picture stays after circling ended (seconds).
    pub fn view_hold_s(&self) -> f64 {
        self.view_hold_s
    }

    /// A provisional turn is in progress (see [`Turn::provisional`]).
    fn is_provisional(&self) -> bool {
        self.turn.is_some_and(|turn| turn.provisional)
    }

    /// Forgets everything (takeoff, landing, switched off).
    pub fn reset(&mut self) {
        // Keeps the two settings, drops everything learnt from the fixes. `..Self::new(..)`
        // (struct update syntax) takes every field not named before it from a new value.
        *self = Self {
            climb_lag_s: self.climb_lag_s,
            ..Self::new(self.view_hold_s)
        };
    }

    /// A fix without course: it only moves the time on (pause, hold, gap).
    fn mark_time(&mut self, t: f64) {
        let gap = self
            .last_course
            .is_some_and(|(course_s, _)| t - course_s > MAX_GAP_S);
        // `if a && let Some(x) = …` (a let chain): runs only if `gap` is true and there is
        // a picture, which is then available as `picture`.
        if gap && let Some(picture) = self.picture.as_mut() {
            // The next fix with a course will carry the gap into the window; until then
            // the advice of the last picture no longer holds either.
            picture.view.advice = Advice::None;
        }
        self.end_turn_after_pause(t);
        self.expire_hold(t);
    }

    /// Drops fixes that neither the window (60 s) nor the climb lag can reach any more.
    fn trim(&mut self, now_s: f64) {
        let cutoff = now_s - MAX_CIRCLE_S - self.climb_lag_s;
        while self.fixes.len() > 1 && self.fixes[1].time_s <= cutoff {
            self.fixes.pop_front();
        }
    }

    /// Ends the turn when it has not turned further for longer than [`MAX_PAUSE_S`].
    fn end_turn_after_pause(&mut self, t: f64) {
        if self
            .turn
            .is_some_and(|turn| t - turn.last_progress_s > MAX_PAUSE_S)
        {
            self.end_turn(t);
        }
    }

    /// A fix turning at least [`MIN_TURN_RATE_DEG_S`]: continues the turn, starts one, or
    /// (turned back far enough) ends it and starts one the other way.
    fn strong_turn(&mut self, t: f64, previous_s: f64, diff: f64) {
        let Some(turn) = self.turn.as_mut() else {
            self.turn = Some(Turn::new(diff.signum(), diff.abs(), previous_s, t));
            return;
        };
        turn.net_deg += diff * turn.sign;
        if turn.net_deg > turn.peak_deg {
            turn.peak_deg = turn.net_deg;
            turn.last_progress_s = t;
        }
        let back_deg = turn.peak_deg - turn.net_deg;
        if back_deg >= RETURN_DEG - EPS_DEG {
            // The turn back is a turn of its own in the other direction: it starts at the
            // fix where the old turn had turned furthest and already has `back_deg` behind
            // it. Ending a circling turn starts the hold, and the hold's shorter threshold
            // (RESUME_DEG, in `push`) makes the new turn a provisional circling at once:
            // no flicker in the assist line, the frozen picture, no advice until it has
            // turned 270°. Ending a provisional turn changes nothing about the hold.
            let start_s = turn.last_progress_s;
            self.end_turn(t);
            self.turn = Some(Turn::new(diff.signum(), back_deg, start_s, t));
        }
    }

    /// Ends the turn; if it was circling, the picture is frozen for the hold time. A
    /// provisional turn ends without a trace: the hold it interrupted goes on unchanged
    /// (and `expire_hold` drops it at once if its time is over).
    fn end_turn(&mut self, t: f64) {
        self.turn = None;
        if self.circling {
            self.circling = false;
            self.hold = self.picture.take().map(|mut picture| {
                picture.view.circling = false;
                picture.view.advice = Advice::None;
                Hold {
                    picture,
                    ended_s: t,
                }
            });
        }
    }

    /// Drops the hold once its time is over, unless a provisional turn still shows its
    /// picture: then the hold ends with that turn.
    fn expire_hold(&mut self, t: f64) {
        if self.is_provisional() {
            return;
        }
        if self
            .hold
            .as_ref()
            .is_some_and(|h| t - h.ended_s > self.view_hold_s)
        {
            self.hold = None;
        }
    }

    /// The picture at the newest fix (with its course `course_deg` and speed `speed_mps`),
    /// and a summary if another full circle is complete. `given` is the drift from outside
    /// (the wind estimate); without it the drift is taken from the window itself.
    fn compute(
        &mut self,
        speed_mps: f64,
        course_deg: f64,
        given: Option<Drift>,
    ) -> (Picture, Option<CircleSummary>) {
        // `circling` is only true while there is a turn and a fix.
        let turn = self.turn.expect("circling without a turn");
        let newest = *self.fixes.back().expect("circling without a fix");
        let now = newest.time_s;

        // Window: back from the newest fix until the course change reaches 360°, at most
        // 60 s and not before the turn started. The fix that would complete 360° is left
        // out, so the dots cover the circle once and none twice. `full_at` keeps where the
        // 360° were reached: between fix `j - 1` and fix `j`, `over_deg` beyond 360°.
        let n = self.fixes.len();
        let mut first = n - 1;
        let mut turned = 0.0;
        let mut full_at = None;
        let mut gap = false;
        for j in (1..n).rev() {
            let step = self.fixes[j].turn_deg * turn.sign;
            if turned + step >= 360.0 - EPS_DEG {
                full_at = Some((j, step, turned + step - 360.0));
                break;
            }
            let older = &self.fixes[j - 1];
            if now - older.time_s > MAX_CIRCLE_S || older.time_s < turn.start_s {
                break;
            }
            turned += step;
            gap |= self.fixes[j].after_gap;
            first = j - 1;
        }
        let full = full_at.is_some();

        // Places in local metres around the newest fix, in the air-mass frame of now.
        let (cos_lat, lat0, lon0) = (
            newest.latitude_deg.to_radians().cos(),
            newest.latitude_deg,
            newest.longitude_deg,
        );

        // Without a drift given, the window's own: a glider that has turned a full circle
        // through the air is back where it started in the air mass, so what it moved over
        // ground in that time is the drift. Only from a full window without a gap; a given
        // drift always wins. Faster than MAX_OWN_DRIFT_MPS, the window is broken.
        let mut broken = false;
        let own = match full_at {
            Some((j, step, over_deg)) if given.is_none() && !gap => {
                // The 360° point lies `over_deg / step` of the way from fix j - 1 to fix j
                // (read linearly; `step` is at least `over_deg`, so this is 0..=1).
                let (a, b) = (&self.fixes[j - 1], &self.fixes[j]);
                let k = if step > 0.0 { over_deg / step } else { 0.0 };
                let (north, east) = local_m(
                    a.latitude_deg + k * (b.latitude_deg - a.latitude_deg),
                    a.longitude_deg + k * (b.longitude_deg - a.longitude_deg),
                    lat0,
                    lon0,
                    cos_lat,
                );
                let seconds = now - (a.time_s + k * (b.time_s - a.time_s));
                // From there to the newest fix (the origin): minus its local metres.
                let drift = Drift {
                    east_mps: -east / seconds,
                    north_mps: -north / seconds,
                };
                let speed = drift.east_mps.hypot(drift.north_mps);
                if seconds > 0.0 && speed <= MAX_OWN_DRIFT_MPS {
                    Some(drift)
                } else {
                    broken = true;
                    None
                }
            }
            _ => None,
        };
        let drift = given.or(own);
        let heading_deg = heading_deg(speed_mps, course_deg, drift);
        let mut points: Vec<Dot> = Vec::with_capacity(n - first);
        for i in first..n {
            let fix = self.fixes[i];
            // The climb read at `fix.time_s` was flown `climb_lag_s` earlier.
            let then = fix.time_s - self.climb_lag_s;
            let (lat, lon) = self.position_at(then);
            let (mut north, mut east) = local_m(lat, lon, lat0, lon0, cos_lat);
            if let Some(d) = drift {
                // The air measured then has moved on with the wind since.
                north += d.north_mps * (now - then);
                east += d.east_mps * (now - then);
            }
            points.push(Dot {
                east_m: east,
                north_m: north,
                climb_rate_mps: fix.climb_rate_mps,
            });
        }

        let count = points.len() as f64;
        let centre_n = points.iter().map(|p| p.north_m).sum::<f64>() / count;
        let centre_e = points.iter().map(|p| p.east_m).sum::<f64>() / count;
        let dots: Vec<Dot> = points
            .iter()
            .map(|p| Dot {
                east_m: p.east_m - centre_e,
                north_m: p.north_m - centre_n,
                climb_rate_mps: p.climb_rate_mps,
            })
            .collect();
        let radius_m = if dots.len() >= 2 {
            dots.iter().map(|d| d.east_m.hypot(d.north_m)).sum::<f64>() / count
        } else {
            0.0
        };

        let min = dots
            .iter()
            .map(|d| d.climb_rate_mps)
            .fold(f64::INFINITY, f64::min);
        let max = dots
            .iter()
            .map(|d| d.climb_rate_mps)
            .fold(f64::NEG_INFINITY, f64::max);
        let mean_climb = dots.iter().map(|d| d.climb_rate_mps).sum::<f64>() / count;
        // Climb-weighted centre relative to the circle's centre: each dot weighs with its
        // climb above the weakest climb of the circle.
        let weight_sum: f64 = dots.iter().map(|d| d.climb_rate_mps - min).sum();
        let (shift_e, shift_n) = if weight_sum > 0.0 {
            (
                dots.iter()
                    .map(|d| (d.climb_rate_mps - min) * d.east_m)
                    .sum::<f64>()
                    / weight_sum,
                dots.iter()
                    .map(|d| (d.climb_rate_mps - min) * d.north_m)
                    .sum::<f64>()
                    / weight_sum,
            )
        } else {
            (0.0, 0.0)
        };

        // Radius 0 (all dots on one spot) has no circle to shift.
        let advice = if !full || gap || broken || dots.len() < 2 || radius_m <= 0.0 {
            Advice::None
        } else if max - min < MIN_CLIMB_SPREAD_MPS
            || shift_e.hypot(shift_n) < MIN_SHIFT_RATIO * radius_m
        {
            Advice::Centred
        } else {
            Advice::Shift {
                east_m: shift_e,
                north_m: shift_n,
            }
        };

        let (centre_lat, centre_lon) = geo::offset_position(lat0, lon0, centre_n, centre_e);
        let picture = Picture {
            view: CircleView {
                circling: true,
                heading_deg,
                radius_m,
                dots,
                // The newest fix is the origin of the local metres.
                own_east_m: -centre_e,
                own_north_m: -centre_n,
                advice,
                // `then_some` gives `Some(mean_climb)` if `full` is true, else `None`.
                mean_climb_mps: full.then_some(mean_climb),
            },
            centre_latitude_deg: centre_lat,
            centre_longitude_deg: centre_lon,
            time_s: now,
            drift,
        };

        let summary = if full && turn.net_deg >= turn.next_summary_deg - EPS_DEG {
            if let Some(t) = self.turn.as_mut() {
                t.next_summary_deg += 360.0;
            }
            let (lat, lon) =
                geo::offset_position(lat0, lon0, centre_n + shift_n, centre_e + shift_e);
            Some(CircleSummary {
                time_s: now,
                latitude_deg: lat,
                longitude_deg: lon,
                altitude_m: newest.altitude_m,
                mean_climb_mps: mean_climb,
            })
        } else {
            None
        };
        (picture, summary)
    }

    /// Position at time `t_s`, read linearly between the kept fixes (clamped to the oldest
    /// and the newest one).
    fn position_at(&self, t_s: f64) -> (f64, f64) {
        // `position` finds the index of the first fix at or after `t_s`.
        match self.fixes.iter().position(|f| f.time_s >= t_s) {
            None => {
                let last = self.fixes.back().expect("at least one fix");
                (last.latitude_deg, last.longitude_deg)
            }
            Some(0) => (self.fixes[0].latitude_deg, self.fixes[0].longitude_deg),
            Some(i) => {
                let (a, b) = (&self.fixes[i - 1], &self.fixes[i]);
                let k = (t_s - a.time_s) / (b.time_s - a.time_s);
                (
                    a.latitude_deg + k * (b.latitude_deg - a.latitude_deg),
                    a.longitude_deg + k * (b.longitude_deg - a.longitude_deg),
                )
            }
        }
    }
}

impl Turn {
    fn new(sign: f64, net_deg: f64, start_s: f64, now_s: f64) -> Self {
        Turn {
            sign,
            net_deg,
            peak_deg: net_deg,
            start_s,
            last_progress_s: now_s,
            next_summary_deg: 360.0,
            provisional: false,
        }
    }
}

impl Hold {
    /// The frozen dots stay; the own position and the heading follow the glider. The
    /// frozen centre drifts on with the air.
    fn update_own(&mut self, newest: &Fix, heading_deg: f64, drift: Option<Drift>) {
        let p = &mut self.picture;
        let (mut north, mut east) = local_m(
            newest.latitude_deg,
            newest.longitude_deg,
            p.centre_latitude_deg,
            p.centre_longitude_deg,
            p.centre_latitude_deg.to_radians().cos(),
        );
        if let Some(d) = drift {
            let age = newest.time_s - p.time_s;
            north -= d.north_mps * age;
            east -= d.east_mps * age;
        }
        p.view.own_north_m = north;
        p.view.own_east_m = east;
        p.view.heading_deg = heading_deg;
    }
}

/// Direction of flight through the air: ground velocity minus drift; the course over
/// ground without a drift (or when the airspeed comes out as nearly zero).
fn heading_deg(speed_mps: f64, course_deg: f64, drift: Option<Drift>) -> f64 {
    if let Some(d) = drift {
        let c = course_deg.to_radians();
        let east = speed_mps * c.sin() - d.east_mps;
        let north = speed_mps * c.cos() - d.north_mps;
        if east.hypot(north) > 0.1 {
            return east.atan2(north).to_degrees().rem_euclid(360.0);
        }
    }
    course_deg.rem_euclid(360.0)
}

/// Local metres `(north, east)` of a position relative to a reference position (flat
/// earth; `cos_lat` is the cosine of the reference latitude).
fn local_m(lat: f64, lon: f64, ref_lat: f64, ref_lon: f64, cos_lat: f64) -> (f64, f64) {
    (
        (lat - ref_lat).to_radians() * geo::EARTH_RADIUS_M,
        (lon - ref_lon).to_radians() * geo::EARTH_RADIUS_M * cos_lat,
    )
}

/// Wraps an angle difference into (-180°, 180°].
fn wrap_deg(d: f64) -> f64 {
    let w = d.rem_euclid(360.0);
    if w > 180.0 { w - 360.0 } else { w }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Start of every test path.
    const BASE_LAT: f64 = 47.0;
    const BASE_LON: f64 = 11.0;
    /// Airspeed of the test glider in m/s.
    const AIRSPEED: f64 = 8.0;
    /// Width (standard deviation) of the test thermal in metres.
    const CORE_SIGMA_M: f64 = 50.0;
    /// Core of the test thermal in the air-mass frame, peak 3 m/s, radius 50 m, on top of -1 m/s.
    const CORE: (f64, f64) = (0.0, 45.46); // (north, east): 20 m east of the first circle's centre

    /// Radius of a circle flown at 18°/s: 8 m/s / (18° in radians per second) = 25.46 m.
    fn radius_18() -> f64 {
        AIRSPEED / 18f64.to_radians()
    }

    /// A flight path in the air-mass frame. The fixes it hands out are on the ground: air
    /// position plus wind · time.
    struct Path {
        time_s: f64,
        north_m: f64,
        east_m: f64,
        heading_deg: f64,
        altitude_m: f64,
        out: Vec<ThermalSample>,
        /// Wind towards (east, north) in m/s.
        wind: (f64, f64),
        /// Core of the thermal (north, east) in the air-mass frame and its peak in m/s.
        core: (f64, f64),
        peak_mps: f64,
        /// The climb handed out at a fix is the true one of `lag_s` seconds ago.
        lag_s: f64,
        /// Turn rate of the last `fly`, kept through a `gap`.
        rate_deg_s: f64,
        /// Air position (time, north, east) after every whole second, from the start.
        history: Vec<(f64, f64, f64)>,
    }

    impl Path {
        fn new(wind_from_deg: f64, wind_mps: f64) -> Self {
            let from = wind_from_deg.to_radians();
            Path {
                time_s: 0.0,
                north_m: 0.0,
                east_m: 0.0,
                heading_deg: 0.0,
                altitude_m: 1000.0,
                out: Vec::new(),
                wind: (-wind_mps * from.sin(), -wind_mps * from.cos()),
                core: CORE,
                peak_mps: 3.0,
                lag_s: 0.0,
                rate_deg_s: 0.0,
                history: vec![(0.0, 0.0, 0.0)],
            }
        }

        fn true_climb(&self, north_m: f64, east_m: f64) -> f64 {
            let d2 = (north_m - self.core.0).powi(2) + (east_m - self.core.1).powi(2);
            -1.0 + self.peak_mps * (-d2 / (2.0 * CORE_SIGMA_M * CORE_SIGMA_M)).exp()
        }

        /// One second along an exact arc (or a straight line).
        fn step(&mut self, rate_deg_s: f64) {
            let h0 = self.heading_deg.to_radians();
            let h1 = (self.heading_deg + rate_deg_s).to_radians();
            if rate_deg_s == 0.0 {
                self.east_m += AIRSPEED * h0.sin();
                self.north_m += AIRSPEED * h0.cos();
            } else {
                // Integral of the velocity (sin h, cos h) · v over the arc, R = v / ω.
                let r = AIRSPEED / rate_deg_s.to_radians();
                self.east_m += r * (h0.cos() - h1.cos());
                self.north_m += r * (h1.sin() - h0.sin());
            }
            self.heading_deg += rate_deg_s;
            self.time_s += 1.0;
            self.altitude_m += self.true_climb(self.north_m, self.east_m);
            self.history.push((self.time_s, self.north_m, self.east_m));
        }

        fn emit(&mut self) {
            let t = self.time_s;
            let (we, wn) = self.wind;
            let (lat, lon) = geo::offset_position(
                BASE_LAT,
                BASE_LON,
                self.north_m + wn * t,
                self.east_m + we * t,
            );
            let h = self.heading_deg.to_radians();
            let ve = AIRSPEED * h.sin() + we;
            let vn = AIRSPEED * h.cos() + wn;
            let then = t - self.lag_s;
            let &(_, n, e) = self
                .history
                .iter()
                .find(|(ht, _, _)| (ht - then).abs() < 1e-6)
                .unwrap_or(&self.history[0]);
            self.out.push(ThermalSample {
                time_s: t,
                latitude_deg: lat,
                longitude_deg: lon,
                altitude_m: self.altitude_m,
                climb_rate_mps: self.true_climb(n, e),
                ground_speed_mps: Some(ve.hypot(vn)),
                course_deg: Some(ve.atan2(vn).to_degrees().rem_euclid(360.0)),
            });
        }

        /// Flies `seconds` at 8 m/s turning `rate_deg_s` (positive right), one fix per second.
        /// The climb rate handed out is the true one of `lag_s` seconds ago. The first call
        /// (and the first after a gap) also hands out the fix at the start time.
        fn fly(&mut self, seconds: f64, rate_deg_s: f64) -> &mut Self {
            if self.out.last().is_none_or(|s| s.time_s < self.time_s) {
                self.emit();
            }
            self.rate_deg_s = rate_deg_s;
            for _ in 0..seconds as usize {
                self.step(rate_deg_s);
                self.emit();
            }
            self
        }

        /// Skips `seconds` without fixes; the glider keeps turning as before.
        fn gap(&mut self, seconds: f64) -> &mut Self {
            for _ in 0..seconds as usize {
                self.step(self.rate_deg_s);
            }
            self
        }
    }

    fn feed(
        assistant: &mut ThermalAssistant,
        samples: &[ThermalSample],
        drift: Option<Drift>,
    ) -> Vec<CircleSummary> {
        samples
            .iter()
            .filter_map(|s| assistant.push(*s, drift))
            .collect()
    }

    /// Bearing of the advised shift (0 = north, 90 = east); panics unless `Advice::Shift`.
    fn shift_bearing_deg(view: &CircleView) -> f64 {
        match view.advice {
            Advice::Shift { east_m, north_m } => {
                east_m.atan2(north_m).to_degrees().rem_euclid(360.0)
            }
            other => panic!("expected a shift, got {other:?}"),
        }
    }

    fn shift_length_m(view: &CircleView) -> f64 {
        match view.advice {
            Advice::Shift { east_m, north_m } => east_m.hypot(north_m),
            other => panic!("expected a shift, got {other:?}"),
        }
    }

    /// Smallest difference between two directions in degrees.
    fn angle_diff(a: f64, b: f64) -> f64 {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    }

    /// Local metres (north, east) of a position relative to the start of the test paths.
    fn local_m(lat: f64, lon: f64) -> (f64, f64) {
        let north = (lat - BASE_LAT).to_radians() * geo::EARTH_RADIUS_M;
        let east =
            (lon - BASE_LON).to_radians() * geo::EARTH_RADIUS_M * BASE_LAT.to_radians().cos();
        (north, east)
    }

    fn circling_view(a: &ThermalAssistant) -> CircleView {
        let view = a.view().expect("a view");
        assert!(view.circling, "{view:?}");
        view
    }

    #[test]
    fn no_view_before_270_degrees_and_a_view_from_there() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(30.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        for (i, sample) in path.out.iter().enumerate() {
            a.push(*sample, None);
            // The first fix has no course change; every further one turns 18°.
            let turned = i as f64 * 18.0;
            if turned < 270.0 {
                assert_eq!(a.view(), None, "fix {i}");
                assert!(!a.is_circling(), "fix {i}");
            } else if turned < 360.0 {
                let view = circling_view(&a);
                assert!(a.is_circling());
                assert_eq!(view.advice, Advice::None, "fix {i}");
                assert_eq!(view.mean_climb_mps, None, "fix {i}");
            }
        }
    }

    #[test]
    fn a_full_circle_beside_the_core_points_at_the_core() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        let view = circling_view(&a);
        let bearing = shift_bearing_deg(&view);
        assert!(angle_diff(bearing, 90.0) <= 20.0, "{bearing} {view:?}");
        assert!(shift_length_m(&view) <= view.radius_m, "{view:?}");
        assert!((view.radius_m - radius_18()).abs() <= 2.0, "{view:?}");
        assert!(view.mean_climb_mps.is_some(), "{view:?}");
    }

    #[test]
    fn a_circle_around_the_core_is_centred() {
        let mut path = Path::new(0.0, 0.0);
        path.core = (0.0, radius_18());
        path.fly(40.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        assert_eq!(circling_view(&a).advice, Advice::Centred);
    }

    #[test]
    fn weak_lift_differences_are_centred() {
        let mut path = Path::new(0.0, 0.0);
        path.peak_mps = 0.3;
        path.fly(40.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        assert_eq!(circling_view(&a).advice, Advice::Centred);
    }

    #[test]
    fn the_advice_holds_in_wind_when_the_drift_is_known() {
        let mut path = Path::new(270.0, 4.0);
        path.fly(40.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        let drift = Drift {
            east_mps: 4.0,
            north_mps: 0.0,
        };
        feed(&mut a, &path.out, Some(drift));
        let view = circling_view(&a);
        let bearing = shift_bearing_deg(&view);
        assert!(angle_diff(bearing, 90.0) <= 20.0, "{bearing} {view:?}");
    }

    #[test]
    fn the_heading_is_the_direction_through_the_air() {
        // After 40 s the glider heads north through the air; the wind blows it east.
        let mut path = Path::new(270.0, 4.0);
        path.fly(40.0, 18.0);
        let drift = Drift {
            east_mps: 4.0,
            north_mps: 0.0,
        };
        let mut with = ThermalAssistant::new(20.0);
        feed(&mut with, &path.out, Some(drift));
        let view = circling_view(&with);
        assert!(
            angle_diff(view.heading_deg, path.heading_deg) < 2.0,
            "{} {}",
            view.heading_deg,
            path.heading_deg
        );

        // In this wind course and heading really differ, so the checks mean something.
        let course = path.out.last().unwrap().course_deg.unwrap();
        assert!(angle_diff(course, path.heading_deg) > 10.0);

        // Without a drift given, the drift of its own window: once a full window exists
        // (20 · 18° from the first fix), the heading is the one through the air too.
        let mut without = ThermalAssistant::new(20.0);
        for (i, sample) in path.out.iter().enumerate() {
            without.push(*sample, None);
            if i >= 20 {
                let heading = circling_view(&without).heading_deg;
                // The path turns 18° per fix from heading 0.
                let truth = i as f64 * 18.0;
                assert!(
                    angle_diff(heading, truth) <= 5.0,
                    "fix {i}: {heading} vs {truth}"
                );
            }
        }
    }

    #[test]
    fn without_a_drift_the_advice_points_at_the_core_in_wind() {
        // The right circles have their centre `r` east of the start, in the air. The core
        // 20 m beyond it along the wind (east, bearing 90°) or across it (north, 0°).
        // At 18°/s a full circle ends exactly on a fix; at 17°/s and 15.5°/s the 360° lie
        // between two fixes and the drift is read there.
        for rate in [18.0_f64, 17.0, 15.5] {
            let r = AIRSPEED / rate.to_radians();
            // The first full circle is complete at this fix.
            let first_full = (360.0 / rate).ceil() as usize;
            for wind_mps in [4.0, 6.0] {
                for (core, want) in [((0.0, r + 20.0), 90.0), ((20.0, r), 0.0)] {
                    let mut path = Path::new(270.0, wind_mps);
                    path.core = core;
                    path.fly(80.0, rate);
                    let mut a = ThermalAssistant::new(20.0);
                    let mut worst: f64 = 0.0;
                    for (i, sample) in path.out.iter().enumerate() {
                        a.push(*sample, None);
                        if i < first_full {
                            continue;
                        }
                        let view = circling_view(&a);
                        let label = format!("{rate}°/s, wind {wind_mps}, core {core:?}, fix {i}");
                        assert_ne!(view.advice, Advice::Centred, "{label}");
                        let bearing = shift_bearing_deg(&view);
                        worst = worst.max(angle_diff(bearing, want));
                        assert!(angle_diff(bearing, want) <= 20.0, "{label}: {bearing}");
                    }
                    println!(
                        "{rate}°/s, wind {wind_mps} m/s, core towards {want}°: worst {worst:.1}°"
                    );
                }
            }
        }
    }

    #[test]
    fn without_a_drift_in_calm_air_the_result_stays() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(60.0, 18.0);
        let mut own = ThermalAssistant::new(20.0);
        let mut zero = ThermalAssistant::new(20.0);
        let calm = Drift {
            east_mps: 0.0,
            north_mps: 0.0,
        };
        for sample in &path.out {
            own.push(*sample, None);
            zero.push(*sample, Some(calm));
            let (Some(a), Some(b)) = (own.view(), zero.view()) else {
                assert_eq!(own.view(), zero.view());
                continue;
            };
            let t = sample.time_s;
            assert_eq!(a.dots.len(), b.dots.len(), "{t}");
            for (x, y) in a.dots.iter().zip(&b.dots) {
                assert!((x.east_m - y.east_m).abs() < 1e-6, "{t}: {x:?} {y:?}");
                assert!((x.north_m - y.north_m).abs() < 1e-6, "{t}: {x:?} {y:?}");
            }
            assert!(angle_diff(a.heading_deg, b.heading_deg) < 1e-6, "{t}");
            match (a.advice, b.advice) {
                (Advice::Shift { .. }, Advice::Shift { .. }) => {
                    assert!(angle_diff(shift_bearing_deg(&a), shift_bearing_deg(&b)) < 1e-6);
                }
                (x, y) => assert_eq!(x, y, "{t}"),
            }
        }
    }

    #[test]
    fn a_circle_of_radius_zero_gives_no_shift() {
        // The course turns, but every fix lies on the same spot: no circle to shift.
        let mut a = ThermalAssistant::new(20.0);
        for i in 0..=30 {
            a.push(
                ThermalSample {
                    time_s: i as f64,
                    latitude_deg: BASE_LAT,
                    longitude_deg: BASE_LON,
                    altitude_m: 1000.0,
                    climb_rate_mps: if i % 4 == 0 { 3.0 } else { 0.0 },
                    ground_speed_mps: Some(8.0),
                    course_deg: Some((i as f64 * 18.0).rem_euclid(360.0)),
                },
                Some(Drift {
                    east_mps: 0.0,
                    north_mps: 0.0,
                }),
            );
        }
        let view = circling_view(&a);
        assert_eq!(view.radius_m, 0.0);
        assert_eq!(view.advice, Advice::None);
    }

    #[test]
    fn a_jump_of_the_gps_in_the_window_gives_no_advice() {
        // From fix 30 on every position lies 600 m further north: the window across the
        // jump would make a drift of about 30 m/s.
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        for (i, sample) in path.out.iter().enumerate() {
            let mut sample = *sample;
            if i >= 30 {
                (sample.latitude_deg, sample.longitude_deg) =
                    geo::offset_position(sample.latitude_deg, sample.longitude_deg, 600.0, 0.0);
            }
            a.push(sample, None);
            if i == 29 {
                assert_ne!(circling_view(&a).advice, Advice::None);
            }
            if i >= 30 {
                assert_eq!(circling_view(&a).advice, Advice::None, "fix {i}");
            }
        }
    }

    #[test]
    fn the_climb_lag_is_taken_out() {
        let mut path = Path::new(0.0, 0.0);
        path.lag_s = 2.0;
        path.fly(40.0, 18.0);

        let mut a = ThermalAssistant::new(20.0);
        a.set_climb_lag(2.0);
        feed(&mut a, &path.out, None);
        let bearing = shift_bearing_deg(&circling_view(&a));
        assert!(angle_diff(bearing, 90.0) <= 20.0, "{bearing}");

        let mut b = ThermalAssistant::new(20.0);
        b.set_climb_lag(0.0);
        feed(&mut b, &path.out, None);
        let bearing = shift_bearing_deg(&circling_view(&b));
        assert!(angle_diff(bearing, 90.0) > 20.0, "{bearing}");
    }

    #[test]
    fn straightening_for_a_few_seconds_keeps_the_circling() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0);
        let circle = path.out.len();
        path.fly(6.0, 0.0).fly(10.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out[..circle], None);
        assert!(a.is_circling());
        for sample in &path.out[circle..] {
            a.push(*sample, None);
            assert!(a.is_circling(), "{}", sample.time_s);
            assert!(circling_view(&a).circling);
        }
    }

    #[test]
    fn circling_ends_after_the_pause_and_the_view_holds() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0).fly(9.0, 0.0);
        let last_turn_s = 40.0;
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        assert!(!a.is_circling());
        let held = a.view().expect("held view");
        assert!(!held.circling, "{held:?}");
        assert_eq!(held.advice, Advice::None);
        let own_at_end = held.own_east_m.hypot(held.own_north_m);

        // Straight on until 25 s after the last turning fix: still held.
        let start = path.out.len();
        path.fly(25.0 - 9.0, 0.0);
        feed(&mut a, &path.out[start..], None);
        assert_eq!(path.out.last().unwrap().time_s, last_turn_s + 25.0);
        let later = a.view().expect("still held");
        assert!(!later.circling);
        assert_eq!(later.dots, held.dots, "the dots are frozen");
        assert!(
            later.own_east_m.hypot(later.own_north_m) > own_at_end + 50.0,
            "{later:?}"
        );

        // 31 s after it: gone.
        let start = path.out.len();
        path.fly(6.0, 0.0);
        feed(&mut a, &path.out[start..], None);
        assert_eq!(path.out.last().unwrap().time_s, last_turn_s + 31.0);
        assert_eq!(a.view(), None);
        assert!(!a.is_circling());
    }

    #[test]
    fn turning_again_during_the_hold_resumes_at_once() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0).fly(12.0, 0.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        assert!(!a.is_circling());
        assert!(a.view().is_some());

        // 72° to the left.
        let start = path.out.len();
        path.fly(4.0, -18.0);
        feed(&mut a, &path.out[start..], None);
        assert!(a.is_circling());
        assert_eq!(circling_view(&a).advice, Advice::None);

        // No advice until a whole circle is flown again: 360° = 20 steps of 18° from the
        // fix the turn started at, 4 of them done.
        let start = path.out.len();
        path.fly(15.0, -18.0);
        for sample in &path.out[start..] {
            a.push(*sample, None);
            assert!(a.is_circling());
            assert_eq!(circling_view(&a).advice, Advice::None, "{}", sample.time_s);
        }
        let start = path.out.len();
        path.fly(1.0, -18.0);
        feed(&mut a, &path.out[start..], None);
        assert_ne!(circling_view(&a).advice, Advice::None);
    }

    #[test]
    fn a_gap_in_the_circle_gives_no_advice() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(30.0, 18.0).gap(5.0).fly(10.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        assert!(a.is_circling());
        assert_eq!(circling_view(&a).advice, Advice::None);

        let start = path.out.len();
        path.fly(20.0, 18.0);
        feed(&mut a, &path.out[start..], None);
        let bearing = shift_bearing_deg(&circling_view(&a));
        assert!(angle_diff(bearing, 90.0) <= 20.0, "{bearing}");
    }

    #[test]
    fn fixes_without_course_do_not_panic_and_count_as_a_gap() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(30.0, 18.0);
        let blind = path.out.len();
        path.fly(5.0, 18.0);
        for sample in &mut path.out[blind..] {
            sample.course_deg = None;
            sample.ground_speed_mps = None;
        }
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        // Before the blind fixes there was a full circle with advice.
        assert!(a.is_circling());
        assert_eq!(circling_view(&a).advice, Advice::None);

        let start = path.out.len();
        path.fly(10.0, 18.0);
        for sample in &path.out[start..] {
            a.push(*sample, None);
            assert_eq!(circling_view(&a).advice, Advice::None, "{}", sample.time_s);
        }
    }

    #[test]
    fn a_course_that_only_swings_never_shows_a_view() {
        // Wind stronger than the airspeed: the course over ground swings between 50° and
        // 310° and never turns round.
        let mut a = ThermalAssistant::new(20.0);
        let (mut north, mut east) = (0.0, 0.0);
        for i in 0..=120 {
            let course: f64 = if (i / 5) % 2 == 0 { 50.0 } else { 310.0 };
            let speed = 6.0;
            east += speed * course.to_radians().sin();
            north += speed * course.to_radians().cos();
            let (lat, lon) = geo::offset_position(BASE_LAT, BASE_LON, north, east);
            a.push(
                ThermalSample {
                    time_s: i as f64,
                    latitude_deg: lat,
                    longitude_deg: lon,
                    altitude_m: 1000.0,
                    climb_rate_mps: 1.0,
                    ground_speed_mps: Some(speed),
                    course_deg: Some(course),
                },
                None,
            );
            assert_eq!(a.view(), None, "{i}");
            assert!(!a.is_circling(), "{i}");
        }
    }

    #[test]
    fn repeated_and_older_timestamps_are_skipped() {
        let mut path = Path::new(270.0, 4.0);
        path.fly(40.0, 18.0);
        let drift = Some(Drift {
            east_mps: 4.0,
            north_mps: 0.0,
        });
        let mut clean = ThermalAssistant::new(20.0);
        feed(&mut clean, &path.out, drift);

        let mut messy = ThermalAssistant::new(20.0);
        for (i, sample) in path.out.iter().enumerate() {
            messy.push(*sample, drift);
            messy.push(*sample, drift);
            if i == 25 {
                messy.push(path.out[10], drift);
            }
        }
        let view = messy.view().expect("a view");
        assert_eq!(Some(view.clone()), clean.view());
        let mut numbers = vec![
            view.heading_deg,
            view.radius_m,
            view.own_east_m,
            view.own_north_m,
        ];
        numbers.extend(view.mean_climb_mps);
        if let Advice::Shift { east_m, north_m } = view.advice {
            numbers.extend([east_m, north_m]);
        }
        for dot in &view.dots {
            numbers.extend([dot.east_m, dot.north_m, dot.climb_rate_mps]);
        }
        assert!(numbers.iter().all(|n| n.is_finite()), "{view:?}");
    }

    #[test]
    fn a_summary_comes_with_every_further_full_circle() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(60.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        let summaries = feed(&mut a, &path.out, None);
        assert_eq!(summaries.len(), 3, "{summaries:?}");

        // The true climb-weighted centre of the circle, from 3600 points on it.
        let r = radius_18();
        let points: Vec<(f64, f64, f64)> = (0..3600)
            .map(|i| {
                let phi = (i as f64 / 10.0).to_radians();
                let (n, e) = (r * phi.sin(), r + r * phi.cos());
                (n, e, path.true_climb(n, e))
            })
            .collect();
        let min = points.iter().map(|p| p.2).fold(f64::INFINITY, f64::min);
        let (mut sw, mut sn, mut se) = (0.0, 0.0, 0.0);
        for &(n, e, c) in &points {
            sw += c - min;
            sn += (c - min) * n;
            se += (c - min) * e;
        }
        let (want_n, want_e) = (sn / sw, se / sw);
        // Between the circle's centre (0, 25.46) and the core (0, 45.46).
        assert!(want_e > r && want_e < CORE.1, "{want_e}");

        for s in &summaries {
            assert!(s.mean_climb_mps > 0.0, "{s:?}");
            let (n, e) = local_m(s.latitude_deg, s.longitude_deg);
            let off = (n - want_n).hypot(e - want_e);
            assert!(off <= 15.0, "{off} m off: {s:?}");
        }
        assert!(summaries.windows(2).all(|w| w[1].time_s > w[0].time_s));
    }

    #[test]
    fn reset_forgets_the_circle() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        assert!(a.view().is_some());
        a.reset();
        assert!(!a.is_circling());
        assert_eq!(a.view(), None);

        // After the reset 270° must be turned again before the picture comes back.
        let start = path.out.len();
        path.fly(10.0, 18.0);
        feed(&mut a, &path.out[start..], None);
        assert!(!a.is_circling());
        assert_eq!(a.view(), None);
    }

    #[test]
    fn jiggling_back_less_than_60_degrees_keeps_the_circling() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0);
        let circle = path.out.len();
        // 36° back, then on to the right.
        path.fly(2.0, -18.0).fly(5.0, 18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out[..circle], None);
        for sample in &path.out[circle..] {
            a.push(*sample, None);
            assert!(a.is_circling(), "{}", sample.time_s);
            assert!(circling_view(&a).circling);
        }
    }

    #[test]
    fn a_reversal_of_60_degrees_is_recognised_and_the_view_stays() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0);
        let circle = path.out.len();
        path.fly(4.0, -18.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out[..circle], None);
        assert_ne!(circling_view(&a).advice, Advice::None);
        // 54° back: still the right circle.
        feed(&mut a, &path.out[circle..circle + 3], None);
        let right = circling_view(&a);
        assert_ne!(right.advice, Advice::None);
        // 72° back: a left turn now, circling at once (provisionally), but no advice and
        // no mean yet.
        a.push(path.out[circle + 3], None);
        assert!(a.is_circling());
        let view = circling_view(&a);
        assert_eq!(view.advice, Advice::None, "{view:?}");
        assert_eq!(view.mean_climb_mps, None, "{view:?}");
        // The picture is the frozen one of the right circle (before the final fix wave it
        // was the short arc of the left turn, 5 dots from 40 s on).
        assert_eq!(view.dots, right.dots, "{view:?}");
    }

    /// After a full right circle: S-turns of 90° (5 s at 18°/s, then 7 s straight), one
    /// every 12 s, alternating, from 40 s to 160 s.
    fn circle_then_s_turns() -> (Path, usize) {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0);
        let circle = path.out.len();
        let mut sign = -1.0;
        while path.time_s < 160.0 {
            path.fly(5.0, 18.0 * sign).fly(7.0, 0.0);
            sign = -sign;
        }
        (path, circle)
    }

    #[test]
    fn s_turns_after_a_circle_let_the_picture_go_for_good() {
        let (path, circle) = circle_then_s_turns();
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out[..circle], None);
        assert!(a.is_circling());
        let mut gone_s = None;
        for sample in &path.out[circle..] {
            a.push(*sample, None);
            let t = sample.time_s;
            match (a.view(), gone_s) {
                (None, None) => gone_s = Some(t),
                (Some(view), Some(gone)) => panic!("back at {t} s (gone at {gone} s): {view:?}"),
                _ => {}
            }
            if gone_s.is_some() {
                assert!(!a.is_circling(), "{t}");
            }
        }
        let gone = gone_s.expect("the picture goes");
        // The circle ended at 40 s: hold time 20 s + pause 8 s + one beat 12 s.
        assert!(gone <= 40.0 + 20.0 + 8.0 + 12.0, "gone at {gone} s");
    }

    #[test]
    fn a_provisional_turn_that_ends_leaves_the_original_picture() {
        let mut path = Path::new(0.0, 0.0);
        // The circling ends at 49 s (9 s without turning further); the hold lasts to 69 s.
        path.fly(40.0, 18.0).fly(9.0, 0.0);
        let mut a = ThermalAssistant::new(20.0);
        feed(&mut a, &path.out, None);
        let held = a.view().expect("held view");
        assert!(!held.circling);

        // 120° to the left: provisional circling with the frozen picture.
        let start = path.out.len();
        path.fly(6.0, -20.0);
        feed(&mut a, &path.out[start..], None);
        assert!(a.is_circling());
        let during = circling_view(&a);
        assert_eq!(during.dots, held.dots, "{during:?}");
        assert_eq!(during.radius_m, held.radius_m);
        assert_eq!(during.advice, Advice::None);
        assert_eq!(during.mean_climb_mps, None);

        // Straight on: the left turn ends at 64 s; the original hold goes on.
        let start = path.out.len();
        path.fly(9.0, 0.0);
        feed(&mut a, &path.out[start..], None);
        assert_eq!(path.out.last().unwrap().time_s, 64.0);
        assert!(!a.is_circling());
        let after = a.view().expect("still held");
        assert!(!after.circling);
        assert_eq!(after.dots, held.dots, "dot for dot");
        assert_eq!(after.radius_m, held.radius_m);
        assert_eq!(after.advice, Advice::None);
        assert_eq!(after.mean_climb_mps, held.mean_climb_mps);

        // With its original end time: still there at 69 s, gone at 70 s.
        let start = path.out.len();
        path.fly(5.0, 0.0);
        feed(&mut a, &path.out[start..], None);
        assert!(a.view().is_some());
        let start = path.out.len();
        path.fly(1.0, 0.0);
        feed(&mut a, &path.out[start..], None);
        assert_eq!(a.view(), None);
    }

    #[test]
    fn circling_the_other_way_resumes_at_once_and_advises_after_a_full_circle() {
        let mut path = Path::new(0.0, 0.0);
        path.fly(40.0, 18.0).fly(40.0, -18.0);
        let mut a = ThermalAssistant::new(20.0);
        let mut summaries = Vec::new();
        for (i, sample) in path.out.iter().enumerate() {
            summaries.extend(a.push(*sample, None));
            let t = sample.time_s;
            // 270° to the right after 15 s; the circling never stops from there.
            if i >= 15 {
                assert!(a.is_circling(), "{t}");
            }
            let view = a.view();
            // The reversal is recognised at 44 s (72° back); the left turn started at
            // 40 s, so 360° to the left are complete at 60 s.
            if (44.0..60.0).contains(&t) {
                assert_eq!(view.as_ref().unwrap().advice, Advice::None, "{t}");
            }
            if t >= 60.0 {
                let view = view.unwrap();
                let bearing = shift_bearing_deg(&view);
                // The left circle is centred 25.46 m west of the start; the core lies
                // 70.9 m east of it.
                assert!(angle_diff(bearing, 90.0) <= 20.0, "{t}: {bearing}");
            }
        }
        // Two full circles each way, none for the right turn after the reversal.
        let times: Vec<f64> = summaries.iter().map(|s| s.time_s).collect();
        assert_eq!(times, vec![20.0, 40.0, 60.0, 80.0]);
    }
}
