//! What a chapter is called if the map has a name for it. The first rule that finds one
//! counts, and each says only what was so.

use std::collections::HashMap;

use time::Date;

use super::home::metres;
use super::naming::{Sort, number, season, span};
use super::{Chapter, ChapterKind, Place, PlaceKind};
use PlaceKind::{Hut, Pass, Peak};

/// Something of one name this near is the same.
const SAME_M: f64 = 500.0;
/// So many letters have room above a chapter.
const LETTERS: usize = 40;
/// More days have more to them than a peak or two.
const DAYS_OF_PEAKS: usize = 4;
/// Nobody is "In Am Beispiel".
const ARTICLES: [&str; 20] = [
    "am", "an", "auf", "bei", "beim", "das", "dem", "den", "der", "die", "hinter", "im", "in",
    "ob", "unter", "unterm", "vor", "zu", "zum", "zur",
];

/// The towns nearest to the photos of a day and how many photos each has; `None` if
/// nobody knows where any was taken.
pub(super) type Towns = Option<Vec<(Place, usize)>>;

/// One for each chapter, no two the same; the plain title where the map has no name.
/// `days` and `towns` are those of all chapters, one after the other.
pub(super) fn titles(
    chapters: &[Chapter],
    days: &[(Date, Vec<Place>)],
    towns: &[Towns],
) -> Vec<String> {
    let mut from = 0;
    let names = chapters.iter().map(|chapter| {
        let these = from..from + chapter.days.len();
        from = these.end;
        let days = days.get(these.clone()).unwrap_or_default();
        name(chapter, days, towns.get(these).unwrap_or_default())
    });
    let names: Vec<Option<String>> = names.collect();
    let titles = chapters.iter().zip(&names);
    let titles = titles.map(|(chapter, name)| name.as_ref().unwrap_or(&chapter.title).clone());
    let mut titles: Vec<String> = titles.collect();
    // Names that are there twice tell when it was, if need be to the day.
    for exact in [false, true] {
        let mut times: HashMap<String, usize> = HashMap::new();
        for title in &titles {
            *times.entry(title.clone()).or_default() += 1;
        }
        for ((chapter, name), title) in chapters.iter().zip(&names).zip(&mut titles) {
            let ends = chapter.days.first().zip(chapter.days.last());
            if let (Some(name), Some((first, last))) = (name, ends)
                && times.get(title).is_some_and(|times| *times > 1)
            {
                *title = match exact {
                    true => format!("{name}, {}", span(first.date, last.date)),
                    false => format!("{name} {}", season(first.date, last.date)),
                };
            }
        }
    }
    number(&mut titles);
    titles
}

fn name(chapter: &Chapter, days: &[(Date, Vec<Place>)], towns: &[Towns]) -> Option<String> {
    if matches!(chapter.kind, ChapterKind::Month { .. }) {
        return None;
    }
    let days: Vec<&[Place]> = days.iter().map(|(_, places)| &places[..]).collect();
    let rules: [&dyn Fn() -> Option<String>; 5] = [
        &|| clear(chapter, &days),
        &|| peaks(chapter, &days),
        &|| hut(&days),
        &|| passes(chapter, &days),
        &|| town(chapter, towns),
    ];
    let mut names = rules.iter().filter_map(|rule| rule());
    names.find(|name| name.chars().count() <= LETTERS)
}

/// A peak of more than half of the days, or what a group of a single day has only one of.
fn clear(chapter: &Chapter, days: &[&[Place]]) -> Option<String> {
    if let (ChapterKind::Group, [places]) = (chapter.kind, days) {
        let of = |kind| each(&[places], kind);
        let found = [Peak, Pass, Hut].map(of);
        let found = found.into_iter().find(|places| !places.is_empty())?;
        return only(found);
    }
    let mut found = each(days, Peak);
    found.retain(|(_, on)| 2 * on > days.len());
    only(found)
}

/// One or two peaks of a few days, most of them on foot or on ski.
fn peaks(chapter: &Chapter, days: &[&[Place]]) -> Option<String> {
    let in_mountains = |sort| matches!(sort, Sort::OnFoot | Sort::Ski | Sort::Climbing);
    if days.len() > DAYS_OF_PEAKS || !mostly(chapter, in_mountains) {
        return None;
    }
    let peaks = each(days, Peak).into_iter().map(|(peak, _)| peak);
    joined(&peaks.collect::<Vec<_>>())
}

