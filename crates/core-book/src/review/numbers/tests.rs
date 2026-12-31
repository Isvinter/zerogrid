use core_track::SectionValues;

use super::*;
use crate::review::testing::{at, at_home, date, flight, km, outlined, tour, views};
use crate::review::{Chapter, ChapterKind, DayKind, OutlineDay, Place, PlaceKind, ReviewKind};

const HOUR: i64 = 60;

fn section(activity: Activity, km: f64, ascent_m: f64) -> SectionValues {
    SectionValues {
        activity,
        rest: false,
        start_ms: None,
        distance_m: km * 1000.0,
        ascent_m,
        descent_m: ascent_m,
        dem_ascent_m: None,
        dem_descent_m: None,
        total_time_s: 3600.0,
        moving_time_s: 3000.0,
        max_speed_mps: 5.0,
        max_ele_m: None,
        energy: None,
        dem_energy: None,
    }
}

/// A tour with a section of each of these.
fn ridden(id: u128, day: Date, sections: &[(Activity, f64, f64)]) -> ReviewTour {
    let mut tour = tour(id, sections[0].0, day, [km(0.0), km(1.0)]);
    let sections = sections
        .iter()
        .map(|(what, km, up)| section(*what, *km, *up));
    tour.values.sections = sections.collect();
    tour
}

fn flown(id: u128, day: Date, minutes: Option<u32>) -> ReviewFlight {
    let mut flight = flight(id, day, km(30.0));
    flight.values.duration_s = minutes.map(|minutes| minutes * 60);
    flight
}

fn of(tours: Vec<ReviewTour>, flights: Vec<ReviewFlight>) -> ReviewInput {
    ReviewInput {
        tours,
        flights,
        ..ReviewInput::default()
    }
}

fn nothing() -> Outline {
    outlined(&ReviewInput::default(), ReviewKind::Outdoor)
}

/// All in one chapter.
fn with_days(days: &[(u8, DayKind)]) -> Outline {
    let day = |(day, what): &(u8, DayKind)| OutlineDay {
        date: date(2, *day),
        what: *what,
        tours: Vec::new(),
        flights: Vec::new(),
        photos: Vec::new(),
        ticked: false,
    };
    let chapter = Chapter {
        id: Uuid::nil(),
        kind: ChapterKind::Group,
        title: String::new(),
        keywords: String::new(),
        ticked: true,
        own_title: false,
        days: days.iter().map(day).collect(),
    };
    Outline {
        chapters: vec![chapter],
        ..nothing()
    }
}

fn figures(page: &NumbersPage) -> Vec<(&str, &str)> {
    let figures = page.figures.iter();
    figures
        .map(|(value, what)| (value.as_str(), what.as_str()))
        .collect()
}

fn rows(page: &NumbersPage) -> Vec<[&str; 4]> {
    let rows = page.rows.iter();
    rows.map(|row| [&*row.name, &*row.count, &*row.far, &*row.up])
        .collect()
}

#[test]
fn the_numbers_are_those_of_the_statistics() {
    use Activity::{Bike, Hike};
    let partly = ReviewTour {
        standing: Standing::PartlyCar,
        ..ridden(4, date(5, 4), &[(Bike, 500.0, 5000.0)])
    };
    let left_out = ReviewTour {
        standing: Standing::LeftOut,
        ..ridden(5, date(5, 5), &[(Bike, 900.0, 9000.0)])
    };
    let counted = vec![
        ridden(1, date(5, 1), &[(Bike, 1200.4, 804.0), (Hike, 3.0, 400.0)]),
        ridden(2, date(5, 1), &[(Bike, 40.0, 100.0)]),
        ridden(3, date(5, 3), &[(Hike, 12.0, 911.0)]),
    ];
    let inputs: Vec<TourInput> = counted.iter().map(|tour| tour.values.clone()).collect();
    let expected = tour_statistics(&inputs, &everything());
    let input = of([counted, vec![partly, left_out]].concat(), vec![]);
    let page = numbers(&input, &nothing());
    assert_eq!(expected.sums.tours, 3);
    assert_eq!(expected.sums.distance_m, 1_255_400.0);
    assert_eq!(expected.sums.ascent_m, 2215.0);
    let figures_of_year = [
        ("3", "Touren aufgezeichnet"),
        ("1.255", "Kilometer aufgezeichnet"),
        ("2.215", "Höhenmeter aufgezeichnet"),
        ("2", "Tage aufgezeichnet"),
    ];
    assert_eq!(figures(&page), figures_of_year);
    let sports = [
        ["Radfahren", "2 Touren", "1.240 km", "904 Hm"],
        ["Wandern", "1 Tour", "15 km", "1.311 Hm"],
    ];
    assert_eq!(rows(&page), sports);
    assert_eq!(page.unrecorded, "");
}

