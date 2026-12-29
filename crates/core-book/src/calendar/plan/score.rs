//! How good a whole plan is.
//!
//! All numbers are in the unit of what [`arrange`] lets a sheet cost. A cut face
//! there costs 70: more than each number here but those for an empty sheet and
//! for no cover, though several together can outweigh it.

use std::collections::HashMap;

use super::supply::{Photo, Supply};
use crate::calendar::{Cut, Shot, arrange, cover_field, fields, frame};
use crate::picture::{MM_PER_INCH, pixels_per_mm};

// Rules rather than weights.
const EMPTY: f32 = 1000.0;
/// More for a sheet that has photos of its own month: they are not lent, neither
/// for the cuts of two neighbours nor for all else a photo is worth elsewhere.
const EMPTY_AT_HOME: f32 = 200.0;
/// For two sheets in a row with the same cut, or a mirrored one.
const ALIKE: f32 = 30.0;
/// For each sheet with four photos beyond two, and for one in a month without
/// many good photos.
const FOURS: f32 = 30.0;

// Of a sheet.
/// For the mean weight of its photos. By `supply`, a chosen person instead of a
/// view is worth 2.5, the best photo instead of the worst 1.2.
const WORTH: f32 = 4.0;
/// For each year beyond the first on one sheet.
const YEARS: f32 = 1.5;
/// For each two photos of a few minutes on one sheet.
const MOMENT: f32 = 0.8;
/// For a photo from another month, for each month it is away; its weight counts
/// half, so the better photo stays in its own month.
const BORROWED: f32 = 1.0;
/// For each borrowed photo beyond the first: more than `MIX`, less than
/// `ALIKE`.
const BORROWED_MORE: f32 = 6.0;
/// For a photo that comes out coarse in its field, beside what [`arrange`]
/// takes for it: any other of the same persons is better.
const COARSE: f32 = 2.0;
/// Below so many dots per inch a print looks coarse.
const FINE: f32 = 150.0;
/// What a good sheet with four photos gets, as its mean is lower than that of
/// fewer.
const FOUR: f32 = 1.0;
/// Good enough for a sheet with four, and how many of those the month needs.
const GOOD: f32 = 0.5;
const MANY: usize = 8;

// Of the year.
/// For each sheet that one, two or three photos are used too often or too
/// seldom.
const MIX: f32 = 4.0;
/// For each sheet that a chosen person lacks to `SHEETS`.
const PERSON: f32 = 8.0;
const SHEETS: u32 = 3;
/// If one sheet is lacking and the cover has the photo for it. Less than
/// `PERSON`, or a second sheet would be given up for the cover, too.
const ON_COVER: f32 = 7.0;
/// If all sheets of a person are side by side.
const SIDE_BY_SIDE: f32 = 3.0;
/// For each sheet in a row without a person beyond `PAUSE`.
const LONG_PAUSE: f32 = 0.5;
const PAUSE: u32 = 3;
/// The share of these for persons nobody chose: a wish rather than a rule.
const NOT_CHOSEN: f32 = 0.25;
/// What a sheet with nothing but especially good views gets, or its share of
/// that if only measured, and how many do.
const VIEWS: f32 = 1.5;
const VIEW_SHEETS: usize = 3;

// Of the cover.
const NO_COVER: f32 = 200.0;
/// For each of the persons on the photo, however many were chosen: less than
/// what a person loses with the third sheet.
const TOGETHER: f32 = 4.0;
/// For each cut face, as in [`arrange`].
const HARMED: f32 = 70.0;
const TIGHT: f32 = 0.5;
/// For the share of the photo that is cut away.
const LOST: f32 = 2.0;

// What the comments above promise, however the numbers are tuned.
const _: () = assert!(MIX < BORROWED_MORE && BORROWED_MORE < ALIKE);
const _: () = assert!(3.0 * TOGETHER < PERSON + ON_COVER && ON_COVER < PERSON);
const _: () = assert!(EMPTY_AT_HOME > 3.0 * ALIKE);
const _: () = assert!(HARMED > 2.0 * ALIKE && HARMED < NO_COVER && NO_COVER < EMPTY);

/// The photos of a sheet, as places in the supply, in rising order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub(super) struct Group {
    count: usize,
    /// 0 where there is none.
    places: [usize; 4],
}

impl Group {
    pub const MOST: usize = 4;

    pub fn photos(&self) -> &[usize] {
        &self.places[..self.count]
    }

    pub fn has(&self, photo: usize) -> bool {
        self.photos().contains(&photo)
    }

    /// `photo` must not be in it, and there must be room.
    pub fn with(mut self, photo: usize) -> Group {
        self.places[self.count] = photo;
        self.count += 1;
        self.places[..self.count].sort_unstable();
        self
    }

    pub fn without(self, photo: usize) -> Group {
        let left = self.photos().iter().filter(|&&other| other != photo);
        left.fold(Group::default(), |group, &photo| group.with(photo))
    }
}

/// A proposal for the whole calendar.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) struct Year {
    pub sheets: [Group; 12],
    pub cover: Option<usize>,
}

