//! Faces nobody is known for, put together by who they seem to be.

use std::collections::HashMap;

use uuid::Uuid;

use super::{COPY, Group, MIN_GROUP, Nearest, compare};
use crate::FaceRow;

/// So many faces speak for a group at most.
const MOST_SPEAKERS: usize = 10;
const MOST_EXAMPLES: usize = 12;
/// So many prints are compared with all groups at a time, on all threads.
const BLOCK: usize = 256;

/// `faces`: in the order of their ids.
pub(super) fn groups(faces: &[&FaceRow], limit: f32) -> Vec<Group> {
    let alone = faces.iter().map(|face| Gathering {
        faces: vec![face],
        speakers: vec![face],
    });
    let mut gathered = gather(alone.collect(), true, limit);
    // What came first could not be compared with what came later. The sort is stable.
    gathered.sort_by_key(|gathering| std::cmp::Reverse(gathering.faces.len()));
    let mut gathered = gather(gathered, false, limit);

    gathered.retain(|gathering| gathering.faces.len() >= MIN_GROUP);
    for gathering in &mut gathered {
        gathering.faces.sort_unstable_by_key(|face| face.id);
    }
    gathered.sort_unstable_by(|a, b| {
        let by_size = b.faces.len().cmp(&a.faces.len());
        by_size.then_with(|| a.faces[0].id.cmp(&b.faces[0].id))
    });
    let groups = gathered.iter().map(|gathering| Group {
        faces: gathering.faces.iter().map(|face| face.id).collect(),
        examples: examples(&gathering.faces),
    });
    groups.collect()
}

#[derive(Default)]
struct Gathering<'a> {
    faces: Vec<&'a FaceRow>,
    /// The first of them that are not copies of each other.
    speakers: Vec<&'a FaceRow>,
}

/// Puts each to the most alike of those before it, or leaves it as one of its own.
/// `keeps_single`: also a face that is alone. The second time that is of no use: it
/// was compared with all others that are alone, and none of them is alike.
fn gather(arriving: Vec<Gathering>, keeps_single: bool, limit: f32) -> Vec<Gathering> {
    let mut groups = Groups::default();
    let mut arriving = arriving.into_iter().peekable();
    while arriving.peek().is_some() {
        let (mut block, mut speakers) = (Vec::new(), Vec::new());
        while speakers.len() < BLOCK
            && let Some(next) = arriving.next()
        {
            speakers.extend_from_slice(&next.speakers);
            block.push(next);
        }
        // Most groups are out of the question, which is found out side by side. Those
        // that come up within the block are looked at one by one.
        let known = groups.speakers.len();
        let mut near = compare(&speakers, &groups.speakers, |_, likes| {
            let alike = likes.iter().zip(&groups.of);
            let alike = alike.filter(|(likeness, _)| **likeness >= limit);
            alike.map(|(_, group)| *group).collect::<Vec<usize>>()
        })
        .into_iter();
        for next in block {
            let mut near: Vec<usize> = near.by_ref().take(next.speakers.len()).flatten().collect();
            for (speaker, group) in groups.speakers.iter().zip(&groups.of).skip(known) {
                let mut own = next.speakers.iter();
                if own.any(|own| own.print.likeness(&speaker.print) >= limit) {
                    near.push(*group);
                }
            }
            near.sort_unstable();
            near.dedup();
            let best = groups.best(&next, &near, limit);
            if best.is_some() || keeps_single || next.faces.len() > 1 {
                groups.add(next, best);
            }
        }
    }
    groups.all
}

#[derive(Default)]
struct Groups<'a> {
    all: Vec<Gathering<'a>>,
    /// The speakers of all groups, and the number of the group of each.
    speakers: Vec<&'a FaceRow>,
    of: Vec<usize>,
    /// The faces of each photo, with the number of their group.
    on_photo: HashMap<[u8; 32], Vec<(usize, &'a FaceRow)>>,
}

