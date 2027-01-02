//! Which photos of a review are worth a closer look, by what is known without reading
//! their files.

use std::collections::HashMap;

use uuid::Uuid;

use super::extent::{SIDES, Stock, counts, days, good_photos, has_opener, photo_pages};
use super::taken::without_photos;
use super::words::usable;
use super::{Chapter, Outline, ReviewInput, ReviewKind, ReviewOrder, ReviewPhoto};
use crate::calendar::{same_burst, shows_people};
use crate::describe::Shows;

/// The most photos listed for a page, and for a book: a model takes seconds for each.
const FOR_PAGE: usize = 25;
const IN_ALL: usize = 400;
/// The most of one burst: some choice of who looks best.
const OF_BURST: usize = 5;

/// For each chapter the photos to judge, the best first: at most 25 for each page it is
/// to have, and 400 in all. Only of days with a tick; a chapter without one, or without
/// a photo that is of use, has none.
pub fn shortlist_review(
    input: &ReviewInput,
    outline: &Outline,
    order: &ReviewOrder,
) -> Vec<Vec<Uuid>> {
    let photos = input.photos.iter().map(|photo| (photo.offer.id, photo));
    let photos: HashMap<Uuid, &ReviewPhoto> = photos.collect();
    let pages = wished(&photos, input, outline, order);
    let chapters = outline.chapters.iter().zip(&pages);
    let mut lists: Vec<Vec<Uuid>> = chapters
        .map(|(chapter, &pages)| best_of(chapter, &photos, order, IN_ALL.min(FOR_PAGE * pages)))
        .collect();
    share(&mut lists, &pages);
    lists
}

/// About how many pages a review will have, before anybody looked at its photos.
pub fn expected_pages(input: &ReviewInput, outline: &Outline, order: &ReviewOrder) -> usize {
    let outline = &*without_photos(outline);
    let photos = input.photos.iter().map(|photo| (photo.offer.id, photo));
    let photos: HashMap<Uuid, &ReviewPhoto> = photos.collect();
    let chapters = outline.chapters.iter();
    let openers = chapters.filter(|chapter| has_opener(chapter) && days(chapter).next().is_some());
    // The cover and the map, and what counts the year.
    let others = 2 + 2 * usize::from(counts(input, order)) + openers.count();
    others
        + with_photos(&photos, input, outline, order)
            .iter()
            .sum::<usize>()
}

/// How many pages each chapter is to have, if all photos are as good as they seem; 1
/// also for one that has only an opener.
fn wished(
    photos: &HashMap<Uuid, &ReviewPhoto>,
    input: &ReviewInput,
    outline: &Outline,
    order: &ReviewOrder,
) -> Vec<usize> {
    let pages = with_photos(photos, input, outline, order).into_iter();
    pages.map(|pages| pages.max(1)).collect()
}

/// The same without those that have only an opener.
fn with_photos(
    photos: &HashMap<Uuid, &ReviewPhoto>,
    input: &ReviewInput,
    outline: &Outline,
    order: &ReviewOrder,
) -> Vec<usize> {
    let mut openers = 0;
    let stock = |chapter: &Chapter| {
        let good = good_photos(chapter, photos);
        let mut left = good;
        if has_opener(chapter) && good != [0; SIDES] {
            openers += 1;
            left[usize::from(good[1] > good[0])] -= 1;
        }
        Stock { good, left }
    };
    let stocks: Vec<Stock> = outline.chapters.iter().map(stock).collect();
    let pages = photo_pages(&stocks, openers, counts(input, order), order);
    let pages = pages.pages.into_iter();
    pages.map(|pages| pages.iter().sum()).collect()
}

