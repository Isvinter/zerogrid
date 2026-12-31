//! Which place stands below the photos of a page.

use super::*;
use crate::calendar::Cut;
use crate::review::testing::{at, photo};
use crate::review::{ChapterKind, DayKind, Named, OUTLINE_VERSION, OutlineDay, PlaceKind};
use crate::review::{PlannedChapter, PlannedPage, PlannedPages};

const VILLAGE: &str = "Beispieldorf";
const TOWN: &str = "Musterstadt";
const PEAK: &str = "Beispielkogel, 2.104 m";

/// A day of August with what was reached on it, and its photos: what the strip of each
/// says, and whether its place is known.
struct Day<'a>(
    u8,
    &'a [(&'a str, PlaceKind)],
    &'a [(Option<&'a str>, bool)],
);

/// The place below a page with all photos of the days.
fn placed(days: &[Day]) -> String {
    let (mut input, mut named) = (ReviewInput::default(), Named::default());
    let (mut all, mut chapter_days) = (Vec::new(), Vec::new());
    for Day(day, reached, photos) in days {
        let mut of_day = Vec::new();
        for (strip, has_place) in *photos {
            let id = 1 + input.photos.len() as u128;
            let place = has_place.then(|| km(100.0));
            let photo = photo(id, at(date(8, *day), 600), place);
            let id = photo.offer.id;
            named.strip.extend(strip.map(|strip| (id, strip.into())));
            input.photos.push(photo);
            of_day.push(id);
        }
        let places = reached.iter().map(|(name, kind)| Place {
            name: name.split(',').next().unwrap().into(),
            kind: *kind,
            at: km(100.0),
            ele: name.contains(',').then_some(2104),
        });
        named.days.push((date(8, *day), places.collect()));
        all.extend(of_day.iter().copied());
        chapter_days.push(OutlineDay {
            date: date(8, *day),
            what: DayKind::Mountains,
            tours: Vec::new(),
            flights: Vec::new(),
            photos: of_day,
            ticked: true,
        });
    }
    let outline = Outline {
        version: OUTLINE_VERSION,
        chapters: vec![Chapter {
            id: Uuid::from_u128(1),
            kind: ChapterKind::Group,
            title: "Geheimtitel".into(),
            keywords: String::new(),
            ticked: true,
            days: chapter_days,
        }],
        between: Vec::new(),
        loose: Vec::new(),
        hints: Vec::new(),
    };
    let plan = PlannedPages {
        cover: None,
        numbers: None,
        chapters: vec![PlannedChapter {
            opener: None,
            pages: vec![PlannedPage {
                cut: Cut::of(all.len())[0],
                photos: all,
            }],
            spare: Vec::new(),
        }],
    };
    let source = Source {
        order: &order(ReviewKind::Mixed),
        outline: &outline,
        input: &input,
        named: &named,
        dir: Path::new(""),
    };
    let review = source.filled(plan, BTreeMap::new(), None, Vec::new());
    review.chapters[0].pages[0].place.clone()
}

const THERE: bool = true;
const UNKNOWN: bool = false;

#[test]
fn a_page_of_several_days_names_only_what_half_of_its_photos_belong_to() {
    let elsewhere = |none: usize| {
        let bare = vec![(None, THERE); none];
        let days = [Day(20, &[], &[(Some(VILLAGE), THERE)]), Day(24, &[], &bare)];
        placed(&days)
    };
    assert_eq!(elsewhere(1), VILLAGE);
    assert_eq!(elsewhere(2), "");
    assert_eq!(elsewhere(3), "");
}

/// It was in the village by its strip, but the day was on the peak.
#[test]
fn what_a_day_reached_is_that_of_its_photos() {
    let peak = [(PEAK, PlaceKind::Peak)];
    let on_it = [(Some(PEAK), THERE), (Some(TOWN), THERE)];
    let days = |other| [Day(20, &peak, &on_it), Day(24, &[], other)];
    let other = [(Some(VILLAGE), THERE), (None, THERE)];
    assert_eq!(placed(&days(&other)), PEAK);
    let more = [(Some(VILLAGE), THERE), (Some(VILLAGE), THERE)];
    // Of as many the first.
    assert_eq!(placed(&days(&more)), PEAK);
    // A town of the day is not that of all its photos.
    let town = [(TOWN, PlaceKind::Town)];
    let in_town = [(Some(TOWN), THERE), (None, THERE)];
    assert_eq!(
        placed(&[Day(20, &town, &in_town), Day(24, &[], &other)]),
        ""
    );
}

#[test]
fn a_photo_without_a_place_belongs_to_the_only_one_of_its_day() {
    let peak = (PEAK, PlaceKind::Peak);
    let photos = [(Some(PEAK), THERE), (None, UNKNOWN)];
    let bare = [(None, THERE); 2];
    let page =
        |reached: &[(&str, PlaceKind)]| placed(&[Day(20, reached, &photos), Day(24, &[], &bare)]);
    assert_eq!(page(&[peak]), PEAK);
    assert_eq!(page(&[peak, ("Musterhütte", PlaceKind::Hut)]), "");
}

#[test]
fn a_page_of_one_day_keeps_what_was_reached() {
    let bare = (None, THERE);
    for (name, kind) in [
        (PEAK, PlaceKind::Peak),
        ("Beispieljoch, 2.104 m", PlaceKind::Pass),
        ("Musterhütte", PlaceKind::Hut),
    ] {
        let photos = [(Some(name), THERE), (None, UNKNOWN), (None, UNKNOWN)];
        let more = [(name, kind), (VILLAGE, PlaceKind::Town)];
        assert_eq!(placed(&[Day(20, &more, &photos)]), name);
    }
    // A town as on any page.
    let town = [(TOWN, PlaceKind::Town)];
    let photos = [(Some(TOWN), THERE), bare, bare];
    assert_eq!(placed(&[Day(20, &town, &photos)]), "");
    assert_eq!(placed(&[Day(20, &town, &photos[..2])]), TOWN);
}
