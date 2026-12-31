use std::fs;
use std::path::PathBuf;

use jiff::Timestamp;

use super::super::find::tests::people::face_of;
use super::super::find::tests::{Setup, west};
use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{PASSWORD, Place, code};

mod speed;

fn ms(time: &str) -> i64 {
    time.parse::<Timestamp>().unwrap().as_millisecond()
}

/// Of a calendar made on this day at noon.
fn offers_at(s: &Setup, sources: &Sources, period: Period, day: &str) -> Offers {
    let now = ms(&format!("{day}T12:00:00Z"));
    let photos = &s.place.photos;
    let offers = photos.offers(&s.place.app, sources, &period, &west(), now);
    offers.unwrap()
}

fn all(s: &Setup) -> Offers {
    offers_at(s, &Sources::default(), Period::All, "2026-12-29")
}

fn ids(offers: &Offers) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = offers.photos.iter().map(|offer| offer.id).collect();
    ids.sort_unstable();
    ids
}

fn sorted<const N: usize>(mut ids: [Uuid; N]) -> [Uuid; N] {
    ids.sort_unstable();
    ids
}

/// Which of these days are in the period, by photos that are known by day only.
fn days_in(period: Period, today: &str, days: &[&str]) -> Vec<String> {
    let s = Setup::new();
    let names: Vec<String> = days.iter().map(|day| format!("IMG-{day}-1.jpg")).collect();
    let names: Vec<&str> = names.iter().map(|name| &**name).collect();
    s.folder("a", &names);
    let offers = offers_at(&s, &Sources::default(), period, today);
    let days = offers.photos.iter().map(|offer| {
        assert_eq!(offer.taken.0 % 86_400_000, 0);
        offer.taken.date().to_string().replace('-', "")
    });
    let mut days: Vec<String> = days.collect();
    days.sort_unstable();
    days
}

#[test]
fn months_count_back_from_today_in_whole_days() {
    let year = Period::Months(12);
    let days = ["20241229", "20241230", "20251229", "20251230"];
    assert_eq!(days_in(year, "2025-12-29", &days), ["20241230", "20251229"]);
    // On a leap day, which the year before has not.
    let days = ["20230228", "20230301", "20240229", "20240301"];
    assert_eq!(days_in(year, "2024-02-29", &days), ["20230301", "20240229"]);
    // And a year after it.
    let days = ["20240228", "20240229", "20250228"];
    assert_eq!(days_in(year, "2025-02-28", &days), ["20240229", "20250228"]);
    let days = ["20240115", "20231229", "20231230"];
    let three = days_in(Period::Months(36), "2026-12-29", &days);
    assert_eq!(three, ["20231230", "20240115"]);
}

#[test]
fn other_periods_are_whole_years_or_all() {
    let days = ["19991231", "20240101", "20251231", "20260101"];
    let years = days_in(Period::Years(2024, 2025), "2026-12-29", &days);
    assert_eq!(years, ["20240101", "20251231"]);
    assert_eq!(days_in(Period::All, "2026-12-29", &days), days);
}

/// The day is that of the wall clock, whatever the clock was set to a year ago.
#[test]
fn a_day_begins_at_midnight_also_across_the_change_of_the_clock() {
    let s = Setup::new();
    let berlin = TimeZone::get("Europe/Berlin").unwrap();
    // Today is 1 April 2026 there, though 31 March in UTC. The last month begins on
    // 2 March, when it was still winter time.
    let now = ms("2026-03-31T22:30:00Z");
    let before = s.of_tour("before", Some("2026-03-01T22:59:59Z"));
    let first = s.of_tour("first", Some("2026-03-01T23:00:00Z"));
    let last = s.of_tour("last", Some("2026-04-01T21:59:59Z"));
    let after = s.of_tour("after", Some("2026-04-01T22:00:00Z"));
    let photos = &s.place.photos;
    let offers = photos.offers(
        &s.place.app,
        &Sources::default(),
        &Period::Months(1),
        &berlin,
        now,
    );
    let offers = offers.unwrap();
    assert_eq!(ids(&offers), sorted([first, last]), "{before} {after}");
    let taken = offers.photos.iter().map(|offer| offer.taken.0).min();
    assert_eq!(taken, Some(ms("2026-03-02T00:00:00Z")));
}

