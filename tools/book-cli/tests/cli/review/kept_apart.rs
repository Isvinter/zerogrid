//! Where a review is not written, and what it does not read.

use super::*;

#[test]
fn the_real_data_folder_is_refused() {
    let home = Home::new();
    let live = live(&home.path("xdg"));
    let before = snapshot(&live);
    for more in [&["--liste"][..], &["--ohne-modell", "-o", "a.pdf"]] {
        let args = ["rueckblick", "--jahr", "2025", "--art", "outdoor", "--data"];
        fails(
            &home.run(&[&args[..], &[text(&live)], more].concat()),
            REFUSED,
        );
    }
    assert_eq!(snapshot(&live), before);
    // Neither is anything written there.
    drop(open(&home.path("kopie")));
    let (inside, pdf) = (live.join("new"), live.join("a.pdf"));
    for more in [
        &["-o", text(&pdf)][..],
        &["-o", "a.pdf", "--work", text(&inside)],
        &["-o", "a.pdf", "--seiten", text(&inside)],
    ] {
        let args = ["--art", "outdoor", "--ohne-modell"];
        fails(&home.review(&[&args[..], more].concat()), REFUSED);
    }
    assert_eq!(snapshot(&live), before);
    fs::create_dir(home.path("leer")).unwrap();
    let args = [
        "--data", "leer", "--jahr", "2025", "--art", "outdoor", "--liste",
    ];
    fails(
        &home.run(&[&["rueckblick"], &args[..]].concat()),
        "outdoor.sqlite",
    );
}

#[test]
fn nothing_is_written_into_a_folder_with_photos() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    symlink(home.path("geheim-familie"), home.path("link")).unwrap();
    let before = snapshot(&home.path("geheim-familie"));
    for more in [
        &["-o", "geheim-familie/a.pdf"][..],
        &["-o", "link/a.pdf"],
        &["-o", "a.pdf", "--work", "link/neu"],
        &[
            "-o",
            "a.pdf",
            "--work",
            "arbeit",
            "--seiten",
            "geheim-familie/neu",
        ],
    ] {
        let args = ["--art", "outdoor", "--ohne-modell"];
        let o = home.review(&[&args[..], more].concat());
        fails(&o, "liegt in einem Ordner mit Fotos");
        assert_eq!(snapshot(&home.path("geheim-familie")), before);
        assert!(!home.path("a.pdf").exists() && !home.path("arbeit").exists());
    }
}

#[test]
fn a_work_folder_of_a_calendar_is_no_place_for_a_review() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    fs::create_dir(home.path("arbeit")).unwrap();
    fs::write(home.path("arbeit/work.json"), "{}").unwrap();
    let args = ["--art", "outdoor", "--ohne-modell", "-o", "a.pdf"];
    let o = home.review(&[&args[..], &["--work", "arbeit"]].concat());
    fails(&o, "neuer oder leerer Ordner");
    fs::write(home.path("arbeit/review-work.json"), "{").unwrap();
    let o = home.review(&[&args[..], &["--work", "arbeit"]].concat());
    fails(&o, "review-work.json");
}

/// A hard link is no link to look at: only its number tells it.
#[test]
fn a_copy_with_a_database_of_base_is_refused() {
    let home = Home::new();
    let live = live(&home.path("xdg"));
    for name in ["photos.sqlite", "photos.sqlite-wal", "outdoor.sqlite-wal"] {
        fs::write(live.join(name), "").unwrap();
    }
    let before = snapshot(&live);
    for name in ["photos.sqlite", "photos.sqlite-wal", "outdoor.sqlite-wal"] {
        let _ = fs::remove_dir_all(home.path("kopie"));
        drop(open(&home.path("kopie")));
        let _ = fs::remove_file(home.path("kopie").join(name));
        fs::hard_link(live.join(name), home.path("kopie").join(name)).unwrap();
        fails(&home.review(&["--art", "outdoor", "--liste"]), REFUSED);
        assert_eq!(snapshot(&live), before, "{name}");
    }
}

