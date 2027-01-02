//! What a model writes about a day is printed only if ordinary code finds
//! nothing invented in it. A reason to refuse a text is in German and says
//! what to do better: it goes into the next request to the model.

use std::collections::BTreeSet;

use unicode_normalization::UnicodeNormalization;

use crate::facts::{Facts, STEEPEST};
use crate::render::is_printable;

mod another;
mod chapter;
mod margins;
mod names;
mod small;
mod unsaid;
mod wished;

pub(crate) use another::{WITHOUT_WE, has_some, news_of, shared, speaks_of_us};
pub(crate) use chapter::{ChapterRules, Left, count, holes, refers_back, split, without, worn};
pub(crate) use unsaid::Unsaid;
pub(crate) use wished::{Told, asks_for_less, is_about_its_length};

// Also in the orders to the models.
pub(crate) const CAPTION_WORDS: usize = 8;
pub(crate) const CAPTION_CHARS: usize = 80;
pub(crate) const DAY_CHARS: usize = 420;
pub(crate) const DAY_NUMBERS: usize = 3;
pub(crate) const TITLE_CHARS: usize = 40;
pub(crate) const EXAMPLE: &str = "Das ist ein Beispiel aus der Anweisung.";
pub(crate) const REPEATED: &str = "Das ist der Wunsch selbst: Schreibe den Text, den er meint.";
const ORDERED: &str = "Das ist eine Anweisung und kein Text: Schreibe, was war.";
/// The most characters of a quote, also of a note that is printed as it is.
pub const QUOTE_CHARS: usize = 160;
const DAY_SENTENCES: std::ops::RangeInclusive<usize> = 2..=4;
/// What a model likes to put before a text, each with a colon.
const LABELS: [&str; 8] = [
    "unterschrift",
    "bildunterschrift",
    "zitat",
    "titel",
    "text",
    "tagestext",
    "antwort",
    "notiz",
];
/// Long words that carry nothing of what a quote says.
const LITTLE_WORDS: [&str; 19] = [
    "sind", "haben", "habe", "hatte", "hatten", "wird", "wurde", "eine", "einen", "einem", "einer",
    "sehr", "machen", "noch", "hier", "dann", "auch", "über", "unter",
];
/// Words between a negation and what it denies, and others that say too little
/// to look for in a quote; those of two letters are left out anyway.
const BETWEEN: &str = "\
    aber allzu also auf aus bei besonders bin das dass dem den der des die doch eben \
    echt eigentlich ein einmal für ganz gar gerade gewesen geworden glaub hab halt hat \
    heute ich immer irgendwie ist jetzt leider mal man mehr mein mich mir mit nur oder \
    richtig schon sein sie sogar sonderlich unbedingt und uns viel vom von war waren was \
    weil wenn werden wie wieder wir wirklich worden zum zur ähm überhaupt \
    gab gibt kam sieht";

/// `said`: what the user said about this caption. A photo proves no number, no
/// time and no feeling, but the user does.
pub(crate) fn caption(text: &str, used: &[String], said: &str) -> Result<String, String> {
    let text = without_dot(text)?;
    let count = text
        .split_whitespace()
        .filter(|w| w.contains(char::is_alphanumeric))
        .count();
    if count > CAPTION_WORDS {
        return Err(format!(
            "Die Unterschrift ist zu lang: höchstens {CAPTION_WORDS} Wörter."
        ));
    }
    at_most(&text, CAPTION_CHARS)?;
    let (lower, said_lower) = (text.to_lowercase(), joined(said).to_lowercase());
    let of_a_time = |text: &str| words(text).any(|word| word == "uhr");
    let digits = text.contains(|c: char| c.is_ascii_digit());
    if digits && numbers(said).is_empty() {
        return Err("Ohne Zahlen in Ziffern.".into());
    }
    if of_a_time(&lower) && !of_a_time(&said_lower) {
        return Err("Ohne die Uhrzeit.".into());
    }
    if digits || of_a_time(&lower) {
        numbers_from(&text, said, "dem Wunsch")?;
    }
    if of_the_picture(&lower) {
        return Err("Beschreibe, was da ist, nicht das Bild.".into());
    }
    if words(&lower).any(is_a_stranger) {
        return Err("Die Leute sind bekannt: Sag, was geschieht, nicht, wer es tut.".into());
    }
    let told: BTreeSet<&str> = words(&said_lower).filter_map(claim).collect();
    // That a way is steep can be seen on a photo.
    let felt = words(&lower)
        .filter_map(claim)
        .find(|c| !["steil", "anstrengend"].contains(c) && !told.contains(c));
    if let Some(claim) = felt {
        return Err(format!(
            "Schreibe nicht „{claim}“: Eine Unterschrift sagt, was zu sehen ist."
        ));
    }
    if used.iter().any(|other| same(other, &text)) {
        return Err("Diese Unterschrift gibt es schon: Schreibe eine andere.".into());
    }
    Ok(text)
}

/// Words for people nobody knows. Those in a private book are known, only not
/// to the model.
fn is_a_stranger(word: &str) -> bool {
    const WORDS: &str = "person personen mensch menschen mann mannes männer männern frau frauen \
                         leute leuten jemand jemanden jemandem";
    const DOERS: [&str; 7] = [
        "wander",
        "bergsteig",
        "bergwander",
        "kletter",
        "radfahr",
        "radl",
        "skifahr",
    ];
    // „Wanderer“ and „Wanderinnen“, but not „wandern“ or „Klettern“.
    let doer = |stem: &str| {
        let end = word.strip_prefix(stem);
        end.is_some_and(|end| ["er", "ers", "ern", "erin", "erinnen", "in", "innen"].contains(&end))
    };
    WORDS.split_whitespace().any(|w| w == word) || DOERS.into_iter().any(doer)
}

/// Whether a caption in lower case speaks of the picture, not of what is on it.
fn of_the_picture(caption: &str) -> bool {
    const PARTS: [&str; 7] = [
        "vordergrund",
        "hintergrund",
        "bildrand",
        "bildausschnitt",
        "bildmitte",
        "selbstauslöser",
        "luftaufnahme",
    ];
    const PHRASES: [&str; 8] = [
        "im bild",
        "im foto",
        "auf dem bild",
        "auf dem foto",
        "auf diesem bild",
        "auf diesem foto",
        "bild zeigt",
        "foto zeigt",
    ];
    const ARTICLES: [&str; 12] = [
        "der", "die", "das", "des", "dem", "den", "ein", "eine", "eines", "einer", "einem", "einen",
    ];
    let mut start = words(caption);
    let of_something = matches!(start.next(), Some("foto" | "bild"))
        && start.next().is_some_and(|w| ARTICLES.contains(&w));
    of_something
        || words(caption).any(|w| PARTS.iter().any(|part| w.contains(part)))
        || PHRASES.iter().any(|phrase| has_phrase(caption, phrase))
}

