//! What is written on the pages.

use super::*;
use crate::calendar::lettering::{Line, Part, width};
use crate::calendar::no_room;
use crate::render::tests::{inside_page, missing_glyphs, texts};

/// A page with nothing but these lines.
fn set_lines(lines: Vec<Line>) -> Typeset {
    let page = Leaf {
        colour: "#ffffff".to_owned(),
        photos: Vec::new(),
        lines,
        dots: Vec::new(),
        warm: "#ffffff".to_owned(),
    };
    let data = Data {
        title: String::new(),
        bleed: 0.0,
        pages: vec![page],
    };
    compose(&data, HashMap::new()).unwrap()
}

#[test]
fn all_writing_keeps_its_distance_from_the_edge() {
    let mut sample = sample();
    let names = ["Emma", "Opa", "Oma", "Paul", "Emma", "Opa", "Oma", "Paul"];
    for month in 1..=12 {
        for (at, name) in names.iter().enumerate() {
            let id = u128::from(month) * 100 + at as u128;
            sample
                .0
                .own
                .push(birthday(id, name, (month, 3 * at as u8 + 1)));
        }
    }
    let long = "Maximiliane-Alexandra von und zu der Hohenstein-Burghausen X";
    sample.0.own.push(birthday(9999, long, (9, 30)));
    let t = typeset(&sample, Purpose::Screen);
    assert_eq!(missing_glyphs(&t), 0);
    for page in 0..13 {
        assert!(inside_page(&t, page), "{page}");
        // Entries do not run into the name of the month.
        let texts = texts(&t, page);
        let title: Vec<_> = texts.iter().filter(|(t, _)| t.size.to_mm() > 9.0).collect();
        if page == 0 {
            continue;
        }
        let end = title.iter().map(|(_, at)| at[2]).fold(0.0, f64::max);
        let entries = texts
            .iter()
            .filter(|(t, at)| at[1] < 180.0 && t.size.to_mm() < 5.0);
        assert!(entries.clone().count() > 0);
        assert!(entries.clone().all(|(_, at)| at[0] > end + 5.0), "{page}");
        // They end where the days do.
        let right = entries.map(|(_, at)| at[2]).fold(0.0, f64::max);
        assert!((right - 287.0).abs() < 0.05, "{right}");
    }
    assert_eq!(no_room(&sample.0), []);
}

#[test]
fn a_text_is_no_wider_than_reckoned() {
    let texts = [
        "Geburtstag Emma",
        "Tag der Deutschen Einheit",
        "Christi Himmelfahrt",
        "AVATAR Yvonne Ty.",
        "Maximiliane-Alexandra von und zu der Hohenstein",
        "Оля и Юрий",
        "Łukasz Çağla Nguyễn",
        "fi ffi fl ij IJ Ta Te To Wa We P. T. r. f) (j",
        "11. 17. 21. 31.",
        "Buß- und Bettag",
    ];
    let mut lines = Vec::new();
    for (at, text) in texts.iter().enumerate() {
        for bold in [false, true] {
            lines.push(Line {
                x: 10.0,
                y: 10.0 + 8.0 * (2 * at + usize::from(bold)) as f32,
                anchor: 0.0,
                parts: vec![Part {
                    text: (*text).to_owned(),
                    size: 4.6,
                    bold,
                    ink: "#000000".to_owned(),
                    gap: 0.0,
                }],
            });
        }
    }
    let reckoned: Vec<f64> = lines
        .iter()
        .map(|line| f64::from(4.6 * width(&line.parts[0].text, line.parts[0].bold)))
        .collect();
    let t = set_lines(lines);
    let found = self::texts(&t, 0);
    let mut seen = vec![0.0_f64; reckoned.len()];
    for (_, [left, top, right, _]) in found {
        // A text in two scripts comes in several pieces.
        let at = ((top + 0.75 * 4.6 - 10.0) / 8.0).round() as usize;
        assert!(left >= 9.99);
        seen[at] = seen[at].max(right - 10.0);
    }
    for (at, (seen, reckoned)) in seen.iter().zip(&reckoned).enumerate() {
        let text = texts[at / 2];
        assert!(*seen <= reckoned * 1.002, "{text}: {seen} {reckoned}");
        assert!(*seen >= reckoned * 0.9, "{text}: {seen} {reckoned}");
    }
}

#[test]
fn texts_are_printed_as_they_are() {
    let markup = r#"#panic() $x$ "a" \ *b* -- [c] @d <e> //f"#;
    let mut sample = sample();
    sample.0.title = markup.to_owned();
    sample.0.below = markup.to_owned();
    sample.0.own = vec![birthday(1, "#x *b* \"q\"", (8, 21))];
    let t = typeset(&sample, Purpose::Screen);
    let all = |page: usize| -> String {
        let texts = texts(&t, page);
        texts.iter().map(|(text, _)| text.text.as_str()).collect()
    };
    let without_blanks = |text: &str| text.replace(' ', "");
    assert_eq!(without_blanks(&all(0)), without_blanks(markup).repeat(2));
    assert!(all(2).contains("Geburtstag #x *b* \"q\""), "{}", all(2));
}

#[test]
fn the_cover_holds_any_title() {
    let mut sample = sample();
    let wide = sample.0.sheets[0].photos[0];
    for title in [
        "2028",
        "",
        "Unser schönes Familienjahr 2027/28",
        &"Mm nn ".repeat(40),
    ] {
        for below in ["Unser Jahr", "", &"Emma und Opa ".repeat(20)] {
            for photo in [sample.0.cover.photo, wide, None] {
                sample.0.title = title.to_owned();
                sample.0.below = below.to_owned();
                let mut calendar = sample.0.clone();
                calendar.cover.photo = photo;
                let t = set(&calendar, &[Page::Cover], sample.1.path(), DPI, 0.0).unwrap();
                assert!(inside_page(&t, 0));
                let place = page_fields(&calendar, Page::Cover)[0].0;
                let texts = texts(&t, 0);
                let from = f64::from(place.w) + 8.0;
                assert!(texts.iter().all(|(_, at)| at[0] >= from), "{title} {below}");
                let mut lines = texts.iter().map(|(_, [_, top, _, bottom])| (*top, *bottom));
                let first = lines.next();
                let end = lines.fold(first, |before, line| {
                    // One below the other; those in the same line are one.
                    assert!(
                        before.is_none_or(|b| line.0 >= b.0 - 0.01),
                        "{title} {below}"
                    );
                    Some(line)
                });
                assert!(end.is_none_or(|end| end.1 < 180.0));
            }
        }
    }
}
