//! Which photos of a chapter stand on its pages.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::super::extent::SIDES;
use super::large::Large;
use super::supply::{Photo, Supply};

/// How many photos ten pages have.
const ON_TEN_PAGES: usize = 24;
/// So many on each page if a chapter has more days than photos.
const FOR_DAYS: usize = 3;

// All in the unit of the weight of a photo, which is from 0 to 1.
/// For each photo its day has already.
const DAY: f32 = 0.2;
/// For each one more of the same sort than of the other, with people and without: they
/// are to take turns.
const SORT: f32 = 0.1;
/// If the book shows the moment already.
const MOMENT: f32 = 0.3;

/// The photos for so many `pages` by side, among those `left` of a chapter; in the order
/// of time.
///
/// Every day has one before others have more; the `opener` counts for its day. One that
/// is not good only stands for a day that has nothing else, or if there is nothing else
/// at all.
pub(super) fn choose(
    supply: &Supply,
    left: &[usize],
    large: &Large,
    opener: Option<usize>,
    pages: &[usize; SIDES],
) -> Vec<usize> {
    let all_pages: usize = pages.iter().sum();
    if all_pages == 0 {
        return Vec::new();
    }
    let photo = |at: usize| &supply.photos[at];
    let mut best_first = left.to_vec();
    best_first.sort_by(|&a, &b| {
        let good = |at| Reverse(photo(at).is_good());
        good(a).cmp(&good(b)).then(supply.better(a, b))
    });
    // The best of each day that has none yet.
    let mut days: BTreeSet<usize> = opener.iter().map(|&at| photo(at).day).collect();
    let mut chosen = best_first.clone();
    chosen.retain(|&at| days.insert(photo(at).day));
    let quota = pages.map(|pages| (ON_TEN_PAGES * pages).div_ceil(10));
    let most = quota.iter().sum::<usize>();
    let most = most.max(chosen.len().min(FOR_DAYS * all_pages));
    chosen.truncate(most);

    while chosen.len() < most {
        let of_side = |side| chosen.iter().filter(|&&at| photo(at).side == side).count();
        let has_room: [bool; SIDES] = std::array::from_fn(|side| of_side(side) < quota[side]);
        let mut next: Option<(usize, f32)> = None;
        for &at in left {
            if chosen.contains(&at) || !photo(at).is_good() || !has_room[photo(at).side] {
                continue;
            }
            let standing = chosen.iter().chain(&opener).map(|&other| photo(other));
            let gain = gain(photo(at), standing, large.all().map(photo));
            if next.is_none_or(|(_, most)| gain > most) {
                next = Some((at, gain));
            }
        }
        let Some((at, _)) = next else { break };
        chosen.push(at);
    }
    if chosen.is_empty() {
        chosen.extend(best_first.first());
    }
    chosen.sort_unstable();
    chosen
}

/// What a photo adds to those of the chapter that are `standing` and the `large` ones.
fn gain<'a>(
    photo: &Photo,
    standing: impl Iterator<Item = &'a Photo<'a>> + Clone,
    mut large: impl Iterator<Item = &'a Photo<'a>>,
) -> f32 {
    let of_day = standing.clone().filter(|other| other.same_day(photo));
    let (mut same, mut others) = (0_usize, 0_usize);
    for other in of_day {
        match other.people == photo.people {
            true => same += 1,
            false => others += 1,
        }
    }
    let mut gain = photo.shot.weight;
    gain -= DAY * (same + others) as f32;
    gain -= SORT * same.saturating_sub(others) as f32;
    let mut standing = standing;
    let shown = standing.any(|other| other.same_moment(photo));
    if shown || large.any(|other| other.same_moment(photo)) {
        gain -= MOMENT;
    }
    gain
}