/// Cuts the lists to 400 in all, so that each chapter has as many for a page as the
/// others, or all it has.
fn share(lists: &mut [Vec<Uuid>], pages: &[usize]) {
    let mut lengths = vec![0; lists.len()];
    for _ in 0..IN_ALL {
        let open = (0..lists.len()).filter(|&at| lengths[at] < lists[at].len());
        // a / b < c / d without a fraction; the chapters are few, their lists short.
        let next = open.min_by(|&a, &b| {
            (lengths[a] * pages[b])
                .cmp(&(lengths[b] * pages[a]))
                .then(a.cmp(&b))
        });
        let Some(next) = next else { break };
        lengths[next] += 1;
    }
    for (list, length) in lists.iter_mut().zip(lengths) {
        list.truncate(length);
    }
}

struct Candidate {
    id: Uuid,
    /// Numbered in the order of time.
    day: usize,
    burst: usize,
    people: bool,
    worth: f32,
}

/// The best photos of a chapter, one of each day first.
fn best_of(
    chapter: &Chapter,
    photos: &HashMap<Uuid, &ReviewPhoto>,
    order: &ReviewOrder,
    most: usize,
) -> Vec<Uuid> {
    let candidates = candidates(chapter, photos, order);
    let days = candidates.last().map_or(0, |last| last.day + 1);
    let bursts = candidates.last().map_or(0, |last| last.burst + 1);
    // How many are listed: of a day by whether there are people on them, of a burst.
    let mut of_day = vec![[0_usize; 2]; days];
    let mut of_burst = vec![0_usize; bursts];
    let mut listed = vec![false; candidates.len()];
    let mut list = Vec::new();
    for every_day in [true, false] {
        while list.len() < most {
            let mut best: Option<(usize, f32)> = None;
            for (at, photo) in candidates.iter().enumerate() {
                let day = of_day[photo.day];
                let of_burst = of_burst[photo.burst];
                if listed[at] || of_burst >= OF_BURST || (every_day && day != [0; 2]) {
                    continue;
                }
                // So people and views take turns, and one day after the other.
                let before = (1 + day[usize::from(photo.people)]) * (1 + of_burst);
                let gain = photo.worth / before as f32;
                if best.is_none_or(|(_, most)| gain > most) {
                    best = Some((at, gain));
                }
            }
            let Some((at, _)) = best else { break };
            let photo = &candidates[at];
            listed[at] = true;
            of_day[photo.day][usize::from(photo.people)] += 1;
            of_burst[photo.burst] += 1;
            list.push(photo.id);
        }
    }
    list
}

/// All that are of use, in the order of time.
fn candidates(
    chapter: &Chapter,
    photos: &HashMap<Uuid, &ReviewPhoto>,
    order: &ReviewOrder,
) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let mut burst = 0;
    for (day, of_day) in days(chapter).enumerate() {
        let of_day = of_day.photos.iter().filter_map(|id| photos.get(id));
        let mut of_day: Vec<&ReviewPhoto> = of_day.copied().filter(|photo| usable(photo)).collect();
        of_day.sort_by_key(|photo| (photo.offer.taken, photo.offer.id));
        let mut began = None;
        for photo in of_day {
            let taken = photo.offer.taken;
            if !began.is_some_and(|began| same_burst(began, taken)) {
                began = Some(taken);
                burst += 1;
            }
            candidates.push(Candidate {
                id: photo.offer.id,
                day,
                burst,
                people: shows_people(&photo.offer),
                worth: worth(photo, order),
            });
        }
    }
    candidates
}

/// Who is on it, then what it shows.
fn worth(photo: &ReviewPhoto, order: &ReviewOrder) -> f32 {
    let persons = &photo.offer.persons;
    if persons.iter().any(|person| order.persons.contains(person)) {
        return 4.0;
    }
    let family = order.kind == ReviewKind::Family && order.persons.is_empty();
    match photo.offer.shows {
        _ if !persons.is_empty() && family => 2.0,
        _ if !persons.is_empty() => 1.2,
        Some(Shows::Landscape | Shows::Building | Shows::People) => 1.0,
        // Nobody looked at it yet.
        None => 0.8,
        Some(Shows::Lodging | Shows::Detail | Shows::Other) => 0.4,
    }
}

#[cfg(test)]
mod tests;