#[test]
fn what_is_nothing_is_not_told() {
    assert!(numbers(&ReviewInput::default(), &nothing()).is_empty());
    assert!(closing(&ReviewInput::default(), &nothing(), &Named::default()).is_empty());
    // Days alone make no page of numbers.
    let days = with_days(&[(1, DayKind::Ski)]);
    assert!(numbers(&ReviewInput::default(), &days).is_empty());
    // A tour without a value, one that does not count, and one on the spot.
    let bare = tour(1, Activity::Bike, date(5, 1), [km(0.0); 2]);
    let partly = ReviewTour {
        standing: Standing::PartlyCar,
        ..ridden(2, date(5, 1), &[(Activity::Bike, 9.0, 90.0)])
    };
    let mut input = of(vec![bare, partly], vec![]);
    let mut outline = nothing();
    outline.between = vec![Uuid::from_u128(1), Uuid::from_u128(2)];
    assert!(numbers(&input, &outline).is_empty());
    assert!(closing(&input, &outline, &Named::default()).is_empty());
    input.tours[0] = ridden(1, date(5, 1), &[(Activity::Hike, 0.01, 0.4)]);
    let page = numbers(&input, &outline);
    let one = [("1", "Tour aufgezeichnet"), ("1", "Tag aufgezeichnet")];
    assert_eq!(figures(&page), one);
    assert_eq!(rows(&page), [["Wandern", "1 Tour", "", ""]]);
    // Neither a bar nor a record.
    assert!(closing(&input, &outline, &Named::default()).is_empty());
}

#[test]
fn a_year_of_flights_has_its_own_numbers() {
    let flights = vec![
        flown(1, date(6, 1), Some(12)),
        flown(2, date(6, 1), Some(63)),
        flown(3, date(6, 9), Some(5)),
    ];
    let mut input = of(vec![], flights);
    let page = numbers(&input, &nothing());
    assert_eq!(figures(&page), [("3", "Flüge"), ("2", "Flugtage")]);
    assert_eq!(rows(&page), [["Fliegen", "3 Flüge", "1:20 h", ""]]);
    let page = closing(&input, &nothing(), &Named::default());
    assert!(page.between.is_none() && page.most.is_empty());
    let [(name, best)] = &page.others[..] else {
        panic!("{page:?}");
    };
    let told = [&**name, &*best.value, &*best.date];
    assert_eq!(told, ["Längster Flug", "1:03 h", "1. Juni"]);
    // One nobody timed.
    input.flights.push(flown(4, date(6, 9), None));
    assert_eq!(rows(&numbers(&input, &nothing()))[0][2], "über 1:20 h");
    // Beside a tour they are a row, and their days count.
    input.tours = vec![ridden(5, date(7, 1), &[(Activity::Hike, 10.0, 0.0)])];
    let page = numbers(&input, &nothing());
    assert_eq!(figures(&page).last(), Some(&("3", "Tage aufgezeichnet")));
    assert_eq!(rows(&page)[1][0..2], ["Fliegen", "4 Flüge"]);
}