impl Year {
    pub fn has(&self, photo: usize) -> bool {
        self.cover == Some(photo) || self.on_sheet(photo).is_some()
    }

    /// The sheet it stands on.
    pub fn on_sheet(&self, photo: usize) -> Option<usize> {
        self.sheets.iter().position(|sheet| sheet.has(photo))
    }

    pub fn with_sheet(mut self, sheet: usize, group: Group) -> Year {
        self.sheets[sheet] = group;
        self
    }
}

/// The cuts that differ by more than a mirror; those cost the same.
fn cuts(count: usize) -> &'static [Cut] {
    match count {
        2 => &[Cut::Halves, Cut::WideLeft],
        3 => &[Cut::TwoRight, Cut::ThreeTall],
        4 => &[Cut::ThreeRight, Cut::Four],
        // Also the empty field.
        _ => &[Cut::One],
    }
}

/// What the score needs of a sheet, whatever stands on the others.
#[derive(Clone, Copy)]
struct Rated {
    /// Without its cut.
    worth: f32,
    /// What each of its `cuts` costs.
    fits: [f32; 2],
    persons: u64,
    /// See [`Photo::fine_view`]; the least of its photos.
    fine_view: f32,
}

pub(super) struct Score<'a> {
    supply: &'a Supply,
    /// Whether each sheet has enough good photos for four.
    many: [bool; 12],
    /// Whether each sheet has photos of its own month.
    at_home: [bool; 12],
    /// What each photo is worth on the cover.
    covers: Vec<f32>,
    /// The same groups come again and again.
    rated: [HashMap<Group, Rated>; 12],
}

