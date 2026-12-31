//! What tells where home is, also of the time beside the period.

use core_book::Shows;
use core_book::review::{
    ChapterKind, Extent, Ground, Heights, Outline, Place, PlaceKind, ReviewKind, ReviewOrder,
    name_places, outline,
};

use super::*;

/// 300 km to the north.
const BEACH: [f64; 2] = [49.7, 11.0];

/// The town 1 km from home and the one at the beach.
struct Towns;

impl Ground for Towns {
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place> {
        let town = |name: &str, at| Place {
            name: name.into(),
            kind: PlaceKind::Town,
            at,
            ele: None,
        };
        let towns = [
            town("Heimdorf", beside(HERE, 1_000.0)),
            town("Musterstrand", beside(BEACH, 500.0)),
        ];
        let away = |place: &Place| {
            let [lat, lon] = [place.at[0] - at[0], place.at[1] - at[1]].map(|d| d * M_PER_DEG);
            lat.hypot(lon * at[0].to_radians().cos())
        };
        towns
            .into_iter()
            .filter(|town| away(town) <= within_m)
            .collect()
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

/// One photo with a place on each of these days, `month` as "2026:06", when a ride that
/// begins at 8:00 UTC is still near.
fn days(s: &Setup, folder: &str, month: &str, count: usize, place: [f64; 2]) {
    let times: Vec<(String, String)> = (1..=count)
        .map(|day| {
            (
                format!("{folder}-{day}.jpg"),
                format!("{month}:{day:02} 10:02:00"),
            )
        })
        .collect();
    let photos = times.iter().map(|(name, taken)| {
        let says = Says {
            taken: Some(taken),
            place: Some(place),
            ..Says::default()
        };
        (name.as_str(), says)
    });
    s.folder(folder, &photos.collect::<Vec<_>>());
}

fn outlined(input: &ReviewInput) -> Outline {
    let order = ReviewOrder {
        from: date("2026-01-01"),
        to: date("2026-12-31"),
        kind: ReviewKind::Outdoor,
        extent: Extent::Normal,
        persons: Vec::new(),
        title: String::new(),
        below: String::new(),
    };
    outline(input, &order)
}

fn is_unsure(outline: &Outline) -> bool {
    outline
        .hints
        .iter()
        .any(|hint| hint.starts_with("Das Zuhause"))
}

/// Of the year alone the beach would be home, the holiday no chapter, and the book would
/// name the town where the user lives.
#[test]
fn a_long_holiday_is_away_and_the_town_of_home_in_no_book() {
    let s = Setup::new();
    days(&s, "home", "2026:03", 6, HERE);
    days(&s, "beach", "2026:08", 10, BEACH);
    // By bike at the beach, and once at home with a photo that would have a strip.
    for day in 1..=10 {
        let points = section(
            utc(&format!("2026-08-{day:02}T08:00:00Z")),
            BEACH,
            &[(15.0, 90)],
        );
        s.import(Activity::Bike, points);
    }
    let names = |input: &ReviewInput| {
        let mut input = input.clone();
        // As a model said.
        let photos = input.photos.iter_mut();
        photos.for_each(|photo| photo.offer.shows = Some(Shows::Landscape));
        let outline = outlined(&input);
        let named = name_places(&input, &outline, &Towns);
        let strips: Vec<String> = named.strip.values().cloned().collect();
        let journeys = outline.chapters.iter();
        let journeys = journeys.filter(|chapter| chapter.kind == ChapterKind::Journey);
        (journeys.count(), strips, is_unsure(&outline))
    };
    let (journeys, ..) = names(&s.gather(&of_2026()));
    assert_eq!(journeys, 0);

    for (folder, month, count) in [
        ("a", "2025:05", 28),
        ("b", "2025:07", 28),
        ("c", "2027:02", 28),
    ] {
        days(&s, folder, month, count, HERE);
    }
    let input = s.gather(&of_2026());
    let (journeys, strips, unsure) = names(&input);
    assert_eq!(journeys, 1);
    assert!(
        strips.iter().any(|strip| strip == "Musterstrand"),
        "{strips:?}"
    );
    assert!(strips.iter().all(|strip| strip != "Heimdorf"), "{strips:?}");
    assert!(!unsure);
    // Nothing of the other years is in the review.
    assert_eq!((input.photos.len(), input.tours.len()), (16, 10));
}

#[test]
fn who_moved_before_the_period_lives_where_they_are_now() {
    let s = Setup::new();
    days(&s, "old", "2025:05", 28, BEACH);
    days(&s, "new", "2026:03", 28, HERE);
    let outline = outlined(&s.gather(&of_2026()));
    assert!(outline.chapters.is_empty() && !is_unsure(&outline));
    // As often at the old one: nobody can tell.
    days(&s, "older", "2025:06", 28, BEACH);
    assert!(is_unsure(&outlined(&s.gather(&of_2026()))));
}

#[test]
fn what_is_around_is_of_a_year_before_and_after_and_not_in_the_review() {
    let s = Setup::new();
    let own = s.walk("2026-06-10T08:00:00Z", 60);
    let before = s.walk("2025-06-10T08:00:00Z", 60);
    s.walk("2024-12-30T08:00:00Z", 60);
    s.walk("2028-01-02T08:00:00Z", 60);
    s.flight("2025-06-11", None, None);
    let place = beside(HERE, 9_000.0);
    let says = Says {
        place: Some(place),
        ..Says::default()
    };
    let time = Some(utc("2025-06-10T08:30:00Z"));
    s.attach_as(before, "a.jpg", &says, MediaSource::Library, time);
    let input = s.gather(&of_2026());
    assert_eq!(input.tours.len(), 1);
    assert_eq!(input.tours[0].id, own);
    let around = input.around.iter();
    let mut around: Vec<_> = around.map(|b| (b.day, b.at, b.begin, b.within)).collect();
    around.sort_by_key(|(.., begin, _)| *begin);
    let day = date("2025-06-10");
    assert_eq!(
        around,
        [(day, place, false, false), (day, HERE, true, false)]
    );

    // What the user leaves out of the review tells all the same where home is.
    let asked = Asked {
        tours: false,
        ..of_2026()
    };
    let input = s.gather(&asked);
    assert!(input.tours.is_empty());
    let own = (date("2026-06-10"), HERE, true, true);
    let around = input.around.iter();
    let around: Vec<_> = around.map(|b| (b.day, b.at, b.begin, b.within)).collect();
    assert!(around.len() == 3 && around.contains(&own));
}
