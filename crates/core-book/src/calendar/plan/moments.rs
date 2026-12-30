//! What was taken at about the same time shows the same, however it is framed,
//! so it should not be in the calendar again and again.

use super::supply::{Supply, close};
use super::year::{Group, Year};
use crate::calendar::shortlist::has_clock;

/// Photos of these hours are likely of the same place and people.
const HOURS_MS: u64 = 2 * 60 * 60 * 1000;
/// The page of the cover, behind the sheets.
const COVER: usize = 12;
/// The most photos on all pages.
const MOST: usize = COVER * Group::MOST + 1;

/// How often something comes again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Again {
    /// How many photos there are beyond the first of each moment.
    pub moments: usize,
    /// How often two pages show the same hours, but not the same moment.
    pub hours: usize,
}

pub(super) fn on_sheet(supply: &Supply, group: Group) -> Again {
    again(supply, group.photos().iter().map(|&photo| (photo, 0)))
}

pub(super) fn in_year(supply: &Supply, year: &Year) -> Again {
    let sheets = year.sheets.iter().enumerate();
    let on_sheets = sheets.flat_map(|(at, sheet)| sheet.photos().iter().map(move |&p| (p, at)));
    again(
        supply,
        on_sheets.chain(year.cover.map(|photo| (photo, COVER))),
    )
}

/// Of `photos`, each with its page. Those of which only the day is known do not
/// count.
fn again(supply: &Supply, photos: impl Iterator<Item = (usize, usize)>) -> Again {
    let mut taken = [(0, 0); MOST];
    let mut count = 0;
    for (photo, page) in photos {
        let time = supply.photos[photo].taken;
        if has_clock(time) {
            taken[count] = (time.0, page);
            count += 1;
        }
    }
    let taken = &mut taken[..count];
    taken.sort_unstable();
    let mut again = Again::default();
    for next in taken.windows(2) {
        let [(before, page), (after, other)] = [next[0], next[1]];
        if close(before, after) {
            again.moments += 1;
        } else if page != other && after.abs_diff(before) <= HOURS_MS {
            again.hours += 1;
        }
    }
    again
}
