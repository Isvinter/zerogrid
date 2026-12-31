//! A changed list after the tours and photos have changed as well.

use std::collections::{HashMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::edit::{free_id, merge, propose_titles, put_back, put_between, settle};
use super::outline::days_of;
use super::pieces::of_recording;
use super::{Chapter, ChapterKind, Outline, OutlineDay, PhotoFrom, ReviewInput};
use now::Now;

mod now;

/// Told if a chapter is gone the user gave something to.
const LOST: &str = "Ein Kapitel mit eigenem Titel oder Stichworten ist weggefallen: Seine Tage \
    gibt es nicht mehr.";

/// `old` with the days there are now. Only what is not in `input` any more goes; whether
/// `fresh`, the new list of it, has a place for something does not matter for what is in
/// the old one.
///
/// A photo stays on its day, and new ones come to it. What was only proposed is proposed
/// anew: recordings in between and loose days. Those that have no other place now stay.
pub fn renewed(old: &Outline, fresh: Outline, input: &ReviewInput) -> Outline {
    if !old.changed {
        return fresh;
    }
    let now = Now::of(input);
    let mut next = old.clone();
    let mut of_other_months: Vec<(Uuid, OutlineDay)> = Vec::new();
    for chapter in &mut next.chapters {
        let mut of_other_dates = Vec::new();
        for day in std::mem::take(&mut chapter.days) {
            for left in now.by_date(&day) {
                match left.date == day.date {
                    true => chapter.days.push(left),
                    false => of_other_dates.push(left),
                }
            }
        }
        match is_month(chapter) {
            // First its own month is asked.
            true => of_other_months.extend(of_other_dates.into_iter().map(|day| (chapter.id, day))),
            false => put(chapter, of_other_dates),
        }
    }
    let left_out = std::mem::take(&mut next.left_out).into_iter();
    let left_out = left_out.filter_map(|mut left| {
        // One over several days is left out as one day.
        left.day = now.as_one(left.day)?;
        Some(left)
    });
    next.left_out = left_out.collect();
    let loose = std::mem::take(&mut next.loose);
    place_new(&mut next, &fresh, input);

    let placed = Placed::of(&next);
    let is_free = |id: &&Uuid| !placed.spots.contains_key(id);
    next.between = fresh.between.iter().filter(is_free).copied().collect();
    let more = old.between.iter().filter(is_free);
    for id in more.filter(|id| !fresh.between.contains(id) && now.has(id)) {
        put_between(&mut next, input, *id);
    }
    let there = all_there(&next, input);
    let rest = |mut day: OutlineDay| {
        for all in [&mut day.tours, &mut day.flights, &mut day.photos] {
            all.retain(|id| !there.contains(id));
        }
        day.is_anything().then_some(day)
    };
    for (id, day) in of_other_months {
        put_into(&mut next, id, rest(day).into_iter().collect());
    }
    let loose = loose.iter().flat_map(|day| now.by_date(day));
    for day in loose.filter_map(rest) {
        put_back(&mut next, input, day);
    }
    next.version = fresh.version;
    next.hints = fresh.hints;
    settle(&mut next);
    next.hints.extend(lost(old, &next).then(|| LOST.to_owned()));
    propose_titles(&mut next, input);
    next
}

/// All that has a place in the list, also the photos of what is in between.
fn all_there(outline: &Outline, input: &ReviewInput) -> HashSet<Uuid> {
    let left_out = outline.left_out.iter().map(|left| &left.day);
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let days = days.chain(&outline.loose).chain(left_out);
    let between: HashSet<Uuid> = outline.between.iter().copied().collect();
    let photos = input.photos.iter();
    let is_there = |from: PhotoFrom| from.recording().is_some_and(|id| between.contains(&id));
    let photos = photos.filter(|photo| is_there(photo.from));
    let photos = photos.map(|photo| photo.offer.id);
    let on_days = days.flat_map(OutlineDay::ids).copied();
    on_days
        .chain(photos)
        .chain(between.iter().copied())
        .collect()
}

/// Where something is now.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Spot {
    Chapter(Uuid, Date),
    /// By its number.
    LeftOut(usize),
}

