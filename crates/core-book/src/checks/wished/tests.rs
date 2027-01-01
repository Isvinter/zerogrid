use super::*;

#[test]
fn an_order_is_told_from_what_was() {
    for order in [
        "Erwähne den Regen nicht.",
        "Bitte kürzer.",
        "Den Regen nicht erwähnen.",
        "Schreib über das Essen!",
        "Das bitte weglassen.",
        "Bitte das Eis erwähnen.",
        "Streich die Hütte.",
    ] {
        assert!(is_order(order), "{order}");
    }
    for told in [
        "Paul war auch dabei.",
        "Am Abend blieb Zeit, Karten zu schreiben.",
        "Und dann, ganz am Ende, das Meer.",
        "Sage und schreibe 300 Kehren waren es.",
        "Auf Pauls Bitte ging es noch einmal ans Meer.",
        "Am Abend wollte Oma noch Karten schreiben.",
        "",
    ] {
        assert!(!is_order(told), "{told}");
    }
}

#[test]
fn a_word_typed_in_a_hurry_is_known() {
    for (word, meant) in [
        ("nicht", "nicht"),
        ("nciht", "nicht"),
        ("nich", "nicht"),
        ("nichht", "nicht"),
        ("onhe", "ohne"),
        ("weglasen", "weglassen"),
    ] {
        assert!(typed_as(word, meant), "{word}");
    }
    for (word, meant) in [
        ("nacht", "nicht"),
        ("licht", "nicht"),
        ("nichte", "nicht"),
        ("eine", "keine"),
        ("", "ohne"),
    ] {
        assert!(!typed_as(word, meant), "{word}");
    }
}

/// Each on a line of its own: what it tells, and behind a "+" what it only asks for.
#[test]
fn a_wish_falls_into_what_it_tells_and_what_it_asks_for() {
    for (wish, parts) in [
        ("", &[][..]),
        ("kürzer", &[]),
        ("Kürzer, fröhlicher und ohne Regen", &[]),
        ("Der Text ist langweilig", &["+Der Text ist langweilig"]),
        ("höchstens 2 Sätze", &["+höchstens Sätze"]),
        ("Paul war dabei", &["Paul war dabei"]),
        (
            "Erwähne, dass Paul dabei war",
            &["dass Paul dabei war", "+Erwähne,"],
        ),
        (
            "Nenne die 7 Hütten und 3 Gipfel",
            &["+Nenne die 7 Hütten und Gipfel"],
        ),
        (
            "Nicht am See, sondern am 4. August. Es waren 12,5 km",
            &["sondern am 4. August.", "Es waren 12,5 km"],
        ),
        (
            "Ich möchte, dass es fröhlich ist",
            &["+Ich möchte,", "+dass es fröhlich ist"],
        ),
    ] {
        let told = Told::of(wish);
        let asked = told.asked.lines().map(|line| format!("+{line}"));
        let all: Vec<String> = told.told.lines().map(str::to_owned).chain(asked).collect();
        assert_eq!(all, parts, "{wish}");
    }
}
