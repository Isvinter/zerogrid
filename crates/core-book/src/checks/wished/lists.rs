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
/// Other words of somebody who wants something of a text.
pub const ASKING: &str = "bitte soll sollen sollte sollten";
/// Orders, at the beginning or the end of a clause, that surely want what they name.
pub const FOR_IT: &str = "\
    beginne beginnen beschreibe beschreiben beschreib erwähn erwähne erwähnen erzähl erzähle \
    erzählen ergänz ergänze ergänzen schreib schreibe vorkommen";
/// Words for the text or a part of it: "Der erste Satz war besser" tells of no day.
pub const OF_THE_TEXT: &str = "\
    absatz abschnitt fassung formulierung kapitel satz stil sätze sätzen text texte textes ton \
    version vorschlag vorschläge wirkte wortwahl überschrift";
/// Who writes is spoken to.
pub const TO_YOU: &str = "dein deine deinen deiner dich dir du";
/// What the user says with "ich" and "mir" of the text.
pub const OPINIONS: &str = "\
    dachte erhofft erwartet fand gebeten gedacht gefallen gefiel gehofft gemeint gern gerne \
    gesagt geschrieben gewünscht hoffte meinte vorgestellt wollte wünschte";
/// Words before what somebody tells or keeps to themselves: "Wie müde alle waren, muss niemand
/// wissen".
pub const OBJECTS: &str = "dass ob wann warum was wem wen wer weshalb wie wieso wo woher wohin";
/// What else a clause begins with that hangs on another one.
pub const OTHERWISE: &str = "als bevor damit nachdem obwohl während weil wenn wobei";
/// And behind it, also with a small word before: "an dem es geregnet hat".
pub const RELATIVE: &str = "das dem den denen der deren dessen die";
/// What follows is meant in place of what went before.
pub const INSTEAD: &str = "dafür sondern stattdessen";
pub const BUT: &str = "aber jedoch";
/// Starts of words of who wants something to be told, or not to be.
pub const TELLING: &str = "\
    auftauch beschreib beton denk ergänz erwähn erzähl füg merk nenn sag schreib steh vorkomm \
    wichtig wiss wort";
/// Nouns for the text itself and for what was named before.
pub const ABOUT_THE_TEXT: &str = "\
    abschnitt absatz bericht buch ding dinge geschichte kapitel name namen ort orte rückblick \
    sache satz stelle teil text texte vorschlag";
/// Starts of words for its length, which is not about what was named before.
pub const OF_ITS_LENGTH: &str = "ausführlich gekürz knapp kurz kürz lang läng";
/// And of those in which it is counted.
pub const LENGTHS: &str = "\
    absatz absätz abschnitt buchstab prozent satz sätz seite silbe wort wört zeichen zeile";
pub const LIMITS: &str = "höchstens kürzer länger max maximal mindestens";
/// Behind these a number is that of something known.
pub const DEFINITE: &str =
    "all alle allen das dem den der die ihre ihren seine seinen unsere unseren";

/// Words that leave something out, beside those that [`negates`] knows.
const OUT: &str = "\
    absehen anders anstatt anstelle ausgenommen ausgeschlossen außer behalten egal erfunden falsch fort geheim gekürzt gelogen genug heraus hinaus \
    kürz kürze kürzen langweilig minus nein nervt nerven nö peinlich raus selten sparen stat statt stören stört unnötig unwichtig weniger";
/// Their starts.
const OUT_STARTS: &str = "\
    anonym ausblend ausgelass auslass ausspar entfall entfern entfäll ersetz gestrich heraushalt \
    herauslass herausnehm herausstreich ignorier lösch privat rausfall rausgelass rausgenomm \
    raushalt rauskürz rauslass rausmach rausnehm rausstreich rauswerf streich tausch tilg umgeh \
    unerwähn ungenann unterdrück unterlass unterschlag verbiet verboten vergiss verheimlich \
    vermeid verschon verschweig verschwieg verzicht wegbleib wegfall weggelass weggestrich \
    weghab wegkürz weglass wegmach wegnehm wegstreich wegzulass überflüssig übergeh überspring";
