//! What there is to choose from, and how much each photo is worth.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use uuid::Uuid;

use super::super::extent::{SIDES, days, good_photos, has_opener, side};
use super::super::home::metres;
use super::super::words::{may_be_same, same_words, seem_same, shows_paper, usable, words_of};
use super::super::{Named, Outline, ReviewInput, ReviewKind, ReviewOrder, ReviewPhoto};
use crate::calendar::{
    Known, Scale, Shot, close, has_clock, has_people, is_view, kept_out, printable, same_time,
};
use crate::select::{score, sharpness};
use crate::when::LocalTime;

/// The mark from which on a photo is good; one below only stands for a day that would
/// be missing.
const GOOD: f32 = 4.0;
/// A photo below this mark is not printed at all, even if its day is missing then: a
/// finger, or nothing but dark.
const HOPELESS: f32 = 3.0;
/// Of those of a chapter that no model judged so many are taken for hopeless, the least
/// sharp ones: one of this number. Of all together it would be those of the softer camera,
/// and with them a whole journey.
const BLURRED: usize = 20;
/// So much further goes the scale of the marks, which begins at 1. A photo no model judged
/// has one by how it was measured among those of its chapter: another camera may be softer
/// as a whole.
const MARKS: f32 = 8.0;

// How much of the weight of a photo is who is on it; the rest is how good it is.
/// Someone chosen comes before everything else.
const CHOSEN: f32 = 0.55;
const FAMILY: f32 = 0.4;
const MIXED: f32 = 0.2;
const OUTDOOR: f32 = 0.1;
/// The part of it for people nobody knows.
const STRANGER: f32 = 0.5;
/// What a detail or a room weighs less than a view.
const ODDS: f32 = 0.1;

/// Photos so near to each other are of one place.
const PLACE_M: f64 = 1_000.0;
const HOURS_MS: u64 = 2 * 60 * 60 * 1000;

pub(super) struct Supply<'a> {
    /// In the order of time, then of their ids; of each series the best only.
    pub photos: Vec<Photo<'a>>,
    /// How many good photos each chapter has, listed or not, by side.
    pub good: Vec<[usize; SIDES]>,
    /// Whether each chapter begins with a page of its own.
    pub begins: Vec<bool>,
}

pub(super) struct Photo<'a> {
    /// With the weight.
    pub shot: Shot,
    /// From 1 to 9.
    pub mark: f32,
    pub taken: LocalTime,
    pub chapter: usize,
    /// The place of its day in the chapter.
    pub day: usize,
    /// See [`side`].
    pub side: usize,
    pub people: bool,
    /// Whether somebody is on it whom the user chose.
    pub chosen: bool,
    /// What the strip below it says.
    strip: Option<&'a str>,
    at: Option<[f64; 2]>,
    /// Whether there is a page, a sign or a map on it: nothing for a large field.
    pub paper: bool,
    words: BTreeSet<String>,
}

impl Photo<'_> {
    pub fn is_good(&self) -> bool {
        self.mark >= GOOD
    }

    pub fn portrait(&self) -> bool {
        self.shot.height > self.shot.width
    }

    /// Whether the two were taken within a few minutes.
    pub fn same_moment(&self, other: &Photo) -> bool {
        self.have_clocks(other) && close(self.taken.0, other.taken.0)
    }

    /// The same for a few hours: what they show may well be of one kind.
    pub fn same_hours(&self, other: &Photo) -> bool {
        self.have_clocks(other) && self.taken.0.abs_diff(other.taken.0) <= HOURS_MS
    }

    /// Whether both seem to show the same, by what a model saw on them.
    pub fn same_words(&self, other: &Photo) -> bool {
        may_be_same(self.taken, other.taken) && same_words(&self.words, &other.words)
    }

    fn have_clocks(&self, other: &Photo) -> bool {
        has_clock(self.taken) && has_clock(other.taken)
    }

    pub fn same_day(&self, other: &Photo) -> bool {
        (self.chapter, self.day) == (other.chapter, other.day)
    }

    /// Whether both have the same name or are close to each other. If nobody knows, those
    /// of one day are.
    pub fn same_place(&self, other: &Photo) -> bool {
        let names = self.strip.zip(other.strip).map(|(a, b)| a == b);
        let near = self.at.zip(other.at).map(|(a, b)| metres(a, b) <= PLACE_M);
        match (names, near) {
            (Some(true), _) | (_, Some(true)) => true,
            (None, None) => self.same_day(other),
            _ => false,
        }
    }
}

