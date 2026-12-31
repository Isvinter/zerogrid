use core_track::Activity;

use super::*;
use crate::review::testing::*;

fn place(name: &str, kind: PlaceKind, ele: Option<i32>, at: [f64; 2]) -> Place {
    Place {
        name: name.into(),
        kind,
        at,
        ele,
    }
}

const ROOM: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 200.0,
    h: 100.0,
};

fn sheet(boxes: Vec<Rect>) -> Sheet {
    let view = View {
        middle: project(HOME),
        at: [100.0, 50.0],
        scale: 500_000.0,
    };
    Sheet::new(&[], view, ROOM, (12.0, 5.0), boxes)
}

fn name(sheet: &Sheet, text: &str, at: [f64; 2]) -> Name {
    Name {
        text: text.into(),
        at: sheet.view.seen_at(at),
    }
}

/// A tour in every other month, each with so many photos, far from home.
fn year(photos: &[u128]) -> (ReviewInput, Outline) {
    let mut input = at_home();
    for (number, photos) in photos.iter().enumerate() {
        let day = date(1 + 2 * number as u8, 5);
        let ends = [km(100.0), km(110.0)];
        add_tour(
            &mut input,
            tour(1 + number as u128, Activity::Hike, day, ends),
            *photos,
        );
    }
    let outline = outlined(&input, ReviewKind::Outdoor);
    (input, outline)
}

fn texts(names: &[Name]) -> Vec<&str> {
    names.iter().map(|name| name.text.as_str()).collect()
}

#[test]
fn days_with_the_most_photos_or_the_longest_tour_come_first() {
    let (mut input, _) = year(&[12, 20, 15]);
    // The first one has few photos and is by far the longest.
    input.tours[0].line[1].at = km(190.0);
    let outline = outlined(&input, ReviewKind::Outdoor);
    assert_eq!(outline.chapters.len(), 3);
    let day = |n: usize, places: Vec<Place>| (outline.chapters[n].days[0].date, places);
    let peak = |name: &str, ele| place(name, PlaceKind::Peak, Some(ele), km(100.0));
    let town = place("Ort", PlaceKind::Town, None, km(100.0));
    let hut = place("Hütte", PlaceKind::Hut, None, km(100.0));
    let named = Named {
        days: vec![
            day(0, vec![town.clone(), hut]),
            day(
                1,
                vec![
                    peak("Vorgipfel", 1_900),
                    peak("Gipfel", 2_100),
                    town.clone(),
                ],
            ),
            day(2, vec![town]),
        ],
        titles: vec!["Zu Fuß".into(), "Zu Fuß".into(), "Zu Fuß".into()],
        ..Named::default()
    };
    let found = |named: &Named| names(ReviewKind::Outdoor, &input, &outline, named, &[]);
    assert_eq!(texts(&found(&named)), ["Hütte", "Gipfel", "Ort"]);
    // What the chapter is called after tells more than the height.
    let mut called = named.clone();
    called.titles[1] = "Vorgipfel".into();
    assert_eq!(texts(&found(&called)), ["Hütte", "Vorgipfel", "Ort"]);
    // The same name only once.
    let mut twice = named.clone();
    twice.days[2].1 = twice.days[1].1.clone();
    assert_eq!(texts(&found(&twice)), ["Hütte", "Gipfel"]);
    // Nothing near home, whoever says so.
    let mut near = named;
    near.days[1].1 = vec![place("Hausberg", PlaceKind::Peak, Some(900), km(10.0))];
    assert_eq!(texts(&found(&near)), ["Hütte", "Ort"]);
}

#[test]
fn a_chapter_that_is_not_in_the_book_has_no_name() {
    let (input, mut outline) = year(&[12]);
    let named = Named {
        days: vec![(
            date(1, 5),
            vec![place("Ort", PlaceKind::Town, None, km(100.0))],
        )],
        ..Named::default()
    };
    let found = |outline: &Outline| names(ReviewKind::Mixed, &input, outline, &named, &[]).len();
    assert_eq!(found(&outline), 1);
    outline.chapters[0].days[0].ticked = false;
    assert_eq!(found(&outline), 0);
}

