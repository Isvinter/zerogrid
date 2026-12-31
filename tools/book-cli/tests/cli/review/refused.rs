//! What a review refuses, and what it says when something is missing.

use super::*;

#[test]
fn a_year_without_anything_says_what_is_missing() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let before = home.without_databases();
    for kind in ["outdoor", "familie", "gemischt"] {
        let args = [
            "--data",
            "kopie",
            "--jahr",
            "2019",
            "--art",
            kind,
            "--ohne-modell",
        ];
        let more = ["-o", "a.pdf", "--work", "arbeit"];
        let o = home.run(&[&["rueckblick"], &args[..], &more].concat());
        fails(&o, "Für einen Rückblick auf 2019 ist nichts da.");
        let why = "In diesem Zeitraum gibt es nicht genug für ein Kapitel";
        assert!(stderr(&o).contains(why), "{}", stderr(&o));
        // Nobody can say how many pages nothing has.
        let o = home.run(&[
            "rueckblick",
            "--data",
            "kopie",
            "--jahr",
            "2019",
            "--art",
            kind,
            "--liste",
        ]);
        succeeds(&o);
        let first = stdout(&o).lines().next().unwrap().to_owned();
        assert!(first.ends_with("· 0 Kapitel"), "{first}");
    }
    assert_eq!(
        changed(&before, &home.without_databases()),
        Vec::<PathBuf>::new()
    );
}

/// As one that is made for a photo book.
#[test]
fn a_copy_without_photo_folders_and_maps_is_told() {
    let home = Home::new();
    drop(open(&home.path("kopie")));
    for _ in 0..2 {
        let o = home.review(&["--art", "outdoor", "--liste"]);
        succeeds(&o);
        let told = stdout(&o);
        for part in [
            "In der Kopie fehlt photos.sqlite",
            "In der Kopie sind keine Karten",
        ] {
            assert!(told.contains(part), "{part}: {told}");
        }
        // Else the next run would not know it any more.
        assert!(!home.path("kopie/photos.sqlite").exists());
    }
    // One of these is there.
    year(&home);
    let o = home.review(&["--art", "outdoor", "--liste"]);
    assert!(!stdout(&o).contains("photos.sqlite"), "{}", stdout(&o));
}

#[test]
fn keywords_that_make_no_sense_are_refused() {
    let home = Home::new();
    year(&home);
    let list = || {
        let args = ["--art", "gemischt", "--liste", "--stichworte", "worte.txt"];
        home.review(&args)
    };
    fails(&list(), "worte.txt");
    for (content, says) in [
        ("1: gut\nEmma war da", "Zeile 2"),
        ("0: Emma war da", "Zeile 1"),
        ("1:  ", "Zeile 1"),
        ("\n9: Emma war da", "Ein Kapitel 9 gibt es nicht"),
        ("2: Emma war da", "Kapitel 2 ist ein Monat"),
    ] {
        fs::write(home.path("worte.txt"), content).unwrap();
        let o = list();
        fails(&o, says);
        assert!(!stderr(&o).contains("Emma"), "{}", stderr(&o));
    }
    fs::write(home.path("worte.txt"), "1: Regen: viel\n").unwrap();
    succeeds(&list());
}

#[test]
fn a_wrong_call_for_a_review_is_explained_in_german() {
    let home = Home::new();
    let year = ["rueckblick", "--data", "x", "--jahr", "2025"];
    let outdoor = [&year[..], &["--art", "outdoor"]].concat();
    let own = |args: &[&'static str]| {
        ["rueckblick", "--data", "x"]
            .iter()
            .chain(args)
            .copied()
            .collect()
    };
    let cases: [(Vec<&str>, &str); 8] = [
        (year.to_vec(), "--art"),
        (own(&["--art", "outdoor"]), "--jahr"),
        (
            own(&["--jahr", "bald", "--art", "outdoor"]),
            "zum Beispiel 2025",
        ),
        (own(&["--jahr", "2025", "--art", "alles"]), "alles"),
        ([&outdoor[..], &["--umfang", "riesig"]].concat(), "riesig"),
        ([&outdoor[..], &["--person", "0"]].concat(), "ab 1"),
        (
            [&outdoor[..], &["--ohne-modell", "--foto-modell", "a"]].concat(),
            "--ohne-modell",
        ),
        (
            [&outdoor[..], &["--liste", "-o", "a.pdf"]].concat(),
            "--liste",
        ),
    ];
    for (args, says) in cases {
        let o = home.run(&args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", stderr(&o));
        let err = stderr(&o);
        assert!(err.starts_with("Fehler: ") && err.contains(says), "{err}");
        assert!(!err.contains("error") && !err.contains("Usage"), "{err}");
    }
    // The example for the PDF is a review.
    drop(open(&home.path("kopie")));
    fails(
        &home.review(&["--art", "outdoor", "--ohne-modell"]),
        "rueckblick.pdf",
    );
}

#[test]
fn without_ollama_a_review_can_be_made_without_a_model() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let nobody = Nobody::new();
    let args = [
        "--art",
        "outdoor",
        "-o",
        "a.pdf",
        "--ollama",
        &nobody.address(),
    ];
    fails(&home.review(&args), "--ohne-modell");
}

#[test]
fn of_several_accounts_one_is_chosen() {
    let home = Home::new();
    with_accounts(&home, &["alex", "kim"], "http://127.0.0.1:9", None);
    let args = [
        "rueckblick",
        "--data",
        "copy",
        "--jahr",
        "2013",
        "--art",
        "outdoor",
        "--liste",
    ];
    fails(&home.run(&args), "--login");
    succeeds(&home.run(&[&args[..], &["--login", "alex"]].concat()));
}
