//! How many pages with photos each chapter gets.

use std::collections::HashMap;

use uuid::Uuid;

use super::pieces::good;
use super::words::usable;
use super::{
    Chapter, ChapterKind, DayKind, Extent, OutlineDay, ReviewInput, ReviewKind, ReviewOrder,
    ReviewPhoto, Standing,
};

/// No chapter has more than this part of all pages, if others could have them.
const OF_CHAPTER: usize = 3;
/// Fewer photos on a page are an exception.
const ON_PAGE: usize = 2;

/// Days outdoors, and all others. In a mixed book neither may take more than two thirds
/// of the pages with photos.
pub(super) const SIDES: usize = 2;

pub(super) fn side(day: &OutlineDay) -> usize {
    usize::from(matches!(day.what, DayKind::Away | DayKind::Home))
}

/// The days of a chapter that give photos.
pub(super) fn days(chapter: &Chapter) -> impl Iterator<Item = &OutlineDay> {
    let ticked = chapter.days.iter().filter(|day| day.ticked);
    ticked.filter(|_| chapter.ticked)
}

/// Whether a chapter begins with a page of its own.
pub(super) fn has_opener(chapter: &Chapter) -> bool {
    !matches!(chapter.kind, ChapterKind::Month { .. })
}

/// Whether there is a page with the numbers of the year, and one with its records.
pub(super) fn counts(input: &ReviewInput, order: &ReviewOrder) -> bool {
    let mut tours = input.tours.iter();
    let recorded = !input.flights.is_empty() || tours.any(|tour| tour.standing == Standing::Counts);
    recorded && order.kind != ReviewKind::Family
}

/// What a chapter has for its pages.
#[derive(Clone, Copy, Default)]
pub(super) struct Stock {
    /// How many good photos its days have, by side.
    pub good: [usize; SIDES],
    /// How many there are for its pages, by side.
    pub left: [usize; SIDES],
}

/// How many good photos the days of a chapter have, by side.
pub(super) fn good_photos(
    chapter: &Chapter,
    photos: &HashMap<Uuid, &ReviewPhoto>,
) -> [usize; SIDES] {
    let mut count = [0; SIDES];
    for day in days(chapter) {
        let photos = day.photos.iter().filter_map(|id| photos.get(id).copied());
        count[side(day)] += good(photos.filter(|photo| usable(photo)));
    }
    count
}

/// The pages with photos of each chapter, by side. `openers`: how many pages chapters
/// begin with.
///
/// A chapter with photos has one at least, so many chapters make the book longer. The
/// others go to the chapters by the square root of what they have, as long as that does;
/// if it does not, the book is shorter.
pub(super) fn photo_pages(
    stocks: &[Stock],
    openers: usize,
    counts: bool,
    order: &ReviewOrder,
) -> Vec<[usize; SIDES]> {
    let whole = match order.extent {
        Extent::Short => 20,
        Extent::Normal => 40,
        Extent::Long => 60,
    };
    let mut pages = vec![[0; SIDES]; stocks.len()];
    for (pages, stock) in pages.iter_mut().zip(stocks) {
        let [outdoors, others] = stock.left;
        if outdoors + others > 0 {
            pages[usize::from(others > outdoors)] = 1;
        }
    }
    let of_side = |pages: &[[usize; SIDES]], side: usize| -> usize {
        pages.iter().map(|pages| pages[side]).sum()
    };
    let first: [usize; SIDES] = std::array::from_fn(|side| of_side(&pages, side));
    let chapters = first.iter().sum::<usize>();
    // The cover and the map, and what counts the year.
    let others = 2 + 2 * usize::from(counts) + openers;
    let mut wanted = whole.max(others + chapters) - others;
    if order.kind == ReviewKind::Mixed {
        // The other side makes up for many chapters of one.
        wanted = wanted.max((3 * first[0].max(first[1])).div_ceil(2));
    }
    let most_of_chapter = (whole / OF_CHAPTER).max(wanted.div_ceil(chapters.max(1)));
    let has_both = (0..SIDES).all(|side| stocks.iter().any(|stock| stock.left[side] > 0));
    let most_of_side = match order.kind {
        ReviewKind::Mixed if has_both => 2 * wanted / 3,
        _ => wanted,
    };

    let weights: Vec<[f32; SIDES]> = stocks.iter().map(weights).collect();
    for _ in chapters..wanted {
        let mut best: Option<(usize, usize, f32)> = None;
        for (chapter, stock) in stocks.iter().enumerate() {
            for side in 0..SIDES {
                let has = pages[chapter][side];
                if (has + 1) * ON_PAGE > stock.left[side]
                    || pages[chapter].iter().sum::<usize>() >= most_of_chapter
                    || of_side(&pages, side) >= most_of_side
                {
                    continue;
                }
                let claim = weights[chapter][side] / (2 * has + 1) as f32;
                if best.is_none_or(|(.., most)| claim > most) {
                    best = Some((chapter, side, claim));
                }
            }
        }
        let Some((chapter, side, _)) = best else {
            break;
        };
        pages[chapter][side] += 1;
    }
    pages
}

/// What a chapter has a claim to, shared by its sides as its photos are.
fn weights(stock: &Stock) -> [f32; SIDES] {
    let all = stock.good.iter().sum::<usize>().max(1) as f32;
    stock.good.map(|good| all.sqrt() * good as f32 / all)
}
