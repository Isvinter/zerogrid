use super::*;

/// The name found in a text, with these on the map near home.
fn found(names: &[&str], allowed: &str, text: &str) -> Option<String> {
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    Unsaid::of(&names, allowed).in_it(text)
}

#[test]
fn a_name_is_found_as_a_whole_word_however_it_is_bent() {
    for text in [
        "Am Abend ging es mit dem Zug nach Heimdorf zurück.",
        "Heimdorf lag still da.",
        "Der Zug nach Heimdorf.",
        "Es ging heim („Heimdorf“).",
        "Hinter dem Bahnhof Heimdorfs war Schluss.",
        "Am Heimdorfer Bahnhof war Schluss.",
        "Am Heimdorf-Platz war Schluss.",
        "Danach kam HEIMDORF.",
    ] {
        assert_eq!(
            found(&["Heimdorf"], "", text).as_deref(),
            Some("Heimdorf"),
            "{text}"
        );
    }
    for text in [
        "Am Ende war das Dorf der Heimat nah.",
        "Der Heimdorfkogel lag im Schnee.",
        "",
    ] {
        assert_eq!(found(&["Heimdorf"], "", text), None, "{text}");
    }
    assert_eq!(found(&[], "", "Nach Heimdorf zurück."), None);
}

#[test]
fn accents_and_marks_do_not_hide_it() {
    let text = "Zurück ging es nach Müßighausen.";
    assert!(found(&["Müssighausen"], "", text).is_some());
    let text = "Zurück ging es nach St. Beispiel.";
    assert!(found(&["Sankt Beispiel"], "", text).is_some());
    assert_eq!(found(&["Sankt Beispiel"], "", "Es war ein Beispiel."), None);
}

/// People leave out what the map adds.
#[test]
fn a_part_of_a_long_name_is_enough() {
    for name in [
        "Heimdorf am See",
        "Heimdorf (Beispielkreis)",
        "Heimdorf / Villa Esempio",
        "Bad Heimdorf",
        "Markt Heimdorf",
        "Heimdorf - Muster",
    ] {
        let text = "Mit dem Zug nach Heimdorf zurück.";
        assert!(found(&[name], "", text).is_some(), "{name}");
    }
    assert_eq!(found(&["Heimdorf am See"], "", "Rast war am See."), None);
}

/// Of a double name each part that can be one by itself. What only says which, can not.
#[test]
fn each_part_of_a_double_name_is_one() {
    for (name, parts, no_parts) in [
        (
            "Musterau-Beispielkirchen",
            &["Musterau", "Beispielkirchen"][..],
            &[][..],
        ),
        (
            "Musterau - Beispielkirchen",
            &["Musterau", "Beispielkirchen"],
            &[],
        ),
        (
            "Musterau – Beispielkirchen",
            &["Musterau", "Beispielkirchen"],
            &[],
        ),
        (
            "Musterau- Beispielkirchen",
            &["Musterau", "Beispielkirchen"],
            &[],
        ),
        (
            "Bad Musterau-Beispielkirchen am See",
            &["Musterau", "Beispielkirchen"],
            &["See", "Bad"],
        ),
        (
            "Musterau-Bad Beispielkirchen",
            &["Musterau", "Beispielkirchen"],
            &["Bad"],
        ),
        (
            "Musterau—Beispielkirchen",
            &["Musterau", "Beispielkirchen"],
            &[],
        ),
        (
            "Musterau\u{2010}Beispielkirchen",
            &["Musterau", "Beispielkirchen"],
            &[],
        ),
        (
            "Musterau\u{2011}Beispielkirchen",
            &["Musterau", "Beispielkirchen"],
            &[],
        ),
        (
            "Musterau-Beispielkirchen",
            &["Musterauer", "Beispielkirchens"],
            &[],
        ),
        ("Mittel-Musterau", &["Musterau"], &["Mittel"]),
        ("Vorder-Musterau", &["Musterau"], &["Vorder"]),
        ("Alt-Musterau", &["Musterau"], &["Alt"]),
        ("Neu-Musterau", &["Musterau"], &["Neu"]),
        ("Klein-Musterau", &["Musterau"], &["Klein"]),
        ("Groß Musterau-Mitte", &["Groß Musterau"], &["Mitte"]),
        ("Ober-Musterau", &["Musterau"], &["Ober"]),
        ("Unter-Musterau", &["Musterau"], &["Unter"]),
        ("Nieder-Musterau", &["Musterau"], &["Nieder"]),
        ("Hohen-Musterau", &["Musterau"], &["Hohen"]),
        ("Musterau-Süd", &["Musterau"], &["Süd"]),
        ("Musterau-Nord", &["Musterau"], &["Nord"]),
        ("Musterau-Stadt", &["Musterau"], &["Stadt"]),
        ("Musterau-Berg", &["Musterau"], &["Berg"]),
        ("Musterau-Bahnhof", &["Musterau"], &["Bahnhof"]),
        ("Musterau-Aue-Tal", &["Musterau"], &["Aue", "Tal"]),
        // With less than four letters it is too often something else.
        ("Ulf-Musterau", &["Musterau"], &["Ulf"]),
        ("Ulfe-Musterau", &["Musterau", "Ulfe"], &[]),
        // Of a saint it is a first name.
        ("Sankt-Paul", &["St. Paul", "Sankt Paul"], &["Paul"]),
        (
            "Musterau-St.-Paul",
            &["Musterau", "Sankt Paul"],
            &["Paul", "St"],
        ),
        ("Saint-Paul", &["Saint-Paul"], &["Paul", "Saint"]),
        (
            "Musterau-sous-Beispiel",
            &["Musterau", "Beispiel"],
            &["sous", "Sous"],
        ),
        ("Baden-Baden", &["Baden-Baden"], &["Baden"]),
    ] {
        let text = |place: &str| format!("Mit dem Rad ging es nach {place} zurück.");
        for part in parts.iter().chain(&[name]) {
            assert!(found(&[name], "", &text(part)).is_some(), "{name}: {part}");
            let text = format!("{part} lag still da.");
            assert!(found(&[name], "", &text).is_some(), "{name}: {text}");
        }
        for part in no_parts {
            assert_eq!(found(&[name], "", &text(part)), None, "{name}: {part}");
        }
    }
}

