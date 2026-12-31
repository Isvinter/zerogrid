use super::*;
use crate::review::net::ground;
use crate::review::testing::*;

/// So many kilometres north and east of home.
fn away(north: f64, east: f64) -> [f64; 2] {
    let [lat, lon] = km(north);
    [lat, lon + east / (111.195 * HOME[0].to_radians().cos())]
}

fn all(input: &ReviewInput, kind: ReviewKind) -> Vec<Mark> {
    marks(kind, input, &outlined(input, kind))
}

fn near(mark: &Mark, place: [f64; 2]) -> bool {
    let (at, place) = (mark.points[0], project(place));
    // Metres of the net are longer than those on the ground.
    (at[0] - place[0]).hypot(at[1] - place[1]) * ground(place[1]) < 400.0
}

#[test]
fn each_sport_has_its_colour_and_what_is_left_out_has_none() {
    let mut input = at_home();
    for (number, activity) in Activity::ALL.into_iter().enumerate() {
        let day = date(1 + number as u8, 1);
        input.tours.push(tour(
            1 + number as u128,
            activity,
            day,
            [km(20.0), km(30.0)],
        ));
    }
    input.tours[1].standing = Standing::LeftOut;
    input.tours[2].standing = Standing::PartlyCar;
    input.tours[3].line.clear();
    input.flights.push(flight(50, date(9, 1), km(40.0)));
    let found = all(&input, ReviewKind::Outdoor);
    let inks: Vec<[u8; 3]> = found.iter().map(|mark| mark.ink).collect();
    let of = [
        Activity::Bike,
        Activity::Mtb,
        Activity::SkiTour,
        Activity::Other,
        Activity::Flight,
        Activity::Flight,
    ];
    assert_eq!(inks, of.map(ink_of));
    assert_eq!(ink_of(Activity::Bike), [0xc8, 0x20, 0x2b]);
    assert!(found.iter().all(|mark| !mark.is_dot));
    // The flight was all in one place, and is still a line.
    let flight = &found[5].points;
    assert_eq!((flight.len(), flight[0]), (2, flight[1]));
}

#[test]
fn a_line_goes_from_crossing_to_crossing() {
    // Every 20 m in the middle between two rows of crossings, now a little above it and
    // now below.
    let step = 500.0 / 111_195.0;
    let row = (HOME[0] / step).round() + 0.5;
    let mut tour = tour(1, Activity::Bike, date(5, 1), [HOME, HOME]);
    let sample = tour.line[0];
    let point = |number: usize| {
        let aside = if number.is_multiple_of(2) {
            0.05
        } else {
            -0.05
        };
        let at = [(row + aside) * step, away(0.0, 0.02 * number as f64)[1]];
        LinePoint { at, ..sample }
    };
    tour.line = (0..=500).map(point).collect();
    let input = ReviewInput {
        tours: vec![tour],
        ..ReviewInput::default()
    };
    let found = all(&input, ReviewKind::Outdoor);
    let points = &found[0].points;
    // 10 km; to and fro at each of the 500 points would be many more.
    assert!((2..60).contains(&points.len()), "{}", points.len());
    let crossing = |at: &[f64; 2]| {
        let lat = (-at[1] / core_track::geo::EARTH_RADIUS_M).sinh().atan();
        let lon = at[0] / core_track::geo::EARTH_RADIUS_M;
        let on = rounded([lat.to_degrees(), lon.to_degrees()]).map(project);
        on.is_some_and(|on| (on[0] - at[0]).hypot(on[1] - at[1]) < 0.01)
    };
    assert!(points.iter().all(crossing));
    let long = points[points.len() - 1][0] - points[0][0];
    assert!((long * ground(points[0][1]) - 10_000.0).abs() < 800.0);
}

#[test]
fn points_far_apart_all_stay() {
    let mut input = ReviewInput::default();
    let mut tour = tour(1, Activity::Bike, date(5, 1), [HOME, HOME]);
    let sample = tour.line[0];
    let places: Vec<[f64; 2]> = (0..30).map(|n| away(3.13 * f64::from(n), 0.0)).collect();
    tour.line = places
        .iter()
        .map(|at| LinePoint { at: *at, ..sample })
        .collect();
    // One that is no place does not matter.
    tour.line.insert(
        4,
        LinePoint {
            at: [f64::NAN; 2],
            ..sample
        },
    );
    input.tours.push(tour);
    assert_eq!(all(&input, ReviewKind::Outdoor)[0].points.len(), 30);
}

#[test]
fn a_line_over_180_degrees_is_in_one_piece() {
    let mut input = ReviewInput::default();
    let ends = [[-17.0, 179.8], [-17.0, -179.8]];
    input.tours.push(tour(1, Activity::Bike, date(5, 1), ends));
    let found = all(&input, ReviewKind::Outdoor);
    let long = found[0].points[1][0] - found[0].points[0][0];
    assert!((long / WORLD * 360.0 - 0.4).abs() < 0.02, "{long}");
}

