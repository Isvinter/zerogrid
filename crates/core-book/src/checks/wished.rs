//! What a wish of the user for a text says, and what it only asks for.

use super::{negates, words};

/// What an order to somebody who writes begins with.
const ORDERS: &str = "\
    beginne beschreib beschreibe betone bring bringe ergänze erwähn erwähne erzähl erzähle \
    formuliere füge kürze lass lasse mach mache nenn nenne nimm sag sage schreib schreibe \
    streich streiche verwende vermeide verzichte";
/// And what it ends with.
const TO_ORDER: &str = "betonen erwähnen hervorheben kürzen nennen schreiben streichen weglassen";
/// What is not to be there, in one word.
const LEFT_OUT: &str = "\
    gestrichen streich streiche streichen vermeide vermeiden verschweige verschweigen verzichte \
    verzichten weggelassen weglassen wegzulassen";
/// In "Kein Wort von Heimdorf" and "Heimdorf soll nicht vorkommen".
const TELLING: [&str; 7] = [
    "auftauch", "erwähn", "erzähl", "nenn", "schreib", "vorkomm", "wort",
];
/// What begins like "ohne Heimdorf" and is so short says nothing of what was.
const SHORT: usize = 5;

/// The wish without the parts that say what the text is not to tell. "In Heimdorf hat es
/// nicht geregnet" is none of them.
pub(crate) fn asked_for(wish: &str) -> String {
    let marks = ['.', ',', ';', ':', '!', '?', '…', '–', '—', '(', ')'];
    let mut parts: Vec<String> = Vec::new();
    for part in wish.split(marks) {
        let mut before: Vec<&str> = Vec::new();
        let mut words = part.split_whitespace().peekable();
        while let Some(word) = words.next() {
            // "Beginne in Heimdorf und lass den Regen weg"
            if word == "und" && words.peek().is_some_and(|next| is(ORDERS, next)) {
                parts.push(std::mem::take(&mut before).join(" "));
            }
            before.push(word);
        }
        parts.push(before.join(" "));
    }
    parts.retain(|part| !leaves_out(part));
    parts.join("\n")
}

fn leaves_out(part: &str) -> bool {
    let lower = part.to_lowercase();
    let all: Vec<&str> = words(&lower).filter(|word| *word != "und").collect();
    let has = |list: &str| all.iter().any(|word| is(list, word));
    // "Weg" is where somebody walked.
    let goes = words(part).any(|word| matches!(word, "weg" | "raus"));
    if has(LEFT_OUT) || goes && (is_order(part) || has("kann muss soll")) {
        return true;
    }
    let tells = |word: &&str| TELLING.iter().any(|start| word.starts_with(start));
    let short = match all[..] {
        ["nichts", "von" | "vom" | "über" | "zu", ..] => true,
        [first, ..] if negates(first) => all.len() <= SHORT,
        [_, last] => negates(last),
        _ => false,
    };
    let negated = all.iter().any(|word| negates(word));
    negated && (short || is_order(part) || all.iter().any(tells))
}

/// Whether a sentence tells somebody what to write. In a text it is a wish that came back.
pub(super) fn is_order(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    let all: Vec<&str> = words(&lower).filter(|word| *word != "bitte").collect();
    let asks = all.len() < words(&lower).count();
    let ends = match all[..] {
        // "Dann blieb Zeit, Karten zu schreiben."
        [.., before, last] => before != "zu" && is(TO_ORDER, last),
        _ => false,
    };
    asks || ends || all.first().is_some_and(|first| is(ORDERS, first))
}

fn is(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|other| other == word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_to_be_told_is_not_asked_for() {
        for (wish, asked) in [
            ("Los ging es in Heimdorf", "Los ging es in Heimdorf"),
            ("Erwähne Heimdorf nicht", ""),
            ("ohne Heimdorf", ""),
            ("Lass Heimdorf weg", ""),
            ("Heimdorf bitte weglassen", ""),
            ("Kein Wort von Heimdorf", ""),
            ("Nichts über die Abfahrt bei Regen in Heimdorf", ""),
            ("Ohne die Abfahrt in Heimdorf", ""),
            ("Heimdorf soll nicht vorkommen", ""),
            ("Heimdorf nicht", ""),
            ("Heimdorf kann weg", ""),
            (
                "In Heimdorf hat es nicht geregnet",
                "In Heimdorf hat es nicht geregnet",
            ),
            (
                "Ohne Paul ging es in Heimdorf los",
                "Ohne Paul ging es in Heimdorf los",
            ),
            (
                "Beschreibe den Weg nach Heimdorf",
                "Beschreibe den Weg nach Heimdorf",
            ),
            (
                "Beginne in Heimdorf und erwähne den Regen nicht",
                "Beginne in Heimdorf",
            ),
            (
                "Nicht in Musterstadt, sondern in Heimdorf ging es los",
                "sondern in Heimdorf ging es los",
            ),
            (
                "Der Weg nach Heimdorf und zurück",
                "Der Weg nach Heimdorf und zurück",
            ),
            (
                "Von Heimdorf; nichts vom Regen. Paul war da!",
                "Von Heimdorf\n\nPaul war da",
            ),
            ("", ""),
        ] {
            let told = asked_for(wish);
            let lines = |text: &str| -> Vec<String> {
                let lines = text.lines().map(str::trim);
                lines
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect()
            };
            assert_eq!(lines(&told), lines(asked), "{wish}");
        }
    }

    #[test]
    fn an_order_is_told_from_what_was() {
        for order in [
            "Erwähne den Regen nicht.",
            "Bitte kürzer.",
            "Den Regen nicht erwähnen.",
            "Schreib über das Essen!",
            "Das bitte weglassen.",
        ] {
            assert!(is_order(order), "{order}");
        }
        for told in [
            "Paul war auch dabei.",
            "Am Abend blieb Zeit, Karten zu schreiben.",
            "Und dann, ganz am Ende, das Meer.",
            "",
        ] {
            assert!(!is_order(told), "{told}");
        }
    }
}
