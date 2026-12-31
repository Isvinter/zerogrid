use core_track::Activity;

use super::*;
use crate::review::telling::testing::{Made, pass, peak};
use crate::review::testing::{at, date, flight, km, tour};
use crate::review::{ChapterKind, DayKind, ReviewKind, ReviewTour, Standing};

const ALL: [DayKind; 16] = [
    DayKind::Tour(Activity::Bike),
    DayKind::Tour(Activity::Longboard),
    DayKind::Tour(Activity::Mtb),
    DayKind::Tour(Activity::Hike),
    DayKind::Tour(Activity::SkiTour),
    DayKind::Tour(Activity::Other),
    DayKind::Tour(Activity::Flight),
    DayKind::Flight,
    DayKind::Ski,
    DayKind::Mountains,
    DayKind::Climbing,
    DayKind::Bike,
    DayKind::Outdoors,
    DayKind::Away,
    DayKind::Home,
    DayKind::Tour(Activity::Bike),
];

fn plain(made: &Made) -> String {
    made.told(plain_text)
}

fn of(id: u128, activity: Activity, day: u8, km_m: f64, up: f64) -> ReviewTour {
    Made::with_values(tour(id, activity, date(2, day), [km(100.0); 2]), km_m, up)
}

/// So many days from the first of February on, with a tour of 60 km each if it is one.
fn days(kind: DayKind, count: u8) -> Made {
    let mut made = Made::new(ChapterKind::Journey);
    for day in 1..=count {
        made.day(date(2, day), kind);
        if let DayKind::Tour(activity) = kind {
            made.tour(of(day.into(), activity, day, 60_000.0, 900.0));
        }
    }
    made
}

#[test]
fn one_tour_is_told_with_its_day() {
    let mut made = Made::new(ChapterKind::Group);
    made.day(date(2, 8), DayKind::Tour(Activity::SkiTour))
        .tour(of(1, Activity::SkiTour, 8, 8_000.0, 1_050.0));
    assert_eq!(
        plain(&made),
        "Eine Skitour am 8. Februar, 8 km und 1.050 Höhenmeter."
    );
    made.tour(of(2, Activity::Bike, 8, 5_000.0, 0.0))
        .tour(of(3, Activity::Bike, 8, 5_000.0, 0.0));
    assert_eq!(
        plain(&made),
        "Eine Skitour und zwei Radtouren am 8. Februar, 18 km und 1.050 Höhenmeter."
    );
}

#[test]
fn many_days_are_told_with_sums_and_the_highest_point() {
    let mut made = days(DayKind::Tour(Activity::Bike), 7);
    for tour in &mut made.input.tours {
        tour.values.sections[0].max_ele_m = Some(2_290.0);
        tour.line[1].ele = Some(2_290.0);
    }
    let start = "Sieben Tage mit dem Rad im Februar, 420 km und 6.300 Höhenmeter.";
    assert_eq!(plain(&made), format!("{start} Höchster Punkt: 2.290 m."));
    made.places(vec![peak("Beispielkogel", km(100.0), Some(2292))]);
    assert_eq!(
        plain(&made),
        format!("{start} Höchster Punkt: Beispielkogel, 2.292 m.")
    );
}

#[test]
fn what_is_not_recorded_is_said() {
    let mut made = days(DayKind::Tour(Activity::SkiTour), 1);
    made.day(date(2, 9), DayKind::Ski);
    assert_eq!(
        plain(&made),
        "Zwei Tage auf Ski im Februar. Davon aufgezeichnet: 60 km und 900 Höhenmeter."
    );
    let mut made = days(DayKind::Tour(Activity::SkiTour), 2);
    made.input.tours[1].standing = Standing::PartlyCar;
    assert!(plain(&made).contains("Davon aufgezeichnet: 60 km"));
    made.input.tours[0].standing = Standing::PartlyCar;
    assert_eq!(plain(&made), "Zwei Tage auf Ski im Februar.");
}

#[test]
fn different_days_are_only_days_on_the_way() {
    let mut made = days(DayKind::Ski, 2);
    made.day(date(3, 9), DayKind::Bike);
    assert_eq!(plain(&made), "Drei Tage unterwegs im Februar und März.");
}

