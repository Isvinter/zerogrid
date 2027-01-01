//! A changed list after the tours and photos have changed as well.

use std::collections::{BTreeSet, HashMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::edit::{
    InTime, free_id, merge, photos_between, propose_titles, put_back, put_between, settle,
};
use super::outline::{days_of, outline};
use super::pieces::of_recording;
use super::{Chapter, ChapterKind, Outline, OutlineDay, ReviewInput, ReviewOrder};

mod now;

pub(super) use now::Now;

/// Told if a chapter is gone the user gave something to.
const LOST: &str = "Ein Kapitel mit eigenem Titel oder Stichworten ist weggefallen: Seine Tage \
    gibt es nicht mehr.";

/// `old` with the days there are now, or a new list if nobody changed it. Only what is not in
/// `input` any more goes, and what is away for a while stays; whether a new list has a place
/// for something does not matter for what is in the old one.
///
/// A photo stays on its day, and new ones come to it. What was only proposed is proposed
/// anew: recordings in between and loose days. Those that have no other place now stay.
pub fn renewed(old: &Outline, input: &ReviewInput, order: &ReviewOrder) -> Outline {
    if !old.changed {
        return outline(input, order);
    }
    // Of these nobody may know well when they were.
    let away = input.away.recordings.iter();
    let away = away.flat_map(|away| away.photos.iter().chain([&away.id]));
    let away: HashSet<Uuid> = away.copied().collect();
    // Without them their days would be new ones that nobody recorded, and stay.
    let input = &*input.with_recordings_away();
    let fresh = outline(input, order);
    let mut now = Now::of(input);
    now.hold(&away);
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
    for id in more.filter(|id| !fresh.between.contains(id) && now.is_here(id)) {
        put_between(&mut next, input, *id);
    }
    // The month had it, though it may be on a recording in between.
    let on_days = on_days(&next);
    for (id, day) in of_other_months {
        put_into(&mut next, id, without(day, &on_days).into_iter().collect());
    }
    let there = all_there(&next, input);
    let loose = loose.iter().flat_map(|day| now.by_date(day));
    for day in loose.filter_map(|day| without(day, &there)) {
        put_back(&mut next, input, &now, day);
    }
    let in_time = InTime::of(input);
    let days = next
        .chapters
        .iter_mut()
        .flat_map(|chapter| &mut chapter.days);
    let left_out = next.left_out.iter_mut().map(|left| &mut left.day);
    let days = days.chain(&mut next.loose).chain(left_out);
    days.for_each(|day| in_time.sort(day));
    let photos = input.photos.iter().map(|photo| photo.offer.id);
    let photos = photos.chain(input.away.photos.iter().map(|photo| photo.id));
    let photos: BTreeSet<Uuid> = photos.collect();
    next.without.retain(|id| photos.contains(id));
    next.version = fresh.version;
    next.hints = fresh.hints;
    settle(&mut next);
    next.hints.extend(lost(old, &next).then(|| LOST.to_owned()));
    next.hints.extend(newly_left_out(old, &next));
    propose_titles(&mut next, input);
    next
}

/// The rest of a day, if there is any.
fn without(mut day: OutlineDay, there: &HashSet<Uuid>) -> Option<OutlineDay> {
    for all in [&mut day.tours, &mut day.flights, &mut day.photos] {
        all.retain(|id| !there.contains(id));
    }
    day.is_anything().then_some(day)
}

/// What the days of the list have, and the recordings in between.
fn on_days(outline: &Outline) -> HashSet<Uuid> {
    let left_out = outline.left_out.iter().map(|left| &left.day);
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let days = days.chain(&outline.loose).chain(left_out);
    let on_days = days.flat_map(OutlineDay::ids);
    on_days.chain(&outline.between).copied().collect()
}

/// All that has a place in the list, also the photos of what is in between.
fn all_there(outline: &Outline, input: &ReviewInput) -> HashSet<Uuid> {
    let mut there = on_days(outline);
    there.extend(photos_between(outline, input));
    there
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
    // In the order of time they are put at the end.
    day.photos.extend(new.photos);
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

/// Told of recordings that are with what the user left out, where nobody looks for them.
fn newly_left_out(old: &Outline, next: &Outline) -> Option<String> {
    let recorded = |outline: &Outline| {
        let days = outline.left_out.iter().map(|left| &left.day);
        let recorded = days.flat_map(OutlineDay::recordings);
        recorded.copied().collect::<HashSet<Uuid>>()
    };
    let told = match recorded(next).difference(&recorded(old)).count() {
        0 => return None,
        1 => "1 Aufzeichnung steht".to_owned(),
        n => format!("{n} Aufzeichnungen stehen"),
    };
    Some(format!(
        "{told} jetzt unter „Weggelassen“, weil dort schon etwas von ihrem Tag steht"
    ))
}

#[cfg(test)]
mod tests;
