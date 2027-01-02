//! The text of one chapter, written again to see what comes of it.

use super::*;

const NEW: &str = "Vier Tage lang ging es mit dem Rad nach Norden, und immer lag ein Wasser am Weg. \
    Auch Paul war dabei.";

/// Writes another text than the first time.
fn again(request: &Request) -> Reply {
    let order = request.body.to_string();
    match order.contains("Diesen Text gibt es schon") {
        true => says(NEW).into(),
        false => reviews(request),
    }
}

fn rewrite(home: &Home, more: &[&str]) -> Output {
    home.run(&[&["rueckblick-text", "--work", "arbeit"], more].concat())
}

#[test]
fn a_finished_folder_is_enough_for_another_text() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let server = Server::ollama(sees(), again);
    let address = server.address();
    let model = ["--ollama", address.as_str()];
    let args = ["--art", "gemischt", "--work", "arbeit", "-o", "a.pdf"];
    succeeds(&home.review(&[&args[..], &model].concat()));
    let review = home.json("arbeit/review.json");
    let chapters = review["chapters"].as_array().unwrap();
    let told = home.json("arbeit/told.json");
    assert_eq!(told["chapters"].as_array().unwrap().len(), chapters.len());
    let number = |written: bool| {
        let mut all = chapters.iter();
        let chapter = all.find(|c| (c["text"] == TOLD) == written).unwrap();
        chapter["number"].to_string()
    };
    let (ride, month) = (number(true), number(false));
    fs::rename(home.path("kopie"), home.path("weg")).unwrap();

    let before = snapshot(&home.path("arbeit"));
    let asked = server.sent(CHAT).len();
    let of_ride = ["--kapitel", &ride];
    let o = rewrite(&home, &[&of_ride[..], &model].concat());
    succeeds(&o);
    let file = format!("arbeit/neue-texte/kapitel-{ride}.txt");
    assert!(stdout(&o).contains(&file), "{}", stdout(&o));
    for private in ["Rad", "Paul", "Fluss"] {
        assert!(!stdout(&o).contains(private), "{}", stdout(&o));
    }
    let told = fs::read_to_string(home.path(&file)).unwrap();
    let start = format!("Jetzt:\n{TOLD}\n\nVorschlag:\n{NEW}\n\nFakten:\nZeit: 3. bis 6. August");
    assert!(told.starts_with(&start), "{told}");
    // For us: what was written, and what was said of it.
    let (facts, course) = told.split_once("\n\nVerlauf:\n").unwrap();
    let sentences = NEW.replace("\n", " ");
    let passed = "   - nichts dagegen\n";
    let all = format!("1. Antwort: {sentences}\n{passed}   Gelesen: {sentences}\n{passed}");
    assert_eq!(course, all);
    assert!(!facts.contains("Antwort:"), "{facts}");
    // A text and two sentences.
    assert_eq!(server.sent(CHAT).len(), asked + 3);

    fs::write(home.path("mit-paul.txt"), "Erzähle,\ndass Paul dabei war\n").unwrap();
    let wish = ["--wunsch", "mit-paul.txt"];
    succeeds(&rewrite(&home, &[&of_ride[..], &wish, &model].concat()));
    let sent = server.sent(CHAT)[asked + 3].to_string();
    assert!(sent.contains("Erzähle, dass Paul dabei war"), "{sent}");
    let own = "hat ihn selbst geschrieben";
    assert!(!sent.contains(own), "{sent}");
    let file = home.path(&format!("arbeit/neue-texte/kapitel-{ride}-mit-paul.txt"));
    assert!(fs::read_to_string(file).unwrap().contains(NEW));

    // All else is as it was.
    let mut now = snapshot(&home.path("arbeit"));
    now.retain(|path, _| !text(path).contains("neue-texte"));
    assert_eq!(now, before);

    // A text of the user counts as true.
    let mut changed = review.clone();
    let mut all = changed["chapters"].as_array_mut().unwrap().iter_mut();
    let chapter = all.find(|c| c["text"] == TOLD).unwrap();
    chapter["own_text"] = "Oma gewann im Hafen beim Kartenspiel.".into();
    fs::write(home.path("arbeit/review.json"), changed.to_string()).unwrap();
    let asked = server.sent(CHAT).len();
    succeeds(&rewrite(&home, &[&of_ride[..], &model].concat()));
    let sent = server.sent(CHAT)[asked].to_string();
    for part in ["Oma gewann im Hafen", own] {
        assert!(sent.contains(part), "{part}: {sent}");
    }

    fs::write(home.path("leer.txt"), " \n").unwrap();
    fs::write(home.path("lang.txt"), "Eis ".repeat(100)).unwrap();
    let requests = server.requests();
    for (more, says) in [
        (
            &["--kapitel", &month][..],
            "ist ein Monat und hat keinen Text",
        ),
        (
            &["--kapitel", "99"],
            "Ein Kapitel 99 gibt es in diesem Rückblick nicht",
        ),
        (
            &["--kapitel", &ride, "--wunsch", "fehlt.txt"],
            "lässt sich nicht lesen",
        ),
        (
            &["--kapitel", &ride, "--wunsch", "leer.txt"],
            "steht kein Wunsch",
        ),
        (
            &["--kapitel", &ride, "--wunsch", "lang.txt"],
            "höchstens 300 Zeichen",
        ),
    ] {
        fails(&rewrite(&home, &[more, &model].concat()), says);
    }
    assert_eq!(server.requests(), requests);
    fs::remove_file(home.path("arbeit/told.json")).unwrap();
    let o = rewrite(&home, &[&of_ride[..], &model].concat());
    fails(&o, "fehlt told.json");
}

