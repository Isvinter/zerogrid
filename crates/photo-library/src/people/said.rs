//! What the user says shows at once, though a new calculation takes seconds.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::{Group, MIN_GROUP, Named, People, Standing};
use crate::{Person, Verdict};

impl People {
    /// What was calculated, with what the user said since then laid over it: it only
    /// confirms and takes away. Whatever follows for other faces is known after the
    /// next [`sort_out`](super::sort_out).
    ///
    /// A group whose examples were mostly confirmed was asked about and answered, so
    /// it is gone, also the faces the user did not see.
    ///
    /// `faces`: all there are now, with their photos.
    pub fn with(
        &self,
        faces: &HashMap<Uuid, [u8; 32]>,
        persons: &[Person],
        verdicts: &HashMap<Uuid, Vec<Verdict>>,
    ) -> People {
        let matters: HashMap<Uuid, bool> = persons
            .iter()
            .map(|person| (person.id, person.name.is_some()))
            .collect();
        let mut named = HashMap::with_capacity(self.named.len() + verdicts.len());
        let mut on_photo = HashSet::new();
        let mut is_known = HashSet::new();
        for (face, said) in verdicts {
            let Some(photo) = faces.get(face) else {
                continue;
            };
            let is = said.iter().filter_map(|said| match said {
                Verdict::Is(person) if matters.contains_key(person) => Some(*person),
                _ => None,
            });
            let Some(person) = is.min() else { continue };
            is_known.insert(person);
            if matters.get(&person) == Some(&true) {
                on_photo.insert((*photo, person));
            }
            let confirmed = Named {
                person,
                standing: Standing::Confirmed,
                likeness: 1.0,
            };
            named.insert(*face, confirmed);
        }
        let is_confirmed: HashSet<Uuid> = named.keys().copied().collect();
        for (face, guess) in &self.named {
            let Some(photo) = faces.get(face) else {
                continue;
            };
            let no = Verdict::IsNot(guess.person);
            // One that was confirmed and is not any more is taken back, and with the last
            // one of a person all that followed from it.
            if guess.standing != Standing::Confirmed
                && !is_confirmed.contains(face)
                && is_known.contains(&guess.person)
                && !on_photo.contains(&(*photo, guess.person))
                && !verdicts.get(face).is_some_and(|said| said.contains(&no))
            {
                named.insert(*face, *guess);
            }
        }

        let is_open = |face: &Uuid| faces.contains_key(face) && !is_confirmed.contains(face);
        let groups = self.groups.iter().filter_map(|group| {
            let examples = group.examples.iter();
            let answered = examples.filter(|face| is_confirmed.contains(*face)).count();
            if 2 * answered > group.examples.len() {
                return None;
            }
            let still = |faces: &[Uuid]| -> Vec<Uuid> {
                let open = faces.iter().filter(|face| is_open(face));
                open.copied().collect()
            };
            Some(Group {
                faces: still(&group.faces),
                examples: still(&group.examples),
            })
        });
        let mut groups: Vec<Group> = groups
            .filter(|group| group.faces.len() >= MIN_GROUP && !group.examples.is_empty())
            .collect();
        // Stable: those of the same size stay in their order.
        groups.sort_by_key(|group| Reverse(group.faces.len()));
        People { named, groups }
    }
}
