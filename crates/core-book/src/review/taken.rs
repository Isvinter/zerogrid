//! What a list leaves of the year it was made of.

use std::borrow::Cow;
use std::collections::HashSet;

use time::Date;
use uuid::Uuid;

use super::edit::propose_titles;
use super::extent::days as days_with_pages;
use super::renewed::Now;
use super::telling::last_day;
use super::{Been, Outline, OutlineDay, PhotoFrom, ReviewInput, ReviewPhoto, Standing};

/// The input without what was left out, and without the photos that are not to be in the
/// book. Where home is does not change by it. What these still tell is in [`Out`].
pub fn taken(input: &ReviewInput, outline: &Outline) -> ReviewInput {
    let left_out = || outline.left_out.iter().map(|left| &left.day);
    let recorded: HashSet<Uuid> = left_out()
        .flat_map(OutlineDay::recordings)
        .copied()
        .collect();
    let photos = left_out().flat_map(|day| &day.photos);
    let photos: HashSet<Uuid> = photos.chain(&outline.without).copied().collect();
    let days = outline.days_with_chapters();
    let kept = days.flat_map(|(_, day)| &day.photos).copied();
    let kept: HashSet<Uuid> = kept.collect();
    let on_pages = outline.chapters.iter().flat_map(days_with_pages);
    let on_pages: HashSet<Uuid> = on_pages.flat_map(|day| &day.photos).copied().collect();

    let mut input = input.clone();
    let tours = input
        .tours
        .extract_if(.., |tour| recorded.contains(&tour.id));
    let begins = tours.filter_map(|tour| Some((tour.start.date(), tour.line.first()?.at)));
    let begins = begins.map(|(day, at)| been(day, at, true));
    input.around.extend(begins);
    // Of home a flight tells nothing.
    input.flights.retain(|f| !recorded.contains(&f.values.id));
    let is_without = |photo: &ReviewPhoto| {
        let from = photo.from.recording();
        from.is_some_and(|id| recorded.contains(&id))
    };
    let of_left_out = input.photos.iter().filter(|photo| is_without(photo));
    let of_left_out: HashSet<Uuid> = of_left_out.map(|photo| photo.offer.id).collect();
    let days = outline.days_with_chapters().filter(|(_, day)| {
        !day.photos.is_empty() && day.photos.iter().all(|id| of_left_out.contains(id))
    });
    input.out.recorded = days.map(|(chapter, day)| (chapter, day.date)).collect();
    // Also one that came to its recording after the list was made.
    let gone = input.photos.extract_if(.., |photo| {
        let id = &photo.offer.id;
        photos.contains(id) || (is_without(photo) && !kept.contains(id))
    });
    for photo in gone {
        let day = photo.offer.taken.date();
        let place = photo.place.map(|at| been(day, at, false));
        input.around.extend(place);
        let is_unlabelled = usize::from(photo.offer.shows.is_none());
        input.unlabelled = input.unlabelled.saturating_sub(is_unlabelled);
        if on_pages.contains(&photo.offer.id) {
            input.out.photos.push(photo);
        }
    }
    // A photo in a month stays there, and one of a later day, whatever becomes of the tour.
    for photo in input.photos.iter_mut().filter(|photo| is_without(photo)) {
        photo.from = PhotoFrom::LeftOut;
    }
    input
}

fn been(day: Date, at: [f64; 2], begin: bool) -> Been {
    Been {
        day,
        at,
        begin,
        within: true,
    }
}

/// The outline as a book has it that is made now: without what is only away for a while, and
/// without the days that have nothing else. What a day and a chapter are called is what the
/// rest of them says, but for titles of the user's own.
///
/// Every chapter stays, if need be without a day, as the user knows it by its number.
pub fn without_away(outline: &Outline, input: &ReviewInput) -> Outline {
    let away = input.ids_away();
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let ids = days.chain(&outline.loose).flat_map(OutlineDay::ids);
    if !ids.chain(&outline.between).any(|id| away.contains(id)) {
        return outline.clone();
    }
    let here = Now::here(input);
    let mut outline = outline.clone();
    let chapters = outline.chapters.iter_mut();
    for days in chapters.map(|c| &mut c.days).chain([&mut outline.loose]) {
        let all = std::mem::take(days).into_iter();
        days.extend(all.filter_map(|day| here.rest_of(day)));
    }
    outline.between.retain(|id| !away.contains(id));
    propose_titles(&mut outline, input);
    outline
}

/// The outline without the photos that are not to be in the book. Their days stay, whatever
/// is left of them.
pub(super) fn without_photos(outline: &Outline) -> Cow<'_, Outline> {
    if outline.without.is_empty() {
        return Cow::Borrowed(outline);
    }
    let mut outline = outline.clone();
    let days = outline.chapters.iter_mut().flat_map(|c| &mut c.days);
    for day in days.chain(&mut outline.loose) {
        day.photos.retain(|id| !outline.without.contains(id));
    }
    Cow::Owned(outline)
}

/// The same, and without the days of which there is nothing in the input: their tours were
/// deleted since, or the tour that went on over them is left out. `input` is all there is:
/// a day of which only the photos are not to be in the book stays.
pub(super) fn still_there(outline: &Outline, input: &ReviewInput) -> Outline {
    let tours = input.tours.iter().map(|tour| tour.id);
    let flights = input.flights.iter().map(|flight| flight.values.id);
    let photos = input.photos.iter().map(|photo| photo.offer.id);
    let there: HashSet<Uuid> = tours.chain(flights).chain(photos).collect();
    let left_out = outline.left_out.iter();
    let left_out: HashSet<&Uuid> = left_out.flat_map(|left| left.day.recordings()).collect();
    let goes_on = |date: Date| {
        let tours = input.tours.iter();
        let mut tours =
            tours.filter(|tour| tour.standing != Standing::LeftOut && !left_out.contains(&tour.id));
        tours.any(|tour| tour.start.date() < date && date <= last_day(tour))
    };
    let mut outline = outline.clone();
    for chapter in &mut outline.chapters {
        chapter.days.retain(|day| {
            let mut all = day.ids().peekable();
            match all.peek() {
                Some(_) => all.any(|id| there.contains(id)),
                None => goes_on(day.date),
            }
        });
    }
    without_photos(&outline).into_owned()
}

#[cfg(test)]
mod tests;
