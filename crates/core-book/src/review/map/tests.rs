use std::path::Path;

use core_track::geo::EARTH_RADIUS_M;

use super::*;
use crate::calendar::lettering::width;
use crate::review::labels::{LABEL, WINDOW_NAME, WINDOW_NAME_SIZE, around, overlap};
use crate::review::net::rounded;
use crate::review::relief::tests::Drawn;
use crate::review::testing::*;
use crate::review::{Chapter, ChapterKind, NoGround, Place, PlaceKind, ReviewTour};

mod dice;
mod parts;
mod stored;

/// So many kilometres north and east of a place.
pub(in crate::review) fn beside([lat, lon]: [f64; 2], north: f64, east: f64) -> [f64; 2] {
    let lat = lat + north / 111.195;
    [lat, lon + east / (111.195 * lat.to_radians().cos())]
}

/// Without a map of names.
fn drawn_in(dir: &Path, input: &ReviewInput, kind: ReviewKind) -> Option<MapPage> {
    let outline = outlined(input, kind);
    let named = Named::default();
    map_page(kind, input, &outline, &named, &NoGround, dir).unwrap()
}

fn drawn(input: &ReviewInput, kind: ReviewKind) -> Option<MapPage> {
    drawn_in(Path::new("/nowhere"), input, kind)
}

/// With heights in some places of the net.
fn on_ground(
    input: &ReviewInput,
    kind: ReviewKind,
    height: impl Fn([f64; 2]) -> Option<f32>,
) -> Option<MapPage> {
    let (outline, dir) = (outlined(input, kind), tempfile::tempdir().unwrap());
    let ground = Drawn::new(256, height);
    map_page(
        kind,
        input,
        &outline,
        &Named::default(),
        &ground,
        dir.path(),
    )
    .unwrap()
}

fn hike(id: u128, day: Date, place: [f64; 2], km: f64) -> ReviewTour {
    tour(id, Activity::Hike, day, [place, beside(place, 0.0, km)])
}

/// Days on foot in a row, each at the same place.
fn journey(input: &mut ReviewInput, id: u128, days: std::ops::Range<u8>, place: [f64; 2]) {
    for day in days {
        let id = id + u128::from(day);
        add_tour(
            input,
            hike(id, date(8, day), beside(place, f64::from(day), 0.0), 8.0),
            4,
        );
    }
}

/// The scale of a view, one to so many, by a line of so many kilometres to the east.
fn scale(view: &MapView, km: f64) -> f64 {
    let line = &view.lines[0].1;
    let mm = line[line.len() - 1][0] - line[0][0];
    km * 1_000_000.0 / f64::from(mm)
}

const BERG: [f64; 2] = [46.0, 12.0];

#[test]
fn a_year_without_a_place_has_no_map() {
    for kind in [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed] {
        assert!(drawn(&ReviewInput::default(), kind).is_none());
        assert!(drawn(&at_home(), kind).is_none());
    }
}

#[test]
fn a_single_short_tour_is_not_finer_than_allowed() {
    let input = ReviewInput {
        tours: vec![hike(1, date(5, 1), BERG, 10.0)],
        ..ReviewInput::default()
    };
    let page = drawn(&input, ReviewKind::Outdoor).unwrap();
    let scale = scale(&page.main, 10.0);
    assert!((scale / 500_000.0 - 1.0).abs() < 0.08, "{scale}");
    // In the middle of the page.
    let [x, y] = page.main.lines[0].1[0];
    assert!(
        (x - 138.5).abs() < 1.5 && (y - 105.0).abs() < 1.5,
        "{x} {y}"
    );
    assert!(page.insets.is_empty() && page.elsewhere == 0);
    let legend = page.legend.unwrap().1;
    assert_eq!(legend, [("Wandern".to_owned(), [0x2e, 0x7d, 0x32])]);
    assert!(page.main.relief.is_none() && page.main.name.is_empty());
}

#[test]
fn lines_and_dots_are_on_the_500_m_net() {
    let mut input = at_home();
    let mut tour = hike(1, date(5, 1), HOME, 10.0);
    let sample = tour.line[0];
    tour.line = (0..900)
        .map(|n| {
            let turn = f64::from(n) / 90.0;
            let at = beside(HOME, 9.0 * turn.sin(), 3.0 * turn);
            crate::review::LinePoint { at, ..sample }
        })
        .collect();
    let start = tour.line[0].at;
    input.tours.push(tour);
    input
        .photos
        .extend(views(1, date(2, 3), 5, "Ski", km(60.0)));
    let page = drawn(&input, ReviewKind::Outdoor).unwrap();
    // The dot, 60 km north, tells the scale and where the net is.
    let (dot, line) = (page.main.dots[0], &page.main.lines[0].1);
    let net = |at: [f64; 2]| crate::review::net::project(at);
    let (dot_net, start_net) = (
        net(rounded(km(60.0)).unwrap()),
        net(rounded(start).unwrap()),
    );
    let per_mm = (start_net[1] - dot_net[1]) / f64::from(line[0][1] - dot[1]);
    for point in line {
        let [x, y] = [0, 1].map(|axis| {
            (f64::from(point[axis] - dot[axis]) * per_mm + dot_net[axis]) / EARTH_RADIUS_M
        });
        let place = [(-y).sinh().atan().to_degrees(), x.to_degrees()];
        let off = crate::review::home::metres(place, rounded(place).unwrap());
        assert!(off < 5.0, "{off}");
    }
    assert!(line.len() > 40);
}