#[test]
fn days_outdoors_without_a_recording_are_counted_once() {
    let input = of(
        vec![ridden(1, date(5, 1), &[(Activity::Bike, 10.0, 0.0)])],
        vec![],
    );
    let told = |days: &[(u8, DayKind)]| numbers(&input, &with_days(days)).unrecorded;
    let bike = DayKind::Tour(Activity::Bike);
    let none = [
        (1, bike),
        (2, DayKind::Flight),
        (3, DayKind::Away),
        (4, DayKind::Home),
    ];
    assert_eq!(told(&none), "");
    let one = [(1, DayKind::Ski), (1, DayKind::Outdoors), (2, bike)];
    assert_eq!(told(&one), "Dazu kommt 1 Tag draußen ohne Aufzeichnung.");
    let several = [
        (1, DayKind::Ski),
        (2, DayKind::Mountains),
        (3, DayKind::Climbing),
        (4, DayKind::Bike),
        (5, DayKind::Outdoors),
    ];
    assert_eq!(
        told(&several),
        "Dazu kommen 5 Tage draußen ohne Aufzeichnung."
    );
}

#[test]
fn a_day_with_a_recording_is_not_told_again() {
    let climbing = |day: u8| views(u128::from(day) * 100, date(2, day), 4, "Klettern", km(60.0));
    let mut input = at_home();
    input.photos.extend((10..=12).flat_map(climbing));
    let told = |input: &ReviewInput| {
        let page = numbers(input, &outlined(input, ReviewKind::Outdoor));
        let days = page.figures.last().map(|(days, _)| days.clone());
        (days.unwrap_or_default(), page.unrecorded)
    };
    // A hike near by on the day in the middle.
    let mut hike = ridden(1, date(2, 11), &[(Activity::Hike, 9.0, 300.0)]);
    hike.line = tour(1, Activity::Hike, date(2, 11), [km(60.0), km(61.0)]).line;
    input.tours.push(hike);
    let more = "Dazu kommen 2 Tage draußen ohne Aufzeichnung.".to_owned();
    assert_eq!(told(&input), ("1".to_owned(), more.clone()));
    // Also if it was far from there.
    input.tours[0].line = tour(1, Activity::Hike, date(2, 11), [km(0.0), km(1.0)]).line;
    assert_eq!(told(&input), ("1".to_owned(), more));
}

#[test]
fn a_recording_over_midnight_is_one_day_and_a_long_one_each_with_points() {
    let mut night = ridden(1, date(5, 1), &[(Activity::Hike, 10.0, 0.0)]);
    night.end = at(date(5, 2), 6 * HOUR);
    night.line[1].time = Some(night.end);
    let days = |tour: &ReviewTour| {
        let page = numbers(&of(vec![tour.clone()], vec![]), &nothing());
        page.figures.last().unwrap().0.clone()
    };
    assert_eq!(days(&night), "1");
    let mut long = night;
    long.end = at(date(5, 9), 6 * HOUR);
    long.line[1].time = Some(long.end);
    assert_eq!(days(&long), "2");
}

#[test]
fn between_has_a_bar_for_each_month() {
    use Activity::Bike;
    let tours = vec![
        ridden(1, date(3, 1), &[(Bike, 10.0, 0.0)]),
        ridden(2, date(3, 31), &[(Bike, 30.0, 0.0)]),
        ridden(3, date(5, 1), &[(Bike, 80.0, 0.0)]),
        // In a chapter.
        ridden(4, date(6, 1), &[(Bike, 500.0, 0.0)]),
    ];
    let mut outline = nothing();
    outline.between = [1, 2, 3, 9].map(Uuid::from_u128).to_vec();
    let input = of(tours, vec![flown(9, date(8, 1), Some(20))]);
    let between = closing(&input, &outline, &Named::default())
        .between
        .unwrap();
    assert_eq!(between.total, "3 Touren · 120 km · 1 Flug");
    let bars = between.months.iter();
    let bars: Vec<_> = bars
        .map(|bar| (&*bar.name, &*bar.value, bar.share))
        .collect();
    let expected = [
        ("März", "40 km", 0.5),
        ("April", "", 0.0),
        ("Mai", "80 km", 1.0),
    ];
    assert_eq!(bars, expected);
    // From one year to the next.
    let mut input = input;
    input.tours[2].start = at(date(1, 5).replace_year(2031).unwrap(), 600);
    let between = closing(&input, &outline, &Named::default())
        .between
        .unwrap();
    let names: Vec<&str> = between.months.iter().map(|bar| &*bar.name).collect();
    assert_eq!(names.len(), 11);
    assert_eq!(
        (names[0], names[9], names[10]),
        ("März", "Dezember", "Januar")
    );
}