/// The map writes so what a place is called in two languages.
#[test]
fn on_both_sides_of_a_dash_stands_a_whole_name() {
    for name in [
        "Berg / Esempio",
        "Berg - Esempio",
        "Berg – Esempio",
        "Berg — Esempio",
        "Berg–Esempio",
        "Berg—Esempio",
        "Esempio - Berg",
        "Alt-Esempio - Berg",
    ] {
        let held = |text: &str| found(&[name], "", text);
        assert_eq!(
            held("In Berg ging es los.").as_deref(),
            Some("Berg"),
            "{name}"
        );
        for text in ["Es ging nach Esempio.", "Esempio lag still da."] {
            assert_eq!(held(text).as_deref(), Some("Esempio"), "{name}: {text}");
        }
        assert!(held(&format!("{name} lag still da.")).is_some(), "{name}");
        assert_eq!(held("Am Berg war Rast."), None, "{name}");
    }
    let text = "In Au ging es los.";
    assert_eq!(found(&["Au - Esempio"], "", text).as_deref(), Some("Au"));
    let text = "Berg—Au lag still da.";
    assert!(found(&["Esempio - Berg—Au"], "", text).is_some());
}

#[test]
fn no_ordinary_word_falls_for_a_part_of_a_name() {
    let names = [
        "Alt-Musterau",
        "Musterau-Süd",
        "Musterau-Nord",
        "Musterau-Stadt",
        "Ober-Musterau",
        "Musterau-Bahnhof",
        "Musterau-Siedlung",
        "Schloss-Musterau",
        "Baden-Baden",
        "Musterau-Hof",
        "Hinter-Musterau",
    ];
    for text in [
        "Von Nord nach Süd führte der Weg, erst alt, dann neu.",
        "Am Bahnhof war Rast, und im Schloss gab es Eis.",
        "Nach dem Baden ging es in die Stadt.",
        "Ober und Gäste lachten hinter dem Hof.",
        "Hinter der Siedlung begann der Wald.",
    ] {
        assert_eq!(found(&names, "", text), None, "{text}");
    }
}

#[test]
fn a_keyword_releases_the_part_that_it_names() {
    let name = &["Musterau-Beispielkirchen"];
    let text = "Von Musterau ging es nach Beispielkirchen.";
    assert_eq!(
        found(name, "Zug nach Musterau", text).as_deref(),
        Some("Beispielkirchen")
    );
    assert_eq!(found(name, "Zug nach Musterau-Beispielkirchen", text), None);
}

