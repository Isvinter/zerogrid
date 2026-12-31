//! Photos that are none for a book, and a model that refuses or is gone.

use super::calendar::year_folder;
use super::*;

/// Answers so many requests, then the model is gone.
fn answers_until(requests: usize) -> Server {
    let (answer, asked) = (answers([5; 5]), AtomicUsize::new(0));
    Server::ollama(sees(), move |request| {
        match asked.fetch_add(1, Ordering::SeqCst) {
            n if n < requests => answer(request),
            _ => status(404),
        }
    })
}

#[test]
fn when_the_model_fails_while_it_writes_there_is_a_book() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    // A mark takes two requests.
    let server = answers_until(10);
    let o = home.with_model(&folder, &server, &["--model", "a"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let text = stdout(&o);
    let (_, plain) = text.split_once("schlicht").unwrap();
    for part in [
        "5 Fotos sind ohne Unterschrift geblieben",
        "1 Tagestext ist schlicht geblieben",
    ] {
        assert!(plain.contains(part), "{part}: {text}");
    }
    assert!(home.path("buch.pdf").is_file());
    // Captions and texts asked once each.
    assert_eq!(server.sent(CHAT).len(), 12);
}

/// Nobody would know which of the others are none for a book.
#[test]
fn when_the_model_fails_while_it_judges_the_same_call_goes_on() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let args = ["--model", "a"];
    let o = home.with_model(&folder, &answers_until(4), &args);
    for part in [
        "Das Modell antwortet nicht mehr",
        "bleibt in „kept“, und derselbe Aufruf macht damit weiter",
        "wenn du --model und --judge-model weglässt",
    ] {
        fails(&o, part);
    }
    assert!(!home.path("buch.pdf").exists() && !home.path("kept/book.json").exists());

    let server = ollama();
    succeeds(&home.with_model(&folder, &server, &args));
    let judged = server.sent(CHAT).into_iter().filter(judges).count();
    assert_eq!(judged, 6);
    assert!(home.path("buch.pdf").is_file());
    // With a book in it, it is no folder for another one.
    assert!(!home.path("kept/book-work.json").exists());
    let again = [&args[..], &["--force"]].concat();
    fails(
        &home.with_model(&folder, &server, &again),
        "neuer oder leerer Ordner sein.",
    );

    // Without a folder nothing stays, and that is told.
    let address = answers_until(4);
    let address = address.address();
    let args = ["folder", text(&folder), "-o", "b.pdf", "--model", "a"];
    let o = home.run(&[&args[..], &["--ollama", &address]].concat());
    fails(&o, "fängt von vorn an; mit --keep <ORDNER>");
}

#[test]
fn without_a_model_it_is_told_that_nobody_checked_the_photos() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let args = ["folder", text(&folder), "-o", "a.pdf"];
    let told = stdout(&home.run(&args));
    assert!(told.contains("5 Fotos hat niemand geprüft"), "{told}");
    let told = stdout(&home.with_model(&folder, &ollama(), &["--judge-model", "a"]));
    assert!(!told.contains("niemand"), "{told}");
}

#[test]
fn a_photo_the_model_failed_at_is_judged_again() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let run = |server: &Server, pdf: &str| {
        let address = server.address();
        let args = ["--work", "arbeit", "--ollama", &address, "-o", pdf];
        let o = home.calendar(&folder, &args);
        let marks = home.json("arbeit/work.json")["marks"]["gemma4:31b"].clone();
        let marks = marks.as_object().unwrap().values();
        let marks = marks.filter(|mark| !mark.is_null()).count();
        (marks, o)
    };
    // None of them is in a calendar then.
    let useless = Server::ollama(sees(), |_| says("Nein.").into());
    let (marks, o) = run(&useless, "a.pdf");
    fails(
        &o,
        "13 Fotos konnte das Modell nicht beurteilen, sie bleiben draußen",
    );
    assert_eq!(marks, 0);
    let none = "Das Modell hat zu keinem der Fotos eine brauchbare Antwort gegeben. Mit einem \
                neuen Ordner für --work beginnt alles von vorn.";
    fails(&o, none);
    // It may have refused them for what is on them: without a model they stay out.
    let plain = |pdf: &str| {
        let args = ["--work", "arbeit", "--plain", "-o", pdf];
        home.calendar(&folder, &args)
    };
    let o = plain("plain.pdf");
    fails(&o, none);
    fails(&o, "13 Fotos konnte das Modell nicht beurteilen");
    let good = Server::ollama(sees(), review::reviews);
    let (marks, o) = run(&good, "b.pdf");
    succeeds(&o);
    assert_eq!(marks, 13);
    assert!(!stdout(&o).contains("niemand"));
    // Their marks do not count without it, but it did look at them.
    let o = plain("plain.pdf");
    succeeds(&o);
    assert!(!stdout(&o).contains("niemand"), "{}", stdout(&o));
}

/// However many it refused.
#[test]
fn what_a_model_refused_stays_out_of_a_finished_calendar_without_it() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let kinds = AtomicUsize::new(0);
    let server = Server::ollama(sees(), move |request| {
        let of_kind = request.body.to_string().contains("Antworte als JSON");
        match of_kind && kinds.fetch_add(1, Ordering::SeqCst) < 7 {
            true => says("Dabei helfe ich nicht.").into(),
            false => review::reviews(request),
        }
    });
    let address = server.address();
    let work = ["--work", "arbeit"];
    let with_model = ["--ollama", address.as_str(), "-o", "a.pdf"];
    succeeds(&home.calendar(&folder, &[&work[..], &with_model].concat()));
    let o = home.calendar(&folder, &[&work[..], &["--plain", "-o", "b.pdf"]].concat());
    succeeds(&o);
    let marks = home.json("arbeit/work.json")["marks"]["gemma4:31b"].clone();
    let marks = marks.as_object().unwrap();
    let refused = marks.iter().filter(|(_, mark)| mark.is_null());
    let refused: Vec<&String> = refused.map(|(id, _)| id).collect();
    assert_eq!(refused.len(), 7);
    let calendar = home.json("arbeit/calendar.json");
    let photos = calendar["photos"].as_object().unwrap();
    assert!(!photos.is_empty() && refused.iter().all(|id| !photos.contains_key(*id)));
    let told = stdout(&o);
    assert!(told.contains("7 Fotos konnte das Modell nicht beurteilen"));
    assert!(!told.contains("niemand"), "{told}");
}

