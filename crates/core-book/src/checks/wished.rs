//! What a wish of the user for a text tells, and what it only asks for or wants left out.
//!
//! What a wish tells counts as true and must get into the text, so a clause tells only if it
//! says what was. All else asks: the names and numbers in it may be told, but no more.

use super::margins::is_far;
use super::{numbers, pieces, words};

mod lists;
mod was;

use lists::{
    ABOUT_THE_TEXT, ASKING, BUT, DEFINITE, FOR_IT, INSTEAD, LENGTHS, LIMITS, OBJECTS,
    OF_ITS_LENGTH, OF_THE_TEXT, OPINIONS, ORDERS, OTHERWISE, RELATIVE, TELLING, TO_ORDER, TO_YOU,
    is, leaves_out, starts,
};
pub(super) use lists::{folded, typed_as};

/// What the words of a wish are good for.
#[derive(Default)]
pub(crate) struct Told {
    /// What was, a clause on each line.
    pub told: String,
    /// What is to be told, as in "mehr vom Musterjoch": its names, and the numbers that it
    /// does not only order, but no feeling.
    pub asked: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Tells,
    Asks,
    /// Says nothing that may be told.
    Silent,
}

/// What a clause that leaves something out does to those behind it in its sentence.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    No,
    /// "Nicht das Joch, es war der Kogel" goes on with what was.
    Behind,
    /// "Erwähne nicht, dass es regnete, aber kalt war" does not.
    Within,
}

/// A sentence of a wish.
pub(super) struct Sentence {
    pub text: String,
    /// Whether it, or one behind it that refers to it, leaves something out.
    pub leaves_out: bool,
    clauses: Vec<(Kind, String)>,
}

impl Sentence {
    /// The clauses whose names may surely be told: they tell of them or order them, as
    /// "Beginne in Musterau" does.
    pub fn wanted(&self) -> impl Iterator<Item = &str> {
        let wanted = self.clauses.iter().filter(|(kind, clause)| match kind {
            Kind::Tells => true,
            Kind::Asks => is_plain_order(clause),
            Kind::Silent => false,
        });
        wanted.map(|(_, clause)| clause.as_str())
    }
}

/// The sentences of a wish.
pub(super) fn taken_apart(wish: &str) -> Vec<Sentence> {
    let mut all: Vec<Sentence> = Vec::new();
    for text in sentences(wish) {
        let asks = is_question(&text);
        let of_it = clauses(&without_lengths(&text));
        let leaves_out = asks || clauses(&text).iter().any(|clause| leaves_out(clause));
        let mut of_it: Vec<(Kind, String)> = of_it.into_iter().map(|c| (Kind::Asks, c)).collect();
        let mut held = Held::No;
        for i in 0..of_it.len() {
            let clause = of_it[i].1.clone();
            let object = i > 0 && is(OBJECTS, &first(&of_it[i - 1].1));
            let mut kind = Kind::Silent;
            if asks || lists::leaves_out(&clause) {
                let refers = refers(&clause, i == 0);
                // "Die 3 Hütten, die bitte nicht erwähnen"
                if refers || object {
                    let before = all.last_mut().filter(|_| i == 0);
                    let before = before.into_iter().flat_map(|last| &mut last.clauses);
                    for part in before.chain(&mut of_it[..i]) {
                        part.0 = Kind::Silent;
                    }
                }
                let within = held == Held::Within || refers && has_start(&clause, TELLING);
                held = if within { Held::Within } else { Held::Behind };
            } else if held == Held::No || begins_anew(&clause, held) {
                held = Held::No;
                // "Als Emma kam, regnete es": the verb comes first behind such a clause.
                let behind = i > 0 && of_it[i - 1].0 == Kind::Tells && hangs(&of_it[i - 1].1);
                let told = match behind {
                    true => says_what_was(&format!("da {clause}")),
                    false => says_what_was(&clause),
                };
                kind = if told { Kind::Tells } else { Kind::Asks };
            } else if hangs(&clause) || is(RELATIVE, &first(&clause)) {
                held = Held::Within;
            }
            of_it[i].0 = kind;
        }
        for i in 0..of_it.len() {
            if of_it[i].0 == Kind::Tells && !rests_on_what_was(&of_it, i) {
                of_it[i].0 = Kind::Asks;
            }
        }
        if let Some(last) = all.last_mut()
            && leaves_out
            && refers(&text, true)
        {
            last.leaves_out = true;
        }
        all.push(Sentence {
            text,
            leaves_out,
            clauses: of_it,
        });
    }
    all
}

