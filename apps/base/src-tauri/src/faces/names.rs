//! The names that stand at a photo and find it: of persons the user confirmed or Base
//! is sure of. Neither of those it has to ask about, nor of whoever does not matter.

use std::collections::HashMap;

use photo_library::Standing;
use uuid::Uuid;

use super::Who;

/// A person with a name. Without `Debug`: it is private.
pub struct Known {
    pub id: Uuid,
    pub name: String,
}

/// Who is on which photo. Without `Debug`, too.
#[derive(Default)]
pub struct Names {
    /// In the order of their names.
    persons: Vec<Known>,
    /// Their places in `persons`, in order and each once, by the content of the photo.
    on: HashMap<[u8; 32], Vec<usize>>,
}

impl AsRef<str> for Known {
    fn as_ref(&self) -> &str {
        &self.name
    }
}

/// What names are sorted by, as in a dictionary: "Ömer" comes before "Zoe".
pub(super) fn in_order(name: &str) -> (String, String) {
    (core_search::normalize(name), name.to_lowercase())
}

impl Names {
    pub(super) fn of(who: &Who) -> Names {
        let persons = who.persons.iter().filter_map(|person| {
            let name = person.name.clone()?;
            Some(Known {
                id: person.id,
                name,
            })
        });
        let mut persons: Vec<Known> = persons.collect();
        persons.sort_by_cached_key(|person| (in_order(&person.name), person.id));
        let places: HashMap<Uuid, usize> = persons
            .iter()
            .enumerate()
            .map(|(at, person)| (person.id, at))
            .collect();
        let mut on: HashMap<[u8; 32], Vec<usize>> = HashMap::new();
        for (face, named) in &who.people.named {
            if named.standing == Standing::Unsure {
                continue;
            }
            let place = places.get(&named.person);
            if let Some((face, place)) = who.faces.get(face).zip(place) {
                on.entry(face.photo).or_default().push(*place);
            }
        }
        for places in on.values_mut() {
            places.sort_unstable();
            places.dedup();
        }
        Names { persons, on }
    }

    /// Nobody is on any photo, as far as is known.
    pub fn is_empty(&self) -> bool {
        self.on.is_empty()
    }

    /// Who is on a photo with this content, in the order of their names.
    pub fn on(&self, photo: &[u8; 32]) -> impl Iterator<Item = &Known> {
        let places = self.on.get(photo).into_iter().flatten();
        places.filter_map(|place| self.persons.get(*place))
    }
}
