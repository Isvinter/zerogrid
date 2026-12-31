//! Looks at the pages that came out of the photos, and exchanges some: so that no day is
//! missing while there is room, and neither side of a mixed book takes too much.

use std::collections::BTreeSet;

use super::super::extent::{Extents, SIDES, Stock};
use super::choice::choose;
use super::large::Large;
use super::partition::partition;
use super::supply::Supply;
use crate::calendar::Cut;

/// The most exchanges; a few are usual.
const ROUNDS: usize = 100;

/// The pages of a chapter.
#[derive(Clone, PartialEq)]
pub(super) struct Laid {
    /// In the order of time, as places in the supply.
    pub chosen: Vec<usize>,
    /// The cut of each page, not mirrored, and how many of the photos it has.
    pub pages: Vec<(Cut, usize)>,
    /// For what they were laid: so many pages by side, after a page with this cut.
    wish: [usize; SIDES],
    before: Option<Cut>,
}

pub(super) struct Balance<'a> {
    pub supply: &'a Supply<'a>,
    pub large: &'a Large,
    /// By chapter, the photos that have no page of their own, and what they are worth.
    pub left: &'a [Vec<usize>],
    pub stocks: &'a [Stock],
    /// Whether neither side may have more than two thirds.
    pub mixed: bool,
}

impl Balance<'_> {
    pub fn lay(&self, extents: Extents) -> Vec<Laid> {
        let Extents { pages, wanted } = extents;
        let mut laid = self.laid(&pages, &[]);
        // Where a page more did not help.
        let mut full: BTreeSet<(usize, usize)> = BTreeSet::new();
        for _ in 0..ROUNDS {
            let is_short = laid.iter().map(|laid| laid.pages.len()).sum::<usize>() < wanted;
            let over = (0..SIDES).find(|&side| self.mixed && self.is_over(&laid, side));
            let less = over.and_then(|over| {
                let less = 1 - over;
                Some((self.with_more(&laid, less, &full)?, less, over))
            });
            let missing = || self.with_missing_day(&laid, &full).filter(|_| is_short);
            let mut wish: Vec<[usize; SIDES]> = laid.iter().map(|laid| laid.wish).collect();
            let (chapter, side) = if let Some((chapter, less, over)) = less {
                if let Some(from) = self.gives(&laid, over).filter(|_| !is_short) {
                    wish[from][over] -= 1;
                }
                (chapter, less)
            } else if let Some(missing) = missing() {
                missing
            } else {
                break;
            };
            wish[chapter][side] += 1;
            let next = self.laid(&wish, &laid);
            if self.count(&next, side) > self.count(&laid, side) {
                laid = next;
            } else {
                full.insert((chapter, side));
            }
        }
        laid
    }

    /// The pages for this `wish` by chapter and side; those of `before` that are for the
    /// same stay.
    fn laid(&self, wish: &[[usize; SIDES]], before: &[Laid]) -> Vec<Laid> {
        let mut last = None;
        let chapters = wish.iter().enumerate().map(|(chapter, &wish)| {
            let opener = self.large.openers[chapter];
            if opener.is_some() {
                last = None;
            }
            let same = |laid: &&Laid| (laid.wish, laid.before) == (wish, last);
            let laid = before.get(chapter).filter(same).cloned();
            let laid = laid.unwrap_or_else(|| {
                let chosen = choose(self.supply, &self.left[chapter], self.large, opener, &wish);
                Laid {
                    pages: partition(self.supply, &chosen, wish.iter().sum(), last),
                    chosen,
                    wish,
                    before: last,
                }
            });
            last = laid.pages.last().map(|(cut, _)| *cut).or(last);
            laid
        });
        chapters.collect()
    }

    fn is_on(&self, photo: usize, side: usize) -> bool {
        self.supply.photos[photo].side == side
    }

    /// How many photos of `side` stand on the pages.
    fn count(&self, laid: &[Laid], side: usize) -> usize {
        let photos = laid.iter().flat_map(|laid| &laid.chosen);
        photos.filter(|&&photo| self.is_on(photo, side)).count()
    }

    /// Whether a side has more than two thirds of the photos, or of the pages by what
    /// most of their photos are.
    fn is_over(&self, laid: &[Laid], side: usize) -> bool {
        let (mut pages, mut of_side) = (0, 0);
        for laid in laid {
            let mut photos = &laid.chosen[..];
            for &(_, count) in &laid.pages {
                let (page, rest) = photos.split_at(count);
                photos = rest;
                let on_side = page.iter().filter(|&&photo| self.is_on(photo, side));
                pages += 1;
                of_side += usize::from(2 * on_side.count() > count);
            }
        }
        let photos: usize = laid.iter().map(|laid| laid.chosen.len()).sum();
        3 * of_side > 2 * pages || 3 * self.count(laid, side) > 2 * photos
    }

    /// The chapter that has the best claim to one more page of `side`, among those with a
    /// good photo for it.
    fn with_more(
        &self,
        laid: &[Laid],
        side: usize,
        full: &BTreeSet<(usize, usize)>,
    ) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (chapter, laid) in laid.iter().enumerate() {
            let mut left = self.left[chapter].iter();
            let has_more = left.any(|&photo| {
                let is_good = self.supply.photos[photo].is_good();
                self.is_on(photo, side) && is_good && !laid.chosen.contains(&photo)
            });
            let claim = self.stocks[chapter].claim(laid.wish[side], side);
            if has_more
                && !full.contains(&(chapter, side))
                && best.is_none_or(|(_, most)| claim > most)
            {
                best = Some((chapter, claim));
            }
        }
        best.map(|(chapter, _)| chapter)
    }

    /// The chapter that has the least claim to its last page of `side`, if it has others.
    fn gives(&self, laid: &[Laid], side: usize) -> Option<usize> {
        let mut least: Option<(usize, f32)> = None;
        for (chapter, Laid { wish, .. }) in laid.iter().enumerate() {
            if wish[side] == 0 || wish.iter().sum::<usize>() < 2 {
                continue;
            }
            let claim = self.stocks[chapter].claim(wish[side] - 1, side);
            if least.is_none_or(|(_, least)| claim < least) {
                least = Some((chapter, claim));
            }
        }
        least.map(|(chapter, _)| chapter)
    }

    /// The first chapter that lacks a day, and the side of that.
    fn with_missing_day(
        &self,
        laid: &[Laid],
        full: &BTreeSet<(usize, usize)>,
    ) -> Option<(usize, usize)> {
        let photos = &self.supply.photos;
        let missing = laid.iter().enumerate().flat_map(|(chapter, laid)| {
            let standing = laid.chosen.iter().chain(&self.large.openers[chapter]);
            let days: BTreeSet<usize> = standing.map(|&photo| photos[photo].day).collect();
            let left = self.left[chapter].iter().map(|&photo| &photos[photo]);
            let missing = left.filter(move |photo| !days.contains(&photo.day));
            missing.map(move |photo| (chapter, photo.side))
        });
        let mut missing = missing.filter(|place| !full.contains(place));
        missing.next()
    }
}
