//! The table of the tours without photos and notes, and their ways beside it.

use super::pages::{CAPTION_GAP, HEADING_HEIGHT, Item, What, item, rect, text};
use super::route::{HEADING_TOP, IN_ROW, MAP, ROW, ROW_TEXT, ROWS_TOP, RULE, track};
use crate::book::Route;
use crate::templates::Rect;
use crate::texts;

/// The table is as wide as a map; the names have what the other columns leave.
const LEFT: f32 = MAP.x;
const DATE_WIDTH: f32 = 30.0;
/// The numbers, by their labels among the rows of a route.
const VALUES: [(&str, f32); 3] = [
    (texts::DISTANCE, 27.0),
    (texts::ASCENT, 27.0),
    (texts::DURATION, 38.0),
];
const GAP: f32 = 4.0;

/// The room for the ways, as low as a full table, and the name below each: a
/// long one has a second line, in the gap to the next field.
const WAYS: Rect = rect(317.0, 24.0, 257.0, 156.0);
const FIELD_GAP: f32 = 7.0;
const NAME_HEIGHT: f32 = 4.5;
const TWO_LINES: f32 = 9.0;

/// `others`: whether further tours have pages of their own.
pub(super) fn table_items(tours: &[&Route], others: bool) -> Vec<Item> {
    let heading = if others {
        "Weitere Touren"
    } else {
        "Die Touren"
    };
    let place = rect(LEFT, HEADING_TOP, MAP.w, HEADING_HEIGHT);
    let mut items = vec![text("heading", place, heading)];
    let head = [("name", "Datum"), ("name", "Tour")];
    let head = head
        .into_iter()
        .chain(VALUES.map(|(label, _)| ("column", label)));
    items.extend(row(ROWS_TOP - ROW, head));
    for (i, tour) in tours.iter().enumerate() {
        let known = |label| {
            let mut rows = tour.rows.iter();
            rows.find(|(of, _)| of == label)
                .map_or("", |(_, value)| value)
        };
        let texts = [("name", tour.date.as_str()), ("entry", tour.name.as_str())];
        let values = VALUES.map(|(label, _)| ("value", known(label)));
        items.extend(row(
            ROWS_TOP + ROW * i as f32,
            texts.into_iter().chain(values),
        ));
    }
    items.extend(ways(tours));
    items
}

/// A line of the table with the rule below it: style and text of each column.
fn row<'a>(y: f32, texts: impl Iterator<Item = (&'static str, &'a str)>) -> Vec<Item> {
    let numbers: f32 = VALUES.iter().map(|(_, w)| GAP + w).sum();
    let name = MAP.w - DATE_WIDTH - numbers;
    let mut x = LEFT;
    let mut items = Vec::new();
    let columns = [(DATE_WIDTH, 0.0), (name, GAP)];
    let columns = columns.into_iter().chain(VALUES.map(|(_, w)| (w, GAP)));
    for ((style, words), (w, gap)) in texts.zip(columns) {
        if !words.is_empty() {
            items.push(text(style, rect(x, y + IN_ROW, w, ROW_TEXT), words));
        }
        x += w + gap;
    }
    items.push(item(rect(LEFT, y + ROW, MAP.w, RULE), What::Rule));
    items
}

