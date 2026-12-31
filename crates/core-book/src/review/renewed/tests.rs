use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::*;
use crate::review::edit::testing::*;
use crate::review::testing::{
    HOME, add_tour, date, dates, km, numbers, outlined, people, titles_of, tour, views,
};
use crate::review::{
    At, Chapter, ChapterKind, DayKind, OutlineEdit, PhotoFrom, ReviewKind, Standing,
};

mod kept;

/// A list of the year in which the user changed something.
struct Edited {
    input: ReviewInput,
    outline: Outline,
    kind: ReviewKind,
}

impl Edited {
    fn new(kind: ReviewKind) -> Edited {
        let input = varied();
        Edited {
            outline: outlined(&input, kind),
            input,
            kind,
        }
    }

    #[track_caller]
    fn edit(&mut self, edit: OutlineEdit) {
        change(&mut self.outline, &self.input, edit);
    }

    /// The chapter with this title.
    fn id(&self, title: &str) -> Uuid {
        let mut chapters = self.outline.chapters.iter();
        chapters.find(|c| c.title == title).unwrap().id
    }

    fn title(&mut self, title: &str, own: &str) {
        let edit = OutlineEdit::Title {
            chapter: self.id(title),
            title: own.into(),
        };
        self.edit(edit);
    }

    fn renewed(&self) -> Outline {
        let fresh = outlined(&self.input, self.kind);
        let renewed = renewed(&self.outline, fresh.clone(), &self.input);
        everything(&renewed, &self.input);
        // Once more there is nothing to do, but the hint is told.
        let mut again = super::renewed(&renewed, fresh, &self.input);
        again.hints.clone_from(&renewed.hints);
        assert!(again == renewed);
        renewed
    }

    fn without_tour(&mut self, id: u128) {
        let id = Uuid::from_u128(id);
        self.input.tours.retain(|tour| tour.id != id);
        self.input
            .photos
            .retain(|photo| photo.from != PhotoFrom::Tour(id));
    }
}

fn chapter<'a>(outline: &'a Outline, title: &str) -> &'a Chapter {
    let mut chapters = outline.chapters.iter();
    chapters.find(|c| c.title == title).unwrap()
}

const RIDE: &str = "Mit dem Rad im August";
const HIKES: &str = "Zu Fuß im September";
const LOST: &str = "Ein Kapitel mit eigenem Titel oder Stichworten ist weggefallen: Seine Tage \
    gibt es nicht mehr.";

#[test]
fn a_list_nobody_changed_is_made_anew() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.without_tour(1);
    let fresh = outlined(&edited.input, edited.kind);
    assert!(renewed(&edited.outline, fresh.clone(), &edited.input) == fresh);
}

#[test]
fn a_tour_that_was_deleted_is_gone() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    let edit = OutlineEdit::Move {
        from: At::Between(Uuid::from_u128(ROUND)),
        to: Some(edited.id("Ans Meer")),
    };
    edited.edit(edit);
    for id in [2, ROUND, 5] {
        edited.without_tour(id);
    }
    let renewed = edited.renewed();
    let ride = chapter(&renewed, "Ans Meer");
    assert_eq!(dates(ride), [date(8, 3), date(8, 6)]);
    assert!(!numbers(&renewed.between).contains(&5));
    assert!(renewed.hints.is_empty());
}

#[test]
fn a_chapter_that_is_gone_with_its_title_is_told() {
    for keywords in [false, true] {
        let mut edited = Edited::new(ReviewKind::Outdoor);
        match keywords {
            false => edited.title(RIDE, "Ans Meer"),
            true => {
                let edit = OutlineEdit::Keywords {
                    chapter: edited.id(RIDE),
                    keywords: "Gegenwind".into(),
                };
                edited.edit(edit);
            }
        }
        (1..=3).for_each(|id| edited.without_tour(id));
        let renewed = edited.renewed();
        assert_eq!(renewed.chapters.len(), 4);
        assert_eq!(renewed.hints, [LOST]);
    }
    // One that is as proposed is not missed.
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(HIKES, "Gipfel");
    (1..=3).for_each(|id| edited.without_tour(id));
    assert!(edited.renewed().hints.is_empty());
}

#[test]
fn a_new_tour_goes_to_the_other_days_of_its_chapter() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    let from = date(9, 16);
    let first = edited.id(HIKES);
    let split = OutlineEdit::Split {
        chapter: first,
        from,
    };
    edited.edit(split);
    let second = edited.outline.chapters.last().unwrap().id;
    let third = OutlineEdit::Move {
        from: At::Day {
            chapter: first,
            date: date(9, 9),
        },
        to: Some(second),
    };
    edited.edit(third);
    let hike = tour(900, Activity::Hike, date(9, 4), [km(60.0); 2]);
    add_tour(&mut edited.input, hike, 4);
    let renewed = edited.renewed();
    // Three of the others are there, one is not.
    let days = renewed.chapters.iter().find(|c| c.id == second).unwrap();
    assert_eq!(dates(days)[0], date(9, 4));
    assert_eq!(days.days.len(), 4);
}

