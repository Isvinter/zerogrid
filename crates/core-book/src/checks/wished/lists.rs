//! The words by which the parts of a wish are told apart.

use crate::checks::{negates, words};

/// What an order to somebody who writes begins with.
pub const ORDERS: &str = "\
    beginne beschreib beschreibe betone bring bringe ergänz ergänze erwähn erwähne \
    erzähl erzähle formulier formuliere füg füge kürze lass lasse mach mache nenn nenne nimm sag \
    sage schreib schreibe streich streiche verwende vermeide verzichte";
/// And what it ends with.
pub const TO_ORDER: &str =
    "betonen erwähnen hervorheben kürzen nennen schreiben streichen weglassen";
/// By these somebody speaks of the text, of what they wish or to who writes it.
pub const OF_THE_TEXT: &str = "\
    absatz, abschnitt, das ende, dein, deine, der anfang, der schluss, dich, dir, du, erhofft, \
    erwähnt, erwünscht, fand ich, fassung, formulierung, gefehlt, gefällt, gelungen, gern mehr, \
    gerne mehr, gewünscht, gut gefallen, hätte, ich fand, ich wollte, kapitel, klang zu, \
    kurz gekommen, mir zu, möchte, satz, stil, sätze, text, ton, version, vorgekommen, \
    vorgestellt, vorschlag, war zu, wirkte, wollte ich, wortwahl, wäre, würde, überschrift";
/// Nouns for the text itself and for what was named before.
pub const ABOUT_THE_TEXT: &str = "\
    abschnitt absatz bericht buch ding dinge geschichte kapitel leser name namen ort orte \
    rückblick sache satz stelle teil text texte vorschlag";
/// Starts of words for its length, which is not about what was named before.
pub const OF_ITS_LENGTH: &str = "ausführlich gekürz knapp kurz kürz lang läng";
/// And of those that want less of it.
pub const SHORTER: &str = "gekürz knapp kurz kürz";
/// And of those in which it is counted.
pub const LENGTHS: &str = "\
    absatz absätz abschnitt buchstab prozent satz sätz seite silbe wort wört zeichen zeile";
/// Behind these a number is that of something known.
pub const DEFINITE: &str =
    "all alle allen das dem den der die ihre ihren seine seinen unsere unseren";

/// Words that leave something out, beside those that [`negates`] knows.
const OUT: &str = "\
    absehen anstatt ausgenommen auslassen außer behalten entfallen entferne entfernen erfunden \
    ersetze ersetzen geheim gestrichen lösche löschen nein privat statt stört streich streiche \
    streichen unwichtig vergiss vermeide vermeiden verschweig verschweige verzichte verzichten \
    weggelassen weglässt weniger überflüssig";
/// Those that are often typed wrong.
const IN_A_HURRY: &str = "keine nicht nichts niemals ohne weglassen";

/// Whether something in a clause says that the text is to be without what it names.
pub fn leaves_out(clause: &str) -> bool {
    let all: Vec<&str> = words(clause).filter(|word| *word != "bitte").collect();
    let is_out = |word: String| {
        let mut in_a_hurry = IN_A_HURRY.split_whitespace();
        negates(&word) || is(OUT, &word) || in_a_hurry.any(|meant| typed_as(&word, meant))
    };
    // "Das kann weg", but not "der Weg war lang".
    let goes = |last: &&str| *last != "Weg" && is("heraus raus weg", &folded(last));
    all.iter().any(|word| is_out(folded(word))) || all.last().is_some_and(goes)
}

/// In small letters and without umlauts, as some type them.
pub fn folded(word: &str) -> String {
    let pairs = [("ä", "ae"), ("ö", "oe"), ("ü", "ue"), ("ß", "ss")];
    let word = word.to_lowercase();
    pairs
        .iter()
        .fold(word, |word, (letter, two)| word.replace(letter, two))
}

/// Whether a `word` as [`folded`] gives it is in a list.
pub fn is(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|other| folded(other) == word)
}

/// Whether it begins like one of it.
pub fn starts(list: &str, word: &str) -> bool {
    let mut list = list.split_whitespace();
    list.any(|start| word.starts_with(&folded(start)))
}

/// Whether a word is another one or that one typed in a hurry: two letters have changed their
/// places, or one behind the first is missing or there twice.
pub fn typed_as(word: &str, meant: &str) -> bool {
    let word: Vec<char> = word.chars().collect();
    let meant: Vec<char> = meant.chars().collect();
    let same = word.iter().zip(&meant).take_while(|(a, b)| a == b).count();
    match (&word[same..], &meant[same..]) {
        ([], []) => true,
        ([a, b, rest @ ..], [c, d, other @ ..]) if (a, b) == (d, c) => rest == other,
        (rest, [_, other @ ..]) if same > 0 && rest == other => true,
        ([twice, rest @ ..], other) => same > 0 && word[same - 1] == *twice && rest == other,
        _ => false,
    }
}
