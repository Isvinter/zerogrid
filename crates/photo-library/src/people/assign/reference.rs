//! The faces that speak for a person.

use std::collections::HashMap;

use rayon::prelude::*;

use super::super::{COPY, Limits, compare};
use super::{Known, rivals};
use crate::FaceRow;

/// So many speak for a person at most.
const MOST: usize = 300;
const HALF_YEAR_MS: i64 = 183 * 24 * 60 * 60 * 1000;

pub(super) struct Reference<'a> {
    pub face: &'a FaceRow,
    pub is_confirmed: bool,
    /// The same for copies of the same picture of this person.
    pub picture: usize,
}

/// A face that is alike to a confirmed one of a person.
struct Hit<'a> {
    person: usize,
    likeness: f32,
    face: &'a FaceRow,
}

/// For each person the confirmed faces and those very alike to one of them. For those
/// who do not matter all the confirmed ones and no others: who was seen once must not
/// come back because the user sorted out many.
pub(super) fn references<'a>(
    faces: &[&'a FaceRow],
    open: &[&'a FaceRow],
    known: &Known,
    limits: &Limits,
) -> Vec<Vec<Reference<'a>>> {
    let mut confirmed: Vec<Vec<&FaceRow>> = vec![Vec::new(); known.persons.len()];
    for face in faces {
        if let Some(person) = known.confirmed.get(&face.id) {
            confirmed[*person].push(face);
        }
    }
    let confirmed = confirmed.into_par_iter().enumerate();
    let mut references: Vec<Vec<Reference>> = confirmed
        .map(|(person, confirmed)| {
            let mut references = Vec::new();
            if known.matters(person) {
                let all = confirmed.iter().map(|face| (1.0, *face)).collect();
                add(&mut references, of_all_ages(all, MOST), true);
            } else {
                // The best one counts, so copies make no difference.
                references.extend(confirmed.into_iter().map(|face| Reference {
                    face,
                    is_confirmed: true,
                    picture: 0,
                }));
            }
            references
        })
        .collect();
    let mut hits: Vec<Vec<(f32, &FaceRow)>> = vec![Vec::new(); known.persons.len()];
    for hit in very_sure(open, &references, known, limits) {
        hits[hit.person].push((hit.likeness, hit.face));
    }
    let both = references.par_iter_mut().zip(hits);
    both.filter(|(_, hits)| !hits.is_empty())
        .for_each(|(references, hits)| {
            let room = MOST - references.len();
            add(references, of_all_ages(hits, room), false);
        });
    references
}

/// The faces so alike to a confirmed one of a person that they speak for the person
/// too. They must not be nearly as alike to one of somebody else, nor more alike to
/// somebody else as a whole. Of several on a photo it is only the most alike one.
fn very_sure<'a>(
    open: &[&'a FaceRow],
    confirmed: &[Vec<Reference>],
    known: &Known,
    limits: &Limits,
) -> Vec<Hit<'a>> {
    let all: Vec<&FaceRow> = confirmed.iter().flatten().map(|r| r.face).collect();
    let best = compare(open, &all, |face, likes| {
        let rivals = rivals(face, confirmed, likes, known, limits);
        let hit = rivals.iter().find(|rival| {
            rival.best >= limits.reference
                && rival.is_clear(&rivals, |rival| rival.best, limits)
                && rivals.iter().all(|other| other.likeness <= rival.likeness)
        })?;
        known.matters(hit.person).then_some((hit.best, hit.person))
    });
    let hits = open.iter().zip(best).filter_map(|(face, best)| {
        let (likeness, person) = best?;
        Some(Hit {
            person,
            likeness,
            face,
        })
    });
    let mut hits: Vec<Hit> = hits.collect();
    hits.sort_unstable_by(|a, b| {
        let by_photo = (a.person, a.face.photo).cmp(&(b.person, b.face.photo));
        by_photo
            .then_with(|| b.likeness.total_cmp(&a.likeness))
            .then_with(|| a.face.id.cmp(&b.face.id))
    });
    hits.dedup_by_key(|hit| (hit.person, hit.face.photo));
    hits
}

