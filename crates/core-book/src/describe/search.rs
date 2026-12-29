mod names;

use core_search::index_terms;
use unicode_normalization::UnicodeNormalization;

use self::names::Name;
use super::{Description, Shows};

/// Taken from the end of a word that is looked for, to find "Berghütte" by
/// "Hütten". Not "s": "Fels" would find "Apfel", and "Haus" "Modeschau".
const PLURALS: [&str; 3] = ["n", "en", "e"];
/// Only after an umlaut, as in "Räder": "Anker" would find "Schrank".
const PLURAL_WITH_UMLAUT: &str = "er";
/// With fewer letters before it, an end is one by chance: "Eiche" in "Teich".
const FIRST_PART_CHARS: usize = 3;

/// What a word that is looked for may have more than a word of a photo:
/// "Hüte" finds "Hut", "Hütte" does not.
const ENDINGS: [&str; 7] = ["e", "n", "en", "er", "s", "es", "se"];

const HYPHENS: [char; 2] = ['-', '\u{2011}'];

/// What somebody looks for, folded once for any number of descriptions.
/// Without `Debug`: the words are private.
#[derive(Clone)]
pub struct Search {
    shows: Option<Shows>,
    words: Vec<Wanted>,
}

/// One word that is looked for.
#[derive(Clone)]
struct Wanted {
    forms: Vec<Form>,
    /// It means anybody on a photo.
    people: bool,
}

#[derive(Clone)]
struct Form {
    text: String,
    chars: usize,
    /// Without the endings of a plural.
    singulars: Vec<String>,
}

/// Where a term of a description comes from.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    Keyword,
    Kind,
    Sentence,
}

impl Search {
    /// A `text` without letters and digits fits all.
    pub fn new(text: &str, shows: Option<Shows>) -> Search {
        let text: String = text.nfc().collect();
        let words = text
            .split(|c: char| !c.is_alphanumeric())
            .map(Wanted::new)
            .filter(|word| !word.forms.is_empty())
            .collect();
        Search { shows, words }
    }

    /// Whether any word is looked for: only these can be names.
    pub fn has_words(&self) -> bool {
        !self.words.is_empty()
    }

    /// Whether nothing is asked for, so that every description fits.
    pub fn takes_all(&self) -> bool {
        self.shows.is_none() && self.words.is_empty()
    }

    /// Whether the description has all the words and shows what is asked for;
    /// people count wherever they can be seen clearly.
    pub fn fits(&self, description: &Description) -> bool {
        self.fits_with(Some(description), &[] as &[&str])
    }

    /// As [`Search::fits`], for a photo with these persons on it: each word may also
    /// be the beginning of a name, or mean anybody. What a photo shows is said by its
    /// description alone, so without one only words can fit.
    pub fn fits_with(&self, description: Option<&Description>, names: &[impl AsRef<str>]) -> bool {
        let shown = match (self.shows, description) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(Shows::People), Some(description)) => has_people(description),
            (Some(shows), Some(description)) => shows == description.shows,
        };
        if !shown {
            return false;
        }
        let mut open: Vec<&Wanted> = self.words.iter().collect();
        if !names.is_empty() {
            open.retain(|wanted| !wanted.people);
        }
        for name in names {
            if open.is_empty() {
                break;
            }
            let name = Name::new(name.as_ref());
            open.retain(|wanted| !wanted.is_in(&name));
        }
        open.is_empty() || description.is_some_and(|description| finds(description, open))
    }
}

/// Whether the description has all these words.
fn finds(description: &Description, mut open: Vec<&Wanted>) -> bool {
    // "Sonstiges" says nothing of a photo.
    let kind = (description.shows != Shows::Other).then(|| description.shows.german());
    let words = description
        .words
        .iter()
        .map(|word| (&**word, Source::Keyword));
    let kind = kind.map(|name| (name, Source::Kind));
    let sentence = [(&*description.sentence, Source::Sentence)];

    let people = has_people(description);
    open.retain(|wanted| !(wanted.people && people));
    for (text, source) in words.chain(kind).chain(sentence) {
        if open.is_empty() {
            return true;
        }
        let mut terms = index_terms(text);
        if source == Source::Keyword && text.contains(HYPHENS) {
            terms.extend(index_terms(&text.replace(HYPHENS, "")));
        }
        open.retain(|wanted| !terms.iter().any(|term| wanted.fits(term, source)));
    }
    open.is_empty()
}

fn has_people(description: &Description) -> bool {
    description.people > 0 || description.shows == Shows::People
}

impl Wanted {
    fn new(word: &str) -> Wanted {
        let umlaut = word.to_lowercase().contains(['ä', 'ö', 'ü']);
        let endings = PLURALS.into_iter();
        let endings = endings.chain(umlaut.then_some(PLURAL_WITH_UMLAUT));
        let form = |text: String| Form {
            chars: text.chars().count(),
            singulars: endings
                .clone()
                .filter_map(|ending| text.strip_suffix(ending))
                .filter(|singular| singular.chars().count() >= 3)
                .map(str::to_owned)
                .collect(),
            text,
        };
        let forms: Vec<Form> = index_terms(word).into_iter().map(form).collect();
        // From "mensch" and "person" on, so that hits do not go while typing.
        let people = forms.iter().any(|Form { text, chars, .. }| {
            let begins = |word: &str| *chars >= 6 && word.starts_with(text.as_str());
            text == "leute" || begins("menschen") || begins("personen")
        });
        Wanted { forms, people }
    }

