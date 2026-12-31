//! Which part of the world gets the page and which a window.

use super::*;

const WEST: [f64; 2] = [40.0, 3.0];
const NORTH: [f64; 2] = [62.0, 7.0];
const SOUTH: [f64; 2] = [28.3, -16.6];

/// Whether a place of the net is within so many kilometres of another.
fn is_near([x, y]: [f64; 2], place: [f64; 2], km: f64) -> bool {
    let [px, py] = crate::review::net::project(place);
    (x - px).hypot(y - py) * crate::review::net::ground(py) < km * 1000.0
}

/// How many lines or dots are on the page and in the windows, and the days elsewhere.
fn counts(page: Option<MapPage>) -> (usize, Vec<usize>, usize) {
    let page = page.unwrap();
    check(&page);
    let count = |view: &MapView| view.lines.len() + view.dots.len();
    let windows = page.insets.iter().map(|(_, view)| count(view)).collect();
    (count(&page.main), windows, page.elsewhere)
}

/// Days at a place without a recording, each so many kilometres north of the one before.
fn stay(input: &mut ReviewInput, month: u8, days: u8, place: [f64; 2], apart: f64) {
    for day in 1..=days {
        let id = 1_000 * u128::from(month) + 10 * u128::from(day);
        let place = beside(place, apart * f64::from(day), 0.0);
        let photos = people(id, date(month, day), 6, place);
        input.photos.extend(photos);
    }
}

#[test]
fn the_page_is_for_the_most_days_with_heights() {
    let mut input = at_home();
    journey(&mut input, 100, 1..6, NORTH);
    journey(&mut input, 200, 10..14, WEST);
    let kind = ReviewKind::Mixed;
    assert_eq!(counts(drawn(&input, kind)), (5, vec![4], 0));
    let on = |km: f64| {
        on_ground(&input, kind, move |at| {
            is_near(at, WEST, km).then_some(100.0)
        })
    };
    assert_eq!(counts(on(100.0)), (4, vec![5], 0));
    // They are 10 to 13 km north of it, and the middle of each is 4 km to the east or at
    // its end: one of four is not enough, two are.
    assert_eq!(counts(on(12.95)).0, 5);
    assert_eq!(counts(on(14.0)).0, 4);
}

#[test]
fn dots_alone_without_heights_are_no_map() {
    let mut input = at_home();
    stay(&mut input, 8, 5, NORTH, 3.0);
    let kind = ReviewKind::Family;
    assert!(drawn(&input, kind).is_none());
    assert!(on_ground(&input, kind, |_| Some(100.0)).is_some());
    // A line is enough, wherever it is.
    input.tours.push(hike(1, date(5, 1), WEST, 9.0));
    let photos = views(1, date(2, 3), 5, "Ski", NORTH);
    input.photos.extend(photos);
    assert!(drawn(&input, ReviewKind::Outdoor).is_some());
}

#[test]
fn a_window_without_a_name_is_none() {
    let input = far_away();
    let kind = ReviewKind::Mixed;
    let mut outline = outlined(&input, kind);
    let first = |chapter: &&mut Chapter| chapter.days[0].date == date(8, 1);
    let mut chapters = outline.chapters.iter_mut();
    chapters.find(first).unwrap().ticked = false;
    let draw = |outline: &Outline, named: &Named| {
        let dir = Path::new("/nowhere");
        map_page(kind, &input, outline, named, &NoGround, dir).unwrap()
    };
    // The next one takes its place, and its five days are told of.
    let page = draw(&outline, &Named::default());
    assert!(
        page.as_ref()
            .unwrap()
            .insets
            .iter()
            .all(|(_, view)| !view.name.is_empty())
    );
    assert_eq!(counts(page), (9, vec![4, 3], 5));
}

#[test]
fn a_window_shows_heights_or_a_line_or_three_dots() {
    let mut input = at_home();
    stay(&mut input, 4, 6, beside(HOME, 100.0, 0.0), 3.0);
    stay(&mut input, 6, 3, WEST, 3.0);
    // Four days that are one dot.
    stay(&mut input, 8, 4, NORTH, 0.0);
    let on = |others: &[[f64; 2]]| {
        let places = [&[HOME], others].concat();
        let height = move |at| {
            let mut places = places.iter();
            places
                .any(|place| is_near(at, *place, 200.0))
                .then_some(100.0)
        };
        counts(on_ground(&input, ReviewKind::Family, height))
    };
    assert_eq!(on(&[]), (6, vec![3], 4));
    assert_eq!(on(&[NORTH]), (6, vec![1, 3], 0));
}

#[test]
fn over_all_each_tile_is_asked_for_once() {
    let input = far_away();
    let (kind, dir) = (ReviewKind::Mixed, tempfile::tempdir().unwrap());
    let outline = outlined(&input, kind);
    for side in [256, 512] {
        // Not at home, so that others are looked at as well.
        let ground = Drawn::new(side, |at: [f64; 2]| {
            is_near(at, SOUTH, 300.0).then_some(100.0)
        });
        let page = map_page(
            kind,
            &input,
            &outline,
            &Named::default(),
            &ground,
            dir.path(),
        );
        assert_eq!(counts(page.unwrap()).0, 5);
        let mut asked = ground.asked();
        let all = asked.len();
        asked.sort_unstable();
        asked.dedup();
        assert_eq!(asked.len(), all, "{side}");
    }
}
