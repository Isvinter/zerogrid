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
