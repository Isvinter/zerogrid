//! Date, place and values below the photos of each page. They are always those of the
//! photos on it: made new, and after every change.

use std::collections::HashMap;
use std::iter::repeat;

use time::Date;
use uuid::Uuid;

use super::{DayTold, PhotoTold, RecordedTold, ReviewTold};
use crate::review::german::{days_line, days_line_with_year};
use crate::review::named::told as told_place;
use crate::review::{Amounts, PlaceKind, Review};

/// What stands below the photos of a page.
struct Strip {
    date: String,
    place: String,
    values: String,
}

/// Writes below each page of a chapter what its photos tell. The place is only that of its
/// own photos, so where `is_new` says that they are the same as before it stays: of two
/// that are as good the other one would do as well.
pub(in crate::review) fn tell(
    review: &mut Review,
    told: &ReviewTold,
    chapter: usize,
    is_new: impl Fn(usize) -> bool,
) {
    let strips = strips(review, told, chapter);
    let pages = review.chapters.get_mut(chapter).into_iter();
    let pages = pages.flat_map(|chapter| &mut chapter.pages).enumerate();
    for ((at, page), strip) in pages.zip(strips) {
        (page.date, page.values) = (strip.date, strip.values);
        if is_new(at) {
            page.place = strip.place;
        }
    }
}

/// A photo of a page.
struct Shown<'a> {
    /// The day it belongs to; `None` if nobody knows it.
    date: Option<Date>,
    /// Whether that is one of the days of the chapter.
    is_of_chapter: bool,
    /// Its day in the review and what is told of it there. `None`: the user found it
    /// elsewhere.
    listed: Option<(&'a DayTold, &'a PhotoTold)>,
}

/// For each page of a chapter, in their order. Each tour and flight counts on one page at
/// most, the first that has all its days and no others than those of the chapter.
fn strips(review: &Review, told: &ReviewTold, chapter: usize) -> Vec<Strip> {
    let photos = Photos::of(review, told, chapter);
    let of_chapter = told.chapters.get(chapter);
    let mut untold: Vec<&RecordedTold> = of_chapter
        .iter()
        .flat_map(|chapter| &chapter.recorded)
        .collect();
    let pages = review.chapters.get(chapter).into_iter();
    let pages = pages.flat_map(|chapter| &chapter.pages).map(|page| {
        let shown = page.photos.iter().flatten();
        let shown: Vec<Shown> = shown.map(|id| photos.shown(*id)).collect();
        Strip {
            date: photos.date(&shown),
            place: place(&shown),
            values: values(&shown, &mut untold),
        }
    });
    pages.collect()
}

/// The photos of all chapters, as one of them has them.
struct Photos<'a> {
    review: &'a Review,
    /// The days of the chapter.
    dates: Vec<Date>,
    /// Each with whether it is of the chapter.
    listed: HashMap<Uuid, (bool, &'a DayTold, &'a PhotoTold)>,
}

impl<'a> Photos<'a> {
    fn of(review: &'a Review, told: &'a ReviewTold, chapter: usize) -> Photos<'a> {
        let days = |at: usize| told.chapters.get(at).into_iter().flat_map(|of| &of.days);
        let others = (0..told.chapters.len()).filter(|at| *at != chapter);
        let mut listed = HashMap::new();
        // Its own ones last, as they go before.
        for at in others.chain([chapter]) {
            for day in days(at) {
                let photos = day.photos.iter().zip(repeat(day));
                let photos = photos.map(|(photo, day)| (photo.id, (at == chapter, day, photo)));
                listed.extend(photos);
            }
        }
        Photos {
            review,
            dates: days(chapter).map(|day| day.date).collect(),
            listed,
        }
    }

    fn shown(&self, id: Uuid) -> Shown<'a> {
        if let Some((is_of_chapter, day, photo)) = self.listed.get(&id) {
            return Shown {
                date: Some(day.date),
                is_of_chapter: *is_of_chapter,
                listed: Some((day, photo)),
            };
        }
        let taken = self.review.photos.get(&id).and_then(|photo| photo.taken);
        let date = taken.map(|taken| taken.date());
        Shown {
            date,
            is_of_chapter: date.is_some_and(|date| self.dates.contains(&date)),
            listed: None,
        }
    }

    /// With the year for one that is not of the time the review is of.
    fn date(&self, shown: &[Shown]) -> String {
        let (from, to) = (self.review.order.from, self.review.order.to);
        let is_within = |photo: &Shown| {
            photo.listed.is_some() || photo.date.is_none_or(|date| (from..=to).contains(&date))
        };
        let days = shown.iter().filter_map(|photo| photo.date);
        match shown.iter().all(is_within) {
            true => days_line(days),
            false => days_line_with_year(days),
        }
    }
}

