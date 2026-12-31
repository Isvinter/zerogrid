//! A changed list after the tours and photos have changed as well.

use std::collections::{HashMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::edit::{free_id, merge, settle};
use super::naming::plain_title;
use super::{Chapter, ChapterKind, DayKind, Outline, OutlineDay};
use now::Now;

mod now;

/// Told if a chapter is gone the user gave something to.
const LOST: &str = "Ein Kapitel mit eigenem Titel oder Stichworten ist weggefallen: Seine Tage \
    gibt es nicht mehr.";

/// `old` with the days there are now: what the user changed stays as far as its days exist.
///
/// A photo stays on its day, and new ones come to it. What was only proposed is proposed
/// anew: recordings in between and loose days.
pub fn renewed(old: &Outline, fresh: Outline) -> Outline {
    if !old.changed {
        return fresh;
    }
    let now = Now::of(&fresh);
    let mut next = old.clone();
    for chapter in &mut next.chapters {
        let days = std::mem::take(&mut chapter.days).into_iter();
        chapter.days = days.filter_map(|day| now.left_of(day, true)).collect();
    }
    let left_out = std::mem::take(&mut next.left_out).into_iter();
    let left_out = left_out.filter_map(|mut left| {
        // One over several days is left out as one day.
        left.day = now.left_of(left.day, false)?;
        Some(left)
    });
    next.left_out = left_out.collect();
    next.loose.clear();
    place_new(&mut next, &fresh);

    let placed = Placed::of(&next);
    next.between.clone_from(&fresh.between);
    next.between.retain(|id| !placed.spots.contains_key(id));
    next.between_days.clone_from(&fresh.between_days);
    next.version = fresh.version;
    next.hints.clone_from(&fresh.hints);
    settle(&mut next);
    next.hints.extend(lost(old, &next).then(|| LOST.to_owned()));
    for chapter in next
        .chapters
        .iter_mut()
        .filter(|chapter| !chapter.own_title)
    {
        propose(chapter, old, &fresh);
    }
    next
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
fn place_new(next: &mut Outline, fresh: &Outline) {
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
            Some(id) => put(next, id, new_days),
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
    for (id, days) in fresh.between.iter().zip(&fresh.between_days) {
        let Some(given) = placed.spots.get(id) else {
            continue;
        };
        for day in days {
            let Some(new) = news(day) else {
                continue;
            };
            match (placed.of_day(day, false), given) {
                (Some(spot), _) => add(next, spot, new, day),
                (None, Spot::LeftOut(_)) => add(next, *given, new, day),
                (None, Spot::Chapter(id, _)) => put(next, *id, vec![new]),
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

/// Puts new days into a chapter; each date is there once.
fn put(next: &mut Outline, id: Uuid, new: Vec<OutlineDay>) {
    let mut chapters = next.chapters.iter_mut();
    let Some(chapter) = chapters.find(|chapter| chapter.id == id) else {
        return;
    };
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

/// If a chapter has other days than before, its title may not be so any more. A new list
/// may know one for them.
fn propose(chapter: &mut Chapter, old: &Outline, fresh: &Outline) {
    if is_month(chapter) {
        // It is always called the same.
        return;
    }
    let days = |chapter: &Chapter| -> Vec<(Date, DayKind)> {
        chapter
            .days
            .iter()
            .map(|day| (day.date, day.what))
            .collect()
    };
    let these = days(chapter);
    let before = old.chapters.iter().find(|before| before.id == chapter.id);
    if before.is_some_and(|before| days(before) == these) {
        return;
    }
    let same = fresh.chapters.iter().find(|fresh| days(fresh) == these);
    chapter.title = match same {
        Some(same) => same.title.clone(),
        None => plain_title(chapter.kind, &these),
    };
}

#[cfg(test)]
mod tests;
