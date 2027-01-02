//! What a wish of the user for a text tells, and what it wants left out.
//!
//! The models read a wish themselves. What is found here only says which names, numbers and
//! feelings the fixed rules let pass to the model that reads the text, whether a text without
//! what the wish tells is asked for once more, and whether a part of the old text may do.

use super::margins::is_far;
use super::{numbers, pieces, words};

mod lists;
mod was;

pub(super) use lists::folded;
use lists::{
    ABOUT_THE_TEXT, DEFINITE, LENGTHS, OF_ITS_LENGTH, OF_THE_TEXT, ORDERS, SHORTER, TO_ORDER, is,
    leaves_out, starts,
};

/// What the words of a wish are good for.
#[derive(Default)]
pub(crate) struct Told {
    /// What was, a sentence on each line.
    pub told: String,
    /// All that it does not want left out, for its names and numbers: without the numbers
    /// that only say how many of something it orders.
    pub named: String,
}

impl Told {
    pub fn of(wish: &str) -> Told {
        let mut all: Vec<[String; 2]> = Vec::new();
        for sentence in sentences(wish).iter().filter(|one| !is_question(one)) {
            let parts = clauses(sentence);
            let mut held = vec![false; parts.len()];
            for (at, part) in parts.iter().enumerate() {
                let out = leaves_out(part);
                held[at] = out || at > 0 && held[at - 1] && !begins_anew(part);
                // "Alle waren müde, das bitte nicht erwähnen"
                if out && refers(part, at == 0) {
                    held[..at].fill(true);
                    if at == 0 {
                        all.pop();
                    }
                }
            }
            let told = match held.contains(&true) {
                true => String::new(),
                false => told_by(&parts),
            };
            let free = parts.iter().zip(held).filter(|(_, held)| !held);
            let named: Vec<String> = free.map(|(part, _)| without_ordered(part)).collect();
            all.push([told, named.join(" ")]);
        }
        let [told, named] = [0, 1].map(|of| {
            let lines = all.iter().map(|both| &*both[of]);
            let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
            lines.join("\n")
        });
        Told { told, named }
    }
}

/// What a sentence tells: all of it, or what follows an order as in "Schreib, dass Emma
/// gesungen hat". Nothing if it does not say what was, or says it of the text.
fn told_by(parts: &[String]) -> String {
    let says = |at: &usize| first(&parts[*at]) == "dass" || parts[*at - 1].ends_with(':');
    let orders = |part: &String| is_ordered(part);
    let begin = (1..parts.len()).find(|at| says(at) && parts[..*at].iter().any(orders));
    let told = &parts[begin.unwrap_or_default()..];
    let told = &told[..told.iter().position(orders).unwrap_or(told.len())];
    // "Das Eis kam zu kurz", "Emma kam kaum vor"
    let came_short = |part: &String| {
        let last = words(part).last().map(folded).unwrap_or_default();
        has(part, "kam kamen") && is("kurz vor", &last)
    };
    let all = told.join(" ");
    let said: Vec<String> = words(&all).map(folded).collect();
    let said = format!(" {} ", said.join(" "));
    let mut of_the_text = OF_THE_TEXT.split(", ").map(folded);
    let tells = was::has_past_form(&all)
        && !told.iter().any(came_short)
        && !of_the_text.any(|phrase| said.contains(&format!(" {phrase} ")));
    if tells { all } else { String::new() }
}

/// Whether a wish may be one for a shorter text.
pub(crate) fn is_about_its_length(wish: &str) -> bool {
    has_start(wish, OF_ITS_LENGTH) || has_start(wish, LENGTHS) || has(wish, "weniger")
}

/// Whether a wish seems to be one for a shorter text or one without something. No list knows
/// all words for it. "Das Eis kommt zu kurz" wants more.
pub(crate) fn asks_for_less(wish: &str) -> bool {
    let less = |clause: &String| {
        let of_its_length = has_start(clause, SHORTER) || has_start(clause, LENGTHS);
        let of_its_length = of_its_length || has(clause, "lang weniger");
        let wants_more = has(clause, "mehr") || has(clause, "zu") && has(clause, "kurz");
        leaves_out(clause) || of_its_length && !wants_more
    };
    sentences(wish)
        .iter()
        .any(|sentence| clauses(sentence).iter().any(less))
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
    for piece in pieces(wish) {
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

/// A sentence at its commas and the like, and where an order or something else begins
/// without one.
fn clauses(sentence: &str) -> Vec<String> {
    let mut all: Vec<Vec<&str>> = vec![Vec::new()];
    let mut tokens = sentence.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        let word = first(token);
        let orders = |next: &&str| is(ORDERS, &first(next)) || first(next) == "bitte";
        let begins = token.starts_with('(')
            || is("aber dass sondern stattdessen", &word)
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
    !named.any(|word| word.starts_with(char::is_uppercase))
        && !has_start(clause, OF_ITS_LENGTH)
        && !has(clause, "so zu")
        && numbers(clause).is_empty()
}

/// "Ohne den Regen, aber mit dem Eis", "nicht 5, es waren 7"
fn begins_anew(clause: &str) -> bool {
    let first = first(clause);
    is(ORDERS, &first)
        || is(
            "aber dafür er es ich jedoch lieber mehr sie sondern stattdessen wir",
            &first,
        )
}

/// Whether a clause orders something.
fn is_ordered(clause: &str) -> bool {
    let first = first(clause);
    let last = words(clause).last().map(folded).unwrap_or_default();
    is(ORDERS, &first)
        || is("lieber mehr", &first)
        || is(TO_ORDER, &last)
        || has(clause, "bitte soll sollen")
}

/// Without the numbers that only say how many, if it orders something or is about the length
/// of the text: "Nenne 3 Gipfel", "höchstens 2 Sätze", but not "die 3 Gipfel", "am 4. August"
/// or "nach 80 Kilometern".
fn without_ordered(clause: &str) -> String {
    let counts = |token: &str| token.contains('%') || has_start(token, LENGTHS);
    if !is_ordered(clause) && !counts(clause) {
        return clause.to_owned();
    }
    let tokens: Vec<&str> = clause.split_whitespace().collect();
    // Also "80km".
    let unit = |word: &str| word.trim_start_matches(char::is_numeric).to_lowercase();
    let of_a_way = |token: &str| words(token).any(|word| is_far(&unit(word)));
    let stays = |at: &usize| {
        let next = tokens.get(at + 1);
        let is_known = *at > 0 && is(DEFINITE, &first(tokens[at - 1]));
        numbers(tokens[*at]).is_empty()
            || is_known && !next.is_some_and(|next| counts(next))
            || tokens[*at].contains('.')
            || of_a_way(tokens[*at])
            || next.is_some_and(|next| of_a_way(next))
    };
    let stays = (0..tokens.len()).filter(stays);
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
