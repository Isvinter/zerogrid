//! What is asked, of whom, and what is told of the rest.

use core_book::Shows;
use core_storage::{PhotoLabel, Scope, SyncFile};
use photo_library::Label;

use super::*;
use crate::{SourceError, gather_while};

const NOON: &str = "2026:06:10 12:00:00";

fn noon() -> Says<'static> {
    Says {
        taken: Some(NOON),
        ..Says::default()
    }
}

#[test]
fn a_photo_in_a_tour_and_a_folder_is_there_once() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let says = || Says {
        place: Some(HERE),
        ..noon()
    };
    // Twice in the tour, which happens.
    let first = s.attach(tour, "same.jpg", &says());
    s.attach(tour, "same.jpg", &says());
    let folder = s.folder("a", &[("same.jpg", says())]);
    let label = Label {
        kind: "landscape".into(),
        people: 2,
        words: vec!["Fels".into()],
        sentence: "Ein Fels.".into(),
        model: "gespielt:1b".into(),
        version: 1,
        made_at_ms: 1,
    };
    let in_folder = s.id("a", "same.jpg");
    assert!(s.library.set_label(None, in_folder, &label).unwrap());

    let mut asked = of_2026();
    asked.always_outdoor.insert(folder);
    let input = s.gather(&asked);
    assert_eq!(ids(&input), [first]);
    let photo = &input.photos[0];
    assert_eq!(photo.from, PhotoFrom::Tour(tour));
    assert_eq!(photo.words, ["Fels"]);
    assert_eq!(photo.sentence, "Ein Fels.");
    assert_eq!(photo.offer.people, 2);
    assert_eq!(photo.offer.shows, Some(Shows::Landscape));
    assert!(photo.always_outdoor);
    assert!(photo.offer.file.is_file());
    let [lat, lon] = photo.place.unwrap();
    assert!((lat - 47.0).abs() < 1e-6 && (lon - 11.0).abs() < 1e-6);
    assert_eq!(input.unlabelled, 0);
    assert_eq!(ids(&s.gather(&asked)), [first]);

    // The file of the tour is gone; the folder still has it.
    for (photo, _) in s.app.tour_photos().unwrap().photos {
        let print = photo_library::TourPrint::read(&s.app.photo_file(photo.media).unwrap());
        let print = print.unwrap();
        s.library.put_tour_print(None, photo.media, &print).unwrap();
        fs::remove_file(s.app.photo_file(photo.media).unwrap()).unwrap();
    }
    let input = s.gather(&asked);
    assert_eq!(ids(&input), [first]);
    assert_eq!(input.photos[0].offer.file, s.path("a").join("same.jpg"));
    assert_eq!(input.photos[0].from, PhotoFrom::Tour(tour));
    assert!(input.problems.is_empty(), "{:?}", input.problems);
}

#[test]
fn a_label_of_the_tour_comes_first_and_the_rest_is_counted() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let labelled = s.attach(tour, "a", &noon());
    let bare = s.attach(tour, "b", &noon());
    let label = PhotoLabel {
        // Of a newer version of Base.
        kind: "drone".into(),
        people: 0,
        words: vec!["Ski".into()],
        sentence: "Eine Piste.".into(),
        model: "gespielt:1b".into(),
        version: 1,
        made_at_ms: 1,
    };
    s.app.set_photo_label(labelled, &label).unwrap();
    s.folder("a", &[("c.jpg", noon())]);
    let input = s.gather(&of_2026());
    assert_eq!(of(&input, labelled).words, ["Ski"]);
    assert_eq!(of(&input, labelled).offer.shows, Some(Shows::Other));
    assert_eq!(of(&input, bare).offer.shows, None);
    assert_eq!((input.photos.len(), input.unlabelled), (3, 2));
}

#[test]
fn only_what_is_asked_for_is_there() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let flight = s.flight("2026-06-10", Some("2026-06-10T14:00:00Z"), Some(30));
    let of_tour = s.attach(tour, "tour", &noon());
    let of_flight = s.attach(flight, "flight", &noon());
    let a = s.folder("a", &[("a.jpg", noon())]);
    s.folder("b", &[("b.jpg", noon())]);
    let [of_a, of_b] = [("a", "a.jpg"), ("b", "b.jpg")].map(|(dir, file)| s.id(dir, file));

    let input = s.gather(&of_2026());
    assert_eq!(ids(&input), sorted([of_tour, of_flight, of_a, of_b]));
    let input = s.gather(&Asked {
        folders: Some(vec![a]),
        flights: false,
        ..of_2026()
    });
    assert_eq!(ids(&input), sorted([of_tour, of_a]));
    assert!(input.flights.is_empty());
    let input = s.gather(&Asked {
        folders: Some(Vec::new()),
        tours: false,
        ..of_2026()
    });
    assert_eq!((ids(&input), input.tours.len()), (vec![of_flight], 0));
    assert_eq!(input.flights.len(), 1);
}