/// At most so many: of every half year the most alike one, then of every half year
/// the next, and so on. A child has faces of all its ages in it.
fn of_all_ages(mut faces: Vec<(f32, &FaceRow)>, most: usize) -> Vec<&FaceRow> {
    faces.sort_unstable_by(|(a, face_a), (b, face_b)| {
        b.total_cmp(a).then_with(|| face_a.id.cmp(&face_b.id))
    });
    let mut seen: HashMap<Option<i64>, usize> = HashMap::new();
    let mut ranked: Vec<(usize, &FaceRow)> = Vec::new();
    for (_, face) in faces {
        let half_year = face.taken_ms.map(|ms| ms.div_euclid(HALF_YEAR_MS));
        let rank = seen.entry(half_year).or_default();
        ranked.push((*rank, face));
        *rank += 1;
    }
    // Stable: within a rank the most alike stays first.
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.truncate(most);
    ranked.into_iter().map(|(_, face)| face).collect()
}

/// Adds faces to those of a person, and finds out which are the same picture.
fn add<'a>(references: &mut Vec<Reference<'a>>, faces: Vec<&'a FaceRow>, is_confirmed: bool) {
    for face in faces {
        // A picture has the number of its first face.
        let mut firsts = references.iter().enumerate();
        let same = firsts.find(|(at, first)| {
            first.picture == *at && first.face.print.likeness(&face.print) >= COPY
        });
        let picture = same.map_or(references.len(), |(at, _)| at);
        references.push(Reference {
            face,
            is_confirmed,
            picture,
        });
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::super::super::tests::{Dice, row};
    use super::*;
    use crate::{Person, Verdict};

    #[test]
    fn of_many_faces_those_of_all_ages_stay() {
        let mut dice = Dice(1);
        let direction = dice.direction();
        let mut rows: Vec<FaceRow> = (0..60)
            .map(|at| row(at, at, dice.near(&direction, 0.8)))
            .collect();
        // Most are from one half year, few from another, one from no known time.
        for (at, row) in rows.iter_mut().enumerate() {
            row.taken_ms = Some(if at < 50 { 1 } else { 10 * HALF_YEAR_MS });
        }
        rows[59].taken_ms = None;
        let faces = || rows.iter().enumerate();
        // The later ones are more alike.
        let all: Vec<_> = faces().map(|(at, row)| (at as f32, row)).collect();
        let chosen = |most| {
            let chosen = of_all_ages(all.clone(), most).into_iter();
            let mut chosen: Vec<u128> = chosen.map(|face| face.id.as_u128() - 1).collect();
            chosen.sort_unstable();
            chosen
        };
        assert_eq!(chosen(3), [49, 58, 59]);
        assert_eq!(chosen(7), [47, 48, 49, 56, 57, 58, 59]);
        assert_eq!(chosen(100).len(), 60);
    }

    /// How many confirmed ones and hits speak for a person with so many of each.
    fn speak(confirmed: usize, hits: usize) -> (usize, usize) {
        let mut dice = Dice(2);
        let direction = dice.direction();
        let rows: Vec<FaceRow> = (0..confirmed + hits)
            .map(|at| row(at, at, dice.near(&direction, 0.8)))
            .collect();
        let person = Person {
            id: Uuid::from_u128(1001),
            name: Some("Emma".to_owned()),
        };
        // The hits come first.
        let said = rows[hits..].iter();
        let said = said.map(|face| (face.id, vec![Verdict::Is(person.id)]));
        let verdicts = said.collect();
        let faces: Vec<&FaceRow> = rows.iter().collect();
        let persons = [person];
        let known = Known::new(&faces, &persons, &verdicts);
        let references = references(&faces, &faces[..hits], &known, &Limits::default());
        let first = references[0].iter().take_while(|r| r.is_confirmed).count();
        (first, references[0].len() - first)
    }

    #[test]
    fn confirmed_faces_come_first_and_hits_fill_up_to_300() {
        assert_eq!(speak(5, 20), (5, 20));
        assert_eq!(speak(290, 20), (290, 10));
        assert_eq!(speak(310, 20), (300, 0));
    }
}
