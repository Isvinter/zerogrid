//! The command that makes the review of a year.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use face_prints::{DIM, Print};
use photo_library::{Label, Library, NewFace, ReadEnd, Verdict, print_of};

use super::*;

#[path = "review/refused.rs"]
mod refused;

const YEAR: [&str; 5] = ["rueckblick", "--data", "kopie", "--jahr", "2025"];
const HOME: [f64; 2] = [47.0, 11.0];
const TOLD: &str = "Früh ging es los, und an jedem dieser Tage war der Weg ein anderer. \
    Am Ende war alles geschafft, und die Schuhe standen wieder still neben der Tür.";

/// A ride of 24 km to the north, from 8 to 10 on a day of August.
fn ride(day: u32) -> String {
    let from = 48.0 + f64::from(day) / 5.0;
    let points = (0..=120).map(|minute| {
        let lat = from + f64::from(minute) * 0.2 / 111.195;
        format!(
            r#"<trkpt lat="{lat}" lon="11"><ele>{}</ele><time>2025-08-{day:02}T{:02}:{:02}:00Z</time></trkpt>"#,
            500 + minute,
            8 + minute / 60,
            minute % 60
        )
    });
    let points: String = points.collect();
    format!(
        r#"<gpx version="1.1"><trk><name>Geheimtour</name><type>cycling</type><trkseg>{points}</trkseg></trk></gpx>"#
    )
}

/// The label of a photo as a model gave it.
fn shows(kind: &str, people: u32, word: &str) -> Label {
    Label {
        kind: kind.into(),
        people,
        words: vec![word.into()],
        sentence: "Geheimsatz.".into(),
        model: "m".into(),
        version: 1,
        made_at_ms: 0,
    }
}

/// A copy of a data folder: four days by bike in August with photos, the family in
/// October, and views at home that are in no chapter. Emma is on two photos of the
/// family. The photos lie in two folders beside the copy.
fn year(home: &Home) {
    let data = home.path("kopie");
    let app = open(&data);
    for day in 3..=6 {
        app.import_gpx(&ride(day), None).unwrap();
    }
    drop(app);
    let library = Library::open(&data).unwrap();
    let (away, family) = (home.path("geheim-unterwegs"), home.path("geheim-familie"));
    fs::create_dir(&away).unwrap();
    fs::create_dir(&family).unwrap();
    let mut seed = 0;
    let mut add = |folder: &Path, time: String, place: [f64; 2]| {
        seed += 1;
        let file = folder.join(format!("geheim-{seed}.jpg"));
        photo_at(&file, seed, Some(&time), Some(place));
        file
    };
    let mut views = Vec::new();
    for day in 3..=6_u32 {
        for minute in [0, 25, 50] {
            let lat = 48.0 + f64::from(day) / 5.0 + f64::from(minute) * 0.2 / 111.195;
            let time = format!("2025:08:{day:02} 08:{minute:02}:00");
            views.push(add(&away, time, [lat, 11.0]));
        }
    }
    for day in 1..=6 {
        views.push(add(&away, format!("2025:11:{day:02} 12:00:00"), HOME));
    }
    let people = (0..5).map(|i| add(&family, format!("2025:10:03 1{i}:00:00"), HOME));
    let people: Vec<PathBuf> = people.collect();
    for folder in [&away, &family] {
        let folder = library.add_folder(None, folder).unwrap();
        let stop = AtomicBool::new(false);
        let end = library.read_folder(None, folder, &[], &stop, &|_| {});
        assert_eq!(end.unwrap(), ReadEnd::Done);
    }
    let label = |file: &Path, label: Label| {
        let print = print_of(file).unwrap();
        let photo = library.content_with(None, &print).unwrap().unwrap();
        assert!(library.set_label(None, photo.id, &label).unwrap());
    };
    // On each day by bike something that a chapter tells of.
    let seen = ["Fluss", "Murmeltier", "Wasserfall", "See"].iter();
    let seen = seen.flat_map(|word| [word; 3]).chain([&"Himmel"; 6]);
    for (file, word) in views.iter().zip(seen) {
        label(file, shows("landscape", 0, word));
    }
    people
        .iter()
        .for_each(|f| label(f, shows("people", 1, "Kind")));
    let emma = library.person_named(None, "Emma").unwrap();
    library.set_faces_on(None, true).unwrap();
    for file in &people[..2] {
        let mut values = [0_i16; DIM];
        values[1] = i16::MAX;
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let face = NewFace {
            area: [0.4, 0.3, 0.1, 0.1],
            width_px: 120,
            score: 0.9,
            print: Print::from_bytes(&bytes).unwrap(),
            picture: Vec::new(),
        };
        let print = print_of(file).unwrap();
        let faces = library.put_faces(None, &print, 1, &[face]).unwrap();
        library
            .decide(None, &[(faces[0], Verdict::Is(emma))])
            .unwrap();
    }
}

