//! What days were, how far apart they are, and what was the most.

use super::*;

#[test]
fn days_of_their_own_say_how_far_apart_they_are() {
    let mut made = Made::new(ChapterKind::Group);
    let ski = DayKind::Tour(Activity::SkiTour);
    for (month, day) in [(2, 1), (2, 2), (2, 4), (2, 11), (2, 21), (3, 7), (3, 20)] {
        let id = 8_000 + 100 * u128::from(month) + u128::from(day);
        made.day(date(month, day), ski)
            .places(vec![town("Musterstadt", km(AWAY))])
            .photos(there(id, date(month, day)));
    }
    let told = facts(&made);
    assert_eq!(told[0], "Zeit: 1. Februar bis 20. März, 7 einzelne Tage");
    assert_eq!(told[1], "Vor allem: Skitour");
    let starts: Vec<String> = days(&made)
        .iter()
        .map(|line| line.split(':').next().unwrap().to_owned())
        .collect();
    assert_eq!(
        starts,
        [
            "1. Februar",
            "2. Februar",
            "4. Februar (zwei Tage später)",
            "11. Februar (eine Woche später)",
            "21. Februar (gut eine Woche später)",
            "7. März (zwei Wochen später)",
        ]
    );
}

#[test]
fn how_much_later_is_from_the_day_that_is_told_before() {
    let mut made = Made::new(ChapterKind::Group);
    made.day(date(2, 1), DayKind::Ski)
        .places(vec![town("Musterstadt", km(AWAY))])
        .photos(seen(100, date(2, 1), 1, &[]));
    made.day(date(2, 6), DayKind::Ski);
    made.day(date(2, 8), DayKind::Ski)
        .places(vec![town("Musterstadt", km(AWAY))])
        .photos(seen(200, date(2, 8), 1, &[]));
    assert_eq!(
        days(&made)[1],
        "8. Februar (eine Woche später): auf Ski; bei Musterstadt"
    );
    made.places.last_mut().unwrap().0 = date(6, 8);
    made.chapter.days.last_mut().unwrap().date = date(6, 8);
    assert_eq!(days(&made)[1], "8. Juni: auf Ski; bei Musterstadt");
}

#[test]
fn how_long_a_journey_took_is_said_in_words() {
    for (days, told) in [
        (2, "zwei Tage"),
        (5, "fünf Tage"),
        (6, "knapp eine Woche"),
        (7, "eine Woche"),
        (10, "gut eine Woche"),
        (11, "11 Tage"),
        (13, "knapp zwei Wochen"),
        (14, "zwei Wochen"),
        (17, "gut zwei Wochen"),
        (18, "18 Tage"),
        (21, "drei Wochen"),
    ] {
        let facts = facts(&journey(days));
        assert_eq!(facts[1], format!("Dauer: {told}"));
    }
}

#[test]
fn the_most_of_a_chapter_needs_three_days_and_no_tie() {
    let most = |tours: &[(f64, f64)]| {
        let mut made = journey(tours.len() as u8);
        for (at, (far, up)) in tours.iter().enumerate() {
            let tour = ride(at as u128 + 1, at as u8 + 1, *far, *up);
            made.chapter.days[at].tours.push(tour.id);
            made.input.tours.push(tour);
        }
        made
    };
    let count = |made: &Made| facts(made).join("\n").matches("des Kapitels").count();
    let three = [(9e3, 400.0), (8e3, 500.0), (7e3, 100.0)];
    assert_eq!(count(&most(&three)), 2);
    assert_eq!(count(&most(&three[..2])), 0);
    assert_eq!(count(&most(&[(9e3, 300.0), (9e3, 200.0), (7e3, 100.0)])), 0);
    // Not in a book for the family.
    let mut made = most(&three);
    made.kind = ReviewKind::Family;
    assert_eq!(count(&made), 0);
    // A tour of several days is not one day's.
    let mut made = most(&[(9e3, 400.0), (8e3, 500.0), (7e3, 100.0), (6e3, 90.0)]);
    made.input.tours[3].end = at(date(5, 5), 900);
    assert_eq!(count(&made), 0);
}

