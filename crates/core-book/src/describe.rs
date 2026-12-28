//! What a model says of a photo once, so that words find it later.

use std::str::FromStr;

use core_search::{index_terms, normalize};
use unicode_normalization::UnicodeNormalization;

use crate::model::ModelError;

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

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Description {
    pub shows: Shows,
    /// How many can be seen clearly.
    pub people: u32,
    /// The most important first.
    pub words: Vec<String>,
    pub sentence: String,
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
        let word = clean(word);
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

/// What somebody looks for, folded once for any number of descriptions.
#[derive(Debug, Clone)]
pub struct Search {
    shows: Option<Shows>,
    words: Vec<Wanted>,
}

/// The forms of one word that is looked for.
#[derive(Debug, Clone)]
struct Wanted(Vec<Form>);

#[derive(Debug, Clone)]
struct Form {
    text: String,
    chars: usize,
}

impl Search {
    /// A `text` without letters and digits fits all.
    pub fn new(text: &str, shows: Option<Shows>) -> Search {
        let form = |text: String| Form {
            chars: text.chars().count(),
            text,
        };
        let text: String = text.nfc().collect();
        let words = text
            .split(|c: char| !c.is_alphanumeric())
            .map(|word| Wanted(index_terms(word).into_iter().map(form).collect()))
            .filter(|word| !word.0.is_empty())
            .collect();
        Search { shows, words }
    }

    /// Whether the description has all the words and shows what is asked for;
    /// people count wherever they can be seen clearly.
    pub fn fits(&self, description: &Description) -> bool {
        let shown = match self.shows {
            None => true,
            Some(Shows::People) if description.people > 0 => true,
            Some(shows) => shows == description.shows,
        };
        shown && (self.words.is_empty() || self.finds(description))
    }

    fn finds(&self, description: &Description) -> bool {
        // "Sonstiges" says nothing of a photo.
        let kind = (description.shows != Shows::Other).then(|| description.shows.german());
        let words = description.words.iter().map(String::as_str);
        // A sentence has many short words that begin longer ones by chance.
        let sentence = [(description.sentence.as_str(), 4)];
        let sources = words.chain(kind).map(|word| (word, 3)).chain(sentence);

        let mut open: Vec<&Wanted> = self.words.iter().collect();
        for (source, stem_chars) in sources {
            let terms = index_terms(source);
            open.retain(|wanted| !terms.iter().any(|term| wanted.fits(term, stem_chars)));
            if open.is_empty() {
                return true;
            }
        }
        false
    }
}

impl Wanted {
    /// `stem_chars`: from how many characters `term` may be the word that is
    /// looked for without its ending.
    fn fits(&self, term: &str, stem_chars: usize) -> bool {
        self.0.iter().any(|form| {
            let text = form.text.as_str();
            term.starts_with(text)
                || (form.chars >= 3 && term.ends_with(text))
                || (text.starts_with(term) && {
                    let chars = term.chars().count();
                    chars >= stem_chars && form.chars <= chars + 2
                })
        })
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

    /// Whether `text` finds a photo with this one word.
    fn finds(text: &str, word: &str) -> bool {
        Search::new(text, None).fits(&described(Shows::Other, &[word], ""))
    }

    /// Whether `text` finds a photo by its sentence.
    fn finds_in(text: &str, sentence: &str) -> bool {
        Search::new(text, None).fits(&described(Shows::Other, &[], sentence))
    }

    #[test]
    fn a_word_is_found_by_its_start_and_its_end_but_not_by_its_middle() {
        for word in ["Berg", "Bergbahn", "Eisberg"] {
            assert!(finds("berg", word), "{word}");
            assert!(finds("BERG", word), "{word}");
        }
        assert!(finds("see", "Bergsee"));
        assert!(!finds("see", "Schnee"));
        assert!(!finds("see", "Museen"));
        assert!(finds("be", "Berg"));
        // Two letters end too many words.
        assert!(!finds("rg", "Berg"));
    }

    #[test]
    fn umlauts_and_simple_plurals_do_not_matter() {
        for (text, word) in [
            ("Kühe", "Kuh"),
            ("Kuh", "Kühe"),
            ("Blumen", "Blume"),
            ("Blume", "Blumen"),
            ("huette", "Hütte"),
            ("Hütten", "Hütte"),
            ("hutte", "Hütte"),
            ("Hu\u{308}tte", "Huette"),
            ("Häuser", "Haus"),
            ("strasse", "Straße"),
        ] {
            assert!(finds(text, word), "{text} {word}");
        }
        assert!(!finds("Blumenwiese", "Blume"));
    }

    #[test]
    fn a_short_word_is_not_the_stem_of_a_longer_one() {
        assert!(!finds("Inn", "in"));
        assert!(finds("Seen", "See"));
        assert!(!finds_in("Inn", "Ein Boot liegt in einem Hafen."));
        assert!(!finds_in("dient", "Die Kapelle"));
        assert!(finds_in("Boote", "Ein Boot liegt in einem Hafen."));
        assert!(finds_in("hafen", "Ein Boot liegt in einem Hafen."));
    }

    #[test]
    fn all_words_must_be_found_wherever_they_are() {
        let photo = described(Shows::Landscape, &["Berg"], "Ein Gipfel liegt im Schnee.");
        let fits = |text| Search::new(text, None).fits(&photo);
        assert!(fits("berg schnee"));
        assert!(fits("schnee, berg"));
        assert!(fits("Berg-Schnee"));
        assert!(!fits("berg wald"));
        // One word may answer for two.
        assert!(finds("berg bahn", "Bergbahn"));
    }

    #[test]
    fn the_kind_is_found_by_its_name() {
        let fits = |text, shows| Search::new(text, None).fits(&described(shows, &["Holz"], "x"));
        for shows in Shows::ALL {
            let found = fits(shows.german(), shows);
            assert_eq!(found, shows != Shows::Other, "{shows:?}");
        }
        assert!(fits("bauwerke holz", Shows::Building));
        assert!(!fits("bauwerk", Shows::Lodging));
    }

    #[test]
    fn without_words_everything_fits() {
        let photo = described(Shows::Detail, &["Schild"], "Ein Schild.");
        for text in ["", "  ", "…", "?! –"] {
            assert!(Search::new(text, None).fits(&photo), "{text}");
            assert!(Search::new(text, Some(Shows::Detail)).fits(&photo));
            assert!(!Search::new(text, Some(Shows::Other)).fits(&photo));
        }
    }

    #[test]
    fn people_are_found_on_any_photo_that_shows_some() {
        let mut photo = described(Shows::Landscape, &["Berg"], "Ein Berg.");
        let people = Search::new("berg", Some(Shows::People));
        assert!(!people.fits(&photo));
        photo.people = 1;
        assert!(people.fits(&photo));
        assert!(!Search::new("wald", Some(Shows::People)).fits(&photo));
        assert!(!Search::new("", Some(Shows::Detail)).fits(&photo));
        photo = described(Shows::People, &["Rücken"], "Jemand.");
        assert!(Search::new("", Some(Shows::People)).fits(&photo));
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
    fn each_kind_is_read_by_its_stored_name() {
        for shows in Shows::ALL {
            assert_eq!(shows.as_str().parse(), Ok(shows));
        }
        assert_eq!("Landschaft".parse::<Shows>(), Err(UnknownShows));
    }
}
