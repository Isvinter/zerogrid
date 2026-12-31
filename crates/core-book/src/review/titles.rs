//! What a chapter is called if the map has a clear name for it.

use std::collections::HashMap;

use time::Date;

use super::home::metres;
use super::{Chapter, ChapterKind, Place, PlaceKind};

/// A peak of one name this near is the same.
const SAME_PEAK_M: f64 = 500.0;

/// One for each chapter, the plain title where no name is clear. `days` are those of all
/// chapters, one after the other.
pub(super) fn titles(chapters: &[Chapter], days: &[(Date, Vec<Place>)]) -> Vec<String> {
    let mut rest = days;
    let mut names = Vec::new();
    for chapter in chapters {
        let (these, after) = rest.split_at(chapter.days.len().min(rest.len()));
        rest = after;
        names.push(name(chapter.kind, these));
    }
    // One that is there twice does not tell chapters apart.
    let mut times: HashMap<&str, usize> = HashMap::new();
    let plain = chapters.iter().map(|chapter| chapter.title.as_str());
    for title in plain.chain(names.iter().flatten().copied()) {
        *times.entry(title).or_default() += 1;
    }
    let titles = chapters.iter().zip(&names).map(|(chapter, name)| {
        let name = name.filter(|name| times.get(name) == Some(&1));
        name.unwrap_or(&chapter.title).to_owned()
    });
    titles.collect()
}

fn name(kind: ChapterKind, days: &[(Date, Vec<Place>)]) -> Option<&str> {
    match (kind, days) {
        (ChapterKind::Month { .. }, _) => None,
        (ChapterKind::Group, [(_, places)]) => {
            let kinds = [PlaceKind::Peak, PlaceKind::Pass, PlaceKind::Hut];
            let of = |kind| places.iter().filter(move |place| place.kind == kind);
            let kind = kinds.into_iter().find(|kind| of(*kind).next().is_some())?;
            let mut places = of(kind);
            only(&mut places)
        }
        _ => {
            let on = |peak: &Place, places: &[Place]| places.iter().any(|place| same(peak, place));
            let mostly = |peak: &Place| {
                let there = days.iter().filter(|(_, places)| on(peak, places));
                2 * there.count() > days.len()
            };
            let mut found: Vec<&Place> = Vec::new();
            for place in days.iter().flat_map(|(_, places)| places) {
                let new = !found.iter().any(|known| same(known, place));
                if place.kind == PlaceKind::Peak && new && mostly(place) {
                    found.push(place);
                }
            }
            only(&mut found.into_iter())
        }
    }
}

/// Of two nobody knows after which it was.
fn only<'a>(places: &mut dyn Iterator<Item = &'a Place>) -> Option<&'a str> {
    let first = places.next()?;
    places.next().is_none().then_some(first.name.as_str())
}

fn same(a: &Place, b: &Place) -> bool {
    a.kind == b.kind && a.name == b.name && metres(a.at, b.at) <= SAME_PEAK_M
}

#[cfg(test)]
mod tests;