#[test]
fn the_most_of_a_chapter_is_only_told_if_every_day_is_known() {
    let four = || {
        let mut made = journey(4);
        for (at, day) in made.chapter.days.iter_mut().enumerate() {
            let tour = ride(
                at as u128 + 1,
                at as u8 + 1,
                9e3 + at as f64,
                400.0 + at as f64,
            );
            day.tours.push(tour.id);
            made.input.tours.push(tour);
        }
        made
    };
    let count = |made: &Made| facts(made).join("\n").matches("des Kapitels").count();
    assert_eq!(count(&four()), 2);
    // Of the others there would still be three.
    for standing in [Standing::PartlyCar, Standing::LeftOut] {
        let mut made = four();
        made.input.tours[0].standing = standing;
        assert_eq!(count(&made), 0, "{standing:?}");
        let mut made = four();
        made.tour(ReviewTour {
            standing,
            ..ride(9, 4, 9e5, 900.0)
        });
        assert_eq!(count(&made), 0, "{standing:?}");
    }
    let mut made = four();
    made.day(date(5, 5), DayKind::Mountains);
    assert_eq!(count(&made), 0);
    // Without a tick it is not in the chapter.
    made.chapter.days[4].ticked = false;
    assert_eq!(count(&made), 2);
    let mut made = four();
    made.day(date(5, 5), BIKE);
    assert_eq!(count(&made), 0);
    let mut made = four();
    made.flight(flight(9, date(5, 4), km(AWAY)));
    assert_eq!(count(&made), 0);
}

#[test]
fn what_was_reached_by_car_is_not_told() {
    for standing in [Standing::PartlyCar, Standing::LeftOut] {
        let mut made = journey(3);
        made.tour(ReviewTour {
            standing,
            ..noted(ride(1, 3, 9e4, 1_900.0), "Umgedreht")
        });
        made.places(vec![
            peak("Beispielkogel", km(AWAY), Some(2410)),
            pass("Beispieljoch", km(AWAY), Some(2292)),
            town("Musterstadt", km(AWAY)),
        ]);
        let told = facts(&made).join("\n");
        assert!(
            !told.contains("Beispielkogel") && !told.contains("Beispieljoch"),
            "{told}"
        );
        // Of one that is left out nothing is told, not even the note.
        let is_told = standing == Standing::PartlyCar;
        assert_eq!(told.contains("Musterstadt"), is_told, "{told}");
        assert_eq!(told.contains("Umgedreht"), is_told, "{told}");
    }
}

#[test]
fn a_tour_of_several_days_says_so() {
    let mut made = journey(3);
    let mut long = noted(ride(1, 1, 200_000.0, 900.0), "Zelt vergessen");
    long.end = at(date(5, 3), 900);
    made.chapter.days[0].tours.push(long.id);
    made.input.tours.push(long);
    assert_eq!(
        days(&made),
        [
            "1. Mai: mit dem Rad bis 3. Mai; bei Beispielort 1; \
             Notiz von der Tour vom 1. bis 3. Mai: <notiz>Zelt vergessen</notiz>",
            "2. Mai: mit dem Rad; bei Beispielort 2",
            "3. Mai: mit dem Rad; bei Beispielort 3",
        ]
    );
    // Only over midnight, it is of its first day.
    made.input.tours[0].end = at(date(5, 2), 60);
    assert!(days(&made)[0].starts_with("1. Mai: mit dem Rad; "));
    assert!(days(&made)[0].ends_with("; <notiz>Zelt vergessen</notiz>"));
}

