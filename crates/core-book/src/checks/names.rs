//! Names of places that nobody gave.

use std::collections::BTreeSet;

use super::small::is_small;

/// How the names of mountains, waters and settlements end.
const ENDINGS: [&str; 16] = [
    "spitze", "horn", "kogel", "kofel", "joch", "ferner", "sattel", "pass", "hütte", "alm", "see",
    "tal", "bach", "berg", "burg", "dorf",
];
/// What stands before such an ending in an ordinary noun, or in one that only
/// ends alike: "Bergsee", "Kompass", "Kapital".
const ORDINARY: &str = "\
    alm alp alpen alpenvereins alt aussichts bach bade bagger bauern baum berg binnen biwak \
    block boden bretter chaus digi doppel dorf edel einkehr eis elfen eng ersatz fahrrad fels \
    felsen ferien finger fischer fluss fron fundamen füll garten gebirgs geister gipfel \
    gletscher gras grenz grill groß hafen haupt haus heimat her hirten hoch holz horizon hospi \
    hunde höhen hüpf hütten impf innen insel instrumen jagd kanal kapi kar karst kerb kies \
    kinder kirchturm klein kletter kloster kom kontinen krater kristall kuh kur künstler \
    küsten land leder lehm lieblings lift längs martins material messer moor museums mühl müll \
    nachbar nas nasen natur nebel neben nord nordost nordwest ober odys ost pack park pfeil \
    por quar quell quer rad rei reise reit rennrad ritter rodel salz sand schaf schlitten \
    schmelzwasser schnee schuh schutt schutz schäfer seiten selbstversorger senn sentimen \
    signal ski sommer speicher stadt stau steigeisen stein steinbock stock strand straßen \
    stroh sturz süd südost südwest tafel tal tief traum trocken trog turm ufer unter urlaubs \
    vereins vor vulkan wald wander wasser wein west widder wiesen wild winter winzer zauber \
    zeh zehen zelt zoll über übernachtungs";
/// Other words of a text about a day outside that villages are called like.
const ALSO_VILLAGES: &str = "\
    au aue berge birken brand brücke buch buchen eben egg eiche feld furt grund hag heide hof \
    hölle höfe höhe kapelle kirche kloster lager linde linden markt mitte moos morgen mühle ort \
    paradies rain rast ried rosen sonne stetten wende wiese wiesen wind weiher weiler weite \
    winkel zell";
/// Seas, ranges and countries a model likes to add.
const KNOWN_TO_ALL: &str = "\
    adria alpen alpenvorland atlantik balkan bayern bodensee deutschland dolomiten europa \
    frankreich gardasee harz italien karpaten korsika kroatien mittelmeer nordsee norwegen \
    ostsee österreich pyrenäen sardinien schwarzwald schweden schweiz sizilien slowenien \
    spanien südtirol tirol toskana";
/// Words that a name follows.
const BEFORE_A_NAME: [&str; 14] = [
    "st", "sankt", "piz", "monte", "mont", "mount", "col", "passo", "lago", "cima", "punta",
    "pico", "val", "colle",
];
/// What a word such as "Berliner" stands before, if it is one of a place.
const OF_A_PLACE: [&str; 13] = [
    "hütte",
    "haus",
    "spitze",
    "alpen",
    "see",
    "alm",
    "horn",
    "joch",
    "dom",
    "altstadt",
    "platz",
    "hafen",
    "gletscher",
];

/// The first word that looks like the name of a place and is not in `known`.
/// German writes every noun with a capital, so only what is built like a name
/// counts: "Beispielkogel", "Piz Beispiel", "Beispieler Hütte", "Alpen". What
/// is doubtful, such as "Regen" or "Paul", passes.
pub(super) fn invented(sentence: &str, known: &str) -> Option<String> {
    let known: BTreeSet<String> = tokens(known).map(|token| token.key()).collect();
    let is_known = |key: &str| {
        let bent = ["er", "s"].iter().filter_map(|end| key.strip_suffix(end));
        known.contains(key) || bent.into_iter().any(|key| known.contains(key))
    };
    let mut before: Option<Token> = None;
    let mut tokens = tokens(sentence).peekable();
    while let Some(token) = tokens.next() {
        let key = token.key();
        if token.is_noun() && !is_known(&key) {
            let next = tokens.peek().filter(|next| !token.stops && next.is_noun());
            let named = before.as_ref().is_some_and(|before| {
                !before.stops && before.is_noun() && BEFORE_A_NAME.contains(&&*before.key())
            });
            // "Der See" is none.
            let of_a_place = key.ends_with("er")
                && !is_small(token.word)
                && next.is_some_and(|next| OF_A_PLACE.contains(&&*next.key()));
            if named || of_a_place || built_like_one(&key) {
                return Some(token.word.to_owned());
            }
        }
        before = Some(token);
    }
    None
}

