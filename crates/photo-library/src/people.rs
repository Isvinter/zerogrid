//! Who is who: from the prints of all faces and what the user said of some of
//! them. Nothing is read or stored here. Everything but what the user said is
//! worked out anew each time, so whatever follows from a mistake goes with it.

mod assign;
mod group;
mod said;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use rayon::prelude::*;
use uuid::Uuid;

use crate::{FaceRow, Person, Verdict};

/// From this likeness on two faces are the same picture, in another size or edited.
const COPY: f32 = 0.97;
/// Smaller faces are not asked about, in pixels.
const MIN_WIDTH: u32 = 40;
/// A group with fewer faces is not asked about.
const MIN_GROUP: usize = 3;

/// How alike faces have to be; 1 is the same, about 0 somebody else.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// From here on a face is the person.
    pub sure: f32,
    /// From here on the user is asked.
    pub unsure: f32,
    /// So alike to a confirmed face, a face speaks for the person like that one.
    pub reference: f32,
    /// Two persons nearer to each other than this are not told apart.
    pub close: f32,
    /// From here on faces nobody is known for belong together.
    pub group: f32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            sure: 0.30,
            unsure: 0.22,
            reference: 0.45,
            close: 0.05,
            group: 0.40,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Standing {
    /// The user said so.
    Confirmed,
    Sure,
    /// The user has to be asked. Never for the person without a name.
    Unsure,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Named {
    pub person: Uuid,
    pub standing: Standing,
    /// To what is known of the person; 1 if confirmed.
    pub likeness: f32,
}

/// At least three faces that seem to be one person, nobody knows who.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// In the order of their ids.
    pub faces: Vec<Uuid>,
    /// The largest face, then others as different as possible, at most 12. Of the
    /// same picture in several sizes there is only one.
    pub examples: Vec<Uuid>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct People {
    /// By face. A face that is missing here and in the groups is nobody known.
    pub named: HashMap<Uuid, Named>,
    /// The largest first.
    pub groups: Vec<Group>,
}

/// Says of every face who it is, as far as that can be said, and puts together those
/// that seem to be the same unknown person. The order of what is given makes no
/// difference. Takes seconds for many faces, on the threads of the current rayon pool.
pub fn sort_out(
    faces: &[FaceRow],
    persons: &[Person],
    verdicts: &HashMap<Uuid, Vec<Verdict>>,
    limits: Limits,
) -> People {
    let mut faces: Vec<&FaceRow> = faces.iter().collect();
    // Later faces have later ids, so while faces are still searched, what was worked
    // out from the earlier ones stays much the same.
    faces.sort_unstable_by_key(|face| face.id);
    let named = assign::assign(&faces, persons, verdicts, &limits);
    faces.retain(|face| face.width_px >= MIN_WIDTH && !named.contains_key(&face.id));
    let groups = group::groups(&faces, limits.group);
    People { named, groups }
}

/// How alike each of `rows` is to all of `others`, in their order, and what `look`
/// makes of that.
fn compare<T: Send>(
    rows: &[&FaceRow],
    others: &[&FaceRow],
    look: impl Fn(&FaceRow, &[f32]) -> T + Sync,
) -> Vec<T> {
    /// So many prints of each side stay in the cache of a core.
    const TILE: usize = 64;
    let parts = rows.par_chunks(TILE / 4).map(|rows| {
        let mut likes = vec![0.0; rows.len() * others.len()];
        for (tile, others_here) in others.chunks(TILE).enumerate() {
            for (at, row) in rows.iter().enumerate() {
                let likes = &mut likes[at * others.len() + tile * TILE..];
                for (like, other) in likes.iter_mut().zip(others_here) {
                    *like = row.print.likeness(&other.print);
                }
            }
        }
        let each = rows.iter().enumerate().map(|(at, row)| {
            let start = at * others.len();
            look(row, &likes[start..start + others.len()])
        });
        each.collect::<Vec<T>>()
    });
    parts.collect::<Vec<_>>().into_iter().flatten().collect()
}

/// The three most alike pictures. Copies, which have the same `picture`, are one.
#[derive(Default)]
struct Nearest {
    /// The most alike first.
    found: Vec<(f32, usize)>,
}

impl Nearest {
    const MOST: usize = 3;

    fn add(&mut self, likeness: f32, picture: usize) {
        let same = self.found.iter().position(|(_, known)| *known == picture);
        match same {
            Some(at) if self.found[at].0 >= likeness => return,
            Some(at) => drop(self.found.remove(at)),
            None => {}
        }
        let at = self.found.partition_point(|(known, _)| *known >= likeness);
        if at < Self::MOST {
            self.found.insert(at, (likeness, picture));
            self.found.truncate(Self::MOST);
        }
    }

    fn is_full(&self) -> bool {
        self.found.len() == Self::MOST
    }

    /// `None` without any.
    fn mean(&self) -> Option<f32> {
        let sum: f32 = self.found.iter().map(|(likeness, _)| likeness).sum();
        (!self.found.is_empty()).then_some(sum / self.found.len() as f32)
    }
}