/// Many villages are called like something else.
#[test]
fn an_ordinary_word_is_a_name_only_behind_a_preposition() {
    let names = ["Berg", "Au", "Eben", "Wald", "Hof", "Mühle"];
    for text in [
        "Der Berg lag im Schnee, und eben kam der Wald.",
        "Auf dem Hof an der Mühle war Rast.",
        "Hinter dem Wald lag ein Hof.",
    ] {
        assert_eq!(found(&names, "", text), None, "{text}");
    }
    for (text, name) in [
        ("Mit dem Zug ging es nach Berg zurück.", "Berg"),
        ("Von Au aus begann der Weg.", "Au"),
        ("Bis Mühle war es weit.", "Mühle"),
    ] {
        assert_eq!(found(&names, "", text).as_deref(), Some(name));
    }
}

#[test]
fn what_the_user_or_the_chapter_names_may_be_said() {
    let text = "Mit dem Zug ging es nach Heimdorf zurück.";
    for allowed in ["Zug nach Heimdorf", "heimdorf, Eis", "Heimdorf am Meer"] {
        assert_eq!(found(&["Heimdorf"], allowed, text), None, "{allowed}");
    }
    // A hut far away is called after the town; the town is not in the chapter by that.
    let hut = "Heimdorfer Hütte";
    let there = "An der Heimdorfer Hütte war Rast.";
    assert_eq!(found(&["Heimdorf"], hut, there), None);
    assert!(found(&["Heimdorf"], hut, text).is_some());
}

#[test]
fn all_that_a_text_has_are_told_for_its_key() {
    let names = ["Heimdorf", "Musterau", "Nebendorf"].map(str::to_owned);
    let unsaid = Unsaid::of(&names, "Musterau");
    let facts = "Notiz: <notiz>Von Musterau nach Heimdorf</notiz>";
    assert_eq!(unsaid.all_in(facts), ["Heimdorf"]);
    assert!(unsaid.all_in("Notiz: <notiz>Wind</notiz>").is_empty());
}

#[test]
fn debug_shows_no_name() {
    let names = ["Heimdorf".to_owned()];
    let shown = format!("{:?}", Unsaid::of(&names, ""));
    assert!(!shown.to_lowercase().contains("heimdorf"), "{shown}");
}

/// Whether the user names a place in an own text that says this.
fn named_in(name: &str, own: &str) -> bool {
    let unsaid = Unsaid::of(&[name.to_owned()], "").but_in(own);
    let name = name.split(' ').next().unwrap();
    let text = format!("Mit dem Rad ging es nach {name}.");
    unsaid.in_it(&text).is_none()
}

#[test]
fn an_own_text_releases_what_it_names_as_a_place() {
    for own in [
        "In Heimdorf gab es keine Hütte.",
        "Ohne Paul ging es von Heimdorf los.",
        "Heimdorf lag im Regen.",
    ] {
        assert!(named_in("Heimdorf am See", own), "{own}");
    }
    for own in ["Los ging es in Berg", "Der Weg nach Berg war lang"] {
        assert!(named_in("Berg", own), "{own}");
    }
    for own in [
        "Der Berg war steil",
        "Auf den Berg ging es mit Wind",
        "Es ging weiter zwischen Berg und Meer",
        "berg",
        "",
    ] {
        assert!(!named_in("Berg", own), "{own}");
    }
}

#[test]
fn a_name_is_known_however_it_is_typed() {
    let names = ["Heimdorf am See", "Berg", "Müßighausen"].map(str::to_owned);
    let unsaid = Unsaid::of(&names, "");
    for (typed, name) in [
        ("los gings in heimdorf", "Heimdorf"),
        ("der Heimdorfer Bahnhof", "Heimdorf"),
        ("wir sind in berg gestartet", "Berg"),
        ("von müssighausen ans meer", "Müßighausen"),
        ("Von Müßighausen ans Meer", "Müßighausen"),
    ] {
        assert_eq!(unsaid.typed_in(typed), [name], "{typed}");
    }
    let whole = unsaid.typed_in("heimdorf am see");
    assert_eq!(whole, ["Heimdorf am See", "Heimdorf"]);
    for none in ["der berg war steil", "ein dorf daheim am see", ""] {
        assert!(unsaid.typed_in(none).is_empty(), "{none}");
    }
}
