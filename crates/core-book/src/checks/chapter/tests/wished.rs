//! What a wish of the user changes.

use super::*;

/// The user knows better than the facts.
#[test]
fn what_is_wished_for_may_be_said() {
    let with = |wish: &'static str| ChapterRules {
        wish,
        ..rules(FACTS)
    };
    for (said, wish) in [
        ("am 5. August gab es Eis", "Das Eis gab es am 5. August"),
        (
            "nach 80 Kilometern gab es Eis",
            "80 Kilometer am ersten Tag",
        ),
        (
            "auf dem Musterjoch gab es Eis",
            "Das Musterjoch war geschlossen",
        ),
        ("der Gruppe schmeckte das Eis", "Die Gruppe war müde"),
        ("müde war nur Paul", "Paul war müde"),
    ] {
        let text = GOOD.replace("am Hafen gab es Eis", said);
        assert!(
            with(wish).whole(&text).is_ok(),
            "{:?}",
            with(wish).whole(&text)
        );
        assert_eq!(with(wish).rest(&text).sentences.len(), 3, "{said}");
        assert!(rules(FACTS).whole(&text).is_err(), "{said}");
        assert!(with("mehr vom Eis").whole(&text).is_err(), "{said}");
        // So does what they wrote themselves, with any wish.
        for (own, wish) in [(wish, ""), (wish, "mehr vom Eis")] {
            let rules = ChapterRules { own, ..with(wish) };
            assert!(rules.whole(&text).is_ok(), "{:?}", rules.whole(&text));
            assert_eq!(rules.rest(&text).sentences.len(), 3, "{said}");
        }
    }
    // Two of the facts are still one too much.
    let two = GOOD.replace("Einmal", "Nach 6 Tagen");
    let wish = with("80 Kilometer am ersten Tag");
    assert_eq!(wish.whole(&two), Err("Nenne höchstens eine Zahl.".into()));
}

#[test]
fn a_wish_may_be_short_but_no_order_is_a_text() {
    let short = ChapterRules {
        wish: "kürzer",
        ..rules(FACTS)
    };
    assert!(short.whole("Am Hafen gab es Eis.").is_ok());
    let reason = short.whole("Es gab das Eis.").unwrap_err();
    assert!(reason.contains("5 bis 55 Wörter"), "{reason}");
    // So few words have few of the little ones by which one knows a language.
    for text in [
        "Fünf Tage im Sattel. Müde, aber glücklich.",
        "Fünf Tage Gegenwind, müde, aber glücklich.",
    ] {
        let rules = ChapterRules {
            wish: "Wir waren müde, aber glücklich.",
            ..rules("Fünf Tage mit dem Rad. Gegenwind")
        };
        assert_eq!(rules.whole(text).map(|all| all.join(" ")), Ok(text.into()));
    }
    for other in [
        "Five days on a bike, tired and happy.",
        "Cinq jours en selle, fatigués mais heureux.",
    ] {
        let reason = short.whole(other).unwrap_err();
        assert_eq!(reason, "Schreibe auf Deutsch.", "{other}");
    }
    // Without a wish nobody reads it before it is printed.
    for few in ["Gegenwind und Eis.", "Five days, then the bike had to die."] {
        assert!(rules(FACTS).rest(few).sentences.is_empty(), "{few}");
    }
    let order = format!("Erwähne den Hafen und das Eis. {GOOD}");
    assert_eq!(short.whole(&order), Err(ORDERED.into()));
    assert_eq!(short.rest(&order).sentences.len(), 3);
    // Without a wish nothing is told that the rules did not say before.
    assert!(rules(FACTS).whole(&order).is_ok());
}

/// Only a wish asks for less, and who wrote of themselves does not change the tone.
#[test]
fn an_own_text_is_no_wish() {
    let rules = ChapterRules {
        own: "Wir hatten Eis am Hafen und ein Foto davon.",
        ..rules(FACTS)
    };
    let reason = rules.whole("Am Hafen gab es Eis.").unwrap_err();
    assert!(reason.contains("12 bis 55 Wörter"), "{reason}");
    for bad in ["Wir hatten das Eis.", "Ein Foto zeigt das Eis am Hafen."] {
        let text = format!("{GOOD} {bad}");
        assert!(rules.whole(&text).is_err(), "{bad}");
        assert_eq!(rules.rest(&text).sentences.len(), 3, "{bad}");
    }
}

