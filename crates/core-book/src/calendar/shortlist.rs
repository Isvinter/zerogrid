//! Which of all photos are worth a closer look, by what is known without
//! reading their files.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

use uuid::Uuid;

use crate::describe::Shows;
use crate::when::LocalTime;

/// The most photos listed for a sheet.
const LISTED: usize = 25;
/// The most of one burst: some choice of who looks best.
const OF_BURST: usize = 5;
/// The most of one day while there are others, so that an outing does not take
/// the whole list.
const OF_DAY: usize = 8;
/// The places kept for photos without people, if there are any. Else a month
/// full of people would leave none for the sheets that show a view only.
const WITHOUT_PEOPLE: usize = 4;
/// The most years a list is begun with. A sheet is to show one year, so a few
/// years need several photos each rather than each year one.
const YEARS: usize = 5;
/// If the next months have less than this to spare for an empty one, those two
/// months away are asked, too.
const ENOUGH: usize = 3;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// Nothing is known of the pictures yet, so what is taken this soon after the
/// first of a burst belongs to it.
const BURST_MS: i64 = 3 * 60 * 1000;

/// A photo Base offers; nothing of it was read from its file.
#[derive(Clone, PartialEq)]
pub struct Offer {
    pub id: Uuid,
    pub file: PathBuf,
    /// Midnight, if only the day is known.
    pub taken: LocalTime,
    /// Those Base knows on it.
    pub persons: Vec<Uuid>,
    /// x, y, w, h from 0 to 1, of known persons and of others.
    pub faces: Vec<[f32; 4]>,
    /// How many people a model saw on it.
    pub people: u32,
    pub shows: Option<Shows>,
}

/// Without file and time, which are private, and without who is on it.
impl fmt::Debug for Offer {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Offer")
            .field("id", &self.id)
            .field("persons", &self.persons.len())
            .field("faces", &self.faces.len())
            .field("people", &self.people)
            .field("shows", &self.shows)
            .finish_non_exhaustive()
    }
}

/// The twelve months from `(year, month)` on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub first: (i32, u8),
    /// Who is to be in it; empty: all count the same.
    pub persons: Vec<Uuid>,
}

impl Wanted {
    fn wants(&self, person: &Uuid) -> bool {
        self.persons.is_empty() || self.persons.contains(person)
    }
}

/// Whether more than the day is known of when a photo was taken.
pub(crate) fn has_clock(taken: LocalTime) -> bool {
    taken.0.rem_euclid(DAY_MS) != 0
}

/// Whether what was taken then belongs to the burst that `began` before.
pub(crate) fn same_burst(began: LocalTime, taken: LocalTime) -> bool {
    has_clock(began) && has_clock(taken) && taken.0.saturating_sub(began.0) <= BURST_MS
}

/// The month, from 0 to 11, of each of the twelve sheets.
pub(super) fn months(wanted: &Wanted) -> [usize; 12] {
    std::array::from_fn(|sheet| (usize::from(wanted.first.1) + 11 + sheet) % 12)
}

/// At most 25 for each of the twelve sheets, the best first.
///
/// A sheet has the photos of its month, of all years. Only if there are none it
/// borrows from the months beside it, which keep theirs in their own lists: a
/// photo can be in several.
pub fn shortlist(offers: &[Offer], wanted: &Wanted) -> [Vec<Uuid>; 12] {
    let mut offers: Vec<&Offer> = offers.iter().collect();
    offers.sort_by_key(|offer| (offer.taken, offer.id));
    offers.dedup_by_key(|offer| offer.id);

    let mut persons = HashMap::new();
    let mut year = Year::default();
    for offer in offers {
        let candidate = year.candidate(offer, wanted, &mut persons);
        year.months[usize::from(u8::from(offer.taken.date().month())) - 1].push(candidate);
    }
    months(wanted).map(|month| year.list(month))
}

/// What is offered, by month.
#[derive(Default)]
struct Year {
    /// From January on, each in the order of time.
    months: [Vec<Candidate>; 12],
    /// The last day and the last burst, and when they began.
    day: Option<(usize, LocalTime)>,
    burst: Option<(usize, LocalTime)>,
}

