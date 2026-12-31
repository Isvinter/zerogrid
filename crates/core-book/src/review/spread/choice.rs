//! Which photos of a chapter stand on its pages.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::super::extent::SIDES;
use super::large::Large;
use super::supply::{Photo, Supply};

/// How many photos ten pages have.
const ON_TEN_PAGES: usize = 24;
/// So many on each page if a chapter has more days than photos.
const DAYS_ON_PAGE: usize = 3;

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
/// Every day has one before others have a third; the `opener` counts for its day. One that
/// is not good only stands for a day that has nothing else, or if there is nothing else
/// at all. If there are more days than places, each side fills its own first.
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
    let mut with_photos: BTreeSet<usize> = opener.iter().map(|&at| photo(at).day).collect();
    let mut days = best_first.clone();
    days.retain(|&at| with_photos.insert(photo(at).day));
    let on_side = |photos: &[usize], side: usize| {
        let photos = photos.iter().filter(|&&at| photo(at).side == side);
        photos.count()
    };
    let quota: [usize; SIDES] = std::array::from_fn(|side| {
        let usual = (ON_TEN_PAGES * pages[side]).div_ceil(10);
        usual.max(on_side(&days, side).min(DAYS_ON_PAGE * pages[side]))
    });
    let most = quota.iter().sum::<usize>();
    let most = most.max(days.len().min(DAYS_ON_PAGE * all_pages));

    let mut chosen: Vec<usize> = Vec::new();
    days.retain(|&at| {
        let has_room = on_side(&chosen, photo(at).side) < quota[photo(at).side];
        if has_room {
            chosen.push(at);
        }
        !has_room
    });
    // From now on `days` are those that are missing.
    let mut days = days.into_iter();
    while chosen.len() < most {
        let has_room: [bool; SIDES] =
            std::array::from_fn(|side| on_side(&chosen, side) < quota[side]);
        let mut next: Option<(usize, f32)> = None;
        for &at in left {
            if chosen.contains(&at) || !photo(at).is_good() || !has_room[photo(at).side] {
                continue;
            }
            let standing = chosen.iter().chain(&opener).map(|&other| photo(other));
            let of_day = standing.clone().filter(|other| other.same_day(photo(at)));
            if days.len() > 0 && of_day.count() >= 2 {
                continue;
            }
            let gain = gain(photo(at), standing, large.all().map(photo));
            if next.is_none_or(|(_, most)| gain > most) {
                next = Some((at, gain));
            }
        }
        match next.map(|(at, _)| at).or_else(|| days.next()) {
            Some(at) => chosen.push(at),
            None => break,
        }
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