impl<'a> Supply<'a> {
    pub fn new(
        known: &[Known],
        lists: &[Vec<Uuid>],
        input: &'a ReviewInput,
        outline: &Outline,
        named: &'a Named,
        order: &ReviewOrder,
    ) -> Supply<'a> {
        let input = input.photos.iter().map(|photo| (photo.offer.id, photo));
        let mut input: HashMap<Uuid, &ReviewPhoto> = input.collect();
        // Where each photo belongs; only what is there and listed counts.
        let mut places = HashMap::new();
        for (at, (chapter, list)) in outline.chapters.iter().zip(lists).enumerate() {
            let listed: HashSet<&Uuid> = list.iter().collect();
            for (number, day) in days(chapter).enumerate() {
                for id in day.photos.iter().filter(|id| listed.contains(id)) {
                    places.entry(*id).or_insert((at, number, side(day)));
                }
            }
        }
        let out = none_for_a_book(known, &input);
        let known: BTreeMap<Uuid, &Known> = known
            .iter()
            .filter(|known| !out.contains(&known.offer.id))
            .filter(|known| known.measured.width > 0 && known.measured.height > 0)
            .filter(|known| places.contains_key(&known.offer.id))
            .filter(|known| {
                input
                    .get(&known.offer.id)
                    .is_some_and(|photo| usable(photo))
            })
            .map(|known| (known.offer.id, known))
            .collect();
        let mut known: Vec<&Known> = known.into_values().collect();
        // They make no pages either.
        let hopeless = hopeless(&known, |known| places[&known.offer.id].0);
        known.retain(|known| !hopeless.contains(&known.offer.id));
        input.retain(|id, _| !hopeless.contains(id) && !out.contains(id));

        let scale = Scale::new(&known);
        let mut sharpnesses = vec![Vec::new(); outline.chapters.len()];
        for known in &known {
            sharpnesses[places[&known.offer.id].0].push(sharpness(&known.measured));
        }
        let photo = |known: &&Known| {
            let (offer, measured) = (&known.offer, &known.measured);
            let (chapter, day, side) = places[&offer.id];
            let quality = scale.quality(known);
            let mark = known.mark.map(|judged| judged.mark);
            let people = has_people(known);
            let chosen = offer.persons.iter().any(|p| order.persons.contains(p));
            Photo {
                shot: Shot {
                    id: offer.id,
                    width: measured.width,
                    height: measured.height,
                    middle: measured.middle,
                    faces: offer.faces.clone(),
                    weight: weight(known, quality, people, chosen, order),
                },
                mark: mark
                    .filter(|mark| mark.is_finite())
                    .unwrap_or_else(|| 1.0 + MARKS * score(measured, &sharpnesses[chapter])),
                taken: offer.taken,
                chapter,
                day,
                side,
                people,
                chosen,
                strip: named.strip.get(&offer.id).map(String::as_str),
                at: input[&offer.id].place,
                paper: shows_paper(input[&offer.id]),
                words: words_of(input[&offer.id]),
            }
        };
        let photos: Vec<Photo> = known.iter().map(photo).collect();
        let begins: Vec<bool> = outline.chapters.iter().map(has_opener).collect();
        let mut photos = one_of_each_series(&known, photos, &begins);
        // The day first: a tour over midnight belongs to the one it began.
        photos.sort_by_key(|photo| (photo.chapter, photo.day, photo.taken, photo.shot.id));
        Supply {
            photos,
            good: outline
                .chapters
                .iter()
                .map(|chapter| good_photos(chapter, &input))
                .collect(),
            begins,
        }
    }

    pub fn of_chapter(&self, chapter: usize) -> impl Iterator<Item = usize> {
        let photos = self.photos.iter().enumerate();
        let photos = photos.filter(move |(_, photo)| photo.chapter == chapter);
        photos.map(|(at, _)| at)
    }

    pub fn id(&self, photo: usize) -> Uuid {
        self.photos[photo].shot.id
    }

    /// The one that weighs more first, of equal ones the earlier.
    pub fn better(&self, a: usize, b: usize) -> Ordering {
        let weight = |photo: usize| self.photos[photo].shot.weight;
        weight(b).total_cmp(&weight(a)).then(a.cmp(&b))
    }
}