/// Those that are often typed wrong.
const IN_A_HURRY: &str = "heraus keine keinen nicht nichts niemals ohne weder weglassen";
/// "Lass den Text in Musterstadt beginnen" leaves nothing out, other than "Lass das weg".
const LET_BE: &str = "\
    anfangen aufhören ausklingen beginnen drin enden erzählen losgehen rein sagen sprechen \
    starten stehen vorkommen";
/// In "zu viel vom Regen".
const TOO: &str = "ausführlich genau häufig lang oft sehr viel viele";
/// Words that end like an order but are none.
const NO_ORDERS: &str = "\
    alle beide danke diese dritte eine ende erste ganze gerade gerne heute hütte ihre jede lange \
    letzte meine pause seine sonne unsere viele welche zweite";
const OBJECT: &str = "alle alles das dem den die dir es ihn jeden mir sie uns";

/// Whether something in a clause says that the text is to be without what it names.
pub fn leaves_out(clause: &str) -> bool {
    let all: Vec<String> = words(clause).map(folded).collect();
    let pair = |first: &str, second: &str| {
        let mut pairs = all.windows(2);
        pairs.any(|two| is(first, &two[0]) && is(second, &two[1]))
    };
    // "Lieber das Joch als die Hütte"
    let rather = all.iter().position(|word| is("besser eher lieber", word));
    let rather = rather.is_some_and(|at| all[at..].iter().any(|word| word == "als"));
    let makes = all.iter().any(|word| is("mach mache machen", word));
    let lets = all.iter().any(|word| is("lass lasse lasst", word));
    // "bis auf Paul", but not "bis auf den Gipfel"
    let but_for = all
        .windows(3)
        .any(|three| three[0] == "bis" && three[1] == "auf" && !is("das den die", &three[2]));
    // "Das kannst du vergessen", but not "Paul hat das Zelt vergessen"
    let forget = all.iter().any(|word| word == "vergessen")
        && !all
            .iter()
            .any(|word| is("habe haben hat hatte hatten", word));
    all.iter().any(|word| is_out(word))
        || but_for
        || forget
        || pair("zu", TOO)
        || pair("spar spare", OBJECT)
        || pair("unter", "uns")
        // "Mach aus der Hütte ein Zelt"
        || makes && all.iter().any(|word| word == "aus")
        || rather
        // "Das würde ich lassen"
        || all.last().is_some_and(|last| last == "lassen")
        || lets && !all.last().is_some_and(|last| is(LET_BE, last))
        || goes_away(clause)
        || is_unknown_order(&all)
}

fn is_out(word: &str) -> bool {
    let in_a_hurry = |meant: &str| typed_as(word, &folded(meant));
    // Of a start one letter less or more may have been typed.
    let begins_as = |start: &str| {
        let start = folded(start);
        let long = start.chars().count();
        let typed = |n: usize| {
            let begin: String = word.chars().take(n).collect();
            begin.chars().count() == n && typed_as(&begin, &start)
        };
        word.starts_with(&start) || long > 6 && (long - 1..=long + 1).any(typed)
    };
    negates(word)
        || is(OUT, word)
        || IN_A_HURRY.split_whitespace().any(in_a_hurry)
        // "Die Entfernung war groß"
        || !word.starts_with("entfernung") && OUT_STARTS.split_whitespace().any(begins_as)
}

/// "Weg damit" and "das kann weg", but not "der Weg".
fn goes_away(clause: &str) -> bool {
    const ARTICLES: &str = "am beim dem den der des ein einem einen im unser unseren vom zum";
    let all: Vec<&str> = words(clause).collect();
    let is_way = |at: usize| {
        let before = at.checked_sub(1).map(|before| folded(all[before]));
        let next = all.get(at + 1).map(|next| folded(next));
        before.is_some_and(|before| is(ARTICLES, &before))
            || next.is_some_and(|next| !is("damit mit", &next))
    };
    let mut ways = all.iter().enumerate();
    ways.any(|(at, word)| folded(word) == "weg" && (*word != "Weg" || !is_way(at)))
}

/// "Tilge den Anfang": whoever orders something in a word that is not known here may want it
/// out.
fn is_unknown_order(all: &[String]) -> bool {
    let mut all = all.iter().filter(|word| *word != "bitte");
    let (Some(first), Some(second)) = (all.next(), all.next()) else {
        return false;
    };
    first.ends_with('e') && is(OBJECT, second) && !is(ORDERS, first) && !is(NO_ORDERS, first)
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
