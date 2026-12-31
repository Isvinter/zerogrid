//! Who is on which photo, as Base says it: persons with a name that the user confirmed
//! or that are sure. Worked out anew, which takes seconds for many faces.

use std::collections::HashMap;

use core_app::TourPhotos;
use core_book::LocalTime;
use photo_library::{FaceRow, Library, LibraryError, Limits, Owner, Standing, sort_out};
use uuid::Uuid;

/// By the content of a photo. Without `Debug`: it is private.
#[derive(Default)]
pub struct People {
    /// In the order of their ids, each once.
    persons: HashMap<[u8; 32], Vec<Uuid>>,
    /// The largest first.
    faces: HashMap<[u8; 32], Vec<[f32; 4]>>,
}

impl People {
    pub fn read(
        library: &Library,
        owner: Owner,
        of_tours: &TourPhotos,
        zone: &dyn Fn(i64) -> i32,
    ) -> Result<People, LibraryError> {
        let mut faces = library.faces(owner)?;
        if faces.is_empty() {
            return Ok(People::default());
        }
        give_times(&mut faces, library, owner, of_tours, zone)?;
        let persons = library.persons(owner)?;
        let known = sort_out(
            &faces,
            &persons,
            &library.verdicts(owner)?,
            Limits::default(),
        );
        // The one without a name are all those who do not matter.
        let named = persons.iter().filter(|person| person.name.is_some());
        let named: Vec<Uuid> = named.map(|person| person.id).collect();

        // Always in the same order: the same photos are to make the same book.
        let size = |face: &FaceRow| face.area[2] * face.area[3];
        faces.sort_unstable_by(|a, b| size(b).total_cmp(&size(a)).then(a.id.cmp(&b.id)));
        let mut people = People::default();
        for face in &faces {
            let on = people.faces.entry(face.photo).or_default();
            on.push(face.area);
            let who = known.named.get(&face.id);
            let sure = who.filter(|who| who.standing != Standing::Unsure);
            if let Some(who) = sure.filter(|who| named.contains(&who.person)) {
                let on = people.persons.entry(face.photo).or_default();
                on.push(who.person);
            }
        }
        for persons in people.persons.values_mut() {
            persons.sort_unstable();
            persons.dedup();
        }
        Ok(people)
    }

    pub fn persons(&self, print: &[u8; 32]) -> Vec<Uuid> {
        self.persons.get(print).cloned().unwrap_or_default()
    }

    pub fn faces(&self, print: &[u8; 32]) -> Vec<[f32; 4]> {
        self.faces.get(print).cloned().unwrap_or_default()
    }
}

/// The library does not know when photos of tours were taken; a face looks different
/// after years. Of several with the same content the first time counts.
fn give_times(
    faces: &mut [FaceRow],
    library: &Library,
    owner: Owner,
    of_tours: &TourPhotos,
    zone: &dyn Fn(i64) -> i32,
) -> Result<(), LibraryError> {
    let prints = library.tour_prints(owner)?;
    let mut times: HashMap<[u8; 32], i64> = HashMap::new();
    for (photo, _) in &of_tours.photos {
        if let Some((known, ms)) = prints.get(&photo.media).zip(photo.time_ms) {
            let time = LocalTime::from_utc(ms, zone(ms)).0;
            let first = times.entry(known.print).or_insert(time);
            *first = time.min(*first);
        }
    }
    for face in faces {
        face.taken_ms = face.taken_ms.or(times.get(&face.photo).copied());
    }
    Ok(())
}
