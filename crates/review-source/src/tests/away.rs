//! Photos that are not there now, but were not deleted.

use core_book::review::{AwayPhoto, fingerprint};

use super::*;

const NOON: &str = "2026:06:10 12:00:00";

fn says(taken: &str) -> Says<'_> {
    Says {
        taken: Some(taken),
        ..Says::default()
    }
}

/// With the day they were taken on.
fn away(input: &ReviewInput) -> Vec<(Uuid, time::Date, PhotoFrom)> {
    let days = input.away.photos.iter();
    days.map(|photo| (photo.id, photo.taken.date(), photo.from))
        .collect()
}

/// As if its disk was taken off.
fn take_off(s: &Setup, folder: &str) {
    fs::rename(s.path(folder), s.path("aside")).unwrap();
}

#[test]
fn a_folder_that_is_not_connected_has_its_photos_still() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 180);
    s.folder("a", &[("here.jpg", says("2026:05:01 12:00:00"))]);
    s.folder(
        "b",
        &[
            ("late.jpg", says("2026:07:02 09:30:00")),
            ("noon.jpg", says(NOON)),
            ("old.jpg", says("2025:06:10 12:00:00")),
        ],
    );
    let whole = s.gather(&of_2026());
    assert!(whole.away.photos.is_empty() && whole.photos.len() == 3);
    let [noon, late] = ["noon.jpg", "late.jpg"].map(|file| s.id("b", file));
    take_off(&s, "b");

    let input = s.gather(&of_2026());
    assert_eq!(ids(&input), [s.id("a", "here.jpg")]);
    // With the time of day, in its order, and only those of the period.
    let times = ["2026-06-10T12:00:00", "2026-07-02T09:30:00"].map(clock);
    let wanted = [
        (noon, times[0], PhotoFrom::Tour(tour)),
        (late, times[1], PhotoFrom::None),
    ];
    let wanted = wanted.map(|(id, taken, from)| AwayPhoto { id, taken, from });
    assert!(input.away.photos == wanted);
    // They are counted nowhere.
    assert_eq!(input.unlabelled, 1);
    assert_eq!(input.problems.len(), 1);
    assert!(fingerprint(&input) != fingerprint(&whole));

    fs::rename(s.path("aside"), s.path("b")).unwrap();
    assert!(s.gather(&of_2026()) == whole);
}

#[test]
fn a_folder_nobody_asked_for_has_none() {
    let s = Setup::new();
    let a = s.folder("a", &[("a.jpg", says(NOON))]);
    s.folder("b", &[("b.jpg", says(NOON))]);
    take_off(&s, "b");
    let only_a = Asked {
        folders: Some(vec![a]),
        ..of_2026()
    };
    assert!(s.gather(&only_a).away.photos.is_empty());
    assert_eq!(s.gather(&of_2026()).away.photos.len(), 1);
}

#[test]
fn what_another_folder_has_too_is_there() {
    let s = Setup::new();
    for folder in ["a", "b"] {
        s.folder(folder, &[("same.jpg", says(NOON))]);
    }
    take_off(&s, "b");
    let input = s.gather(&of_2026());
    assert_eq!((input.photos.len(), input.away.photos.len()), (1, 0));
}

#[test]
fn a_folder_that_was_removed_has_no_photos_any_more() {
    let s = Setup::new();
    let folder = s.folder("b", &[("b.jpg", says(NOON))]);
    take_off(&s, "b");
    assert_eq!(s.gather(&of_2026()).away.photos.len(), 1);
    s.library.remove_folder(None, folder).unwrap();
    let input = s.gather(&of_2026());
    assert!(input.away.photos.is_empty() && input.problems.is_empty());
}

#[test]
fn a_photo_deleted_from_a_connected_folder_is_gone() {
    let s = Setup::new();
    let files = [("a.jpg", says(NOON)), ("b.jpg", says(NOON))];
    let folder = s.folder("a", &files);
    fs::remove_file(s.path("a").join("b.jpg")).unwrap();
    let stop = AtomicBool::new(false);
    let read = s.library.read_folder(None, folder, &[], &stop, &|_| {});
    assert_eq!(read.unwrap(), ReadEnd::Done);
    let input = s.gather(&of_2026());
    assert_eq!((input.photos.len(), input.away.photos.len()), (1, 0));
}

/// Its time is in the file, but Base stored one too.
#[test]
fn a_photo_of_a_tour_without_its_file_has_the_best_known_day() {
    let s = Setup::new();
    // From 23 to 1 o'clock, over the new year of the clocks here.
    let tour = s.walk("2026-06-10T21:00:00Z", 120);
    let old = s.walk("2025-12-31T21:00:00Z", 118);
    let library = MediaSource::Library;
    let attach = |tour, name: &str, taken: &str, utc_ms| {
        s.attach_as(tour, name, &says(taken), library, Some(utc_ms))
    };
    let second_day = utc("2026-06-10T22:30:00Z");
    let second_day = attach(tour, "a", "2026:06:11 00:30:00", second_day);
    let new_year = utc("2025-12-31T22:30:00Z");
    let new_year = attach(old, "b", "2026:01:01 00:30:00", new_year);
    let untimed = s.attach(tour, "c", &Says::default());
    for photo in [second_day, new_year, untimed] {
        fs::remove_file(s.app.photo_file(photo).unwrap()).unwrap();
    }
    let input = s.gather(&of_2026());
    assert!(input.photos.is_empty());
    let on_tour = PhotoFrom::Tour(tour);
    let wanted = [
        (new_year, date("2026-01-01"), PhotoFrom::None),
        (untimed, date("2026-06-10"), on_tour),
        (second_day, date("2026-06-11"), on_tour),
    ];
    assert_eq!(away(&input), wanted);
    assert_eq!(input.problems, ["3 Fotos fehlen auf diesem Rechner"]);
}
