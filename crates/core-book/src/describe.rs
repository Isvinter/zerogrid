//! What a model says of a photo once, so that words find it later.

use std::fmt;
use std::str::FromStr;

use core_search::normalize;
use unicode_normalization::UnicodeNormalization;

use crate::model::ModelError;

mod private;
mod search;

pub use private::is_no_photo;
pub(crate) use private::{fits, folded, tell_of_no_photo};
pub use search::Search;

/// Goes up when descriptions of before are no longer good enough.
pub const DESCRIBE_VERSION: u32 = 1;

const MAX_WORDS: usize = 8;
const WORD_CHARS: usize = 40;
const SENTENCE_CHARS: usize = 160;
/// More are a crowd, and nobody has counted them.
const MAX_PEOPLE: u32 = 99;
const ARTICLES: [&str; 11] = [
    "der", "die", "das", "den", "dem", "des", "ein", "eine", "einen", "einem", "einer",
];

/// What a photo shows most of all. Finer than [`crate::Kind`], which chooses the
/// photos of a book.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shows {
    Landscape,
    People,
    Lodging,
    Building,
    Detail,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no known kind of photo")]
pub struct UnknownShows;

impl Shows {
    pub const ALL: [Shows; 6] = [
        Shows::Landscape,
        Shows::People,
        Shows::Lodging,
        Shows::Building,
        Shows::Detail,
        Shows::Other,
    ];

    /// The name it is stored by.
    pub fn as_str(self) -> &'static str {
        match self {
            Shows::Landscape => "landscape",
            Shows::People => "people",
            Shows::Lodging => "lodging",
            Shows::Building => "building",
            Shows::Detail => "detail",
            Shows::Other => "other",
        }
    }

    /// The name the user and the model know it by.
    pub fn german(self) -> &'static str {
        match self {
            Shows::Landscape => "Landschaft",
            Shows::People => "Menschen",
            Shows::Lodging => "Unterkunft",
            Shows::Building => "Bauwerk",
            Shows::Detail => "Detail",
            Shows::Other => "Sonstiges",
        }
    }
}

impl FromStr for Shows {
    type Err = UnknownShows;

