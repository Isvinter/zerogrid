//! What is only away for a while keeps its place in the list.

use super::*;
use crate::review::{LeftOut, ReviewPhoto};

const FIRST_SKI: &str = "Auf Ski, 5. – 6. Februar";
const SKI: &str = "Auf Ski, 12. – 20. Februar";

impl Edited {
    /// Renews the list, as the user does it.
    fn renew(&mut self) {
        self.outline = self.renewed();
    }

    /// A list with something of everything the user can do to days of a folder.
    fn of_folder() -> Edited {
        let mut edited = Edited::new(ReviewKind::Outdoor);
        let [chapter, second] = [FIRST_SKI, SKI].map(|title| edited.id(title));
        edited.title(FIRST_SKI, "Emmas Schnee");
        edited.edit(OutlineEdit::Keywords {
            chapter,
            keywords: "Pulver".into(),
        });
        edited.edit(OutlineEdit::LeaveOut(At::Day {
            chapter,
            date: date(2, 6),
        }));
        edited.edit(OutlineEdit::Kind {
            chapter: second,
            date: date(2, 12),
            what: DayKind::Climbing,
        });
        edited.edit(OutlineEdit::TickDay {
            chapter: second,
            date: date(2, 20),
            on: false,
        });
        edited.edit(OutlineEdit::LeaveOut(At::Loose(date(5, 25))));
        edited.renew();
        edited
    }

    fn left_out(&self, id: u128) -> bool {
        let id = Uuid::from_u128(id);
        let mut left_out = self.outline.left_out.iter();
        left_out.any(|LeftOut { day, .. }| day.ids().any(|one| *one == id))
    }
}

/// The same but for the hints.
#[track_caller]
fn is_as(outline: &Outline, before: &Outline) {
    let hints = before.hints.clone();
    let same = Outline {
        hints,
        ..outline.clone()
    };
    assert_eq!(titles_of(outline), titles_of(before));
    assert!(same == *before);
}

#[test]
fn a_folder_that_is_not_connected_for_a_while_changes_nothing() {
    let mut edited = Edited::of_folder();
    let before = edited.outline.clone();
    let photos = unplug(&mut edited.input, is_of_folder);
    // A new list has none of these days.
    let fresh = outlined(&edited.input, edited.kind);
    assert!(fresh.chapters.len() == 3 && fresh.loose.is_empty());
    for _ in 0..2 {
        edited.renew();
        is_as(&edited.outline, &before);
        assert!(!edited.outline.hints.iter().any(|hint| hint == LOST));
    }
    plug_in(&mut edited.input, photos);
    edited.renew();
    is_as(&edited.outline, &before);
}

#[test]
fn a_day_of_which_a_part_is_away_stays_whole() {
    let mut edited = Edited::of_folder();
    let before = edited.outline.clone();
    let is_first =
        |photo: &ReviewPhoto| is_of_folder(photo) && photo.offer.id.as_u128().is_multiple_of(2);
    let photos = unplug(&mut edited.input, is_first);
    edited.renew();
    is_as(&edited.outline, &before);
    plug_in(&mut edited.input, photos);
    edited.renew();
    is_as(&edited.outline, &before);
}

#[test]
fn a_photo_of_a_tour_whose_file_is_missing_stays_on_its_day() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.edit(OutlineEdit::LeaveOut(At::Day {
        chapter: edited.id(RIDE),
        date: date(8, 4),
    }));
    edited.edit(OutlineEdit::Move {
        from: At::Between(Uuid::from_u128(LONG)),
        to: None,
    });
    edited.renew();
    let before = edited.outline.clone();
    let photos = unplug(&mut edited.input, |photo| photo.from != PhotoFrom::None);
    // Without the file nobody knows when it was taken.
    edited.input.away.photos.iter_mut().for_each(|photo| {
        photo.taken = crate::review::testing::at(photo.taken.date(), 0);
    });
    edited.renew();
    let tours = |outline: &Outline| {
        let chapters = outline.chapters.iter();
        let days = chapters.map(|chapter| {
            let days = chapter.days.iter();
            days.map(|d| (d.date, d.what, d.tours.clone(), numbers(&d.photos)))
                .collect::<Vec<_>>()
        });
        days.collect::<Vec<_>>()
    };
    assert_eq!(tours(&edited.outline), tours(&before));
    plug_in(&mut edited.input, photos);
    edited.renew();
    is_as(&edited.outline, &before);
}