#[test]
fn the_most_is_told_for_each_sport_with_its_day() {
    use Activity::{Bike, Hike, Other};
    let mut high = ridden(3, date(8, 3), &[(Hike, 9.0, 1500.0)]);
    high.values.sections[0].max_ele_m = Some(3012.4);
    let mut input = of(
        vec![
            ridden(1, date(5, 1), &[(Bike, 84.3, 100.0)]),
            ridden(2, date(5, 2), &[(Bike, 60.0, 700.0)]),
            high,
            ridden(4, date(8, 4), &[(Other, 200.0, 0.0)]),
        ],
        vec![],
    );
    let told = |input: &ReviewInput| -> Vec<String> {
        let best = |best: Option<Best>| match best {
            Some(best) => format!("{}, {}", best.value, best.date),
            None => "-".to_owned(),
        };
        let page = closing(input, &nothing(), &Named::default());
        let lines = page.most.into_iter();
        let lines = lines.map(|l| format!("{}: {}; {}", l.name, best(l.far), best(l.up)));
        let others = page.others.into_iter();
        let others = others.map(|(name, record)| format!("{name}: {}", best(Some(record))));
        lines.chain(others).collect()
    };
    let expected = [
        "Radfahren: 84,3 km, 1. Mai; 700 Hm, 2. Mai",
        "Wandern: 9 km, 3. August; 1.500 Hm, 3. August",
        "Höchster Punkt: 3.012 m, 3. August",
    ];
    assert_eq!(told(&input), expected);
    // What does not count holds no record.
    input.tours[0].standing = Standing::PartlyCar;
    assert!(told(&input)[0].starts_with("Radfahren: 60 km, 2. Mai"));
    // Only tours nobody gave a sport.
    input.tours.drain(..3);
    assert_eq!(told(&input), ["Alle Touren: 200 km, 4. August; -"]);
}

#[test]
fn the_highest_point_is_the_peak_it_was_on() {
    let mut high = ridden(3, date(8, 3), &[(Activity::Hike, 9.0, 1500.0)]);
    high.values.sections[0].max_ele_m = Some(2821.4);
    let input = of(vec![high], vec![]);
    let peak = |name: &str, kind, ele| Place {
        name: name.into(),
        kind,
        at: km(100.0),
        ele,
    };
    let told = |day, places: Vec<Place>| {
        let named = Named {
            days: vec![(day, places)],
            ..Named::default()
        };
        let page = closing(&input, &nothing(), &named);
        // Nothing else changes.
        assert_eq!(page.most[0].up.as_ref().unwrap().date, "3. August");
        let (name, best) = &page.others[0];
        assert_eq!(name, "Höchster Punkt");
        format!("{}, {}", best.value, best.date)
    };
    let day = date(8, 3);
    let of_height = |ele| told(day, vec![peak("Hochspitz", PlaceKind::Peak, Some(ele))]);
    let recorded = "2.821 m, 3. August";
    assert_eq!(of_height(2868), "2.868 m, 3. August, Hochspitz");
    assert_eq!(of_height(2821), "2.821 m, 3. August, Hochspitz");
    assert_eq!(of_height(2881), "2.881 m, 3. August, Hochspitz");
    assert_eq!(of_height(2820), recorded);
    // A hut, and one without a height.
    let others = vec![
        peak("Hütte", PlaceKind::Hut, Some(2850)),
        peak("Hochspitz", PlaceKind::Peak, None),
    ];
    assert_eq!(told(day, others), recorded);
    // Of a tour of two days the day of the peak.
    let mut long = input.clone();
    long.tours[0].end = at(date(8, 4), 600);
    let named = Named {
        days: vec![(
            date(8, 4),
            vec![peak("Hochspitz", PlaceKind::Peak, Some(2868))],
        )],
        ..Named::default()
    };
    let page = closing(&long, &nothing(), &named);
    assert_eq!(page.others[0].1.date, "4. August, Hochspitz");
    // Of several the highest, as the strips tell its height too.
    let several = [("Vorspitz", 2830), ("Hochspitz", 2868)];
    let several = several.map(|(name, ele)| peak(name, PlaceKind::Peak, Some(ele)));
    assert_eq!(told(day, several.to_vec()), "2.868 m, 3. August, Hochspitz");
}