struct Candidate {
    id: Uuid,
    class: Class,
    year: i32,
    /// Days and bursts are numbered in the order of time.
    day: usize,
    burst: usize,
    /// Those that count in its class, by number.
    persons: Vec<usize>,
    /// How much it is worth without persons that count.
    plain: f32,
}

/// In which order photos come into a list.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Class {
    Wanted,
    Known,
    People,
    Rest,
}

impl Class {
    pub(super) fn of(offer: &Offer, wanted: &Wanted) -> Class {
        let is_wanted = |person: &Uuid| wanted.wants(person);
        if offer.persons.iter().any(is_wanted) {
            Class::Wanted
        } else if !offer.persons.is_empty() {
            Class::Known
        } else if shows_people(offer) {
            Class::People
        } else {
            Class::Rest
        }
    }
}

const WITH_PEOPLE: [Class; 3] = [Class::Wanted, Class::Known, Class::People];

/// What may still come into a list.
struct Limits {
    class: Class,
    years: usize,
    of_day: usize,
}

impl Year {
    /// The next photo in the order of time. `numbers` are those of the persons.
    fn candidate(
        &mut self,
        offer: &Offer,
        wanted: &Wanted,
        numbers: &mut HashMap<Uuid, usize>,
    ) -> Candidate {
        let day_of = |taken: LocalTime| taken.0.div_euclid(DAY_MS);
        let day = numbered(&mut self.day, offer.taken, |began| {
            day_of(began) == day_of(offer.taken)
        });
        let burst = numbered(&mut self.burst, offer.taken, |began| {
            same_burst(began, offer.taken)
        });
        let class = Class::of(offer, wanted);
        let counting = offer.persons.iter();
        let counting = counting.filter(|person| class != Class::Wanted || wanted.wants(person));
        let mut persons: Vec<usize> = counting
            .map(|&person| {
                let next = numbers.len();
                *numbers.entry(person).or_insert(next)
            })
            .collect();
        persons.sort_unstable();
        persons.dedup();
        Candidate {
            id: offer.id,
            class,
            year: offer.taken.date().year(),
            day,
            burst,
            persons,
            plain: match offer.shows {
                Some(Shows::Landscape | Shows::Building | Shows::People) => 1.0,
                None => 0.7,
                Some(Shows::Lodging | Shows::Detail) => 0.4,
                Some(Shows::Other) => 0.2,
            },
        }
    }

    /// For the sheet of `month`.
    fn list(&self, month: usize) -> Vec<Uuid> {
        let mut list = List::default();
        let own: Vec<&Candidate> = self.months[month].iter().collect();
        if !own.is_empty() {
            list.fill(&own);
            return list.chosen;
        }
        for away in [1, 2] {
            let beside = [(month + 12 - away) % 12, (month + away) % 12];
            let photos: Vec<&Candidate> = beside
                .iter()
                .flat_map(|&month| &self.months[month])
                .collect();
            list.fill(&photos);
            // The months keep at least one each; a burst is as good as one.
            let to_spare = beside.map(|month| bursts(&self.months[month]).saturating_sub(1));
            if to_spare.iter().sum::<usize>() >= ENOUGH {
                break;
            }
        }
        list.chosen
    }
}

/// The `last` day or burst with its number, or a new one if that does not go on.
fn numbered(
    last: &mut Option<(usize, LocalTime)>,
    taken: LocalTime,
    goes_on: impl Fn(LocalTime) -> bool,
) -> usize {
    let (number, began) = match *last {
        Some((number, began)) if goes_on(began) => (number, began),
        Some((number, _)) => (number + 1, taken),
        None => (0, taken),
    };
    *last = Some((number, began));
    number
}

/// How many there are in the photos of a month, which are in the order of time.
fn bursts(photos: &[Candidate]) -> usize {
    photos.chunk_by(|a, b| a.burst == b.burst).count()
}

