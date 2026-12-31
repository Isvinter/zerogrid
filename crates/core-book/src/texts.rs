//! The German texts of a book that need no model.

use core_track::{Activity, TrackStats};
use time::{Date, Month, Weekday};

use crate::folder::date_of_name;
use crate::source::{Source, Tour};
use crate::when::LocalTime;

/// "Samstag, 13. Juli"
pub fn heading(date: Option<Date>) -> String {
    match date {
        Some(date) => {
            let weekday = match date.weekday() {
                Weekday::Monday => "Montag",
                Weekday::Tuesday => "Dienstag",
                Weekday::Wednesday => "Mittwoch",
                Weekday::Thursday => "Donnerstag",
                Weekday::Friday => "Freitag",
                Weekday::Saturday => "Samstag",
                Weekday::Sunday => "Sonntag",
            };
            format!("{weekday}, {}", day_and_month(date))
        }
        None => "Ohne Datum".to_owned(),
    }
}

/// "13. bis 16. Juli 2013"
pub fn period(first: Date, last: Date) -> String {
    if first == last {
        full_date(last)
    } else if first.year() != last.year() {
        format!("{} bis {}", full_date(first), full_date(last))
    } else if first.month() != last.month() {
        format!("{} bis {}", day_and_month(first), full_date(last))
    } else {
        format!("{}. bis {}", first.day(), full_date(last))
    }
}

/// The text of a day from its numbers: "5,2 km, 940 m Aufstieg, 07:10 bis
/// 16:40 Uhr". What is not known is left out.
pub fn plain(tracks: &[&TrackStats], from: Option<LocalTime>, to: Option<LocalTime>) -> String {
    let way = distance(tracks.iter().map(|t| t.distance_m).sum());
    let up = ascent(tracks.iter().map(|t| t.ascent_m).sum());
    let span = from.zip(to).map(|(from, to)| span(from, to));
    [way, up.map(|up| format!("{up} Aufstieg")), span]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

/// "07:10 bis 16:40 Uhr"
pub(crate) fn span(from: LocalTime, to: LocalTime) -> String {
    let (from, to) = (from.clock(), to.clock());
    if from == to {
        format!("{from} Uhr")
    } else {
        format!("{from} bis {to} Uhr")
    }
}

/// The title of the source, else the name of its only tour.
pub fn title(source: &Source) -> String {
    if let Some(title) = given_title(source) {
        return title.to_owned();
    }
    match &source.tours[..] {
        [] => "Fotobuch".to_owned(),
        [tour] => tour_name(tour),
        _ => "Touren".to_owned(),
    }
}

/// The title somebody gave: that of the source or of its only tour.
pub(crate) fn given_title(source: &Source) -> Option<&str> {
    given(source.title.as_deref()).or_else(|| match &source.tours[..] {
        [tour] => given_name(tour),
        _ => None,
    })
}

/// The name the user gave a tour, not one it got by itself.
pub(crate) fn given_name(tour: &Tour) -> Option<&str> {
    given(tour.name.as_deref()).filter(|name| date_of_recording(name).is_none())
}

/// The name the user gave a tour, else "Wandern am 29. November 2026".
pub(crate) fn tour_name(tour: &Tour) -> String {
    if let Some(name) = given_name(tour) {
        return name.to_owned();
    }
    let what = match tour.activity {
        Activity::Other => "Tour",
        activity => activity.german_name(),
    };
    match day_of(tour) {
        Some(date) => format!("{what} am {}", full_date(date)),
        None => what.to_owned(),
    }
}

/// The day a tour began, by its points or by the name Trail gave it.
pub(crate) fn day_of(tour: &Tour) -> Option<Date> {
    let by_app = || date_of_recording(tour.name.as_deref()?.trim());
    tour.times().min().map(LocalTime::date).or_else(by_app)
}

/// "12.07.2026"
pub(crate) fn short_date(date: Date) -> String {
    let (day, month) = (date.day(), u8::from(date.month()));
    format!("{day:02}.{month:02}.{:04}", date.year())
}

/// Labels of [`rows`], by which the table finds its values.
pub(crate) const DISTANCE: &str = "Strecke";
pub(crate) const ASCENT: &str = "Aufstieg";
pub(crate) const DURATION: &str = "Dauer";

/// What is known about a route, as label and value.
pub(crate) fn rows(stats: &TrackStats) -> Vec<(String, String)> {
    let minutes = (stats.total_time_s / 60.0).round() as i64;
    let duration = (minutes > 0).then(|| format!("{}:{:02} Stunden", minutes / 60, minutes % 60));
    let highest = stats.max_ele_m.filter(|m| m.is_finite()).map(metres);
    [
        (DISTANCE, distance(stats.distance_m)),
        (ASCENT, ascent(stats.ascent_m)),
        (DURATION, duration),
        ("Höchster Punkt", highest),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some((label.to_owned(), value?)))
    .collect()
}

fn given(name: Option<&str>) -> Option<&str> {
    name.map(str::trim).filter(|name| !name.is_empty())
}

/// The day in a name Trail gave a recording by itself: "2026-11-24 10:05 Rad",
/// without an activity only "2026-11-24 10:05".
fn date_of_recording(name: &str) -> Option<Date> {
    let (start, rest) = name.split_at_checked("2026-11-24 10:05".len())?;
    let clock = start.get(10..)?.bytes().enumerate().all(|(i, b)| match i {
        0 => b == b' ',
        3 => b == b':',
        _ => b.is_ascii_digit(),
    });
    let by_itself = rest.is_empty()
        || rest
            .strip_prefix(' ')
            .is_some_and(|rest| Activity::ALL.iter().any(|a| a.german_name() == rest));
    (clock && by_itself)
        .then(|| date_of_name(start))?
        .map(LocalTime::date)
}

pub(crate) fn distance(m: f64) -> Option<String> {
    // Below 50 m it would read "0,0 km".
    (m >= 10.0).then(|| {
        if m < 50.0 {
            metres(m)
        } else {
            format!("{:.1} km", m / 1000.0).replace('.', ",")
        }
    })
}

pub(crate) fn ascent(m: f64) -> Option<String> {
    (m >= 10.0).then(|| metres(m))
}

pub(crate) fn metres(m: f64) -> String {
    format!("{} m", m.round() as i64)
}

pub(crate) fn month_name(month: Month) -> &'static str {
    match month {
        Month::January => "Januar",
        Month::February => "Februar",
        Month::March => "März",
        Month::April => "April",
        Month::May => "Mai",
        Month::June => "Juni",
        Month::July => "Juli",
        Month::August => "August",
        Month::September => "September",
        Month::October => "Oktober",
        Month::November => "November",
        Month::December => "Dezember",
    }
}