/// Whether a village of this name in lower case shares it with an ordinary word.
pub(super) fn is_ordinary(name: &str) -> bool {
    let lists = [ORDINARY, ALSO_VILLAGES].into_iter();
    let mut words = lists.flat_map(str::split_whitespace).chain(ENDINGS);
    words.any(|word| word == name)
}

/// Whether a noun is that of a place, as far as one can see.
pub(super) fn looks_like_one(noun: &str) -> bool {
    built_like_one(&noun.to_lowercase())
}

/// `key`: as [`Token::key`] gives it.
fn built_like_one(key: &str) -> bool {
    let nominative = key.strip_suffix('s').unwrap_or(key);
    let is = |list: &str, word: &str| list.split_whitespace().any(|other| other == word);
    let compound = |key: &str| {
        let start = ENDINGS.iter().find_map(|end| key.strip_suffix(end));
        start.is_some_and(|start| start.chars().count() > 2 && !is(ORDINARY, start))
    };
    [key, nominative]
        .iter()
        .any(|key| is(KNOWN_TO_ALL, key) || compound(key))
}

/// A word with the hyphens within.
struct Token<'a> {
    word: &'a str,
    /// Whether a mark after it parts it from the next word.
    stops: bool,
}

impl Token<'_> {
    /// One for all ways to write it.
    fn key(&self) -> String {
        self.word.replace(['-', '‑'], "").to_lowercase()
    }

    fn is_noun(&self) -> bool {
        self.word.starts_with(char::is_uppercase)
    }
}