impl<'a> Groups<'a> {
    /// The group `next` belongs to. `near`: all with a speaker that is alike to one
    /// of `next`, ascending.
    fn best(&self, next: &Gathering, near: &[usize], limit: f32) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for group in near {
            let likeness = likeness(&next.speakers, &self.all[*group].speakers);
            if likeness >= limit
                && best.is_none_or(|(most, _)| likeness > most)
                && !self.has_other_of_a_photo(*group, &next.faces)
            {
                best = Some((likeness, *group));
            }
        }
        best.map(|(_, group)| group)
    }

    /// `group`: `None` for a new one.
    fn add(&mut self, next: Gathering<'a>, group: Option<usize>) {
        let group = group.unwrap_or(self.all.len());
        if group == self.all.len() {
            self.all.push(Gathering::default());
        }
        let into = &mut self.all[group];
        for speaker in next.speakers {
            let mut known = into.speakers.iter();
            if into.speakers.len() < MOST_SPEAKERS
                && known.all(|known| known.print.likeness(&speaker.print) < COPY)
            {
                into.speakers.push(speaker);
                self.speakers.push(speaker);
                self.of.push(group);
            }
        }
        for face in &next.faces {
            let there = self.on_photo.entry(face.photo).or_default();
            there.push((group, face));
        }
        into.faces.extend(next.faces);
    }

    /// Two faces of a photo are two persons, unless they are the same picture.
    fn has_other_of_a_photo(&self, group: usize, faces: &[&FaceRow]) -> bool {
        faces.iter().any(|face| {
            let there = self.on_photo.get(&face.photo).into_iter().flatten();
            let mut there = there.filter(|(of, _)| *of == group);
            there.any(|(_, other)| other.print.likeness(&face.print) < COPY)
        })
    }
}

/// How well those who arrive fit in a group, on average: each by the mean of the
/// three most alike speakers. One that is near to a single one does not get in, so
/// there are no chains.
fn likeness(arriving: &[&FaceRow], speakers: &[&FaceRow]) -> f32 {
    let each = arriving.iter().filter_map(|face| {
        let mut nearest = Nearest::default();
        for (at, speaker) in speakers.iter().enumerate() {
            nearest.add(face.print.likeness(&speaker.print), at);
        }
        nearest.mean()
    });
    each.sum::<f32>() / arriving.len() as f32
}

/// The largest face, then always the one least alike to those chosen.
fn examples(faces: &[&FaceRow]) -> Vec<Uuid> {
    // Each with its likeness to the most alike one chosen. Of equals the larger comes
    // first, then the one found first.
    let mut open: Vec<(f32, &FaceRow)> = faces.iter().map(|face| (-1.0, *face)).collect();
    open.sort_by_key(|(_, face)| std::cmp::Reverse(face.width_px));
    let mut chosen = Vec::new();
    while chosen.len() < MOST_EXAMPLES {
        let least = open
            .iter()
            .enumerate()
            .min_by(|(_, (a, _)), (_, (b, _))| a.total_cmp(b))
            .map(|(at, _)| at);
        let Some(at) = least else { break };
        let (_, example) = open.remove(at);
        chosen.push(example.id);
        open.retain_mut(|(likeness, face)| {
            let new = face.print.likeness(&example.print);
            *likeness = likeness.max(new);
            new < COPY
        });
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Dice, row};
    use super::*;

    #[test]
    fn the_first_ten_different_faces_speak_for_a_group() {
        let mut dice = Dice(3);
        let direction = dice.direction();
        let mut rows: Vec<FaceRow> = (0..14)
            .map(|at| row(at, at, dice.near(&direction, 0.8)))
            .collect();
        // A copy of the first one.
        rows[1].print = rows[0].print.clone();
        let alone = rows.iter().map(|face| Gathering {
            faces: vec![face],
            speakers: vec![face],
        });
        let gathered = gather(alone.collect(), true, 0.4);
        assert_eq!(gathered.len(), 1);
        assert_eq!(gathered[0].faces.len(), 14);
        let speakers = gathered[0].speakers.iter();
        let speakers: Vec<u128> = speakers.map(|face| face.id.as_u128() - 1).collect();
        assert_eq!(speakers, [0, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    }
}