/// The ways as lines in fields of one size, as large as the page allows.
fn ways(tours: &[&Route]) -> Vec<Item> {
    let shown: Vec<&&Route> = tours
        .iter()
        .filter(|tour| tour.line.iter().any(|section| !section.is_empty()))
        .collect();
    let size = |columns: usize| {
        let rows = shown.len().div_ceil(columns);
        let share = |whole: f32, n: usize| (whole + FIELD_GAP) / n as f32 - FIELD_GAP;
        let below = CAPTION_GAP + NAME_HEIGHT;
        (share(WAYS.w, columns), share(WAYS.h, rows) - below)
    };
    // The one with the longest short side; of equal ones the widest, that is
    // with the fewest columns, as the last of the best wins.
    let side = |&columns: &usize| {
        let (w, h) = size(columns);
        w.min(h)
    };
    let best = (1..=shown.len())
        .rev()
        .max_by(|a, b| side(a).total_cmp(&side(b)));
    let Some(columns) = best else {
        return Vec::new();
    };
    let (w, h) = size(columns);
    let mut items = Vec::new();
    for (i, tour) in shown.into_iter().enumerate() {
        let (column, row) = ((i % columns) as f32, (i / columns) as f32);
        let field = rect(
            WAYS.x + column * (w + FIELD_GAP),
            WAYS.y + row * (h + CAPTION_GAP + NAME_HEIGHT + FIELD_GAP),
            w,
            h,
        );
        items.extend(track(&tour.line, field));
        let below = rect(field.x, field.y + h + CAPTION_GAP, w, TWO_LINES);
        items.push(text("way", below, &tour.name));
    }
    items
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use tempfile::TempDir;

    use super::super::pages::FOLD;
    use super::super::tests::{self, inside_page, nothing_overlaps, sample, set, texts};
    use super::*;
    use crate::book::tests::{DAY, HOUR, tour};
    use crate::book::{Book, Spread};
    use crate::render::{Purpose, part_key, typeset};
    use crate::source::Source;
    use crate::templates::Part;

    /// A book of tours of which there is nothing but the way.
    fn bare(tours: usize) -> (Book, TempDir) {
        let tours = (0..tours).map(|i| {
            let start = i as i64 * DAY + 8 * HOUR;
            let mut tour = tour(i as u128 + 1, &[start, start + HOUR + i as i64 * 60_000]);
            tour.name = Some(format!("Weg {}", i + 1));
            tour.stats.distance_m = 5_000.0 + 1_000.0 * i as f64;
            tour.stats.ascent_m = 300.0 + 10.0 * i as f64;
            tour
        });
        sample(&Source {
            tours: tours.collect(),
            ..Source::default()
        })
    }

    #[test]
    fn the_table_names_every_tour_once() {
        let t = set(&bare(5));
        assert_eq!(t.pages(), 4);
        assert_eq!(t.warnings(), [""; 0]);
        let (left, right) = (tests::text(&t, 1), tests::text(&t, 2));
        assert!(
            left.starts_with("Die Touren|Datum|Tour|Strecke|Aufstieg|Dauer|"),
            "{left}"
        );
        let rows: String = (1..=5)
            .map(|day| {
                let (km, m, minutes) = (day + 4, 290 + 10 * day, day - 1);
                format!("|0{day}.01.1970|Weg {day}|{km},0 km|{m} m|1:0{minutes} Stunden")
            })
            .collect();
        assert!(left.ends_with(&rows), "{left}");
        assert_eq!(right, "Weg 1|Weg 2|Weg 3|Weg 4|Weg 5");
    }

    #[test]
    fn the_numbers_are_those_of_a_page_of_its_own() {
        let mut sample = bare(2);
        let in_table = tests::text(&set(&sample), 1);
        sample.0.spreads = vec![Spread::Route {
            route: 0,
            left_out: false,
        }];
        let own = tests::text(&set(&sample), 2);
        for (label, value) in &sample.0.routes[0].rows {
            assert!(own.contains(&format!("{label}|{value}")), "{own}");
            assert!(in_table.contains(&format!("|{value}")), "{in_table}");
        }
        assert_eq!(sample.0.routes[0].rows.len(), 3);
    }

    #[test]
    fn beside_ways_of_their_own_these_are_further_tours() {
        let mut sample = bare(3);
        sample.0.spreads.insert(
            0,
            Spread::Route {
                route: 0,
                left_out: false,
            },
        );
        let t = set(&sample);
        assert!(
            tests::text(&t, 3).starts_with("Weitere Touren|"),
            "{}",
            tests::text(&t, 3)
        );
    }

    #[test]
    fn what_is_unknown_stays_blank() {
        let mut sample = bare(3);
        let [first, second, _] = &mut sample.0.routes[..] else {
            unreachable!()
        };
        first.rows.remove(0);
        first.date.clear();
        first.line.clear();
        second.rows.remove(1);
        let t = set(&sample);
        let left = tests::text(&t, 1);
        assert!(
            left.contains("|Dauer|Weg 1|300 m|1:00 Stunden|02.01.1970|Weg 2|6,0 km|1:01 Stunden|"),
            "{left}"
        );
        // Without a point it has no field.
        assert_eq!(tests::text(&t, 2), "Weg 2|Weg 3");
        // The heights stand in one column, whatever is missing before them.
        let start_of = |value: &str| {
            let texts = texts(&t, 1);
            let (_, area) = texts.iter().find(|(t, _)| t.text == value).unwrap();
            area[2]
        };
        assert!((start_of("300 m") - start_of("320 m")).abs() < 0.01);
    }

    #[test]
    fn long_names_stay_in_their_column() {
        for name in ["W".repeat(80), "WWWW ".repeat(16)] {
            let mut sample = bare(12);
            for route in &mut sample.0.routes {
                route.name = name.clone();
                route.rows = vec![
                    ("Strecke".into(), "1234,5 km".into()),
                    ("Aufstieg".into(), "123456 m".into()),
                    ("Dauer".into(), "1234:56 Stunden".into()),
                ];
            }
            let t = typeset(&sample.0, sample.1.path(), Purpose::Print).unwrap();
            nothing_overlaps(&t);
            // Twelve rows; three rows of fields.
            for (page, lines) in [(1, 12), (2, 6)] {
                assert!(inside_page(&t, page));
                assert_eq!(tests::text(&t, page).matches('…').count(), 12);
                // One line each, and two below a way.
                let names = texts(&t, page).into_iter();
                let names = names.filter(|(t, _)| t.text.contains('W'));
                let tops = names.map(|(_, area)| (100.0 * area[1]).round() as i64);
                assert_eq!(tops.collect::<BTreeSet<_>>().len(), lines);
            }
            assert!(tests::text(&t, 1).contains("1234:56 Stunden"));
            // On one line with the numbers, though it is smaller.
            let baseline = |sign: &str| {
                let texts = texts(&t, 1).into_iter();
                let mut texts = texts.filter(|(t, _)| t.text.contains(sign));
                let (text, [_, top, ..]) = texts.next().unwrap();
                top + 0.75 * text.size.to_mm()
            };
            assert!((baseline("W") - baseline("km")).abs() < 0.01);
        }
    }

    #[test]
    fn a_long_name_is_whole_below_its_way() {
        let long = "Vom Bahnhof über den Höhenweg zur Alm und am Bach zurück";
        for n in [2, 7, 12] {
            let mut sample = bare(n);
            sample.0.routes[1].name = long.into();
            let t = set(&sample);
            nothing_overlaps(&t);
            assert!(inside_page(&t, 2));
            let names = tests::text(&t, 2).replace(" |", "|").replace('|', " ");
            assert!(names.contains(long), "{n}: {names}");
            // Its first line stands on that of the names beside it.
            let texts = texts(&t, 2);
            let baseline = |words: &str| {
                let mut texts = texts.iter();
                let (text, area) = texts.find(|(t, _)| t.text.starts_with(words)).unwrap();
                area[1] + 0.75 * text.size.to_mm()
            };
            assert!((baseline("Weg 1") - baseline("Vom")).abs() < 0.01, "{n}");
        }
    }

    #[test]
    fn the_ways_share_the_page_without_touching() {
        for n in 1..=12 {
            let book = bare(n).0;
            let tours: Vec<&Route> = book.routes.iter().collect();
            let items = table_items(&tours, false);
            // Each with the name below it.
            let on_right = |item: &&Item| item.x >= FOLD;
            let ways: Vec<&Item> = items
                .iter()
                .filter(|item| matches!(item.what, What::Track { .. }))
                .collect();
            assert_eq!(ways.len(), n);
            assert_eq!(items.iter().filter(on_right).count(), 2 * n);
            let all: Vec<&Item> = items.iter().filter(on_right).collect();
            for (i, a) in all.iter().enumerate() {
                assert!(a.x >= FOLD + 8.0 && a.x + a.w <= 2.0 * FOLD - 8.0);
                assert!(a.y >= 8.0 && a.y + a.h <= 202.0);
                for b in &all[i + 1..] {
                    let apart = a.x + a.w <= b.x
                        || b.x + b.w <= a.x
                        || a.y + a.h <= b.y
                        || b.y + b.h <= a.y;
                    assert!(apart, "{n}: {} {} / {} {}", a.x, a.y, b.x, b.y);
                }
            }
            let least = match n {
                1 => 140.0,
                2 => 110.0,
                3..=6 => 60.0,
                _ => 38.0,
            };
            assert!(ways[0].w.min(ways[0].h) >= least, "{n}: {}", ways[0].h);
        }
    }

    #[test]
    fn a_change_of_a_tour_changes_its_table() {
        let mut book = bare(3).0;
        let key = |book: &Book| part_key(book, Part::Spread(0));
        let before = key(&book);
        book.routes[1].name = "Anders".into();
        assert_ne!(key(&book), before);
        let Spread::Tours { routes, .. } = &mut book.spreads[0] else {
            unreachable!()
        };
        routes.push(7);
        assert!(crate::preview(&book, std::path::Path::new(""), Part::Spread(0), 50.0).is_err());
    }
}
