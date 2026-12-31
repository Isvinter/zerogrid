//! The photos that have a page almost to themselves: on the cover, beside the numbers and
//! at the beginning of each chapter.

use super::supply::{Photo, Supply};
use crate::calendar::frame::{HARMED, arrange_in};
use crate::calendar::{cover_field, frame};
use crate::templates::Rect;

const HEIGHT: f32 = 210.0;
const NUMBERS: f32 = 118.0;
const OPENER: f32 = 197.0;
const OPENER_UPRIGHT: f32 = 150.0;

// All in the unit of what `arrange_in` lets a photo cost in its field. A cut face there
// costs 80: more than all of these together.
/// For the weight of a photo.
const WORTH: f32 = 6.0;
/// For one that is not good.
const POOR: f32 = 17.0;
/// For the cover: nobody on it whom the user chose, and a photo that leaves half of the
/// page to the title.
const NOBODY: f32 = 18.0;
const UPRIGHT: f32 = 8.0;
/// For the only one of its day, which would be missing on the pages: only if no other
/// one does, but rather than one that is weak or shows nobody chosen.
const ONLY: f32 = 15.0;
/// For one of the last good ones of its chapter.
const LAST: f32 = 3.0;
/// For the share of the photo that is cut away, beside what `arrange_in` takes: there is
/// no other field for it to change to.
const LOST: f32 = 2.0;
/// If another one of these shows the same moment, or the same hours.
const MOMENT: f32 = 3.0;
const HOURS: f32 = 1.5;

const _: () = assert!(ONLY > UPRIGHT + WORTH && ONLY < POOR && POOR < NOBODY);
const _: () = assert!(
    HARMED > WORTH + POOR + NOBODY + UPRIGHT + ONLY + LAST + LOST + MOMENT && MOMENT > HOURS
);

/// As places in the supply.
pub(super) struct Large {
    pub cover: Option<usize>,
    pub numbers: Option<usize>,
    /// By chapter.
    pub openers: Vec<Option<usize>>,
}

impl Large {
    /// A chapter keeps an opener and a photo for a page, if it has them; so the cover
    /// may stay without a photo in a book that has hardly any. `numbers`: whether there
    /// is a page for them.
    pub fn choose(supply: &Supply, numbers: bool) -> Large {
        let mut large = Large {
            cover: None,
            numbers: None,
            openers: vec![None; supply.begins.len()],
        };
        let anybody = supply.photos.iter().any(|photo| photo.chosen);
        large.cover = large.best(supply, None, |photo| {
            let field = cover_field(photo.portrait());
            let nobody = if anybody && !photo.chosen {
                NOBODY
            } else {
                0.0
            };
            let upright = if photo.portrait() { UPRIGHT } else { 0.0 };
            (field, nobody + upright)
        });
        // Before the openers, as only few photos suit so narrow a field.
        if numbers {
            large.numbers = large.best(supply, None, |_| (beside(NUMBERS), 0.0));
        }
        for chapter in 0..supply.begins.len() {
            if supply.begins[chapter] {
                large.openers[chapter] = large.best(supply, Some(chapter), |photo| {
                    let upright = photo.portrait();
                    (beside(if upright { OPENER_UPRIGHT } else { OPENER }), 0.0)
                });
            }
        }
        large
    }

    pub fn has(&self, photo: usize) -> bool {
        self.all().any(|large| large == photo)
    }

    pub fn all(&self) -> impl Iterator<Item = usize> {
        let openers = self.openers.iter().flatten();
        openers.chain(&self.cover).chain(&self.numbers).copied()
    }

    /// The best photo for a field; `field_of` also says what else speaks against it. As
    /// an opener any of its chapter, else only one that chapter can spare. Never one with a
    /// page, a sign or a map.
    fn best(
        &self,
        supply: &Supply,
        opener_of: Option<usize>,
        field_of: impl Fn(&Photo) -> (Rect, f32),
    ) -> Option<usize> {
        let left: Vec<Left> = (0..supply.begins.len())
            .map(|chapter| self.left(supply, chapter))
            .collect();
        let mut best: Option<(usize, f32)> = None;
        for (at, photo) in supply.photos.iter().enumerate() {
            if self.has(at)
                || photo.paper
                || opener_of.is_some_and(|chapter| chapter != photo.chapter)
            {
                continue;
            }
            let left = &left[photo.chapter];
            let can_spare = left.photos > left.needed && left.fit > left.needed - 1;
            if opener_of.is_none() && !can_spare {
                continue;
            }
            let (field, mut cost) = field_of(photo);
            cost += arrange_in(std::slice::from_ref(&photo.shot), &[field]).1;
            cost += LOST * frame(&photo.shot, field).lost;
            if !photo.is_good() {
                cost += POOR;
            }
            if opener_of.is_none() && left.of_day[photo.day] == 1 {
                cost += ONLY;
            }
            if opener_of.is_none() && left.good <= left.needed {
                cost += LAST;
            }
            let others = || self.all().map(|other| &supply.photos[other]);
            if others().any(|other| photo.same_moment(other)) {
                cost += MOMENT;
            } else if others().any(|other| photo.same_hours(other)) {
                cost += HOURS;
            }
            let worth = WORTH * photo.shot.weight - cost;
            // Of equal ones the first.
            if best.is_none_or(|(_, most)| worth > most) {
                best = Some((at, worth));
            }
        }
        best.map(|(photo, _)| photo)
    }

    fn left(&self, supply: &Supply, chapter: usize) -> Left {
        let begins = supply.begins[chapter] && self.openers[chapter].is_none();
        let mut left = Left {
            photos: 0,
            fit: 0,
            good: 0,
            of_day: Vec::new(),
            needed: 1 + usize::from(begins),
        };
        for at in supply.of_chapter(chapter).filter(|&at| !self.has(at)) {
            let photo = &supply.photos[at];
            left.photos += 1;
            left.fit += usize::from(!photo.paper);
            left.good += usize::from(photo.is_good());
            left.of_day.resize(left.of_day.len().max(photo.day + 1), 0);
            left.of_day[photo.day] += 1;
        }
        left
    }
}

/// What nobody took yet of a chapter.
struct Left {
    photos: usize,
    /// How many of them could be the opener.
    fit: usize,
    good: usize,
    /// How many photos each of its days has.
    of_day: Vec<usize>,
    /// How many it needs itself.
    needed: usize,
}

/// On the left, over the whole height.
fn beside(w: f32) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        w,
        h: HEIGHT,
    }
}
