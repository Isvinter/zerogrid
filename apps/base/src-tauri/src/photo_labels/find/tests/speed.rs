//! How long searches in the tours take.

use std::time::Instant;

use core_app::MediaInput;
use core_storage::{MediaKind, MediaSource};
use photo_library::{Answer, Whom};

use super::*;
use crate::faces::tests::lay_over;
use crate::library::find::tests::people::face_of;

const TOURS: usize = 100;
const PHOTOS: usize = 50;

/// Prints how long searches take among 5.000 photos of 100 tours, half of them
/// without a label, with Emma on every fourth:
/// `cargo test --release -p zerogrid-base thousands_of_tour -- --ignored --nocapture`.
#[test]
#[ignore = "takes a while; for the release build"]
fn thousands_of_tour_photos_are_searched_in_a_moment() {
    let s = Setup::new();
    let app = &s.place.app;
    let mut photos = Vec::new();
    let mut tours = Vec::new();
    for tour in 0..TOURS {
        let gpx = GPX.replace("2027-", &format!("{}-", 1900 + tour));
        let id = app.import_gpx(&gpx, None).unwrap()[0].id;
        tours.push(id);
        for photo in 0..PHOTOS {
            let file = format!("media/{}.jpg", Uuid::now_v7());
            let content = format!("{tour} {photo}");
            std::fs::write(s.place.dir.join(&file), content).unwrap();
            let input = MediaInput {
                kind: MediaKind::Photo,
                source: MediaSource::Library,
                file: Some(file),
                text: None,
                time_ms: Some(photo as i64),
                lat: None,
                lon: None,
            };
            let media = app.add_track_media(id, None, input).unwrap().record.id;
            if photo % 2 == 0 {
                set(app, media, &["Schnee", "Berg", "Gipfelkreuz", "Skitour"], 0);
            }
            photos.push(media);
        }
    }
    let library = s.place.photos.library().unwrap();
    library.set_faces_on(None, true).unwrap();
    s.hand_over();
    let prints = library.tour_prints(None).unwrap();
    // Of eight photos in a row one with a label and one without.
    let faces = photos.iter().enumerate().filter(|(n, _)| n % 8 < 2);
    let faces: Vec<Uuid> = faces
        .map(|(_, photo)| {
            let found = library.put_faces(None, &prints[photo].print, 1, &[face_of(1, 1.0)]);
            found.unwrap()[0]
        })
        .collect();
    let everywhere = || Within::All;
    let one = || Within::Tours(vec![tours[7]]);
    let search = |who: &str| {
        for (text, shows) in [
            ("emma", None),
            ("schnee", None),
            ("emma schnee", None),
            ("", Some("landscape")),
        ] {
            for (place, within) in [("all", everywhere()), ("one tour", one())] {
                let began = Instant::now();
                let found = find(app, &s.place.photos, text, shows, &within).unwrap();
                let took = began.elapsed();
                let (hits, open) = (found.found.len(), found.unlabelled);
                println!("{who}: {text:?} {shows:?} in {place}: {took:.1?}; {hits}, {open} open");
            }
        }
    };
    search("nobody known");
    let answer = Answer {
        whom: Whom::Named("Emma"),
        faces: &faces,
        others: &[],
        instead_of: None,
    };
    library.answer(None, &answer).ok().unwrap();
    lay_over(&s.place, &s.accounts);
    // Puts the names together.
    s.place.photos.faces.who(None).unwrap().names();
    search("Emma known");
}