/// Those of all days of the chapter from the first to the last one on the page, also of
/// those without a photo on it, for so its date is read. Where a photo of another time
/// widens the date, they would be read as those of days nobody counted: such a page tells
/// none, and leaves them for a later one. Of a tour of several days nobody knows what was
/// done on each, so it counts only where all of them are. `untold` is what stands on no
/// page before; what stands on this one is taken out.
fn values(shown: &[Shown], untold: &mut Vec<&RecordedTold>) -> String {
    let ends = |photos: &mut dyn Iterator<Item = &Shown>| {
        let days: Vec<Date> = photos.filter_map(|photo| photo.date).collect();
        days.iter().min().copied().zip(days.iter().max().copied())
    };
    let of_chapter = ends(&mut shown.iter().filter(|photo| photo.is_of_chapter));
    let is_all = of_chapter == ends(&mut shown.iter());
    let Some((first, last)) = of_chapter.filter(|_| is_all) else {
        return String::new();
    };
    let here = untold.extract_if(.., |one| first <= one.first && one.last <= last);
    here.map(|one| one.amounts).sum::<Amounts>().line()
}

/// The place at least half of the photos belong to, or on a page of one day what was
/// reached on it; else none, as a reader takes it for that of all photos. None either if one
/// of them is away: it may be from elsewhere, and what stands there now stays.
fn place(shown: &[Shown]) -> String {
    let is_away = |photo: &Shown| photo.listed.is_some_and(|(_, photo)| photo.is_away);
    if shown.iter().any(is_away) {
        return String::new();
    }
    let names: Vec<&String> = shown.iter().filter_map(Shown::strip).collect();
    // Of equal ones the first.
    let most = |times: &dyn Fn(&String) -> usize| {
        let names = names.iter().rev().copied();
        names.max_by_key(|name| times(name))
    };
    if of_one_day(shown) {
        let name = most(&|name| names.iter().filter(|other| **other == name).count());
        let was_reached = |name: &&String| shown.iter().any(|photo| photo.reached(name));
        if let Some(name) = name.filter(was_reached) {
            return name.clone();
        }
    }
    let belong = |name: &String| shown.iter().filter(|photo| photo.belongs_to(name)).count();
    let name = most(&belong).filter(|name| 2 * belong(name) >= shown.len());
    name.cloned().unwrap_or_default()
}

/// Whether all photos are of the same day of the same chapter.
fn of_one_day(shown: &[Shown]) -> bool {
    let mut days = shown.iter().map(|photo| photo.listed.map(|(day, _)| day));
    let Some(Some(first)) = days.next() else {
        return false;
    };
    days.all(|day| day.is_some_and(|day| std::ptr::eq(day, first)))
}

impl<'a> Shown<'a> {
    /// What the strip says of it alone.
    fn strip(&self) -> Option<&'a String> {
        self.listed?.1.strip.as_ref()
    }

    /// Whether its day reached this, which a town is not.
    fn reached(&self, name: &str) -> bool {
        let places = self.listed.into_iter().flat_map(|(day, _)| &day.places);
        let mut reached = places.filter(|place| place.kind != PlaceKind::Town);
        reached.any(|place| told_place(place) == name)
    }

    /// Whether it was taken there, or on a day that reached it. Without a place it could
    /// as well be of any other place of its day, also of one that nobody knows now.
    fn belongs_to(&self, name: &str) -> bool {
        let Some((day, photo)) = self.listed else {
            return false;
        };
        match photo.has_place {
            true => self.strip().is_some_and(|strip| strip == name) || self.reached(name),
            false if day.is_in_part => false,
            false => matches!(&day.places[..], [only] if told_place(only) == name),
        }
    }
}
