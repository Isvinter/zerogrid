//! Tours and flights that have no values for a while, as after an update of Base.

use super::*;
use crate::review::testing::{flight, full};
use crate::review::{LeftOut, ReviewPhoto};

const KINDS: [ReviewKind; 3] = [ReviewKind::Outdoor, ReviewKind::Mixed, ReviewKind::Family];

fn between(id: u128) -> At {
    At::Between(Uuid::from_u128(id))
}

impl Edited {
    /// A list with something of everything the user can do to tours.
    fn of_tours(kind: ReviewKind) -> Edited {
        let mut edited = Edited::new(kind);
        if kind != ReviewKind::Family {
            edited.title(RIDE, "Ans Meer");
            let [ride, hikes] = ["Ans Meer", HIKES].map(|title| edited.id(title));
            let day = |chapter, date| At::Day { chapter, date };
            let journey = edited.id("Zu Fuß im Juni");
            for edit in [
                OutlineEdit::LeaveOut(day(ride, date(8, 4))),
                OutlineEdit::LeaveOut(between(ROUND)),
                OutlineEdit::Move {
                    from: between(FLIGHT),
                    to: Some(ride),
                },
                // On this day it only goes on.
                OutlineEdit::TickDay {
                    chapter: journey,
                    date: date(6, 13),
                    on: false,
                },
                OutlineEdit::LeaveOutChapter { chapter: hikes },
            ] {
                edited.edit(edit);
            }
        }
        let camp = At::Loose(date(5, 25));
        match edited.outline.loose.is_empty() {
            true => edited.outline.changed = true,
            false => edited.edit(OutlineEdit::LeaveOut(camp)),
        }
        edited.outline = edited.renewed();
        edited
    }

    /// As it is now, and once more after all of these had no values for a while.
    #[track_caller]
    fn stays_without(&mut self, is_of_it: impl Fn(u128) -> bool) {
        let before = self.outline.clone();
        let whole = self.input.clone();
        lose_values(&mut self.input, is_of_it);
        for _ in 0..2 {
            self.outline = self.renewed();
            is_as(&self.outline, &before);
        }
        assert!(!self.outline.hints.iter().any(|hint| hint == LOST));
        self.input = whole;
        self.outline = self.renewed();
        is_as(&self.outline, &before);
    }
}

/// The same but for the hints.
#[track_caller]
fn is_as(outline: &Outline, before: &Outline) {
    let all = |outline: &Outline| {
        let days = |days: &[OutlineDay]| {
            let days = days.iter();
            let days = days.map(|d| (d.date, d.what, numbers(d.recordings()), d.photos.len()));
            days.collect::<Vec<_>>()
        };
        let left_out = outline.left_out.iter().map(|left| left.day.clone());
        let chapters = outline.chapters.iter().map(|chapter| days(&chapter.days));
        (
            chapters.collect::<Vec<_>>(),
            numbers(&outline.between),
            days(&outline.loose),
            days(&left_out.collect::<Vec<_>>()),
        )
    };
    assert_eq!(all(outline), all(before));
    assert_eq!(titles_of(outline), titles_of(before));
    let hints = before.hints.clone();
    let same = Outline {
        hints,
        ..outline.clone()
    };
    assert!(same == *before);
}

/// After an update with new rules no tour has any.
#[test]
fn a_changed_list_stays_while_no_tour_has_values() {
    for kind in KINDS {
        let mut edited = Edited::of_tours(kind);
        if kind != ReviewKind::Family {
            // A day by bike, one in between, the hikes of September and the camp.
            assert_eq!(edited.outline.left_out.len(), 2 + 4 + 1);
        }
        edited.stays_without(|_| true);
    }
}

#[test]
fn it_stays_while_some_have_none() {
    for kind in KINDS {
        for part in 2..5 {
            Edited::of_tours(kind).stays_without(|id| id % part == 0);
        }
        // Those in between have a place as well.
        for one in [LONG, ROUND, FLIGHT] {
            let mut edited = Edited::new(kind);
            edited.edit(OutlineEdit::TickBetween(false));
            edited.stays_without(|id| id == one);
        }
    }
}

/// Also the files of its photos are away meanwhile, one after the other.
#[test]
fn it_stays_while_the_photos_of_a_tour_are_away_too() {
    let of_ride = |photo: &ReviewPhoto| photo.from == PhotoFrom::Tour(Uuid::from_u128(1));
    let mut edited = Edited::of_tours(ReviewKind::Outdoor);
    let (before, whole) = (edited.outline.clone(), edited.input.clone());
    unplug(&mut edited.input, of_ride);
    let unplugged = edited.input.clone();
    lose_values(&mut edited.input, |_| true);
    let without = edited.input.clone();
    for input in [unplugged.clone(), without, unplugged, whole] {
        edited.input = input;
        edited.outline = edited.renewed();
        is_as(&edited.outline, &before);
    }
}

/// A new list is made of what there is.
#[test]
fn a_list_nobody_changed_has_none_of_them() {
    for kind in KINDS {
        let mut input = varied();
        let whole = outlined(&input, kind);
        lose_values(&mut input, |_| true);
        let mut gone = input.clone();
        gone.away.recordings.clear();
        let fresh = outlined(&gone, kind);
        assert!(outlined(&input, kind) == fresh);
        assert!(renewed(&whole, &input, &order(kind)) == fresh);
        assert!(fresh.between.is_empty());
    }
}

