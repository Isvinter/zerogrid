use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::time::{Duration, Instant};

use core_book::calendar::{Period, Sources};

use super::*;
use crate::books::tests::code;
use crate::library::find::tests::speed::fill;
use crate::library::find::tests::{Setup, west};

fn of_month(s: &Setup, month: u8, known: &BTreeSet<Uuid>) -> OfMonth {
    let (sources, now) = (Sources::default(), 0);
    let place = &s.place;
    let of = (None, &sources, &Period::All);
    let asked = place
        .photos
        .of_month(&place.app, of, known, month, &west(), now);
    asked.unwrap()
}

fn found(s: &Setup, id: Uuid) -> CommandResult<Option<FoundPhoto>> {
    s.place.photos.found(&s.place.app, None, id, &west())
}

#[test]
fn a_month_is_that_the_clock_showed() {
    let s = Setup::new();
    // Two hours earlier here, still in December.
    let december = s.of_tour("a", Some("2026-01-01T01:00:00Z"));
    let january = s.of_tour("b", Some("2025-01-31T12:00:00Z"));
    let (_, folder) = s.folder("a", &["IMG-20260102-1.jpg", "undated.jpg"]);
    let of_folder = s.id(&folder.join("IMG-20260102-1.jpg"));
    let ids = |month| -> Vec<(Uuid, bool)> {
        let photos = of_month(&s, month, &BTreeSet::new()).photos.into_iter();
        photos.map(|(hit, _)| (hit.id, hit.tour)).collect()
    };
    assert_eq!(ids(1), [(january, true), (of_folder, false)]);
    assert_eq!(ids(12), [(december, true)]);
    assert!(ids(5).is_empty());
}

#[test]
fn what_is_none_for_a_calendar_is_found_only_by_looking_for_it() {
    let s = Setup::new();
    let private = s.of_tour("private", Some("2026-05-01T12:00:00Z"));
    let child = s.of_tour("child", Some("2026-05-02T12:00:00Z"));
    let words = crate::library::find::tests::label;
    let app = &s.place.app;
    let label = words(&["Buchseite", "Text"]);
    app.set_photo_label(private, &label).unwrap();
    let label = words(&["Kind", "Badewanne"]);
    app.set_photo_label(child, &label).unwrap();
    let month = of_month(&s, 5, &BTreeSet::new()).photos;
    let ids: Vec<Uuid> = month.iter().map(|(hit, _)| hit.id).collect();
    assert_eq!(ids, [child]);
    let known = BTreeSet::from([private, child]);
    let out = s.place.photos.out_of(app, None, &known, &west()).unwrap();
    assert_eq!(out, HashSet::from([private]));
    assert!(found(&s, private).unwrap().is_some());
}

#[test]
fn debug_of_a_month_shows_no_time() {
    let s = Setup::new();
    let photo = s.of_tour("a", Some("2026-01-01T01:00:00Z"));
    let month = of_month(&s, 12, &BTreeSet::new());
    let taken = month.photos[0].1;
    let shown = format!("{month:?}");
    assert_eq!(shown, "OfMonth { photos: 1, away: 0 }");
    assert!(!shown.contains(&taken.0.to_string()) && !shown.contains(&photo.to_string()));
}

#[test]
fn a_found_photo_has_its_file_and_its_time() {
    let s = Setup::new();
    let tour = s.of_tour("a", Some("2026-01-01T01:00:00Z"));
    let (_, path) = s.folder("a", &["undated.jpg"]);
    let file = path.join("undated.jpg");
    let undated = s.id(&file);
    let of_tour = found(&s, tour).unwrap().unwrap();
    assert_eq!(Some(of_tour.file.clone()), s.place.app.photo_file(tour));
    assert_eq!(of_tour.taken.unwrap().date().to_string(), "2025-12-31");
    let of_folder = found(&s, undated).unwrap().unwrap();
    assert_eq!((&of_folder.file, of_folder.taken), (&file, None));
    // Gone, though it is known.
    fs::remove_file(&file).unwrap();
    fs::remove_file(&of_tour.file).unwrap();
    assert!(found(&s, undated).unwrap().is_none());
    assert!(found(&s, tour).unwrap().is_none());
    assert!(found(&s, Uuid::now_v7()).unwrap().is_none());
}

#[test]
fn faces_come_with_a_found_photo_the_largest_first() {
    let s = Setup::new();
    let tour = s.of_tour("a", None);
    let other = s.of_tour("b", None);
    s.is_on(tour, 1, "Emma");
    s.is_on(other, 2, "Oma");
    let faces = found(&s, tour).unwrap().unwrap().faces;
    assert_eq!(faces.len(), 1);
    // Also while it is not known yet who they are.
    s.place.photos.faces.close();
    assert_eq!(found(&s, tour).unwrap().unwrap().faces, faces);
}

#[test]
fn a_found_photo_tells_its_other_ids() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["Oma.jpg"]);
    let of_folder = s.id(&path.join("Oma.jpg"));
    let also = |id| found(&s, id).unwrap().unwrap().also;
    assert!(also(of_folder).is_empty());
    // Nobody has read the one of the tour yet.
    let of_tour = s.of_tour("Oma.jpg", None);
    assert_eq!(also(of_tour), [of_folder]);
    s.of_tour("Opa.jpg", None);
    s.hand_over();
    assert_eq!(also(of_tour), [of_folder]);
    s.place.app.delete_media(of_tour).unwrap();
    assert_eq!(also(of_folder), [of_tour]);
}

#[test]
fn nobody_gets_the_photos_of_another_account() {
    let s = Setup::new();
    let photo = s.of_tour("a", None);
    let place = &s.place;
    let kim = Some(Uuid::now_v7());
    let asked = place.photos.found(&place.app, kim, photo, &west());
    assert_eq!(code(asked), "busy");
    let sources = Sources::default();
    let of = (kim, &sources, &Period::All);
    let asked = place
        .photos
        .of_month(&place.app, of, &BTreeSet::new(), 1, &west(), 0);
    assert_eq!(code(asked), "busy");
}

/// `cargo test --release -p zerogrid-base forty_thousand -- --ignored --nocapture`.
#[test]
#[ignore = "takes a while; for the release build"]
fn a_month_of_forty_thousand_photos_is_there_in_a_moment() {
    let s = Setup::new();
    let many = fill(&s, 40_000);
    let library = s.place.photos.library().unwrap();
    let folders = library.folders(None).unwrap();
    // One is enough to see that the folder is connected.
    fs::write(folders[0].path.join("0.jpg"), b"").unwrap();
    assert!(folders.iter().any(|folder| folder.id == many.folder));
    let all = s.place.photos.all(&s.place.app, &west()).unwrap();
    // As many as a calendar has.
    let calendar = all.photos.iter().take(200).map(|photo| photo.hit.id);
    let calendar: BTreeSet<Uuid> = calendar.collect();
    let mut best = Duration::MAX;
    let mut seen = BTreeSet::new();
    for month in 1..=12 {
        let began = Instant::now();
        let photos = of_month(&s, month, &calendar).photos;
        let took = began.elapsed();
        println!("{} photos of a month: {took:.0?}", photos.len());
        seen.extend(photos.iter().map(|(hit, _)| hit.id));
        best = best.min(took);
    }
    assert!(seen.len() > 30_000, "{}", seen.len());
    assert!(best <= Duration::from_secs(1), "{best:?}");
}
