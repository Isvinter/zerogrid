//! Which photos a review shows, and how they share its pages.

mod choice;
mod large;
mod partition;
mod supply;

use uuid::Uuid;

use self::choice::choose;
use self::large::Large;
use self::partition::partition;
use self::supply::Supply;
use super::extent::{SIDES, Stock, counts, photo_pages};
use super::{Named, Outline, ReviewInput, ReviewOrder};
use crate::calendar::fields::fields_in;
use crate::calendar::frame::arrange_in;
use crate::calendar::{Cut, Known, Shot, mirrored};
use crate::templates::Rect;

/// Of the photos of a page, in mm, and between two of them.
const HEIGHT: f32 = 186.0;
const GAP: f32 = 1.6;
/// The most photos kept beside a chapter.
const SPARE: usize = 12;

/// No photo is in it twice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlannedPages {
    pub cover: Option<Uuid>,
    /// Beside the numbers of the year; none if there is no such page.
    pub numbers: Option<Uuid>,
    /// Those of the outline, also without a tick: then without photos.
    pub chapters: Vec<PlannedChapter>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlannedChapter {
    /// A month has none.
    pub opener: Option<Uuid>,
    /// In the order of time.
    pub pages: Vec<PlannedPage>,
    /// The best good photos that stand nowhere, the best first.
    pub spare: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedPage {
    pub cut: Cut,
    /// In the order of the fields of the cut.
    pub photos: Vec<Uuid>,
}

/// Chooses among the `lists` of the shortlist what stands on the cover, beside the
/// numbers, at the beginning of each chapter and on its pages.
///
/// The same input gives the same pages, in whatever order it comes.
pub fn spread(
    known: &[Known],
    lists: &[Vec<Uuid>],
    input: &ReviewInput,
    outline: &Outline,
    named: &Named,
    order: &ReviewOrder,
) -> PlannedPages {
    let supply = Supply::new(known, lists, input, outline, named, order);
    let counts = counts(input, order);
    let large = Large::choose(&supply, counts);
    let left = |chapter: usize| {
        let photos = supply.of_chapter(chapter);
        photos.filter(|&photo| !large.has(photo))
    };
    let stocks: Vec<Stock> = (0..outline.chapters.len())
        .map(|chapter| Stock {
            good: supply.good[chapter],
            left: stock(&supply, left(chapter)),
        })
        .collect();
    let openers = large.openers.iter().flatten().count();
    let pages = photo_pages(&stocks, openers, counts, order);

    // Every other page with a large field on one side is turned around.
    let mut cuts: Vec<Cut> = Vec::new();
    let mut before = None;
    let chapters = pages.iter().enumerate().map(|(chapter, pages)| {
        let opener = large.openers[chapter];
        if opener.is_some() {
            before = None;
        }
        let left: Vec<usize> = left(chapter).collect();
        let chosen = choose(&supply, &left, &large, opener, pages);
        let most = pages.iter().sum();
        let mut from = 0;
        let mut planned = Vec::new();
        for (cut, count) in partition(&supply, &chosen, most, before) {
            let photos = &chosen[from..from + count];
            from += count;
            before = Some(cut);
            let turned = cuts.iter().filter(|&&other| other == cut).count() % 2 == 1;
            cuts.push(cut);
            let cut = if turned { mirrored(cut) } else { cut };
            planned.push(page(&supply, photos, cut));
        }
        let mut spare = left;
        spare.retain(|photo| !chosen.contains(photo) && supply.photos[*photo].is_good());
        spare.sort_by(|&a, &b| supply.better(a, b));
        spare.truncate(SPARE);
        PlannedChapter {
            opener: opener.map(|photo| supply.id(photo)),
            pages: planned,
            spare: spare.into_iter().map(|photo| supply.id(photo)).collect(),
        }
    });
    let chapters = chapters.collect();
    PlannedPages {
        cover: large.cover.map(|photo| supply.id(photo)),
        numbers: large.numbers.map(|photo| supply.id(photo)),
        chapters,
    }
}

/// How many of the photos left of a chapter are good, by side; one if there are only
/// others, as they are better than no page.
fn stock(supply: &Supply, left: impl Iterator<Item = usize>) -> [usize; SIDES] {
    let mut count = [0; SIDES];
    let mut other = None;
    for photo in left {
        let photo = &supply.photos[photo];
        match photo.is_good() {
            true => count[photo.side] += 1,
            false => other = other.or(Some(photo.side)),
        }
    }
    if let Some(side) = other.filter(|_| count == [0; SIDES]) {
        count[side] = 1;
    }
    count
}

fn page(supply: &Supply, photos: &[usize], cut: Cut) -> PlannedPage {
    let (order, _) = arrange_in(&shots(supply, photos), &fields_of(cut));
    let ids = order.into_iter().map(|at| supply.id(photos[at]));
    PlannedPage {
        cut,
        photos: ids.collect(),
    }
}

fn shots(supply: &Supply, photos: &[usize]) -> Vec<Shot> {
    let photos = photos.iter().map(|&photo| &supply.photos[photo]);
    photos.map(|photo| photo.shot.clone()).collect()
}

fn fields_of(cut: Cut) -> Vec<Rect> {
    fields_in(cut, HEIGHT, GAP)
}

#[cfg(test)]
mod tests;
