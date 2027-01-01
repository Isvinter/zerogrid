//! Where home is stays out, unless the user says it.

use super::*;

const AWAY: &str = "In Heimdorf ging es los, und bald kam auch der Gegenwind dazu.";

/// What is told with this wish by a writer that always tells of home, which a note has.
fn with(wish: Option<&str>, facts: &str, place: Option<&str>) -> Option<String> {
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
        ..of(&told, PLAIN, wish)
    };
    let always = text(&[PEAK, AWAY, END]);
    let models = Models::new(vec![Ok(always.clone()), Ok(always)], &no_rain);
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
    ] {
        assert_eq!(with(wish, FACTS, None), without, "{wish:?}");
    }
}

#[test]
fn what_the_user_says_of_it_may_be_told() {
    let all = Some(text(&[PEAK, AWAY, END]));
    for wish in [
        "Los ging es in Heimdorf",
        "Beginne in Heimdorf und erwähne den Regen nicht",
        "In Heimdorf hat es nicht geregnet",
    ] {
        assert_eq!(with(Some(wish), FACTS, None), all, "{wish}");
    }
    // As the first time: in the keywords, or a place of the chapter with this name.
    let facts = FACTS.replace("Gegenwind", "Abfahrt in Heimdorf, Gegenwind");
    assert_eq!(with(None, &facts, None), all);
    assert_eq!(with(None, FACTS, Some("Heimdorf")), all);
}