    fn from_str(name: &str) -> Result<Shows, UnknownShows> {
        let mut all = Shows::ALL.into_iter();
        all.find(|s| s.as_str() == name).ok_or(UnknownShows)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Description {
    pub shows: Shows,
    /// How many can be seen clearly.
    pub people: u32,
    /// The most important first.
    pub words: Vec<String>,
    pub sentence: String,
}

/// Without what it says of a photo, which is private.
impl fmt::Debug for Description {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Description")
            .field("shows", &self.shows)
            .field("people", &self.people)
            .field("words", &self.words.len())
            .field("sentence_chars", &self.sentence.chars().count())
            .finish()
    }
}

/// Says what a photo shows, in words to find it by.
pub trait Describer {
    fn describe(&self, jpeg: &[u8]) -> Result<Description, ModelError>;
    /// The name of the model.
    fn model(&self) -> &str;
}

/// Trims, drops empty and double words, keeps to the limits; `None` without a
/// word or sentence.
pub fn tidy_description(raw: Description) -> Option<Description> {
    let mut words: Vec<String> = Vec::new();
    let mut known: Vec<String> = Vec::new();
    // Some models put the whole list into one word.
    for word in raw.words.iter().flat_map(|w| w.split([',', ';'])) {
        // One bracket alone at an end would look odd, so none stays.
        let word = clean(&word.replace(['(', ')', '[', ']', '{', '}'], " "));
        let word = bare(&word);
        let folded = normalize(word);
        if folded.is_empty() || word.chars().count() > WORD_CHARS || known.contains(&folded) {
            continue;
        }
        words.push(word.to_owned());
        known.push(folded);
        if words.len() == MAX_WORDS {
            break;
        }
    }
    let sentence = shortened(clean(&raw.sentence));
    if words.is_empty() || normalize(&sentence).is_empty() {
        return None;
    }
    Some(Description {
        shows: raw.shows,
        people: raw.people.min(MAX_PEOPLE),
        words,
        sentence,
    })
}

/// In one line, with umlauts as one character each.
fn clean(text: &str) -> String {
    let text: String = text
        .nfc()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Without the marks around a word and its articles.
fn bare(mut word: &str) -> &str {
    loop {
        word = word.trim_matches(|c: char| c.is_whitespace() || ".:!?\"'„“”‚‘’»«*-–".contains(c));
        match word.split_once(' ') {
            Some((first, rest)) if ARTICLES.contains(&first.to_lowercase().as_str()) => word = rest,
            _ => return word,
        }
    }
}

fn shortened(sentence: String) -> String {
    if sentence.chars().count() <= SENTENCE_CHARS {
        return sentence;
    }
    // Room for the blank and the dots.
    let start: String = sentence.chars().take(SENTENCE_CHARS - 1).collect();
    match start.rsplit_once(' ') {
        Some((whole, _)) => format!("{whole} …"),
        None => format!("{start}…"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(shows: Shows, words: &[&str], sentence: &str) -> Description {
        Description {
            shows,
            people: 0,
            words: words.iter().map(|w| w.to_string()).collect(),
            sentence: sentence.into(),
        }
    }

    fn tidied(words: &[&str]) -> Vec<String> {
        let tidy = tidy_description(described(Shows::Other, words, "Ein Satz."));
        tidy.map(|d| d.words).unwrap_or_default()
    }

    #[test]
    fn words_lose_what_is_no_use() {
        assert_eq!(
            tidied(&[
                " der  Berg ",
                "Berg",
                "BERG",
                "",
                "–",
                "„Hütte“.",
                "eine Kuh"
            ]),
            ["Berg", "Hütte", "Kuh"]
        );
        assert_eq!(tidied(&["Himmel, Wiese; Weg"]), ["Himmel", "Wiese", "Weg"]);
        assert_eq!(
            tidied(&["Dermatologe", "E-Bike"]),
            ["Dermatologe", "E-Bike"]
        );
        assert_eq!(
            tidied(&["(Berg)", "[Hütte]", "Café (innen)", "( )"]),
            ["Berg", "Hütte", "Café innen"]
        );
        let long = "a".repeat(41);
        assert_eq!(tidied(&[&long, "Fels"]), ["Fels"]);
        assert_eq!(tidied(&[&"ä".repeat(40)]).len(), 1);
        let many = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
        assert_eq!(tidied(&many), many[..8]);
    }

    #[test]
    fn a_long_sentence_is_cut_after_a_word_and_a_crowd_is_not_counted() {
        let mut raw = described(Shows::People, &["Fest"], &"Viele Menschen ".repeat(20));
        raw.people = u32::MAX;
        let tidy = tidy_description(raw).unwrap();
        assert!(tidy.sentence.chars().count() <= 160);
        assert!(tidy.sentence.ends_with("Menschen …") || tidy.sentence.ends_with("Viele …"));
        assert_eq!(tidy.people, 99);
        // Once is enough.
        assert_eq!(tidy_description(tidy.clone()), Some(tidy));
        let endless = described(Shows::Other, &["Fest"], &"ä".repeat(500));
        let tidy = tidy_description(endless).unwrap();
        assert_eq!(tidy.sentence.chars().count(), 160);
        let broken = described(Shows::Other, &["Fest"], " Ein\nFest \u{0} im Tal. ");
        assert_eq!(
            tidy_description(broken).unwrap().sentence,
            "Ein Fest im Tal."
        );
    }

    #[test]
    fn without_a_word_or_a_sentence_there_is_no_description() {
        assert!(tidy_description(described(Shows::Other, &[], "Ein Satz.")).is_none());
        assert!(tidy_description(described(Shows::Other, &["–"], "Ein Satz.")).is_none());
        assert!(tidy_description(described(Shows::Other, &["Berg"], " … ")).is_none());
    }

    #[test]
    fn what_is_printed_has_no_words() {
        let told = format!("{:?}", described(Shows::Other, &["Fels"], "Ein Baum."));
        assert!(!told.contains("Fels") && !told.contains("Baum"), "{told}");
        assert!(told.contains("Other"), "{told}");
    }

    #[test]
    fn each_kind_is_read_by_its_stored_name() {
        for shows in Shows::ALL {
            assert_eq!(shows.as_str().parse(), Ok(shows));
        }
        assert_eq!("Landschaft".parse::<Shows>(), Err(UnknownShows));
    }
}
