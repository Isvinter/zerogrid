//! Phrases that stand in every text of a model. They are dull but not wrong, so they
//! are reasons to ask once more, and none to print nothing.

use core_search::normalize;

use super::{names, split};

/// So many words before "ging es weiter" still belong to the beginning of a sentence, as
/// in "Zwei Tage später ging es weiter".
const OPENING: usize = 3;

/// What the writer is told about the worn phrases of a text.
pub(crate) fn worn(text: &str) -> Option<String> {
    let mut found: Vec<&str> = Vec::new();
    for sentence in split(text) {
        for phrase in phrases(&sentence) {
            if !found.contains(&phrase) {
                found.push(phrase);
            }
        }
    }
    let quoted: Vec<String> = found.iter().map(|phrase| format!("„{phrase}“")).collect();
    match &quoted[..] {
        [] => None,
        [one] => Some(format!("Schreibe ohne die Floskel {one}.")),
        all => Some(format!("Schreibe ohne die Floskeln {}.", all.join(" und "))),
    }
}

/// Those of a sentence, as the writer is told.
fn phrases(sentence: &str) -> impl Iterator<Item = &'static str> {
    let folded = normalize(sentence);
    let words: Vec<&str> = folded.split(' ').collect();
    let at = |phrase: &[&str]| words.windows(phrase.len()).position(|part| part == phrase);
    let has = |phrase: &[&str]| at(phrase).is_some();
    let stem = |stem: &str| words.iter().any(|word| word.starts_with(stem));
    let crowns = |two: &[&str]| two[0].starts_with("kronend") && two[1].starts_with("abschluss");
    let goes_on = at(&["ging", "es", "weiter"]).is_some_and(|at| at <= OPENING)
        || words.starts_with(&["weiter", "ging", "es"]);
    let all = [
        (words.contains(&"beginnend"), "beginnend"),
        (in_the_centre(sentence), "im Zentrum"),
        (stem("stand") && has(&["im", "zeichen"]), "im Zeichen"),
        (has(&["auf", "dem", "programm"]), "auf dem Programm"),
        (joins(sentence), "schloss sich an"),
        (words.windows(2).any(crowns), "krönender Abschluss"),
        (goes_on, "ging es weiter"),
    ];
    let found = all.into_iter().filter(|(is, _)| *is);
    found.map(|(_, phrase)| phrase)
}

/// Whether something "schloss sich an", but not "an der Küste": the "an" ends its clause.
fn joins(sentence: &str) -> bool {
    const NEXT_CLAUSE: [&str; 4] = ["und", "oder", "aber", "sondern"];
    let words: Vec<(&str, String)> = sentence
        .split_whitespace()
        .map(|word| (word, normalize(word)))
        .collect();
    let verb = words
        .windows(2)
        .position(|two| matches!(two[0].1.as_str(), "schloss" | "schlossen") && two[1].1 == "sich");
    let rest = verb.map_or(&[][..], |at| &words[at + 2..]);
    (0..rest.len()).any(|i| {
        let ends = !rest[i].0.ends_with(char::is_alphanumeric);
        let next = rest.get(i + 1).map(|(_, word)| word.as_str());
        rest[i].1 == "an" && (ends || next.is_none_or(|next| NEXT_CLAUSE.contains(&next)))
    })
}

/// Whether something is "im Zentrum", but not in that of a town.
fn in_the_centre(sentence: &str) -> bool {
    let bare = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        word.to_owned()
    };
    let words: Vec<String> = sentence.split_whitespace().map(bare).collect();
    let mut found = words.windows(2).enumerate().filter(|(_, two)| {
        two[0].eq_ignore_ascii_case("im") && two[1].eq_ignore_ascii_case("zentrum")
    });
    found.any(|(at, _)| {
        let of = words.get(at + 2).map(String::as_str);
        let Some(whose) = words.get(at + 3) else {
            return true;
        };
        let is_town = match of {
            // Only a name has no article.
            Some("von") => whose.starts_with(char::is_uppercase),
            Some("der" | "des") => {
                matches!(whose.as_str(), "Stadt" | "Altstadt") || names::looks_like_one(whose)
            }
            _ => false,
        };
        !is_town
    })
}