#[test]
fn a_folder_that_is_not_connected_is_told() {
    let s = Setup::new();
    let a = s.folder("a", &[("a.jpg", noon())]);
    s.folder("b", &[("b.jpg", noon())]);
    fs::rename(s.path("b"), s.path("aside")).unwrap();
    let input = s.gather(&of_2026());
    assert_eq!(ids(&input), [s.id("a", "a.jpg")]);
    assert_eq!(
        input.problems,
        ["1 Fotoordner ist nicht angeschlossen, seine Fotos fehlen im Rückblick"]
    );
    // Of one that is not asked for, nothing is said.
    let only_a = Asked {
        folders: Some(vec![a]),
        ..of_2026()
    };
    assert!(s.gather(&only_a).problems.is_empty());
}

#[test]
fn what_is_missing_is_told_without_names() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let lost = s.attach(tour, "a", &noon());
    fs::remove_file(s.app.photo_file(lost).unwrap()).unwrap();
    let waits = s.walk("2026-06-12T08:00:00Z", 60);
    let other_year = s.walk("2025-06-12T08:00:00Z", 60);
    for tour in [waits, other_year] {
        let sql = "UPDATE tracks SET sections_json = NULL WHERE id = ?1";
        s.change(sql, tour);
    }
    let mut points = section(0, HERE, &[(4.0, 10)]);
    points.iter_mut().for_each(|point| point.time_ms = None);
    let planned = s.import(Activity::Hike, points);
    s.folder(
        "a",
        &[("a.jpg", Says::default()), ("b.jpg", Says::default())],
    );
    let input = s.gather(&of_2026());
    let tours: Vec<Uuid> = input.tours.iter().map(|tour| tour.id).collect();
    assert_eq!(tours, [tour], "{planned}");
    assert!(input.photos.is_empty());
    assert_eq!(
        input.problems,
        [
            "1 Tour hat noch keine Werte und fehlt im Rückblick",
            "1 Tour hat kein Datum und fehlt im Rückblick",
            "2 Fotos haben kein Datum und fehlen im Rückblick",
            "1 Foto fehlt auf diesem Rechner",
        ]
    );
}

/// As after a synchronisation that brought its values only.
#[test]
fn a_tour_whose_points_are_not_here_is_there_without_its_line() {
    let mut s = Setup::new();
    let alex = Uuid::from_u128(0xa1);
    s.sign_in(alex);
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let mut storage = Storage::open(&s.database()).unwrap();
    storage.set_scope(Scope::Owner(alex));
    let points = SyncFile {
        item: tour,
        role: "points".into(),
        sha256: [7; 32],
        size: 10,
        held: false,
        at_server: true,
        wanted: 1,
        failed: false,
    };
    storage.put_sync_file(&points).unwrap();
    let raw = Connection::open(s.database()).unwrap();
    let sql = "DELETE FROM track_points WHERE segment_id IN
                   (SELECT id FROM track_segments WHERE track_id = ?1)";
    assert!(raw.execute(sql, [tour]).unwrap() > 0);
    let photo = s.attach(tour, "a", &Says::default());
    let near = Says {
        taken: Some("2026:06:10 11:14:00"),
        place: Some(beside(HERE, 5000.0)),
        ..Says::default()
    };
    s.folder("a", &[("b.jpg", near)]);
    let input = s.gather(&of_2026());
    let found = &input.tours[0];
    assert_eq!((found.id, found.line.len()), (tour, 0));
    assert_eq!(found.start, clock("2026-06-10T10:00:00"));
    assert_eq!(found.end, clock("2026-06-10T11:00:00"));
    // Nobody can say how far from the tour that was.
    for id in [photo, s.id("a", "b.jpg")] {
        assert_eq!(of(&input, id).from, PhotoFrom::Tour(tour));
    }
    let told = "1 Tour ist ohne ihre Strecke im Rückblick, die noch nicht auf diesem Rechner ist";
    assert_eq!(input.problems, [told]);

    // Where its end was not stored, its sections know that too.
    s.change("UPDATE tracks SET ended_at = NULL WHERE id = ?1", tour);
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].end, clock("2026-06-10T11:00:00"));
    let before = s.gather(&from_to("2025-01-01", "2025-12-31"));
    assert_eq!((before.tours.len(), before.problems.len()), (0, 0));
}

#[test]
fn spoken_notes_have_a_text_or_are_told() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    let drive = s.ride("2026-06-11T08:00:00Z", &[(90.0, 60)]);
    for (track, file, text) in [
        (tour, "a.m4a", Some("Steil.")),
        (tour, "b.m4a", None),
        // Of one that is on no page, nothing is missing.
        (drive, "c.m4a", None),
    ] {
        fs::write(s.app.media_dir().join(file), "sound").unwrap();
        let spoken = MediaInput {
            kind: MediaKind::Voice,
            source: MediaSource::Spoken,
            file: Some(format!("media/{file}")),
            text: text.map(str::to_owned),
            time_ms: None,
            lat: None,
            lon: None,
        };
        s.app.add_track_media(track, None, spoken).unwrap();
    }
    let input = s.gather(&of_2026());
    assert_eq!(input.tours[0].notes, ["Steil."]);
    let told = "1 Sprachnotiz hat noch keinen Text und fehlt im Buch";
    assert_eq!(input.problems, [told]);
}

