//! A second run in the same folder, and what stops neither.

use super::*;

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

/// A model that says nothing of use is not believed for good.
#[test]
fn what_a_model_failed_at_is_asked_for_again() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let run = |server: &Server, pdf: &str| {
        let address = server.address();
        let args = ["--art", "outdoor", "--work", "arbeit", "--ollama", &address];
        let o = home.review(&[&args[..], &["-o", pdf]].concat());
        succeeds(&o);
        let marks = server.sent(CHAT).iter().filter(|sent| judges(sent)).count();
        (stdout(&o), marks, server.sent(CHAT).len())
    };
    let useless = Server::ollama(sees(), |_| says("Nein.").into());
    let (told, _, _) = run(&useless, "a.pdf");
    assert!(
        told.contains("1 Kapiteltext ist schlicht geblieben"),
        "{told}"
    );
    let state = home.json("arbeit/review-work.json");
    let marks = state["photos"]["marks"]["gemma4:31b"].as_object().unwrap();
    assert!(
        marks.len() == 12 && marks.values().all(Json::is_null),
        "{state}"
    );
    // There are the ways, but none of the photos, with it and without it.
    let none = "Das Modell hat zu keinem der Fotos eine brauchbare Antwort gegeben";
    assert!(told.contains(none), "{told}");
    let args = ["--art", "outdoor", "--work", "arbeit", "--ohne-modell"];
    let o = home.review(&[&args[..], &["-o", "plain.pdf"]].concat());
    succeeds(&o);
    let told = stdout(&o);
    for part in [none, "12 Fotos konnte das Modell nicht beurteilen"] {
        assert!(told.contains(part), "{part}: {told}");
    }
    let photos = home.json("arbeit/review.json")["photos"].clone();
    assert!(photos.as_object().unwrap().is_empty() && !told.contains("niemand"));

    let good = Server::ollama(sees(), reviews);
    let (told, marks, _) = run(&good, "b.pdf");
    assert!(!told.contains("schlicht"), "{told}");
    assert_eq!(marks, 24);
    let review = home.json("arbeit/review.json");
    assert_eq!(review["chapters"][0]["text"], TOLD);
    // What it did is not asked for again.
    let asked = good.sent(CHAT).len();
    assert_eq!(run(&good, "c.pdf").2, asked);
}

#[test]
fn when_the_model_goes_while_it_judges_the_same_call_goes_on() {
    needs_ffmpeg();
    let home = Home::new();
    year(&home);
    let asked = AtomicUsize::new(0);
    let gone = Server::ollama(sees(), move |request| {
        match asked.fetch_add(1, Ordering::SeqCst) {
            0..6 => reviews(request),
            _ => status(404),
        }
    });
    let run = |server: &Server, more: &[&str]| {
        let address = server.address();
        let args = ["--art", "outdoor", "--ollama", &address, "-o", "a.pdf"];
        home.review(&[&args[..], more].concat())
    };
    let work = ["--work", "arbeit"];
    let o = run(&gone, &work);
    fails(
        &o,
        "bleibt in „arbeit“, und derselbe Aufruf macht damit weiter",
    );
    fails(&o, "Ohne ein Modell geht es mit --ohne-modell.");
    fails(&run(&gone, &[]), "mit --work <ORDNER>");
    assert!(!home.path("a.pdf").exists());
    let good = Server::ollama(sees(), reviews);
    succeeds(&run(&good, &work));
    let marks = good.sent(CHAT).iter().filter(|sent| judges(sent)).count();
    assert_eq!(marks, 24 - 6);
}
