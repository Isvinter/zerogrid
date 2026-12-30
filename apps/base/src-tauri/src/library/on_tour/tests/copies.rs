//! Photos of the folders whose content a tour or a flight has already.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use core_app::MediaInput;
use core_storage::{MediaKind, MediaSource};

use super::*;
use crate::account::tests::ALEX;

const HIKE: (&str, &str) = ("2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
/// 20 minutes later.
const FLIGHT: (&str, &str) = ("2023-07-14T10:20:00Z", "2023-07-14T11:00:00Z");
/// Between the two, less than 15 minutes from either.
const BETWEEN: &str = "2023-07-14T12:10:00";
const BETWEEN_UTC: &str = "2023-07-14T10:10:00";

/// The database of the tours, past the app.
fn tours(s: &Setup) -> Connection {
    Connection::open(s.place.dir.join("outdoor.sqlite")).unwrap()
}

fn flight(s: &Setup, (begin, end): (&str, &str)) -> Uuid {
    let flight = tour(s, begin, end);
    let sql = "UPDATE tracks SET activity = 'flight' WHERE id = ?1";
    assert_eq!(tours(s).execute(sql, [flight]).unwrap(), 1);
    flight
}

/// Two photos of a folder, taken at that time and a minute later.
fn two_photos(s: &Setup, time: &str) -> [PathBuf; 2] {
    let (_, path) = s.folder("a", &["Emma.jpg", "Oma.jpg"]);
    let files = ["Emma.jpg", "Oma.jpg"].map(|name| path.join(name));
    let conn = Connection::open(s.place.dir.join("photos.sqlite")).unwrap();
    for (n, file) in files.iter().enumerate() {
        let time = shown(time) + n as i64 * 60_000;
        let changed = conn.execute(
            "UPDATE photos SET local_ms = ?1, day_only = 0 WHERE id = ?2",
            params![time, s.id(file)],
        );
        assert_eq!(changed.unwrap(), 1);
    }
    s.place.photos.forget_found();
    files
}

/// Gives the tour or flight a copy of the photo, taken at that time in UTC.
fn give(s: &Setup, track: Uuid, photo: &Path, time: &str) -> Uuid {
    let file = format!("media/{}.jpg", Uuid::now_v7());
    fs::copy(photo, s.place.dir.join(&file)).unwrap();
    let input = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Library,
        file: Some(file),
        text: None,
        time_ms: Some(shown(time)),
        lat: None,
        lon: None,
    };
    let added = s.place.app.add_track_media(track, None, input);
    added.unwrap().record.id
}

fn file_of(s: &Setup, media: Uuid) -> PathBuf {
    s.place.app.photo_file(media).unwrap()
}

#[test]
fn a_photo_that_a_tour_has_is_not_there_again() {
    let s = Setup::new();
    let here = tour(&s, HIKE.0, HIKE.1);
    let files = two_photos(&s, "2023-07-14T11:00:00");
    let [emma, oma] = files.each_ref().map(|file| s.id(file).as_u128());
    assert_eq!(ids(&s, here), [emma, oma]);

    // Of the tour itself also if nobody has read its photo yet.
    let own = s.place.app.add_photo_file(here, &files[0], 0).unwrap();
    assert_eq!(ids(&s, here), [oma]);
    s.hand_over();
    assert_eq!(ids(&s, here), [oma]);

    // Of any other tour, also if its file is not here.
    let other = s.place.app.add_photo_file(s.place.tour, &files[1], 0);
    let other = other.unwrap();
    s.hand_over();
    assert!(ids(&s, here).is_empty());
    for photo in [own.record.id, other.record.id] {
        fs::remove_file(file_of(&s, photo)).unwrap();
    }
    s.place.photos.forget_found();
    assert!(ids(&s, here).is_empty());

    for photo in [own.record.id, other.record.id] {
        s.place.app.delete_media(photo).unwrap();
    }
    assert_eq!(ids(&s, here), [emma, oma]);
}

#[test]
fn a_flight_does_not_show_its_own_photos_again() {
    let s = Setup::new();
    let flight = flight(&s, HIKE);
    let files = two_photos(&s, "2023-07-14T11:00:00");
    // Without a time.
    s.place.app.add_photo_file(flight, &files[0], 0).unwrap();
    s.hand_over();
    assert_eq!(ids(&s, flight), [s.id(&files[1]).as_u128()]);
}

