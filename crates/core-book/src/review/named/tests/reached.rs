//! Only what somebody was on is named, not what they saw or came near to.

use super::*;

const YES: Option<&str> = Some("Beispielspitze, 2.104 m");

fn spitze() -> Vec<Place> {
    vec![peak("Beispielspitze", TOP, 2104)]
}

/// Days without a recording: 12 photos of skiing, the first of them near the peak.
fn skiing(near_peak: usize, metres: f64) -> ReviewInput {
    let mut input = at_home();
    let mut photos = views(100, date(2, 5), 12, "Skitour", beside(TOP, 3_000.0));
    for photo in &mut photos[..near_peak] {
        photo.place = Some(beside(TOP, metres));
    }
    photos[11].place = None;
    input.photos.extend(photos);
    input
}

#[test]
fn without_a_recording_two_photos_tell_the_peak() {
    let day = |photos, metres| named(&skiing(photos, metres), spitze());
    assert_eq!(strip(&day(2, 79.5), 100), YES);
    assert_eq!(strip(&day(2, 79.5), 105), YES);
    assert_eq!(strip(&day(1, 0.0), 100), None);
    assert_eq!(strip(&day(2, 80.5), 100), None);
    // Nobody knows where this one was.
    assert_eq!(strip(&day(2, 0.0), 111), None);
}

/// A little further off it has to be as high there.
#[test]
fn the_ground_tells_whether_photos_were_on_the_peak() {
    let day = |metres, ground: fn([f64; 2]) -> f32| {
        let map = Drawn {
            ground: Some(ground),
            ..drawn(spitze())
        };
        let named = named_on(&skiing(2, metres), &map);
        assert!(map.asked_heights.get() <= 1);
        strip(&named, 100).is_some()
    };
    assert!(day(149.5, |_| 2074.0));
    assert!(!day(149.5, |_| 2073.0));
    assert!(!day(150.5, |_| 2104.0));
    assert!(!day(100.0, |_| f32::NAN));
    // So near it does not matter.
    assert!(day(79.5, |_| 0.0));
    // Of the right place: high only there, some 50 m around.
    let there = |at: [f64; 2]| match metres(at, beside(TOP, 100.0)) < 50.0 {
        true => 2100.0,
        false => 0.0,
    };
    assert!(day(100.0, there));
    assert!(!day(-100.0, there));
}

/// The map may have a peak twice, from two regions.
#[test]
fn a_photo_counts_once() {
    let twice = [
        spitze(),
        vec![peak("Beispielspitze", beside(TOP, 40.0), 2104)],
    ]
    .concat();
    assert_eq!(strip(&named(&skiing(1, 20.0), twice), 100), None);
}

/// The other photos of a day somebody recorded are of the same people; where they were
/// is known.
#[test]
fn photos_tell_no_peak_on_a_day_with_heights_or_a_flight() {
    let day = date(2, 5);
    let elsewhere = beside(TOP, 60_000.0);
    let of = |input: &ReviewInput| strip(&named(input, spitze()), 100).map(str::to_owned);
    let mut hiked = skiing(3, 0.0);
    hiked.tours.push(hike(1, day, elsewhere, 1500.0));
    assert_eq!(of(&hiked), None);
    // One that knows no heights tells nothing, nor one of another day.
    hiked.tours[0].line.iter_mut().for_each(|p| p.ele = None);
    assert_eq!(of(&hiked).as_deref(), YES);
    let mut before = skiing(3, 0.0);
    before.tours.push(hike(1, date(2, 4), elsewhere, 1500.0));
    assert_eq!(of(&before).as_deref(), YES);
    let mut flown = skiing(3, 0.0);
    flown.flights.push(flight(7, day, elsewhere));
    assert_eq!(of(&flown), None);
}

#[test]
fn photos_tell_no_hut_on_a_day_with_a_flight() {
    let hut = || vec![place(Hut, "Musterhütte", TOP, None)];
    let mut input = skiing(3, 0.0);
    assert_eq!(strip(&named(&input, hut()), 100), Some("Musterhütte"));
    input.flights.push(flight(7, date(2, 5), TOP));
    assert_eq!(strip(&named(&input, hut()), 100), None);
}

/// So it is with a recording that knows no heights.
#[test]
fn photos_tell_the_peak_of_a_tour_without_heights() {
    let mut input = one_hike(TOP, 2100.0);
    input.tours[0].line.iter_mut().for_each(|p| p.ele = None);
    assert!(strip(&named(&input, spitze()), 100).is_some());
    // With heights they say that it was lower.
    let line = &mut input.tours[0].line;
    line.iter_mut().for_each(|p| p.ele = Some(900.0));
    assert_eq!(strip(&named(&input, spitze()), 100), None);
}

#[test]
fn a_col_below_a_peak_is_not_the_peak() {
    let at = |metres, ele| told(ele, vec![peak("Beispielspitze", beside(TOP, metres), 2104)]);
    let yes = YES.map(str::to_owned);
    assert_eq!(at(79.5, 2044.0), yes);
    assert_eq!(at(79.5, 2043.0), None);
    assert_eq!(at(80.5, 2074.0), yes);
    assert_eq!(at(80.5, 2073.0), None);
    assert_eq!(at(149.5, 2074.0), yes);
    assert_eq!(at(150.5, 2104.0), None);
    // Nobody knows how far below it was.
    let bare = |metres| told(2100.0, vec![place(Peak, "Kopf", beside(TOP, metres), None)]);
    assert_eq!(bare(79.5), Some("Kopf".into()));
    assert_eq!(bare(80.5), None);
}