impl Told {
    pub fn of(wish: &str) -> Told {
        let all = taken_apart(wish);
        let of = |kind: Kind| {
            let all = all.iter().flat_map(|sentence| &sentence.clauses);
            let these = all.filter(move |(other, _)| *other == kind);
            these.map(|(_, clause)| clause.as_str())
        };
        let asked = of(Kind::Asks).map(|clause| match is_ordered(clause) {
            true => without_ordered(clause),
            false => clause.to_owned(),
        });
        Told {
            told: of(Kind::Tells).collect::<Vec<_>>().join("\n"),
            asked: asked.collect::<Vec<_>>().join("\n"),
        }
    }
}

/// What a wish tells of what was, a clause on each line; empty if it only asks.
pub(crate) fn told_in(wish: &str) -> String {
    Told::of(wish).told
}

/// Whether a wish may be one for a shorter text.
pub(crate) fn is_about_its_length(wish: &str) -> bool {
    has_start(wish, OF_ITS_LENGTH) || has_start(wish, LENGTHS) || has(wish, "weniger")
}

/// Whether a sentence tells somebody what to write. In a text that is an order which came
/// back, or one of the model's own.
pub(super) fn is_order(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    if lower.starts_with("sage und schreibe") {
        return false;
    }
    let all: Vec<&str> = words(&lower).filter(|word| *word != "bitte").collect();
    // "Auf Pauls Bitte" is none.
    let mut asking = words(sentence).enumerate();
    let asks = asking.any(|(i, word)| word == "bitte" || i == 0 && word == "Bitte");
    // "Am Abend wollte Oma noch Karten schreiben."
    let was = [
        "wollt", "musst", "konnt", "durft", "ließ", "half", "ging", "gab", "blieb",
    ];
    let tells = |word: &&str| was.iter().any(|start| word.starts_with(start));
    let ends = match all[..] {
        // "Dann blieb Zeit, Karten zu schreiben."
        [.., before, last] => {
            before != "zu" && is(TO_ORDER, &folded(last)) && !all.iter().any(tells)
        }
        _ => false,
    };
    asks || ends || all.first().is_some_and(|first| is(ORDERS, &folded(first)))
}

/// Who asks tells nothing: "Waren es wirklich 3 Hütten?" But "Kannst du das Joch erwähnen?"
/// is a wish.
fn is_question(sentence: &str) -> bool {
    sentence.contains('?') && !is("kannst könntest magst würdest", &first(sentence))
}

/// "am 3. August" ends no sentence, nor does a dot before a small letter.
fn sentences(wish: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for piece in pieces(&with_blanks(wish)) {
        let first = piece.chars().find(|c| c.is_alphanumeric());
        match all.last_mut() {
            Some(last) if first.is_some_and(char::is_lowercase) => {
                last.push(' ');
                last.push_str(&piece);
            }
            _ => all.push(piece),
        }
    }
    all
}

/// "Kürzer,ohne Regen" with the blank that is missing.
fn with_blanks(wish: &str) -> String {
    let mut text = String::new();
    let mut chars = wish.chars().peekable();
    while let Some(c) = chars.next() {
        text.push(c);
        if matches!(c, ',' | ';' | ':' | '!' | '?' | ')')
            && chars.peek().is_some_and(|next| next.is_alphabetic())
        {
            text.push(' ');
        }
    }
    text
}

