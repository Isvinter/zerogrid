//! Which photos a review shows, and how they share its pages.

mod balance;
mod choice;
mod large;
mod partition;
mod series;
mod supply;

use std::collections::{BTreeMap, HashMap};

use uuid::Uuid;

use self::balance::Balance;
use self::large::Large;
use self::supply::Supply;
pub(super) use self::supply::none_for_a_book;
use super::extent::{SIDES, Stock, counts, photo_pages};
use super::{Named, Outline, ReviewInput, ReviewKind, ReviewOrder};
use crate::calendar::fields::fields_in;
use crate::calendar::frame::arrange_in_order;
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
    let left: Vec<Vec<usize>> = (0..outline.chapters.len())
        .map(|chapter| {
            let photos = supply.of_chapter(chapter);
            let photos: Vec<usize> = photos.filter(|&photo| !large.has(photo)).collect();
            // Both are there if one was to be the opener.
            let is_second = |photo: usize| {
                let mut better = photos.iter().filter(|&&a| supply.better(a, photo).is_lt());
                better.any(|&better| supply.photos[better].same_words(&supply.photos[photo]))
            };
            let once = photos.iter().copied().filter(|&photo| !is_second(photo));
            once.collect()
        })
        .collect();
    let stocks: Vec<Stock> = left
        .iter()
        .enumerate()
        .map(|(chapter, left)| stock(&supply, chapter, left, large.openers[chapter]))
        .collect();
    let openers = large.openers.iter().flatten().count();
    let balance = Balance {
        supply: &supply,
        large: &large,
        left: &left,
        stocks: &stocks,
        mixed: order.kind == ReviewKind::Mixed,
    };
    let laid = balance.lay(photo_pages(&stocks, openers, counts, order));

    // Every other page with a large field on one side is turned around.
    let mut cuts: Vec<Cut> = Vec::new();
    let chapters = laid.iter().enumerate().map(|(chapter, laid)| {
        let mut photos = &laid.chosen[..];
        let mut pages = Vec::new();
        for &(cut, count) in &laid.pages {
            let (on_page, rest) = photos.split_at(count);
            photos = rest;
            let turned = cuts.iter().filter(|&&other| other == cut).count() % 2 == 1;
            cuts.push(cut);
            let cut = if turned { mirrored(cut) } else { cut };
            pages.push(page(&supply, on_page, cut));
        }
        let mut spare = left[chapter].clone();
        spare.retain(|photo| !laid.chosen.contains(photo) && supply.photos[*photo].is_good());
        spare.sort_by(|&a, &b| supply.better(a, b));
        spare.truncate(SPARE);
        PlannedChapter {
            opener: large.openers[chapter].map(|photo| supply.id(photo)),
            pages,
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

/// What each photo that can be on a page weighs, as [`spread`] sees it with the same
/// input.
pub(super) fn review_weights(
    known: &[Known],
    lists: &[Vec<Uuid>],
    input: &ReviewInput,
    outline: &Outline,
    named: &Named,
    order: &ReviewOrder,
) -> HashMap<Uuid, f32> {
    let supply = Supply::new(known, lists, input, outline, named, order);
    let photos = supply.photos.iter();
    photos
        .map(|photo| (photo.shot.id, photo.shot.weight))
        .collect()
}

/// What the photos `left` of a chapter do for: a weak one stands for a day that has no good
/// one and is not on the opener. If there are only others, one is better than no page.
fn stock(supply: &Supply, chapter: usize, left: &[usize], opener: Option<usize>) -> Stock {
    let mut count = [0; SIDES];
    let of_opener = opener.map(|photo| supply.photos[photo].day);
    let mut days = BTreeMap::new();
    for photo in left.iter().map(|&photo| &supply.photos[photo]) {
        count[photo.side] += usize::from(photo.is_good());
        if of_opener != Some(photo.day) {
            let (_, has_good) = days.entry(photo.day).or_insert((photo.side, false));
            *has_good |= photo.is_good();
        }
    }
    for (side, has_good) in days.values() {
        count[*side] += usize::from(!has_good);
    }
    if let Some(&first) = left.first().filter(|_| count == [0; SIDES]) {
        count[supply.photos[first].side] = 1;
    }
    Stock {
        good: supply.good[chapter],
        left: count,
    }
}

fn page(supply: &Supply, photos: &[usize], cut: Cut) -> PlannedPage {
    let order = arrange_in_order(&shots(supply, photos), &fields_of(cut));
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
