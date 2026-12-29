//! Faces with invented prints. First what the tests share.

mod assign;
mod groups;
mod ignored;
mod said;
mod scale;

use std::collections::HashMap;

use face_prints::{DIM, Print};
use uuid::Uuid;

use super::*;
use Standing::{Confirmed, Sure, Unsure};
use Verdict::{Is, IsNot};

/// Up to here directions that faces share; from here on each has one of its own.
const SHARED: usize = 24;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn print_of(values: &[f32]) -> Print {
    let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    let number = |v: &f32| ((v / length * 32767.0).round() as i16).to_le_bytes();
    let bytes: Vec<u8> = values.iter().flat_map(number).collect();
    Print::from_bytes(&bytes).unwrap()
}

/// Always the same numbers, from -1 to 1.
pub struct Dice(pub u64);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1 << 23) as f32 - 1.0
    }

    fn below(&mut self, end: usize) -> usize {
        self.roll();
        (self.0 >> 20) as usize % end
    }

    /// A direction that has nothing to do with others.
    pub fn direction(&mut self) -> Vec<f32> {
        let values: Vec<f32> = (0..DIM).map(|_| self.roll()).collect();
        let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
        values.iter().map(|v| v / length).collect()
    }

    /// Alike to `centre` by about `likeness`.
    pub fn near(&mut self, centre: &[f32], likeness: f32) -> Print {
        let rest = (1.0 - likeness * likeness).sqrt();
        let own = self.direction();
        let values: Vec<f32> = centre
            .iter()
            .zip(own)
            .map(|(c, own)| likeness * c + rest * own)
            .collect();
        print_of(&values)
    }
}

pub fn row(id: usize, photo: usize, print: Print) -> FaceRow {
    let mut content = [0; 32];
    content[..8].copy_from_slice(&photo.to_le_bytes());
    FaceRow {
        id: Uuid::from_u128(id as u128 + 1),
        photo: content,
        area: [0.1; 4],
        width_px: 80,
        score: 0.9,
        print,
        taken_ms: None,
    }
}

const EMMA: Uuid = Uuid::from_u128(1001);
const OMA: Uuid = Uuid::from_u128(1002);
const OPA: Uuid = Uuid::from_u128(1003);
const IGNORED: Uuid = Uuid::from_u128(1000);

fn everybody() -> Vec<Person> {
    let person = |id, name: Option<&str>| Person {
        id,
        name: name.map(str::to_owned),
    };
    vec![
        person(EMMA, Some("Emma")),
        person(OMA, Some("Oma")),
        person(OPA, Some("Opa")),
        person(IGNORED, None),
    ]
}

struct Scene {
    faces: Vec<FaceRow>,
    persons: Vec<Person>,
    verdicts: HashMap<Uuid, Vec<Verdict>>,
}

impl Scene {
    fn new() -> Scene {
        Scene {
            faces: Vec::new(),
            persons: everybody(),
            verdicts: HashMap::new(),
        }
    }

    /// A face on a photo of its own. `parts`: how alike it is to shared directions,
    /// so the likeness of two faces is the sum of the products of their parts.
    fn face(&mut self, parts: &[(usize, f32)]) -> Uuid {
        let id = self.faces.len();
        self.face_on(10_000 + id, parts)
    }

    fn face_on(&mut self, photo: usize, parts: &[(usize, f32)]) -> Uuid {
        let id = self.faces.len();
        let mut values = [0.0; DIM];
        for (direction, part) in parts {
            assert!(*direction < SHARED);
            values[*direction] = *part;
        }
        let rest = 1.0 - values.iter().map(|v| v * v).sum::<f32>();
        assert!(rest > -1e-4);
        values[SHARED + id] = rest.max(0.0).sqrt();
        self.faces.push(row(id, photo, print_of(&values)));
        self.faces[id].id
    }

    /// Confirmed faces of the person, each one of these directions.
    fn known(&mut self, person: Uuid, directions: impl IntoIterator<Item = usize>) -> Vec<Uuid> {
        let known = directions.into_iter().map(|direction| {
            let face = self.face(&[(direction, 1.0)]);
            self.say(face, Is(person));
            face
        });
        known.collect()
    }

    fn say(&mut self, face: Uuid, verdict: Verdict) {
        self.verdicts.entry(face).or_default().push(verdict);
    }

    fn row(&mut self, face: Uuid) -> &mut FaceRow {
        self.faces.iter_mut().find(|row| row.id == face).unwrap()
    }

    fn sort_out(&self) -> People {
        sort_out(
            &self.faces,
            &self.persons,
            &self.verdicts,
            Limits::default(),
        )
    }

    /// Who this face is, and how sure that is.
    fn who(&self, face: Uuid) -> Option<(Uuid, Standing)> {
        who(&self.sort_out(), face)
    }
}

fn who(people: &People, face: Uuid) -> Option<(Uuid, Standing)> {
    let named = people.named.get(&face)?;
    Some((named.person, named.standing))
}