impl Home {
    fn review(&self, more: &[&str]) -> Output {
        self.run(&[&YEAR[..], more].concat())
    }

    /// All but the databases of the copy and the place for previews, which its opening
    /// may bring up to date.
    fn without_databases(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let all = snapshot(&self.path("")).into_iter();
        let is_database = |path: &Path| {
            let own = [".sqlite", "photo-previews"];
            own.iter().any(|own| text(path).contains(own))
        };
        let all = all.filter(|(path, _)| !is_database(path));
        all.map(|(path, (content, _))| (path, content)).collect()
    }
}

/// Which files are new, gone or others now.
fn changed(before: &BTreeMap<PathBuf, Vec<u8>>, now: &BTreeMap<PathBuf, Vec<u8>>) -> Vec<PathBuf> {
    let all = before.keys().chain(now.keys());
    let mut changed: Vec<PathBuf> = all
        .filter(|path| before.get(*path) != now.get(*path))
        .cloned()
        .collect();
    changed.dedup();
    changed
}

/// Answers all that is asked for a review.
fn reviews(request: &Request) -> Reply {
    let order = request.body.to_string();
    let text = if order.contains("Du prüfst einen Satz") {
        r#"{"fehler": "", "fehlt": "", "steht_da": true}"#
    } else if order.contains("Antworte als JSON") {
        r#"{"art": "Landschaft"}"#
    } else if order.contains("Antworte nur mit einer Ziffer") {
        "5"
    } else {
        TOLD
    };
    says(text).into()
}

/// Neither the names of persons, tours and files nor paths.
#[track_caller]
fn tells_nothing_private(told: &str) {
    for private in ["Emma", "eheim", "/tmp", "home"] {
        assert!(!told.contains(private), "{private}: {told}");
    }
}

#[test]
fn a_year_becomes_a_review_of_each_kind() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let photos = snapshot(&home.path("geheim-unterwegs"));
    for kind in ["outdoor", "familie", "gemischt"] {
        let pdf = format!("{kind}.pdf");
        let o = home.review(&["--art", kind, "--ohne-modell", "-o", &pdf]);
        succeeds(&o);
        assert!(fs::read(home.path(&pdf)).unwrap().starts_with(b"%PDF"));
        let told = stdout(&o);
        let ready = format!("Fertig: {pdf} (");
        for part in [
            &ready,
            "Zu beachten:",
            "Kein Modell hat die Fotos bewertet",
            "Gedauert hat es:",
            "  Zusammenstellen: ",
            "  Kopieren und Messen: ",
            "  Seiten setzen: ",
        ] {
            assert!(told.contains(part), "{part}: {told}");
        }
        assert!(!told.contains("  Bewerten: "), "{told}");
        tells_nothing_private(&told);
        assert_eq!(stderr(&o), "");
    }
    assert_eq!(snapshot(&home.path("geheim-unterwegs")), photos);
}

#[test]
fn each_page_can_be_had_as_a_picture() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let args = ["--art", "familie", "--ohne-modell", "-o", "a.pdf"];
    let o = home.review(&[&args[..], &["--seiten", "seiten"]].concat());
    succeeds(&o);
    let sheets: Vec<PathBuf> = snapshot(&home.path("seiten")).into_keys().collect();
    // The month of the family has no page to open it.
    assert!(sheets[0].ends_with("01-deckblatt.jpg"), "{sheets:?}");
    let last = sheets.last().unwrap();
    assert!(
        last.ends_with(format!("{:02}-kapitel-1-fotos.jpg", sheets.len())),
        "{sheets:?}"
    );
    let pages = format!("a.pdf ({} Seiten", sheets.len());
    assert!(stdout(&o).contains(&pages), "{}", stdout(&o));
    let page = image::open(&sheets[0]).unwrap();
    assert_eq!((page.width(), page.height()), (1754, 1240));
}

#[test]
fn a_print_has_a_multiple_of_four_pages() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let args = [
        "--art",
        "outdoor",
        "--ohne-modell",
        "--druck",
        "-o",
        "a.pdf",
    ];
    let o = home.review(&args);
    succeeds(&o);
    let told = stdout(&o);
    let (_, pages) = told.split_once("a.pdf (").unwrap();
    let pages: usize = pages.split(' ').next().unwrap().parse().unwrap();
    assert_eq!(pages % 4, 0, "{told}");
}