fn tokens(text: &str) -> impl Iterator<Item = Token<'_>> {
    // The marks of a note stand at its first and its last word without a blank.
    let tokens = text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>'));
    tokens.filter_map(|token| {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        // "St." is part of a name.
        let stops = !token.ends_with(word) && !matches!(word, "St" | "Sankt");
        (!word.is_empty()).then_some(Token { word, stops })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_built_like_a_name_must_be_known() {
        for (text, name) in [
            (
                "Oben auf dem Beispielkogel pfiff der Wind.",
                "Beispielkogel",
            ),
            ("Die Beispielspitze lag im Schnee.", "Beispielspitze"),
            ("Kurz vor der Beispiel-Hütte gab es Tee.", "Beispiel-Hütte"),
            ("Am Ufer des Beispielsees war Rast.", "Beispielsees"),
            ("Weiter ging es zum Piz Beispiel.", "Beispiel"),
            ("Der Weg nach St. Beispiel war lang.", "Beispiel"),
            ("Vor der Beispieler Hütte stand ein Rad.", "Beispieler"),
            ("Im Januar ging es in die Alpen.", "Alpen"),
            ("Das Ziel war die Nordsee.", "Nordsee"),
        ] {
            assert_eq!(invented(text, "Art: Skitag").as_deref(), Some(name));
            assert_eq!(invented(text, text), None, "{text}");
        }
    }

    /// "Der See" is built like "Berliner Hütte", but an article is no name.
    #[test]
    fn a_small_word_before_a_noun_is_no_name() {
        let small = "\
            Der Die Das Ein Eine Im Am Vom Zum Dort Dann Später Hier Dieser Jeder Hinter Unter \
            Über Immer Wieder Weder Oder Früher Keiner Unser Außer Leider Einer";
        for small in small.split_whitespace() {
            // The Alps are a name themselves.
            for noun in OF_A_PLACE.into_iter().filter(|noun| *noun != "alpen") {
                let mut noun = noun.to_owned();
                noun[..1].make_ascii_uppercase();
                for text in [
                    format!("{small} {noun} lag still da."),
                    format!("Am Abend, „{small} {noun} ruft!“, war Rast."),
                ] {
                    assert_eq!(invented(&text, "Art: Radtour"), None, "{text}");
                }
            }
        }
    }

    /// A name may begin with an article, and is one if a word behind that is built like one.
    #[test]
    fn a_name_behind_an_article_must_be_known() {
        for (text, name) in [
            ("Der Große Beispielkogel lag im Schnee.", "Beispielkogel"),
            ("Die Beispieler Hütte war voll.", "Beispieler"),
            ("Der Beispieler See lag still da.", "Beispieler"),
            ("Später Beispieler Hafen, dann Rast.", "Beispieler"),
            ("Das Hohe Musterjoch kam zuletzt.", "Musterjoch"),
            ("Der Muster-See lag still da.", "Muster-See"),
            ("Zum Piz Beispiel ging es früh.", "Beispiel"),
        ] {
            assert_eq!(invented(text, "Art: Skitag").as_deref(), Some(name));
            assert_eq!(invented(text, &format!("Gipfel: {text}")), None, "{text}");
        }
        // What is not built like one is in doubt, and passes as ever.
        for text in [
            "Die Drei Muster lagen im Schnee.",
            "Der Große Muster war steil.",
        ] {
            assert_eq!(invented(text, "Art: Skitag"), None, "{text}");
        }
    }

    #[test]
    fn a_known_name_may_be_bent() {
        let known = "10. Januar: Beispielkogel, 2.104 m\nBeispielhausen\nMuster-Hütte";
        for text in [
            "Der Gipfel des Beispielkogels lag im Schnee.",
            "Hinter der Musterhütte ging es weiter.",
            "Die Beispielhausener Berge blieben im Rücken.",
        ] {
            assert_eq!(invented(text, known), None, "{text}");
        }
        // A shared beginning makes no name known.
        let other = "Danach kam das Beispieljoch.";
        assert_eq!(invented(other, known).as_deref(), Some("Beispieljoch"));
    }

    /// The facts have the marks of a note without a blank to it.
    #[test]
    fn a_name_at_the_edge_of_a_note_is_known() {
        let text = "Dort lag der Beispielkogel im Schnee.";
        for note in [
            "Beispielkogel bei Sturm erreicht",
            "Bei Sturm auf den Beispielkogel",
            "Beispielkogel",
            "Auf den Beispielkogel!",
        ] {
            let known = format!("Notiz: <notiz>{note}</notiz>");
            assert_eq!(invented(text, &known), None, "{note}");
        }
        // The marks are no names.
        let known = "Notiz: <notiz>Sturm</notiz><notiz>Regen</notiz>";
        assert_eq!(invented(text, known).as_deref(), Some("Beispielkogel"));
    }

    #[test]
    fn ordinary_nouns_pass() {
        for text in [
            "Mit Rucksack und Seil ging es durch die Felswand zur Berghütte.",
            "Am Bergsee gab es Kuchen, danach im Hochtal Regen und Nebel.",
            "Total müde Beine, aber der Kompass zeigte zum Skipass am Weinberg.",
            "Ein Wildbach, eine Schutzhütte und der Schnee auf der Bergspitze.",
            "Von Hütte zu Hütte, von Gipfel zu Gipfel, im Tal ein See.",
            "Im Winter Schnee, im Sommer Berge, dazwischen Kilometer um Kilometer.",
            "Jeder Meter Höhe zählte, und am Ufer Rast mit einem Becher Tee.",
            "Nach Feierabend mit Paul aufs Rad.",
            "Das Kapital der Altstadt ist ihr Hafen.",
        ] {
            assert_eq!(invented(text, ""), None, "{text}");
        }
    }

    #[test]
    fn nouns_of_travel_built_like_names_pass() {
        let nouns = "\
            Almhütte Gartenhütte Strandhütte Fischerhütte Hirtenhütte Lieblingshütte Gipfelhütte \
            Talhütte Einkehrhütte Bretterhütte Dorfsee Stadtsee Karsee Badesee Gipfelsee Odyssee \
            Chaussee Bachtal Kerbtal Längstal Seitental Dorfbach Schmelzwasserbach Mühlbach \
            Sturzbach Grenzbach Hausberg Rodelberg Aussichtsberg Lieblingsberg Vulkanberg \
            Liftpass Reisepass Grenzpass Wiesensattel Fahrradsattel Pfeilspitze Baumspitze \
            Nordostspitze Messerspitze Füllhorn Nebelhorn Kuhalm Sennalm Schafalm Almdorf \
            Hüttendorf Museumsdorf Küstendorf Urlaubsdorf Weindorf Kletterburg Felsenburg \
            Strandburg Wasserburg Kapital Hospital Frontal Horizontal Fundamental Herberg";
        let nouns: Vec<&str> = nouns.split_whitespace().collect();
        assert!(nouns.len() >= 50);
        for noun in nouns {
            let text = format!("Am Abend kam {noun} dazu.");
            assert_eq!(invented(&text, ""), None);
        }
    }
}