#[test]
fn what_is_new_by_itself_is_a_chapter() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    for (id, day) in (900..).zip([10, 17, 24]) {
        let hike = tour(id, Activity::SkiTour, date(12, day), [km(60.0); 2]);
        add_tour(&mut edited.input, hike, 4);
    }
    edited
        .input
        .photos
        .extend(views(91_000, date(7, 20), 3, "Berg", km(70.0)));
    let renewed = edited.renewed();
    assert_eq!(titles_of(&renewed).last(), Some(&"Skitouren im Dezember"));
    assert_eq!(renewed.chapters.len(), 6);
    let loose: Vec<Date> = renewed.loose.iter().map(|day| day.date).collect();
    assert_eq!(loose, [date(5, 25), date(7, 20), date(11, 10)]);
}

#[test]
fn another_sport_is_another_kind_of_day() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    let edit = OutlineEdit::TickDay {
        chapter: edited.id(RIDE),
        date: date(8, 4),
        on: false,
    };
    edited.edit(edit);
    for tour in &mut edited.input.tours[..3] {
        tour.activity = Activity::Hike;
    }
    let renewed = edited.renewed();
    let ride = &renewed.chapters[3];
    assert_eq!(ride.id, edited.id(RIDE));
    assert_eq!(ride.title, "Zu Fuß im August");
    let days = ride.days.iter().map(|day| (day.what, day.ticked));
    let hike = DayKind::Tour(Activity::Hike);
    let days: Vec<_> = days.collect();
    assert_eq!(days, [(hike, true), (hike, false), (hike, true)]);
}

#[test]
fn what_the_user_calls_a_day_stays_until_it_is_recorded() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    let (chapter, day) = (edited.outline.chapters[1].id, date(2, 12));
    let what = DayKind::Climbing;
    edited.edit(OutlineEdit::Kind {
        chapter,
        date: day,
        what,
    });
    let photos = views(91_000, day, 2, "Skitour", km(170.0));
    edited.input.photos.extend(photos);
    let renewed = edited.renewed();
    let of_day = &renewed.chapters[1].days[0];
    assert_eq!((of_day.what, of_day.photos.len()), (what, 8));

    let found = tour(900, Activity::SkiTour, day, [km(170.0); 2]);
    edited.input.tours.push(found);
    for photo in &mut edited.input.photos {
        if photo.offer.taken.date() == day {
            photo.from = PhotoFrom::Tour(Uuid::from_u128(900));
        }
    }
    let renewed = edited.renewed();
    let of_day = &renewed.chapters[1].days[0];
    assert_eq!(of_day.what, DayKind::Tour(Activity::SkiTour));
    assert_eq!(numbers(&of_day.tours), [900]);
}

#[test]
fn new_photos_go_to_their_day_in_the_order_of_time() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    let ride = edited.id(RIDE);
    edited.edit(OutlineEdit::Move {
        from: At::Loose(date(5, 25)),
        to: Some(ride),
    });
    edited.edit(OutlineEdit::LeaveOut(At::Day {
        chapter: ride,
        date: date(8, 4),
    }));
    // Between the first two of each day, and before all.
    for (id, day, from) in [
        (91_000, date(5, 25), PhotoFrom::None),
        (92_000, date(8, 4), PhotoFrom::Tour(Uuid::from_u128(2))),
    ] {
        let mut photos = views(id, day, 2, "Zelt", km(70.0));
        photos[0].offer.taken.0 -= 60_000;
        photos[1].offer.taken.0 -= 60_000;
        photos.iter_mut().for_each(|photo| photo.from = from);
        edited.input.photos.extend(photos);
    }
    let renewed = edited.renewed();
    let ids = |photos: &[Uuid]| photos.iter().map(Uuid::as_u128).collect::<Vec<_>>();
    let mut chapters = renewed.chapters.iter();
    let camp = &chapters.find(|c| c.id == ride).unwrap().days[0];
    assert_eq!(ids(&camp.photos), [91_000, 57_000, 91_001, 57_001, 57_002]);
    let left_out = &renewed.left_out[0].day;
    assert_eq!(left_out.photos.len(), 7);
    assert_eq!(ids(&left_out.photos)[..3], [92_000, 200, 92_001]);
}

