//! Where home is stays out, unless the user says it.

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

#[test]
fn a_note_does_not_tell_where_home_is() {
    let without = Some(text(&[PEAK, END]));
    for wish in [
        None,
        Some("kürzer"),
        Some("Erwähne Heimdorf nicht"),
        Some("Lass Heimdorf weg, und schreib mehr vom Eis"),
        Some("Mehr vom Eis, ohne Heimdorf"),
        // Who only tells it did not ask for it, and it is not missed in the text.
        Some("In Heimdorf hat es geregnet"),
        Some("Wir sind in Heimdorf gestartet, schreib lieber am Hafen"),
    ] {
        assert_eq!(with(wish, FACTS, None), without, "{wish:?}");
    }
}

#[test]
fn what_the_user_says_of_it_may_be_told() {
    let all = Some(text(&[PEAK, AWAY, END]));
    for wish in ["Beginne in Heimdorf", "Kürzer. Erwähne Heimdorf."] {
        assert_eq!(with(Some(wish), FACTS, None), all, "{wish}");
    }
    // As the first time: in the keywords, or a place of the chapter with this name.
    let facts = FACTS.replace("Gegenwind", "Abfahrt in Heimdorf, Gegenwind");
    for wish in [None, Some("kürzer")] {
        assert_eq!(with(wish, &facts, None), all);
        assert_eq!(with(wish, FACTS, Some("Heimdorf")), all);
    }
    // But not against what the user wants.
    let without = Some(text(&[PEAK, END]));
    for wish in ["Erwähne Heimdorf nicht", "Kürzer und ohne Heimdorf"] {
        assert_eq!(with(Some(wish), &facts, None), without, "{wish}");
        assert_eq!(with(Some(wish), FACTS, Some("Heimdorf")), without, "{wish}");
    }
}

#[test]
fn what_the_user_wrote_of_it_may_be_told_again() {
    let (without, all) = (text(&[PEAK, END]), text(&[PEAK, AWAY, END]));
    let now = text(&["Los ging es in Heimdorf bei Sonne.", PEAK, PAN]);
    for wish in [None, Some("kürzer"), Some("Erwähne den Regen nicht")] {
        let answer = beside((&now, true), wish, FACTS, None);
        assert_eq!(answer.as_ref(), Some(&all), "{wish:?}");
        // A model may have taken it from a note.
        let answer = beside((&now, false), wish, FACTS, None);
        assert_eq!(answer.as_ref(), Some(&without), "{wish:?}");
    }
    // What the user wants now counts more than what they wrote.
    for wish in ["Erwähne Heimdorf nicht", "Kürzer, und ohne Heimdorf"] {
        let answer = beside((&now, true), Some(wish), FACTS, None);
        assert_eq!(answer.as_ref(), Some(&without), "{wish}");
    }
}