/// From 0 to 1.
fn weight(known: &Known, quality: f32, people: bool, chosen: bool, order: &ReviewOrder) -> f32 {
    let (share, who) = if !order.persons.is_empty() {
        (CHOSEN, if chosen { 1.0 } else { 0.0 })
    } else {
        let share = match order.kind {
            ReviewKind::Family => FAMILY,
            ReviewKind::Mixed => MIXED,
            ReviewKind::Outdoor => OUTDOOR,
        };
        let who = match people {
            true if known.offer.persons.is_empty() => STRANGER,
            true => 1.0,
            false => 0.0,
        };
        (share, who)
    };
    let odds = if people || is_view(known) { 0.0 } else { ODDS };
    (share * who + (1.0 - share) * quality.clamp(0.0, 1.0) - odds).max(0.0)
}

/// What is none for a book, with all that shows much the same or has the same words.
pub(in super::super) fn none_for_a_book(
    known: &[Known],
    input: &HashMap<Uuid, &ReviewPhoto>,
) -> HashSet<Uuid> {
    let of = |known: &Known| input.get(&known.offer.id).copied();
    kept_out(known, |a, b| {
        let both = of(a).zip(of(b));
        both.is_some_and(|(a, b)| seem_same(a, b))
    })
}

/// Those too bad to be printed whatever else there is.
fn hopeless(known: &[&Known], chapter: impl Fn(&Known) -> usize) -> HashSet<Uuid> {
    let mark = |known: &Known| known.mark.map(|judged| judged.mark);
    let mark = |known: &Known| mark(known).filter(|mark| mark.is_finite());
    let bad = known
        .iter()
        .filter(|known| mark(known).is_some_and(|mark| mark < HOPELESS));
    let mut hopeless: HashSet<Uuid> = bad.map(|known| known.offer.id).collect();
    let mut others: BTreeMap<usize, Vec<&Known>> = BTreeMap::new();
    for known in known.iter().filter(|known| mark(known).is_none()) {
        others.entry(chapter(known)).or_default().push(known);
    }
    for mut others in others.into_values() {
        others.sort_by(|a, b| {
            let sharp = |known: &Known| sharpness(&known.measured);
            sharp(a)
                .total_cmp(&sharp(b))
                .then(a.offer.id.cmp(&b.offer.id))
        });
        others.truncate(others.len() / BLURRED);
        hopeless.extend(others.iter().map(|known| known.offer.id));
    }
    hopeless
}

/// Leaves out each photo that is much the same as a better one of its series, or has the
/// same words. Better is what can be printed well, then what weighs more. So also no large
/// photo is on a page once more. `photos` are as `known`, in the order of their ids.
///
/// If a chapter that `begins` with a photo has no other one for a page at all, a second one
/// with the same words stays.
fn one_of_each_series<'a>(
    known: &[&Known],
    photos: Vec<Photo<'a>>,
    begins: &[bool],
) -> Vec<Photo<'a>> {
    let alike = |a: usize, b: usize| {
        let alike = known[a].measured.alike(&known[b].measured);
        a == b || alike && same_time(photos[a].taken, photos[b].taken)
    };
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
        let of_series =
            |&better: &usize| alike(photo, better) || photos[photo].same_words(&photos[better]);
        if !stand.iter().any(of_series) {
            stand.push(photo);
        }
    }
    for chapter in (0..begins.len()).filter(|&chapter| begins[chapter]) {
        let of_chapter = |photo: &&usize| photos[**photo].chapter == chapter;
        if stand.iter().filter(of_chapter).count() != 1 {
            continue;
        }
        let mut others = best_first.iter().filter(of_chapter);
        let second = others.find(|&&photo| !stand.iter().any(|&better| alike(photo, better)));
        stand.extend(second);
    }
    let stand: HashSet<usize> = stand.into_iter().collect();
    let photos = photos.into_iter().enumerate();
    let photos = photos.filter(|(at, _)| stand.contains(at));
    photos.map(|(_, photo)| photo).collect()
}
