//! The command that makes a photo calendar.

use super::*;

const BEGIN: [&str; 4] = ["--begin", "2028-01", "--land", "bayern"];

/// A photo for each month of 2027 but February, three for August, and one
/// without a date.
fn year_folder(home: &Home) -> PathBuf {
    let dir = home.path("Familie");
    fs::create_dir(&dir).unwrap();
    let days = [1, 3, 4, 5, 6, 7, 8, 8, 8, 9, 10, 11, 12];
    for (i, month) in (0_u32..).zip(days) {
        let time = format!("2027:{month:02}:{:02} 10:00:00", i + 1);
        photo(&dir.join(format!("geheim-{i}.jpg")), i, Some(&time));
    }
    photo(&dir.join("geheim-ohne.jpg"), 20, None);
    dir
}

impl Home {
    fn calendar(&self, folder: &Path, more: &[&str]) -> Output {
        let args = [&["calendar", text(folder)][..], &BEGIN, more].concat();
        self.run(&args)
    }
}

#[test]
fn a_folder_becomes_a_calendar() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    fs::write(folder.join("geheim-kaputt.jpg"), "no picture").unwrap();
    for other in ["geheim.DNG", "geheim.mov", "b.mov", "geheim.gpx"] {
        fs::write(folder.join(other), "").unwrap();
    }
    fs::create_dir(folder.join("Unterordner")).unwrap();
    photo(
        &folder.join("Unterordner/x.jpg"),
        30,
        Some("2027:02:03 10:00:00"),
    );
    let before = snapshot(&folder);
    fs::create_dir(home.path("out")).unwrap();
    let more = ["--plain", "-o", "out/kalender.pdf", "--sheets", "seiten"];
    let o = home.calendar(&folder, &more);
    succeeds(&o);
    let pdf = fs::read(home.path("out/kalender.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert_eq!(snapshot(&home.path("out")).len(), 1);
    let sheets: Vec<PathBuf> = snapshot(&home.path("seiten")).into_keys().collect();
    assert_eq!(sheets.len(), 13);
    assert!(sheets[0].ends_with("00-deckblatt.jpg"), "{sheets:?}");
    assert!(sheets[12].ends_with("12-2028-12.jpg"), "{sheets:?}");
    let page = image::open(&sheets[1]).unwrap();
    assert_eq!((page.width(), page.height()), (1754, 1240));

    let told = stdout(&o);
    for part in [
        "Gefunden: 13 Fotos mit Datum",
        // No faces are looked for.
        "--faces",
        "Fertig: out/kalender.pdf (13 Seiten",
        "  Nicht dabei, weil ein Aufnahmedatum fehlt: 2 Fotos.",
        "  Nicht dabei, weil ein Kalender dieses Format nicht kennt: 3 Bilder oder Videos (.dng, .mov).",
        "Zu grob für einen guten Druck (unter 150 dpi):",
        "  August 2028: ",
        "Gedauert hat es:",
        "  Kopieren und Messen: ",
        "  Seiten setzen: ",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    assert!(!told.contains("Bewerten"), "{told}");
    assert!(!told.contains("Buch") && !told.contains("gpx"), "{told}");
    // Neither names of photos nor where they are.
    assert!(
        !told.contains("geheim") && !told.contains("Familie"),
        "{told}"
    );
    assert_eq!(stderr(&o), "");
    assert_eq!(snapshot(&folder), before);
}

#[test]
fn a_named_folder_is_gone_on_with() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let server = ollama();
    let address = server.address();
    let make = |pdf: &str, more: &[&str]| {
        let args = ["-o", pdf, "--work", "arbeit"];
        let o = home.calendar(&folder, &[&args, more].concat());
        succeeds(&o);
        stdout(&o)
    };
    let photos = || snapshot(&home.path("arbeit/photos"));
    let with_model = ["--ollama", address.as_str()];
    let told = make("a.pdf", &with_model);
    assert!(told.contains("  Bewerten: "), "{told}");
    let model = server.sent(CHAT)[0]["model"].clone();
    assert_eq!(model, "gemma4:31b:local");
    let (asked, copied) = (server.sent(CHAT).len(), photos());
    let judged = home.json("arbeit/calendar.json");
    assert_eq!(copied.len(), 13);

    make("b.pdf", &with_model);
    assert_eq!(server.sent(CHAT).len(), asked);
    assert_eq!(photos(), copied);
    assert_eq!(home.json("arbeit/calendar.json"), judged);
    let pdf = |name: &str| fs::read(home.path(name)).unwrap();
    assert!(pdf("a.pdf") == pdf("b.pdf"));

    // Without a model the marks do not count, but another run still has them.
    let requests = server.requests();
    make("c.pdf", &["--plain"]);
    assert_eq!(server.requests(), requests);
    let work = home.json("arbeit/work.json");
    let marks = |model: &str| work["marks"][model].as_object().map(|marks| marks.len());
    assert_eq!((marks("gemma4:31b"), marks("other")), (Some(13), None));
    assert_eq!(photos(), copied);
    make("d.pdf", &[&with_model[..], &["--model", "other"]].concat());
    let work = home.json("arbeit/work.json");
    assert_eq!(work["marks"].as_object().unwrap().len(), 2);
}

#[test]
fn a_folder_of_something_else_is_no_place_to_work_in() {
    let home = Home::new();
    let folder = year_folder(&home);
    let before = snapshot(&folder);
    let args = ["--plain", "-o", "a.pdf", "--work", text(&folder)];
    fails(&home.calendar(&folder, &args), "Ordner mit den Fotos");
    let other = home.path("andere");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("brief.txt"), "").unwrap();
    for option in ["--work", "--sheets"] {
        let args = ["--plain", "-o", "a.pdf", option, "andere"];
        fails(&home.calendar(&folder, &args), "neuer oder leerer Ordner");
    }
    fs::create_dir(home.path("arbeit")).unwrap();
    fs::write(home.path("arbeit/work.json"), "{").unwrap();
    let args = ["--plain", "-o", "a.pdf", "--work", "arbeit"];
    fails(&home.calendar(&folder, &args), "work.json");
    assert_eq!(snapshot(&folder), before);
    assert!(!home.path("a.pdf").exists());
}