impl<'a> Score<'a> {
    pub fn new(supply: &'a Supply) -> Score<'a> {
        let good = |&&photo: &&usize| supply.photos[photo].quality >= GOOD;
        let photos = supply.photos.iter();
        Score {
            supply,
            many: std::array::from_fn(|sheet| {
                supply.lists[sheet].iter().filter(good).count() >= MANY
            }),
            at_home: std::array::from_fn(|sheet| supply.has_own(sheet)),
            covers: photos.map(cover_worth).collect(),
            rated: Default::default(),
        }
    }

    /// The higher, the better.
    pub fn of(&mut self, year: &Year) -> f32 {
        let sheets: [Rated; 12] = std::array::from_fn(|at| self.rated(at, year.sheets[at]));
        let worth: f32 = sheets.iter().map(|sheet| sheet.worth).sum();
        let cover = year.cover.map_or(-NO_COVER, |photo| self.covers[photo]);
        let mut views = sheets.map(|sheet| sheet.fine_view);
        views.sort_by(|a, b| b.total_cmp(a));
        let views: f32 = views[..VIEW_SHEETS].iter().sum();
        worth + cover + views * VIEWS
            - best_cuts(year, &sheets).1
            - mix_cost(year)
            - self.persons_cost(year.cover, &sheets)
    }

    /// Of one sheet, as if there were no others.
    pub fn of_sheet(&mut self, sheet: usize, group: Group) -> f32 {
        let rated = self.rated(sheet, group);
        let fits = &rated.fits[..cuts(group.count).len()];
        rated.worth - fits.iter().copied().fold(f32::INFINITY, f32::min)
    }

    /// What a photo is worth on the cover.
    pub fn of_cover(&self, photo: usize) -> f32 {
        self.covers[photo]
    }

    /// The cuts that go best with the photos and with each other.
    pub fn cuts(&mut self, year: &Year) -> [Cut; 12] {
        let sheets = std::array::from_fn(|at| self.rated(at, year.sheets[at]));
        best_cuts(year, &sheets).0
    }

    fn rated(&mut self, sheet: usize, group: Group) -> Rated {
        if let Some(&rated) = self.rated[sheet].get(&group) {
            return rated;
        }
        let rated = self.rate(sheet, group);
        self.rated[sheet].insert(group, rated);
        rated
    }

    fn rate(&self, sheet: usize, group: Group) -> Rated {
        if group.count == 0 {
            let at_home = if self.at_home[sheet] {
                EMPTY_AT_HOME
            } else {
                0.0
            };
            return Rated {
                worth: -EMPTY - at_home,
                fits: [0.0; 2],
                persons: 0,
                fine_view: 0.0,
            };
        }
        let photos = || {
            group
                .photos()
                .iter()
                .map(|&photo| &self.supply.photos[photo])
        };
        let month = self.supply.months[sheet];
        let mut worth = 0.0;
        let mut borrowed = 0;
        for photo in photos() {
            let away = (photo.month + 12 - month) % 12;
            let away = away.min(12 - away);
            let share = if away > 0 { 0.5 } else { 1.0 };
            worth += WORTH * share * photo.shot.weight / group.count as f32;
            worth -= BORROWED * away as f32;
            borrowed += usize::from(away > 0);
        }
        worth -= BORROWED_MORE * borrowed.saturating_sub(1) as f32;
        for (at, photo) in photos().enumerate() {
            let before = || photos().take(at);
            if at > 0 && before().all(|other| other.year != photo.year) {
                worth -= YEARS;
            }
            worth -= MOMENT * before().filter(|other| other.same_moment(photo)).count() as f32;
        }
        if group.count == 4 {
            let good = self.many[sheet] && photos().all(|photo| photo.quality >= GOOD);
            worth += if good { FOUR } else { -FOURS };
        }

        let shots: Vec<Shot> = photos().map(|photo| photo.shot.clone()).collect();
        let mut fits = [0.0; 2];
        for (fit, &cut) in fits.iter_mut().zip(cuts(group.count)) {
            let (order, cost) = arrange(&shots, cut);
            let placed = order.into_iter().zip(fields(cut));
            let coarse = placed.filter(|&(photo, field)| {
                let Shot { width, height, .. } = shots[photo];
                pixels_per_mm(width, height, field.w, field.h) * MM_PER_INCH < FINE
            });
            *fit = cost + COARSE * coarse.count() as f32;
        }
        Rated {
            worth,
            fits,
            persons: photos().fold(0, |all, photo| all | photo.persons),
            fine_view: photos().map(|photo| photo.fine_view).fold(1.0, f32::min),
        }
    }

    /// For persons on few sheets, or on sheets close together.
    fn persons_cost(&self, cover: Option<usize>, sheets: &[Rated; 12]) -> f32 {
        let on_cover = cover.map_or(0, |photo| self.supply.photos[photo].persons);
        let cost = |person: usize| {
            let (mut on, mut pause, mut longest, mut runs) = (0_u32, 0_u32, 0_u32, 0_u32);
            for sheet in sheets {
                if sheet.persons >> person & 1 == 1 {
                    runs += u32::from(on == 0 || pause > 0);
                    on += 1;
                    pause = 0;
                } else {
                    pause += 1;
                    longest = pause.max(longest);
                }
            }
            let too_long = longest.saturating_sub(PAUSE);
            let mut cost = PERSON * SHEETS.saturating_sub(on) as f32;
            cost += LONG_PAUSE * too_long as f32;
            if on + 1 == SHEETS && on_cover >> person & 1 == 1 {
                cost += ON_COVER;
            }
            if on > 1 && runs == 1 && too_long > 0 {
                cost += SIDE_BY_SIDE;
            }
            cost
        };
        let all: f32 = (0..self.supply.persons).map(cost).sum();
        if self.supply.chosen {
            all
        } else {
            all * NOT_CHOSEN
        }
    }
}

fn cover_worth(photo: &Photo) -> f32 {
    let framed = frame(
        &photo.shot,
        cover_field(photo.shot.height > photo.shot.width),
    );
    let mut worth = WORTH * photo.shot.weight;
    worth += TOGETHER * photo.persons.count_ones() as f32;
    worth -= HARMED * framed.harmed as f32 + TIGHT * framed.tight as f32;
    worth -= LOST * framed.lost;
    if framed.dpi < FINE {
        worth -= COARSE;
    }
    worth
}

/// For one, two and three photos not being used about equally often. Of twelve
/// sheets each should have three to five.
fn mix_cost(year: &Year) -> f32 {
    let mut used = [0_usize; Group::MOST + 1];
    for sheet in &year.sheets {
        used[sheet.count] += 1;
    }
    let filled = 12 - used[0];
    let (least, most) = (filled / 4, (filled * 5).div_ceil(12));
    let off = |used: usize| least.saturating_sub(used) + used.saturating_sub(most);
    let off: usize = used[1..=3].iter().map(|&used| off(used)).sum();
    MIX * off as f32 + FOURS * used[4].saturating_sub(2) as f32
}

/// The cuts that cost least together, and what they do: from sheet to sheet the
/// best way to each cut is kept.
fn best_cuts(year: &Year, sheets: &[Rated; 12]) -> ([Cut; 12], f32) {
    let mut ways = [([Cut::One; 12], 0.0); 2];
    for (at, sheet) in sheets.iter().enumerate() {
        let before = ways;
        let count = |at: usize| year.sheets[at].count;
        for (which, &cut) in cuts(count(at)).iter().enumerate() {
            let from = match at {
                0 => &before[..1],
                _ => &before[..cuts(count(at - 1)).len()],
            };
            let cost = |way: &([Cut; 12], f32)| {
                let both = at > 0 && count(at) > 0 && count(at - 1) > 0;
                let alike = both && way.0[at - 1].alike(cut);
                way.1 + sheet.fits[which] + if alike { ALIKE } else { 0.0 }
            };
            let mut best = from[0];
            best.1 = cost(&from[0]);
            for way in &from[1..] {
                let cost = cost(way);
                if cost < best.1 {
                    best = (way.0, cost);
                }
            }
            best.0[at] = cut;
            ways[which] = best;
        }
    }
    let last = &ways[..cuts(year.sheets[11].count).len()];
    match last {
        [a, b] if b.1 < a.1 => *b,
        _ => last[0],
    }
}
