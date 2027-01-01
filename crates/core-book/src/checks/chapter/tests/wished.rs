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
        ("müde war niemand", "Niemand war müde"),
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
    let order = format!("Erwähne den Hafen und das Eis. {GOOD}");
    assert_eq!(short.whole(&order), Err(REPEATED.into()));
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