    /// No other ending is tried for a name.
    fn is_in(&self, name: &Name) -> bool {
        self.forms.iter().any(|form| name.has(&form.text))
    }

    fn fits(&self, term: &str, source: Source) -> bool {
        // From how many characters the term may be the word that is looked for
        // without its ending. A sentence has many short words that begin longer
        // ones by chance.
        let stem_chars = if source == Source::Sentence { 4 } else { 3 };
        self.forms.iter().any(|form| {
            let text = form.text.as_str();
            term.starts_with(text)
                || (source != Source::Kind && form.chars >= 3 && term.ends_with(text))
                || text.strip_prefix(term).is_some_and(|rest| {
                    term.chars().count() >= stem_chars && ENDINGS.contains(&rest)
                })
                || (source == Source::Keyword && form.singulars.iter().any(|s| ends_in(term, s)))
        })
    }
}

/// Whether `term` is made of another word and `end`.
fn ends_in(term: &str, end: &str) -> bool {
    term.strip_suffix(end).is_some_and(|first| {
        first.chars().count() >= FIRST_PART_CHARS && first.contains(['a', 'e', 'i', 'o', 'u', 'y'])
    })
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
        // What is left must be the ending of a plural.
        for text in ["Hütte", "huette", "hütt"] {
            assert!(!finds(text, "Hut"), "{text}");
            assert!(!finds_in(text, "Ein Kind mit Hut."), "{text}");
        }
        for (text, word) in [("Hüte", "Hut"), ("Kinder", "Kind"), ("Busse", "Bus")] {
            assert!(finds(text, word), "{text} {word}");
        }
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
            assert!(Search::new(text, None).takes_all(), "{text}");
            assert!(!Search::new(text, Some(Shows::Other)).takes_all());
            assert!(Search::new(text, Some(Shows::Detail)).fits(&photo));
            assert!(!Search::new(text, Some(Shows::Other)).fits(&photo));
        }
        assert!(!Search::new("berg", None).takes_all());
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

    #[test]
    fn the_plural_of_the_end_of_a_word_finds_it() {
        for (text, word) in [
            ("Hütten", "Berghütte"),
            ("huetten", "Skihütte"),
            ("Bäume", "Laubbaum"),
            ("Kreuze", "Gipfelkreuz"),
            ("Seen", "Bergsee"),
            ("Bahnen", "Seilbahn"),
            ("Räder", "Fahrrad"),
            ("Häuser", "Gasthaus"),
        ] {
            assert!(finds(text, word), "{text} {word}");
        }
        for (text, word) in [
            ("Seen", "Schnee"),
            ("Museen", "Bergsee"),
            // Only by chance the end of these.
            ("Eiche", "Teich"),
            ("Eisen", "Kreis"),
            ("Fels", "Apfel"),
            ("Anker", "Kleiderschrank"),
        ] {
            assert!(!finds(text, word), "{text} {word}");
        }
        assert!(!finds_in("Hütten", "Eine Berghütte."));
    }

    #[test]
    fn a_word_with_a_hyphen_is_found_as_one() {
        for text in ["Ebike", "E-Bike", "ebikes", "bike"] {
            assert!(finds(text, "E-Bike"), "{text}");
        }
        assert!(finds("e-bike", "Ebike"));
        assert!(finds("Skitour", "Ski\u{2011}Tour"));
    }

    #[test]
    fn the_end_of_the_name_of_a_kind_finds_nothing() {
        let fits = |text, shows| Search::new(text, None).fits(&described(shows, &["Holz"], "x"));
        for (text, shows) in [
            ("haft", Shows::Landscape),
            ("schaften", Shows::Landscape),
            ("werk", Shows::Building),
            ("kunft", Shows::Lodging),
        ] {
            assert!(!fits(text, shows), "{text}");
        }
        assert!(fits("Landschaften", Shows::Landscape));
        assert!(fits("bau", Shows::Building));
    }

    #[test]
    fn words_for_people_find_whoever_is_on_a_photo() {
        let mut photo = described(Shows::Landscape, &["Berg"], "Ein Berg.");
        let people = [
            "menschen", "Mensch", "mensche", "Personen", "Person", "Leute",
        ];
        for text in people {
            assert!(!Search::new(text, None).fits(&photo), "{text}");
        }
        photo.people = 1;
        for text in people {
            assert!(Search::new(text, None).fits(&photo), "{text}");
        }
        assert!(Search::new("berg leute", None).fits(&photo));
        assert!(!Search::new("wald leute", None).fits(&photo));
        assert!(!Search::new("pers", None).fits(&photo));
        photo = described(Shows::People, &["Rücken"], "Jemand.");
        assert!(Search::new("Leute", None).fits(&photo));
    }
}