#[test]
fn a_day_without_a_recording_is_a_dot_in_the_middle_of_its_photos() {
    let mut input = at_home();
    let mut photos = views(1, date(2, 3), 5, "Ski", away(80.0, 0.0));
    // One on the way there, one that knows no place.
    photos[0].place = Some(km(30.0));
    photos[4].place = None;
    input.photos.extend(photos);
    let found = all(&input, ReviewKind::Outdoor);
    assert_eq!(found.len(), 1);
    assert!(found[0].is_dot && found[0].ink == DOT && found[0].days == [date(2, 3)]);
    assert!(near(&found[0], away(80.0, 0.0)));
}

#[test]
fn a_day_nobody_knows_the_place_of_has_no_dot() {
    let mut input = at_home();
    input
        .photos
        .extend(views(1, date(2, 3), 5, "Ski", km(80.0)));
    input.photos.iter_mut().for_each(|photo| photo.place = None);
    assert!(!outlined(&input, ReviewKind::Outdoor).loose.is_empty());
    assert!(all(&input, ReviewKind::Outdoor).is_empty());
}

#[test]
fn photos_on_both_sides_of_home_put_no_dot_there() {
    let sides = [
        away(20.0, 0.0),
        away(-20.0, 0.0),
        away(0.0, 20.0),
        away(0.0, -20.0),
    ];
    let mark = dot(date(2, 3), &sides, Some(HOME)).unwrap();
    assert!(sides.iter().any(|side| near(&mark, *side)));
    assert!(dot(date(2, 3), &[], Some(HOME)).is_none());
    assert!(dot(date(2, 3), &[[f64::NAN, 1.0]], None).is_none());
    // Over 180 degrees the middle is not on the other side of the world.
    let mark = dot(
        date(2, 3),
        &[[0.0, 179.9], [0.0, -179.9], [0.0, -179.8]],
        None,
    )
    .unwrap();
    assert!(near(&mark, [0.0, -179.9]) || near(&mark, [0.0, 180.1]));
}

#[test]
fn a_book_for_the_family_shows_only_the_days_of_its_journeys() {
    let mut input = at_home();
    for day in 3..7 {
        input
            .photos
            .extend(people(u128::from(day) * 10, date(8, day), 6, km(300.0)));
    }
    add_tour(
        &mut input,
        tour(9, Activity::Bike, date(5, 1), [HOME, km(40.0)]),
        5,
    );
    let found = all(&input, ReviewKind::Family);
    assert_eq!(found.len(), 4);
    assert!(
        found
            .iter()
            .all(|mark| mark.is_dot && near(mark, km(300.0)))
    );
    // The ticks decide only on pages of their own.
    let mut outline = outlined(&input, ReviewKind::Family);
    for chapter in &mut outline.chapters {
        chapter.ticked = false;
        chapter.days.iter_mut().for_each(|day| day.ticked = false);
    }
    assert_eq!(marks(ReviewKind::Family, &input, &outline).len(), 4);
}

#[test]
fn a_walk_around_the_house_does_not_mark_it() {
    let walk = |place: [f64; 2], long: f64| {
        let mut input = at_home();
        let mut tour = tour(1, Activity::Hike, date(5, 1), [place, place]);
        // To the east and back.
        let sample = tour.line[0];
        tour.line = [0.0, 0.5, 1.0, 0.5, 0.0]
            .map(|share| {
                let at = [
                    place[0],
                    place[1] + share * long * (away(0.0, 1.0)[1] - HOME[1]),
                ];
                LinePoint { at, ..sample }
            })
            .to_vec();
        input.tours.push(tour);
        all(&input, ReviewKind::Outdoor).len()
    };
    for long in [0.0, 0.1, 0.4] {
        assert_eq!(walk(HOME, long), 0, "{long}");
        assert_eq!(walk(away(1.0, 0.5), long), 0, "{long}");
        // Elsewhere it is a spot that tells of a day.
        assert_eq!(walk(away(4.0, 0.0), long), 1, "{long}");
    }
    assert_eq!(walk(HOME, 5.0), 1);
    let mut input = at_home();
    input.flights.push(flight(50, date(9, 1), HOME));
    assert!(all(&input, ReviewKind::Mixed).is_empty());
}

#[test]
fn only_what_is_on_a_view_is_drawn() {
    let view = View {
        middle: project(HOME),
        at: [50.0, 50.0],
        scale: 500_000.0,
    };
    let room = Rect {
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 100.0,
    };
    let place = |x: f64, y: f64| view.seen_at([x, y]);
    let line = Mark {
        ink: DOT,
        days: Vec::new(),
        // Through the view, back outside of it, and in again.
        points: vec![
            place(-50.0, 20.0),
            place(150.0, 20.0),
            place(150.0, 60.0),
            place(80.0, 60.0),
        ],
        is_dot: false,
    };
    let drawn = line.drawn(&view, &room, 0.0);
    assert_eq!(drawn.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
    let dot = |x| Mark {
        ink: DOT,
        days: Vec::new(),
        points: vec![place(x, 20.0)],
        is_dot: true,
    };
    assert!(dot(99.0).is_on(&view, &room) && !dot(101.0).is_on(&view, &room));
    assert_eq!(dot(101.0).drawn(&view, &room, 3.0).len(), 1);
}