pub(crate) fn day_and_month(date: Date) -> String {
    format!("{}. {}", date.day(), month_name(date.month()))
}

pub(crate) fn full_date(date: Date) -> String {
    format!("{} {}", day_and_month(date), date.year())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::tests::{DAY, HOUR, tour};

    fn d(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
    }

    fn stats(distance_m: f64, ascent_m: f64) -> TrackStats {
        TrackStats {
            distance_m,
            ascent_m,
            ..TrackStats::default()
        }
    }

    /// A source of one tour of this name, without times.
    fn named(name: &str) -> Source {
        Source {
            tours: vec![Tour {
                name: Some(name.into()),
                ..tour(1, &[])
            }],
            ..Source::default()
        }
    }

    const FROM: Option<LocalTime> = Some(LocalTime(7 * HOUR + HOUR / 6));
    const TO: Option<LocalTime> = Some(LocalTime(16 * HOUR + HOUR / 3 * 2));

    #[test]
    fn headings() {
        assert_eq!(heading(Some(d(2013, 7, 13))), "Samstag, 13. Juli");
        assert_eq!(heading(Some(d(2026, 3, 1))), "Sonntag, 1. März");
        assert_eq!(heading(None), "Ohne Datum");
    }

    #[test]
    fn periods() {
        for (first, last, expected) in [
            (d(2013, 7, 13), d(2013, 7, 16), "13. bis 16. Juli 2013"),
            (d(2013, 7, 30), d(2013, 8, 2), "30. Juli bis 2. August 2013"),
            (
                d(2013, 12, 30),
                d(2014, 1, 2),
                "30. Dezember 2013 bis 2. Januar 2014",
            ),
            (
                d(2013, 7, 13),
                d(2014, 7, 13),
                "13. Juli 2013 bis 13. Juli 2014",
            ),
            (d(2013, 7, 13), d(2013, 7, 13), "13. Juli 2013"),
        ] {
            assert_eq!(period(first, last), expected);
        }
    }

    #[test]
    fn plain_text_is_german() {
        assert_eq!(
            plain(&[&stats(5_210.0, 940.4)], FROM, TO),
            "5,2 km, 940 m Aufstieg, 07:10 bis 16:40 Uhr"
        );
    }

    #[test]
    fn plain_text_adds_up_the_tours_of_a_day() {
        assert_eq!(
            plain(&[&stats(5_000.0, 6.0), &stats(1_300.0, 6.0)], None, None),
            "6,3 km, 12 m Aufstieg"
        );
    }

    #[test]
    fn plain_text_leaves_out_what_is_unknown() {
        assert_eq!(plain(&[], FROM, TO), "07:10 bis 16:40 Uhr");
        assert_eq!(plain(&[], None, None), "");
        assert_eq!(plain(&[&stats(9.9, 9.9)], None, None), "");
        assert_eq!(
            plain(&[&stats(12_000.0, 9.9)], FROM, TO),
            "12,0 km, 07:10 bis 16:40 Uhr"
        );
    }

    #[test]
    fn a_short_way_is_never_none_at_all() {
        assert_eq!(plain(&[&stats(10.0, 0.0)], None, None), "10 m");
        assert_eq!(plain(&[&stats(49.9, 0.0)], None, None), "50 m");
        assert_eq!(plain(&[&stats(50.0, 0.0)], None, None), "0,1 km");
    }

    #[test]
    fn a_single_moment_is_no_span() {
        assert_eq!(plain(&[], FROM, FROM), "07:10 Uhr");
    }

    #[test]
    fn an_own_name_is_the_title_a_given_one_is_not() {
        for (name, expected) in [
            ("Rund um den See", "Rund um den See"),
            ("2026-11-29 13:31 Wandern", "Wandern am 29. November 2026"),
            // The activity was changed later.
            ("2026-11-29 13:31 Rad", "Wandern am 29. November 2026"),
            ("2026-11-29 13:31", "Wandern am 29. November 2026"),
            // The user wrote these.
            ("2026-11-29 13:31 Zum See", "2026-11-29 13:31 Zum See"),
            ("2026-11-29 Wandern", "2026-11-29 Wandern"),
            ("2026-11-29 1331 Rad", "2026-11-29 1331 Rad"),
        ] {
            assert_eq!(title(&named(name)), expected, "{name}");
        }
    }

    #[test]
    fn a_tour_without_a_name_is_called_by_activity_and_day() {
        let of = |tour: Tour| {
            title(&Source {
                tours: vec![tour],
                ..Source::default()
            })
        };
        // 23:30 UTC, an hour ahead: already the next day.
        let mut late = tour(1, &[DAY - HOUR / 2]);
        late.offset_min = 60;
        assert_eq!(of(late.clone()), "Wandern am 2. Januar 1970");
        late.activity = Activity::Other;
        assert_eq!(of(late), "Tour am 2. Januar 1970");
        assert_eq!(of(tour(1, &[])), "Wandern");
        assert_eq!(title(&named(" ")), "Wandern");
    }

    #[test]
    fn the_title_of_the_source_comes_first() {
        let mut source = named("Rund um den See");
        source.title = Some("Sommer".into());
        assert_eq!(title(&source), "Sommer");
        source.title = Some(" ".into());
        assert_eq!(title(&source), "Rund um den See");
        source.tours.push(tour(2, &[]));
        assert_eq!(title(&source), "Touren");
        assert_eq!(title(&Source::default()), "Fotobuch");
    }

    #[test]
    fn the_rows_of_a_route_leave_out_what_is_unknown() {
        let known = TrackStats {
            total_time_s: 5_400.0,
            max_ele_m: Some(1_203.6),
            ..stats(5_210.0, 940.4)
        };
        let shown = rows(&known);
        let shown: Vec<(&str, &str)> = shown.iter().map(|(a, b)| (&**a, &**b)).collect();
        assert_eq!(
            shown,
            [
                ("Strecke", "5,2 km"),
                ("Aufstieg", "940 m"),
                ("Dauer", "1:30 Stunden"),
                ("Höchster Punkt", "1204 m"),
            ]
        );
        assert!(rows(&TrackStats::default()).is_empty());
        // Less than half a minute would read 0:00.
        let blink = TrackStats {
            total_time_s: 20.0,
            ..TrackStats::default()
        };
        assert!(rows(&blink).is_empty());
        let coast = TrackStats {
            max_ele_m: Some(-0.3),
            ..TrackStats::default()
        };
        assert_eq!(rows(&coast)[0].1, "0 m");
    }
}
