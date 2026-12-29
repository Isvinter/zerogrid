//! How long the page waits with 60,000 faces on 50,000 photos.

use std::time::Instant;

use core_app::MediaInput;
use core_storage::{MediaKind, MediaSource};
use rusqlite::{Connection, params};

use super::*;

const PHOTOS: usize = 50_000;
const FACES: usize = 60_000;
const OF_TOURS: usize = 500;

struct Dice(u64);

impl Dice {
    /// SplitMix64.
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) >> 33) as usize % end
    }

    /// A direction of length 1.
    fn direction(&mut self) -> Vec<f32> {
        let mut all: Vec<f32> = (0..DIM)
            .map(|_| (0..4).map(|_| self.below(2001) as f32 / 1000.0 - 1.0).sum())
            .collect();
        to_length_1(&mut all);
        all
    }
}

fn to_length_1(all: &mut [f32]) {
    let length = all.iter().map(|x| x * x).sum::<f32>().sqrt();
    all.iter_mut().for_each(|x| *x /= length);
}

fn content(photo: usize) -> [u8; 32] {
    let mut content = [7; 32];
    content[..8].copy_from_slice(
        &(photo as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .to_le_bytes(),
    );
    content
}

/// Folder photos by the thousands, most faces of 30 persons, the others of strangers.
fn crowd() -> Setup {
    let setup = Setup::new();
    let app = &setup.place.app;
    for n in 0..OF_TOURS {
        let file = format!("media/{}.jpg", Uuid::now_v7());
        let path = setup.place.dir.join(&file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("photo {n}")).unwrap();
        let input = MediaInput {
            kind: MediaKind::Photo,
            source: MediaSource::Library,
            file: Some(file),
            text: None,
            time_ms: None,
            lat: None,
            lon: None,
        };
        app.add_track_media(setup.place.tour, None, input).unwrap();
    }
    setup.read_tours();
    setup.folder("a", &[]);
    let folder = setup.library().folders(None).unwrap()[0].id;
    let of_tours = setup.library().tour_prints(None).unwrap();
    let mut contents: Vec<[u8; 32]> = of_tours.values().map(|known| known.print).collect();
    let mut db = Connection::open(setup.place.dir.join("photos.sqlite")).unwrap();
    db.pragma_update(None, "foreign_keys", true).unwrap();
    let tx = db.transaction().unwrap();
    let nobody: &[u8] = &[];
    for n in 0..PHOTOS {
        let id = Uuid::now_v7();
        tx.prepare_cached(
            "INSERT INTO photos (id, owner, print, local_ms, day_only) VALUES (?1, ?2, ?3, ?4, 0)",
        )
        .unwrap()
        .execute(params![id, nobody, content(n), n as i64 * 3_600_000])
        .unwrap();
        let path = format!("2020/IMG_{n:06}.jpg").into_bytes();
        tx.prepare_cached(
            "INSERT INTO files (folder, path, photo, size, mtime_ns, missing)
             VALUES (?1, ?2, ?3, 1, 1, 0)",
        )
        .unwrap()
        .execute(params![folder, path, id])
        .unwrap();
        contents.push(content(n));
    }
    let mut dice = Dice(42);
    let persons: Vec<Vec<f32>> = (0..30).map(|_| dice.direction()).collect();
    let mut faces = vec![Vec::new(); persons.len()];
    for n in 0..FACES {
        let who = dice.below(persons.len() * 6 / 5);
        let noise = dice.direction();
        let mut numbers: Vec<f32> = match persons.get(who) {
            Some(person) => {
                let both = person.iter().zip(&noise);
                both.map(|(a, b)| a * 0.75 + b * 0.6614).collect()
            }
            None => noise,
        };
        // Else it is no print, and the face would not count.
        to_length_1(&mut numbers);
        let id = Uuid::now_v7();
        let bytes: Vec<u8> = numbers
            .iter()
            .flat_map(|x| ((x * 32767.0) as i16).to_le_bytes())
            .collect();
        let photo = contents[n % contents.len()];
        tx.prepare_cached(
            "INSERT INTO faces (id, owner, photo, x, y, w, h, width_px, score, print)
             VALUES (?1, ?2, ?3, 0.1, 0.1, 0.1, 0.1, ?4, 0.9, ?5)",
        )
        .unwrap()
        .execute(params![
            id,
            nobody,
            photo,
            40 + dice.below(400) as i64,
            bytes
        ])
        .unwrap();
        if let Some(of) = faces.get_mut(who) {
            of.push(id);
        }
    }
    tx.commit().unwrap();
    for (n, of) in faces.iter().enumerate().take(25) {
        setup.name(&of[..10], &[], &format!("Person {n}"));
    }
    setup
}

/// `cargo test --release -p zerogrid-base scale -- --ignored --nocapture`
#[test]
#[ignore = "takes a while, only of use with --release"]
fn the_page_can_ask_every_few_seconds() {
    let setup = crowd();
    let (app, photos) = (&setup.place.app, setup.photos());
    let measure = |what: &str, act: &dyn Fn()| {
        let mut times: Vec<_> = (0..15)
            .map(|_| {
                let start = Instant::now();
                act();
                start.elapsed()
            })
            .collect();
        times.sort();
        println!("{what}: median {:?}, slowest {:?}", times[7], times[14]);
    };
    let overview = || drop(json_of(photos.people(app, &setup.accounts).unwrap()));
    measure("before anything is known", &overview);
    let start = Instant::now();
    setup.renew();
    println!("who is who: {:?}", start.elapsed());
    let seen = setup.overview();
    let named = setup.who().people.named.len();
    println!(
        "{named} of {} faces are of somebody",
        setup.who().faces.len()
    );
    // 25 of 36 have a name.
    assert!(setup.who().faces.len() == FACES && named > FACES / 2);
    println!(
        "{} persons, first with {} photos, {} groups, {} bytes",
        seen["persons"].as_array().unwrap().len(),
        seen["persons"][0]["photos"],
        seen["groups"].as_array().unwrap().len(),
        seen.to_string().len(),
    );
    measure("overview as JSON", &overview);
    let ask = || drop(photos.people(app, &setup.accounts).ok().unwrap());
    measure("overview", &ask);
    let library = setup.library();
    measure("photo_ids", &|| drop(library.photo_ids(None).unwrap()));
    measure("tour photos", &|| drop(app.tour_photos().unwrap()));
    let one = app.tour_photos().unwrap().photos[0].0.media;
    measure("faces of a photo", &|| drop(setup.on(one, true).unwrap()));
    let faces: Vec<Uuid> = setup.who().faces.keys().copied().take(12).collect();
    let name = || assert!(photos.answer(&setup.accounts, &answer_of(&faces)).is_ok());
    measure("an answer for 12 faces", &name);
    measure("laid over", &|| setup.lay_over());
}

fn answer_of(faces: &[Uuid]) -> Answer<'_> {
    Answer {
        whom: Whom::Named("Emma"),
        faces,
        others: &[],
        instead_of: None,
    }
}