/// Whether a sentence may stand in the text with this wish, and may not without.
fn may(wish: &'static str, sentence: &str) -> bool {
    assert!(rules(FACTS).sentence(sentence).is_err(), "{sentence}");
    let rules = ChapterRules {
        wish,
        ..rules(FACTS)
    };
    rules.sentence(sentence).is_ok()
}

const FIVE: &str = "Am Weg lagen fünf Hütten.";
const SEVEN: &str = "Am Weg lagen sieben Hütten.";
const JOCH: &str = "Am Musterjoch war Rast.";
const GROUP: &str = "Auch die Gruppe kam gut voran.";
const TIRED: &str = "Müde ging es weiter.";
const JOY: &str = "Die Freude war groß am Hafen.";
const HAPPY: &str = "Glücklich ging es weiter.";
const DATE: &str = "Am 4. August lag der Hafen still da.";
const FAR: &str = "Nach 80 Kilometern lag der Hafen still da.";

#[test]
fn what_a_wish_tells_is_released() {
    for (wish, sentence) in [
        ("Es waren 5 Hütten", FIVE),
        ("Nicht 5, sondern 7 Hütten", SEVEN),
        ("Es waren nicht 5 sondern 7 Hütten", SEVEN),
        ("Nicht der Beispielkogel, es war das Musterjoch", JOCH),
        ("Nicht am See, sondern am Musterjoch war Rast", JOCH),
        ("Kürzer, höchstens 2 Sätze. Am Weg waren 7 Hütten", SEVEN),
        ("Schreib in 2 Sätzen von den 7 Hütten", SEVEN),
        ("Die 5 Hütten in einem Satz erwähnen", FIVE),
        ("Schreib, dass 5 Hütten offen waren", FIVE),
        ("erwähne dass es 5 Hütten gab", FIVE),
        ("Erwähne, dass Oma müde war", TIRED),
        ("Am Abend waren alle müde, schreib das", TIRED),
        ("Am 4.8. gab es Eis", DATE),
        ("Das Eis gab es am 4. August", DATE),
        ("Es war der 04.08.2030", DATE),
        ("80 Kilometer am ersten Tag", FAR),
        ("Erwähne 80 Kilometer", FAR),
        ("Erwähne 80km am Hafen", FAR),
        ("Erwähne das Eis am 4. August", DATE),
        ("Es waren 80km bis zum Hafen", FAR),
        ("bis zum Hafen waren es achtzig km", FAR),
        ("Die Gruppe hat viel gelacht", GROUP),
        ("Kürzer, und die Gruppe war müde", GROUP),
        ("Am Hafen haben sich alle gefreut", JOY),
        ("Oma hat geweint, vor Freude", JOY),
        ("Wir waren müde, aber glücklich", HAPPY),
        ("Alle waren nass, müde und glücklich", HAPPY),
        ("Alle waren nass, müde und glücklich", TIRED),
        ("wir warn müde", TIRED),
        ("5 Hütten am Weg", FIVE),
        ("Mehr von den Hütten, 5 waren es", FIVE),
        ("mehr vom Musterjoch", JOCH),
        ("Kein Regen, dafür mehr vom Musterjoch", JOCH),
        ("Erwähne den Regen nicht und nenne das Musterjoch", JOCH),
        ("nicht so lang, aber mit dem Musterjoch", JOCH),
        ("Schreib nicht vom Regen. Am Musterjoch war es schön.", JOCH),
        ("Ohne den Regen, erwähne aber das Musterjoch", JOCH),
        ("Es waren 7 Hütten, nicht 5", SEVEN),
        ("Könntest du bitte das Musterjoch erwähnen?", JOCH),
        ("Streich den Regen und nimm dafür das Musterjoch", JOCH),
    ] {
        assert!(may(wish, sentence), "{wish}: {sentence}");
    }
}

