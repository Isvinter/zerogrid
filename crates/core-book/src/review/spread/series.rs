//! Of photos that show much the same only the best is printed.

use std::collections::HashSet;

use super::supply::Photo;
use crate::calendar::{Known, printable, same_time};

/// Leaves out each photo that is of a series with a better one: that is much the same, has
/// the same words, or was taken in the same minute. Better is what can be printed well,
/// then what weighs more. So also no large photo is on a page once more. Each is compared
/// with those that stay, not with its neighbours: who takes one every minute for an hour
/// has more than one. `photos` are as `known`, in the order of their ids.
///
/// That a minute is one series takes no chapter from the book, and none of those that
/// `begins` with a photo the one it can begin with. If such a chapter has no other one for
/// a page at all, a second one with the same words stays.
pub(super) fn one_of_each_series<'a>(
    known: &[&Known],
    photos: Vec<Photo<'a>>,
    begins: &[bool],
) -> Vec<Photo<'a>> {
    let alike = |a: usize, b: usize| {
        let alike = known[a].measured.alike(&known[b].measured);
        a == b || alike && same_time(photos[a].taken, photos[b].taken)
    };
    let minute = |a: usize, b: usize| photos[a].same_minute(&photos[b]);
    let same = |a: usize, b: usize| alike(a, b) || photos[a].same_words(&photos[b]);
    let printable: Vec<u8> = photos.iter().map(|photo| printable(&photo.shot)).collect();
    let mut best_first: Vec<usize> = (0..photos.len()).collect();
    best_first.sort_by(|&a, &b| {
        let weight = |photo: usize| photos[photo].shot.weight;
        let by_print = printable[b].cmp(&printable[a]);
        let by_weight = weight(b).total_cmp(&weight(a));
        by_print
            .then(by_weight)
            .then(photos[a].taken.cmp(&photos[b].taken))
    });
    let mut stand: Vec<usize> = Vec::new();
    for &photo in &best_first {
        let of_series = |&better: &usize| same(photo, better) || minute(photo, better);
        if !stand.iter().any(of_series) {
            stand.push(photo);
        }
    }

    for (chapter, &begins) in begins.iter().enumerate() {
        let of_chapter = |photo: &usize| photos[*photo].chapter == chapter;
        let all: Vec<usize> = best_first.iter().copied().filter(of_chapter).collect();
        // Only its minute was against such a one.
        let kept_out = |stand: &[usize], suits: &dyn Fn(usize) -> bool| {
            let mut others = all.iter().copied().filter(|&photo| suits(photo));
            others.find(|&photo| !stand.iter().any(|&better| same(photo, better)))
        };
        if !stand.iter().any(of_chapter) {
            // Another chapter has its minute.
            stand.extend(kept_out(&stand, &|_| true));
        }
        if !begins {
            continue;
        }
        let fit = |photo: usize| !photos[photo].paper;
        if !stand.iter().any(|photo| of_chapter(photo) && fit(*photo))
            && let Some(opener) = kept_out(&stand, &fit)
        {
            stand.retain(|&photo| !of_chapter(&photo) || !minute(photo, opener));
            stand.push(opener);
        }
        if stand.iter().filter(|photo| of_chapter(photo)).count() == 1 {
            let mut others = all.iter().copied();
            let of_other = |&photo: &usize| {
                let mut stand = stand.iter();
                !stand.any(|&better| alike(photo, better) || minute(photo, better))
            };
            let second = others.find(of_other);
            stand.extend(second);
        }
    }
    let stand: HashSet<usize> = stand.into_iter().collect();
    let photos = photos.into_iter().enumerate();
    let photos = photos.filter(|(at, _)| stand.contains(at));
    photos.map(|(_, photo)| photo).collect()
}