/// Whether there is somebody on it, known or not.
pub fn shows_people(offer: &Offer) -> bool {
    offer.people > 0
        || !offer.persons.is_empty()
        || !offer.faces.is_empty()
        || offer.shows == Some(Shows::People)
}

/// What was chosen, and how often it has each person, day and burst.
#[derive(Default)]
struct List {
    chosen: Vec<Uuid>,
    persons: Counts,
    days: Counts,
    bursts: Counts,
    years: Vec<i32>,
    without_people: usize,
}

/// By number. No map: it is asked for each photo each time one is chosen.
#[derive(Default)]
struct Counts(Vec<usize>);

impl Counts {
    fn of(&self, number: usize) -> usize {
        self.0.get(number).copied().unwrap_or(0)
    }

    fn add(&mut self, number: usize) {
        if self.0.len() <= number {
            self.0.resize(number + 1, 0);
        }
        self.0[number] += 1;
    }
}

impl List {
    /// Goes on with the best of `photos` until the list is full: class by class,
    /// but for the places kept for the last one. The limit for a day falls last,
    /// so that other days come before more of the same one, whatever they show.
    fn fill(&mut self, photos: &[&Candidate]) {
        let kept = WITHOUT_PEOPLE.saturating_sub(self.without_people);
        self.take(photos, &WITH_PEOPLE, OF_DAY, LISTED - kept);
        let most = LISTED.min(self.chosen.len() + kept);
        self.take(photos, &[Class::Rest], OF_DAY, most);
        self.take(photos, &[Class::Rest], usize::MAX, most);
        for of_day in [OF_DAY, usize::MAX] {
            self.take(photos, &WITH_PEOPLE, of_day, LISTED);
            self.take(photos, &[Class::Rest], of_day, LISTED);
        }
    }

    /// Takes from one class after the other, at first of a few years only, until
    /// the list has `most`.
    fn take(&mut self, photos: &[&Candidate], classes: &[Class], of_day: usize, most: usize) {
        for &class in classes {
            for years in [YEARS, usize::MAX] {
                let limits = Limits {
                    class,
                    years,
                    of_day,
                };
                while self.chosen.len() < most
                    && let Some(next) = self.next(photos, &limits)
                {
                    self.add(next);
                }
            }
        }
    }

    /// The photo that adds most, of equal ones that with the lowest id.
    fn next<'a>(&self, photos: &[&'a Candidate], limits: &Limits) -> Option<&'a Candidate> {
        let mut best: Option<(&Candidate, f32)> = None;
        let of_class = photos.iter().filter(|photo| photo.class == limits.class);
        for &photo in of_class {
            let Some(gain) = self.gain(photo, limits) else {
                continue;
            };
            let better = |(than, most): (&Candidate, f32)| {
                gain > most || (gain == most && photo.id < than.id)
            };
            if best.is_none_or(better) {
                best = Some((photo, gain));
            }
        }
        best.map(|(photo, _)| photo)
    }

    /// Persons the list has little of count most, so a photo of several goes
    /// first and nobody is left out; days and bursts it has count against it.
    fn gain(&self, photo: &Candidate, limits: &Limits) -> Option<f32> {
        let (day, burst) = (self.days.of(photo.day), self.bursts.of(photo.burst));
        let new_year = !self.years.contains(&photo.year);
        if day >= limits.of_day
            || burst >= OF_BURST
            || (new_year && self.years.len() >= limits.years)
            || self.chosen.contains(&photo.id)
        {
            return None;
        }
        let persons = photo.persons.iter();
        let gain = match photo.persons.is_empty() {
            true => photo.plain,
            false => persons
                .map(|&p| 1.0 / (1 + self.persons.of(p)) as f32)
                .sum(),
        };
        Some(gain / ((1 + day) * (1 + burst)) as f32)
    }

    fn add(&mut self, photo: &Candidate) {
        self.chosen.push(photo.id);
        for &person in &photo.persons {
            self.persons.add(person);
        }
        self.days.add(photo.day);
        self.bursts.add(photo.burst);
        self.without_people += usize::from(photo.class == Class::Rest);
        if !self.years.contains(&photo.year) {
            self.years.push(photo.year);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