#[test]
fn nothing_is_written_into_the_folder_with_the_photos() {
    let home = Home::new();
    let folder = year_folder(&home);
    fs::create_dir(folder.join("Unterordner")).unwrap();
    // A link that leads there, and one there that leads away.
    symlink(folder.join("Unterordner"), home.path("link")).unwrap();
    symlink(home.path("weg.pdf"), folder.join("weg.pdf")).unwrap();
    symlink(&folder, home.path("fotos")).unwrap();
    let before = snapshot(&folder);
    for more in [
        &["-o", "Familie/a.pdf"][..],
        &["-o", "Familie/Unterordner/a.pdf"],
        &["-o", "link/a.pdf"],
        &["-o", "Familie/weg.pdf", "--force"],
        &["-o", "a.pdf", "--work", "Familie/neu"],
        &["-o", "a.pdf", "--work", "Familie/Unterordner"],
        &["-o", "a.pdf", "--work", "link/neu/tief"],
        &["-o", "a.pdf", "--sheets", "Familie/neu"],
        &["-o", "a.pdf", "--sheets", "link"],
        // The PDF and the work are fine, but nothing of it is begun.
        &["-o", "a.pdf", "--work", "arbeit", "--sheets", "link/neu"],
    ] {
        for photos in [folder.clone(), home.path("fotos")] {
            let more = [more, &["--plain"]].concat();
            fails(&home.calendar(&photos, &more), "Ordner mit den Fotos");
        }
        assert_eq!(snapshot(&folder), before, "{more:?}");
        assert!(!home.path("a.pdf").exists() && !home.path("arbeit").exists());
    }
}

#[test]
fn the_copies_of_an_earlier_run_are_no_photos_for_the_same_one() {
    let home = Home::new();
    let folder = home.path("arbeit/photos");
    fs::create_dir_all(&folder).unwrap();
    fs::write(home.path("arbeit/work.json"), "{}").unwrap();
    let args = ["--plain", "-o", "a.pdf", "--work", "arbeit"];
    fails(&home.calendar(&folder, &args), "Ordner mit den Fotos");
}