#[test]
fn another_folder_is_refused() {
    let home = Home::new();
    fs::create_dir(home.path("arbeit")).unwrap();
    fails(&rewrite(&home, &["--kapitel", "1"]), "fehlt review.json");
    fs::write(home.path("arbeit/brief.txt"), "Liebe Oma").unwrap();
    fails(
        &rewrite(&home, &["--kapitel", "1"]),
        "von einem früheren Aufruf",
    );
    let live = live(&home.path("xdg"));
    let before = snapshot(&live);
    let o = home.run(&["rueckblick-text", "--work", text(&live), "--kapitel", "1"]);
    fails(&o, REFUSED);
    assert_eq!(snapshot(&live), before);
}

#[test]
fn a_model_that_goes_gives_no_text() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let args = ["--art", "outdoor", "--work", "arbeit", "-o", "a.pdf"];
    succeeds(&home.review(&[&args[..], &["--ohne-modell"]].concat()));
    let number = home.json("arbeit/review.json")["chapters"][0]["number"].to_string();
    let gone = Server::ollama(sees(), |_| status(404));
    let args = ["--kapitel", &number, "--ollama", &gone.address()];
    fails(&rewrite(&home, &args), "Das Modell antwortet nicht mehr");
    assert!(!home.path("arbeit/neue-texte").exists());
    // One that says nothing of use is no failure.
    let useless = Server::ollama(sees(), |_| says("Nein.").into());
    let args = ["--kapitel", &number, "--ollama", &useless.address()];
    let o = rewrite(&home, &args);
    succeeds(&o);
    assert!(stdout(&o).contains("Das Modell hat keinen Text geschrieben, der besteht"));
    let file = home.path(&format!("arbeit/neue-texte/kapitel-{number}.txt"));
    assert!(
        fs::read_to_string(file)
            .unwrap()
            .contains("\nVorschlag:\n(keiner)\n")
    );
    let file = home.path(&format!("arbeit/neue-texte/kapitel-{number}.txt"));
    let told = fs::read_to_string(file).unwrap();
    let refused = "2. Antwort: Nein.\n   - Schreibe auf Deutsch.\n";
    assert!(told.ends_with(refused), "{told}");
}
