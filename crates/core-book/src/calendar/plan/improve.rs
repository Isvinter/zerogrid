//! The way to a good plan: a first proposal, then one exchange after the other.

use super::score::{Score, TWICE};
use super::supply::Supply;
use super::year::{Group, Year};
use crate::calendar::Cut;

/// The most rounds; about five are usual.
const ROUNDS: usize = 200;
/// Less than this is no gain, only rounding.
const GAIN: f32 = 1e-3;
/// How many photos the sheets begin with, over and over.
const FIRST: [usize; 3] = [2, 3, 1];

/// The best plan found, and the cut of each sheet, not mirrored.
pub(super) fn best_year(supply: &Supply) -> (Year, [Cut; 12]) {
    let mut search = Search {
        supply,
        score: Score::new(supply),
        year: Year::default(),
        reached: 0.0,
    };
    search.propose();
    for _ in 0..ROUNDS {
        let before = search.year;
        search.improve();
        if search.year == before {
            break;
        }
    }
    let cuts = search.score.cuts(&search.year);
    (search.year, cuts)
}

struct Search<'a> {
    supply: &'a Supply,
    score: Score<'a>,
    /// The best plan so far, and its score.
    year: Year,
    reached: f32,
}

impl Search<'_> {
    /// The best photos of each sheet. Those that borrow come last, so that the
    /// other months have theirs.
    fn propose(&mut self) {
        let (first, last): (Vec<usize>, Vec<usize>) =
            (0..12).partition(|&sheet| self.supply.has_own(sheet));
        for sheet in first {
            let groups = self.groups(sheet, false);
            self.year.sheets[sheet] = groups[FIRST[sheet % 3].min(groups.len() - 1)];
        }
        for sheet in last {
            let groups = self.groups(sheet, false);
            self.year.sheets[sheet] = groups[1.min(groups.len() - 1)];
        }
        self.year.cover = self.free_cover(&self.year);
        self.reached = self.score.of(&self.year);
    }

    /// One round: the best change of each sheet, of the cover and of two sheets
    /// at once.
    fn improve(&mut self) {
        for sheet in 0..12 {
            self.take_best(self.changes_of(sheet));
            // Photo by photo there is no way from people to views only.
            let groups = [self.groups(sheet, false), self.groups(sheet, true)];
            let changes = groups
                .into_iter()
                .flatten()
                .map(|group| self.year.with_sheet(sheet, group));
            self.take_best(changes.collect());
        }
        self.take_best(self.changes_of_cover());
        let changes = self.exchanged_counts();
        self.take_best(changes);
    }

    /// Goes on with the best of `changes` if it is better than what there is; of
    /// equal ones the first.
    fn take_best(&mut self, changes: Vec<Year>) {
        let mut best = None;
        for year in changes {
            let score = self.score.of(&year);
            if score > self.reached + GAIN && best.is_none_or(|(_, most)| score > most) {
                best = Some((year, score));
            }
        }
        if let Some((year, score)) = best {
            (self.year, self.reached) = (year, score);
        }
    }

    /// A photo more, less or another one on `sheet`. One that stands elsewhere
    /// changes places, or leaves the other sheet with one photo less.
    fn changes_of(&self, sheet: usize) -> Vec<Year> {
        let now = self.year.sheets[sheet];
        let mut changes: Vec<Year> = now
            .photos()
            .iter()
            .map(|&photo| self.year.with_sheet(sheet, now.without(photo)))
            .collect();
        for &photo in &self.supply.lists[sheet] {
            if now.has(photo) {
                continue;
            }
            if now.photos().len() < Group::MOST {
                changes.extend(self.moved(photo, sheet, None));
            }
            for &out in now.photos() {
                changes.extend(self.moved(photo, sheet, Some(out)));
            }
        }
        changes
    }

    /// `photo` on `sheet`, instead of `out` if that is given. If that leaves
    /// another sheet empty, it may get a new photo at once.
    fn moved(&self, photo: usize, sheet: usize, out: Option<usize>) -> Vec<Year> {
        let mut year = self.year;
        let group = year.sheets[sheet];
        year.sheets[sheet] = out.map_or(group, |out| group.without(out)).with(photo);
        if year.cover == Some(photo) {
            year.cover = self.free_cover(&year);
            return vec![year];
        }
        let Some(left) = self.year.on_sheet(photo) else {
            return vec![year];
        };
        year.sheets[left] = year.sheets[left].without(photo);
        let mut changes = vec![year];
        if let Some(out) = out.filter(|out| self.supply.lists[left].contains(out)) {
            year.sheets[left] = year.sheets[left].with(out);
            changes.push(year);
        } else if year.sheets[left].photos().is_empty() {
            changes.extend(self.refilled(year, left));
        }
        changes
    }

    /// `year` with each of the photos on `sheet` that stand nowhere, or on the
    /// cover only.
    fn refilled(&self, year: Year, sheet: usize) -> impl Iterator<Item = Year> {
        let list = self.supply.lists[sheet].iter();
        let list = list.filter(move |&&photo| year.on_sheet(photo).is_none());
        list.map(move |&photo| {
            let mut year = year.with_sheet(sheet, year.sheets[sheet].with(photo));
            if year.cover == Some(photo) {
                year.cover = self.free_cover(&year);
            }
            year
        })
    }

    /// Another photo on the cover. If it stands on a sheet, any free photo takes
    /// its place there, or none.
    fn changes_of_cover(&self) -> Vec<Year> {
        let mut changes = Vec::new();
        for photo in 0..self.supply.photos.len() {
            let mut year = self.year;
            if year.cover.replace(photo) == Some(photo) {
                continue;
            }
            let Some(sheet) = year.on_sheet(photo) else {
                changes.push(year);
                continue;
            };
            year.sheets[sheet] = year.sheets[sheet].without(photo);
            changes.push(year);
            let refilled = self.refilled(year, sheet);
            changes.extend(refilled.filter(|year| year.cover == Some(photo)));
        }
        changes
    }

    /// Two sheets that exchange how many photos they have: one alone would upset
    /// the mix.
    fn exchanged_counts(&mut self) -> Vec<Year> {
        let groups: Vec<Vec<Group>> = (0..12).map(|sheet| self.groups(sheet, false)).collect();
        let count = |sheet: usize| self.year.sheets[sheet].photos().len();
        let mut changes = Vec::new();
        for a in 0..12 {
            for b in a + 1..12 {
                let (Some(&for_a), Some(&for_b)) =
                    (groups[a].get(count(b)), groups[b].get(count(a)))
                else {
                    continue;
                };
                let apart = !for_a.photos().iter().any(|&photo| for_b.has(photo));
                if count(a) != count(b) && apart {
                    changes.push(self.year.with_sheet(a, for_a).with_sheet(b, for_b));
                }
            }
        }
        changes
    }

    /// Good groups of none, one, two photos and so on for `sheet`, of what stands
    /// nowhere else, or of the especially good `views` among it: each is the one
    /// before and what goes best with it.
    fn groups(&mut self, sheet: usize, views: bool) -> Vec<Group> {
        let mut elsewhere = self.year;
        elsewhere.sheets[sheet] = Group::default();
        let list = self.supply.lists[sheet].iter().copied();
        let fits = |photo: usize| !views || self.supply.photos[photo].fine_view > 0.0;
        let free = list.filter(|&photo| !elsewhere.has(photo) && fits(photo));
        // What such a photo costs beside those elsewhere.
        let twice = |photo: usize| {
            if elsewhere.shows_moment_of(photo, self.supply) {
                TWICE
            } else {
                0.0
            }
        };
        let free: Vec<(usize, f32)> = free.map(|photo| (photo, twice(photo))).collect();
        let mut groups = vec![Group::default()];
        let mut group = Group::default();
        for _ in 0..Group::MOST.min(free.len()) {
            let mut best = None;
            for &(photo, twice) in free.iter().filter(|(photo, _)| !group.has(*photo)) {
                let score = self.score.of_sheet(sheet, group.with(photo)) - twice;
                if best.is_none_or(|(_, most)| score > most) {
                    best = Some((photo, score));
                }
            }
            if let Some((photo, _)) = best {
                group = group.with(photo);
                groups.push(group);
            }
        }
        groups
    }

    /// The best photo for the cover that stands on no sheet of `year`, nor its
    /// moment if there is another one.
    fn free_cover(&self, year: &Year) -> Option<usize> {
        let sheets = Year {
            cover: None,
            ..*year
        };
        let mut best = None;
        for photo in 0..self.supply.photos.len() {
            let mut worth = self.score.of_cover(photo);
            if sheets.shows_moment_of(photo, self.supply) {
                worth -= TWICE;
            }
            if best.is_none_or(|(_, most)| worth > most) && year.on_sheet(photo).is_none() {
                best = Some((photo, worth));
            }
        }
        best.map(|(photo, _)| photo)
    }
}
