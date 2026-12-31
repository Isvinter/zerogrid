//! What stays although a new list has no place for it.

use super::*;

/// The user has a chapter that is not enough for one any more.
#[track_caller]
fn stays(edited: &Edited, title: &str, days: &[(Date, usize)]) {
    let fresh = outlined(&edited.input, edited.kind);
    let of_it = |chapter: &Chapter| chapter.days.iter().any(|day| day.date == days[0].0);
    assert!(!fresh.chapters.iter().any(of_it), "a new list has it");
    let renewed = edited.renewed();
    let chapter = chapter(&renewed, title);
    let there = chapter.days.iter().map(|day| (day.date, day.photos.len()));
    assert_eq!(there.collect::<Vec<_>>(), days);
    assert!(!renewed.hints.iter().any(|hint| hint == LOST));
}

#[test]
fn a_journey_of_which_a_day_is_left_keeps_it() {
    let mut edited = Edited::new(ReviewKind::Family);
    edited.title("Unterwegs im April", "Bei Oma");
    let gone = [date(4, 10), date(4, 11)];
    let photos = &mut edited.input.photos;
    photos.retain(|photo| !gone.contains(&photo.offer.taken.date()));
    // Three are left of the last day.
    let last = [61_203, 61_204];
    photos.retain(|photo| !last.contains(&photo.offer.id.as_u128()));
    stays(&edited, "Bei Oma", &[(date(4, 12), 3)]);
    edited
        .input
        .photos
        .retain(|photo| photo.offer.taken.date() != date(4, 12));
    assert_eq!(edited.renewed().hints.last().unwrap(), LOST);
}

#[test]
fn a_month_with_few_photos_left_keeps_them() {
    let mut edited = Edited::new(ReviewKind::Mixed);
    edited.edit(OutlineEdit::Keywords {
        chapter: edited.id("Oktober"),
        keywords: "Laub".into(),
    });
    let gone = [58_002, 58_003];
    let photos = &mut edited.input.photos;
    photos.retain(|photo| !gone.contains(&photo.offer.id.as_u128()));
    stays(&edited, "Oktober", &[(date(10, 5), 2), (date(10, 22), 1)]);
}

#[test]
fn a_day_that_was_recorded_after_all_stays_in_its_chapter() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title("Auf Ski, 12. – 20. Februar", "Emmas Skitage");
    // It has none of the photos.
    let mut found = tour(900, Activity::Other, date(2, 12), [km(170.0); 2]);
    found.line[1].at = km(170.1);
    edited.input.tours.push(found);
    edited
        .input
        .photos
        .retain(|photo| photo.offer.taken.date() != date(2, 20));
    let renewed = edited.renewed();
    let days = &chapter(&renewed, "Emmas Skitage").days;
    assert_eq!((days.len(), days[0].photos.len()), (1, 6));
}

#[test]
fn a_loose_day_that_is_there_stays_in_the_list() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    let found = tour(900, Activity::Other, date(5, 25), [km(70.0); 2]);
    edited.input.tours.push(found);
    assert_eq!(outlined(&edited.input, edited.kind).loose.len(), 1);
    let renewed = edited.renewed();
    let loose: Vec<Date> = renewed.loose.iter().map(|day| day.date).collect();
    assert_eq!(loose, [date(5, 25), date(11, 10)]);
    // With the photos on the tour it is no day of its own.
    let id = Uuid::from_u128(900);
    for photo in &mut edited.input.photos {
        if photo.offer.taken.date() == date(5, 25) {
            photo.from = PhotoFrom::Tour(id);
        }
    }
    let renewed = edited.renewed();
    assert!(renewed.loose.len() == 1 && renewed.between.contains(&id));
}

#[test]
fn a_photo_of_another_day_stays_in_its_chapter_if_it_has_no_other_place() {
    let mut edited = Edited::new(ReviewKind::Family);
    edited.title("Unterwegs im April", "Bei Oma");
    let photos = &mut edited.input.photos;
    let last = [61_203, 61_204];
    photos.retain(|photo| {
        let day = photo.offer.taken.date();
        day != date(4, 10) && day != date(4, 11)
    });
    for photo in photos.iter_mut() {
        if photo.offer.taken.date() == date(4, 12) {
            photo.offer.taken.0 += 24 * 60 * 60 * 1000;
        }
    }
    photos.retain(|photo| !last.contains(&photo.offer.id.as_u128()));
    stays(&edited, "Bei Oma", &[(date(4, 13), 3)]);
}

#[test]
fn a_loose_day_that_was_left_out_comes_back_beside_its_recording() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    let camp = At::Loose(date(5, 25));
    edited.edit(OutlineEdit::LeaveOut(camp));
    // Later its tour is found, with one of the photos on it, and more of that kind.
    let id = Uuid::from_u128(900);
    let mut found = tour(900, Activity::SkiTour, date(5, 25), [km(170.0); 2]);
    found.start.0 -= 60_000;
    edited.input.tours.push(found);
    for (id, day) in (901..).zip([26, 27, 28]) {
        let more = tour(id, Activity::SkiTour, date(5, day), [km(170.0); 2]);
        add_tour(&mut edited.input, more, 4);
    }
    for photo in &mut edited.input.photos {
        if photo.offer.id.as_u128() == 57_000 {
            photo.from = PhotoFrom::Tour(id);
        }
    }
    edited.outline = edited.renewed();
    let left_out = &edited.outline.left_out[0].day;
    assert_eq!((left_out.tours.len(), left_out.photos.len()), (1, 3));
    let before = everything(&edited.outline, &edited.input);
    edited.edit(OutlineEdit::TakeBack { at: 0 });
    assert!(everything(&edited.outline, &edited.input) == before);
    assert!(edited.outline.between.contains(&id));
    let day = &edited.outline.loose[0];
    assert_eq!(numbers(&day.photos), [57_001, 57_002]);
    assert!(day.date == date(5, 25) && !day.what.is_recorded() && !day.ticked);
}

#[test]
fn a_journey_keeps_its_title_if_the_clock_of_the_camera_was_wrong() {
    let mut edited = Edited::new(ReviewKind::Family);
    edited.title("Unterwegs im April", "Bei Oma");
    for photo in &mut edited.input.photos {
        if photo.offer.taken.date().month() == date(4, 1).month() {
            photo.offer.taken.0 += 24 * 60 * 60 * 1000;
        }
    }
    let renewed = edited.renewed();
    let days = dates(chapter(&renewed, "Bei Oma"));
    assert_eq!(days, [date(4, 11), date(4, 12), date(4, 13)]);
    assert!(!renewed.hints.iter().any(|hint| hint == LOST));
    assert_eq!(renewed.chapters.len(), edited.outline.chapters.len());
}
