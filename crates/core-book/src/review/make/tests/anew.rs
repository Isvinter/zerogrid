//! What a review that was stored without it is told from, while something is away.

use time::Date;

use super::*;
use crate::review::edit::testing::{lose_values, unplug};
use crate::review::{
    At, DayTold, OutlineEdit, PhotoFrom, RecordedTold, apply_outline, recordings_away,
};

/// A year with a list, and its review as it was stored then.
struct Stored {
    files: Files,
    outline: Outline,
    review: Review,
}

impl Stored {
    /// With a day nobody recorded in the middle of those by bike. The first one by bike has
    /// no tick, and of the third one a photo is taken out.
    fn new() -> Stored {
        let mut files = Files::year(3);
        files.input.tours.retain(|tour| tour.id.as_u128() != 4);
        for photo in files.input.photos.iter_mut() {
            if photo.from == PhotoFrom::Tour(Uuid::from_u128(4)) {
                photo.from = PhotoFrom::None;
                photo.always_outdoor = true;
            }
        }
        let kind = ReviewKind::Mixed;
        let mut outline = outlined(&files.input, kind);
        let by_bike = outline.chapters.iter();
        let by_bike = by_bike.filter(|chapter| chapter.days.iter().any(|d| !d.tours.is_empty()));
        let chapter = by_bike.map(|chapter| chapter.id).next().unwrap();
        let untick = OutlineEdit::TickDay {
            chapter,
            date: date(8, 3),
            on: false,
        };
        let photo = files.input.photos.iter();
        let photo = photo.filter(|photo| photo.offer.taken.date() == date(8, 6));
        let take_out = OutlineEdit::Photo {
            at: At::Day {
                chapter,
                date: date(8, 6),
            },
            photo: photo.map(|photo| photo.offer.id).next().unwrap(),
            on: false,
        };
        for edit in [untick, take_out] {
            apply_outline(&mut outline, &files.input, edit).unwrap();
        }
        let mut done = ReviewDone::default();
        let run = to_the_end();
        let made = files.make("made", &order(kind), &outline, &NOBODY, &mut done, &run);
        let (review, _) = made.unwrap();
        Stored {
            files,
            outline,
            review,
        }
    }

    fn told_now(&self) -> ToldAnew {
        let (input, ground) = (&self.files.input, &*self.files.ground);
        told_anew(&self.review, &self.outline, input, ground)
    }
}

/// The days of a chapter with their photos, and what was recorded in it.
type Told = (Vec<(Date, Vec<Uuid>)>, Vec<RecordedTold>);

/// Without what is only known of a photo by its file: where it was taken.
fn without_places(told: &ReviewTold) -> Vec<Told> {
    let ids = |day: &DayTold| day.photos.iter().map(|photo| photo.id).collect();
    let chapters = told.chapters.iter().map(|chapter| {
        let days = chapter.days.iter().map(|day| (day.date, ids(day)));
        (days.collect(), chapter.recorded.clone())
    });
    chapters.collect()
}

#[test]
fn tours_without_values_are_named_if_they_are_in_the_book() {
    needs_ffmpeg!();
    let mut book = Stored::new();
    let away = |book: &Stored| recordings_away(&book.outline, &book.files.input);
    // One that is on no page does not matter.
    lose_values(&mut book.files.input, |id| id == 3);
    assert!(away(&book).is_empty() && book.told_now().is_whole);
    lose_values(&mut book.files.input, |id| id == 5);
    assert_eq!(away(&book), [Uuid::from_u128(5)]);
    // What is told without them is not to be kept.
    let told = book.told_now();
    assert!(!told.is_whole);
    let recorded = told.told.chapters.iter().map(|chapter| &chapter.recorded);
    let days: Vec<Date> = recorded.flatten().map(|one| one.first).collect();
    assert_eq!(days, [date(8, 6)]);
    // Nor does a chapter without a tick.
    for chapter in &mut book.outline.chapters {
        chapter.ticked = false;
    }
    assert!(away(&book).is_empty() && book.told_now().is_whole);
}

#[test]
fn days_stay_with_their_photos_while_a_folder_is_away() {
    needs_ffmpeg!();
    let mut book = Stored::new();
    let whole = book.told_now();
    assert!(whole.is_whole);
    let days = whole.told.chapters.iter().flat_map(|chapter| &chapter.days);
    let dates: Vec<Date> = days.map(|day| day.date).collect();
    assert!(
        [date(8, 4), date(8, 5)]
            .iter()
            .all(|day| dates.contains(day))
    );
    // Those of the days without a recording, and of one by bike.
    unplug(&mut book.files.input, |photo| {
        ![date(8, 3), date(8, 6)].contains(&photo.offer.taken.date())
    });
    let in_part = book.told_now();
    assert!(!in_part.is_whole);
    assert!(without_places(&in_part.told) == without_places(&whole.told));
}

#[test]
fn what_is_not_in_the_book_may_be_away() {
    needs_ffmpeg!();
    let mut book = Stored::new();
    let whole = book.told_now();
    let without = book.outline.without.clone();
    assert_eq!(without.len(), 1);
    unplug(&mut book.files.input, |photo| {
        photo.offer.taken.date() == date(8, 3) || without.contains(&photo.offer.id)
    });
    assert!(!book.files.input.away.photos.is_empty());
    let now = book.told_now();
    assert!(now.is_whole && now.told == whole.told);
}