#[test]
fn with_a_model_a_named_folder_is_gone_on_with() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let server = Server::ollama(sees(), reviews);
    let address = server.address();
    let make = |pdf: &str, more: &[&str]| {
        let args = ["--art", "gemischt", "--work", "arbeit", "-o", pdf];
        let o = home.review(&[&args[..], more].concat());
        succeeds(&o);
        stdout(&o)
    };
    let with_model = ["--ollama", address.as_str()];
    let told = make("a.pdf", &with_model);
    for part in ["  Bewerten: ", "  Texte schreiben: "] {
        assert!(told.contains(part), "{part}: {told}");
    }
    assert!(
        !told.contains("schlicht") && !told.contains("Kein Modell"),
        "{told}"
    );
    // One for all three.
    let sent = server.sent(CHAT);
    assert!(sent.iter().all(|sent| sent["model"] == "gemma4:31b:local"));
    let review = home.json("arbeit/review.json");
    let texts = review["chapters"].as_array().unwrap().iter();
    assert!(texts.filter(|c| c["text"] == TOLD).count() == 1, "{review}");
    let photos = snapshot(&home.path("arbeit/photos"));

    make("b.pdf", &with_model);
    assert_eq!(server.sent(CHAT).len(), sent.len());
    assert_eq!(snapshot(&home.path("arbeit/photos")), photos);
    let pdf = |name: &str| fs::read(home.path(name)).unwrap();
    assert!(pdf("a.pdf") == pdf("b.pdf"));

    // Another order: what is judged stays, a chapter with other facts is told anew.
    fs::write(home.path("worte.txt"), "\n1: Regen am zweiten Tag\n").unwrap();
    let more = ["--stichworte", "worte.txt", "--titel", "Unser Jahr"];
    make("c.pdf", &[&with_model[..], &more].concat());
    let new = server.sent(CHAT).split_off(sent.len());
    assert_eq!(new.len(), 3, "{new:?}");
    assert!(new[0].to_string().contains("Regen am zweiten Tag"));
    assert_eq!(
        home.json("arbeit/review.json")["cover"]["title"],
        "Unser Jahr"
    );

    // Without a model nothing of it counts, but it is still there.
    let requests = server.requests();
    make("d.pdf", &["--ohne-modell"]);
    assert_eq!(server.requests(), requests);
    make("e.pdf", &[&with_model[..], &more].concat());
    assert_eq!(server.sent(CHAT).len(), sent.len() + 3);
    assert!(pdf("c.pdf") == pdf("e.pdf") && pdf("c.pdf") != pdf("d.pdf"));
}

#[test]
fn a_run_that_was_killed_goes_on() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let server = Server::ollama(sees(), reviews);
    let address = server.address();
    let args = |pdf| {
        let args = ["--art", "outdoor", "--work", "arbeit", "--ollama", &address];
        [&YEAR[..], &args, &["-o", pdf]].concat()
    };
    let mut begun = home.command();
    let begun = begun
        .args(args("a.pdf"))
        .stdout(std::process::Stdio::null());
    let mut begun = begun.spawn().unwrap();
    while server.sent(CHAT).len() < 5 {
        assert!(begun.try_wait().unwrap().is_none(), "it ended before");
        std::thread::sleep(Duration::from_millis(5));
    }
    begun.kill().unwrap();
    begun.wait().unwrap();
    assert!(!home.path("a.pdf").exists());
    let before = server.sent(CHAT).len();
    succeeds(&home.run(&args("b.pdf")));
    // Two for each photo, but for one that was asked for and not kept; a text and two
    // sentences.
    let marks = server.sent(CHAT).iter().filter(|sent| judges(sent)).count();
    assert!((24..=26).contains(&marks), "{before}, {marks}");
    // The same as in one go.
    let args = ["--art", "outdoor", "--ollama", &address, "-o", "c.pdf"];
    succeeds(&home.review(&args));
    let pdf = |name: &str| fs::read(home.path(name)).unwrap();
    assert!(pdf("b.pdf") == pdf("c.pdf"));
}

#[test]
fn a_model_that_only_decides_writes_nothing() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let server = Server::start(|request| {
        let only_decides = request.body.to_string().contains("nur-noten");
        match request.path.as_str() {
            "/api/show" if only_decides => decides().into(),
            "/api/show" => sees().into(),
            _ => reviews(request),
        }
    });
    let address = server.address();
    let args = ["--art", "outdoor", "--ollama", &address, "-o", "a.pdf"];
    let o = home.review(&[&args[..], &["--foto-modell", "nur-noten"]].concat());
    succeeds(&o);
    let told = stdout(&o);
    assert!(
        told.contains("1 Kapiteltext ist schlicht geblieben"),
        "{told}"
    );
    assert!(server.sent(CHAT).iter().all(judges));
}

