//! The year on a map.

use super::*;
use crate::render::tests::{missing_glyphs, texts};
use crate::review::testing::{add_tour, at_home, date, outlined, tour, views};
use crate::review::{MapPage, Named, map::tests::beside, map_page, relief::tests::Drawn};
use core_track::Activity;

const HOME: [f64; 2] = crate::review::testing::HOME;

/// A review with a map: tours around home, a dot, and a window; all in `dir`.
pub(super) fn with_map(dir: &TempDir) -> Review {
    let mut input = at_home();
    for day in 1..8 {
        let ends = [beside(HOME, 0.0, -40.0), beside(HOME, 0.0, 40.0)];
        input
            .tours
            .push(tour(u128::from(day), Activity::Bike, date(5, day), ends));
        let far = [[60.0, 7.0], [60.2, 7.1]];
        if day < 4 {
            add_tour(
                &mut input,
                tour(10 + u128::from(day), Activity::Hike, date(8, day), far),
                4,
            );
        }
    }
    input
        .photos
        .extend(views(1, date(2, 3), 5, "Ski", beside(HOME, 45.0, 0.0)));
    let kind = ReviewKind::Outdoor;
    let outline = outlined(&input, kind);
    // It goes up to the east, so all is in the light.
    let ground = Drawn::new(256, |[x, _]: [f64; 2]| Some((x * 0.2) as f32));
    let map = map_page(
        kind,
        &input,
        &outline,
        &Named::default(),
        &ground,
        dir.path(),
    );
    let mut review = sample(kind);
    review.map = map.unwrap();
    review
}

fn map(review: &Review) -> &MapPage {
    review.map.as_ref().unwrap()
}

#[test]
fn a_map_is_a_page_behind_the_numbers() {
    let mut review = sample(ReviewKind::Outdoor);
    let dir = folder(&review);
    let (before, blanks) = (review.pages(), blank_pages(&review));
    review.map = with_map(&dir).map;
    assert_eq!(
        review.pages()[..3],
        [ReviewPage::Cover, ReviewPage::Numbers, ReviewPage::Map]
    );
    assert_eq!(review.pages().len(), before.len() + 1);
    assert_eq!((blanks, blank_pages(&review)), (1, 0));
    assert_eq!(review.page_name(ReviewPage::Map), "Das Jahr auf der Karte");
    let print = review_pdf(&review, dir.path(), Purpose::Print).unwrap();
    let print = lopdf::Document::load_mem(&print).unwrap();
    assert_eq!(print.get_pages().len(), 20);
    // The family has no numbers, but the map.
    review.order.kind = ReviewKind::Family;
    assert_eq!(review.pages()[..2], [ReviewPage::Cover, ReviewPage::Map]);
    // One stored before there were maps.
    let mut stored = serde_json::to_value(&review).unwrap();
    stored.as_object_mut().unwrap().remove("map");
    let old: Review = serde_json::from_value(stored).unwrap();
    assert!(old.map.is_none() && !old.pages().contains(&ReviewPage::Map));
}

