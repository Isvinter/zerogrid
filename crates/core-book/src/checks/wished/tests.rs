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
        "Beginn der Tour war am Hafen.",
        "Beton lag am Hafen.",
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
        ("kürzer", &["+kürzer"]),
        ("Kürzer, fröhlicher und ohne Regen", &["+Kürzer,"]),
        (
            "80 Kilometer am ersten Tag",
            &["+80 Kilometer am ersten Tag"],
        ),
        ("Der Text ist steif", &["+Der Text ist steif"]),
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
            &["Es waren 12,5 km", "+sondern am 4. August."],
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

/// Whether all of a wish but its orders counts as what was, or nothing of it.
#[test]
fn only_a_clause_of_what_was_tells() {
    for wish in [
        // Of the trials and the reviews.
        "Emma war am zweiten Tag auch dabei.",
        "Schreib, dass wir am letzten Abend in der Wirtschaft „Zum Goldenen Anker“ saßen.",
        "Oma und Opa waren die ersten drei Tage mit, es gab jeden Abend Kaiserschmarrn.",
        "Im Gasthof hat Emma gesungen",
        "Im Zelt hat es die ganze Nacht geregnet",
        "Nach dem Gewitter kam Paul dazu",
        // Others.
        "Paul hat uns am Musterjoch 7 Pfannkuchen gebacken",
        "Opa hat in Musterau gewartet und Kuchen mitgebracht",
        "es gab eis am hafen",
        "Oma kochte Suppe",
        "Alle lachten",
        "Dann spielte Emma Gitarre",
        "am abend kochte oma suppe",
        "Das schmeckte allen",
        "Am Abend wurde gesungen",
        "Emma ist vom Steg gesprungen",
        "Die Kette ist gerissen, und Paul hat sie repariert",
        "Wir sind erst um Mitternacht losgefahren",
        "Der Regen hörte auf, als Emma ankam",
        "Als Emma ankam, hörte der Regen auf",
        "Weil es regnete, spielten alle im Zelt",
        "Könntest du noch schreiben, dass Oma gewartet hat?",
        "Dass Paul dabei war, bitte erwähnen",
        "Wichtig ist, dass Emma dabei war",
        "Paul musste dreimal schieben und reiste dann ab",
        "Der letzte Abend war der schönste",
        "Es ging bis auf den Beispielkogel",
        "Paul hat den Schlüssel vergessen",
        "Alle wollten ans Meer",
        "Emma war dabei und bitte kürzer",
        "Kürzer, das Eis gab es am Hafen",
        "Emma hatte Geburtstag",
        "Opa wurde 70",
        "Die Bremse quietschte die ganze Zeit",
        "Nachts hörte man die Wellen",
        "Mittags haben wir im See gebadet",
        "Ergänze: Opa kam mit dem Zug nach",
        "Wir übernachteten beim Bauern",
        "Und Paul hat geschnarcht!",
        "Füg noch ein, dass es Pfannkuchen gab",
        "Vor dem Regen retteten wir uns in eine Scheune",
        "Die Brücke war gesperrt",
        "Oma hat Karten geschrieben",
        "Erwähne Paul, der war auch dabei",
    ] {
        assert!(!told_in(wish).is_empty(), "{wish}");
    }
    for wish in [
        // Of the trials and the reviews.
        "Nicht so viele Ortsnamen, lieber wie es sich angefühlt hat.",
        "Schreib mehr über die Menschen, die wir getroffen haben.",
        "fröhlich",
        "mit mehr Freude",
        "zu müde",
        "liest sich müde",
        "gemütlicher Ton",
        "lustig",
        "poetisch",
        "etwas mehr Humor",
        "mit Witz",
        "Etwas mehr vom Essen",
        "zu trocken",
        "für Kinder",
        "Der Anfang gefällt mir, das Ende ist langweilig",
        "Emma dabei",
        // Others: a tone, an order, an opinion of the text.
        "Schreib mehr über die Menschen die wir getroffen haben",
        "Mehr vom Tag, an dem es geregnet hat",
        "Beschreibe den Abend, als Emma gesungen hat",
        "Lieber wie es sich angefühlt hat",
        "Etwas leichte Sprache und nette Worte",
        "Ganz leichte Sprache",
        "Das hat einen gemütlichen Ton",
        "Die Kinder haben gute Laune",
        "Der erste Vorschlag war besser",
        "Der Text war mir zu steif",
        "Die alte Fassung hat mehr erzählt",
        "Der Anfang hat mir gut gefallen",
        "Ich hatte mir mehr Gefühl erhofft",
        "Ich hatte gern mehr vom Eis",
        "Ich fand das Ende gut",
        "Ich wollte etwas Lustiges",
        "Das hattest du schon gesagt",
        "Das Eis kam bei dir etwas kurz",
        "mit verrückten Einfällen",
        "die verrückten Einfälle",
        "ein paar verrückte Einfälle",
        "das lustigste zuerst",
        "Hast du an Paul gedacht",
        "Der Ton ist gestelzt",
        "Das ist gut gelungen",
        "das sind die ersten tage",
        "die hütten und die leute",
        "heute bitte fröhlich",
        "Die schönsten Momente",
        "In Musterau starten",
        "Das Ende könnte kürzer",
        "Dass es müde klingt, ist schade",
        "Es wirkte zu steif",
        "Der Schluss war mir zu abrupt",
        "Die Pfannkuchen haben gefehlt",
        "Erzähl von den Leuten, die dabei waren",
        "Was Emma gesagt hat, wäre schön",
        "Schreib so, wie Oma erzählt hat",
        "Du hast das Eis vergessen",
        "Mehr von der nächtlichen Fahrt",
        "Ich hätte gedacht, da kommt mehr vom Meer",
        // In a doubt: it may be the text that has become so.
        "Es ist spät geworden",
        "Ich möchte, dass es gemütlich war",
        "Paul war nicht dabei",
        "Alle mochten es bis auf Paul",
        "",
    ] {
        assert_eq!(told_in(wish), "", "{wish}");
    }
}