#[test]
fn a_tour_that_stands_out_for_a_while_stays_left_out() {
    for with_photos in [false, true] {
        let mut edited = Edited::new(ReviewKind::Outdoor);
        if !with_photos {
            let of_it = PhotoFrom::Tour(Uuid::from_u128(ROUND));
            edited.input.photos.retain(|photo| photo.from != of_it);
            edited.outline = outlined(&edited.input, edited.kind);
        }
        edited.edit(OutlineEdit::LeaveOut(At::Between(Uuid::from_u128(ROUND))));
        edited.renew();
        let before = edited.outline.clone();
        let photos = stand_out(&mut edited.input, ROUND);
        edited.renew();
        assert!(edited.left_out(ROUND));
        is_as(&edited.outline, &before);
        is_fine(&mut edited.input, ROUND, &photos);
        edited.renew();
        assert!(
            edited.left_out(ROUND) && !edited.outline.between.contains(&Uuid::from_u128(ROUND))
        );
        is_as(&edited.outline, &before);
    }
}

#[test]
fn a_tour_over_several_days_that_stands_out_keeps_all_of_them() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title("Zu Fuß im Juni", "Hüttentour");
    // On this day it only goes on.
    edited.edit(OutlineEdit::TickDay {
        chapter: edited.id("Hüttentour"),
        date: date(6, 13),
        on: false,
    });
    edited.renew();
    let before = edited.outline.clone();
    let photos = stand_out(&mut edited.input, JOURNEY);
    edited.renew();
    is_as(&edited.outline, &before);
    is_fine(&mut edited.input, JOURNEY, &photos);
    edited.renew();
    is_as(&edited.outline, &before);
}

/// It had no place of its own, and will be in between again.
#[test]
fn a_tour_in_between_that_stands_out_is_not_in_the_list() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.edit(OutlineEdit::TickBetween(false));
    let before = edited.outline.clone();
    let photos = stand_out(&mut edited.input, ROUND);
    edited.renew();
    assert!(!numbers(&edited.outline.between).contains(&ROUND));
    is_fine(&mut edited.input, ROUND, &photos);
    edited.renew();
    is_as(&edited.outline, &before);
}

/// The folder was removed from Base, or its photos were deleted.
#[test]
fn what_is_really_gone_goes_also_if_it_was_away_before() {
    let mut edited = Edited::of_folder();
    unplug(&mut edited.input, is_of_folder);
    edited.renew();
    edited.input.away.photos.clear();
    let renewed = edited.renewed();
    let fresh = outlined(&edited.input, edited.kind);
    assert_eq!(titles_of(&renewed), titles_of(&fresh));
    assert!(renewed.loose.is_empty() && renewed.left_out.is_empty());
    assert_eq!(renewed.hints, [LOST]);

    // Of a tour that stands out as well.
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    (1..=3).for_each(|id| drop(stand_out(&mut edited.input, id)));
    edited.renew();
    assert_eq!(chapter(&edited.outline, "Ans Meer").days.len(), 3);
    edited
        .input
        .tours
        .retain(|tour| tour.standing == Standing::Counts);
    let of_ride = |photo: &ReviewPhoto| photo.offer.taken.date().month() == date(8, 1).month();
    edited.input.photos.retain(|photo| !of_ride(photo));
    assert_eq!(edited.renewed().hints, [LOST]);
}

/// Its folder photos are away when the tour of that day is deleted: nobody knows what it was.
#[test]
fn a_day_is_not_recorded_any_more_though_its_photos_are_away() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    unplug(&mut edited.input, |photo| {
        photo.from == PhotoFrom::Tour(Uuid::from_u128(2))
    });
    edited.input.tours.retain(|tour| tour.id.as_u128() != 2);
    for photo in &mut edited.input.away.photos {
        photo.from = PhotoFrom::None;
    }
    let renewed = edited.renewed();
    let day = &chapter(&renewed, "Ans Meer").days[1];
    assert_eq!((day.tours.len(), day.photos.len()), (0, 5));
    assert!(!day.what.is_recorded());
}