/// A photo taken by Emma on a tour.
fn photo_on(tour: u128, id: u128, day: Date) -> Vec<ReviewPhoto> {
    let photos = people(id, day, 1, km(100.0));
    crate::review::testing::from(photos, PhotoFrom::Tour(Uuid::from_u128(tour)))
}

/// Else the photos had a day of their own, and it stayed.
#[test]
fn what_is_new_has_the_place_it_has_with_values() {
    for kind in KINDS {
        let mut edited = Edited::of_tours(kind);
        let before = edited.outline.clone();
        let input = &mut edited.input;
        // To one of a chapter, one in between, and new ones.
        input.photos.extend(photo_on(JOURNEY, 91_000, date(6, 12)));
        input.photos.extend(photo_on(LONG, 92_000, date(10, 20)));
        let new = tour(930, Activity::Hike, date(9, 29), [km(60.0); 2]);
        add_tour(input, new, 3);
        // Goes on over days that have nothing else.
        input.tours.push(long_tour(950, Activity::Hike, date(3, 3)));
        input.flights.push(flight(940, date(7, 3), HOME));

        let whole = edited.input.clone();
        let wanted = renewed(&before, &whole, &order(kind));
        lose_values(&mut edited.input, |_| true);
        edited.outline = edited.renewed();
        is_as(&edited.outline, &wanted);
        edited.input = whole;
        edited.outline = edited.renewed();
        is_as(&edited.outline, &wanted);
        if kind != ReviewKind::Family {
            let (recorded, _) = everything(&edited.outline, &edited.input);
            let is_new = |id: &&Uuid| [930, 940, 950].contains(&id.as_u128());
            assert_eq!(recorded.iter().filter(is_new).count(), 3);
        }
    }
}

/// Its points are not here either: only when it ended is known.
#[test]
fn a_day_stays_though_its_date_cannot_be_told() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title("Zu Fuß im Juni", "Hüttentour");
    edited.outline = edited.renewed();
    let (before, whole) = (edited.outline.clone(), edited.input.clone());
    lose_values(&mut edited.input, |id| id == JOURNEY);
    let journey = &mut edited.input.away.recordings[0];
    journey.start = journey.end;
    journey.line.clear();
    edited.outline = edited.renewed();
    let days = |outline: &Outline| dates(chapter(outline, "Hüttentour"));
    // The day on which it only went on has nothing else.
    assert_eq!(days(&edited.outline), [date(6, 12), date(6, 14)]);
    assert_eq!(
        chapter(&edited.outline, "Hüttentour").days[0],
        chapter(&before, "Hüttentour").days[0]
    );
    edited.input = whole;
    edited.outline = edited.renewed();
    is_as(&edited.outline, &before);
}

#[test]
fn what_is_deleted_goes_also_if_it_had_no_values() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    edited.edit(OutlineEdit::LeaveOut(between(ROUND)));
    let is_gone = |id| [1, 2, 3, 4, LONG, ROUND].contains(&id);
    lose_values(&mut edited.input, is_gone);
    edited.outline = edited.renewed();
    assert_eq!(chapter(&edited.outline, "Ans Meer").days.len(), 3);
    assert_eq!(edited.outline.left_out.len(), 1);

    // With their photos, which were on them.
    let gone = std::mem::take(&mut edited.input.away.recordings);
    let gone: Vec<Uuid> = gone.into_iter().flat_map(|gone| gone.photos).collect();
    let photos = &mut edited.input.photos;
    photos.retain(|photo| !gone.contains(&photo.offer.id));
    let renewed = edited.renewed();
    assert_eq!(renewed.hints, [LOST]);
    assert!(!titles_of(&renewed).contains(&"Ans Meer") && renewed.left_out.is_empty());
    let (recorded, _) = everything(&renewed, &edited.input);
    assert!(!recorded.iter().any(|id| is_gone(id.as_u128())));
}

/// Only the tours were deleted: then it is a day without a recording.
#[test]
fn photos_of_a_tour_that_is_deleted_meanwhile_stay() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    lose_values(&mut edited.input, |id| id == 1);
    edited.outline = edited.renewed();
    edited.input.away.recordings.clear();
    let renewed = edited.renewed();
    let first = &chapter(&renewed, "Ans Meer").days[0];
    assert!(first.tours.is_empty() && !first.photos.is_empty());
    assert!(!first.what.is_recorded());
}

/// Nothing of it is in the input, but for what is away.
#[test]
fn a_year_of_nothing_else_stays_too() {
    let mut input = full();
    input.photos.retain(|photo| photo.from != PhotoFrom::None);
    input.around.clear();
    let mut edited = Edited {
        outline: outlined(&input, ReviewKind::Outdoor),
        input,
        kind: ReviewKind::Outdoor,
    };
    let first = edited.outline.chapters[0].id;
    edited.edit(OutlineEdit::LeaveOutChapter { chapter: first });
    let LeftOut { day, .. } = &edited.outline.left_out[0];
    assert!(day.recordings().next().is_some());
    edited.outline = edited.renewed();
    edited.stays_without(|_| true);
}

/// A second place from which many tours begin is not home because they have no values.
#[test]
fn what_is_at_home_stays_there_without_values() {
    for kind in KINDS {
        let mut edited = Edited::of_tours(kind);
        for id in 0..40 {
            let day = date(7, 1) + time::Duration::days(id);
            let hike = tour(960 + id as u128, Activity::Hike, day, [km(170.0); 2]);
            edited.input.tours.push(hike);
        }
        edited.outline = edited.renewed();
        edited.stays_without(|_| true);
        edited.stays_without(|id| id >= 960);
    }
}
