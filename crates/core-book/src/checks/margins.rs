//! The dates and the ways a text names. They stand in the margin beside it already.

use time::Month;

use super::{numbers, words};
use crate::texts::month_name;

/// Each date and each way in a text, one way for all to write it: "4.8." and "80 km". A way
/// without a number has the word before it: "viele km".
pub(super) fn margins(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let all: Vec<&str> = text.split_whitespace().collect();
    let days = all.windows(2).filter_map(|two| day(two[0], two[1]));
    let dates = all.iter().filter_map(|word| date(word));
    let far = |at: &usize| words(all[*at]).any(is_far);
    let ways = (0..all.len()).filter(far).map(|at| way(&all, at));
    days.chain(dates).chain(ways).collect()
}

/// The same of a text of the user, who also writes "80km".
pub(super) fn margins_typed(text: &str) -> Vec<String> {
    let mut apart = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        apart.push(c);
        if c.is_ascii_digit() && chars.peek().is_some_and(|next| matches!(next, 'k' | 'K')) {
            apart.push(' ');
        }
    }
    margins(&apart)
}

/// Whether a word in lower case is a measure of a way.
pub(super) fn is_far(word: &str) -> bool {
    word == "km" || word.starts_with("kilometer")
}

/// "4. August"
fn day(number: &str, month: &str) -> Option<String> {
    let number = number.trim_start_matches(|c: char| !c.is_alphanumeric());
    if !digit(number) || !number.ends_with('.') {
        return None;
    }
    let month = month.trim_matches(|c: char| !c.is_alphanumeric());
    let mut months = (1..=12).filter_map(|n| Some((n, Month::try_from(n).ok()?)));
    let (month, _) = months.find(|(_, name)| month_name(*name).to_lowercase() == month)?;
    Some(key(number.trim_end_matches('.'), &month.to_string()))
}

/// "28.6." and "28.06.2030", but not "2.104".
fn date(word: &str) -> Option<String> {
    let word = word.trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
    let parts: Vec<&str> = word.split('.').collect();
    let short = |part: &&str| matches!(part.len(), 1 | 2) && digit(part);
    (parts.len() == 3 && parts[..2].iter().all(short)).then(|| key(parts[0], parts[1]))
}

fn key(day: &str, month: &str) -> String {
    let bare = |number: &str| number.trim_start_matches('0').to_owned();
    format!("{}.{}.", bare(day), bare(month))
}

/// The way whose measure is the word at this place: "80 km", "1 000 Kilometer", "Kilometer
/// 80", "viele Kilometer".
fn way(all: &[&str], at: usize) -> String {
    let counts = |word: &&&str| !numbers(word).is_empty();
    let before: Vec<&str> = all[..at].iter().rev().take_while(counts).copied().collect();
    let before: Vec<&str> = before.into_iter().rev().collect();
    let behind = all.get(at + 1).filter(counts).copied();
    let told = [&before.join(" "), all[at], behind.unwrap_or_default()];
    let number = told
        .iter()
        .find_map(|part| numbers(part).into_iter().next());
    let word = || at.checked_sub(1).map(|before| all[before].to_owned());
    let speed = if words(all[at]).any(|word| word == "h") {
        "/h"
    } else {
        ""
    };
    format!("{} km{speed}", number.or_else(word).unwrap_or_default())
}

fn digit(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_and_a_way_are_one_however_they_are_written() {
        for (text, all) in [
            ("Am 4. August und am (28.06.2030)", &["4.8.", "28.6."][..]),
            ("am 04.08. früh", &["4.8."]),
            ("im August, am 4. Tag, auf 2.104 m", &[]),
            ("nach 80 km und 80 Kilometern", &["80 km", "80 km"]),
            ("nach achtzig Kilometern", &["80 km"]),
            ("nach 1 000 km", &["1000 km"]),
            ("nach 12,5 km", &["12,5 km"]),
            ("bei Kilometer 80", &["80 km"]),
            ("viele Kilometer", &["viele km"]),
            ("Kilometer um Kilometer", &[" km", "um km"]),
            ("mit 30 km/h", &["30 km/h"]),
            ("80km", &[]),
        ] {
            assert_eq!(margins(text), all, "{text}");
        }
        assert_eq!(margins_typed("80km, 80Km"), ["80 km", "80 km"]);
    }
}