#[test]
fn places_of_another_day_are_not_told() {
    let (input, outline) = year(&[12, 20]);
    let at = |name: &str| vec![place(name, PlaceKind::Town, None, km(100.0))];
    // As if the outline had changed since the places were looked for.
    let named = Named {
        days: vec![(date(2, 5), at("Fremd")), (date(3, 5), at("Ort"))],
        ..Named::default()
    };
    let found = names(ReviewKind::Outdoor, &input, &outline, &named, &[]);
    assert_eq!(texts(&found), ["Ort"]);
}

#[test]
fn a_name_is_beside_its_place_and_on_nothing() {
    let mut sheet = sheet(Vec::new());
    let first = name(&sheet, "Gipfel", [100.0, 50.0]);
    let second = name(&sheet, "Nachbar", [101.0, 50.5]);
    assert!(sheet.write(&first) && sheet.write(&second));
    let ([x, y], _) = sheet.labels[0];
    assert!(
        (x - 102.8).abs() < 0.01 && (y - 51.3).abs() < 0.1,
        "{x} {y}"
    );
    let rects: Vec<Rect> = sheet
        .labels
        .iter()
        .map(|(at, text)| around(*at, width(text, false) * LABEL))
        .collect();
    assert!(!overlap(&rects[0], &rects[1]));
    // On the right a line runs along, so it goes to the left.
    sheet.labels.clear();
    sheet.taken.clear();
    sheet.draw(&[[102.0, 50.0], [190.0, 50.0]]);
    assert!(sheet.write(&first));
    assert!(sheet.labels[0].0[0] < 100.0 - 2.0);
}

#[test]
fn a_name_without_room_is_left_out() {
    let window = Rect {
        x: 40.0,
        y: 20.0,
        w: 40.0,
        h: 40.0,
    };
    let mut sheet = sheet(vec![window]);
    // Below a window, beyond the edge, and too long.
    for (text, at) in [
        ("Verdeckt", [60.0, 40.0]),
        ("Draußen", [210.0, 40.0]),
        (&"sehr lang ".repeat(12), [100.0, 50.0]),
    ] {
        let name = name(&sheet, text, at);
        assert!(!sheet.write(&name), "{text}");
    }
    // Near the edge it turns inwards.
    let name = name(&sheet, "Am Rand", [186.0, 50.0]);
    assert!(sheet.write(&name));
    let ([x, _], _) = sheet.labels[0];
    assert!(x + width("Am Rand", false) * LABEL <= 188.0);
}

#[test]
fn ten_names_on_all_maps_and_one_at_least_on_each() {
    let (page, window) = (sheet(Vec::new()), sheet(Vec::new()));
    let on_page = |n: usize| {
        let at = [30.0 + 30.0 * (n % 5) as f64, 20.0 + 15.0 * (n / 5) as f64];
        name(&page, &format!("Ort {n}"), at)
    };
    let mut names: Vec<Name> = (0..15).map(on_page).collect();
    // The least telling is the only one on the window, which is far away.
    let far = project([10.0, 10.0]);
    names.push(Name {
        text: "Fern".into(),
        at: far,
    });
    let window = Sheet {
        view: View {
            middle: far,
            ..window.view
        },
        ..window
    };
    let mut sheets = [page, window];
    label(&names, &mut sheets);
    assert_eq!(sheets[0].labels.len(), 9);
    assert_eq!(sheets[1].labels[0].1, "Fern");
    let told: Vec<&str> = sheets[0]
        .labels
        .iter()
        .map(|(_, text)| text.as_str())
        .collect();
    let first: Vec<String> = (0..9).map(|n| format!("Ort {n}")).collect();
    assert_eq!(told, first);
}

#[test]
fn a_window_has_room_for_its_name() {
    let mut sheet = sheet(Vec::new());
    sheet.call(&"Mit dem Rad ".repeat(30));
    let long = width(&sheet.name, true) * WINDOW_NAME_SIZE;
    assert!(sheet.name.ends_with('…') && long <= 192.0, "{long}");
    let below = name(&sheet, "Darunter", [20.0, 6.0]);
    assert!(!sheet.write(&below));
}