#[test]
fn what_most_days_were_is_told() {
    // So many by bike, then so many on ski.
    let of = |bike: u8, ski: u8| {
        let mut made = days(DayKind::Bike, bike);
        for day in 1..=ski {
            made.day(date(3, day), DayKind::Ski);
        }
        plain(&made)
    };
    assert_eq!(
        of(8, 1),
        "Neun Tage unterwegs, meist mit dem Rad, im Februar und März."
    );
    let quarter = "Vier Tage unterwegs, meist mit dem Rad, im Februar und März.";
    assert_eq!(of(3, 1), quarter);
    assert_eq!(of(5, 2), "Sieben Tage unterwegs im Februar und März.");
    // Nothing is mostly on the way.
    let mut made = days(DayKind::Away, 3);
    made.day(date(2, 9), DayKind::Ski);
    assert_eq!(plain(&made), "Vier Tage unterwegs im Februar.");
}

#[test]
fn a_long_tour_counts_with_all_its_days() {
    let mut made = days(DayKind::Ski, 3);
    made.day(date(2, 4), DayKind::Tour(Activity::Bike)).tour(of(
        1,
        Activity::Bike,
        4,
        60_000.0,
        900.0,
    ));
    made.input.tours[0].end = at(date(2, 12), 900);
    let told = plain(&made);
    let start = "Zwölf Tage unterwegs, meist mit dem Rad, im Februar.";
    assert!(told.starts_with(start), "{told}");
}

#[test]
fn a_tour_that_was_left_out_does_not_name_the_days() {
    let mut made = days(DayKind::Tour(Activity::Hike), 2);
    made.chapter.days[1].what = DayKind::Tour(Activity::Bike);
    made.tour(of(9, Activity::Bike, 2, 9_000.0, 0.0));
    made.input.tours[2].standing = Standing::LeftOut;
    assert!(plain(&made).starts_with("Zwei Tage zu Fuß im Februar"));
}

#[test]
fn flights_are_told_by_number_and_time() {
    let of = |id, day| {
        let mut flight = flight(id, date(5, day), km(100.0));
        flight.values.duration_s = Some(2_700);
        flight
    };
    let mut made = Made::new(ChapterKind::Group);
    made.day(date(5, 4), DayKind::Flight).flight(of(1, 4));
    assert_eq!(
        plain(&made),
        "Ein Gleitschirmflug am 4. Mai, 0:45 h in der Luft."
    );
    made.day(date(5, 6), DayKind::Flight)
        .flight(of(2, 6))
        .flight(of(3, 6));
    assert_eq!(
        plain(&made),
        "Zwei Tage mit dem Gleitschirm im Mai, drei Flüge und 2:15 h in der Luft."
    );
}

#[test]
fn a_flight_beside_a_tour_is_told_for_itself() {
    let mut made = days(DayKind::Tour(Activity::SkiTour), 1);
    let mut flight = flight(2, date(2, 1), km(100.0));
    flight.values.duration_s = Some(1_200);
    made.flight(flight);
    assert_eq!(
        plain(&made),
        "Eine Skitour und ein Gleitschirmflug am 1. Februar. \
         Touren: 60 km und 900 Höhenmeter. In der Luft: 0:20 h."
    );
}

#[test]
fn a_tour_of_several_days_tells_all_of_them() {
    let mut made = days(DayKind::Tour(Activity::Bike), 1);
    made.input.tours[0].end = at(date(2, 3), 900);
    assert_eq!(
        plain(&made),
        "Eine Radtour vom 1. bis 3. Februar, 60 km und 900 Höhenmeter."
    );
}

#[test]
fn a_tour_over_midnight_is_of_its_first_day() {
    let mut made = days(DayKind::Tour(Activity::Hike), 1);
    made.input.tours[0].end = at(date(2, 2), 60);
    let start = "Eine Wanderung am 1. Februar, 60 km und 900 Höhenmeter.";
    assert_eq!(plain(&made), start);
}