struct Placed {
    /// By recording and photo.
    spots: HashMap<Uuid, Spot>,
    months: HashSet<Uuid>,
    /// The dates of all days, also of those that have nothing.
    dates: HashSet<Date>,
}

impl Placed {
    fn of(outline: &Outline) -> Placed {
        let chapters = outline.chapters.iter().flat_map(|chapter| {
            let days = chapter.days.iter();
            days.map(|day| (Spot::Chapter(chapter.id, day.date), day))
        });
        let left_out = outline.left_out.iter().enumerate();
        let left_out = left_out.map(|(at, left)| (Spot::LeftOut(at), &left.day));
        let days: Vec<(Spot, &OutlineDay)> = chapters.chain(left_out).collect();
        let spots = days
            .iter()
            .flat_map(|(spot, day)| day.ids().map(|id| (*id, *spot)));
        let months = outline.chapters.iter().filter(|chapter| is_month(chapter));
        Placed {
            spots: spots.collect(),
            months: months.map(|chapter| chapter.id).collect(),
            dates: days.iter().map(|(_, day)| day.date).collect(),
        }
    }

    /// Where most of a day is, of equal ones the first. A month has only photos of the
    /// family of a day that is elsewhere, so it is no place for the rest of it.
    fn of_day(&self, day: &OutlineDay, in_month: bool) -> Option<Spot> {
        let is_other = |spot: &Spot| match spot {
            Spot::Chapter(id, _) => in_month || !self.months.contains(id),
            Spot::LeftOut(_) => true,
        };
        let spots = day.ids().filter_map(|id| self.spots.get(id).copied());
        most(spots.filter(is_other))
    }
}

/// The one that is there most often, of equal ones the first.
fn most<T: Copy + PartialEq>(all: impl Iterator<Item = T>) -> Option<T> {
    let mut times: Vec<(T, usize)> = Vec::new();
    for one in all {
        match times.iter_mut().find(|(known, _)| *known == one) {
            Some((_, times)) => *times += 1,
            None => times.push((one, 1)),
        }
    }
    let best = times.iter().map(|(_, times)| *times).max()?;
    let first = times.into_iter().find(|(_, times)| *times == best);
    first.map(|(one, _)| one)
}

fn is_month(chapter: &Chapter) -> bool {
    matches!(chapter.kind, ChapterKind::Month { .. })
}

/// Puts what is in no place yet to the rest of its day, or to the other days of its
/// chapter, or into a chapter of its own.
fn place_new(next: &mut Outline, fresh: &Outline, input: &ReviewInput) {
    let placed = Placed::of(next);
    let is_new = |id: &Uuid| !placed.spots.contains_key(id);
    let news = |day: &OutlineDay| {
        let mut new = day.clone();
        for all in [&mut new.tours, &mut new.flights, &mut new.photos] {
            all.retain(is_new);
        }
        let is_bare = !day.is_anything() && !placed.dates.contains(&day.date);
        (is_bare || new.is_anything()).then_some(new)
    };
    for chapter in &fresh.chapters {
        let in_month = is_month(chapter);
        let mut new_days = Vec::new();
        let mut others = Vec::new();
        for day in &chapter.days {
            let spot = placed.of_day(day, in_month);
            if let Some(Spot::Chapter(id, _)) = spot {
                others.push(id);
            }
            match (news(day), spot) {
                (Some(new), Some(spot)) => add(next, spot, new, day),
                (Some(new), None) => new_days.push(new),
                (None, _) => {}
            }
        }
        if new_days.is_empty() {
            continue;
        }
        // Whatever the user took out of a month, its new days are of that month.
        let mut chapters = next.chapters.iter();
        let same = chapters.find(|c| in_month && c.kind == chapter.kind && !c.days.is_empty());
        let same = same.map(|chapter| chapter.id);
        match same.or_else(|| most(others.into_iter())) {
            Some(id) => put_into(next, id, new_days),
            None => next.chapters.push(Chapter {
                id: free_id(next, chapter.id),
                days: new_days,
                ..chapter.clone()
            }),
        }
    }
    for day in &fresh.loose {
        match (news(day), placed.of_day(day, false)) {
            (Some(new), Some(spot)) => add(next, spot, new, day),
            (Some(new), None) => next.loose.push(new),
            (None, _) => {}
        }
    }
    // What is in between is there as a whole, but the user may have given it a day.
    let in_chapters = fresh.chapters.iter().flat_map(|chapter| &chapter.days);
    let in_chapters = in_chapters.flat_map(|day| &day.photos).copied().collect();
    for id in &fresh.between {
        let Some(given) = placed.spots.get(id) else {
            continue;
        };
        for day in days_of(of_recording(input, *id), &in_chapters) {
            let Some(new) = news(&day) else {
                continue;
            };
            match (placed.of_day(&day, false), given) {
                (Some(spot), _) => add(next, spot, new, &day),
                (None, Spot::LeftOut(_)) => add(next, *given, new, &day),
                (None, Spot::Chapter(id, _)) => put_into(next, *id, vec![new]),
            }
        }
    }
}

