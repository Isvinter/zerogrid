//! Names of places that nobody gave.

use std::collections::BTreeSet;

/// How the names of mountains, waters and settlements end.
const ENDINGS: [&str; 16] = [
    "spitze", "horn", "kogel", "kofel", "joch", "ferner", "sattel", "pass", "hütte", "alm", "see",
    "tal", "bach", "berg", "burg", "dorf",
];
/// What stands before such an ending in an ordinary noun, or in one that only
/// ends alike: "Bergsee", "Kompass", "Kapital".
const ORDINARY: &str = "\
    alp alpen alpenvereins alt bade bagger bauern baum berg binnen biwak block boden digi \
    doppel edel eis elfen eng fahrrad felsen fels ferien finger fischer fluss gebirgs \
    gletscher gras grill groß hafen haupt haus heimat hoch holz hospi hüpf impf innen insel \
    jagd kapi karst kies kirchturm klein kom krater kristall land leder martins moor müll \
    nachbar nas nasen natur neben nord ober ost pack por quar quell quer rad rei reise reit \
    rennrad ritter salz sand schnee schuh schutz schutt seiten selbstversorger ski sommer \
    speicher stau stein süd tief trocken trog turm über ufer unter vor wald wander wein west \
    wiesen wild winter zauber zeh zehen zelt";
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
            let of_a_place =
                key.ends_with("er") && next.is_some_and(|next| OF_A_PLACE.contains(&&*next.key()));
            if named || of_a_place || built_like_one(&key) {
                return Some(token.word.to_owned());
            }
        }
        before = Some(token);
    }
    None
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
    text.split_whitespace().filter_map(|token| {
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
}