#[test]
fn a_photo_of_a_tour_and_a_folder_is_offered_once() {
    let s = Setup::new();
    let tour = s.of_tour("same", Some("2026-05-01T12:00:00Z"));
    let (a, path) = s.folder("a", &["same", "IMG-20260502-1.jpg", "undated.jpg"]);
    // Its name is no photo's.
    fs::rename(path.join("same"), path.join("same.jpg")).unwrap();
    crate::library::tests::read_all(&s.place, &s.accounts);
    s.hand_over();
    let alone = s.id(&path.join("IMG-20260502-1.jpg"));

    let offers = all(&s);
    assert_eq!(ids(&offers), sorted([tour, alone]));
    assert_eq!((offers.unlabelled, offers.away.len()), (2, 0));
    let file = |id: Uuid| -> PathBuf {
        let mut photos = offers.photos.iter();
        photos.find(|offer| offer.id == id).unwrap().file.clone()
    };
    assert_eq!(Some(file(tour)), s.place.app.photo_file(tour));
    assert_eq!(file(alone), path.join("IMG-20260502-1.jpg"));

    // It is of both, so either finds it.
    let tours = Sources {
        tours: true,
        folders: Some(Vec::new()),
    };
    let of_tours = offers_at(&s, &tours, Period::All, "2026-12-29");
    assert_eq!(ids(&of_tours), [tour]);
    let folder = Sources {
        tours: false,
        folders: Some(vec![a]),
    };
    let of_folder = offers_at(&s, &folder, Period::All, "2026-12-29");
    assert_eq!(ids(&of_folder), sorted([tour, alone]));
}

#[test]
fn only_the_chosen_folders_are_asked() {
    let s = Setup::new();
    let (a, path_a) = s.folder("a", &["IMG-20260501-1.jpg"]);
    let (_, path_b) = s.folder("b", &["IMG-20260502-1.jpg"]);
    let only_a = Sources {
        tours: true,
        folders: Some(vec![a]),
    };
    let of_a = s.id(&path_a.join("IMG-20260501-1.jpg"));
    // What is not connected is only told of those that were chosen.
    fs::rename(&path_b, path_b.with_extension("aside")).unwrap();
    let offers = offers_at(&s, &only_a, Period::All, "2026-12-29");
    assert_eq!((ids(&offers), offers.away.len()), (vec![of_a], 0));
}

#[test]
fn a_folder_that_is_away_is_named_and_not_offered() {
    let s = Setup::new();
    let both = "IMG-20260503-1.jpg";
    let (a, path_a) = s.folder("a", &["IMG-20260501-1.jpg", both]);
    let (_, path_b) = s.folder("b", &["IMG-20260502-1.jpg", both]);
    let here = [both, "IMG-20260502-1.jpg"].map(|name| s.id(&path_b.join(name)));
    assert_eq!(all(&s).photos.len(), 3);
    // Nothing has read the folder since, so nobody noted it.
    fs::rename(&path_a, path_a.with_extension("aside")).unwrap();
    let offers = all(&s);
    assert_eq!(offers.away, [a]);
    assert_eq!(ids(&offers), sorted(here));
    assert!(offers.photos.iter().all(|offer| offer.file.is_file()));
}

#[test]
fn a_tour_photo_without_its_file_is_taken_from_a_folder_or_not_at_all() {
    let s = Setup::new();
    let name = "IMG-20260501-1.jpg";
    let twin = s.of_tour(name, Some("2026-05-01T12:00:00Z"));
    let lost = s.of_tour("lost", Some("2026-05-02T12:00:00Z"));
    s.place.app.set_photo_label(lost, &label()).unwrap();
    let (_, path) = s.folder("a", &[name]);
    s.hand_over();
    for photo in [twin, lost] {
        fs::remove_file(s.place.app.media_path(photo).unwrap()).unwrap();
    }
    s.place.photos.forget_found();
    let offers = all(&s);
    assert_eq!(ids(&offers), [s.id(&path.join(name))]);
    assert_eq!(offers.photos[0].file, path.join(name));
}

fn label() -> core_storage::PhotoLabel {
    core_storage::PhotoLabel {
        people: 3,
        ..super::super::find::tests::label(&["Berg"])
    }
}

#[test]
fn a_private_photo_is_not_offered() {
    let s = Setup::new();
    let private = s.of_tour("private", Some("2026-05-01T12:00:00Z"));
    let child = s.of_tour("child", Some("2026-05-02T12:00:00Z"));
    let words = super::super::find::tests::label;
    let app = &s.place.app;
    app.set_photo_label(private, &words(&["Körper", "Haut", "Piercing"]))
        .unwrap();
    app.set_photo_label(child, &words(&["Kind", "Badewanne"]))
        .unwrap();
    assert_eq!(ids(&all(&s)), [child]);
}