/// Its strip tells of it, though nobody recorded how high it was.
#[test]
fn a_peak_of_a_day_without_a_recording_can_be_the_highest_point() {
    let mut high = ridden(3, date(8, 3), &[(Activity::Hike, 9.0, 1500.0)]);
    high.values.sections[0].max_ele_m = Some(2821.4);
    let mut input = of(vec![high], vec![]);
    let peak = |ele| Place {
        name: "Hochspitz".into(),
        kind: PlaceKind::Peak,
        at: km(100.0),
        ele,
    };
    let told = |input: &ReviewInput, outline: &Outline, ele| {
        let named = Named {
            days: vec![(date(8, 9), vec![peak(ele)])],
            ..Named::default()
        };
        let best = closing(input, outline, &named).others.into_iter().next();
        best.map(|(_, best)| format!("{}, {}", best.value, best.date))
    };
    let on_peak = Some("3.084 m, 9. August, Hochspitz".to_owned());
    let recorded = Some("2.821 m, 3. August".to_owned());
    let nothing = nothing();
    assert_eq!(told(&input, &nothing, Some(3084)), on_peak);
    assert_eq!(told(&input, &nothing, Some(2500)), recorded);
    assert_eq!(told(&input, &nothing, None), recorded);
    // A day that is not in the book has no strip.
    let mut unticked = with_days(&[(9, DayKind::Mountains)]);
    unticked.chapters[0].days[0].ticked = true;
    unticked.chapters[0].days[0].date = date(8, 9);
    assert_eq!(told(&input, &unticked, Some(3084)), on_peak);
    unticked.chapters[0].days[0].ticked = false;
    assert_eq!(told(&input, &unticked, Some(3084)), recorded);
    unticked.chapters[0].days[0].ticked = true;
    unticked.chapters[0].ticked = false;
    assert_eq!(told(&input, &unticked, Some(3084)), recorded);
    // Perhaps a car was there.
    let mut drive = ridden(4, date(8, 9), &[(Activity::Hike, 9.0, 0.0)]);
    for standing in [Standing::LeftOut, Standing::PartlyCar] {
        drive.standing = standing;
        input.tours.push(drive.clone());
        assert_eq!(told(&input, &nothing, Some(3084)), recorded);
        input.tours.pop();
    }
    // Without any recording there is still the peak.
    input.tours.clear();
    assert_eq!(told(&input, &nothing, Some(3084)), on_peak);
}

