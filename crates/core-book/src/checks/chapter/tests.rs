use super::*;

mod wished;

const FACTS: &str = "\
Zeit: 3. bis 8. August
Tage: 6
Art: Radtour
Kehren: 300
Höchster Punkt: 2.104 m
4. August: Beispielkogel
Stichworte: Gegenwind, Eis am Hafen";
/// 32 words in three sentences.
const GOOD: &str = "\
Im August ging es mit dem Rad los, und bald kam der Gegenwind dazu. \
Einmal lag sogar der Beispielkogel am Weg. \
Am Ende waren 300 Kehren geschafft, und am Hafen gab es Eis.";

fn rules(known: &str) -> ChapterRules<'_> {
    static NOTHING: Unsaid = Unsaid::nothing();
    ChapterRules {
        known,
        examples: &[],
        unsaid: &NOTHING,
        wish: "",
        own: "",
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
fn a_text_has_12_to_55_words() {
    let of = |n: usize| {
        let filler = vec!["weiter"; n - 5].join(" ");
        format!("Es ging los und {filler}. Schluss.")
    };
    assert!(rules("").whole(&of(12)).is_ok());
    assert!(rules("").whole(&of(55)).is_ok());
    for text in [of(11), of(56)] {
        let reason = rules("").whole(&text).unwrap_err();
        assert!(reason.contains("12 bis 55 Wörter"), "{reason}");
    }
}

#[test]
fn a_text_has_one_to_four_sentences() {
    let five = format!("{GOOD} Geschafft. Heim.");
    assert!(refused(&five).contains("1 bis 4 Sätze"));
    let one = GOOD.replace(". ", ", ");
    assert!(rules(FACTS).whole(&one).is_ok());
    assert!(rules(FACTS).whole(&format!("{GOOD} Geschafft.")).is_ok());
}

#[test]
fn one_number_is_enough_and_it_is_known() {
    let two = GOOD.replace("Einmal", "Nach 6 Tagen");
    assert_eq!(refused(&two), "Nenne höchstens eine Zahl.");
    let wrong = GOOD.replace("300", "310");
    assert_eq!(refused(&wrong), "Die Zahl 310 steht nicht in den Fakten.");
    let words = GOOD.replace("300 Kehren", "sieben Etappen");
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
fn nobody_speaks_and_no_group_is_named() {
    // Also if a note does.
    let noted = format!("{FACTS}\nNotiz: da waren wir als Gruppe, und man hat uns gesehen");
    for (part, word) in [
        ("hatten wir 300 Kehren geschafft", "wir"),
        ("hatte man 300 Kehren geschafft", "man"),
        ("hatte die Gruppe 300 Kehren geschafft", "gruppe"),
        ("lagen 300 Kehren hinter uns", "uns"),
    ] {
        let text = GOOD.replace("waren 300 Kehren geschafft", part);
        let reason = rules(&noted).whole(&text).unwrap_err();
        assert!(reason.contains(&format!("„{word}“")), "{reason}");
    }
    let mankind = GOOD.replace("Einmal lag", "Manchmal lag");
    assert!(rules(FACTS).whole(&mankind).is_ok());
}

#[test]
fn what_is_printed_beside_the_text_is_not_in_it() {
    let known = format!("{FACTS}\n28. Juni und 3. bis 8. August, 300 km");
    for part in [
        "Am 4. August lag",
        "Am 28.6. lag",
        "Am 28.06.2030 lag",
        "Vom 3. bis 8. August lag",
        "Nach 300 km lag",
        "Nach 300 Kilometern lag",
    ] {
        let text = format!("{part} einmal sogar der Beispielkogel am Weg.");
        let reason = rules(&known).sentence(&text).unwrap_err();
        assert!(reason.contains("daneben"), "{part}: {reason}");
    }
    for text in [
        "Im August ging es los.",
        "Der Beispielkogel ist 2.104 m hoch.",
        "Nach 300 Kehren kam der August.",
    ] {
        assert_eq!(rules(&known).sentence(text), Ok(()), "{text}");
    }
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
    assert_eq!(rules.rest(GOOD).sentences.len(), 2);
}

#[test]
fn what_refers_to_a_sentence_goes_with_it() {
    let sentences = split(
        "Es ging los. Oben war Rast. Dort gab es Tee. Kurz darauf ging es heim. Der Tag war lang.",
    );
    let kept = without(&sentences, |i, _| i != 1);
    assert_eq!(kept.sentences, ["Es ging los.", "Der Tag war lang."]);
    assert!(!kept.headless);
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
fn a_single_sentence_from_further_on_is_nothing() {
    let sentences = split("Es ging los. Bald kam der Gipfel. Der Tag war lang.");
    for (gone, headless, left) in [
        (&[][..], false, 3),
        (&[0], true, 2),
        (&[1], false, 2),
        (&[1, 2], false, 1),
        (&[0, 1], true, 0),
        (&[0, 2], true, 0),
    ] {
        let kept = without(&sentences, |i, _| !gone.contains(&i));
        assert_eq!(kept.headless, headless, "{gone:?}");
        assert_eq!(kept.with_a_beginning().sentences.len(), left, "{gone:?}");
    }
}

#[test]
fn the_rest_of_a_text_keeps_the_rules() {
    // The invented peak goes, and what was there with it.
    let text = "Im August ging es mit dem Rad los. Bald kam der Musterkogel. Dort war Rast. \
                Nach 300 Kehren gab es Eis. Es blieben 6 Tage. Am Hafen war Gegenwind.";
    let rest = rules(FACTS).rest(text);
    assert_eq!(
        rest.sentences,
        [
            "Im August ging es mit dem Rad los.",
            "Nach 300 Kehren gab es Eis.",
            "Am Hafen war Gegenwind.",
        ]
    );
    let long = format!("{GOOD} Es ging {}.", vec!["weiter"; 40].join(" "));
    assert_eq!(rules(FACTS).rest(&long).sentences.join(" "), GOOD);
    for nothing in ["The end of the year is here.", " "] {
        assert!(rules(FACTS).rest(nothing).sentences.is_empty());
    }
}

#[test]
fn a_worn_phrase_is_named_however_it_is_bent() {
    for (sentence, phrase) in [
        (
            "Knapp eine Woche in den Bergen, beginnend beim Turm.",
            "beginnend",
        ),
        ("Eine Reise, BEGINNEND mit dem Hafen.", "beginnend"),
        ("Im Zentrum lag der See.", "im Zentrum"),
        ("Alles stand im Zeichen des Windes.", "im Zeichen"),
        ("Die Tage standen ganz im Zeichen des Windes.", "im Zeichen"),
        (
            "Im Mai stand der Hafen auf dem Programm.",
            "auf dem Programm",
        ),
        ("Dann schloss sich eine Radtour an.", "schloss sich an"),
        ("Zwei Tage am Meer schlossen sich an.", "schloss sich an"),
        ("Dann schloß sich eine Radtour an.", "schloss sich an"),
        (
            "Im Mai schloss sich eine Radtour an, danach war Rast.",
            "schloss sich an",
        ),
        (
            "Im Mai schloss sich eine Radtour an und später das Meer.",
            "schloss sich an",
        ),
        ("Im Zentrum der Tage lag der See.", "im Zentrum"),
        ("Der See stand im Zentrum von allem.", "im Zentrum"),
        ("Im Zentrum des Interesses lag der See.", "im Zentrum"),
        (
            "Den krönenden Abschluss gab das Meer.",
            "krönender Abschluss",
        ),
        (
            "Das Meer war ein krönender Abschluss.",
            "krönender Abschluss",
        ),
        ("Zwei Tage später ging es weiter zum See.", "ging es weiter"),
        ("Weiter ging es zum See.", "ging es weiter"),
    ] {
        for text in [
            sentence.to_owned(),
            format!("Es war Mai. {sentence} Schluss."),
        ] {
            let reason = worn(&text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(
                reason,
                format!("Schreibe ohne die Floskel „{phrase}“."),
                "{text}"
            );
        }
        // What is left of a text keeps it.
        let text = format!("Es war nicht weit. {sentence}");
        assert_eq!(
            rules(sentence).rest(&text).sentences.last().unwrap(),
            sentence
        );
    }
    let two = "Beginnend am Hafen, stand der See im Zentrum.";
    let both = "Schreibe ohne die Floskeln „beginnend“ und „im Zentrum“.";
    assert_eq!(worn(two).as_deref(), Some(both));
}

#[test]
fn what_only_sounds_worn_is_fine() {
    for text in [
        GOOD,
        "Am Hafen begann die Tour.",
        "Das Zentrum war der See.",
        "Einmal lag der Gipfel am Weg, und wieder ging es weiter.",
        "Das Schloss lag an der Straße.",
        "Die Tür schloss sich.",
        "Die Tür schloss sich an dem Abend von allein.",
        "Der Kreis schloss sich an der Küste.",
        "Im Zentrum von Musterstadt gab es Eis.",
        "Rast war im Zentrum der Altstadt.",
        "Im Zentrum der Stadt lag Schnee.",
        "Im Zentrum des Beispieltals lag Schnee.",
        "Mit beginnender Nacht war der Hafen da.",
        "Es war früh im beginnenden Herbst.",
        "Am Weg stand ein Zeichen.",
        "Der Abschluss war das Meer.",
        "Es ging wieder in den Schnee, und das Wetter hielt weiter.",
    ] {
        assert_eq!(worn(text), None, "{text}");
    }
}

/// A model begins like this, and no fact has the word "der".
#[test]
fn an_article_at_the_beginning_is_no_unknown_name() {
    for good in [
        "Der See und ein Eis prägten den Tag.",
        "Der Hafen lag still da, und der Gegenwind blieb.",
        "Später See, dann Hafen: So ging es dahin.",
    ] {
        assert_eq!(rules(FACTS).sentence(good), Ok(()), "{good}");
    }
    let reason = rules(FACTS).sentence("Der Beispieler See lag still da.");
    assert!(reason.unwrap_err().contains("„Beispieler“"));
}