/// Puts `new`, which is a part of `whole`, to the rest of it.
fn add(next: &mut Outline, spot: Spot, new: OutlineDay, whole: &OutlineDay) {
    let day = match spot {
        Spot::LeftOut(at) => next.left_out.get_mut(at).map(|left| &mut left.day),
        Spot::Chapter(id, date) => {
            let mut chapters = next.chapters.iter_mut();
            let chapter = chapters.find(|chapter| chapter.id == id);
            chapter.and_then(|c| c.days.iter_mut().find(|day| day.date == date))
        }
    };
    let Some(day) = day else {
        return;
    };
    let was_recorded = day.recordings().next().is_some();
    if !was_recorded && whole.what.is_recorded() {
        // Now it is known what it was.
        day.what = whole.what;
    }
    day.tours.extend(new.tours);
    day.flights.extend(new.flights);
    let new: HashSet<Uuid> = new.photos.into_iter().collect();
    insert(&mut day.photos, &new, &whole.photos);
}

/// Each new photo behind the one before it in `order`, or before the first one of it.
fn insert(photos: &mut Vec<Uuid>, new: &HashSet<Uuid>, order: &[Uuid]) {
    let first = photos.iter().position(|id| order.contains(id));
    let mut at = first.unwrap_or(photos.len());
    for id in order {
        if new.contains(id) {
            photos.insert(at, *id);
            at += 1;
        } else if let Some(known) = photos.iter().position(|known| known == id) {
            at = known + 1;
        }
    }
}

fn put_into(next: &mut Outline, id: Uuid, new: Vec<OutlineDay>) {
    let mut chapters = next.chapters.iter_mut();
    if let Some(chapter) = chapters.find(|chapter| chapter.id == id) {
        put(chapter, new);
    }
}

/// Puts new days into a chapter; each date is there once.
fn put(chapter: &mut Chapter, new: Vec<OutlineDay>) {
    for day in new {
        match chapter.days.binary_search_by_key(&day.date, |day| day.date) {
            // What the user ticked stays so.
            Ok(at) => merge(&mut chapter.days[at], day),
            Err(at) => chapter.days.insert(at, day),
        }
    }
}

/// Whether a chapter is gone that had a title or keywords of the user.
fn lost(old: &Outline, next: &Outline) -> bool {
    let all = |outline: &Outline| {
        let chapters = outline.chapters.iter().chain(&outline.emptied);
        let own = chapters.filter(|c| c.own_title || !c.keywords.trim().is_empty());
        own.map(|chapter| chapter.id).collect::<HashSet<Uuid>>()
    };
    !all(old).is_subset(&all(next))
}

#[cfg(test)]
mod tests;