/// Whether the words of `phrase` stand in `text` one after the other. Both in
/// lower case.
fn has_phrase(text: &str, phrase: &str) -> bool {
    let (text, phrase): (Vec<&str>, Vec<&str>) = (words(text).collect(), words(phrase).collect());
    text.windows(phrase.len().max(1)).any(|part| part == phrase)
}

/// Whether `text` has a phrase that the note does not speak of: one of the
/// words that say much is missing there.
pub(crate) fn copies(text: &str, phrase: &str, note: &str) -> bool {
    let [text, phrase, note] = [text, phrase, note].map(|t| joined(t).to_lowercase());
    let noted = |word| words(&note).any(|other| alike(word, other));
    has_phrase(&text, &phrase) && !words(&phrase).filter(|w| says_much(w)).all(noted)
}

/// `known`: facts, notes, names and heading, everything the text may rest on.
/// What a model wrote is not among it.
pub(crate) fn day_text(
    text: &str,
    known: &str,
    notes: &str,
    facts: &Facts,
) -> Result<String, String> {
    let text = clean(text)?;
    at_most(&text, DAY_CHARS)?;
    if !DAY_SENTENCES.contains(&sentences(&text)) {
        return Err("Schreibe 2 bis 4 Sätze.".into());
    }
    if numbers(&text).len() > DAY_NUMBERS {
        return Err(format!("Nenne höchstens {DAY_NUMBERS} Zahlen."));
    }
    numbers_from(&text, known, "den Angaben")?;

    let lower = text.to_lowercase();
    if of_photos(&lower) {
        return Err("Schreibe über den Tag, nicht über Fotos oder Bilder.".into());
    }
    // Also a gentle way has a steepest part.
    let steepest = facts.rows.iter().any(|(label, _)| label == STEEPEST);
    let measured = |word: &str, claim: &str| match claim {
        "steil" => facts.steep || steepest && word.starts_with("steilst"),
        "anstrengend" => facts.strenuous,
        _ => false,
    };
    claims_rest_on(
        &lower,
        &joined(notes).to_lowercase(),
        measured,
        "den Notizen",
    )?;
    Ok(text)
}

/// Whether a text in lower case speaks of the photos beside it.
fn of_photos(text: &str) -> bool {
    const PICTURES: [&str; 8] = [
        "bild",
        "bilds",
        "bildes",
        "bilde",
        "bilder",
        "bildern",
        "aufnahme",
        "aufnahmen",
    ];
    words(text).any(|word| {
        ["foto", "fotos"].iter().any(|end| word.ends_with(end))
            || word.starts_with("foto") && !word.starts_with("fotovoltaik")
            || PICTURES.contains(&word)
    })
}

pub(crate) fn quote(text: &str, note: &str) -> Result<String, String> {
    let text = clean(text)?;
    at_most(&text, QUOTE_CHARS)?;
    numbers_from(&text, note, "der Notiz")?;

    let (lower, note) = (text.to_lowercase(), joined(note).to_lowercase());
    claims_rest_on(&lower, &note, |_, _| false, "der Notiz")?;
    if words(&lower).any(negates) {
        if !words(&note).any(negates) {
            return Err("Verneine nichts, was die Notiz nicht verneint.".into());
        }
    } else if let Some(denied) = denied(&note)
        .into_iter()
        .find(|denied| words(&lower).any(|w| says_much(w) && alike(w, denied)))
    {
        return Err(format!(
            "Lass keine Verneinung weg: Die Notiz verneint „{denied}“."
        ));
    }
    let long = |w: &&str| w.chars().count() >= 4;
    let said: Vec<&str> = words(&note).collect();
    let checked: Vec<&str> = words(&lower)
        .filter(|w| long(w) && !LITTLE_WORDS.contains(w) && !negates(w))
        .collect();
    let rests = if checked.is_empty() {
        // Nothing to take a share of: then every word has to be one of the note.
        words(&lower).all(|w| said.contains(&w))
    } else {
        let found = checked
            .iter()
            .filter(|w| said.iter().filter(|s| long(s)).any(|s| alike(w, s)))
            .count();
        found * 10 >= checked.len() * 7
    };
    if !rests {
        return Err("Bleib bei den Wörtern der Notiz und erfinde nichts dazu.".into());
    }
    Ok(text)
}

pub(crate) fn title(text: &str, known: &str) -> Result<String, String> {
    let text = without_dot(text)?;
    at_most(&text, TITLE_CHARS)?;
    numbers_from(&text, known, "den Angaben")?;
    let known = joined(known).to_lowercase();
    claims_rest_on(&text.to_lowercase(), &known, |_, _| false, "den Angaben")?;
    Ok(text)
}

fn negates(word: &str) -> bool {
    const WORDS: [&str; 16] = [
        "nicht",
        "nichts",
        "nie",
        "niemals",
        "nimmer",
        "nix",
        "nich",
        "net",
        "nit",
        "ned",
        "garnicht",
        "garnichts",
        "garnix",
        "ohne",
        "kaum",
        "weder",
    ];
    const STARTS: [&str; 3] = ["kein", "niemand", "nirgend"];
    WORDS.contains(&word) || STARTS.iter().any(|start| word.starts_with(start))
}

/// Whether a word is one that a negation can be about.
fn says_much(word: &str) -> bool {
    word.chars().count() > 2
        && !negates(word)
        && !BETWEEN.split(' ').any(|w| w == word)
        && !LITTLE_WORDS.contains(&word)
}

/// What a note in lower case denies: for each negation the next word that says
/// much. If its part of the sentence has none, the one before ("weit war es
/// nicht"), else the next one, unless a "but" comes first.
fn denied(note: &str) -> Vec<&str> {
    let parts: Vec<Vec<&str>> = note
        .split(['.', ',', ';', ':', '!', '?', '…', '–', '—', '\n'])
        .map(|part| words(part).collect())
        .collect();
    let but = |part: &&Vec<&str>| {
        let first = part.first();
        first.is_some_and(|w| ["nur", "aber", "sondern", "dafür"].contains(w))
    };
    let mut denied = Vec::new();
    for (p, part) in parts.iter().enumerate() {
        for (i, _) in part.iter().enumerate().filter(|(_, w)| negates(w)) {
            let (before, after) = (&part[..i], &part[i + 1..]);
            // "not only" denies nothing.
            if after.first() == Some(&"nur") {
                continue;
            }
            let much = |w: &&&str| says_much(w);
            let next = after.iter().find(much);
            let next = next.or_else(|| before.iter().rev().find(much));
            let mut later = parts[p + 1..]
                .iter()
                .take_while(|part| !but(part))
                .flatten();
            denied.extend(next.or_else(|| later.find(much)));
        }
    }
    denied
}