#[test]
fn home_is_in_no_name() {
    let mut input = at_home();
    add_tour(
        &mut input,
        hike(1, date(5, 1), beside(HOME, 8.0, 0.0), 6.0),
        12,
    );
    add_tour(
        &mut input,
        hike(2, date(7, 1), beside(HOME, 40.0, 0.0), 6.0),
        12,
    );
    let outline = outlined(&input, ReviewKind::Mixed);
    let peak = |name: &str, at| Place {
        name: name.into(),
        kind: PlaceKind::Peak,
        at,
        ele: Some(1_200),
    };
    // As if whoever found the names had forgotten it.
    let all = [
        peak("Hausberg", beside(HOME, 8.0, 0.0)),
        peak("Fernberg", beside(HOME, 40.0, 0.0)),
    ];
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let named = Named {
        days: days.map(|day| (day.date, all.to_vec())).collect(),
        ..Named::default()
    };
    let dir = Path::new("/nowhere");
    let page = map_page(ReviewKind::Mixed, &input, &outline, &named, &NoGround, dir);
    let page = page.unwrap().unwrap();
    let names: Vec<&str> = page
        .main
        .labels
        .iter()
        .map(|(_, name)| name.as_str())
        .collect();
    assert_eq!(names, ["Fernberg"]);
    // Neither is there anything that marks it.
    assert!(page.main.dots.is_empty() && page.main.lines.len() == 2);
}

/// At home, three far journeys, the first the longest, and a day alone.
fn far_away() -> ReviewInput {
    let mut input = at_home();
    for day in 1..=9 {
        input.tours.push(hike(
            u128::from(day),
            date(4, day),
            beside(HOME, 20.0, 0.0),
            9.0,
        ));
    }
    journey(&mut input, 100, 1..6, [28.3, -16.6]);
    journey(&mut input, 200, 10..14, [62.0, 7.0]);
    journey(&mut input, 300, 20..23, [40.0, 3.0]);
    input
}

#[test]
fn two_far_journeys_have_windows_and_the_third_is_told_of() {
    let input = far_away();
    let page = drawn(&input, ReviewKind::Mixed).unwrap();
    assert_eq!(page.main.lines.len(), 9);
    let lines: Vec<usize> = page
        .insets
        .iter()
        .map(|(_, view)| view.lines.len())
        .collect();
    assert_eq!(lines, [5, 4]);
    assert_eq!(page.elsewhere, 3);
    let outline = outlined(&input, ReviewKind::Mixed);
    let journeys = outline
        .chapters
        .iter()
        .filter(|c| c.kind == ChapterKind::Journey);
    let titles: Vec<&str> = journeys.map(|chapter| chapter.title.as_str()).collect();
    let names: Vec<&str> = page
        .insets
        .iter()
        .map(|(_, view)| view.name.as_str())
        .collect();
    // Nine days in a row near home are one as well.
    assert_eq!(names, titles[titles.len() - 3..][..2]);
    for (place, view) in &page.insets {
        assert_eq!((place.w, place.h), (74.0, 70.0));
        for [x, y] in view.lines.iter().flat_map(|(_, line)| line) {
            assert!(
                (7.0..67.0).contains(x) && (12.0..63.0).contains(y),
                "{x} {y}"
            );
        }
    }
    check(&page);
}

#[test]
fn a_name_in_a_window_makes_its_title_needless() {
    let input = far_away();
    let mut outline = outlined(&input, ReviewKind::Mixed);
    let teide = [28.27, -16.6];
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let place = Place {
        name: "Teide".into(),
        kind: PlaceKind::Peak,
        at: teide,
        ele: Some(3_715),
    };
    let named = Named {
        days: days.map(|day| (day.date, vec![place.clone()])).collect(),
        ..Named::default()
    };
    let at = outline
        .chapters
        .iter()
        .position(|c| c.days[0].date == date(8, 1))
        .unwrap();
    let draw = |outline: &Outline| {
        let dir = Path::new("/nowhere");
        let page = map_page(ReviewKind::Mixed, &input, outline, &named, &NoGround, dir);
        page.unwrap().unwrap().insets.remove(0).1
    };
    let window = draw(&outline);
    assert_eq!(window.labels[0].1, "Teide");
    assert_eq!(window.name, outline.chapters[at].title);
    outline.chapters[at].title = "Teide".into();
    assert_eq!(draw(&outline).name, "");
}

