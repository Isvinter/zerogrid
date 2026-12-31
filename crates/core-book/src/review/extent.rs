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
    /// How many there are for its pages, by side: good ones, and one for each day that
    /// has none.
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

/// The pages with photos of each chapter, by side.
pub(super) struct Extents {
    pub pages: Vec<[usize; SIDES]>,
    /// How many there are to be in all. If the photos do not do, there are fewer; more if
    /// one side of a mixed book has to make up for the other.
    pub wanted: usize,
}

/// Shares the pages with photos. `openers`: how many pages chapters begin with.
///
/// A chapter with photos has one at least, so many chapters make the book longer. The
/// others go to the chapters by the square root of what they have, as long as that does;
/// if it does not, the book is shorter. A full book comes before the limit for a side.
pub(super) fn photo_pages(
    stocks: &[Stock],
    openers: usize,
    counts: bool,
    order: &ReviewOrder,
) -> Extents {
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
    let wanted = whole.max(others + chapters) - others;
    let balanced = match order.kind {
        // The other side makes up for many chapters of one.
        ReviewKind::Mixed => wanted.max((3 * first[0].max(first[1])).div_ceil(2)),
        _ => wanted,
    };
    let most_of_side = match order.kind {
        ReviewKind::Mixed => 2 * balanced / 3,
        _ => balanced,
    };
    let most_of_chapter = (whole / OF_CHAPTER).max(wanted.div_ceil(chapters.max(1)));

    let mut all = chapters;
    // Without the limit for a side if the other one has no more to give.
    for (in_all, most_of_side) in [(balanced, most_of_side), (wanted, wanted)] {
        while all < in_all {
            let mut best: Option<(usize, usize, f32)> = None;
            for (chapter, stock) in stocks.iter().enumerate() {
                let has = pages[chapter];
                for side in 0..SIDES {
                    if (has[side] + 1) * ON_PAGE > stock.left[side]
                        || has.iter().sum::<usize>() >= most_of_chapter
                        || of_side(&pages, side) >= most_of_side
                    {
                        continue;
                    }
                    let claim = stock.claim(has[side], side);
                    if best.is_none_or(|(.., most)| claim > most) {
                        best = Some((chapter, side, claim));
                    }
                }
            }
            let Some((chapter, side, _)) = best else {
                break;
            };
            pages[chapter][side] += 1;
            all += 1;
        }
    }
    Extents { pages, wanted }
}

impl Stock {
    /// What the chapter claims of one more page of `side`, if it has so many: by the
    /// square root of its good photos, shared by its sides as those are.
    pub fn claim(&self, has: usize, side: usize) -> f32 {
        let all = self.good.iter().sum::<usize>().max(1) as f32;
        all.sqrt() * self.good[side] as f32 / all / (2 * has + 1) as f32
    }
}