/// Whether two texts have the same words.
pub(crate) fn same(a: &str, b: &str) -> bool {
    let (a, b) = (joined(a).to_lowercase(), joined(b).to_lowercase());
    words(&a).eq(words(&b))
}

/// The numbers a text names, in digits or words, written one way: without the
/// mark between thousands, a time with two digits for the hour.
pub(crate) fn numbers(text: &str) -> BTreeSet<String> {
    let text = joined(text);
    let mut found: BTreeSet<String> = words(&text.to_lowercase())
        .filter_map(number_word)
        .collect();

    let chars: Vec<char> = text.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let three = |i: usize| digit(i) && digit(i + 1) && digit(i + 2) && !digit(i + 3);
    // "7.30 Uhr" is a time, "24.12." is not.
    let clock = |i: usize| {
        let after = chars.iter().skip(i + 2).skip_while(|c| c.is_whitespace());
        digit(i) && digit(i + 1) && !digit(i + 2) && after.take(3).eq(&['U', 'h', 'r'])
    };
    let mut number = String::new();
    // The digits since the last mark within the number.
    let mut run = 0;
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_digit() {
            number.push(c);
            run += 1;
            continue;
        }
        let inside = !number.is_empty() && digit(i + 1);
        let thousands = inside && three(i + 1);
        match c {
            '.' if thousands => {}
            ' ' if thousands && run <= 3 && !number.contains([',', ':']) => {}
            ',' if inside => number.push(c),
            '.' | ':' if inside && (c == ':' || clock(i + 1)) => {
                if number.len() == 1 {
                    number.insert(0, '0');
                }
                number.push(':');
            }
            _ if !number.is_empty() => {
                found.insert(std::mem::take(&mut number));
            }
            _ => {}
        }
        run = 0;
    }
    if !number.is_empty() {
        found.insert(number);
    }
    found
}

/// The number a word stands for, also at the start of "dreißigminütig",
/// "vierfach", "dreimal" or "Zweitausender". "ein" alone is an article and counts nothing.
fn number_word(word: &str) -> Option<String> {
    let counted = ["minütig", "stündig", "tägig", "fach", "mal", "malig"]
        .iter()
        .find_map(|root| {
            ["", "e", "er", "es", "en", "em"]
                .iter()
                .find_map(|end| word.strip_suffix(end)?.strip_suffix(root))
        });
    // A mountain; "Tausender" alone tells no number.
    let high = ["er", "ern", "ers"]
        .iter()
        .find_map(|end| word.strip_suffix(end))
        .filter(|w| w.ends_with("tausend") && *w != "tausend");
    let word = counted.or(high).unwrap_or(word);
    if let Some(whole) = word.strip_suffix("einhalb") {
        let whole = if whole == "ein" {
            1
        } else {
            small_number(whole)?
        };
        return Some(format!("{whole},5"));
    }
    Some(match word {
        "anderthalb" => "1,5".into(),
        "dutzend" => "12".into(),
        word => whole_number(word)?.to_string(),
    })
}

/// "zweitausenddreihundert" and the like: what stands before "tausend" or
/// "hundert" counts them, what stands behind is added.
fn whole_number(word: &str) -> Option<u64> {
    for (name, value) in [("tausend", 1_000), ("hundert", 100)] {
        let Some((times, rest)) = word.split_once(name) else {
            continue;
        };
        let times = match times {
            "" | "ein" => 1,
            _ => whole_number(times)?,
        };
        let rest = match rest.strip_prefix("und").unwrap_or(rest) {
            "" => 0,
            "ein" | "eins" | "eine" => 1,
            rest => whole_number(rest)?,
        };
        return times.checked_mul(value)?.checked_add(rest);
    }
    if let Some(number) = small_number(word) {
        return Some(number);
    }
    let (unit, tens) = word.split_once("und")?;
    let unit = match unit {
        "ein" => 1,
        _ => small_number(unit).filter(|n| *n < 10)?,
    };
    let tens = small_number(tens).filter(|n| *n >= 20)?;
    Some(tens + unit)
}

fn small_number(word: &str) -> Option<u64> {
    Some(match word {
        "zwei" => 2,
        "drei" => 3,
        "vier" => 4,
        "fünf" => 5,
        "sechs" => 6,
        "sieben" => 7,
        "acht" => 8,
        "neun" => 9,
        "zehn" => 10,
        "elf" => 11,
        "zwölf" => 12,
        "dreizehn" => 13,
        "vierzehn" => 14,
        "fünfzehn" => 15,
        "sechzehn" => 16,
        "siebzehn" => 17,
        "achtzehn" => 18,
        "neunzehn" => 19,
        "zwanzig" => 20,
        "dreißig" | "dreissig" => 30,
        "vierzig" => 40,
        "fünfzig" => 50,
        "sechzig" => 60,
        "siebzig" => 70,
        "achtzig" => 80,
        "neunzig" => 90,
        _ => return None,
    })
}

/// Every feeling and judgement of the way that `text` names must be in `notes`
/// too, unless the word and what it says are `measured`. Both in lower case.
fn claims_rest_on(
    text: &str,
    notes: &str,
    measured: impl Fn(&str, &str) -> bool,
    place: &str,
) -> Result<(), String> {
    let noted: BTreeSet<&str> = words(notes).filter_map(claim).collect();
    let groundless = words(text)
        .filter_map(|word| Some((word, claim(word)?)))
        .find(|(word, claim)| !measured(word, claim) && !noted.contains(claim));
    match groundless {
        Some((_, claim)) => Err(format!(
            "Schreibe nicht „{claim}“: Davon steht nichts in {place}."
        )),
        None => Ok(()),
    }
}

/// What a word in lower case says that needs a ground: a feeling, or that the
/// way was steep or hard.
fn claim(word: &str) -> Option<&'static str> {
    const ENDINGS: [&str; 6] = ["", "e", "er", "es", "en", "em"];
    const VERY: [&str; 8] = [
        "sau", "bock", "mega", "super", "ultra", "extrem", "brutal", "kerzen",
    ];
    const STARTS: [(&str, &str); 6] = [
        ("steil", "steil"),
        ("anstreng", "anstrengend"),
        ("angestreng", "anstrengend"),
        ("stolz", "stolz"),
        ("fröhlich", "froh"),
        ("idyll", "idyllisch"),
    ];
    const PARTS: [(&str, &str); 12] = [
        ("glücklich", "glücklich"),
        ("erschöpf", "erschöpft"),
        ("müd", "müde"),
        ("begeister", "begeistert"),
        ("atemberaub", "atemberaubend"),
        ("unvergesslich", "unvergesslich"),
        ("wunderschön", "wunderschön"),
        ("traumhaft", "traumhaft"),
        ("beeindruck", "beeindruckend"),
        ("herrlich", "herrlich"),
        ("majestät", "majestätisch"),
        ("malerisch", "malerisch"),
    ];
    // "froh" only as itself: not in the name of a place.
    if let Some(end) = word
        .strip_prefix("heil")
        .unwrap_or(word)
        .strip_prefix("froh")
        && ENDINGS.contains(&end)
    {
        return Some("froh");
    }
    // "sausteile" as well, but not "Ortsteile".
    if ENDINGS
        .iter()
        .filter_map(|end| word.strip_suffix(end)?.strip_suffix("steil"))
        .any(|start| VERY.contains(&start))
    {
        return Some("steil");
    }
    let start = STARTS.iter().find(|(stem, _)| word.starts_with(stem));
    start
        .or_else(|| PARTS.iter().find(|(stem, _)| word.contains(stem)))
        .map(|(_, claim)| *claim)
}