/// A file may be another one by now, though its name is the same.
#[test]
fn a_photo_that_was_changed_is_judged_and_copied_again() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let args = ["--model", "a"];
    fails(
        &home.with_model(&folder, &answers_until(4), &args),
        "antwortet nicht mehr",
    );
    let copies = snapshot(&home.path("kept/photos"));
    // Two were judged; the first of them is another picture now, of the same time.
    let marks = home.kept("book-work.json")["judged"]["marks"]["a"].clone();
    assert_eq!(marks.as_object().unwrap().len(), 2);
    photo(&folder.join("0.jpg"), 9, Some("2013:07:13 08:05:00"));
    let server = ollama();
    succeeds(&home.with_model(&folder, &server, &args));
    let judged = server.sent(CHAT).into_iter().filter(judges).count();
    assert_eq!(judged, 8);
    let now = snapshot(&home.path("kept/photos"));
    let others = copies.iter().filter(|(path, copy)| now[*path].0 != copy.0);
    assert_eq!(others.count(), 1);
}

/// The third photo is refused, the fifth is unsuitable, then the model is gone.
#[test]
fn what_a_model_kept_out_stays_out_without_it() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let kinds = AtomicUsize::new(0);
    let server = Server::ollama(sees(), move |request| {
        if !request.body.to_string().contains("Antworte als JSON") {
            return review::reviews(request);
        }
        match kinds.fetch_add(1, Ordering::SeqCst) {
            2 => says("Dabei helfe ich nicht.").into(),
            4 => says(r#"{"art": "Ungeeignet"}"#).into(),
            0..10 => review::reviews(request),
            _ => status(404),
        }
    });
    let address = server.address();
    let with_model = ["--ollama", address.as_str(), "--work", "arbeit"];
    let o = home.calendar(&folder, &[&with_model[..], &["-o", "a.pdf"]].concat());
    fails(
        &o,
        "bleibt in „arbeit“, und derselbe Aufruf macht damit weiter",
    );
    fails(&o, "Ohne ein Modell geht es mit --plain.");
    let marks = home.json("arbeit/work.json")["marks"]["gemma4:31b"].clone();
    let marks = marks.as_object().unwrap();
    assert_eq!(marks.len(), 10);
    let out = marks
        .iter()
        .filter(|(_, mark)| mark.is_null() || mark["kind"] == "Unsuitable");
    let out: Vec<&String> = out.map(|(id, _)| id).collect();
    assert_eq!(out.len(), 2);

    let plain = |pdf: &str| {
        let o = home.calendar(&folder, &["--plain", "--work", "arbeit", "-o", pdf]);
        succeeds(&o);
        let calendar = home.json("arbeit/calendar.json");
        let photos = calendar["photos"].as_object().unwrap();
        assert!(photos.len() > 5 && out.iter().all(|id| !photos.contains_key(*id)));
        stdout(&o)
    };
    let told = plain("b.pdf");
    assert!(told.contains("1 Foto ist ungeeignet"), "{told}");
    assert!(told.contains("1 Foto konnte das Modell nicht beurteilen"));
    // Also if the model was asked again, and was gone at once.
    let o = home.calendar(&folder, &[&with_model[..], &["-o", "c.pdf"]].concat());
    fails(&o, "antwortet nicht mehr");
    plain("d.pdf");
}

#[test]
fn a_photo_that_was_changed_and_cannot_be_read_is_not_printed_as_it_was() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let args = ["--model", "a"];
    fails(
        &home.with_model(&folder, &answers_until(4), &args),
        "antwortet nicht mehr",
    );
    fs::write(folder.join("1.jpg"), "no picture").unwrap();
    let o = home.with_model(&folder, &ollama(), &args);
    succeeds(&o);
    let book = home.kept("book.json");
    assert_eq!(book["photos"].as_object().unwrap().len(), 4);
    assert!(stdout(&o).contains("1.jpg"), "{}", stdout(&o));
}

/// Then the model was not asked yet whether a photo is one for a book at all.
#[test]
fn what_was_judged_by_an_older_question_counts_as_not_checked() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = year_folder(&home);
    let server = Server::ollama(sees(), review::reviews);
    let address = server.address();
    let work = ["--work", "arbeit"];
    let with_model = ["--ollama", address.as_str(), "-o", "a.pdf"];
    succeeds(&home.calendar(&folder, &[&work[..], &with_model].concat()));
    let plain = |pdf: &str| {
        let o = home.calendar(&folder, &[&work[..], &["--plain", "-o", pdf]].concat());
        succeeds(&o);
        stdout(&o)
    };
    assert!(!plain("b.pdf").contains("niemand"));
    let mut state = home.json("arbeit/work.json");
    let marks = state["marks"]["gemma4:31b"].as_object_mut().unwrap();
    for mark in marks.values_mut() {
        mark.as_object_mut().unwrap().remove("version").unwrap();
    }
    fs::write(home.path("arbeit/work.json"), state.to_string()).unwrap();
    let told = plain("c.pdf");
    assert!(told.contains("13 Fotos hat niemand geprüft"), "{told}");
}
