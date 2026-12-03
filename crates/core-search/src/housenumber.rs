//! Recognising a house number in search input and finding the closest one.

/// Longest piece that still counts as a house number.
const MAX_NUMBER_LEN: usize = 8;

/// Search input split into the street and town words and the house number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberQuery {
    /// The input without the number, words joined by one space.
    pub rest: String,
    /// The words of `rest` before the number: the street or place, whole.
    pub before: String,
    /// The words of `rest` after the number: usually the town, maybe typed
    /// only in part.
    pub after: String,
    /// The number as the user typed it, for display.
    pub shown: String,
    /// The number in normal form, see [`number_key`].
    pub key: String,
}

/// `text` without its postcodes, see [`split_house_number`]; unchanged when
/// it has none.
#[must_use]
pub fn without_postcodes(text: &str) -> String {
    let (pieces, dropped) = kept_pieces(text);
    if dropped {
        pieces.join(" ")
    } else {
        text.to_string()
    }
}

/// The pieces of `text`, separated by spaces and commas, without postcodes,
/// and whether any were dropped. Five or more digits are never a house
/// number, nor do they count as another number; four digits are a postcode
/// when there is another number.
fn kept_pieces(text: &str) -> (Vec<&str>, bool) {
    let pieces: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .collect();
    let numbers = pieces
        .iter()
        .filter(|p| is_number(p) && !is_long_postcode(p))
        .count();
    let kept: Vec<&str> = pieces
        .iter()
        .copied()
        .filter(|p| {
            let four_digits = p.len() == 4 && p.chars().all(|c| c.is_ascii_digit());
            !(is_long_postcode(p) || (four_digits && numbers > 1))
        })
        .collect();
    let dropped = kept.len() < pieces.len();
    (kept, dropped)
}

/// Splits `text` into a house number and the remaining words.
///
/// Pieces are separated by spaces and commas; postcodes are left out (see
/// [`without_postcodes`]). A piece is a number when it starts with an ASCII
/// digit and has at most eight characters; a single letter right after it
/// belongs to it. Returns `None` unless there is exactly one number and
/// something besides it.
#[must_use]
pub fn split_house_number(text: &str) -> Option<NumberQuery> {
    let (pieces, _) = kept_pieces(text);
    let mut before: Vec<&str> = Vec::new();
    let mut after: Vec<&str> = Vec::new();
    let mut number: Option<String> = None;
    let mut i = 0;
    while i < pieces.len() {
        let piece = pieces[i];
        i += 1;
        if !is_number(piece) {
            if number.is_some() {
                after.push(piece);
            } else {
                before.push(piece);
            }
            continue;
        }
        if number.is_some() {
            return None;
        }
        let mut shown = piece.to_string();
        if let Some(next) = pieces.get(i)
            && is_single_letter(next)
        {
            shown.push_str(next);
            i += 1;
        }
        number = Some(shown);
    }
    let shown = number?;
    if before.is_empty() && after.is_empty() {
        return None;
    }
    let rest = before.iter().chain(&after).copied().collect::<Vec<_>>();
    Some(NumberQuery {
        rest: rest.join(" "),
        before: before.join(" "),
        after: after.join(" "),
        key: number_key(&shown),
        shown,
    })
}

/// Five or more digits and nothing else.
fn is_long_postcode(piece: &str) -> bool {
    piece.len() >= 5 && piece.chars().all(|c| c.is_ascii_digit())
}

fn is_number(piece: &str) -> bool {
    piece.starts_with(|c: char| c.is_ascii_digit()) && piece.chars().count() <= MAX_NUMBER_LEN
}

fn is_single_letter(piece: &str) -> bool {
    let mut chars = piece.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if c.is_alphabetic())
}