/// Whether two words are the same in their first five letters, or the shorter
/// one is the start of the other.
fn alike(a: &str, b: &str) -> bool {
    a.chars()
        .zip(b.chars())
        .take(5)
        .take_while(|(x, y)| x == y)
        .count()
        >= a.chars().count().min(b.chars().count()).min(5)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn sentences(text: &str) -> usize {
    pieces(text).len()
}

/// The sentences of a text. A dot after a day of a month or after a common
/// abbreviation ends none.
fn pieces(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece: Vec<&str> = Vec::new();
    let mut open = false;
    let mut tokens = text.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        open |= token.contains(char::is_alphanumeric);
        piece.push(token);
        let token = token.trim_end_matches(['"', '“', '”', '‘', '’', '«', '»', ')']);
        if !open || !token.ends_with(['.', '!', '?', '…']) {
            continue;
        }
        if (token.ends_with("...") || token.ends_with('…'))
            && tokens.peek().is_some_and(|next| {
                let first = next.chars().find(|c| c.is_alphanumeric());
                !first.is_some_and(char::is_uppercase)
            })
        {
            continue;
        }
        let last = token.strip_suffix('.').unwrap_or_default();
        let last = last.rsplit(['.', '(']).next().unwrap_or_default();
        let day = (1..=2).contains(&last.len()) && last.chars().all(|c| c.is_ascii_digit());
        let letter =
            last.chars().count() == 1 && last != "m" && last.chars().all(char::is_alphabetic);
        let short = [
            "ca", "bzw", "vgl", "evtl", "ggf", "inkl", "etc", "max", "Nr", "St", "Dr",
        ]
        .contains(&last);
        if tokens.peek().is_some() && (day || letter || short) {
            continue;
        }
        pieces.push(std::mem::take(&mut piece).join(" "));
        open = false;
    }
    if open {
        pieces.push(piece.join(" "));
    }
    pieces
}

/// The text without what a model puts around it, if it can be printed as one
/// line of German.
fn clean(text: &str) -> Result<String, String> {
    let text = joined(text).replace('*', "");
    let bare = |label: &str| {
        let around = |c: char| matches!(c, '_' | '`') || c.is_whitespace();
        label.trim_matches(around).to_lowercase()
    };
    let mut text = text.trim();
    let mut labelled = false;
    loop {
        text = text.trim_matches(['#', '_', '`']).trim();
        let mut inner = text.chars();
        let around = (inner.next(), inner.next_back());
        let quoted = matches!(
            around,
            (
                Some('"' | '„' | '“' | '»' | '«'),
                Some('"' | '“' | '”' | '«' | '»')
            ) | (Some('\'' | '‚' | '‘'), Some('\'' | '‘' | '’'))
        );
        // Not if the two marks belong to different words within.
        let inner = inner.as_str();
        if quoted && !inner.contains(['"', '„', '“', '”', '»', '«']) {
            text = inner.trim();
        } else if let Some((label, rest)) = text.split_once(':')
            && !labelled
            && LABELS.contains(&bare(label).as_str())
        {
            labelled = true;
            text = rest.trim();
        } else {
            break;
        }
    }
    let lower = text.to_lowercase();
    if ["<notiz", "</notiz"]
        .iter()
        .any(|mark| lower.contains(mark))
    {
        return Err("Schreibe nur den Text, ohne Marken.".into());
    }
    if !is_printable(text) || !text.contains(char::is_alphanumeric) {
        return Err("Die Antwort ist leer: Schreibe einen Text.".into());
    }
    if text.contains(['\n', '\r']) {
        return Err("Schreibe alles in eine Zeile.".into());
    }
    let english = words(&text.to_lowercase())
        .filter(|w| ["the", "and", "with", "of", "is", "on"].contains(w))
        .count();
    if english >= 2 {
        return Err("Schreibe auf Deutsch.".into());
    }
    Ok(text.to_owned())
}

/// Letters and accents joined, as they are printed, without characters that
/// nobody sees; a blank that keeps words together is one like any other.
fn joined(text: &str) -> String {
    let hidden = ['\u{ad}', '\u{2060}', '\u{feff}'];
    text.chars()
        .filter(|c| !hidden.contains(c) && !('\u{200b}'..='\u{200d}').contains(c))
        .map(|c| match c {
            '\u{a0}' | '\u{202f}' => ' ',
            c => c,
        })
        .nfc()
        .collect()
}

/// [`clean`] for a line that ends without a full stop.
fn without_dot(text: &str) -> Result<String, String> {
    // The dot may stand before or after the closing quotation mark.
    let text = clean(text)?;
    clean(text.trim_end_matches('.')).and_then(|text| clean(text.trim_end_matches('.')))
}

fn at_most(text: &str, chars: usize) -> Result<(), String> {
    if text.chars().count() > chars {
        return Err(format!("Der Text ist zu lang: höchstens {chars} Zeichen."));
    }
    Ok(())
}

