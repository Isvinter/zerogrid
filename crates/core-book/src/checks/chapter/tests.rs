use super::*;

const FACTS: &str = "\
Zeit: 3. bis 8. August
Tage: 6
Art: Radtour
Strecke: 300 km
Höchster Punkt: 2.104 m
4. August: Beispielkogel
Stichworte: Gegenwind, Eis am Hafen";
/// 32 words in three sentences.
const GOOD: &str = "\
Im August ging es mit dem Rad los, und bald kam der Gegenwind dazu. \
Einmal lag sogar der Beispielkogel am Weg. \
Am Ende waren 300 km geschafft, und am Hafen gab es Eis.";

fn rules(known: &str) -> ChapterRules<'_> {
    ChapterRules {
        known,
        speaks: false,
        examples: &[],
    }
}

fn refused(text: &str) -> String {
    rules(FACTS).whole(text).unwrap_err()
}

#[test]
fn a_text_from_the_facts_passes_in_sentences() {
    let sentences = rules(FACTS).whole(&format!("Text: {GOOD}")).unwrap();
    assert_eq!(sentences.len(), 3);
    assert_eq!(sentences.join(" "), GOOD);
}

#[test]
fn sentences_end_where_they_end() {
    for (text, sentences) in [
        (
            "Am 3. August ging es los. Bald war St. Beispiel erreicht.",
            &[
                "Am 3. August ging es los.",
                "Bald war St. Beispiel erreicht.",
            ][..],
        ),
        (
            "Der Gipfel lag auf 2.104 m. Dort war Rast, z. B. mit Tee! Weiter?",
            &[
                "Der Gipfel lag auf 2.104 m.",
                "Dort war Rast, z. B. mit Tee!",
                "Weiter?",
            ],
        ),
        (
            "Um 7.30 Uhr ging es los … und wie. Auf dem Schild stand „Heute zu.“ Pech.",
            &[
                "Um 7.30 Uhr ging es los … und wie.",
                "Auf dem Schild stand „Heute zu.“",
                "Pech.",
            ],
        ),
        (
            "„Kommt jetzt!“ rief jemand. Dann: „Los. Weiter. Hinauf.“ So ging es.",
            &[
                "„Kommt jetzt!“ rief jemand.",
                "Dann: „Los. Weiter. Hinauf.“",
                "So ging es.",
            ],
        ),
        (
            "Auf dem Schild stand „Heute zu. Morgen auf.\" Danach kam \"Los. Weiter.\" Es ging heim.",
            &[
                "Auf dem Schild stand „Heute zu. Morgen auf.\"",
                "Danach kam \"Los. Weiter.\"",
                "Es ging heim.",
            ],
        ),
        ("Ohne Punkt am Ende", &["Ohne Punkt am Ende"]),
        ("", &[]),
    ] {
        assert_eq!(split(text), sentences, "{text}");
    }
}

#[test]
fn a_text_has_25_to_60_words() {
    let of = |n: usize| {
        let filler = vec!["weiter"; n - 5].join(" ");
        format!("Es ging los und {filler}. Schluss.")
    };
    assert!(rules("").whole(&of(25)).is_ok());
    assert!(rules("").whole(&of(60)).is_ok());
    for text in [of(24), of(61)] {
        let reason = rules("").whole(&text).unwrap_err();
        assert!(reason.contains("25 bis 60 Wörter"), "{reason}");
    }
}

#[test]
fn a_text_has_two_to_four_sentences() {
    let one = GOOD.replace(". ", ", ");
    let five = format!("{GOOD} Geschafft. Heim.");
    for text in [one, five] {
        assert!(refused(&text).contains("2 bis 4 Sätze"));
    }
    assert!(rules(FACTS).whole(&format!("{GOOD} Geschafft.")).is_ok());
}

#[test]
fn one_number_is_enough_and_it_is_known() {
    let two = GOOD.replace("Einmal", "Nach 6 Tagen");
    assert_eq!(refused(&two), "Nenne höchstens eine Zahl.");
    let wrong = GOOD.replace("300", "310");
    assert_eq!(refused(&wrong), "Die Zahl 310 steht nicht in den Fakten.");
    let words = GOOD.replace("300 km", "sieben Etappen");
    assert_eq!(refused(&words), "Die Zahl 7 steht nicht in den Fakten.");
}

#[test]
fn all_reasons_are_told_at_once() {
    let text = GOOD
        .replace("Beispielkogel", "Musterkogel")
        .replace("300", "310");
    let reason = refused(&text);
    assert!(
        reason.contains("Musterkogel") && reason.contains("310"),
        "{reason}"
    );
}

#[test]
fn feelings_need_a_ground() {
    let glad = GOOD.replace("gab es Eis", "gab es Eis und große Freude");
    assert!(refused(&glad).contains("Freude"));
    let noted = format!("{FACTS}\nNotiz: was hab ich mich gefreut");
    assert!(rules(&noted).whole(&glad).is_ok());
    let tired = GOOD.replace("bald kam", "müde kam");
    assert!(refused(&tired).contains("müde"));
}