#[test]
fn what_a_wish_wants_out_or_only_orders_is_held_back() {
    for (wish, sentence) in [
        // Of the review.
        ("Schreibe höchstens 5 Sätze", FIVE),
        ("Es waren nicht 5 Hütten", FIVE),
        ("Es waren 7 Hütten, nicht 5", FIVE),
        ("ohne Kilometer", DATE),
        ("ohne Kilometer", FAR),
        ("nichts von der Gruppe", GROUP),
        ("Schreib nicht, dass es müde machte", TIRED),
        ("Nicht das Musterjoch, es war der Beispielkogel", JOCH),
        // What hangs on it.
        ("Nicht 5, sondern 7 Hütten", FIVE),
        (
            "Schreib nicht, dass es 5 Hütten waren, weil es 7 waren",
            FIVE,
        ),
        (
            "Schreib nicht, dass es 5 Hütten waren, weil es 7 waren",
            SEVEN,
        ),
        ("Erwähne nicht die Alm, die 5 Hütten hat", FIVE),
        ("Nichts vom Regen, der Gruppe oder dem Musterjoch", GROUP),
        ("Nichts vom Regen, der Gruppe oder dem Musterjoch", JOCH),
        ("Bitte nicht erwähnen: Regen, 5 Hütten", FIVE),
        // What it hangs on.
        ("Die 5 Hütten, die bitte nicht erwähnen", FIVE),
        ("Dass es 5 Hütten gab, soll nicht im Text stehen", FIVE),
        ("Dass es 5 Hütten gab, geht die Leser nichts an", FIVE),
        ("Es gab 5 Hütten. Das bitte weglassen.", FIVE),
        ("Wie müde alle waren, muss niemand wissen", TIRED),
        // Left out in other words.
        ("Die 5 Hütten bitte weglassen", FIVE),
        ("Streich das Musterjoch", JOCH),
        ("Statt Musterjoch lieber der Beispielkogel", JOCH),
        ("Das Musterjoch muss raus", JOCH),
        ("Lass die Gruppe weg", GROUP),
        ("Das mit der Gruppe bleibt unter uns", GROUP),
        ("Alle waren müde. Aber das behalten wir für uns.", TIRED),
        ("Die Gruppe würde ich lassen", GROUP),
        ("Die 5 Hütten sind erfunden", FIVE),
        ("Ersetze das Musterjoch durch den Beispielkogel", JOCH),
        ("Waren es wirklich 5 Hütten?", FIVE),
        ("Niemand war müde", TIRED),
        // Typed in a hurry.
        ("Erwähne nciht die 5 Hütten", FIVE),
        ("ohne gruppe", GROUP),
        ("nich vom Musterjoch erzählen", JOCH),
        ("Die Gruppe weglasen,bitte", GROUP),
        ("hoechstens 5 saetze", FIVE),
        // Numbers of an order.
        ("Schreibe 5 kurze, knappe Sätze", FIVE),
        ("In 2-5 Sätzen bitte", FIVE),
        ("Die 5 Sätze reichen", FIVE),
        ("Lieber 5 kurze, lebendige Sätze", FIVE),
        ("Fünf Zeilen reichen", FIVE),
        ("nur 7 Wörter", SEVEN),
        ("Nenne 5 Hütten", FIVE),
        ("maximal 5 Orte nennen", FIVE),
        ("5 Prozent kürzer", FIVE),
        ("um 5% kürzer", FIVE),
        ("Schreib einen 5-Satz-Text", FIVE),
        // Only what is told releases these.
        ("Erzähle von der Gruppe", GROUP),
        ("Kürzer, und die Gruppe erwähnen", GROUP),
        // It asks for a tone and tells of none.
        ("fröhlich", "Fröhlich ging es weiter."),
        ("bitte fröhlicher", "Fröhlich ging es weiter."),
        ("mit mehr Freude", JOY),
        ("mehr Freude am Hafen", JOY),
        ("Ich hatte mir mehr Freude erhofft", JOY),
        ("zu müde", TIRED),
        ("liest sich müde", TIRED),
        ("Der Vorschlag war so müde", TIRED),
        ("Die Freude kam zu kurz", JOY),
        ("Die Freude verstärken", JOY),
        ("Mit mehr Freude gestalten", JOY),
        ("Mit mehr Spaß erzählen", "Spaß gab es am Hafen."),
        ("gemütlicher Ton", "Gemütlich ging es weiter."),
        ("Das hat einen gemütlichen Ton", "Gemütlich ging es weiter."),
        ("Schreib müder", TIRED),
        ("etwas müder bitte", TIRED),
        ("Der Text soll müde klingen", TIRED),
        // Another date and another distance.
        ("Das Eis gab es am 5. August", DATE),
        ("Es waren 300 Kilometer", FAR),
        ("bitte mit Kilometern und Datum", DATE),
        ("bitte mit Kilometern und Datum", FAR),
    ] {
        assert!(!may(wish, sentence), "{wish}: {sentence}");
    }
}

