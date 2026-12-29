//! Which face is which person the user named.

mod reference;

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::{COPY, Limits, Named, Nearest, Standing, compare};
use crate::{FaceRow, Person, Verdict};

use reference::{Reference, references};

/// Up to so far apart photos show a face at the same age: 18 months.
const SAME_AGE_MS: u64 = 548 * 24 * 60 * 60 * 1000;

/// The persons and what the user said of the faces.
struct Known<'a> {
    /// Persons are numbered in the order of their ids.
    persons: Vec<&'a Person>,
    verdicts: &'a HashMap<Uuid, Vec<Verdict>>,
    /// Number of the person each confirmed face is.
    confirmed: HashMap<Uuid, usize>,
    /// The photos with a confirmed face of a person. Not of those who do not matter,
    /// for they are many.
    on_photo: HashSet<([u8; 32], usize)>,
}

impl<'a> Known<'a> {
    fn new(
        faces: &[&FaceRow],
        persons: &'a [Person],
        verdicts: &'a HashMap<Uuid, Vec<Verdict>>,
    ) -> Known<'a> {
        let mut persons: Vec<&Person> = persons.iter().collect();
        persons.sort_unstable_by_key(|person| person.id);
        let mut known = Known {
            persons,
            verdicts,
            confirmed: HashMap::new(),
            on_photo: HashSet::new(),
        };
        for face in faces {
            let said = known.said(face).iter().filter_map(|said| match said {
                Verdict::Is(person) => known.number(*person),
                Verdict::IsNot(_) => None,
            });
            if let Some(person) = said.min() {
                known.confirmed.insert(face.id, person);
                if known.matters(person) {
                    known.on_photo.insert((face.photo, person));
                }
            }
        }
        known
    }

    fn said(&self, face: &FaceRow) -> &'a [Verdict] {
        self.verdicts.get(&face.id).map_or(&[], Vec::as_slice)
    }

    fn number(&self, person: Uuid) -> Option<usize> {
        let found = self.persons.binary_search_by_key(&person, |known| known.id);
        found.ok()
    }

    fn matters(&self, person: usize) -> bool {
        self.persons[person].name.is_some()
    }

    /// Whether a face that is not confirmed can be this person.
    fn may_be(&self, face: &FaceRow, person: usize) -> bool {
        let no = Verdict::IsNot(self.persons[person].id);
        !self.said(face).contains(&no) && !self.on_photo.contains(&(face.photo, person))
    }
}

/// A face that may be a person.
struct Guess<'a> {
    face: &'a FaceRow,
    person: usize,
    likeness: f32,
    /// Whether it is alike enough, and no other person nearly as much.
    is_sure: bool,
}

/// `faces`: in the order of their ids.
pub(super) fn assign(
    faces: &[&FaceRow],
    persons: &[Person],
    verdicts: &HashMap<Uuid, Vec<Verdict>>,
    limits: &Limits,
) -> HashMap<Uuid, Named> {
    let known = Known::new(faces, persons, verdicts);
    let open = faces.iter().copied();
    let open: Vec<&FaceRow> = open
        .filter(|face| !known.confirmed.contains_key(&face.id))
        .collect();
    let references = references(faces, &open, &known, limits);
    let guesses = guesses(&open, &references, &known, limits);
    let mut named = one_each(guesses, &known);
    for (face, person) in &known.confirmed {
        let confirmed = Named {
            person: known.persons[*person].id,
            standing: Standing::Confirmed,
            likeness: 1.0,
        };
        named.insert(*face, confirmed);
    }
    named
}

/// How alike a face is to a person, compared with others it may be.
struct Rival {
    person: usize,
    /// As a whole, which decides who it is.
    likeness: f32,
    /// To the most alike reference.
    best: f32,
}

impl Rival {
    /// Whether no other one is nearly as much, or more, by this likeness.
    fn is_clear(&self, all: &[Rival], by: impl Fn(&Rival) -> f32, limits: &Limits) -> bool {
        all.iter()
            .all(|other| other.person == self.person || by(self) - by(other) >= limits.close)
    }
}

