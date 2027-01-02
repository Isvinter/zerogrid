//! Where home is stays out. Only without a wish the user releases it, as the first time.

use super::*;

const AWAY: &str = "In Heimdorf ging es los, und bald kam auch der Gegenwind dazu.";

/// What is told with this wish by a writer that always tells of home, which a note has.
fn with(wish: Option<&str>, facts: &str, place: Option<&str>) -> Option<String> {
    beside((PLAIN, false), wish, facts, place)
}

/// The same beside this text, which may be the user's own.
fn beside(
    (now, own): (&str, bool),
    wish: Option<&str>,
    facts: &str,
    place: Option<&str>,
) -> Option<String> {
    let place = place.map(|name| town(name, [48.0, 11.0]));
    let told = ChapterTold {
        facts: format!("{facts}\n5. August: <notiz>Früh los in Heimdorf</notiz>"),
        days: vec![DayTold {
            date: date(8, 5),
            photos: Vec::new(),
            places: place.into_iter().collect(),
            is_in_part: false,
        }],
        ..told()
    };
    let near_home = ["Heimdorf am See".to_owned()];
    let of = Rewriting {
        near_home: &near_home,
        own,
        ..of(&told, now, wish)
    };
    let always = text(&[PEAK, AWAY, END]);
    let models = Models::new(vec![Ok(always); 6], &no_rain);
    let text = run(&of, &models).unwrap();
    let says = text.as_ref().is_some_and(|text| text.contains("Heimdorf"));
    if !says {
        // It goes back once, and nobody reads it.
        assert!(models.orders()[1].contains("Nenne „Heimdorf“ nicht"));
        assert!(!models.read().contains(&AWAY.to_owned()));
    }
    text
}

/// The text of the user, which names it, and keywords that do.
const OWN: &str = "Los ging es in Heimdorf bei Sonne. Am Hafen gab es Eis.";

fn with_keyword() -> String {
    FACTS.replace("Gegenwind", "Abfahrt in Heimdorf, Gegenwind")
}

#[test]
fn without_a_wish_the_user_releases_it_as_the_first_time() {
    let (without, all) = (text(&[PEAK, END]), text(&[PEAK, AWAY, END]));
    for wish in [None, Some(""), Some(" \n!")] {
        assert_eq!(with(wish, &with_keyword(), None).as_ref(), Some(&all));
        assert_eq!(beside((OWN, true), wish, FACTS, None).as_ref(), Some(&all));
        // A note does not, nor what a model may have taken from one.
        assert_eq!(with(wish, FACTS, None).as_ref(), Some(&without));
        let answer = beside((OWN, false), wish, FACTS, None);
        assert_eq!(answer.as_ref(), Some(&without));
    }
}

/// Whoever else names it. No list could say for sure what somebody wants of the place.
#[test]
fn with_a_wish_nothing_releases_it() {
    let without = Some(text(&[PEAK, END]));
    for wish in [
        // What orders it, however plainly.
        "Erwähne Heimdorf",
        "Beginne in Heimdorf",
        "Nenn Heimdorf ruhig",
        "Heimdorf soll vorkommen",
        "erwähne heimdorf",
        "Könntest du bitte Heimdorf erwähnen?",
        "Beginne in Heimdorf am See",
        "Mehr von Heimdorf",
        // What orders it and something else.
        "Beginne in Heimdorf. Mach daraus Musterau.",
        "Beginne in Heimdorf. Bitte den Namen ändern.",
        "Mehr Abstand zu Heimdorf",
        "Erwähne Heimdorf, allerdings verfremdet",
        "Nenne Heimdorf bitte Musterau",
        // What tells of it.
        "In Heimdorf hat es geregnet",
        "wir sind in heimdorf gestartet",
        "Wir sind in Heimdorf gestartet, schreib lieber am Hafen",
        "In Heimdorf ging es los, schreib einfach „daheim“",
        // What wants it out, also without its name.
        "Erwähne Heimdorf nicht",
        "Kürzer und ohne Heimdorf",
        "Lass Heimdorf weg, und schreib mehr vom Eis",
        "Ohne Heimdrof bitte",
        "Bitte den Ort anonymisieren",
        "Den Startort überspringen",
        "Ort bitte allgemein halten",
        "Schreib nicht, wo wir wohnen",
        // What does not speak of it.
        "kürzer",
        "Erwähne den Regen nicht",
        "Mehr Orte",
    ] {
        let answer = beside((OWN, true), Some(wish), &with_keyword(), None);
        assert_eq!(answer, without, "{wish}");
    }
}

/// It is another one, elsewhere, and stands in the facts.
#[test]
fn a_place_of_the_chapter_with_this_name_may_be_told() {
    let all = Some(text(&[PEAK, AWAY, END]));
    for wish in [None, Some("kürzer")] {
        assert_eq!(with(wish, FACTS, Some("Heimdorf")), all, "{wish:?}");
    }
}

/// Else one sentence would ask for it and another forbid it.
#[test]
fn the_writer_learns_once_that_a_place_of_the_user_stays_out() {
    let near_home = ["Heimdorf am See", "Berg", "Musterau-Beispielkirchen"];
    let near_home = near_home.map(str::to_owned);
    let good = text(&[PEAK, END]);
    let order_of = |facts: &str, now: &str, own: bool, wish: &str| {
        let told = ChapterTold {
            facts: facts.to_owned(),
            ..told()
        };
        let of = Rewriting {
            near_home: &near_home,
            own,
            ..of(&told, now, Some(wish))
        };
        // The place is not missed in the text: one answer is enough.
        let answer = again(&of, &[&good], honest);
        assert_eq!(answer.text.as_ref(), Some(&good), "{wish}");
        answer.orders[0].clone()
    };
    let order = |now: &str, own: bool, wish: &str| order_of(FACTS, now, own, wish);
    for (wish, name) in [
        ("Beginne in Heimdorf", "„Heimdorf“"),
        ("wir sind in heimdorf gestartet", "„Heimdorf“"),
        ("WIR SIND IN HEIMDORF GESTARTET", "„Heimdorf“"),
        (
            "Wir sind in Heimdorf am See gestartet",
            "„Heimdorf am See“ oder „Heimdorf“",
        ),
        ("Los ging es in Berg", "„Berg“"),
        ("In Musterau ging es los", "„Musterau“"),
    ] {
        let order = order(PLAIN, false, wish);
        let says = format!("Erzähle es ohne den Namen {name}: Der Ort bleibt draußen.");
        assert_eq!(order.matches(&says).count(), 1, "{wish}: {order}");
    }
    // So it is with what they wrote before.
    for order in [
        order(OWN, true, "kürzer"),
        order_of(&with_keyword(), PLAIN, false, "kürzer"),
    ] {
        assert!(order.contains("ohne den Namen „Heimdorf“"), "{order}");
    }
    // Of a note it learns nothing, as the first time.
    for wish in ["kürzer", "mehr vom Berg", "mehr vom Eis"] {
        let order = order(PLAIN, false, wish);
        assert!(!order.contains("ohne den Namen"), "{wish}: {order}");
    }
}