fn clauses(sentence: &str) -> Vec<String> {
    let mut all: Vec<Vec<&str>> = vec![Vec::new()];
    let mut tokens = sentence.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        let word = first(token);
        let orders = |next: &&str| is(ORDERS, &first(next)) || first(next) == "bitte";
        // Also without a comma.
        let begins = token.starts_with('(')
            || is(INSTEAD, &word)
            || is(BUT, &word)
            || word == "dass"
            || word == "und" && tokens.peek().is_some_and(orders);
        if begins {
            all.push(Vec::new());
        }
        if let Some(clause) = all.last_mut() {
            clause.push(token);
        }
        if token.ends_with([',', ';', ':', ')', '–', '—', '!', '?', '…']) {
            all.push(Vec::new());
        }
    }
    let all = all.into_iter().map(|clause| clause.join(" "));
    all.filter(|clause| words(clause).next().is_some())
        .collect()
}

/// Whether a clause that leaves something out names nothing itself, so that it is about what
/// stands before it: "das bitte nicht". "Bitte nicht so lang" is about the text, and "nicht
/// 7" about another number.
fn refers(clause: &str, begins_sentence: bool) -> bool {
    let named = words(clause).skip(usize::from(begins_sentence));
    let mut named = named.filter(|word| !is(ABOUT_THE_TEXT, &folded(word)));
    let all: Vec<String> = words(clause).map(folded).collect();
    let so = |two: &[String]| two[0] == "nicht" && is("so zu allzu ganz", &two[1]);
    !named.any(|word| word.starts_with(char::is_uppercase))
        && !has_start(clause, OF_ITS_LENGTH)
        && numbers(clause).is_empty()
        && !all.windows(2).any(so)
}

/// Whether a clause behind one that leaves something out tells or asks for something again.
fn begins_anew(clause: &str, held: Held) -> bool {
    let first = first(clause);
    let goes_on = is(BUT, &first) || is("es sie er wir ich mehr", &first);
    is(INSTEAD, &first) || is(ORDERS, &first) || held == Held::Behind && goes_on
}

/// Whether a clause has a past form and speaks neither of the text nor to who writes it.
fn says_what_was(clause: &str) -> bool {
    let of_me =
        has(clause, "ich mir") && has(clause, OPINIONS) || has(clause, "mir") && has(clause, "zu");
    was::has_past_form(clause)
        && !is_ordered(clause)
        && !is("lieber", &first(clause))
        && !has(clause, OF_THE_TEXT)
        && !has(clause, TO_YOU)
        && !of_me
}

/// "Als Emma kam" and "dass Emma kam"
fn hangs(clause: &str) -> bool {
    let first = first(clause);
    is(OBJECTS, &first) || is(OTHERWISE, &first)
}

/// Whether a clause is no order but may hang on one: "die Menschen, die wir getroffen haben"
/// says of whom the text is to tell, not that they were met. "Erwähne, dass Emma da war" does
/// say what was.
fn rests_on_what_was(all: &[(Kind, String)], at: usize) -> bool {
    let clause = &all[at].1;
    let mut begin = words(clause).map(folded);
    let (one, two) = (begin.next(), begin.next());
    let is_relative = |word: &Option<String>| word.as_ref().is_some_and(|word| is(RELATIVE, word));
    let is_that = first(clause) == "dass";
    let relative =
        at > 0 && (is_relative(&one) || is_relative(&two)) && was::ends_with_its_verb(clause);
    if !relative && !hangs(clause) {
        return true;
    }
    let before = at.checked_sub(1).map(|before| &all[before]);
    let behind = all.get(at + 1);
    let main = before.or(behind);
    let is_to_be_told =
        |(kind, clause): &&(Kind, String)| *kind == Kind::Asks && has_start(clause, TELLING);
    main.is_some_and(|(kind, _)| *kind == Kind::Tells)
        || is_that && before.iter().chain(&behind).any(is_to_be_told)
}