#[test]
fn only_sure_persons_with_a_name_count_and_all_faces() {
    let s = Setup::new();
    let photo = s.of_tour("people", Some("2026-05-01T12:00:00Z"));
    let unsure = s.of_tour("unsure", Some("2026-05-02T12:00:00Z"));
    s.place.app.set_photo_label(photo, &label()).unwrap();
    let emma = s.is_on(photo, 1, "Emma");
    // One a little like Emma, whom Base would ask about, and a stranger.
    let asked = s.faces(unsure, &[face_of(1, 0.25), face_of(5, 1.0)])[0];
    crate::faces::tests::renew(&s.place, &s.accounts);
    let who = s.place.photos.faces.who(None).unwrap();
    let standing = who.people.named[&asked].standing;
    assert_eq!(standing, photo_library::Standing::Unsure);

    let offers = all(&s);
    let of = |id: Uuid| offers.photos.iter().find(|offer| offer.id == id).unwrap();
    assert_eq!(of(photo).persons, [emma]);
    assert_eq!(of(photo).faces, [face_of(1, 1.0).area]);
    assert_eq!(of(photo).people, 3);
    assert_eq!(of(photo).shows, Some(core_book::Shows::Landscape));
    assert!(of(unsure).persons.is_empty());
    assert_eq!((of(unsure).faces.len(), of(unsure).shows), (2, None));
    assert_eq!(offers.unlabelled, 1);

    // Right after the start nobody is known yet, but their faces are.
    s.place.photos.faces.close();
    let offers = all(&s);
    let faces: usize = offers.photos.iter().map(|offer| offer.faces.len()).sum();
    assert_eq!(faces, 3);
    assert!(offers.photos.iter().all(|offer| offer.persons.is_empty()));
}

/// Two runs over the same photos are to make the same calendar.
#[test]
fn the_faces_of_a_photo_have_one_order() {
    let s = Setup::new();
    let photo = s.of_tour("group", Some("2026-05-01T12:00:00Z"));
    let mut found: Vec<_> = (0..8).map(|n| face_of(n, 1.0)).collect();
    let [.., largest] = &mut found[..] else {
        unreachable!()
    };
    largest.area = [0.0, 0.5, 0.4, 0.4];
    let mut expected: Vec<_> = s.faces(photo, &found).into_iter().zip(&found).collect();
    // The largest first; of equal ones the id decides.
    expected.sort_by_key(|(id, face)| (face.area[2] < 0.3, *id));
    let expected: Vec<[f32; 4]> = expected.iter().map(|(_, face)| face.area).collect();
    for _ in 0..3 {
        s.place.photos.faces.close();
        assert_eq!(all(&s).photos[0].faces, expected, "read from the library");
        crate::faces::tests::renew(&s.place, &s.accounts);
        assert_eq!(all(&s).photos[0].faces, expected, "from memory");
    }
}

fn signed_in(name: &str) -> Setup {
    let (place, accounts) = Place::signed_in(name);
    Setup {
        accounts,
        ..Setup::of(place)
    }
}

#[test]
fn an_account_is_offered_only_its_own() {
    let s = signed_in("offers");
    let tour = s.of_tour("tour", Some("2026-05-01T12:00:00Z"));
    let (_, path) = s.folder("a", &["IMG-20260502-1.jpg"]);
    // Somebody else has the same photo in a folder that is not connected.
    let library = s.place.photos.library().unwrap();
    let kim = Some(Uuid::from_u128(0xb2));
    let gone = path.with_file_name("theirs");
    fs::create_dir(&gone).unwrap();
    let theirs = library.add_folder(kim, &gone).unwrap();
    fs::remove_dir(&gone).unwrap();
    let mine = sorted([tour, s.id(&path.join("IMG-20260502-1.jpg"))]);
    let offers = all(&s);
    assert_eq!((ids(&offers), offers.away.len()), (mine.to_vec(), 0));
    let sources = Sources {
        tours: false,
        folders: Some(vec![theirs]),
    };
    let offers = offers_at(&s, &sources, Period::All, "2026-12-29");
    assert_eq!((offers.photos.len(), offers.away.len()), (0, 0));

    s.switch(|app| app.lock());
    let photos = &s.place.photos;
    let locked = photos.offers(&s.place.app, &sources, &Period::All, &west(), 0);
    assert_eq!(code(locked), "not_signed_in");
    s.switch(|app| app.unlock(ALEX, PASSWORD));
    assert_eq!(all(&s).photos.len(), 2);
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn an_account_that_goes_meanwhile_is_offered_nothing() {
    let s = signed_in("offers-late");
    s.of_tour("tour", Some("2026-05-01T12:00:00Z"));
    let ask = |meanwhile: &dyn Fn()| {
        let (app, photos) = (&s.place.app, &s.place.photos);
        let (sources, all) = (Sources::default(), Period::All);
        photos.offers_while(app, &sources, &all, &west(), 0, meanwhile)
    };
    assert_eq!(ask(&|| {}).unwrap().photos.len(), 1);
    assert_eq!(code(ask(&|| s.switch(|app| app.lock()))), "busy");
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn nothing_private_is_in_the_debug_output() {
    let s = Setup::new();
    let (_, path) = s.folder("a", &["IMG-20260501-1.jpg"]);
    s.is_on(s.id(&path.join("IMG-20260501-1.jpg")), 1, "Emma");
    let offers = all(&s);
    assert_eq!(offers.photos[0].persons.len(), 1);
    let debug = format!("{offers:?}");
    for private in ["Emma", "IMG", ".jpg"] {
        assert!(!debug.contains(private), "{debug}");
    }
}