/// All persons a face can be, but those that are not even alike enough to be too
/// close to another one. `references`: by the number of the person; `likes`: to all
/// of them.
fn rivals(
    face: &FaceRow,
    references: &[Vec<Reference>],
    mut likes: &[f32],
    known: &Known,
    limits: &Limits,
) -> Vec<Rival> {
    let mut rivals = Vec::new();
    for (person, references) in references.iter().enumerate() {
        let (here, rest) = likes.split_at(references.len());
        likes = rest;
        let best = here.iter().copied().fold(f32::MIN, f32::max);
        let from = match known.matters(person) {
            true => limits.unsure.min(limits.sure - limits.close),
            false => limits.sure,
        };
        if best < from || !known.may_be(face, person) {
            continue;
        }
        let likeness = match known.matters(person) {
            true => likeness(face, references, here),
            // These are many different people, so a single one counts.
            false => Some(best),
        };
        rivals.extend(likeness.map(|likeness| Rival {
            person,
            likeness,
            best,
        }));
    }
    rivals
}

/// `references`: by the number of the person.
fn guesses<'a>(
    open: &[&'a FaceRow],
    references: &[Vec<Reference>],
    known: &Known,
    limits: &Limits,
) -> Vec<Guess<'a>> {
    let all: Vec<&FaceRow> = references.iter().flatten().map(|r| r.face).collect();
    let by_face = compare(open, &all, |face, likes| {
        rivals(face, references, likes, known, limits)
    });
    let mut guesses = Vec::new();
    for (face, rivals) in open.iter().zip(by_face) {
        for rival in &rivals {
            let matters = known.matters(rival.person);
            let sure = match matters {
                true => limits.sure,
                false => limits.reference,
            };
            let is_sure =
                rival.likeness >= sure && rival.is_clear(&rivals, |rival| rival.likeness, limits);
            // Nobody is asked whether somebody does not matter.
            if is_sure || (matters && rival.likeness >= limits.unsure) {
                guesses.push(Guess {
                    face,
                    person: rival.person,
                    likeness: rival.likeness,
                    is_sure,
                });
            }
        }
    }
    guesses
}

/// How alike a face is to a person: the mean of the three most alike references, if
/// there are three of its age only of these. `likes`: to each of them.
fn likeness(face: &FaceRow, references: &[Reference], likes: &[f32]) -> Option<f32> {
    let (mut all, mut same_age) = (Nearest::default(), Nearest::default());
    for (reference, likeness) in references.iter().zip(likes) {
        // It does not speak for itself, nor does a copy of it.
        if !reference.is_confirmed && (reference.face.id == face.id || *likeness >= COPY) {
            continue;
        }
        all.add(*likeness, reference.picture);
        if let (Some(a), Some(b)) = (reference.face.taken_ms, face.taken_ms)
            && a.abs_diff(b) <= SAME_AGE_MS
        {
            same_age.add(*likeness, reference.picture);
        }
    }
    match same_age.is_full() {
        true => same_age.mean(),
        false => all.mean(),
    }
}

/// Gives each face one person, and each person one face of a photo: the most alike
/// ones first. A face whose person is another one gets its next, if there is one.
fn one_each(mut guesses: Vec<Guess>, known: &Known) -> HashMap<Uuid, Named> {
    guesses.sort_unstable_by(|a, b| {
        let by_likeness = b.likeness.total_cmp(&a.likeness);
        by_likeness.then_with(|| (a.person, a.face.id).cmp(&(b.person, b.face.id)))
    });
    let mut named = HashMap::new();
    let mut taken = HashSet::new();
    for guess in guesses {
        if named.contains_key(&guess.face.id)
            || (known.matters(guess.person) && !taken.insert((guess.face.photo, guess.person)))
        {
            continue;
        }
        let standing = match guess.is_sure {
            true => Standing::Sure,
            false => Standing::Unsure,
        };
        let given = Named {
            person: known.persons[guess.person].id,
            standing,
            likeness: guess.likeness,
        };
        named.insert(guess.face.id, given);
    }
    named
}
