//! Phrases that stand in every text of a model. They are dull but not wrong, so they
//! are reasons to ask once more, and none to print nothing.

use core_search::normalize;

use super::split;

/// So many words before "ging es weiter" still belong to the beginning of a sentence, as
/// in "Zwei Tage später ging es weiter".
const OPENING: usize = 3;

/// What the writer is told about the worn phrases of a text.
pub(crate) fn worn(text: &str) -> Option<String> {
    let mut found: Vec<&str> = Vec::new();
    for sentence in split(text) {
        for phrase in phrases(&normalize(&sentence)) {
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

/// Those of a normalized sentence, as the writer is told.
fn phrases(sentence: &str) -> impl Iterator<Item = &'static str> {
    let words: Vec<&str> = sentence.split(' ').collect();
    let at = |phrase: &[&str]| words.windows(phrase.len()).position(|part| part == phrase);
    let has = |phrase: &[&str]| at(phrase).is_some();
    let stem = |stem: &str| words.iter().any(|word| word.starts_with(stem));
    let joins = |verb: &str| {
        let rest = at(&[verb, "sich"]).map(|at| &words[at + 2..]);
        rest.is_some_and(|rest| rest.contains(&"an"))
    };
    let crowns = |two: &[&str]| two[0].starts_with("kronend") && two[1].starts_with("abschluss");
    let goes_on = at(&["ging", "es", "weiter"]).is_some_and(|at| at <= OPENING)
        || words.starts_with(&["weiter", "ging", "es"]);
    let all = [
        (stem("beginnend"), "beginnend"),
        (has(&["im", "zentrum"]), "im Zentrum"),
        (stem("stand") && has(&["im", "zeichen"]), "im Zeichen"),
        (has(&["auf", "dem", "programm"]), "auf dem Programm"),
        (joins("schloss") || joins("schlossen"), "schloss sich an"),
        (words.windows(2).any(crowns), "krönender Abschluss"),
        (goes_on, "ging es weiter"),
    ];
    all.into_iter()
        .filter(|(is, _)| *is)
        .map(|(_, phrase)| phrase)
}