#[test]
fn a_long_tour_beside_another_says_how_long_it_took() {
    let mut made = days(DayKind::Tour(Activity::Bike), 1);
    made.input.tours[0].end = at(date(2, 3), 900);
    made.tour(of(2, Activity::Hike, 1, 5_000.0, 0.0));
    assert_eq!(
        plain(&made),
        "Eine Radtour bis 3. Februar und eine Wanderung am 1. Februar, 65 km und 900 Höhenmeter."
    );
}

/// Two days on foot, one higher than the other, the second by a pass.
fn heights(up: f64, standing: Standing) -> Made {
    let mut made = days(DayKind::Tour(Activity::Hike), 2);
    made.places(vec![pass("Beispieljoch", km(100.0), Some(2292))]);
    let of_days = [(up, Standing::Counts), (2_290.0, standing)];
    for (tour, (up, standing)) in made.input.tours.iter_mut().zip(of_days) {
        tour.values.sections[0].max_ele_m = Some(up);
        tour.line[1].ele = Some(up as f32);
        tour.standing = standing;
    }
    made
}

#[test]
fn a_pass_reached_by_car_is_not_the_highest_point() {
    let highest = |made: &Made| plain(made).split(". ").last().unwrap().to_owned();
    let made = heights(1_200.0, Standing::Counts);
    let joch = "Höchster Punkt: Beispieljoch, 2.292 m.";
    assert!(plain(&made).ends_with(joch), "{}", highest(&made));
    for standing in [Standing::PartlyCar, Standing::LeftOut] {
        let told = plain(&heights(1_200.0, standing));
        assert!(!told.contains("Beispieljoch"), "{told}");
        assert!(told.contains("Punkt: 1.200 m."), "{told}");
    }
    // Nor if the drive began the day before.
    let mut made = heights(1_200.0, Standing::Counts);
    made.input.tours[0].standing = Standing::PartlyCar;
    made.input.tours[0].end = at(date(2, 2), 900);
    assert!(!plain(&made).contains("Beispieljoch"));
}

#[test]
fn a_guessed_day_without_a_tour_may_have_the_highest_point() {
    let mut made = heights(1_200.0, Standing::Counts);
    made.day(date(2, 3), DayKind::Ski)
        .places(vec![peak("Beispielkogel", km(100.0), Some(2_410))]);
    let told = plain(&made);
    assert!(
        told.ends_with("Höchster bekannter Punkt: Beispielkogel, 2.410 m."),
        "{told}"
    );
}

#[test]
fn a_low_highest_point_is_not_worth_it() {
    let mut made = heights(999.0, Standing::LeftOut);
    assert!(!plain(&made).contains("Punkt"));
    made = heights(1_000.0, Standing::LeftOut);
    assert!(plain(&made).contains("Punkt: 1.000 m."));
}

#[test]
fn a_book_for_the_family_has_no_values() {
    let mut made = heights(1_200.0, Standing::Counts);
    made.kind = ReviewKind::Family;
    assert_eq!(plain(&made), "Zwei Tage zu Fuß im Februar.");
    let mut flight = flight(9, date(2, 2), km(100.0));
    flight.values.duration_s = Some(1_200);
    made.flight(flight);
    assert_eq!(plain(&made), "Zwei Tage zu Fuß im Februar.");
}

#[test]
fn every_kind_has_a_sentence_for_one_day_and_for_many() {
    for kind in ALL {
        for count in [1, 2, 13] {
            let text = plain(&days(kind, count));
            assert!(text.ends_with('.') && !text.contains("  "), "{text}");
            assert!(
                text.starts_with(char::is_uppercase) || count == 13,
                "{text}"
            );
            assert!(!text.contains(" 0 ") && !text.contains("Hause"), "{text}");
            let start = match count {
                1 => "Ein",
                2 => "Zwei Tage",
                _ => "13 Tage",
            };
            assert!(text.starts_with(start), "{text}");
            assert!(!(count == 1 && text.contains("Tage ")), "{text}");
        }
    }
}

#[test]
fn a_chapter_without_days_has_no_text() {
    assert_eq!(plain(&Made::new(ChapterKind::Group)), "");
}