/// The normal form of a house number: lower case, no whitespace; `/` and `-`
/// stay.
#[must_use]
pub fn number_key(number: &str) -> String {
    number
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Splits a key into its leading digits and the suffix after them.
fn split_key(key: &str) -> (Option<u32>, &str) {
    let end = key.find(|c: char| !c.is_ascii_digit()).unwrap_or(key.len());
    (key[..end].parse().ok(), &key[end..])
}

/// Position of the first letter of a suffix in the alphabet, 0 without one.
fn letter_rank(suffix: &str) -> u32 {
    suffix.chars().find(|c| c.is_alphabetic()).map_or(0, |c| {
        c.to_lowercase()
            .next()
            .map_or(0, |l| (l as u32).saturating_sub(u32::from('a') - 1))
    })
}

/// Picks the key closest to `asked`.
///
/// Order: smallest difference of the numbers, then the smaller number, then
/// the closer first letter of the suffix, then the key itself. Keys without a
/// number come after all others, and an `asked` without a number is read as 0.
pub(crate) fn nearest_number<'a>(
    asked: &str,
    keys: impl Iterator<Item = &'a str>,
) -> Option<&'a str> {
    let (asked_n, asked_suffix) = split_key(asked);
    let asked_n = asked_n.unwrap_or(0);
    let asked_rank = letter_rank(asked_suffix);
    keys.min_by_key(|key| {
        let (n, suffix) = split_key(key);
        match n {
            Some(n) => (
                false,
                n.abs_diff(asked_n),
                n,
                letter_rank(suffix).abs_diff(asked_rank),
                *key,
            ),
            None => (true, 0, 0, 0, *key),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_number_after_street() {
        let q = split_house_number("Marktstraße 12 Bad Tölz").unwrap();
        assert_eq!(
            (q.rest.as_str(), q.shown.as_str(), q.key.as_str()),
            ("Marktstraße Bad Tölz", "12", "12")
        );
        assert_eq!(
            (q.before.as_str(), q.after.as_str()),
            ("Marktstraße", "Bad Tölz")
        );
    }

    #[test]
    fn letter_after_space_belongs_to_number() {
        let q = split_house_number("Marktstraße 12 a").unwrap();
        assert_eq!((q.rest.as_str(), q.key.as_str()), ("Marktstraße", "12a"));
    }

    #[test]
    fn slash_and_dash_stay_one_number() {
        assert_eq!(split_house_number("Hauptstr. 12/1").unwrap().key, "12/1");
        assert_eq!(
            split_house_number("Hauptstr. 12-14, Lenggries")
                .unwrap()
                .rest,
            "Hauptstr. Lenggries"
        );
    }

    #[test]
    fn town_first_works() {
        let q = split_house_number("Bad Tölz Marktstraße 12a").unwrap();
        assert_eq!(q.rest, "Bad Tölz Marktstraße");
        assert_eq!(
            (q.before.as_str(), q.after.as_str()),
            ("Bad Tölz Marktstraße", "")
        );
    }

    #[test]
    fn no_address_search_without_rest_or_with_two_numbers() {
        assert!(split_house_number("12").is_none());
        assert!(split_house_number("Hauptstraße 12 14").is_none());
        assert!(split_house_number("Hauptstraße").is_none());
    }

    #[test]
    fn postcode_beside_a_number_is_dropped() {
        let q = split_house_number("Marktstraße 12, 83646 Bad Tölz").unwrap();
        assert_eq!(
            (q.key.as_str(), q.rest.as_str()),
            ("12", "Marktstraße Bad Tölz")
        );
        let q = split_house_number("6020 Innsbruck Maria-Theresien-Straße 18").unwrap();
        assert_eq!(
            (q.key.as_str(), q.rest.as_str()),
            ("18", "Innsbruck Maria-Theresien-Straße")
        );
    }

    #[test]
    fn five_digits_are_never_a_house_number() {
        assert!(split_house_number("83646 Bad Tölz").is_none());
        assert_eq!(without_postcodes("83646 Bad Tölz"), "Bad Tölz");
        assert_eq!(
            without_postcodes("Marktstraße 12, 6020 Innsbruck"),
            "Marktstraße 12 Innsbruck"
        );
        // A four-digit number alone may be a house number; text without a
        // postcode stays as it was.
        assert_eq!(split_house_number("Hauptstraße 1234").unwrap().key, "1234");
        assert_eq!(without_postcodes("Calle 5, Lima"), "Calle 5, Lima");
    }

    #[test]
    fn peru_four_digit_number_with_five_digit_postcode() {
        let q = split_house_number("Av. Arequipa 1234, Lima 15046").unwrap();
        assert_eq!(
            (q.key.as_str(), q.rest.as_str()),
            ("1234", "Av. Arequipa Lima")
        );
    }

    #[test]
    fn postcode_alone_is_no_house_number() {
        assert!(split_house_number("83646").is_none());
    }

    #[test]
    fn letter_rank_survives_upper_case_and_foreign_letters() {
        assert_eq!(letter_rank("A"), 1);
        assert_eq!(letter_rank("c"), 3);
        assert_eq!(letter_rank("Ä"), letter_rank("ä"));
        assert_eq!(letter_rank(""), 0);
    }

    #[test]
    fn key_folds_case_and_space() {
        assert_eq!(number_key("12 A"), "12a");
    }

    #[test]
    fn nearest_prefers_closest_then_smaller_then_letter() {
        let keys = ["8", "10", "14", "12a", "12c"];
        // 10 and 12a are equally far: the smaller number wins.
        assert_eq!(nearest_number("11", keys.iter().copied()), Some("10"));
        // Same number, letters a and c equally far from b: the earlier one.
        assert_eq!(nearest_number("12b", keys.iter().copied()), Some("12a"));
        assert_eq!(nearest_number("12", keys.iter().copied()), Some("12a"));
        // Without a number any key will do, but not None.
        assert_eq!(nearest_number("x", ["3"].iter().copied()), Some("3"));
        assert_eq!(nearest_number("5", std::iter::empty()), None);
    }
}