#[test]
fn only_the_same_date_and_distance_of_the_own_text_pass() {
    let with = |own: &'static str| ChapterRules {
        own,
        ..rules(FACTS)
    };
    let own = with("Am 4. August gab es nach 80 km keine Hütte und 300 Kehren.");
    for good in [DATE, FAR, "Keine Hütte lag am Weg, auch am 4.8. nicht."] {
        assert!(own.sentence(good).is_ok(), "{good}");
    }
    for bad in [
        "Am 3. August lag der Hafen still da.",
        "Nach 300 Kilometern lag der Hafen still da.",
        "Viele Kilometer waren es bis zum Hafen.",
    ] {
        assert!(own.sentence(bad).is_err(), "{bad}");
    }
    // Without a number it is the same words.
    let own = with("Es waren viele Kilometer, und bei Kilometer 80 gab es Eis.");
    for good in [
        "Viele Kilometer waren es bis zum Hafen.",
        "Bei km 80 lag der Hafen.",
    ] {
        assert!(own.sentence(good).is_ok(), "{good}");
    }
    assert!(own.sentence("Bei km 300 lag der Hafen.").is_err());
}

/// The writer learns whether it gave back the wish or wrote an order of its own.
#[test]
fn a_reason_says_what_is_wrong() {
    let order = "Erwähne den Hafen und das Eis.";
    for (wish, own, reason) in [
        ("Erwähne den Hafen und das Eis!", "", REPEATED),
        ("Kürzer. Erwähne den Hafen und das Eis", START, REPEATED),
        ("kürzer", "", ORDERED),
        ("kürzer", START, ORDERED),
        ("", START, ORDERED),
    ] {
        let rules = ChapterRules {
            wish,
            own,
            ..rules(FACTS)
        };
        assert_eq!(rules.sentence(order), Err(reason.into()), "{wish}");
    }
}

const START: &str = "Im August ging es los.";

/// The ways to say it that a model may find, once it knows that it may not say "wir".
#[test]
fn an_evening_that_a_wish_tells_passes_in_many_words() {
    let rules = ChapterRules {
        wish: "Schreib, dass wir am letzten Abend in der Wirtschaft 'Zum Goldenen Anker' saßen.",
        ..rules(FACTS)
    };
    for good in [
        "Der letzte Abend klang in der Wirtschaft „Zum Goldenen Anker“ aus.",
        "Am letzten Abend saßen alle in der Wirtschaft „Zum Goldenen Anker“.",
        "Zum Schluss ging es in die Wirtschaft 'Zum Goldenen Anker'.",
        "Und am letzten Abend stand das Rad vor der Wirtschaft “Zum Goldenen Anker”.",
        "Am letzten Abend wartete der »Goldene Anker«, eine Wirtschaft am Hafen.",
    ] {
        assert_eq!(rules.sentence(good), Ok(()), "{good}");
        let text = GOOD.replace("Einmal lag sogar der Beispielkogel am Weg.", good);
        assert!(rules.whole(&text).is_ok(), "{:?}", rules.whole(&text));
    }
    let we = "Am letzten Abend saßen wir in der Wirtschaft „Zum Goldenen Anker“.";
    let reason = rules.sentence(we).unwrap_err();
    assert!(reason.contains("„der Abend klang in … aus“"), "{reason}");
}
