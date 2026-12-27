//! What ordinary code knows about a day from its tracks. A model that writes
//! about it may use these facts and no others.

use std::borrow::Cow;

use core_track::{Activity, Track, TrackPoint, TrackStats};

use crate::book::{of_day, way};
use crate::source::{Day, Source, Tour};
use crate::texts::{ascent, distance, metres, span};
use crate::when::LocalTime;

/// The length the steepest part is looked for over; a third of a short way.
const WINDOW_M: f64 = 1_000.0;
/// The shortest rest that is named.
const REST_LEAST_MS: i64 = 10 * 60_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    /// Label and value, ready to print: ("Strecke", "5,2 km").
    pub rows: Vec<(String, String)>,
    pub steep: bool,
    pub strenuous: bool,
}

/// One tour on the day.
struct Part<'a> {
    tour: &'a Tour,
    track: Cow<'a, Track>,
    stats: TrackStats,
}

impl Part<'_> {
    fn points(&self) -> impl Iterator<Item = &TrackPoint> {
        self.track.segments.iter().flat_map(|s| &s.points)
    }

    fn time(&self, ms: i64) -> LocalTime {
        LocalTime::from_utc(ms, self.tour.offset_min)
    }

    fn on_wheels(&self) -> bool {
        matches!(
            self.tour.activity,
            Activity::Bike | Activity::Mtb | Activity::Longboard
        )
    }
}