#[test]
fn all_of_a_map_is_where_it_was_reckoned() {
    let dir = tempfile::tempdir().unwrap();
    let review = with_map(&dir);
    let page = map(&review);
    let pages = [ReviewPage::Map];
    for bleed in [0.0, 3.0] {
        let t = set(&review, &pages, 0, dir.path(), DPI, bleed).unwrap();
        assert_eq!(t.warnings(), [""; 0]);
        let seen = t.picture(0, DPI).unwrap();
        let at = |[x, y]: [f32; 2]| pixel(&seen, bleed + x, bleed + y);
        // The relief is lighter than level ground, also in the bleed and at its edges.
        let (w, h) = (297.0 + bleed, 210.0 + bleed);
        for place in [
            [1.0 - bleed, 1.0 - bleed],
            [w - 1.0, 1.0 - bleed],
            [w - 1.0, h - 1.0],
        ] {
            let lit = at(place);
            assert!(
                lit[0] > LEVEL[0] + 4 && lit[2] > LEVEL[2] + 4,
                "{place:?} {lit:?}"
            );
        }
        let [x, y] = page.main.dots[0];
        assert!(close(at([x, y]), [0xe0, 0x8a, 0x00]));
        let ends = &page.main.lines[0].1;
        let middle = ends[ends.len() / 2];
        assert!(
            at(middle)[0] > 180 && at(middle)[1] < 90,
            "{:?}",
            at(middle)
        );
        // The window has a white edge, and lines of its own.
        let (place, window) = &page.insets[0];
        let edge = at([place.x + 0.25, place.y + 35.0]);
        assert!(edge.iter().all(|part| *part > 245), "{edge:?}");
        let ends = &window.lines[0].1;
        let middle = ends[ends.len() / 2];
        let green = at([place.x + middle[0], place.y + middle[1]]);
        assert!(green[1] > green[0] + 30, "{green:?}");
        let (legend, rows) = page.legend.as_ref().unwrap();
        assert_eq!(rows.len(), 3);
        let ground = at([legend.x + legend.w - 1.8, legend.y + 2.0]);
        assert!(close(ground, GROUND), "{ground:?}");
    }
}

#[test]
fn what_is_written_on_a_map_keeps_the_margin() {
    let dir = tempfile::tempdir().unwrap();
    let mut review = with_map(&dir);
    let label = ([100.0, 40.0], "Größte Höhe & <b>\u{200b}".to_owned());
    review.map.as_mut().unwrap().main.labels.push(label);
    let t = set(&review, &[ReviewPage::Map], 0, dir.path(), DPI, 0.0).unwrap();
    assert_eq!(missing_glyphs(&t), 0);
    let texts = texts(&t, 0);
    let told: Vec<&str> = texts.iter().map(|(text, _)| text.text.as_str()).collect();
    for name in [
        "Radfahren",
        "Wandern",
        "Ohne Aufzeichnung",
        "Größte Höhe & <b>",
    ] {
        // With its seam.
        assert_eq!(
            told.iter().filter(|text| **text == name).count(),
            2,
            "{name} {told:?}"
        );
    }
    let credit = map(&review).credit.clone().unwrap();
    let credits = texts.iter().filter(|(text, _)| text.text == credit);
    assert_eq!(credits.count(), 2, "{told:?}");
    for (text, [left, top, right, bottom]) in texts {
        if text.text == credit {
            // Below all else: windows and the legend end 8 mm from the edge.
            assert!(left >= 8.0 && right <= 289.01, "{left} {right}");
            assert!(top >= 202.5 && bottom <= 207.0, "{top} {bottom}");
            continue;
        }
        let inside = left >= 11.99 && top >= 11.0 && right <= 285.01 && bottom <= 199.0;
        assert!(inside, "{:?}: {left} {top} {right} {bottom}", text.text);
    }
}

#[test]
fn without_its_file_a_map_has_only_its_lines() {
    let dir = tempfile::tempdir().unwrap();
    let mut review = with_map(&dir);
    let level = |review: &Review| {
        let page = from_jpeg(&review_page(review, dir.path(), ReviewPage::Map, DPI).unwrap());
        let [x, y] = map(review).main.dots[0];
        assert!(pixel(&page, x, y)[2] < 90);
        close(pixel(&page, 150.0, 3.0), LEVEL)
    };
    assert!(!level(&review));
    let whole = std::fs::read(dir.path().join("map-1.jpg")).unwrap();
    // As a power cut may leave it, and something else.
    for broken in [&whole[..whole.len() / 2], b"no picture"] {
        std::fs::write(dir.path().join("map-1.jpg"), broken).unwrap();
        assert!(level(&review));
    }
    std::fs::remove_file(dir.path().join("map-1.jpg")).unwrap();
    assert!(level(&review));
    // A name never leads out of the folder.
    let outside = tempfile::tempdir().unwrap();
    with_map(&outside);
    let path = outside.path().join("map-1.jpg");
    review.map.as_mut().unwrap().main.relief = Some(path.to_str().unwrap().to_owned());
    assert!(level(&review));
}