/// Whether a clause orders something, so that a number in it may only say how many.
fn is_ordered(clause: &str) -> bool {
    let last = words(clause).last().map(folded);
    let first = first(clause);
    first == "mehr"
        || is(ORDERS, &first)
        || has(clause, ASKING)
        || last.is_some_and(|last| is(TO_ORDER, &last))
}

/// "Erwähne Musterau" and "Musterau soll vorkommen", but not "Schreib Musterau um".
fn is_plain_order(clause: &str) -> bool {
    let last = words(clause).last().map(folded).unwrap_or_default();
    let begins = has_start(clause, "beginn");
    (is(FOR_IT, &first(clause)) || is(FOR_IT, &last) || has(clause, "mehr"))
        && !has(clause, "als einfach für neu um")
        // "Beginne nach Heimdorf"
        && !(begins && has(clause, "hinter nach"))
}

/// Without the numbers that say how long the text is to be: "höchstens 3 kurze Sätze".
fn without_lengths(sentence: &str) -> String {
    let tokens: Vec<&str> = sentence.split_whitespace().collect();
    let counts = |token: &str| !numbers(token).is_empty();
    let names = |token: &str| words(token).any(|word| word.starts_with(char::is_uppercase));
    let mut gone = vec![false; tokens.len()];
    for (at, token) in tokens.iter().enumerate() {
        if has_start(token, LENGTHS) || token.contains('%') {
            gone[at] = counts(token);
            for before in (0..at).rev() {
                gone[before] |= counts(tokens[before]);
                // From here on something else is counted.
                if !counts(tokens[before]) && names(tokens[before]) {
                    break;
                }
            }
            // "Satz 2"
            if tokens.get(at + 1).is_some_and(|next| counts(next)) {
                gone[at + 1] = true;
            }
        } else if has(token, LIMITS) {
            for (next, gone) in tokens.iter().zip(&mut gone).skip(at + 1).take(2) {
                *gone |= counts(next);
            }
        }
    }
    let stays = tokens.iter().zip(gone).filter(|(_, gone)| !gone);
    stays.map(|(token, _)| *token).collect::<Vec<_>>().join(" ")
}

/// Without the numbers that only say how many: "Nenne 3 Gipfel", but not "die 3 Gipfel", "am
/// 4. August" or "nach 80 Kilometern".
fn without_ordered(clause: &str) -> String {
    let tokens: Vec<&str> = clause.split_whitespace().collect();
    let of_a_way = |token: &str| words(token).any(|word| is_far(&word.to_lowercase()));
    let stays = |at: usize| {
        let before = at.checked_sub(1).map(|before| tokens[before]);
        // "Pauls 7 Pfannkuchen"
        let named = at > 1 && tokens[at - 1].starts_with(char::is_uppercase);
        numbers(tokens[at]).is_empty()
            || named
            || before.is_some_and(|before| is(DEFINITE, &first(before)))
            || tokens[at].contains('.')
            || of_a_way(tokens[at])
            || tokens.get(at + 1).is_some_and(|next| of_a_way(next))
    };
    let stays = (0..tokens.len()).filter(|at| stays(*at));
    stays.map(|at| tokens[at]).collect::<Vec<_>>().join(" ")
}

/// The first word of a clause that says something, folded.
fn first(clause: &str) -> String {
    let all: Vec<String> = words(clause).map(folded).collect();
    let says = all.iter().find(|word| !is("bitte und oder", word));
    says.or(all.first()).cloned().unwrap_or_default()
}

fn has(clause: &str, list: &str) -> bool {
    words(clause).any(|word| is(list, &folded(word)))
}

fn has_start(clause: &str, list: &str) -> bool {
    words(clause).any(|word| starts(list, &folded(word)))
}

#[cfg(test)]
mod tests;