#[test]
fn own_days_are_in_the_calendar() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = home.path("Fotos");
    fs::create_dir(&folder).unwrap();
    photo(&folder.join("a.jpg"), 1, Some("2027:06:01 10:00:00"));
    let mut days = vec![
        json!({"text": "Emma", "month": 8, "day": 21, "kind": {"birthday": {"born": 2025}}}),
        json!({"text": "Opa", "month": 2, "day": 29, "kind": {"birthday": {}}}),
        json!({"text": "Umzug", "month": 3, "day": 1, "kind": {"once": 2028}}),
        json!({"text": "Jahrestag", "month": 5, "day": 9, "kind": "yearly"}),
    ];
    for day in 1..=20 {
        let text = format!("Ein recht langer Eintrag {day}");
        days.push(json!({"text": text, "month": 12, "day": day, "kind": "yearly"}));
    }
    fs::write(home.path("tage.json"), Json::from(days).to_string()).unwrap();
    let args = ["--plain", "-o", "a.pdf", "--work", "arbeit"];
    let o = home.calendar(&folder, &[&args[..], &["--days", "tage.json"]].concat());
    succeeds(&o);
    let told = stdout(&o);
    let (_, missing) = told.split_once("Nicht in der Leiste:").unwrap();
    assert!(
        missing.contains("  Dezember 2028, 20.: Ein recht langer Eintrag 20 (kein Platz)"),
        "{told}"
    );
    assert!(told.contains("Ohne Foto geblieben: "), "{told}");
    let calendar = home.json("arbeit/calendar.json");
    assert_eq!(calendar["own"].as_array().unwrap().len(), 24);
    assert_eq!(calendar["own"][0]["kind"]["birthday"]["born"], 2025);
    assert_eq!(calendar["holidays"]["land"], "bayern");
    // Ticked at first in Bayern.
    assert_eq!(
        calendar["holidays"]["regional"],
        json!(["mariae_himmelfahrt"])
    );
}

#[test]
fn days_that_make_no_sense_are_refused() {
    let home = Home::new();
    let folder = year_folder(&home);
    let args = ["--plain", "-o", "a.pdf", "--days", "tage.json"];
    fails(&home.calendar(&folder, &args), "tage.json");
    let day = |text: &str, month: u8, day: u8| {
        json!([{"text": text, "month": month, "day": day, "kind": "yearly"}]).to_string()
    };
    for (content, says) in [
        ("[\n{\"text\": \"Emma\"}]".to_owned(), "Zeile 2"),
        ("Emma".to_owned(), "Zeile 1"),
        (day("Emma", 2, 30), "Eintrag 1"),
        (day("Emma", 13, 1), "Eintrag 1"),
        (day(" ", 1, 1), "Eintrag 1"),
    ] {
        fs::write(home.path("tage.json"), content).unwrap();
        let o = home.calendar(&folder, &args);
        fails(&o, says);
        assert!(!stderr(&o).contains("Emma"), "{}", stderr(&o));
    }
}

#[test]
fn a_wrong_call_for_a_calendar_is_explained_in_german() {
    let home = Home::new();
    let plain = ["calendar", "x", "-o", "a.pdf", "--plain"];
    for (more, says) in [
        (&[][..], "--begin"),
        (&["--begin", "2028-13"], "2028-01"),
        (&["--begin", "Januar"], "2028-01"),
        (&["--begin", "2028-01", "--land", "atlantis"], "Bundesland"),
        (&["--begin", "2028-01", "--person", "0"], "ab 1"),
        (&["--begin", "2028-01", "--person", "2"], "--faces"),
        (&["--begin", "2028-01", "--model", "a"], "--plain"),
    ] {
        let o = home.run(&[&plain[..], more].concat());
        assert_eq!(o.status.code(), Some(2), "{more:?}: {}", stderr(&o));
        let err = stderr(&o);
        assert!(err.starts_with("Fehler: ") && err.contains(says), "{err}");
        assert!(!err.contains("error") && !err.contains("Usage"), "{err}");
    }
}

#[test]
fn the_example_for_the_pdf_is_a_calendar() {
    let home = Home::new();
    let folder = year_folder(&home);
    for args in [&["--plain"][..], &["--plain", "-o", "a.jpg"]] {
        let o = home.calendar(&folder, args);
        fails(&o, "kalender.pdf");
        assert!(!stderr(&o).contains("buch"), "{}", stderr(&o));
    }
}

