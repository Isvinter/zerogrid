//! What the user says of persons, and what the page sees of it.

use std::collections::HashMap;
use std::fs;

use core_app::App;
use core_storage::Scope;
use face_prints::{DIM, Print};
use photo_library::{NewFace, Verdict};
use serde_json::{Value, json};

use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{KIM, PASSWORD, Place, code, json_of};
use crate::faces::tests::{MINE, Setup};
use crate::faces::who_tests::{ALEX_OF, new_face};

mod said;
mod scale;
mod seen;

/// An invented print: `part` of somebody, and for the rest like nobody else.
pub(in crate::faces) fn like(somebody: usize, part: f32, own: usize) -> Print {
    let mut numbers = [0_i16; DIM];
    numbers[somebody] = (part * 32767.0) as i16;
    numbers[256 + own] = ((1.0 - part * part).sqrt() * 32767.0) as i16;
    Print::from_bytes(&numbers.map(i16::to_le_bytes).concat()).unwrap()
}

/// So alike to each other that a name holds for all of them.
fn same(somebody: usize, own: usize) -> NewFace {
    NewFace {
        print: like(somebody, 0.8, own),
        picture: b"picture".to_vec(),
        ..new_face(1, 0.1)
    }
}

/// So alike to those of [`same`] that it is asked about.
fn maybe(somebody: usize, own: usize) -> NewFace {
    NewFace {
        print: like(somebody, 0.32, own),
        ..same(somebody, own)
    }
}

impl Setup {
    fn photos(&self) -> &Photos {
        &self.place.photos
    }

    fn overview(&self) -> Value {
        let seen = self.photos().people(&self.place.app, &self.accounts);
        json_of(seen.unwrap())
    }

    fn on(&self, id: Uuid, tour: bool) -> CommandResult<Value> {
        let photos = self.photos();
        let on = photos.people_on(&self.place.app, &self.accounts, id, tour);
        on.map(json_of)
    }

    fn content_of(&self, media: Uuid) -> [u8; 32] {
        let owner = owner_of(self.scope()).unwrap();
        let print = self.library().tour_print(owner, media).unwrap();
        print.unwrap().print
    }

    /// A tour photo with these faces, each at its own place.
    fn with_faces(&self, photo: u8, faces: &[NewFace]) -> (Uuid, Vec<Uuid>) {
        let media = self.in_tour(photo);
        (media, self.found_on(&self.content_of(media), faces))
    }

    fn found_on(&self, content: &[u8; 32], faces: &[NewFace]) -> Vec<Uuid> {
        let placed = faces.iter().zip(0u8..).map(|(face, n)| NewFace {
            area: [f32::from(n) / 10.0, 0.2, 0.1, 0.1],
            ..face.clone()
        });
        let placed: Vec<NewFace> = placed.collect();
        let owner = owner_of(self.scope()).unwrap();
        self.library()
            .put_faces(owner, content, crate::faces::VERSION, &placed)
            .unwrap()
    }

    /// Tour photos of these numbers, with one face each that is the same person.
    fn photos_of(&self, somebody: usize, photos: &[u8]) -> Vec<Uuid> {
        let one = |photo: &u8| {
            self.with_faces(*photo, &[same(somebody, (*photo).into())])
                .1[0]
        };
        photos.iter().map(one).collect()
    }

    fn say(
        &self,
        whom: Whom,
        faces: &[Uuid],
        others: &[Uuid],
        instead_of: Option<Uuid>,
    ) -> CommandResult<Uuid> {
        let answer = Answer {
            whom,
            faces,
            others,
            instead_of,
        };
        let said = self.photos().answer(&self.accounts, &answer);
        // As the commands do.
        self.lay_over();
        said
    }

    fn name(&self, faces: &[Uuid], others: &[Uuid], name: &str) -> Uuid {
        self.say(Whom::Named(name), faces, others, None).unwrap()
    }

    fn take_back(&self) -> CommandResult<()> {
        let taken = self.photos().take_back(&self.accounts);
        self.lay_over();
        taken
    }

    fn said(&self) -> HashMap<Uuid, Vec<Verdict>> {
        let owner = owner_of(self.scope()).unwrap();
        self.library().verdicts(owner).unwrap()
    }

    fn is_of(&self, face: Uuid) -> Vec<Verdict> {
        self.said().remove(&face).unwrap_or_default()
    }
}
