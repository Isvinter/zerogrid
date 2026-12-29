//! The faces that speak for a person.

use std::collections::HashMap;

use rayon::prelude::*;

use super::super::{COPY, Limits, compare};
use super::Known;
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
    for (person, confirmed) in confirmed.iter_mut().enumerate() {
        if known.matters(person) {
            let all = confirmed.iter().map(|face| (1.0, *face)).collect();
            *confirmed = of_all_ages(all, MOST);
        }
    }
    let mut hits: Vec<Vec<(f32, &FaceRow)>> = vec![Vec::new(); known.persons.len()];
    for hit in very_sure(open, &confirmed, known, limits) {
        hits[hit.person].push((hit.likeness, hit.face));
    }
    let both = confirmed.into_par_iter().zip(hits).enumerate();
    both.map(|(person, (confirmed, hits))| {
        if known.matters(person) {
            let hits = of_all_ages(hits, MOST - confirmed.len());
            return with_pictures(confirmed, hits);
        }
        // The best one counts, so copies make no difference.
        let alone = confirmed.into_iter().map(|face| Reference {
            face,
            is_confirmed: true,
            picture: 0,
        });
        alone.collect()
    })
    .collect()
}

/// The faces so alike to a confirmed one of a person that they speak for the person
/// too. They must not be nearly as alike to somebody else, and of several on a photo
/// it is only the most alike one.
fn very_sure<'a>(
    open: &[&'a FaceRow],
    confirmed: &[Vec<&FaceRow>],
    known: &Known,
    limits: &Limits,
) -> Vec<Hit<'a>> {
    let all: Vec<&FaceRow> = confirmed.iter().flatten().copied().collect();
    let best = compare(open, &all, |face, mut likes| {
        // The two persons it is most alike to.
        let (mut first, mut second) = ((f32::MIN, 0), f32::MIN);
        for (person, confirmed) in confirmed.iter().enumerate() {
            let (here, rest) = likes.split_at(confirmed.len());
            likes = rest;
            let likeness = here.iter().copied().fold(f32::MIN, f32::max);
            if likeness > second && known.may_be(face, person) {
                second = likeness.min(first.0);
                if likeness > first.0 {
                    first = (likeness, person);
                }
            }
        }
        let (likeness, person) = first;
        let is_clear = likeness - second >= limits.close;
        (likeness >= limits.reference && is_clear).then_some((likeness, person))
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

fn with_pictures<'a>(confirmed: Vec<&'a FaceRow>, hits: Vec<&'a FaceRow>) -> Vec<Reference<'a>> {
    let mut pictures: Vec<&FaceRow> = Vec::new();
    let confirmed = confirmed.into_iter().map(|face| (face, true));
    let all = confirmed.chain(hits.into_iter().map(|face| (face, false)));
    all.map(|(face, is_confirmed)| {
        let same = pictures
            .iter()
            .position(|known| known.print.likeness(&face.print) >= COPY);
        let picture = same.unwrap_or_else(|| {
            pictures.push(face);
            pictures.len() - 1
        });
        Reference {
            face,
            is_confirmed,
            picture,
        }
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::{Dice, row};
    use super::*;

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
}