#[test]
fn no_peak_that_was_reached_is_higher_than_the_highest_point() {
    let up_to = |id, day, metres| {
        let mut tour = ridden(id, day, &[(Activity::Hike, 9.0, 1500.0)]);
        tour.values.sections[0].max_ele_m = Some(metres);
        tour
    };
    // The lower recording was on the higher peak.
    let higher = up_to(1, date(8, 3), 2821.0);
    let lower = up_to(2, date(9, 6), 2815.0);
    let mut input = of(vec![higher, lower], vec![]);
    let peak = |ele| Place {
        name: "Hochspitz".into(),
        kind: PlaceKind::Peak,
        at: km(100.0),
        ele: Some(ele),
    };
    let told = |input: &ReviewInput, ele| {
        let named = Named {
            days: vec![(date(9, 6), vec![peak(ele)])],
            ..Named::default()
        };
        let best = &closing(input, &nothing(), &named).others[0].1;
        format!("{}, {}", best.value, best.date)
    };
    assert_eq!(told(&input, 2868), "2.868 m, 6. September, Hochspitz");
    assert_eq!(told(&input, 2818), "2.821 m, 3. August");
    // One that does not count holds no record.
    input.tours[1].standing = Standing::PartlyCar;
    assert_eq!(told(&input, 2868), "2.821 m, 3. August");
}

#[test]
fn the_values_of_days_and_chapters() {
    let partly = ReviewTour {
        standing: Standing::PartlyCar,
        ..ridden(3, date(5, 3), &[(Activity::Bike, 70.0, 0.0)])
    };
    let input = of(
        vec![
            ridden(1, date(5, 1), &[(Activity::Bike, 42.0, 1234.0)]),
            ridden(2, date(5, 2), &[(Activity::Bike, 60.0, 0.0)]),
            partly,
        ],
        vec![flown(9, date(5, 1), Some(48))],
    );
    let ids = |ids: &[u128]| ids.iter().copied().map(Uuid::from_u128).collect::<Vec<_>>();
    let day = |tours: &[u128], flights: &[u128]| day_values(&input, &ids(tours), &ids(flights));
    assert_eq!(day(&[1], &[]), "42 km · 1.234 Hm");
    assert_eq!(day(&[1], &[9]), "42 km · 1.234 Hm · 1 Flug, 0:48 h");
    assert_eq!(day(&[3], &[]), "");
    assert_eq!(day(&[], &[]), "");
    let chapter = chapter_values(&input, &ids(&[1, 2, 3]), &[]);
    assert_eq!(chapter, "2 Touren · 102 km · 1.234 Hm");
    assert_eq!(chapter_values(&input, &ids(&[3]), &[]), "");
    assert_eq!(chapter_values(&input, &[], &ids(&[9])), "1 Flug, 0:48 h");
}

#[test]
fn a_whole_year_adds_up_with_its_outline() {
    let mut input = of(
        vec![ridden(1, date(5, 1), &[(Activity::Bike, 42.0, 0.0)])],
        vec![],
    );
    for day in [10, 11, 12] {
        input.photos.extend(views(
            u128::from(day) * 100,
            date(2, day),
            4,
            "Skitour",
            km(60.0),
        ));
    }
    input.photos.extend(at_home().photos);
    let outline = outlined(&input, ReviewKind::Outdoor);
    let told = numbers(&input, &outline).unrecorded;
    assert_eq!(told, "Dazu kommen 3 Tage draußen ohne Aufzeichnung.");
    assert_eq!(
        closing(&input, &outline, &Named::default())
            .between
            .unwrap()
            .total,
        "1 Tour · 42 km"
    );
}

#[test]
fn a_tour_of_several_days_goes_on_until_its_last_one() {
    let mut long = ridden(1, date(8, 3), &[(Activity::Bike, 180.0, 1500.0)]);
    long.end = at(date(8, 5), 900);
    let short = ridden(2, date(8, 3), &[(Activity::Bike, 9.0, 0.0)]);
    let mut input = of(vec![long, short], vec![]);
    let told = |input: &ReviewInput, ids: &[u128]| {
        let ids: Vec<Uuid> = ids.iter().copied().map(Uuid::from_u128).collect();
        until(input, &ids)
    };
    assert_eq!(told(&input, &[1, 2]), Some(date(8, 5)));
    assert_eq!(told(&input, &[2]), None);
    // It is in no sum.
    input.tours[0].standing = Standing::PartlyCar;
    assert_eq!(told(&input, &[1, 2]), None);
}
