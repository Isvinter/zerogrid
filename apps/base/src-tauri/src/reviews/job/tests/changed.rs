//! What there is now is not what the list was made from, or cannot be used.

use super::*;

/// The model talks, but of something else.
#[test]
fn photos_nobody_could_judge_are_told() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let server = ollama(vec![("m", sees())], |_| says("Hm.").into());
    let settings = settings(server.address());
    let how = How {
        models: Some(&settings),
        ..PLAIN
    };
    year.run(&year.begin(id), &how);
    let (stage, remarks) = year.state(id);
    assert_eq!(stage, DONE, "{remarks:?}");
    let told = "Das Modell hat zu keinem der Fotos eine brauchbare Antwort gegeben.";
    assert!(remarks.iter().any(|remark| remark == told), "{remarks:?}");
    let review = year.reviews().store.review(id).unwrap();
    assert!(review.photos.is_empty());
}

/// Neither what is stored of a run nor what it tells the terminal names somebody, a
/// place or a file.
#[test]
fn what_a_run_tells_is_not_private() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = with_a_word(&year);
    let away = year.path.with_file_name("Emma und Paul");
    fs::rename(&year.path, &away).unwrap();
    let started = year.begin(id);
    let mut told = format!("{started:?}");
    year.run(&started, &PLAIN);
    let (_, remarks) = year.state(id);
    assert!(!remarks.is_empty());
    told += &remarks.join(" ");
    let copies = year.reviews().store.folder(id).join("review.json");
    fs::write(copies, b"Pilze").unwrap();
    let broken = year.reviews().review(year.scope(), id).unwrap_err();
    told += &format!("{broken:?}{}", broken.message);
    let dir = year.s.place.dir.to_str().unwrap();
    for private in [dir, "IMG-", ".jpg", "Pilze", "Emma", "Paul"] {
        assert!(!told.contains(private), "{private}: {told}");
    }
}

#[test]
fn a_tour_deleted_since_the_list_is_missing_and_told() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let before = year.reviews().store.outline(id).unwrap();
    let app = &year.s.place.app;
    app.delete_track(year.hikes[0]).unwrap();
    // As long as there is no book the list stays as the user left it.
    let tell = stopping(&year, "photos", 3);
    year.run(
        &year.begin(id),
        &How {
            tell: &tell,
            ..PLAIN
        },
    );
    assert!(year.reviews().store.outline(id).unwrap() == before);
    assert!(year.list(id).outdated);

    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    assert_eq!((stage, &*remarks[0]), (DONE, RENEWED));
    let list = year.reviews().store.outline(id).unwrap();
    assert!(list.made_from != before.made_from);
    assert_eq!(list.outline.chapters[1].days.len(), 3);
    let review = year.reviews().store.review(id).unwrap();
    assert!(review.chapters[1].values.starts_with("3 Touren"));
}

#[test]
fn a_folder_that_is_unplugged_is_told_and_the_rest_is_made() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let away = year.path.with_file_name("away");
    fs::rename(&year.path, &away).unwrap();
    year.run(&year.begin(id), &PLAIN);
    fs::rename(&away, &year.path).unwrap();
    let (stage, remarks) = year.state(id);
    assert_eq!(stage, DONE);
    let told = "1 Fotoordner ist nicht angeschlossen, seine Fotos fehlen im Rückblick";
    assert!(remarks.iter().any(|remark| remark == told), "{remarks:?}");
}

#[test]
fn if_all_is_gone_there_is_no_book() {
    let year = Year::new();
    let id = year.composed();
    let app = &year.s.place.app;
    for tour in year.hikes.iter().chain(&year.rides) {
        app.delete_track(*tour).unwrap();
    }
    let library = year.s.place.photos.library().unwrap();
    for folder in library.folders(None).unwrap() {
        library.remove_folder(None, folder.id).unwrap();
    }
    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    assert_eq!((stage, &*remarks[0]), (FAILED, NOTHING));
    assert!(year.reviews().store.review(id).is_err());
}

#[test]
fn maps_that_cannot_be_read_are_told_and_the_book_is_made() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let regions = year.s.place.dir.join("regions");
    fs::remove_dir_all(&regions).unwrap();
    fs::write(&regions, b"x").unwrap();
    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    assert_eq!(stage, DONE);
    let told = "Die Karten lassen sich nicht lesen";
    assert!(remarks.iter().any(|remark| remark.starts_with(told)));
}

#[test]
fn another_sport_is_told_and_counts_in_the_book() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let app = &year.s.place.app;
    app.set_track_activity(year.rides[0], Activity::Longboard)
        .unwrap();
    assert!(year.list(id).outdated);
    year.run(&year.begin(id), &PLAIN);
    let review = year.reviews().store.review(id).unwrap();
    let sports: Vec<&str> = review.numbers.rows.iter().map(|row| &*row.name).collect();
    assert!(sports.contains(&"Longboard"), "{sports:?}");
}
