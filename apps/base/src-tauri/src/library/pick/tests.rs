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

fn of_days(s: &Setup, known: &[Uuid], days: &[Uuid], done: &Done) -> OfDays {
    let [known, days] = [known, days].map(|ids| ids.iter().copied().collect::<BTreeSet<_>>());
    of_review(
        s,
        &OfReview {
            known,
            listed: days.clone(),
            wanted: days,
            done: done.clone(),
            ..OfReview::default()
        },
    )
}

fn of_review(s: &Setup, review: &OfReview) -> OfDays {
    let (place, sources) = (&s.place, Sources::default());
    let of = (None, &sources);
    let asked = place.photos.of_days(&place.app, of, review, &west());
    asked.unwrap()
}

#[test]
fn photos_of_days_are_those_of_the_list_that_are_here() {
    let s = Setup::new();
    let [late, early] = [("b", "12"), ("a", "08")].map(|(name, hour)| {
        let taken = format!("2026-05-01T{hour}:00:00Z");
        s.of_tour(name, Some(&taken))
    });
    // Of the same day, but in no list.
    s.of_tour("c", Some("2026-05-01T09:00:00Z"));
    let (folder, path) = s.folder("a", &["IMG-20260502-1.jpg", "undated.jpg"]);
    let [dated, undated] = ["IMG-20260502-1.jpg", "undated.jpg"].map(|name| s.id(&path.join(name)));
    let days = [late, early, dated, undated, Uuid::now_v7()];
    let ids = |of: &OfDays| -> Vec<Uuid> { of.photos.iter().map(|(hit, _)| hit.id).collect() };
    let of = of_days(&s, &[], &days, &Done::default());
    assert_eq!(ids(&of), [early, late, dated]);
    assert!(of.out.is_empty() && of.away.is_empty());
    let of_tours: Vec<bool> = of.photos.iter().map(|(hit, _)| hit.tour).collect();
    assert_eq!(of_tours, [true, true, false]);

    // Without its folder one cannot be read in.
    fs::rename(&path, path.with_extension("away")).unwrap();
    let of = of_days(&s, &[], &days, &Done::default());
    assert_eq!((ids(&of), of.away), (vec![early, late], vec![folder]));
}

#[test]
fn photos_of_days_have_the_ids_of_the_review() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["Oma.jpg"]);
    let of_folder = s.id(&path.join("Oma.jpg"));
    // The same one came to a tour since, and stands for both now.
    let of_tour = s.of_tour("Oma.jpg", Some("2026-05-01T12:00:00Z"));
    s.hand_over();
    let of = of_days(&s, &[of_folder], &[of_folder], &Done::default());
    let ids: Vec<Uuid> = of.photos.iter().map(|(hit, _)| hit.id).collect();
    assert_eq!(ids, [of_folder]);
    // Also if only the list knows it, which has it by its old id.
    let of = of_days(&s, &[], &[of_folder], &Done::default());
    let ids: Vec<Uuid> = of.photos.iter().map(|(hit, _)| hit.id).collect();
    assert_eq!(ids, [of_tour]);
}

#[test]
fn what_is_none_for_a_review_is_told_of_all_it_has_and_of_the_days() {
    let s = Setup::new();
    let photos = [1, 2, 3, 4, 5].map(|day| {
        let taken = format!("2026-05-0{day}T12:00:00Z");
        s.of_tour(&format!("{day}"), Some(&taken))
    });
    let [by_words, by_model, of_book, good, other] = photos;
    let app = &s.place.app;
    let words = crate::library::find::tests::label;
    app.set_photo_label(by_words, &words(&["Mann", "Nacktheit"]))
        .unwrap();
    let mut done = Done::default();
    for photo in [by_model, of_book, other] {
        done.marks.insert(photo, None);
    }
    // One that is not in the library any more is known by its marks only, or as one that
    // was taken out.
    let [gone, taken_out] = [Uuid::now_v7(), Uuid::now_v7()];
    done.marks.insert(gone, None);
    let days = BTreeSet::from([by_words, by_model, good]);
    let review = OfReview {
        known: BTreeSet::from([of_book, gone, taken_out]),
        listed: days.clone(),
        wanted: days,
        without: BTreeSet::from([taken_out]),
        done,
    };
    let of = of_review(&s, &review);
    let out = [by_words, by_model, of_book, gone, taken_out];
    assert_eq!(of.out, HashSet::from(out));
    assert_eq!(of.photos.len(), 3);
}