#[test]
fn how_much_later_is_from_the_end_of_a_long_tour() {
    let mut made = Made::new(ChapterKind::Group);
    let mut long = ride(1, 1, 200_000.0, 900.0);
    long.end = at(date(5, 6), 900);
    made.day(date(5, 1), BIKE).tour(long);
    for day in [3, 5, 8] {
        made.day(date(5, day), BIKE)
            .photos(there(8_000 + u128::from(day), date(5, day)));
    }
    for (_, places) in &mut made.places {
        *places = vec![town("Musterstadt", km(AWAY))];
    }
    let starts: Vec<String> = days(&made)
        .iter()
        .map(|line| line.split(':').next().unwrap().to_owned())
        .collect();
    assert_eq!(
        starts,
        ["1. Mai", "3. Mai", "5. Mai", "8. Mai (zwei Tage später)"]
    );
}

#[test]
fn the_kind_of_a_tour_that_was_left_out_is_not_told() {
    let hike = |id, day| tour(id, Activity::Hike, date(5, day), [km(AWAY); 2]);
    let mut made = journey(3);
    made.chapter.days[0].tours.push(hike(1, 1).id);
    made.input.tours.push(hike(1, 1));
    // What the day is called by was left out, another tour was not.
    made.chapter.days[1].what = DayKind::Tour(Activity::Hike);
    made.chapter.days[1].tours = vec![hike(2, 2).id, ride(3, 2, 9e3, 90.0).id];
    made.input.tours.extend([hike(2, 2), ride(3, 2, 9e3, 90.0)]);
    made.input.tours[1].standing = Standing::LeftOut;
    assert_eq!(days(&made)[1], "2. Mai: mit dem Rad; bei Beispielort 2");
    // Nor if only a flight is left, or a tour that goes on.
    made.input.tours[2].standing = Standing::LeftOut;
    made.input.flights = vec![flight(4, date(5, 2), km(AWAY))];
    made.chapter.days[1].flights = vec![made.input.flights[0].values.id];
    let flown = "2. Mai: mit dem Gleitschirm; bei Beispielort 2";
    assert_eq!(days(&made)[1], flown);
    made.chapter.days[1].flights.clear();
    made.chapter.days[1].what = BIKE;
    made.input.tours[0].end = at(date(5, 2), 900);
    assert_eq!(days(&made)[1], "2. Mai: Wanderung; bei Beispielort 2");
}

#[test]
fn a_group_may_be_one_tour_or_one_day() {
    let mut made = Made::new(ChapterKind::Group);
    made.chapter.keywords = "Eis".into();
    made.day(date(5, 1), BIKE).tour(ride(1, 1, 9e3, 90.0));
    assert_eq!(facts(&made)[0], "Zeit: 1. Mai, ein Tag");
    made.input.tours[0].end = at(date(5, 3), 900);
    made.day(date(5, 3), BIKE);
    assert_eq!(facts(&made)[0], "Zeit: 1. bis 3. Mai, eine Tour");
    // How many days they are, nobody would count so.
    made.day(date(5, 6), BIKE);
    assert_eq!(facts(&made)[0], "Zeit: 1. bis 6. Mai");
}

#[test]
fn a_day_may_have_several_things() {
    let mut made = journey(2);
    made.tour(ride(1, 2, 9e3, 90.0))
        .tour(tour(2, Activity::Hike, date(5, 2), [km(AWAY); 2]))
        .flight(flight(3, date(5, 2), km(AWAY)))
        .flight(flight(4, date(5, 2), km(AWAY)));
    let told = "2. Mai: mit dem Rad, Wanderung, mit dem Gleitschirm; bei Beispielort 2";
    assert_eq!(days(&made)[1], told);
    // Of as many days the first counts first, and three are enough.
    made.chapter.days[0].ticked = false;
    made.chapter.keywords = "Eis".into();
    let all = "Vor allem: mit dem Rad; auch: Wanderung, mit dem Gleitschirm";
    assert_eq!(facts(&made)[2], all);
}