#[test]
fn the_list_shows_what_there_is_and_writes_nothing() {
    let home = Home::new();
    year(&home);
    let before = home.without_databases();
    let list = |more: &[&str]| {
        let o = home.review(&[&["--liste"], more].concat());
        succeeds(&o);
        assert_eq!(
            changed(&before, &home.without_databases()),
            Vec::<PathBuf>::new()
        );
        tells_nothing_private(&stdout(&o));
        stdout(&o)
    };
    // Neither ffmpeg nor Ollama is needed for it.
    let told = list(&["--art", "gemischt"]);
    assert!(
        told.starts_with("Rückblick 2025 · Gemischt · 2 Kapitel · etwa "),
        "{told}"
    );
    let line = |begins: &str| {
        let line = told
            .lines()
            .find(|line| line.trim_start().starts_with(begins));
        line.unwrap_or_else(|| panic!("{begins}: {told}"))
            .to_owned()
    };
    for part in ["Mit dem Rad", "3. – 6. August", "4 Touren", "12 Fotos"] {
        assert!(line("1  ").contains(part), "{part}: {told}");
    }
    for part in ["Radtour", "km", "3 Fotos"] {
        assert!(line("4. August").contains(part), "{part}: {told}");
    }
    assert!(
        line("2  ").contains("Oktober") && line("2  ").contains("5 Fotos"),
        "{told}"
    );
    let (_, persons) = told.split_once("--person <Nummer>").unwrap();
    let (persons, folders) = persons.split_once("--ordner-outdoor <Nummer>").unwrap();
    assert!(persons.contains("  1: 2 Fotos"), "{told}");
    let mut counts = [
        folders.contains(": 18 Fotos"),
        folders.contains(": 5 Fotos"),
    ];
    counts.sort_unstable();
    assert_eq!(counts, [true; 2], "{told}");

    // A family book counts nothing.
    let told = list(&["--art", "familie"]);
    assert!(!told.contains(" km"), "{told}");
}

#[test]
fn persons_and_folders_are_chosen_by_their_numbers() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let args = [
        "--art",
        "familie",
        "--ohne-modell",
        "--work",
        "arbeit",
        "-o",
        "a.pdf",
    ];
    let run = |more: &[&str]| home.review(&[&args[..], more].concat());
    fails(
        &run(&["--person", "2"]),
        "Eine Person mit der Nummer 2 gibt es nicht",
    );
    let o = run(&["--ordner-outdoor", "3"]);
    fails(&o, "Einen Fotoordner mit der Nummer 3 gibt es nicht");
    assert!(!home.path("arbeit").exists() && !home.path("a.pdf").exists());
    succeeds(&run(&["--person", "1"]));
    let review = home.json("arbeit/review.json");
    assert_eq!(review["order"]["persons"].as_array().unwrap().len(), 1);
    // Photos at home count as taken outdoors once their folder does.
    let list = |more: &[&str]| {
        let o = home.review(&[&["--art", "outdoor", "--liste"], more].concat());
        succeeds(&o);
        stdout(&o)
    };
    let both = ["--ordner-outdoor", "1", "--ordner-outdoor", "2"];
    assert!(list(&[]).contains("· 1 Kapitel ·"));
    assert!(!list(&both).contains("· 1 Kapitel ·"));
}

#[test]
fn photos_that_are_gone_do_not_stop_the_review() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    // The folder is not connected.
    fs::rename(home.path("geheim-unterwegs"), home.path("weg")).unwrap();
    let args = ["--art", "outdoor", "--ohne-modell"];
    let o = home.review(&[&args[..], &["-o", "a.pdf"]].concat());
    succeeds(&o);
    let told = stdout(&o);
    assert!(
        told.contains("1 Fotoordner ist nicht angeschlossen"),
        "{told}"
    );
    tells_nothing_private(&told);

    fs::rename(home.path("weg"), home.path("geheim-unterwegs")).unwrap();
    fs::write(home.path("geheim-unterwegs/geheim-2.jpg"), "no picture").unwrap();
    let run = |pdf: &str| {
        let o = home.review(&[&args[..], &["--work", "arbeit", "-o", pdf]].concat());
        succeeds(&o);
        stdout(&o)
    };
    let told = run("b.pdf");
    assert!(
        told.contains("1 Foto fehlt oder lässt sich nicht lesen"),
        "{told}"
    );
    tells_nothing_private(&told);

    // Damaged copies are made again, and a photo that is back is there again.
    photo_at(
        &home.path("geheim-unterwegs/geheim-2.jpg"),
        2,
        Some("2025:08:03 08:25:00"),
        Some([48.6 + 25.0 * 0.2 / 111.195, 11.0]),
    );
    let copies = home.path("arbeit/photos");
    let copy = snapshot(&copies).into_keys().next().unwrap();
    fs::write(&copy, "half").unwrap();
    let told = run("c.pdf");
    assert!(!told.contains("lässt sich nicht lesen"), "{told}");
    assert!(fs::read(copy).unwrap().len() > 1000);
}