#[test]
fn a_journey_over_180_degrees_is_in_one_piece() {
    let mut input = ReviewInput::default();
    for day in 0..4 {
        let place = beside([-17.0, 179.8], 0.0, 12.0 * f64::from(day));
        // Beyond 180 degrees they are counted from the other side.
        let place = [place[0], (place[1] + 180.0).rem_euclid(360.0) - 180.0];
        let mut tour = hike(1 + u128::from(day), date(8, 1 + day), place, 9.0);
        let [lat, lon] = tour.line[1].at;
        tour.line[1].at = [lat, (lon + 180.0).rem_euclid(360.0) - 180.0];
        input.tours.push(tour);
    }
    let page = drawn(&input, ReviewKind::Outdoor).unwrap();
    assert!(page.insets.is_empty() && page.elsewhere == 0);
    let starts: Vec<f32> = page.main.lines.iter().map(|(_, line)| line[0][0]).collect();
    // 12 km are 24 mm.
    for two in starts.windows(2) {
        assert!((two[1] - two[0] - 24.0).abs() < 1.5, "{starts:?}");
    }
}

#[test]
fn far_in_the_north_a_kilometre_is_as_long() {
    let place = [78.0, 16.0];
    let mut tour = hike(1, date(8, 1), place, 20.0);
    tour.line.push(crate::review::LinePoint {
        at: beside(place, 20.0, 20.0),
        ..tour.line[0]
    });
    let input = ReviewInput {
        tours: vec![tour],
        ..ReviewInput::default()
    };
    let page = drawn(&input, ReviewKind::Outdoor).unwrap();
    let line = &page.main.lines[0].1;
    let east = line[1][0] - line[0][0];
    let north = line[1][1] - line[2][1];
    assert!(
        (east - 40.0).abs() < 1.5 && (north - 40.0).abs() < 1.5,
        "{east} {north}"
    );
}

#[test]
fn a_book_for_the_family_has_dots_and_the_names_of_its_journeys() {
    let mut input = at_home();
    for day in 3..7 {
        let place = beside(BERG, 2.0 * f64::from(day), 0.0);
        input
            .photos
            .extend(people(u128::from(day) * 10, date(8, day), 6, place));
    }
    input.tours.push(hike(1, date(5, 1), HOME, 10.0));
    let outline = outlined(&input, ReviewKind::Family);
    let page = on_ground(&input, ReviewKind::Family, |_| Some(100.0)).unwrap();
    assert!(page.main.lines.is_empty() && page.legend.is_none() && page.insets.is_empty());
    assert_eq!(page.main.dots.len(), 4);
    let names: Vec<&str> = page
        .main
        .labels
        .iter()
        .map(|(_, name)| name.as_str())
        .collect();
    assert_eq!(
        names,
        [outline
            .chapters
            .iter()
            .find(|c| c.kind == ChapterKind::Journey)
            .unwrap()
            .title
            .as_str()]
    );
    check(&page);
}

/// Nothing written or standing on the map is on something else or at the edge.
pub(in crate::review) fn check(page: &MapPage) {
    let text = |at: [f32; 2], w: f32| {
        // Without the seam, which may be hidden.
        let place = around(at, w);
        wider(&place, -0.7)
    };
    let labels = |view: &MapView| -> Vec<Rect> {
        let labels = view.labels.iter();
        labels
            .map(|(at, name)| text(*at, width(name, false) * LABEL))
            .collect()
    };
    let within = |inner: &Rect, outer: &Rect, margin: f32| {
        let outer = wider(outer, 0.01 - margin);
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.w <= outer.x + outer.w
            && inner.y + inner.h <= outer.y + outer.h
    };
    let apart = |places: &[Rect]| {
        for (number, place) in places.iter().enumerate() {
            assert!(
                !places[number + 1..]
                    .iter()
                    .any(|other| overlap(place, other))
            );
        }
    };
    let on_page = labels(&page.main);
    assert!(on_page.iter().all(|place| within(place, &PAGE, 12.0)));
    let windows = page.insets.iter().map(|(place, _)| *place);
    let windows: Vec<Rect> = windows
        .chain(page.legend.iter().map(|(place, _)| *place))
        .collect();
    assert!(windows.iter().all(|place| within(place, &PAGE, 8.0)));
    apart(&[on_page, windows].concat());
    assert!(page.insets.len() <= 2);
    let mut count = page.main.labels.len();
    for (_, view) in &page.insets {
        let mut names = labels(view);
        count += names.len();
        if !view.name.is_empty() {
            names.push(text(
                WINDOW_NAME,
                width(&view.name, true) * WINDOW_NAME_SIZE,
            ));
        }
        assert!(names.iter().all(|place| within(place, &WINDOW_ROOM, 3.0)));
        apart(&names);
    }
    assert!(count <= 10);
}