#[test]
fn of_two_peaks_the_recorded_height_has_to_fit_the_higher_one() {
    let on = |ele| {
        let lower = peak("Vorgipfel", beside(TOP, 20.0), 2050);
        told(
            ele,
            vec![lower, peak("Beispielspitze", beside(TOP, -50.0), 2104)],
        )
    };
    assert_eq!(on(2078.0).as_deref(), YES);
    // In the middle, and nearer to the lower one.
    assert_eq!(on(2077.0), None);
    assert_eq!(on(2050.0), None);
    // The higher one is too high for it.
    assert_eq!(on(2040.0), Some("Vorgipfel, 2.050 m".into()));
}

#[test]
fn a_pass_nearer_than_the_peak_stands_for_the_tour() {
    let on = |ele, pass_at, pass: Option<i32>| {
        let pass = place(Pass, "Musterjoch", beside(TOP, pass_at), pass);
        told(
            ele,
            vec![peak("Beispielspitze", beside(TOP, 60.0), 2104), pass],
        )
    };
    let joch = |ele: &str| Some(format!("Musterjoch, {ele} m"));
    assert_eq!(on(2060.0, -50.0, Some(2060)), joch("2.060"));
    assert_eq!(on(2060.0, -50.0, Some(2090)), joch("2.090"));
    assert_eq!(on(2060.0, -50.0, Some(2091)).as_deref(), YES);
    assert_eq!(on(2060.0, -61.0, Some(2060)).as_deref(), YES);
    assert_eq!(on(2060.0, -50.0, None).as_deref(), YES);
}

#[test]
fn a_pass_is_as_high_as_the_line_there() {
    let on = |ele| told(1800.0, vec![place(Pass, "Musterjoch", TOP, Some(ele))]).is_some();
    assert!(on(1860) && on(1740));
    assert!(!on(1861) && !on(1739));
}

/// One of the same name that was not reached does not hide the one that was.
#[test]
fn a_pass_with_a_namesake_is_found() {
    let joch = |metres| place(Pass, "Musterjoch", beside(TOP, metres), None);
    let mut far = joch(0.0);
    far.at[0] += 400.0 / 111_195.0;
    assert_eq!(
        told(1800.0, vec![far, joch(0.0)]),
        Some("Musterjoch".into())
    );
}

/// Up to a hut in the afternoon, down in the morning: less than 24 hours.
#[test]
fn a_night_in_a_hut_makes_two_days() {
    let mut input = at_tops();
    let (first, second) = (
        hike(1, date(6, 1), TOP, 1500.0),
        hike(1, date(6, 2), other(), 2100.0),
    );
    let long = &mut input.tours[0];
    long.start = at(date(6, 1), 720);
    long.end = at(date(6, 2), 700);
    long.line = [first.line, second.line].concat();
    let map = || vec![peak("Erster", TOP, 1500), peak("Zweiter", other(), 2100)];
    let days = name_days(&input, map());
    assert_eq!(
        days,
        [Some("Erster".to_owned()), Some("Zweiter".to_owned())]
    );
    // Without times nobody knows what was on which day.
    let line = &mut input.tours[0].line;
    line.iter_mut().for_each(|p| p.time = None);
    let days = name_days(&input, map());
    assert_eq!(
        days,
        [Some("Zweiter".to_owned()), Some("Zweiter".to_owned())]
    );
}

/// The peak of the 1st and of the 2nd of June, however the days are put into chapters.
fn name_days(input: &ReviewInput, places: Vec<Place>) -> [Option<String>; 2] {
    let mut outline = outlined(&at_home(), ReviewKind::Outdoor);
    let day = |day: u8, tours: Vec<Uuid>| crate::review::OutlineDay {
        date: date(6, day),
        what: DayKind::Tour(Activity::Hike),
        tours,
        flights: Vec::new(),
        photos: (0..4)
            .map(|i| Uuid::from_u128(u128::from(day) * 100 + i))
            .collect(),
        ticked: true,
    };
    outline.chapters = vec![crate::review::Chapter {
        id: Uuid::nil(),
        kind: crate::review::ChapterKind::Journey,
        title: "Schlicht".into(),
        keywords: String::new(),
        ticked: true,
        own_title: false,
        days: vec![day(1, vec![Uuid::from_u128(1)]), day(2, Vec::new())],
    }];
    let named = name_places(input, &outline, &drawn(places));
    [0, 1].map(|day| {
        let mut places = named.days[day].1.iter();
        places.find(|p| p.kind == Peak).map(|p| p.name.clone())
    })
}

/// By bike a pass is soon left behind.
#[test]
fn on_wheels_a_pass_is_told_only_near_it() {
    let by = |activity, metres: f64, place: PlaceKind| {
        let mut input = one_hike(TOP, 1800.0);
        input.tours[0].activity = activity;
        let mut photos = input
            .photos
            .iter_mut()
            .filter(|p| p.from != PhotoFrom::None);
        photos.next().unwrap().place = Some(beside(TOP, metres));
        photos.next().unwrap().place = None;
        let ele = Some(1800);
        let there = |kind, name, metres| super::place(kind, name, beside(TOP, metres), ele);
        let map = vec![there(place, "Oben", 0.0), there(Town, "Dorf", 3_000.0)];
        let named = named(&input, map);
        let of = |id| strip(&named, id).map(str::to_owned);
        (of(100), of(101))
    };
    for kind in [Peak, Pass] {
        let up = Some("Oben, 1.800 m".to_owned());
        let town = Some("Dorf".to_owned());
        for activity in [Activity::Bike, Activity::Mtb, Activity::Longboard] {
            // Nor is it told of one nobody knows the place of.
            assert_eq!(by(activity, 1_990.0, kind), (up.clone(), None));
            assert_eq!(by(activity, 2_010.0, kind), (town.clone(), None));
        }
        assert_eq!(by(Activity::Hike, 4_990.0, kind), (up.clone(), up));
    }
}
