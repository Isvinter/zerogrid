//! What a list leaves of the year it was made of.

use std::collections::HashSet;

use time::Date;
use uuid::Uuid;

use super::telling::last_day;
use super::{Been, Outline, OutlineDay, PhotoFrom, ReviewInput, ReviewPhoto, Standing};

/// The input without what was left out. Where home is does not change by it.
pub fn taken(input: &ReviewInput, outline: &Outline) -> ReviewInput {
    let left_out = || outline.left_out.iter().map(|left| &left.day);
    let recorded: HashSet<Uuid> = left_out()
        .flat_map(OutlineDay::recordings)
        .copied()
        .collect();
    let photos: HashSet<Uuid> = left_out().flat_map(|day| &day.photos).copied().collect();
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let days = days.chain(&outline.loose);
    let kept: HashSet<Uuid> = days.flat_map(|day| &day.photos).copied().collect();

    let mut input = input.clone();
    let tours = input
        .tours
        .extract_if(.., |tour| recorded.contains(&tour.id));
    let begins = tours.filter_map(|tour| Some((tour.start.date(), tour.line.first()?.at)));
    let begins = begins.map(|(day, at)| been(day, at, true));
    input.around.extend(begins);
    // Of home a flight tells nothing.
    input.flights.retain(|f| !recorded.contains(&f.values.id));
    let is_without = |photo: &ReviewPhoto| match photo.from {
        PhotoFrom::Tour(id) | PhotoFrom::Flight(id) => recorded.contains(&id),
        PhotoFrom::None => false,
    };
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
    }
    // A photo in a month stays there, whatever becomes of its tour.
    for photo in input.photos.iter_mut().filter(|photo| is_without(photo)) {
        photo.from = PhotoFrom::None;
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

/// The outline without the days of which there is nothing in the input: their tours were
/// deleted since, or the tour that went on over them is left out.
pub(super) fn still_there(outline: &Outline, input: &ReviewInput) -> Outline {
    let tours = input.tours.iter().map(|tour| tour.id);
    let flights = input.flights.iter().map(|flight| flight.values.id);
    let photos = input.photos.iter().map(|photo| photo.offer.id);
    let there: HashSet<Uuid> = tours.chain(flights).chain(photos).collect();
    let goes_on = |date: Date| {
        let tours = input.tours.iter();
        let mut tours = tours.filter(|tour| tour.standing != Standing::LeftOut);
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
    outline
}

#[cfg(test)]
mod tests;