#[test]
fn a_photo_of_a_flight_is_not_on_the_hike_before_it() {
    let s = Setup::new();
    let (hike, flight) = (tour(&s, HIKE.0, HIKE.1), flight(&s, FLIGHT));
    let files = two_photos(&s, BETWEEN);
    let [emma, oma] = files.each_ref().map(|file| s.id(file).as_u128());
    assert_eq!(
        (ids(&s, hike), ids(&s, flight)),
        (vec![emma, oma], vec![emma, oma])
    );

    // Its clock may be that of another country.
    let photo = give(&s, flight, &files[0], "2023-07-13T23:10:00");
    assert_eq!((ids(&s, hike), ids(&s, flight)), (vec![oma], vec![oma]));

    // One that was deleted hides nothing, nor one of a deleted flight.
    s.place.app.delete_media(photo).unwrap();
    assert_eq!(ids(&s, hike), [emma, oma]);
    give(&s, flight, &files[1], BETWEEN_UTC);
    assert_eq!(ids(&s, hike), [emma]);
    s.place.app.delete_track(flight).unwrap();
    assert_eq!(ids(&s, hike), [emma, oma]);
}

#[test]
fn a_photo_of_a_flight_that_is_not_here_counts_if_its_hash_is_known() {
    let s = Setup::new();
    let (hike, flight) = (tour(&s, HIKE.0, HIKE.1), flight(&s, FLIGHT));
    let files = two_photos(&s, BETWEEN);
    let [emma, oma] = files.each_ref().map(|file| s.id(file).as_u128());
    let photo = give(&s, flight, &files[0], BETWEEN_UTC);
    fs::remove_file(file_of(&s, photo)).unwrap();
    assert_eq!(ids(&s, hike), [emma, oma]);

    let print = photo_library::print_of(&files[0]).unwrap();
    let sql = "INSERT INTO sync_files (item_id, role, sha256, size, held, at_server, wanted)
         VALUES (?1, 'file', ?2, 1, 0, 1, 0)";
    let stored = tours(&s).execute(sql, params![photo, print]);
    assert_eq!(stored.unwrap(), 1);
    assert_eq!((ids(&s, hike), ids(&s, flight)), (vec![oma], vec![oma]));
}

#[test]
fn a_photo_of_a_flight_of_somebody_else_hides_nothing() {
    let (place, accounts) = Place::signed_in("library-on-tour-copies");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let (hike, flight) = (tour(&s, HIKE.0, HIKE.1), flight(&s, FLIGHT));
    let files = two_photos(&s, BETWEEN);
    let [emma, oma] = files.each_ref().map(|file| s.id(file).as_u128());
    give(&s, flight, &files[0], BETWEEN_UTC);
    let sql = "UPDATE tracks SET owner = ?1 WHERE id = ?2 AND owner = ?3";
    let of_kim = params![Uuid::from_u128(0xb2), flight, ALEX];
    assert_eq!(tours(&s).execute(sql, of_kim).unwrap(), 1);
    assert_eq!(ids(&s, hike), [emma, oma]);
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn a_photo_of_a_flight_is_read_once() {
    let s = Setup::new();
    let (hike, flight) = (tour(&s, HIKE.0, HIKE.1), flight(&s, FLIGHT));
    let files = two_photos(&s, BETWEEN);
    let [emma, oma] = files.each_ref().map(|file| s.id(file).as_u128());
    let file = file_of(&s, give(&s, flight, &files[0], BETWEEN_UTC));
    assert_eq!(ids(&s, hike), [oma]);

    // Whoever read it again would find something else.
    let (bytes, changed) = (fs::read(&file).unwrap(), fs::metadata(&file).unwrap());
    fs::write(&file, vec![0; bytes.len()]).unwrap();
    let open = fs::File::options().write(true).open(&file).unwrap();
    open.set_modified(changed.modified().unwrap()).unwrap();
    assert_eq!((ids(&s, hike), ids(&s, flight)), (vec![oma], vec![oma]));
    // As when a sync brought another file for it.
    fs::write(&file, b"another").unwrap();
    assert_eq!(ids(&s, hike), [emma, oma]);
    // What cannot be read is tried again.
    fs::write(&file, bytes).unwrap();
    let may = |mode| fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
    may(0o000);
    assert_eq!(ids(&s, hike), [emma, oma]);
    may(0o600);
    assert_eq!(ids(&s, hike), [oma]);
    // Without the file, what is known of it holds.
    fs::remove_file(&file).unwrap();
    assert_eq!(ids(&s, hike), [oma]);
}