/// A hut of at least two days and half of them, more than any other.
fn hut(days: &[&[Place]]) -> Option<String> {
    let mut huts = each(days, Hut);
    huts.retain(|(_, on)| *on >= 2 && 2 * on >= days.len());
    let most = huts.iter().map(|(_, on)| *on).max()?;
    huts.retain(|(_, on)| *on == most);
    only(huts)
}

/// The two highest passes of a journey on wheels.
fn passes(chapter: &Chapter, days: &[&[Place]]) -> Option<String> {
    if chapter.kind != ChapterKind::Journey || !mostly(chapter, Sort::on_wheels) {
        return None;
    }
    let mut passes: Vec<_> = each(days, Pass).into_iter().enumerate().collect();
    passes.sort_by_key(|(_, (pass, _))| std::cmp::Reverse(pass.ele));
    passes.truncate(2);
    // In the order of time again.
    passes.sort_by_key(|(at, _)| *at);
    let passes = passes.into_iter().map(|(_, (pass, _))| pass);
    joined(&passes.collect::<Vec<_>>())
}

/// "In Beispielort", if a journey was there on at least two days and half of those of
/// which the place is known. On wheels people are somewhere else each day.
fn town(chapter: &Chapter, days: &[Towns]) -> Option<String> {
    if chapter.kind != ChapterKind::Journey || mostly(chapter, Sort::on_wheels) {
        return None;
    }
    let known: Vec<_> = days.iter().flatten().collect();
    // With its days and photos.
    let mut towns: Vec<(&Place, usize, usize)> = Vec::new();
    for (town, photos) in known.iter().copied().flatten() {
        match towns.iter_mut().find(|(known, ..)| same(known, town)) {
            Some((_, on, all)) => {
                *on += 1;
                *all += photos;
            }
            None => towns.push((town, 1, *photos)),
        }
    }
    towns.retain(|(_, on, _)| *on >= 2 && 2 * on >= known.len());
    let most = towns.iter().map(|(_, on, photos)| (*on, *photos)).max()?;
    towns.retain(|(_, on, photos)| (*on, *photos) == most);
    let [(town, ..)] = towns[..] else {
        return None;
    };
    let first = town.name.split(' ').next().unwrap_or_default();
    let article = town.name != first && ARTICLES.contains(&first.to_lowercase().as_str());
    let odd = article || town.name.contains(['(', '[']);
    (!odd).then(|| format!("In {}", town.name))
}

/// Whether more than half of the days are of such sorts, as for the plain titles.
fn mostly(chapter: &Chapter, sorts: impl Fn(Sort) -> bool) -> bool {
    let of_sorts = chapter.days.iter();
    let of_sorts = of_sorts.filter(|day| Sort::of(day.what).is_some_and(&sorts));
    2 * of_sorts.count() > chapter.days.len()
}

/// The places of a kind in the order of time, each once with the number of its days.
fn each<'a>(days: &[&'a [Place]], kind: PlaceKind) -> Vec<(&'a Place, usize)> {
    let mut found: Vec<(&Place, usize)> = Vec::new();
    for places in days {
        let mut today: Vec<&Place> = Vec::new();
        for place in places.iter().filter(|place| place.kind == kind) {
            if today.iter().any(|known| same(known, place)) {
                continue;
            }
            today.push(place);
            match found.iter_mut().find(|(known, _)| same(known, place)) {
                Some((_, days)) => *days += 1,
                None => found.push((place, 1)),
            }
        }
    }
    found
}

/// Of two nobody knows after which it was.
fn only(places: Vec<(&Place, usize)>) -> Option<String> {
    match places[..] {
        [(place, _)] => Some(place.name.clone()),
        _ => None,
    }
}

/// "Großbeispiel und Beispielspitze"; more than two say nothing.
fn joined(places: &[&Place]) -> Option<String> {
    match places {
        [one] => Some(one.name.clone()),
        [one, other] if one.name != other.name => Some(format!("{} und {}", one.name, other.name)),
        _ => None,
    }
}

fn same(a: &Place, b: &Place) -> bool {
    a.kind == b.kind && a.name == b.name && metres(a.at, b.at) <= SAME_M
}

#[cfg(test)]
mod tests;
