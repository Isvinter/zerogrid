//! What a wish of the user for a text tells, and what it only asks for or wants left out.
//!
//! What a wish tells counts as true, so a way to say "without it" that is not known here
//! would make true what the user does not want. In a doubt a clause therefore tells nothing:
//! the text stays without it, and the user can type it in.

use super::margins::is_far;
use super::{numbers, pieces, words};

mod lists;

use lists::{
    ABOUT_THE_TEXT, ASKING, BUT, DEFINITE, FILLERS, HANGING, INSTEAD, LENGTHS, LIMITS, OBJECTS,
    OF_ITS_LENGTH, ORDERS, TELLING, TO_ORDER, WISHING, is, leaves_out, starts,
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

impl Told {
    pub fn of(wish: &str) -> Told {
        let mut all: Vec<(Kind, String)> = Vec::new();
        let mut before = 0;
        for sentence in sentences(wish) {
            let start = all.len();
            let (mut held, mut wishes) = (Held::No, false);
            let of_it = clauses(&without_lengths(&sentence));
            for (i, clause) in of_it.into_iter().enumerate() {
                let object = i > 0 && is(OBJECTS, &first(&all[start + i - 1].1));
                let mut kind = Kind::Silent;
                if is_question(&sentence) || leaves_out(&clause) {
                    let refers = refers(&clause, i == 0);
                    // "Die 3 Hütten, die bitte nicht erwähnen"
                    if refers || object {
                        let from = if i == 0 { before } else { start };
                        for part in &mut all[from..] {
                            part.0 = Kind::Silent;
                        }
                    }
                    let within = held == Held::Within || refers && has_start(&clause, TELLING);
                    held = if within { Held::Within } else { Held::Behind };
                } else if held == Held::No || begins_anew(&clause, held) {
                    held = Held::No;
                    kind = kind_of(&clause, wishes);
                } else if is(HANGING, &first(&clause)) {
                    held = Held::Within;
                }
                wishes = has(&clause, WISHING);
                all.push((kind, clause));
            }
            before = start;
        }
        let of = |kind: Kind| {
            let these = all.iter().filter(move |(other, _)| *other == kind);
            these.map(|(_, clause)| clause.as_str())
        };
        let asked: Vec<String> = of(Kind::Asks).map(without_ordered).collect();
        Told {
            told: of(Kind::Tells).collect::<Vec<_>>().join("\n"),
            asked: asked.join("\n"),
        }
    }
}

/// Whether a wish tells anything of what was.
pub(crate) fn tells(wish: &str) -> bool {
    !Told::of(wish).told.is_empty()
}

/// Whether a wish may be one for a shorter text.
pub(crate) fn is_about_its_length(wish: &str) -> bool {
    has_start(wish, OF_ITS_LENGTH) || has_start(wish, LENGTHS) || has(wish, "weniger")
}

/// The sentences of a wish, each with whether it or one that refers to it leaves something
/// out.
pub(super) fn told_apart(wish: &str) -> Vec<(String, bool)> {
    let mut all: Vec<(String, bool)> = Vec::new();
    for sentence in sentences(wish) {
        let out = is_question(&sentence) || clauses(&sentence).iter().any(|c| leaves_out(c));
        if let Some(last) = all.last_mut()
            && out
            && refers(&sentence, true)
        {
            last.1 = true;
        }
        all.push((sentence, out));
    }
    all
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
        let orders = |next: &&str| is(ORDERS, &first(next));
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

/// `wishes`: the clause before says that the user wants something.
fn kind_of(clause: &str, wishes: bool) -> Kind {
    // "Etwas fröhlicher", but not "dafür das Gewitter"
    let mut of_a_tone = words(clause).enumerate().map(|(i, word)| {
        let small = i == 0 || word.starts_with(char::is_lowercase);
        is(FILLERS, &folded(word)) || small && word.ends_with("er")
    });
    if of_a_tone.all(|is| is) {
        return Kind::Silent;
    }
    let all: Vec<String> = words(clause).map(folded).collect();
    let first = first(clause);
    let more = first == "mehr" && !all.iter().any(|word| word == "als");
    let asks = more
        || is(ORDERS, &first)
        || has(clause, ASKING)
        || has_start(clause, LENGTHS)
        || all.last().is_some_and(|last| is(TO_ORDER, last))
        || wishes && is(HANGING, &first);
    if asks { Kind::Asks } else { Kind::Tells }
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
