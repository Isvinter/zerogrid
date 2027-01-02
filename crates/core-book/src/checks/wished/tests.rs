use super::lists::typed_as;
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

/// Each sentence on a line of its own: what it tells, and behind a "+" what its names and
/// numbers are taken from.
#[test]
fn a_wish_falls_into_what_it_tells_and_what_it_names() {
    for (wish, parts) in [
        ("", &[][..]),
        ("kürzer", &["+kürzer"]),
        ("Kürzer, fröhlicher und ohne Regen", &["+Kürzer,"]),
        ("höchstens 2 Sätze", &["+höchstens Sätze"]),
        ("Paul war dabei", &["Paul war dabei", "+Paul war dabei"]),
        (
            "Es gab Pfannkuchen, Suppe und Eis",
            &[
                "Es gab Pfannkuchen, Suppe und Eis",
                "+Es gab Pfannkuchen, Suppe und Eis",
            ],
        ),
        (
            "Erwähne, dass Paul dabei war",
            &["dass Paul dabei war", "+Erwähne, dass Paul dabei war"],
        ),
        (
            "Ergänze: Paul war da, aber müde. Bitte kürzer.",
            &[
                "Paul war da, aber müde.",
                "+Ergänze: Paul war da, aber müde.",
                "+Bitte kürzer.",
            ],
        ),
        (
            "Paul war müde, schreib das",
            &["Paul war müde,", "+Paul war müde, schreib das"],
        ),
        (
            "Nenne die 7 Hütten und 3 Gipfel",
            &["+Nenne die 7 Hütten und Gipfel"],
        ),
        (
            "Nicht am See, sondern am 4. August. Es waren 12,5 km",
            &[
                "Es waren 12,5 km",
                "+sondern am 4. August.",
                "+Es waren 12,5 km",
            ],
        ),
        ("Paul war müde. Das bitte nicht erwähnen.", &[]),
        (
            "Paul war müde. Bitte nicht so lang.",
            &["Paul war müde.", "+Paul war müde."],
        ),
        (
            "Paul war müde. Nicht kürzer, nicht so steif.",
            &["Paul war müde.", "+Paul war müde."],
        ),
        (
            "Paul war müde. Bitte nicht so steif.",
            &["Paul war müde.", "+Paul war müde."],
        ),
    ] {
        let told = Told::of(wish);
        let named = told.named.lines().map(|line| format!("+{line}"));
        let all: Vec<String> = told.told.lines().map(str::to_owned).chain(named).collect();
        assert_eq!(all, parts, "{wish}");
    }
}

/// Those of the wishes that tell something, or that tell nothing.
fn these<'a>(wishes: &[&'a str], tell: bool) -> Vec<&'a str> {
    let wishes = wishes.iter().copied();
    wishes
        .filter(|wish| Told::of(wish).told.is_empty() != tell)
        .collect()
}

/// Whether something of a wish counts as what was, so that it is missed in a text without it.
#[test]
fn only_a_sentence_of_what_was_tells() {
    let tell = [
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
        "Alle mochten es bis auf Paul",
        "Es ist spät geworden",
        // With all that is counted up.
        "Es gab Pfannkuchen, Suppe und Eis",
        "Wir haben gebadet, gegrillt und gesungen",
        "Wir waren müde, aber glücklich",
        "Alle waren nass, müde und glücklich",
        "Oma hat geweint, vor Freude",
        // As people speak and type.
        "am 2. tag gabs regen",
        "die kette is gerissen",
        "wir warn alle platt",
        "Kette gerissen",
        "Wir haben uns total verfahren",
        "Paul ist krank geworden",
        "Am Hafen wars schön",
        "Dann gings ans Meer",
        "Paul hats verschlafen",
        "wir ham viel gelacht",
        "Zelt geflickt und weiter",
        "Kette repariert",
        "Emma hat telefoniert",
        "Opa kam kurz vorbei",
        "Emma kam kurz vor Mitternacht",
    ];
    assert!(these(&tell, false).is_empty(), "{:?}", these(&tell, false));
    let do_not = [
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
        "Das Eis kam zu kurz",
        "Emma kam kaum vor",
        "Oma ist zu kurz gekommen",
        "Lustiger geschrieben",
        "Etwas gestrafft",
        // An infinitive is no participle.
        "Mit mehr Spaß erzählen",
        "Die Freude verstärken",
        "Die Ruhe genießen",
        "Mit mehr Freude gestalten",
        "Den Anfang umgestalten",
        "Mit mehr Spaß berichten",
        "Alles mit mehr Humor betrachten",
        "Die Stimmung beachten",
        "Den Regen erwähnen und betonen",
        "Das ist erst gegen Ende lustig",
        "Der Anfang war langweilig",
        "Das hatte ich mir anders vorgestellt",
        // Not missed, though it may tell something.
        "Ich möchte, dass es gemütlich war",
        "Paul war nicht dabei",
        "Erwähne Paul, der war auch dabei",
        "",
    ];
    assert!(
        these(&do_not, true).is_empty(),
        "{:?}",
        these(&do_not, true)
    );
}

#[test]
fn a_wish_for_less_is_known_by_its_words() {
    for wish in [
        "kürzer",
        "Bitte knapper",
        "kuerzer bitte",
        "nur ein Satz",
        "höchstens 2 Sätze",
        "weniger vom Wetter",
        "Das war zu lang",
        "Ich möchte es kürzer",
        "ohne den Gipfel",
        "Erwähne Heimdorf nicht",
        "Die Kehren waren mir egal, kürzer bitte",
        "Kürzer bitte. Am Ende gab es Suppe.",
    ] {
        assert!(asks_for_less(wish), "{wish}");
    }
    for wish in [
        "",
        "lustig",
        "länger",
        "ausführlicher",
        "mehr vom Eis",
        "mehr Sätze",
        "Das war langweilig",
        "zu kurz",
        "Das Eis kam zu kurz",
        "Das Eis kommt zu kurz",
        "Wir haben in der Wirtschaft Suppe gegessen",
        "In Heimdorf gab es Suppe",
    ] {
        assert!(!asks_for_less(wish), "{wish}");
    }
}
