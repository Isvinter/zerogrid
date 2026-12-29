//! Names of persons, as they are looked for: from the beginning of a word on, and
//! without the endings that other words may have.

use core_search::index_terms;
use unicode_normalization::UnicodeNormalization;

use super::HYPHENS;

/// All a name is found by: its words, those with a hyphen also as one, and all of it
/// as one.
pub(super) fn terms(name: &str) -> Vec<String> {
    let name: String = name.nfc().collect();
    let mut terms = index_terms(&name);
    if !name.chars().all(char::is_alphanumeric) {
        terms.extend(index_terms(&name.replace(HYPHENS, "")));
        let whole: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
        terms.extend(index_terms(&whole));
    }
    terms
}

#[cfg(test)]
mod tests {
    use crate::describe::{Description, Search, Shows};

    const NOBODY: [&str; 0] = [];

    fn photo(people: u32, words: &[&str]) -> Description {
        Description {
            shows: Shows::Landscape,
            people,
            words: words.iter().map(|word| word.to_string()).collect(),
            sentence: "Ein Bild.".into(),
        }
    }

    /// Whether `text` finds a photo without a description that this person is on.
    fn finds(text: &str, name: &str) -> bool {
        Search::new(text, None).fits_with(None, &[name])
    }

    #[test]
    fn each_word_is_in_the_description_or_in_a_name() {
        let snow = photo(0, &["Schnee"]);
        let fits = |text, names: &[String]| Search::new(text, None).fits_with(Some(&snow), names);
        let both = ["Emma".to_owned(), "Oma".to_owned()];
        for text in [
            "emma schnee",
            "Schnee, Emma",
            "emma",
            "schnee",
            "oma emma schnee",
        ] {
            assert!(fits(text, &both), "{text}");
        }
        assert!(!fits("emma schnee", &both[1..]));
        assert!(!fits("emma schnee", &[]));
        assert!(!fits("emma wald", &both));
        assert!(!fits("opa schnee", &both));
    }

    #[test]
    fn a_name_is_found_from_its_beginning_on_as_it_is_typed() {
        for text in ["e", "emm", "Emma", "EMMA"] {
            assert!(finds(text, "Emma"), "{text}");
        }
        // Neither its end nor a plural.
        for text in ["mma", "ma", "emmas", "emmae", "emmen"] {
            assert!(!finds(text, "Emma"), "{text}");
        }
        assert!(!finds("oman", "Oma"));
    }

    #[test]
    fn umlauts_and_accents_do_not_matter() {
        for text in ["jörg", "JÖRG", "jorg", "joerg", "jo\u{308}rg", "jör"] {
            assert!(finds(text, "Jörg"), "{text}");
            assert!(finds(text, "Jo\u{308}rg"), "{text}");
        }
        for text in ["rene", "René", "rene\u{301}"] {
            assert!(finds(text, "René"), "{text}");
        }
        assert!(finds("weiss", "Weiß"));
        assert!(finds("bär", "Baerbel"));
    }

    #[test]
    fn a_name_of_several_words_is_found_by_each_and_as_a_whole() {
        for name in ["Anna-Lena", "Anna Lena", "Anna\u{2011}Lena"] {
            for text in [
                "anna",
                "lena",
                "len",
                "anna-lena",
                "Anna Lena",
                "lena anna",
                "annalena",
                "annal",
            ] {
                assert!(finds(text, name), "{text} {name}");
            }
            assert!(!finds("nalena", name));
            assert!(!finds("anna lene", name));
        }
        assert!(finds("annalena", "Oma Anna-Lena"));
        assert!(finds("dangelo", "D'Angelo"));
        assert!(finds("müllerbär", "Müller-Bär"));
        assert!(finds("muellerbaer", "Müller-Bär"));
        // Each word may be of another person.
        let search = Search::new("emma oma", None);
        assert!(search.fits_with(None, &["Oma", "Emma"]));
        assert!(!search.fits_with(None, &["Oma"]));
    }

    #[test]
    fn without_a_description_only_names_are_found() {
        for (text, fits) in [("emma", true), ("emma schnee", false), ("schnee", false)] {
            let search = Search::new(text, None);
            assert_eq!(search.fits_with(None, &["Emma"]), fits, "{text}");
            assert!(!search.fits_with(None, &NOBODY), "{text}");
        }
        // Nothing is asked for.
        assert!(Search::new(" … ", None).fits_with(None, &NOBODY));
    }

    #[test]
    fn whoever_has_a_name_is_one_of_the_people_but_not_what_a_photo_shows() {
        let empty = photo(0, &["Berg"]);
        for text in ["leute", "Personen", "mensch", "emma leute"] {
            let search = Search::new(text, None);
            for photo in [None, Some(&empty)] {
                assert!(search.fits_with(photo, &["Emma"]), "{text}");
                assert!(!search.fits_with(photo, &NOBODY), "{text}");
            }
        }
        for text in ["", "emma", "leute"] {
            let search = Search::new(text, Some(Shows::People));
            assert!(!search.fits_with(None, &["Emma"]), "{text}");
            assert!(!search.fits_with(Some(&empty), &["Emma"]), "{text}");
            assert!(search.fits_with(Some(&photo(1, &[])), &["Emma"]), "{text}");
        }
        assert!(Search::new("emma", Some(Shows::Landscape)).fits_with(Some(&empty), &["Emma"]));
    }
}
