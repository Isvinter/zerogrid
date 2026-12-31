#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use core_book::calendar::Offer;
use core_book::review::{Extent, OUTLINE_VERSION, PhotoFrom, ReviewPhoto};
use core_book::{LocalTime, Shows};
use core_track::Activity;
use time::{Date, Month};

use super::*;

const EMMA: Uuid = Uuid::from_u128(9);
const OMA: Uuid = Uuid::from_u128(3);
const PAUL: Uuid = Uuid::from_u128(5);

fn photo(id: u128, persons: &[Uuid]) -> ReviewPhoto {
    ReviewPhoto {
        offer: Offer {
            id: Uuid::from_u128(id),
            file: PathBuf::from("/geheim/bild.jpg"),
            taken: LocalTime(1_900_000_000_000),
            persons: persons.to_vec(),
            faces: Vec::new(),
            people: 0,
            shows: Some(Shows::Landscape),
        },
        place: None,
        words: Vec::new(),
        sentence: "Geheimsatz".into(),
        from: PhotoFrom::None,
        always_outdoor: false,
    }
}

fn date(month: Month, day: u8) -> Date {
    Date::from_calendar_date(2030, month, day).unwrap()
}

fn day(date: Date, what: DayKind, photos: usize) -> OutlineDay {
    OutlineDay {
        date,
        what,
        tours: Vec::new(),
        flights: Vec::new(),
        photos: (0..photos as u128).map(Uuid::from_u128).collect(),
        ticked: true,
    }
}

fn chapter(kind: ChapterKind, days: Vec<OutlineDay>) -> Chapter {
    Chapter {
        id: Uuid::nil(),
        kind,
        title: "Titel ohne Karte".into(),
        keywords: "Geheimwort".into(),
        ticked: true,
        days,
    }
}

fn listed(kind: ReviewKind) -> Vec<String> {
    let input = ReviewInput {
        photos: vec![
            photo(1, &[PAUL, OMA]),
            photo(2, &[EMMA]),
            photo(3, &[EMMA, PAUL]),
            photo(4, &[EMMA]),
        ],
        ..ReviewInput::default()
    };
    let ski = [10, 17, 24].map(|n| day(date(Month::January, n), DayKind::Ski, 20));
    let bike = DayKind::Tour(Activity::Bike);
    let outline = Outline {
        version: OUTLINE_VERSION,
        chapters: vec![
            chapter(ChapterKind::Group, ski.to_vec()),
            chapter(
                ChapterKind::Journey,
                vec![
                    day(date(Month::August, 3), bike, 5),
                    day(date(Month::August, 4), DayKind::Away, 1),
                ],
            ),
            chapter(
                ChapterKind::Month {
                    year: 2030,
                    month: 10,
                },
                vec![day(date(Month::October, 5), DayKind::Home, 4)],
            ),
        ],
        between: Vec::new(),
        loose: vec![day(date(Month::May, 1), DayKind::Mountains, 3)],
        hints: Vec::new(),
    };
    let order = ReviewOrder {
        from: date(Month::January, 1),
        to: date(Month::December, 31),
        kind,
        extent: Extent::Normal,
        persons: Vec::new(),
        title: "Geheimjahr".into(),
        below: "Geheimzeile".into(),
    };
    let titles = ["Auf Ski im Januar", "Beispieljoch", "Oktober"].map(str::to_owned);
    let list = List {
        order: &order,
        outline: &outline,
        titles: &titles,
        input: &input,
        pages: Some(40),
        persons: &persons(&input),
        folders: &[120, 1],
        remarks: &["2 Touren fallen auf".to_owned()],
    };
    list.lines()
}

#[test]
fn chapters_days_persons_and_folders_are_listed() {
    let lines = listed(ReviewKind::Mixed);
    assert_eq!(
        lines[0],
        "Rückblick 2030 · Gemischt · 3 Kapitel · etwa 40 Seiten"
    );
    let expected = "
1  Auf Ski im Januar   10. – 24. Januar                       60 Fotos
     10. Januar        Skitag             ohne Aufzeichnung   20 Fotos
     17. Januar        Skitag             ohne Aufzeichnung   20 Fotos
     24. Januar        Skitag             ohne Aufzeichnung   20 Fotos

2  Beispieljoch        3. – 4. August                          6 Fotos
     3. August         Radtour                                 5 Fotos
     4. August         Tag unterwegs                            1 Foto

3  Oktober             5. Oktober                              4 Fotos

In keinem Kapitel: 1 Tag draußen ohne Aufzeichnung

Zu beachten:
  2 Touren fallen auf

Personen auf den Fotos dieses Jahres, zu wählen mit --person <Nummer>:
  1: 3 Fotos
  2: 2 Fotos
  3: 1 Foto

Fotoordner, ganz als draußen zu zählen mit --ordner-outdoor <Nummer>:
  1: 120 Fotos
  2: 1 Foto";
    assert_eq!(lines[1..].join("\n"), expected);
}

#[test]
fn a_book_for_the_family_counts_nothing() {
    let lines = listed(ReviewKind::Family);
    assert!(lines[0].contains("· Familie ·"));
    assert!(!lines.iter().any(|line| line.contains("In keinem Kapitel")));
}

#[test]
fn whoever_is_on_most_photos_is_number_one() {
    let input = ReviewInput {
        photos: vec![photo(1, &[PAUL, OMA]), photo(2, &[EMMA]), photo(3, &[EMMA])],
        ..ReviewInput::default()
    };
    // Of as many the one with the lower id.
    assert_eq!(persons(&input), [(EMMA, 2), (OMA, 1), (PAUL, 1)]);
}