#[test]
fn a_tour_taken_over_that_does_not_count_is_not_there() {
    let s = Setup::new();
    let theirs = s.walk("2026-06-10T08:00:00Z", 60);
    s.attach(theirs, "a", &noon());
    s.change(
        "UPDATE tracks SET taken_from = 'Kim', counts = 0 WHERE id = ?1",
        theirs,
    );
    let input = s.gather(&of_2026());
    assert_eq!((input.tours.len(), input.photos.len()), (0, 0));
    assert!(input.problems.is_empty(), "{:?}", input.problems);
    s.app.set_track_counts(theirs, true).unwrap();
    let input = s.gather(&of_2026());
    assert_eq!((input.tours.len(), input.photos.len()), (1, 1));
}

#[test]
fn another_account_sees_nothing() {
    let mut s = Setup::new();
    let (alex, kim) = (Uuid::from_u128(0xa1), Uuid::from_u128(0xb2));
    s.sign_in(alex);
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    s.attach(tour, "a", &noon());
    s.flight("2026-06-10", None, Some(20));
    s.folder("a", &[("b.jpg", noon())]);
    s.folder("b", &[("c.jpg", noon())]);
    fs::rename(s.path("b"), s.path("aside")).unwrap();
    let mine = s.gather(&of_2026());
    assert_eq!((mine.tours.len(), mine.flights.len()), (1, 1));
    assert_eq!((mine.photos.len(), mine.problems.len()), (2, 1));

    let late = gather_while(&s.app, &s.library, &of_2026(), &zone, &|| {
        core_app::testing::open_account(&s.app, kim).unwrap_or_else(|_| s.app.lock().unwrap());
    });
    assert!(matches!(late, Err(SourceError::AccountChanged)), "{late:?}");

    s.sign_in(kim);
    assert_eq!(s.gather(&of_2026()), ReviewInput::default());
    s.app.lock().unwrap();
    let nobody = gather(&s.app, &s.library, &of_2026(), &zone);
    assert!(
        matches!(nobody, Err(SourceError::NotSignedIn)),
        "{nobody:?}"
    );
}

#[test]
fn nothing_at_all_is_an_empty_input() {
    let s = Setup::new();
    assert_eq!(s.gather(&of_2026()), ReviewInput::default());
}

/// The sums over the inputs are those of the statistics.
#[test]
fn the_values_are_those_of_the_statistics() {
    let s = Setup::new();
    s.walk("2026-06-10T08:00:00Z", 60);
    s.ride("2026-07-10T08:00:00Z", &[(20.0, 90)]);
    let input = s.gather(&of_2026());
    let query = core_stats::Query {
        period: None,
        previous: None,
        bars: Vec::new(),
        metric: core_stats::Metric::Distance,
    };
    let values: Vec<_> = input.tours.iter().map(|t| t.values.clone()).collect();
    assert_eq!(
        core_stats::tour_statistics(&values, &query),
        s.app.tour_statistics(&query).unwrap().statistics
    );
}

#[test]
fn nothing_private_is_in_the_debug_output() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 60);
    s.note(tour, "Geheimnotiz.", utc("2026-06-10T08:10:00Z"));
    let says = Says {
        place: Some(HERE),
        ..noon()
    };
    s.attach(tour, "a", &says);
    s.folder("geheim", &[("b.jpg", Says::default())]);
    fs::rename(s.path("geheim"), s.path("aside")).unwrap();
    let input = s.gather(&of_2026());
    let mut told = format!("{input:?} {:?} {:?}", input.tours, input.photos);
    // Ids are not private, and may have any digits.
    let known = [tour].into_iter().chain(ids(&input));
    for id in known {
        assert!(told.contains(&id.to_string()));
        told = told.replace(&id.to_string(), "");
    }
    let times = [input.tours[0].start.0, utc("2026-06-10T08:00:00Z")];
    let times = times.map(|ms| (ms / 1_000_000).to_string());
    let private = ["Geheim", "geheim", "jpg", "2026", "47", "11", "10:", "08:"];
    for private in private.into_iter().chain(times.iter().map(String::as_str)) {
        assert!(!told.contains(private), "{private}: {told}");
    }
    // Nothing has a fraction but places and values.
    assert!(!told.replace("..", "").contains('.'), "{told}");
    assert!(!input.problems.concat().contains("geheim"));
}

#[test]
fn what_is_asked_shows_neither_days_nor_folders() {
    let folder = Uuid::from_u128(0xf1);
    let asked = Asked {
        folders: Some(vec![folder]),
        always_outdoor: [folder].into(),
        ..of_2026()
    };
    assert_eq!(
        format!("{asked:?}"),
        "Asked { tours: true, flights: true, folders: Some(1), always_outdoor: 1, .. }"
    );
}