#[test]
fn what_was_in_between_may_become_a_chapter() {
    let mut edited = Edited::new(ReviewKind::Mixed);
    edited.title(RIDE, "Ans Meer");
    let round = Uuid::from_u128(LONG);
    let more = views(91_000, date(10, 21), 9, "Himmel", km(100.0));
    let more = crate::review::testing::from(more, PhotoFrom::Tour(round));
    edited.input.photos.extend(more);
    let renewed = edited.renewed();
    assert!(!renewed.between.contains(&round));
    let new = renewed.chapters.iter();
    let new: Vec<_> = new
        .filter(|c| c.days.iter().any(|day| day.tours.contains(&round)))
        .collect();
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].kind, ChapterKind::Journey);
    // The photo of the family stays in its month.
    let october = chapter(&renewed, "Oktober");
    assert_eq!(numbers(&october.days[1].photos), [71_010]);
}

/// A new list has no day for it, but knows what it is.
#[test]
fn a_tour_from_in_between_is_kept_up_to_date_where_the_user_put_it() {
    for left_out in [false, true] {
        let mut edited = Edited::new(ReviewKind::Outdoor);
        let from = At::Between(Uuid::from_u128(LONG));
        edited.edit(match left_out {
            false => OutlineEdit::Move { from, to: None },
            true => OutlineEdit::LeaveOut(from),
        });
        let id = Uuid::from_u128(LONG);
        for tour in edited.input.tours.iter_mut().filter(|tour| tour.id == id) {
            tour.activity = Activity::SkiTour;
        }
        edited
            .input
            .photos
            .retain(|photo| photo.offer.id.as_u128() != 71_010);
        let more = views(91_000, date(10, 21), 1, "Himmel", km(100.0));
        let more = crate::review::testing::from(more, PhotoFrom::Tour(id));
        edited.input.photos.extend(more);
        let renewed = edited.renewed();
        let mut days: Vec<OutlineDay> = renewed.left_out.iter().map(|l| l.day.clone()).collect();
        let of_it = |c: &&Chapter| c.days[0].tours == [id];
        let chapter = renewed.chapters.iter().find(of_it);
        days.extend(chapter.into_iter().flat_map(|c| c.days.clone()));
        let photos: Vec<_> = days.iter().map(|day| numbers(&day.photos)).collect();
        match left_out {
            // On the last day it still goes on.
            false => assert_eq!(photos, [vec![71_000], vec![91_000], vec![]]),
            true => assert_eq!(photos, [[71_000, 91_000]]),
        }
        let ski = DayKind::Tour(Activity::SkiTour);
        assert!(days.iter().all(|day| day.what == ski));
    }
}

#[test]
fn a_new_day_of_a_month_goes_to_the_month() {
    let mut edited = Edited::new(ReviewKind::Mixed);
    let december = edited.id("Dezember");
    let ride = edited.id(RIDE);
    for day in 1..=6 {
        edited.edit(OutlineEdit::Move {
            from: At::Day {
                chapter: december,
                date: date(12, day),
            },
            to: Some(ride),
        });
    }
    let photos = people(91_000, date(12, 20), 2, HOME);
    edited.input.photos.extend(photos);
    let renewed = edited.renewed();
    let days = dates(chapter(&renewed, "Dezember"));
    assert_eq!(days.last(), Some(&date(12, 20)));
    assert_eq!(days.len(), 4);
}

#[test]
fn a_photo_that_was_taken_on_another_day_moves() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(HIKES, "Gipfel");
    for photo in &mut edited.input.photos {
        if photo.offer.taken.date() == date(2, 20) {
            photo.offer.taken.0 += 24 * 60 * 60 * 1000;
        }
    }
    let renewed = edited.renewed();
    let days = dates(&renewed.chapters[1]);
    assert_eq!(days, [date(2, 12), date(2, 21)]);
}

#[test]
fn a_tour_that_stands_out_now_is_gone_and_its_photos_remain() {
    let mut edited = Edited::new(ReviewKind::Outdoor);
    edited.title(RIDE, "Ans Meer");
    edited.input.tours[0].standing = Standing::LeftOut;
    for photo in &mut edited.input.photos {
        if photo.from == PhotoFrom::Tour(Uuid::from_u128(1)) {
            photo.from = PhotoFrom::None;
        }
    }
    let renewed = edited.renewed();
    let ride = chapter(&renewed, "Ans Meer");
    assert_eq!(dates(ride), [date(8, 3), date(8, 4), date(8, 6)]);
    let first = &ride.days[0];
    assert!(first.tours.is_empty() && first.photos.len() == 3);
    assert!(!first.what.is_recorded());
    assert_eq!(renewed.hints.len(), 1);
    assert!(renewed.hints[0].starts_with("1 Tour fällt auf"));
}
