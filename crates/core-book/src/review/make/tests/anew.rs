//! What a review that was stored without it is told from, while something is away.

use time::Date;

use super::*;
use crate::review::edit::testing::{lose_values, unplug};
use crate::review::{
    At, AwayRecording, DayTold, OutlineEdit, PhotoFrom, RecordedTold, apply_outline,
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

    fn told_now(&self) -> Option<ToldAnew> {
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
fn while_the_values_of_its_tours_are_being_made_it_cannot_be_told() {
    needs_ffmpeg!();
    let mut book = Stored::new();
    // One that is on no page does not matter.
    lose_values(&mut book.files.input, |id| id == 3);
    assert!(book.told_now().unwrap().is_whole);
    lose_values(&mut book.files.input, |id| id == 5);
    assert!(book.told_now().is_none());
    // Nor does a chapter without a tick.
    let ticked = book.outline.clone();
    for chapter in &mut book.outline.chapters {
        chapter.ticked = false;
    }
    assert!(book.told_now().unwrap().is_whole);
    book.outline = ticked;

    // Nobody can say when one comes back that cannot be read, or whose points are not here;
    // and a flight without values never gets any.
    let change_all = |book: &mut Stored, change: &dyn Fn(&mut AwayRecording)| {
        book.files.input.away.recordings.iter_mut().for_each(change);
    };
    change_all(&mut book, &|away| away.activity = Activity::Flight);
    assert!(!book.told_now().unwrap().is_whole);
    change_all(&mut book, &|away| {
        away.activity = Activity::Bike;
        away.line.clear();
    });
    let told = book.told_now().unwrap();
    assert!(!told.is_whole);
    let recorded = told.told.chapters.iter().map(|chapter| &chapter.recorded);
    let days: Vec<Date> = recorded.flatten().map(|one| one.first).collect();
    assert_eq!(days, [date(8, 6)]);
}

#[test]
fn days_stay_with_their_photos_while_a_folder_is_away() {
    needs_ffmpeg!();
    let mut book = Stored::new();
    let whole = book.told_now().unwrap();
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
    let in_part = book.told_now().unwrap();
    assert!(!in_part.is_whole);
    assert!(without_places(&in_part.told) == without_places(&whole.told));
}

#[test]
fn what_is_not_in_the_book_may_be_away() {
    needs_ffmpeg!();
    let mut book = Stored::new();
    let whole = book.told_now().unwrap();
    let without = book.outline.without.clone();
    assert_eq!(without.len(), 1);
    unplug(&mut book.files.input, |photo| {
        photo.offer.taken.date() == date(8, 3) || without.contains(&photo.offer.id)
    });
    assert!(!book.files.input.away.photos.is_empty());
    let now = book.told_now().unwrap();
    assert!(now.is_whole && now.told == whole.told);
}