/// What the user took out of the list is none for the review, whatever it shows, and what
/// shows the same as an unsuitable one is neither, of whatever day that is.
#[test]
fn what_was_taken_out_of_the_list_is_none_for_the_review() {
    let s = Setup::new();
    let words = crate::library::find::tests::label;
    let photos = [
        ("private", "12:00", "Bett Mann Lampe Nacktheit"),
        ("the same", "12:01", "Mann Bett Lampe"),
        ("fine", "15:00", "Berg See"),
        ("of the book", "16:00", "Wald"),
        ("good", "18:00", "Himmel"),
    ];
    let photos = photos.map(|(name, time, seen)| {
        let id = s.of_tour(name, Some(&format!("2026-05-01T{time}:00Z")));
        let seen: Vec<&str> = seen.split(' ').collect();
        s.place.app.set_photo_label(id, &words(&seen)).unwrap();
        id
    });
    let [private, same, fine, of_book, good] = photos;
    let review = |wanted: &[Uuid]| OfReview {
        known: BTreeSet::from([of_book]),
        listed: photos.into(),
        wanted: wanted.iter().copied().collect(),
        without: BTreeSet::from([private, fine, of_book]),
        ..OfReview::default()
    };
    let of = of_review(&s, &review(&photos));
    assert_eq!(of.out, HashSet::from([private, same, fine, of_book]));
    // The days of another chapter are not asked for, but say which one shows the same.
    let of = of_review(&s, &review(&[same, good]));
    assert_eq!(of.out, HashSet::from([private, same, fine, of_book]));
    let ids: Vec<Uuid> = of.photos.iter().map(|(hit, _)| hit.id).collect();
    assert_eq!(ids, [same, good]);
}

/// By the id the list has it by, though the library has another one by now.
#[test]
fn what_was_taken_out_stays_out_under_another_id() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["Oma.jpg"]);
    let of_folder = s.id(&path.join("Oma.jpg"));
    let of_tour = s.of_tour("Oma.jpg", Some("2026-05-01T12:00:00Z"));
    s.hand_over();
    let listed = BTreeSet::from([of_folder]);
    let review = OfReview {
        listed: listed.clone(),
        wanted: listed.clone(),
        without: listed,
        ..OfReview::default()
    };
    assert_eq!(of_review(&s, &review).out, HashSet::from([of_tour]));
}

/// Nobody misses the photos of a folder where only those of the review are asked for.
#[test]
fn a_folder_is_only_missed_where_photos_of_days_are_wanted() {
    let s = Setup::new();
    let (folder, path) = s.folder("a", &["IMG-20260502-1.jpg"]);
    let photo = s.id(&path.join("IMG-20260502-1.jpg"));
    fs::rename(&path, path.with_extension("away")).unwrap();
    let away = |wanted: &[Uuid]| {
        let review = OfReview {
            listed: BTreeSet::from([photo]),
            wanted: wanted.iter().copied().collect(),
            ..OfReview::default()
        };
        of_review(&s, &review).away
    };
    assert_eq!((away(&[photo]), away(&[])), (vec![folder], vec![]));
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
    let (of, review) = ((kim, &sources), OfReview::default());
    let asked = place.photos.of_days(&place.app, of, &review, &west());
    assert_eq!(code(asked.map(|of| of.photos.len())), "busy");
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

    // A review of a year with very many, of which one chapter is asked for.
    let listed = all.photos.iter().take(6_000).map(|photo| photo.hit.id);
    let listed: BTreeSet<Uuid> = listed.collect();
    let review = OfReview {
        known: listed.iter().take(300).copied().collect(),
        wanted: listed.iter().take(500).copied().collect(),
        listed,
        ..OfReview::default()
    };
    let began = Instant::now();
    let photos = of_review(&s, &review).photos;
    let took = began.elapsed();
    println!("{} photos of a chapter: {took:.0?}", photos.len());
    assert!(photos.len() == 500 && took <= Duration::from_secs(1));
}