fn numbers_from(text: &str, known: &str, place: &str) -> Result<(), String> {
    match numbers(text).difference(&numbers(known)).next() {
        Some(number) => Err(format!("Die Zahl {number} steht nicht in {place}.")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One the user said nothing about.
    fn caption(text: &str, used: &[String]) -> Result<String, String> {
        super::caption(text, used, "")
    }

    const NOTE: &str = "ähm ja also wir sind jetzt oben äh am Sattel, war schon ziemlich steil das letzte Stück, also so 200 Höhenmeter waren das glaub ich, und ähm der Wind pfeift hier ganz schön, aber die Aussicht die Aussicht ist echt klasse, gleich gibts erstmal Tee";

    fn facts(steep: bool, strenuous: bool) -> Facts {
        Facts {
            rows: Vec::new(),
            steep,
            strenuous,
        }
    }

    fn set<const N: usize>(numbers: [&str; N]) -> BTreeSet<String> {
        numbers.map(str::to_owned).into()
    }

    /// A day text of an easy day.
    fn easy(text: &str, notes: &str) -> Result<String, String> {
        day_text(text, notes, notes, &facts(false, false))
    }

    #[test]
    fn a_smoothed_note_passes() {
        let text = "Wir sind oben am Sattel. Das letzte Stück war steil, etwa 200 Höhenmeter. Der Wind pfeift hier stark, aber die Aussicht ist klasse. Gleich gibt es erst mal Tee.";
        assert_eq!(quote(text, NOTE).as_deref(), Ok(text));
    }

    #[test]
    fn a_number_that_is_not_in_the_note_fails() {
        assert_eq!(
            quote("Das letzte Stück war steil, etwa 300 Höhenmeter.", NOTE),
            Err("Die Zahl 300 steht nicht in der Notiz.".into())
        );
    }

    #[test]
    fn an_invented_scene_fails() {
        assert!(
            quote(
                "Am Abend saßen wir glücklich vor der Hütte und lachten.",
                NOTE
            )
            .is_err()
        );
    }

    #[test]
    fn a_long_quote_fails() {
        assert_eq!(
            quote(&NOTE[..NOTE.floor_char_boundary(200)], NOTE),
            Err("Der Text ist zu lang: höchstens 160 Zeichen.".into())
        );
    }

    #[test]
    fn a_quote_is_measured_in_letters_not_bytes() {
        let note = "äöü ".repeat(40);
        assert!(quote(note.trim(), &note).is_ok());
    }

    #[test]
    fn a_quote_of_short_words_must_use_those_of_the_note() {
        assert!(quote("Tee am See.", "so, Tee am See").is_ok());
        assert!(quote("Er ist weg.", NOTE).is_err());
    }

    #[test]
    fn a_short_word_of_the_note_does_not_carry_a_long_one() {
        assert!(quote("Sonnenbrand, Sofortbad, Sommerfest.", "so").is_err());
    }

    #[test]
    fn numbers_are_read_in_words_and_digits() {
        assert_eq!(
            numbers("zweihundert Meter um 7:10, 2.310 m und 5,2 km"),
            set(["200", "07:10", "2310", "5,2"])
        );
        assert_eq!(numbers("um 07:10"), numbers("um 7:10"));
        assert_eq!(
            numbers("Am 29. November ging es bis 940."),
            set(["29", "940"])
        );
        assert_eq!(
            numbers("Zwölf Leute, dreißig Schritte, tausend Stufen, dreitausend Meter"),
            set(["12", "30", "1000", "3000"])
        );
    }

    #[test]
    fn a_number_inside_a_word_is_read() {
        assert_eq!(numbers("eine dreißigminütige Pause"), set(["30"]));
        assert_eq!(
            numbers("zweistündig, ein dreitägiger Weg, das Vierfache, 20-minütig"),
            set(["2", "3", "4", "20"])
        );
    }

    #[test]
    fn a_caption_makes_no_strangers_of_the_people() {
        for text in [
            "Person am Fels",
            "Ein Mann mit Mütze",
            "Zwei Bergsteiger am Seil",
            "Mit anderen Wanderern am Tor",
            "Radfahrerinnen am Brunnen",
            "Radler vor dem Laden",
            "Leute am Steg",
        ] {
            assert!(
                caption(text, &[]).unwrap_err().contains("bekannt"),
                "{text}"
            );
        }
        for text in [
            "Kuchen auf der Bank",
            "Klettern am Turm",
            "Beim Wandern am Kanal",
            "Schneemann am Zaun",
        ] {
            assert_eq!(caption(text, &[]).as_deref(), Ok(text));
        }
        assert!(caption("Rast um acht Uhr", &[]).is_err());
    }

    #[test]
    fn words_that_only_look_like_numbers_are_none() {
        let text = "Ein Zweig, zweifellos einfach: wir achten im Dreieck auf das siebte, \
                    elfenbeinfarbene Zelt, einen Moment, eintägig, Hunderte Male";
        assert_eq!(numbers(text), set([]));
    }

    #[test]
    fn a_rounded_number_fails() {
        let text = "Es ging los. Knapp 1000 Meter führte der Weg hinauf.";
        assert_eq!(
            day_text(text, "Aufstieg 940 m", "", &facts(false, false)),
            Err("Die Zahl 1000 steht nicht in den Angaben.".into())
        );
    }

    #[test]
    fn a_day_text_holds_at_most_three_numbers() {
        let known = "1, 2, 3, 4";
        let f = facts(false, false);
        assert!(day_text("Es waren 1, 2 und 3 Stück. Gut.", known, "", &f).is_ok());
        assert!(day_text("Es waren 1, 2, 3 und 4 Stück. Gut.", known, "", &f).is_err());
    }

    #[test]
    fn a_day_text_has_two_to_four_sentences() {
        assert!(easy("Es ging los.", "").is_err());
        assert!(easy("Los. Weiter. Hoch. Da.", "").is_ok());
        assert!(easy("Los. Weiter. Hoch. Da. Heim.", "").is_err());
        let known = "29, 940";
        let f = facts(false, false);
        let dated = "Am 29. November ging es z. B. am See entlang.";
        assert!(day_text(dated, known, "", &f).is_err());
        assert!(day_text("Es ging auf 940 m. Dort war Rast.", known, "", &f).is_ok());
        assert!(day_text("Der Weg führte bis 940. Dort war Rast.", known, "", &f).is_ok());
    }

    #[test]
    fn a_long_day_text_fails() {
        let text = format!("Es ging los. {} an.", "weiter ".repeat(60));
        assert_eq!(
            easy(&text, ""),
            Err("Der Text ist zu lang: höchstens 420 Zeichen.".into())
        );
    }

    #[test]
    fn steep_needs_the_numbers_or_the_note() {
        for text in [
            "Früh ging es los. Dann wurde es steil.",
            "Los. Ein Steilhang.",
        ] {
            assert!(day_text(text, "", "", &facts(true, false)).is_ok());
            assert!(easy(text, "war ziemlich steile Sache").is_ok());
            assert!(day_text(text, "", "", &facts(false, true)).is_err());
        }
        assert!(easy("Los. Die Arbeitsteilung klappte.", "").is_ok());
    }

    #[test]
    fn strenuous_needs_the_numbers_or_the_note() {
        let text = "Los. Es war eine anstrengende Runde.";
        assert!(day_text(text, "", "", &facts(false, true)).is_ok());
        assert!(easy(text, "puh, anstrengend").is_ok());
        assert!(day_text(text, "", "", &facts(true, false)).is_err());
    }

    #[test]
    fn a_feeling_needs_a_note() {
        let text = "Müde ging es hinab. Dann heim.";
        assert_eq!(
            easy(text, ""),
            Err("Schreibe nicht „müde“: Davon steht nichts in den Notizen.".into())
        );
        assert!(easy(text, "bin müde").is_ok());
        for feeling in [
            "Stolzer",
            "Überglücklich",
            "Erschöpft",
            "Fröhlich",
            "Begeistert",
            "Atemberaubend",
            "Unvergesslich",
            "Wunderschön",
            "Traumhaft",
            "Beeindruckt",
            "Herrlich",
            "Idyllisch",
            "Majestätisch",
            "Malerisch",
        ] {
            assert!(
                easy(&format!("{feeling}. Dann heim."), "").is_err(),
                "{feeling}"
            );
        }
        assert!(easy("Am Stollen vorbei. Zum Glück nach Frohtal.", "").is_ok());
    }

    #[test]
    fn a_text_about_photos_fails() {
        for text in [
            "Früh ging es los. Die Fotos zeigen einen Hang.",
            "Los. Ein Gipfelfoto.",
            "Los. Auf den Bildern ist Nebel.",
            "Los. Die Aufnahme zeigt Nebel.",
        ] {
            assert!(easy(text, "Foto").is_err(), "{text}");
        }
        assert!(easy("Los. Am Bildstock vorbei.", "").is_ok());
    }

    #[test]
    fn the_same_caption_twice_fails() {
        assert!(caption("Gipfel im Nebel.", &["gipfel im Nebel".into()]).is_err());
    }

    #[test]
    fn the_dot_of_a_caption_goes() {
        assert_eq!(caption("„Hütte am Hang.“", &[]).unwrap(), "Hütte am Hang");
        assert_eq!(
            caption("**\"Hütte am Hang\".**", &[]).unwrap(),
            "Hütte am Hang"
        );
    }

    #[test]
    fn a_caption_has_at_most_eight_words() {
        assert!(caption("a b c d e f g – h", &[]).is_ok());
        assert!(caption("a b c d e f g h i", &[]).is_err());
    }

    #[test]
    fn quotation_marks_inside_stay() {
        let text = "„Alm“ und „See“";
        assert_eq!(caption(text, &[]).unwrap(), text);
    }

    #[test]
    fn a_text_that_cannot_be_printed_as_one_line_fails() {
        for text in ["", " „“ ", "**", "🎉", "Eine Zeile\nund noch eine"] {
            assert!(caption(text, &[]).is_err(), "{text:?}");
        }
    }

    #[test]
    fn an_english_text_fails() {
        assert!(caption("A hut on the slope with snow", &[]).is_err());
        assert!(caption("Rast an der Hütte „The Rock“", &[]).is_ok());
    }

    #[test]
    fn a_title_is_short_and_rests_on_what_is_known() {
        assert_eq!(
            title("*Drei Tage am Grat.*", "3 Tage"),
            Ok("Drei Tage am Grat".into())
        );
        assert!(title("Vier Tage am Grat", "3 Tage").is_err());
        assert!(title(&"ü".repeat(40), "").is_ok());
        assert!(title(&"ü".repeat(41), "").is_err());
    }

    #[test]
    fn longer_number_words_are_read() {
        for (text, number) in [
            ("dreizehn", "13"),
            ("Neunzehn", "19"),
            ("fünfundzwanzig", "25"),
            ("einundneunzig", "91"),
            ("zweihundertfünfzig", "250"),
            ("zweitausenddreihundert", "2300"),
            ("hundertzwanzig", "120"),
            ("hundertunddrei", "103"),
            ("zweihunderttausend", "200000"),
            ("fünfundzwanzigminütig", "25"),
            ("anderthalb", "1,5"),
            ("eineinhalbstündige", "1,5"),
            ("zweieinhalb", "2,5"),
            ("ein Dutzend", "12"),
            ("dreieinhalb", "3,5"),
            ("viereinhalb Stunden", "4,5"),
            ("dreieinhalbstündig", "3,5"),
            ("zehneinhalb", "10,5"),
            ("dreimal", "3"),
            ("zweimaliges", "2"),
            ("hundertmal", "100"),
            ("ein Zweitausender", "2000"),
            ("Dreitausendern", "3000"),
            ("hunderteins", "101"),
            ("hundertundeine", "101"),
            ("tausendeins", "1001"),
        ] {
            assert_eq!(numbers(text), set([number]), "{text}");
        }
        let unread = "Hunderte, Tausender, Jahrhundert, Dutzende, der dritte, beide, \
                      zu dritt, ein paar, eine halbe Stunde, Viertelstunde, und, Grund, \
                      einmal, eins, manchmal, diesmal, nochmal, Denkmal, Merkmale, einhalb";
        assert_eq!(numbers(unread), set([]));
    }

    #[test]
    fn thousands_with_a_blank_and_times_with_a_dot_are_read() {
        for text in ["1 000 m", "1\u{a0}000 m", "1\u{202f}000 m"] {
            assert_eq!(numbers(text), set(["1000"]), "{text:?}");
        }
        assert_eq!(numbers("2 310 000"), set(["2310000"]));
        assert_eq!(numbers("um 7:10 100 m"), set(["07:10", "100"]));
        assert_eq!(
            numbers("2000 300 und 5 1000"),
            set(["2000", "300", "5", "1000"])
        );
        assert_eq!(numbers("7.30 Uhr"), numbers("07:30"));
        assert_eq!(numbers("7.30 km"), set(["7", "30"]));
    }

    #[test]
    fn a_feeling_in_a_quote_needs_the_note() {
        let text = "Müde und glücklich am Sattel, der Wind pfeift, die Aussicht ist klasse.";
        assert!(quote(text, NOTE).is_err());
        assert!(quote(text, &format!("{NOTE}, müde aber glücklich")).is_ok());
        assert!(quote("Das Stück war anstrengend.", "das Stück war").is_err());
        assert!(quote("Das Stück war steil.", "das Stück war").is_err());
    }

    #[test]
    fn a_negation_in_a_quote_needs_one_in_the_note() {
        for text in ["Der Wind pfeift nicht.", "Kein Wind pfeift am Sattel."] {
            assert!(quote(text, "der Wind pfeift am Sattel").is_err(), "{text}");
            assert!(
                quote(text, "nicht der Wind pfeift am Sattel").is_ok(),
                "{text}"
            );
        }
        for word in ["nie", "nichts", "nix"] {
            let text = format!("Am Sattel pfeift {word}.");
            assert!(quote(&text, "der Wind pfeift am Sattel").is_err(), "{text}");
        }
        for word in ["nich", "net", "nix"] {
            let note = format!("der Wind pfeift {word} am Sattel");
            assert!(
                quote("Der Wind pfeift nicht am Sattel.", &note).is_ok(),
                "{note}"
            );
        }
    }

    #[test]
    fn little_words_do_not_count_against_a_quote() {
        assert!(quote("Wir machen Pause an der Hütte.", "pause hütte").is_ok());
    }

    #[test]
    fn a_caption_names_no_digits_and_no_feelings() {
        assert_eq!(
            caption("Hütte auf 1900 m", &[]),
            Err("Ohne Zahlen in Ziffern.".into())
        );
        assert!(caption("Müde Kühe am Hang", &[]).is_err());
        assert!(caption("Herrliche Sicht", &[]).is_err());
        assert!(caption("Zwei Kühe am Zaun", &[]).is_ok());
        assert!(caption("Steiler, anstrengender Hang", &[]).is_ok());
    }

    #[test]
    fn compounds_of_tired_and_steep_are_caught() {
        for text in [
            "Los. Sausteil hier.",
            "Los. Eine sausteile Rampe.",
            "Los. Hundemüd heim.",
        ] {
            assert!(easy(text, "").is_err(), "{text}");
        }
    }

    #[test]
    fn a_part_of_something_is_not_steep() {
        for word in ["Ortsteil", "Aussichtsteil", "Bestandsteile"] {
            assert!(easy(&format!("Los. Ein {word}."), "").is_ok(), "{word}");
        }
        for start in [
            "sau", "bock", "mega", "super", "ultra", "extrem", "brutal", "kerzen",
        ] {
            assert!(easy(&format!("Los. Es war {start}steil."), "").is_err());
        }
    }

    #[test]
    fn a_label_in_front_goes() {
        for text in [
            "Unterschrift: Hütte am Hang",
            "**Bildunterschrift:** Hütte am Hang.",
            "Titel: „Hütte am Hang“",
            "„Antwort: Hütte am Hang“",
            "text:\nHütte am Hang",
            "Unterschrift : Hütte am Hang",
            "_Titel_: Hütte am Hang",
            "`Titel` : Hütte am Hang",
        ] {
            assert_eq!(caption(text, &[]).as_deref(), Ok("Hütte am Hang"), "{text}");
        }
        for text in ["Zitat: Tee am See.", "Notiz: Tee am See."] {
            assert_eq!(quote(text, "Tee am See").as_deref(), Ok("Tee am See."));
        }
        let text = easy("Tagestext: Früh los. Heim.", "");
        assert_eq!(text.as_deref(), Ok("Früh los. Heim."));
        for text in ["Rast: Tee", "Textilien am Zaun"] {
            assert_eq!(caption(text, &[]).as_deref(), Ok(text));
        }
    }

    #[test]
    fn what_is_no_text_fails_everywhere() {
        for text in ["…", "–", "?", "Tee <notiz>", "Tee </NOTIZ>", "Zitat:"] {
            assert!(caption(text, &[]).is_err(), "{text}");
            assert!(quote(text, "Tee notiz").is_err(), "{text}");
            assert!(title(text, "").is_err(), "{text}");
        }
        assert!(easy("Früh los. <notiz>Heim.", "").is_err());
        assert!(easy("Text:", "").is_err());
    }

    #[test]
    fn the_steepest_part_may_be_named_if_it_is_known() {
        let mut f = facts(false, false);
        let steepest = "Los. Der steilste Abschnitt kam vor dem steilsten Stück.";
        assert!(day_text(steepest, "", "", &f).is_err());
        f.rows = vec![("Steilster Abschnitt".into(), "10:00 bis 11:00 Uhr".into())];
        assert!(day_text(steepest, "", "", &f).is_ok());
        assert!(day_text("Los. Der Hang war steil.", "", "", &f).is_err());
    }

    #[test]
    fn a_feeling_in_a_title_needs_what_is_known() {
        assert!(title("Herrliche Tage am See", "Rund um den See").is_err());
        assert!(title("Herrliche Tage am See", "Herrlicher See").is_ok());
    }

    #[test]
    fn letters_and_accents_are_joined_before_the_checks() {
        // "u" and a combining diaeresis, as some systems write "ü".
        let apart = "mu\u{308}de";
        assert!(easy("Los. Müde heim.", apart).is_ok());
        assert!(easy(&format!("Los. {apart} heim."), "").is_err());
        assert_eq!(numbers("fu\u{308}nf"), set(["5"]));
        assert!(quote("Müde am Weg.", &format!("{apart} am Weg")).is_ok());
    }

    #[test]
    fn abbreviations_and_ellipses_end_no_sentence() {
        for text in [
            "Kühe, Schafe etc. standen am Zaun.",
            "Es waren max. drei.",
            "Weg Nr. sieben führte hinab.",
            "Es ging weiter ... und weiter.",
            "Es ging weiter… und weiter.",
        ] {
            assert_eq!(sentences(text), 1, "{text}");
        }
        assert_eq!(sentences("Es ging weiter ... Dann heim."), 2);
        assert_eq!(sentences("Es ging weiter… „Halt“, rief es..."), 2);
    }

    #[test]
    fn marks_of_formatting_at_the_edges_go() {
        for text in [
            "# Hütte am Hang",
            "__Hütte am Hang__",
            "`Hütte am Hang`",
            "## „Hütte am Hang“",
        ] {
            assert_eq!(caption(text, &[]).as_deref(), Ok("Hütte am Hang"), "{text}");
        }
    }

    #[test]
    fn a_negation_of_the_note_stays() {
        for (note, text) in [
            ("war nicht weit", "war weit"),
            ("der Weg war nicht mehr weit", "Der Weg war weit."),
            ("das Essen war nicht so gut", "Das Essen war gut."),
            ("es gab keinen Kuchen am See", "Es gab Kuchen am See."),
            (
                "wir haben nichts gesehen da oben",
                "Da oben haben wir was gesehen.",
            ),
            ("alles ohne Regen geschafft", "Alles mit Regen geschafft."),
            ("kaum Wind am Sattel", "Wind am Sattel."),
            ("weit war es nicht, aber schön", "Weit war es, aber schön."),
            ("Der Weg war nicht. Äh, weit", "Der Weg war weit."),
            ("Weit war es heute nicht.", "Weit war es."),
            ("war nicht besonders weit", "war weit"),
            ("nirgendwo ein Brunnen", "Ein Brunnen."),
            ("nimmer weit bis zum See", "Weit bis zum See."),
            ("garnichts gesehen da oben", "Da oben gesehen."),
            (
                "Kuchen gab es keinen, dafür gab es Eis am See",
                "Es gab Kuchen.",
            ),
        ] {
            let refused = quote(text, note).unwrap_err();
            assert!(refused.contains("Verneinung"), "{text}: {refused}");
        }
    }

    #[test]
    fn a_good_quote_of_a_note_with_a_negation_passes() {
        for (note, text) in [
            (
                "ähm war nicht weit, aber schön",
                "War nicht weit, aber schön.",
            ),
            (
                "war nicht weit und dann gab es Tee am See",
                "Dann gab es Tee am See.",
            ),
            (
                "der Käse war echt nicht schlecht",
                "Der Käse war echt nicht schlecht.",
            ),
            (
                "reingegangen bin ich nicht, war viel zu kalt",
                "War viel zu kalt.",
            ),
            (
                "Weit war es nicht. Schön war es trotzdem.",
                "Schön war es trotzdem.",
            ),
            (
                "also keine Sonne heute, nur Nebel im Wald",
                "Ohne Sonne, nur Nebel im Wald.",
            ),
            (
                "nicht nur steil, sondern auch noch nass",
                "Steil und auch noch nass.",
            ),
            (
                "wir hatten nix zu essen dabei, dann kam der Bäcker",
                "Dann kam der Bäcker.",
            ),
            (
                "nie wieder ohne Handschuhe, die Finger sind eiskalt",
                "Die Finger sind eiskalt.",
            ),
            (
                "der Bus kam nicht, also sind wir gelaufen",
                "Der Bus kam nicht, also sind wir gelaufen.",
            ),
            (
                "ich hab nicht gedacht, dass der Hund so schnell ist",
                "Der Hund ist so schnell.",
            ),
            (
                "wir haben niemand getroffen",
                "Wir haben niemanden getroffen.",
            ),
            ("nirgends ein Brunnen", "Nirgendwo ein Brunnen."),
            ("garnix gesehen", "Gar nichts gesehen."),
            (
                "Kuchen gab es keinen, dafür gab es Eis am See",
                "Es gab Eis am See.",
            ),
            ("man sieht nichts, nur Nebel", "Nur Nebel sieht man."),
            (
                "niemand unterwegs außer uns und den Kühen",
                "Niemand unterwegs außer uns und den Kühen.",
            ),
        ] {
            assert_eq!(quote(text, note).as_deref(), Ok(text), "{note}");
        }
    }

    #[test]
    fn a_caption_says_nothing_of_the_picture() {
        for text in [
            "Zwei Kühe im Vordergrund",
            "Hütte, im Hintergrund ein Grat",
            "Zaun im Bildvordergrund",
            "Ast am Bildrand",
            "Enger Bildausschnitt mit Hütte",
            "Hütte in der Bildmitte",
            "Ein Hund im Bild",
            "Auf dem Bild ein Hund",
            "Drei Leute auf dem Foto",
            "Gruppe mit Selbstauslöser",
            "Luftaufnahme vom See",
            "Luftaufnahmen vom See",
            "Zwei Kühe im Foto",
            "Auf diesem Foto ein Hund",
            "Hütte auf diesem Bild",
            "Das Foto zeigt eine Hütte",
            "Dieses Bild zeigt den See",
            "Foto einer Hütte",
            "Bild der Kühe am Zaun",
        ] {
            let refused = Err("Beschreibe, was da ist, nicht das Bild.".into());
            assert_eq!(caption(text, &[]), refused, "{text}");
        }
        for text in [
            "Rast am Bildstock",
            "Kinder malen ein Bild",
            "Grund des Sees",
            "Im Bildstock brennt eine Kerze",
            "Hütte vor dem Grat",
            "Nasse Schuhe auf dem Ofen",
            "Weg am Rand der Wiese",
            "Suppe in der Mitte des Tischs",
            "Drachen in der Luft",
            "Blick durch das Fenster auf den See",
            "Hund auf dem Boot",
            "Fotografin am Ufer",
            "Bild an der Wand der Hütte",
            "Kind zeigt ein Foto",
        ] {
            assert_eq!(caption(text, &[]).as_deref(), Ok(text));
        }
    }

    #[test]
    fn a_caption_is_short_in_letters_too() {
        assert!(caption(&"ü".repeat(80), &[]).is_ok());
        assert_eq!(
            caption(&"ü".repeat(81), &[]),
            Err("Der Text ist zu lang: höchstens 80 Zeichen.".into())
        );
    }

    #[test]
    fn invisible_characters_go() {
        for hidden in [
            '\u{ad}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}',
        ] {
            let text = format!("{hidden}Hüt{hidden}te am Hang{hidden}");
            assert_eq!(caption(&text, &[]).as_deref(), Ok("Hütte am Hang"));
            let note = format!("Kuh am Gat{hidden}ter");
            assert_eq!(
                quote("Kuh am Gatter.", &note).as_deref(),
                Ok("Kuh am Gatter.")
            );
        }
        assert_eq!(
            title("Tee\u{a0}am\u{202f}See", "").as_deref(),
            Ok("Tee am See")
        );
        let text = easy("Früh\u{a0}los. Mü\u{ad}de heim.", "");
        assert!(text.unwrap_err().contains("müde"));
        assert_eq!(
            quote("Tee\u{a0}am See.", "Tee am See").as_deref(),
            Ok("Tee am See.")
        );
    }

    #[test]
    fn ordinary_sentences_tell_no_numbers() {
        for text in [
            "Einmal ging es noch hinab.",
            "Manchmal kam die Sonne durch.",
            "Am Denkmal war Rast.",
            "Beim ersten Mal war der Weg zu.",
            "Nach einem halben Tag war das Zelt trocken.",
            "Hunderte Schafe standen am Weg.",
            "Ein Stück weiter stand ein Brunnen.",
            "Eins war klar: Es gibt Kuchen.",
            "Der zweite Bus kam.",
            "Zweifellos der beste Käse.",
            "Die Hälfte des Wegs lag im Schatten.",
            "Erst mal Tee, dann der Rest.",
        ] {
            assert_eq!(numbers(text), set([]), "{text}");
        }
    }

    #[test]
    fn a_caption_may_say_what_the_user_said() {
        let said = |text, said| super::caption(text, &[], said);
        for (text, wish) in [
            ("Alle 7 am Zaun", "wir waren sieben"),
            ("Um 14:30 Uhr am Gipfel", "Schreib 14.30 Uhr dazu"),
            ("Rast um acht Uhr", "das war um 8 Uhr"),
            ("Stolz am Gipfel", "Sag, dass wir stolz waren"),
        ] {
            assert_eq!(said(text, wish).as_deref(), Ok(text));
            assert!(said(text, "Kürzer bitte").is_err(), "{text}");
        }
        for (text, wish) in [
            ("Alle 8 am Zaun", "wir waren 7"),
            ("Rast um neun Uhr", "das war um 8 Uhr"),
            ("Rast um acht Uhr", "wir waren 8"),
            ("Müde am Gipfel", "Sag, dass wir stolz waren"),
            ("Mann am Zaun", "Schreib: Mann am Zaun"),
            ("Kuh im Vordergrund", "Schreib: Kuh im Vordergrund"),
        ] {
            assert!(said(text, wish).is_err(), "{text}");
        }
    }
}