#[test]
fn we_only_speaks_if_a_note_does() {
    let text = GOOD.replace("waren 300 km geschafft", "hatten wir 300 km geschafft");
    assert!(refused(&text).contains("„wir“"));
    let speaks = ChapterRules {
        speaks: true,
        ..rules(FACTS)
    };
    assert!(speaks.whole(&text).is_ok());
}

#[test]
fn a_text_is_german_and_not_about_photos() {
    let english = "In August the bike trip started with wind and rain. \
                   The road was long and the harbour had ice cream for all of us in the evening.";
    assert_eq!(refused(english), "Schreibe auf Deutsch.");
    // Without the English words that are looked for.
    let other = "En août nous partons à vélo contre le vent. \
                 Une montagne attend près du chemin, puis encore le port avec ses glaces pour tout \
                 finir en beauté chez nous.";
    assert_eq!(refused(other), "Schreibe auf Deutsch.");
    let photos = GOOD.replace("Einmal lag", "Auf einem Foto lag");
    assert!(refused(&photos).contains("nicht über Fotos"));
}

#[test]
fn an_example_does_not_come_back() {
    let examples = [split(GOOD)[1].clone()];
    let rules = ChapterRules {
        examples: &examples,
        ..rules(FACTS)
    };
    assert_eq!(rules.whole(GOOD), Err(EXAMPLE.into()));
    assert_eq!(rules.rest(GOOD).len(), 2);
}

#[test]
fn what_refers_to_a_sentence_goes_with_it() {
    let sentences = split(
        "Es ging los. Oben war Rast. Dort gab es Tee. Kurz darauf ging es heim. Der Tag war lang.",
    );
    let kept = without(&sentences, |i, _| i != 1);
    assert_eq!(kept, ["Es ging los.", "Der Tag war lang."]);
    let mut asked = Vec::new();
    without(&sentences, |i, _| {
        asked.push(i);
        i != 1
    });
    assert_eq!(asked, [0, 1, 4]);
    for text in [
        "Danach kam der See.",
        "Sie stand am Weg.",
        "Am nächsten Tag kam Wind.",
        "„Dort“ stand auf dem Schild.",
        "Eine Woche später lag Schnee.",
        "Trotzdem ging es weiter.",
        "Diese Hütte lag am See.",
        "Das war der höchste Punkt.",
        "Das machte nichts.",
        "Das rundete den Tag ab.",
        "Das prägte die Tage.",
        "Das krönte den Tag.",
        "Die rasteten am See.",
        "Das alles lag im Schnee.",
        "Die waren schnell weg.",
        "Der hielt bis zum Abend.",
        "Es war der höchste Punkt.",
        "Es lag im Schnee.",
        "Es blieb der einzige Tag.",
        "Oben war Rast.",
        "Unten lag der See.",
    ] {
        assert!(refers_back(text), "{text}");
    }
    for text in [
        "Im August ging es los.",
        "Es gab Kuchen, und dort war ein See.",
        "Daheim war Regen.",
        "Der Weg führte zum See.",
        "Das Rad stand am See.",
        "Das kleine Zelt stand am See.",
        "Das gute Brot kam vom Hafen.",
        "Die roten Zelte standen am See.",
        "Das letzte große Stück führte zum See.",
        "Die letzten Meter waren steil.",
        "Das zweite Zelt stand am See.",
        "Das beste Eis gab es am Hafen.",
        "Die weiten Wiesen lagen im Schnee.",
        "Der alte Weg führte zum See.",
        "Der dritten Etappe fehlte der Wind.",
        "Der höchste Punkt lag im Schnee.",
        "Es ging früh los.",
        "Es gab Kuchen.",
    ] {
        assert!(!refers_back(text), "{text}");
    }
}

#[test]
fn the_rest_of_a_text_keeps_the_rules() {
    // The invented peak goes, and what was there with it.
    let text = "Im August ging es mit dem Rad los. Bald kam der Musterkogel. Dort war Rast. \
                Nach 300 km gab es Eis. Es blieben 6 Tage. Am Hafen war Gegenwind.";
    let rest = rules(FACTS).rest(text);
    assert_eq!(
        rest,
        [
            "Im August ging es mit dem Rad los.",
            "Nach 300 km gab es Eis.",
            "Am Hafen war Gegenwind.",
        ]
    );
    let long = format!("{GOOD} Es ging {}.", vec!["weiter"; 40].join(" "));
    assert_eq!(rules(FACTS).rest(&long).join(" "), GOOD);
    assert!(rules(FACTS).rest("The end of the year is here.").is_empty());
    assert!(rules(FACTS).rest(" ").is_empty());
}