#[test]
fn a_land_can_be_written_as_people_do() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = home.path("Fotos");
    fs::create_dir(&folder).unwrap();
    photo(&folder.join("a.jpg"), 1, Some("2027:06:01 10:00:00"));
    for (i, (land, known)) in [
        (Some("Baden-Württemberg"), json!("baden_wuerttemberg")),
        (Some("thueringen"), json!("thueringen")),
        (None, Json::Null),
    ]
    .into_iter()
    .enumerate()
    {
        let (pdf, work) = (format!("{i}.pdf"), format!("arbeit{i}"));
        let mut args = vec!["calendar", text(&folder), "--begin", "2027-07", "--plain"];
        args.extend(["-o", &pdf, "--work", &work]);
        args.extend(land.iter().flat_map(|land| ["--land", land]));
        succeeds(&home.run(&args));
        let calendar = home.json(&format!("{work}/calendar.json"));
        assert_eq!(calendar["holidays"]["land"], known);
        assert_eq!(calendar["title"], "2027/28");
    }
}

#[test]
fn a_model_of_faces_that_is_none_is_refused_before_any_work() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    fs::write(home.path("other.onnx"), "no model").unwrap();
    for (file, says) in [("missing.onnx", "missing.onnx"), ("other.onnx", "AuraFace")] {
        let args = ["--plain", "-o", "a.pdf", "--faces", file];
        fails(&home.calendar(&folder, &args), says);
    }
}

#[test]
fn without_ollama_a_calendar_can_be_made_plain() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let nobody = Nobody::new();
    let args = ["-o", "a.pdf", "--ollama", &nobody.address()];
    fails(&home.calendar(&folder, &args), "--plain");
}

#[test]
fn without_a_photo_with_a_date_there_is_no_calendar() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = home.path("Fotos");
    fs::create_dir(&folder).unwrap();
    let args = ["--plain", "-o", "a.pdf"];
    fails(&home.calendar(&folder, &args), "kein Foto");
    photo(&folder.join("a.jpg"), 1, None);
    fails(&home.calendar(&folder, &args), "kein Foto");
    let broken = "\u{FFFD}no picture";
    fs::write(folder.join("b.jpg"), broken).unwrap();
    fails(&home.calendar(&folder, &args), "kein Foto");
    fs::write(folder.join("c.dng"), "").unwrap();
    let o = home.calendar(&folder, &args);
    for why in ["1 Bild oder Video (.dng)", "2 Fotos"] {
        fails(&o, why);
    }
    fails(&home.calendar(Path::new("missing"), &args), "missing");
    assert!(!home.path("a.pdf").exists());
}

#[test]
fn a_calendar_keeps_away_from_the_folder_of_base() {
    let home = Home::new();
    let folder = year_folder(&home);
    let live = live(&home.path("xdg"));
    let before = snapshot(&live);
    let (inside, pdf) = (live.join("new"), live.join("a.pdf"));
    for args in [
        &["-o", text(&pdf)][..],
        &["-o", "a.pdf", "--work", text(&inside)],
        &["-o", "a.pdf", "--sheets", text(&inside)],
    ] {
        let args = [args, &["--plain"]].concat();
        fails(&home.calendar(&folder, &args), REFUSED);
    }
    let args = ["-o", "a.pdf", "--plain"];
    fails(&home.calendar(&live.join("media"), &args), REFUSED);
    assert_eq!(snapshot(&live), before);
}

#[test]
fn a_calendar_is_not_written_through_links_in_its_work_folder() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let args = ["--plain", "--work", "arbeit"];
    let run = |pdf: &str| home.calendar(&folder, &[&args[..], &["-o", pdf]].concat());
    links_are_refused(&home, "work.json", &["photos", "faces"], &run);
}

#[test]
fn a_photo_the_model_failed_at_is_judged_again() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let run = |server: &Server, pdf: &str| {
        let address = server.address();
        let args = ["--work", "arbeit", "--ollama", &address, "-o", pdf];
        succeeds(&home.calendar(&folder, &args));
        let marks = home.json("arbeit/work.json")["marks"]["gemma4:31b"].clone();
        marks
            .as_object()
            .unwrap()
            .values()
            .filter(|mark| !mark.is_null())
            .count()
    };
    let useless = Server::ollama(sees(), |_| says("Nein.").into());
    assert_eq!(run(&useless, "a.pdf"), 0);
    let good = Server::ollama(sees(), super::review::reviews);
    assert_eq!(run(&good, "b.pdf"), 13);
}