#[test]
fn nothing_is_written_into_the_copy() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    symlink(home.path("kopie"), home.path("link")).unwrap();
    let before = snapshot(&home.path("kopie"));
    for more in [
        &["-o", "kopie/a.pdf"][..],
        &["-o", "link/media/a.pdf"],
        &["-o", "a.pdf", "--work", "kopie/neu"],
        &["-o", "a.pdf", "--work", "link/neu/tief"],
        &["-o", "a.pdf", "--work", "arbeit", "--seiten", "link/neu"],
    ] {
        let args = ["--art", "outdoor", "--ohne-modell"];
        let o = home.review(&[&args[..], more].concat());
        fails(&o, "liegt in der Kopie des Datenordners");
        // Not even opened.
        assert_eq!(snapshot(&home.path("kopie")), before, "{more:?}");
        assert!(!home.path("a.pdf").exists() && !home.path("arbeit").exists());
    }
}

/// A copy keeps the links of the folder, and `media` may lie on another disk.
#[test]
fn nothing_is_written_where_links_of_the_copy_lead() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    fs::create_dir(home.path("platte")).unwrap();
    let media = home.path("platte/media");
    fs::rename(home.path("kopie/media"), &media).unwrap();
    symlink(&media, home.path("kopie/media")).unwrap();
    let args = ["--art", "outdoor", "--ohne-modell"];
    for more in [
        &["-o", "platte/media/a.pdf"][..],
        &["-o", "a.pdf", "--work", "platte/media/neu"],
        &["-o", "a.pdf", "--seiten", "platte/media"],
    ] {
        let o = home.review(&[&args[..], more].concat());
        fails(&o, "liegt in der Kopie des Datenordners");
        assert!(snapshot(&media).is_empty(), "{more:?}");
    }
    // Beside it there is room.
    succeeds(&home.review(&[&args[..], &["-o", "platte/a.pdf"]].concat()));
}

#[test]
fn photo_folders_of_others_are_kept_apart_too() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    fs::create_dir(home.path("geheim-fremd")).unwrap();
    let library = Library::open(&home.path("kopie")).unwrap();
    let other = Some(Uuid::now_v7());
    library
        .add_folder(other, &home.path("geheim-fremd"))
        .unwrap();
    drop(library);
    let args = ["--art", "outdoor", "--ohne-modell"];
    for more in [
        &["-o", "geheim-fremd/a.pdf"][..],
        &["-o", "a.pdf", "--work", "geheim-fremd/neu"],
        &["-o", "a.pdf", "--seiten", "geheim-fremd"],
    ] {
        let o = home.review(&[&args[..], more].concat());
        fails(&o, "liegt in einem Ordner mit Fotos");
        assert!(snapshot(&home.path("geheim-fremd")).is_empty());
    }
}

#[test]
fn nothing_is_written_through_links_in_the_work_folder() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let args = ["--art", "outdoor", "--ohne-modell", "--work", "arbeit"];
    let run = |pdf: &str| home.review(&[&args[..], &["-o", pdf]].concat());
    links_are_refused(&home, "review-work.json", &["photos"], &run);
}

/// As one to a disk that is not there any more. It does no harm, but only the user knows
/// that.
#[test]
fn a_link_of_the_copy_to_nowhere_is_told_as_such() {
    let home = Home::new();
    drop(open(&home.path("kopie")));
    symlink(home.path("fort"), home.path("kopie/alt")).unwrap();
    let o = home.review(&["--art", "outdoor", "--liste"]);
    fails(&o, "kopie/alt“ ist ein Link, der ins Leere führt");
    assert!(
        stderr(&o).contains("in der Kopie löschen"),
        "{}",
        stderr(&o)
    );
    fails(
        &home.run(&["tours", "--data", "kopie", "--list"]),
        "ins Leere",
    );
    fs::remove_file(home.path("kopie/alt")).unwrap();
    succeeds(&home.review(&["--art", "outdoor", "--liste"]));
}

#[test]
fn who_is_refused_learns_where_it_stands_how_to_make_a_copy() {
    let home = Home::new();
    let live = live(&home.path("xdg"));
    let of = |args: &[&str]| {
        let o = home.run(&[args, &["--data", text(&live)]].concat());
        fails(&o, REFUSED);
        stderr(&o)
    };
    let told = of(&[
        "rueckblick",
        "--jahr",
        "2025",
        "--art",
        "outdoor",
        "--liste",
    ]);
    assert!(told.contains("Abschnitt „Jahresrückblick“"), "{told}");
    let told = of(&["tours", "--list"]);
    assert!(told.contains("Abschnitt „Fotobuch“"), "{told}");
}