/// The facts of a day of `source`.
pub fn facts(source: &Source, day: &Day) -> Facts {
    let parts: Vec<Part> = day
        .tours
        .iter()
        .filter_map(|id| source.tours.iter().find(|t| t.id == *id))
        .map(|tour| {
            let (track, stats) = of_day(tour, day.date);
            Part { tour, track, stats }
        })
        .collect();
    let sum = |of: fn(&TrackStats) -> f64| parts.iter().map(|p| of(&p.stats)).sum::<f64>();
    let up = sum(|s| s.ascent_m);

    let mut kinds: Vec<&str> = Vec::new();
    for part in &parts {
        let kind = part.tour.activity.german_name();
        if part.tour.activity != Activity::Other && !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let times = || {
        parts
            .iter()
            .flat_map(|p| p.points().filter_map(|x| Some(p.time(x.time_ms?))))
    };
    let out = times()
        .min()
        .zip(times().max())
        .map(|(from, to)| span(from, to));
    let steepest = parts
        .iter()
        .filter_map(steepest)
        .max_by(|a, b| a.strength.total_cmp(&b.strength));
    let rest = parts
        .iter()
        .flat_map(rests)
        .max_by_key(|(length, ..)| *length)
        .filter(|(length, ..)| *length >= REST_LEAST_MS);

    let rows = [
        ("Art", (!kinds.is_empty()).then(|| kinds.join(", "))),
        ("Strecke", distance(sum(|s| s.distance_m))),
        ("Aufstieg", ascent(up)),
        ("Unterwegs", out),
        ("Höchster Punkt", highest(&parts)),
        (
            "Steilster Abschnitt",
            steepest
                .as_ref()
                .and_then(|s| s.times)
                .map(|(from, to)| span(from, to)),
        ),
        ("Längste Pause", rest.map(|(_, from, to)| span(from, to))),
    ];

    // Time in motion counts for those on foot, the way for those on wheels.
    let of_kind = |wheels: bool, of: fn(&TrackStats) -> f64| {
        let kind = parts.iter().filter(|p| p.on_wheels() == wheels);
        kind.map(|p| of(&p.stats)).sum::<f64>()
    };
    Facts {
        rows: rows
            .into_iter()
            .filter_map(|(label, value)| Some((label.to_owned(), value?)))
            .collect(),
        steep: steepest.is_some_and(|s| s.steep),
        strenuous: up >= 1_000.0
            || of_kind(false, |s| s.moving_time_s) >= 7.0 * 3_600.0
            || of_kind(true, |s| s.distance_m) >= 80_000.0,
    }
}

/// "2310 m um 12:10 Uhr": the height as on the page of the route, the time
/// that of the highest point of the track.
fn highest(parts: &[Part]) -> Option<String> {
    let (part, height) = parts
        .iter()
        .filter_map(|p| Some((p, p.stats.max_ele_m.filter(|m| m.is_finite())?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    let time = way(&part.track)
        .into_iter()
        .flatten()
        .filter_map(|(_, p)| Some((p.ele.filter(|e| e.is_finite())?, p.time_ms)))
        // Of several as high the first: `max_by` would take the last.
        .min_by(|a, b| b.0.total_cmp(&a.0))
        .and_then(|(_, time)| time);
    Some(match time {
        Some(ms) => format!("{} um {} Uhr", metres(height), part.time(ms).clock()),
        None => metres(height),
    })
}

struct Steepest {
    /// The gradient in relation to the least one that is named.
    strength: f64,
    steep: bool,
    times: Option<(LocalTime, LocalTime)>,
}

/// The part of a tour with the greatest gain of height over its length, if it
/// is worth naming.
fn steepest(part: &Part) -> Option<Steepest> {
    let (least, steep) = if part.on_wheels() {
        (0.06, 0.10)
    } else {
        (0.15, 0.25)
    };
    let stretches = way(&part.track);
    let whole = stretches.last()?.last()?.0;
    let window = if whole < 3.0 * WINDOW_M {
        whole / 3.0
    } else {
        WINDOW_M
    };
    if window <= 0.0 {
        return None;
    }
    let mut best: Option<(f64, Option<i64>, Option<i64>)> = None;
    for stretch in &stretches {
        let heights: Vec<(f64, f64, Option<i64>)> = stretch
            .iter()
            .filter_map(|(along, p)| Some((*along, p.ele.filter(|e| e.is_finite())?, p.time_ms)))
            .collect();
        let mut end = 0;
        for &(along, ele, time) in &heights {
            while heights.get(end).is_some_and(|h| h.0 - along < window) {
                end += 1;
            }
            let Some(&(far, top, until)) = heights.get(end) else {
                break;
            };
            // Over more than the window if the points are far apart.
            let gradient = (top - ele) / (far - along);
            if best.is_none_or(|(most, ..)| gradient > most) {
                best = Some((gradient, time, until));
            }
        }
    }
    let (gradient, from, to) = best.filter(|(gradient, ..)| *gradient >= least)?;
    Some(Steepest {
        strength: gradient / least,
        steep: gradient >= steep,
        times: from.zip(to).map(|(a, b)| (part.time(a), part.time(b))),
    })
}

/// How long each rest of a tour was, and from when to when: until the way goes
/// on, else until its last point.
fn rests<'a>(part: &'a Part) -> impl Iterator<Item = (i64, LocalTime, LocalTime)> + 'a {
    let segments = &part.track.segments;
    segments
        .iter()
        .enumerate()
        .filter(|(_, segment)| segment.is_rest())
        .filter_map(|(i, rest)| {
            let from = rest.points.iter().find_map(|p| p.time_ms)?;
            let next = segments
                .get(i + 1)
                .filter(|next| next.reason.continues_previous())
                .and_then(|next| next.points.iter().find_map(|p| p.time_ms));
            let to = next.or_else(|| rest.points.iter().rev().find_map(|p| p.time_ms))?;
            Some((to - from, part.time(from), part.time(to)))
        })
}

#[cfg(test)]
mod tests {
    use core_track::{Activity, SegmentReason, StatsParams, TrackPoint, compute_section_stats};

    use super::*;
    use crate::book::make;
    use crate::book::tests::{HOUR, days_of, of_segments, segment};
    use crate::select::Amount;
    use crate::source::{Source, Tour, days};

    /// From one step to the next: 400 s.
    const PACE: i64 = 400_000;

    /// A point `step` times 111.2 m to the north.
    fn point(step: u32, ele: Option<f64>, time_ms: i64) -> TrackPoint {
        TrackPoint {
            ele,
            time_ms: Some(time_ms),
            ..TrackPoint::new(10.0 + f64::from(step) / 1000.0, 20.0)
        }
    }

    /// The steps of `steps` with their heights, at `from` on the first.
    fn path(
        steps: std::ops::RangeInclusive<u32>,
        from: i64,
        ele: impl Fn(u32) -> f64,
    ) -> Vec<TrackPoint> {
        let first = *steps.start();
        steps
            .map(|s| point(s, Some(ele(s)), from + i64::from(s - first) * PACE))
            .collect()
    }

    /// `up` metres gained evenly from step `from` to step `to`.
    fn ramp(from: u32, to: u32, up: f64) -> impl Fn(u32) -> f64 {
        move |s| 100.0 + up * f64::from(s.clamp(from, to) - from) / f64::from(to - from)
    }

    fn of(activity: Activity, sections: Vec<(Vec<TrackPoint>, SegmentReason)>) -> Tour {
        let sections = sections.into_iter().map(|(p, r)| segment(p, r)).collect();
        let mut tour = of_segments(1, sections);
        tour.activity = activity;
        tour.track.activity = Some(activity);
        tour.stats = compute_section_stats(&tour.track, StatsParams::for_activity).0;
        tour
    }

    fn hike(points: Vec<TrackPoint>) -> Tour {
        of(Activity::Hike, vec![(points, SegmentReason::Start)])
    }

    /// The facts of the first day of these tours.
    fn of_tours(tours: Vec<Tour>) -> Facts {
        let source = Source {
            tours,
            ..Source::default()
        };
        facts(&source, &days(&source)[0])
    }

    fn value<'a>(facts: &'a Facts, label: &str) -> Option<&'a str> {
        let row = facts.rows.iter().find(|(l, _)| l == label);
        row.map(|(_, v)| v.as_str())
    }

    fn labels(facts: &Facts) -> Vec<&str> {
        facts.rows.iter().map(|(l, _)| l.as_str()).collect()
    }

    /// Flat for 2 km, `up` metres on the third, flat for another. The third
    /// begins at 10:00 and ends at 11:00.
    fn third_kilometre(activity: Activity, up: f64) -> Facts {
        let points = path(0..=36, 8 * HOUR, ramp(18, 27, up));
        of_tours(vec![of(activity, vec![(points, SegmentReason::Start)])])
    }

    #[test]
    fn the_steepest_kilometre_is_found_with_its_times() {
        let f = third_kilometre(Activity::Hike, 300.0);
        assert_eq!(
            value(&f, "Steilster Abschnitt"),
            Some("10:00 bis 11:00 Uhr")
        );
        assert!(f.steep);
    }

    #[test]
    fn what_is_steep_depends_on_the_way_of_going() {
        let of = |activity, up| {
            let f = third_kilometre(activity, up);
            (value(&f, "Steilster Abschnitt").is_some(), f.steep)
        };
        assert_eq!(of(Activity::Hike, 149.0), (false, false));
        assert_eq!(of(Activity::Hike, 152.0), (true, false));
        assert_eq!(of(Activity::Hike, 252.0), (true, true));
        for wheels in [Activity::Bike, Activity::Mtb, Activity::Longboard] {
            assert_eq!(of(wheels, 59.0), (false, false));
            assert_eq!(of(wheels, 62.0), (true, false));
            assert_eq!(of(wheels, 102.0), (true, true));
        }
    }

    #[test]
    fn a_gentle_way_has_no_steepest_part() {
        let f = third_kilometre(Activity::Hike, 50.0);
        assert_eq!(value(&f, "Steilster Abschnitt"), None);
        assert!(!f.steep);
    }

    #[test]
    fn on_a_short_way_a_third_is_looked_at() {
        // 1.1 km, 90 m up within 445 m: 9 % of a kilometre, 20 % of this.
        let f = of_tours(vec![hike(path(0..=10, 8 * HOUR, ramp(3, 7, 90.0)))]);
        assert_eq!(
            value(&f, "Steilster Abschnitt"),
            Some("08:20 bis 08:46 Uhr")
        );
    }

    #[test]
    fn a_lift_during_a_pause_is_no_steep_part() {
        let low = path(0..=18, 8 * HOUR, |_| 100.0);
        let high = path(18..=36, 12 * HOUR, |_| 900.0);
        let f = of_tours(vec![of(
            Activity::Hike,
            vec![(low, SegmentReason::Start), (high, SegmentReason::Resume)],
        )]);
        assert_eq!(value(&f, "Steilster Abschnitt"), None);
        assert!(!f.steep);
    }

    /// A hike with a rest of so many minutes from each of these hours on.
    fn rests(minutes: &[(i64, i64)]) -> Facts {
        let mut sections = vec![(path(0..=9, 8 * HOUR, |_| 100.0), SegmentReason::Start)];
        for &(hour, minutes) in minutes {
            let from = hour * HOUR;
            let end = from + minutes * 60_000;
            // The last fix of a rest is before the first one on the way out.
            let still = vec![point(9, None, from), point(9, None, end - 60_000)];
            sections.push((still, SegmentReason::Rest));
            sections.push((path(10..=12, end, |_| 100.0), SegmentReason::RestEnd));
        }
        of_tours(vec![of(Activity::Hike, sections)])
    }

    #[test]
    fn a_rest_of_nine_minutes_is_not_named() {
        assert_eq!(value(&rests(&[(10, 9)]), "Längste Pause"), None);
    }

    #[test]
    fn the_longest_rest_is_named() {
        assert_eq!(
            value(&rests(&[(10, 10)]), "Längste Pause"),
            Some("10:00 bis 10:10 Uhr")
        );
        assert_eq!(
            value(&rests(&[(10, 15), (12, 40), (14, 20)]), "Längste Pause"),
            Some("12:00 bis 12:40 Uhr")
        );
    }

    #[test]
    fn all_rows_stand_in_their_order() {
        let up = path(0..=36, 8 * HOUR, ramp(18, 27, 300.0));
        let still = vec![point(36, None, 13 * HOUR)];
        let on = path(36..=45, 14 * HOUR, |_| 400.0);
        let f = of_tours(vec![of(
            Activity::Hike,
            vec![
                (up, SegmentReason::Start),
                (still, SegmentReason::Rest),
                (on, SegmentReason::RestEnd),
            ],
        )]);
        assert_eq!(
            labels(&f),
            [
                "Art",
                "Strecke",
                "Aufstieg",
                "Unterwegs",
                "Höchster Punkt",
                "Steilster Abschnitt",
                "Längste Pause"
            ]
        );
        assert_eq!(value(&f, "Art"), Some("Wandern"));
        assert_eq!(value(&f, "Unterwegs"), Some("08:00 bis 15:00 Uhr"));
    }

    #[test]
    fn the_highest_point_has_its_time() {
        let top = |s: u32| {
            if s <= 9 {
                f64::from(s) * 10.0
            } else {
                90.0 - f64::from(s - 9) * 10.0
            }
        };
        let mut tour = hike(path(0..=18, 8 * HOUR, top));
        // The height is that of the statistics, as on the page of the route.
        tour.stats.max_ele_m = Some(2_310.4);
        assert_eq!(
            value(&of_tours(vec![tour.clone()]), "Höchster Punkt"),
            Some("2310 m um 09:00 Uhr")
        );
        for p in &mut tour.track.segments[0].points {
            p.time_ms = None;
        }
        assert_eq!(
            value(&of_tours(vec![tour]), "Höchster Punkt"),
            Some("2310 m")
        );
    }

    #[test]
    fn a_track_without_heights_says_nothing_of_heights() {
        let mut points = path(0..=36, 8 * HOUR, |_| 0.0);
        points.iter_mut().for_each(|p| p.ele = None);
        let f = of_tours(vec![hike(points)]);
        assert_eq!(labels(&f), ["Art", "Strecke", "Unterwegs"]);
        assert!(!f.steep && !f.strenuous);
    }

    #[test]
    fn a_tour_without_an_activity_has_no_kind() {
        let points = path(0..=9, 8 * HOUR, |_| 100.0);
        let f = of_tours(vec![of(
            Activity::Other,
            vec![(points, SegmentReason::Start)],
        )]);
        assert_eq!(value(&f, "Art"), None);
    }

    #[test]
    fn a_day_without_a_track_has_no_facts() {
        let source = crate::book::tests::source(&[&[crate::book::tests::L]]);
        let f = facts(&source, &days(&source)[0]);
        assert!(f.rows.is_empty() && !f.steep && !f.strenuous);
    }

    #[test]
    fn of_a_tour_over_two_days_only_the_day_counts() {
        // 2 km up to 23:00, 1 km after midnight, far higher.
        let first = path(0..=18, 23 * HOUR - 18 * PACE, |_| 100.0);
        let second = path(18..=27, 25 * HOUR, ramp(18, 27, 400.0));
        let source = Source {
            tours: vec![of(
                Activity::Hike,
                vec![
                    (first, SegmentReason::Start),
                    (second, SegmentReason::Resume),
                ],
            )],
            ..Source::default()
        };
        let days = days(&source);
        let f = facts(&source, &days[0]);
        assert_eq!(value(&f, "Strecke"), Some("2,0 km"));
        assert_eq!(value(&f, "Aufstieg"), None);
        assert_eq!(value(&f, "Unterwegs"), Some("21:00 bis 23:00 Uhr"));
        assert_eq!(value(&f, "Höchster Punkt"), Some("100 m um 21:00 Uhr"));
        assert_eq!(value(&f, "Steilster Abschnitt"), None);
        let second = facts(&source, &days[1]);
        assert_eq!(value(&second, "Strecke"), Some("1,0 km"));
        // The book names the same numbers.
        let book = make(&source, &days_of(&source), Amount::Normal);
        assert!(book.days[0].text.shown().starts_with("2,0 km, "));
    }

    fn with_stats(activity: Activity, ascent_m: f64, moving_h: f64, km: f64) -> Tour {
        let points = path(0..=9, 8 * HOUR, |_| 100.0);
        let mut tour = of(activity, vec![(points, SegmentReason::Start)]);
        tour.stats.ascent_m = ascent_m;
        tour.stats.moving_time_s = moving_h * 3_600.0;
        tour.stats.distance_m = km * 1_000.0;
        tour
    }

    #[test]
    fn a_day_is_strenuous_by_ascent_time_or_distance() {
        let is =
            |activity, up, hours, km| of_tours(vec![with_stats(activity, up, hours, km)]).strenuous;
        assert!(is(Activity::Hike, 1_000.0, 1.0, 5.0));
        assert!(is(Activity::Bike, 1_000.0, 1.0, 5.0));
        assert!(!is(Activity::Hike, 999.0, 6.9, 90.0));
        assert!(is(Activity::Hike, 0.0, 7.0, 5.0));
        assert!(!is(Activity::Bike, 999.0, 9.0, 79.0));
        assert!(is(Activity::Bike, 0.0, 1.0, 80.0));
    }

    #[test]
    fn the_tours_of_a_day_count_together() {
        let half = |activity, id| {
            let mut tour = with_stats(activity, 500.0, 3.5, 40.0);
            tour.id = uuid::Uuid::from_u128(id);
            tour
        };
        let f = of_tours(vec![half(Activity::Hike, 1), half(Activity::Bike, 2)]);
        assert!(f.strenuous);
        assert_eq!(value(&f, "Art"), Some("Wandern, Rad"));
        assert_eq!(value(&f, "Strecke"), Some("80,0 km"));
        assert_eq!(value(&f, "Aufstieg"), Some("1000 m"));
    }
}
