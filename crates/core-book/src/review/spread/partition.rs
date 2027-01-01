//! How the photos of a chapter share its pages.

use super::shots;
use super::supply::Supply;
use crate::calendar::frame::arrange_in;
use crate::calendar::{Cut, cuts};
use crate::review::book::photo_fields;

// All in the unit of what `arrange_in` lets a page cost. A cut face there costs 80, a
// selfie in a narrow field 17, all else about one or two.
/// For a photo alone that is upright or not fine enough: rather a page less.
const ALONE: f32 = 40.0;
/// The mark from which on a photo may be alone.
const FINE: f32 = 7.5;
/// For each page less than there could be.
const MISSING: f32 = 30.0;
/// For the same cut as on the page before, or a mirrored one.
const ALIKE: f32 = 10.0;
/// For each day more than one on a page of several places, or of one.
const DAYS_AND_PLACES: f32 = 8.0;
const DAYS: f32 = 3.0;
/// For several places on one day.
const PLACES: f32 = 2.0;
const FOUR: f32 = 4.0;

const _: () = assert!(ALONE > MISSING && MISSING > 2.0 * ALIKE);
const _: () = assert!(ALIKE > DAYS_AND_PLACES && DAYS_AND_PLACES > DAYS && DAYS > PLACES);

/// The most photos on a page.
const MOST: usize = 4;

/// The best way to pages that end at a photo.
#[derive(Clone, Copy)]
struct Way {
    cost: f32,
    /// Of the last page.
    cut: Cut,
    /// Where the way to the page before is among those that end before this one.
    before: usize,
}

/// Cuts the `photos`, in the order of time, into at most so many pages: the cut, not
/// mirrored, and the number of photos of each. `before` is the cut of the page before the
/// first.
pub(super) fn partition(
    supply: &Supply,
    photos: &[usize],
    most: usize,
    before: Option<Cut>,
) -> Vec<(Cut, usize)> {
    if photos.is_empty() {
        return Vec::new();
    }
    // By the last photo of a page, what each page costs.
    let pages: Vec<Vec<(Cut, f32)>> = (1..=photos.len())
        .map(|end| {
            let counts = 1..=MOST.min(end);
            let pages = counts.flat_map(|count| {
                let page = &photos[end - count..end];
                let cuts = cuts(count).iter().copied();
                let cuts = cuts.filter(|&cut| suits(supply, page, cut));
                cuts.map(|cut| (cut, cost(supply, page, cut)))
            });
            pages.collect()
        })
        .collect();

    // By the number of pages, then by where the last one ends: the best way to each cut.
    let mut ways: Vec<Vec<Vec<Way>>> = Vec::new();
    for number in 0..most.min(photos.len()) {
        let of_number = (0..photos.len()).map(|last| {
            let mut found: Vec<Way> = Vec::new();
            for &(cut, cost) in &pages[last] {
                let from = last + 1 - cut.count();
                let alike = |other: Cut| if other.alike(cut) { ALIKE } else { 0.0 };
                if number == 0 {
                    if from == 0 {
                        let cost = cost + before.map_or(0.0, alike);
                        found.push(Way {
                            cost,
                            cut,
                            before: 0,
                        });
                    }
                    continue;
                }
                let before = match from {
                    0 => &[],
                    _ => &ways[number - 1][from - 1][..],
                };
                let ways = before.iter().enumerate().map(|(at, way)| Way {
                    cost: way.cost + cost + alike(way.cut),
                    cut,
                    before: at,
                });
                found.extend(ways.min_by(|a, b| a.cost.total_cmp(&b.cost)));
            }
            found
        });
        let of_number = of_number.collect();
        ways.push(of_number);
    }

    // The way to the last photo that costs least, and all the way back.
    let mut best: Option<(usize, usize, f32)> = None;
    for (number, of_number) in ways.iter().enumerate().rev() {
        for (at, way) in of_number[photos.len() - 1].iter().enumerate() {
            let cost = way.cost + MISSING * (most - 1 - number) as f32;
            if best.is_none_or(|(.., least)| cost < least) {
                best = Some((number, at, cost));
            }
        }
    }
    let Some((number, mut at, _)) = best else {
        return Vec::new();
    };
    let mut last = photos.len() - 1;
    let mut partition = Vec::new();
    for number in (0..=number).rev() {
        let way = ways[number][last][at];
        partition.push((way.cut, way.cut.count()));
        at = way.before;
        last = last.saturating_sub(way.cut.count());
    }
    partition.reverse();
    partition
}

/// Whether a cut is worth a try, by the shapes of the photos: three fields side by side
/// are far too narrow for landscape photos only.
fn suits(supply: &Supply, page: &[usize], cut: Cut) -> bool {
    let mut photos = page.iter().map(|&photo| &supply.photos[photo]);
    cut != Cut::ThreeTall || photos.any(|photo| photo.portrait())
}

fn cost(supply: &Supply, page: &[usize], cut: Cut) -> f32 {
    let (_, mut cost) = arrange_in(&shots(supply, page), &photo_fields(cut));
    let photo = |at: usize| &supply.photos[page[at]];
    // They are in the order of the days.
    let next = (1..page.len()).map(|at| (photo(at - 1), photo(at)));
    let changes = next.filter(|(a, b)| !a.same_day(b)).count() as f32;
    let mut pairs = (0..page.len()).flat_map(|b| (0..b).map(move |a| (a, b)));
    let one_place = pairs.all(|(a, b)| photo(a).same_place(photo(b)));
    cost += match one_place {
        true => DAYS * changes,
        false if changes > 0.0 => DAYS_AND_PLACES * changes,
        false => PLACES,
    };
    match page.len() {
        1 if photo(0).portrait() || photo(0).mark < FINE => cost + ALONE,
        MOST => cost + FOUR,
        _ => cost,
    }
}
