//! The rules for the text of a chapter in the review of a year. What only
//! sounds invented is left to a [`crate::model::Prover`].

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use time::Month;

use super::wished::is_order;
use super::{EXAMPLE, ORDERED, REPEATED, Unsaid, words};
use super::{claims_rest_on, clean, joined, names, numbers, numbers_from, of_photos, pieces, same};
use crate::texts::month_name;

const CHAPTER_WORDS: RangeInclusive<usize> = 12..=55;
/// With a wish, which may be one for a short text.
const LEAST_WISHED_WORDS: usize = 5;
const CHAPTER_SENTENCES: RangeInclusive<usize> = 1..=4;
const CHAPTER_NUMBERS: usize = 1;

mod phrases;

pub(crate) use phrases::worn;

/// The rules for one chapter.
pub(crate) struct ChapterRules<'a> {
    /// All that its text may rest on, notes included.
    pub known: &'a str,
    /// Sentences of the order, which must not come back.
    pub examples: &'a [String],
    /// Names that it may not say though a note has them.
    pub unsaid: &'a Unsaid,
    /// What the user wants of it, in their own words; empty if nothing. What it says may be
    /// told as if it stood in the facts, also dates and more numbers. The tone stays.
    pub wish: &'a str,
    /// What the user wrote for the chapter before; empty if nothing. It counts like a wish
    /// but is none.
    pub own: &'a str,
}

impl ChapterRules<'_> {
    /// The sentences of a text that keeps all rules, else every reason against it.
    pub fn whole(&self, text: &str) -> Result<Vec<String>, String> {
        let text = german(text)?;
        let sentences = split(&text);
        let mut reasons = Vec::new();
        let (mut least, most) = CHAPTER_WORDS.into_inner();
        if !self.wish.is_empty() {
            least = LEAST_WISHED_WORDS;
        }
        if !(least..=most).contains(&count(&text)) {
            reasons.push(format!("Schreibe {least} bis {most} Wörter."));
        }
        if !CHAPTER_SENTENCES.contains(&sentences.len()) {
            let (least, most) = CHAPTER_SENTENCES.into_inner();
            reasons.push(format!("Schreibe {least} bis {most} Sätze."));
        }
        if self.numbers(&text).len() > CHAPTER_NUMBERS {
            reasons.push("Nenne höchstens eine Zahl.".into());
        }
        for sentence in &sentences {
            if let Err(reason) = self.sentence(sentence)
                && !reasons.contains(&reason)
            {
                reasons.push(reason);
            }
        }
        match reasons.is_empty() {
            true => Ok(sentences),
            false => Err(reasons.join(" ")),
        }
    }

    /// What is left of a text without the sentences against the rules, those
    /// that refer to them, and those beyond the limits.
    pub fn rest(&self, text: &str) -> Left {
        let Ok(text) = german(text) else {
            return Left::default();
        };
        let (mut sentences, mut length, mut named) = (0, 0, BTreeSet::new());
        without(&split(&text), |_, sentence| {
            let all: BTreeSet<String> = named.union(&self.numbers(sentence)).cloned().collect();
            let stays = sentences < *CHAPTER_SENTENCES.end()
                && length + count(sentence) <= *CHAPTER_WORDS.end()
                && all.len() <= CHAPTER_NUMBERS
                && self.sentence(sentence).is_ok();
            if stays {
                sentences += 1;
                length += count(sentence);
                named = all;
            }
            stays
        })
    }

    /// All that is true because the user says it.
    fn said(&self) -> String {
        format!("{}\n{}", self.own, self.wish)
    }

    /// Those of the facts. What the user says is not too much.
    fn numbers(&self, text: &str) -> BTreeSet<String> {
        &numbers(text) - &numbers(&self.said())
    }

    /// What one sentence may not say, wherever it stands.
    fn sentence(&self, sentence: &str) -> Result<(), String> {
        if self.examples.iter().any(|example| same(example, sentence)) {
            return Err(EXAMPLE.into());
        }
        let says_something = !(self.own.is_empty() && self.wish.is_empty());
        if says_something && is_order(sentence) {
            let from_wish = !self.wish.is_empty();
            return Err(if from_wish { REPEATED } else { ORDERED }.into());
        }
        let said = self.said();
        let known = format!("{}\n{said}", self.known);
        let said = said.to_lowercase();
        if of_the_margin(&sentence.to_lowercase()) && !of_the_margin(&said) {
            return Err("Schreibe kein Datum und keine Kilometer: Das steht schon daneben.".into());
        }
        numbers_from(sentence, &known, "den Fakten")?;
        if let Some(name) = names::invented(sentence, &known) {
            return Err(format!("Der Name „{name}“ steht nicht in den Fakten."));
        }
        // Not why: a model could tell that too.
        if let Some(name) = self.unsaid.in_it(sentence) {
            return Err(format!(
                "Nenne „{name}“ nicht: Der Ort gehört nicht zu diesem Kapitel."
            ));
        }
        let (lower, known) = (sentence.to_lowercase(), joined(&known).to_lowercase());
        claims_rest_on(&lower, &known, |_, _| false, "den Fakten")?;
        let noted: BTreeSet<&str> = words(&known).filter_map(feeling).collect();
        if let Some(feeling) = words(&lower)
            .filter_map(feeling)
            .find(|feeling| !noted.contains(feeling))
        {
            return Err(format!(
                "Schreibe nichts von „{feeling}“: Davon steht nichts in den Fakten."
            ));
        }
        if of_photos(&lower) {
            return Err("Schreibe über die Tage, nicht über Fotos oder Bilder.".into());
        }
        if let Some(word) = words(&lower).find(|word| speaks(word, &said)) {
            return Err(format!(
                "Schreibe ohne „{word}“: Der Text sagt, was war, nicht, wer es war."
            ));
        }
        Ok(())
    }
}

/// Whether a word tells of somebody who was there, but not of whom. A group may be told if
/// the user `said` something of it.
fn speaks(word: &str, said: &str) -> bool {
    const WE: &str = "ich mich mir mein meine meinem meinen meiner meines \
                      wir uns unser unsere unserem unseren unserer unseres man";
    let is_group = |word: &str| matches!(word, "gruppe" | "gruppen");
    WE.split_whitespace().any(|we| we == word) || is_group(word) && !words(said).any(is_group)
}

/// Whether a text in lower case has a date or a way in it, as they are printed beside it.
fn of_the_margin(text: &str) -> bool {
    let digit = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    let bare = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    let is_month = |word: &str| {
        let mut months = (1..=12).filter_map(|month| Month::try_from(month).ok());
        months.any(|month| month_name(month).to_lowercase() == word)
    };
    // "28.6." and "28.06.2030", but not "2.104".
    let is_date = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
        let parts: Vec<&str> = word.split('.').collect();
        let short = |part: &&str| matches!(part.len(), 1 | 2) && digit(part);
        parts.len() == 3 && parts[..2].iter().all(short)
    };
    let all: Vec<&str> = text.split_whitespace().collect();
    let day = |two: &[&str]| {
        let number = two[0].trim_start_matches(|c: char| !c.is_alphanumeric());
        digit(number) && number.ends_with('.') && is_month(&bare(two[1]))
    };
    let far = |word: &str| word == "km" || word.starts_with("kilometer");
    all.windows(2).any(day) || all.iter().any(|word| is_date(word)) || words(text).any(far)
}

/// A feeling that a word in lower case names, beyond those of [`super::claim`].
fn feeling(word: &str) -> Option<&'static str> {
    const STARTS: [(&str, &str); 20] = [
        ("freude", "Freude"),
        ("freuen", "Freude"),
        ("freut", "Freude"),
        ("gefreut", "Freude"),
        ("spaß", "Spaß"),
        ("genieß", "Genuss"),
        ("genoss", "Genuss"),
        ("genuss", "Genuss"),
        ("zufrieden", "Zufriedenheit"),
        ("gemütlich", "Gemütlichkeit"),
        ("angst", "Angst"),
        ("ängst", "Angst"),
        ("laune", "Laune"),
        ("lachen", "Lachen"),
        ("lacht", "Lachen"),
        ("gelacht", "Lachen"),
        ("dankbar", "Dankbarkeit"),
        ("erleichter", "Erleichterung"),
        ("enttäusch", "Enttäuschung"),
        ("aufgeregt", "Aufregung"),
    ];
    if word.starts_with("genossenschaft") {
        return None;
    }
    let start = STARTS.iter().find(|(stem, _)| word.starts_with(stem));
    start.map(|(_, feeling)| *feeling)
}

/// The text without what a model puts around it, if it is German.
fn german(text: &str) -> Result<String, String> {
    const COMMON: &str = "der die das den dem ein eine einen einem einer es und im am auf mit zu \
                          zum zur war ist nach von vor bis nicht sich";
    let text = clean(text)?;
    let lower = text.to_lowercase();
    let common = |word: &&str| COMMON.split_whitespace().any(|w| w == *word);
    match words(&lower).filter(common).count() {
        0..2 => Err("Schreibe auf Deutsch.".into()),
        _ => Ok(text),
    }
}

fn count(text: &str) -> usize {
    let words = text.split_whitespace();
    words.filter(|w| w.contains(char::is_alphanumeric)).count()
}

/// The sentences of a text on one line. What is said within quotation marks
/// stays together.
pub(crate) fn split(text: &str) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    for piece in pieces(text) {
        // As after „Kommt!“ in „Kommt!“ rief jemand.
        let first = piece.chars().find(|c| c.is_alphanumeric());
        let goes_on = first.is_some_and(char::is_lowercase);
        match sentences.last_mut() {
            Some(last) if goes_on || in_quotation(last) => {
                last.push(' ');
                last.push_str(&piece);
            }
            _ => sentences.push(piece),
        }
    }
    sentences
}

/// Whether a quotation begins in the text and does not end there. A model may
/// begin one with a mark of one kind and end it with another.
fn in_quotation(text: &str) -> bool {
    text.chars().fold(false, |open, c| match c {
        '„' => true,
        '”' => false,
        '"' | '“' | '»' | '«' => !open,
        _ => open,
    })
}

/// What is left of a text.
#[derive(Debug, Default)]
pub(crate) struct Left {
    pub sentences: Vec<String>,
    /// Whether the first sentence is gone.
    pub headless: bool,
}

impl Left {
    /// All of a text.
    pub fn whole(sentences: Vec<String>) -> Left {
        Left {
            sentences,
            headless: false,
        }
    }

    /// Nothing if it is a single sentence from further on: it tells how something ended
    /// that nobody has begun.
    pub fn with_a_beginning(self) -> Left {
        match self.headless && self.sentences.len() == 1 {
            true => Left::default(),
            false => self,
        }
    }
}

/// The sentences that `stays` keeps, told their places. One that refers to a
/// sentence that goes, goes with it.
pub(crate) fn without(sentences: &[String], mut stays: impl FnMut(usize, &str) -> bool) -> Left {
    let mut gone = false;
    let mut left = Left::default();
    for (i, sentence) in sentences.iter().enumerate() {
        gone = gone && refers_back(sentence) || !stays(i, sentence);
        if !gone {
            left.sentences.push(sentence.clone());
        }
        left.headless |= gone && i == 0;
    }
    left
}

/// Whether a sentence only makes sense after the one before. In doubt it does:
/// else it would say something new of whatever comes to stand before it.
pub(crate) fn refers_back(sentence: &str) -> bool {
    const FIRST: &str = "\
        aber allerdings alles also anschließend auch außerdem beide beides da dabei dadurch \
        dafür dagegen daher dahin dahinter damit daneben dann daran darauf daraufhin daraus \
        darin darum darunter davor dazu denn dennoch deren derselbe deshalb dessen dies diese \
        diesem diesen dieser dieses doch draußen drinnen drüben ebenfalls ebenso er erst \
        gleichzeitig hier ihm ihn ihr ihre ihren immerhin jene jener jenes nachher oben \
        schließlich sein seine seinen sie so solche sonst stattdessen trotzdem und unten vorher \
        zudem zuvor";
    /// Also a little later, as in "Eine Woche später".
    const EARLY: &str = "\
        danach darauf davon dort dorthin folgenden gleichen nächsten selben später";
    /// Behind these "es" stands for nothing, as in "Es ging los".
    const OF_NOTHING: &str = "ging geht gab gibt regnete schneite folgte folgten";
    let is = |list: &str, word: &str| list.split_whitespace().any(|w| w == word);
    let lower = sentence.to_lowercase();
    let mut start = words(&lower);
    let (first, second) = (start.next(), start.next());
    first.is_some_and(|word| is(FIRST, word))
        || first == Some("es") && !second.is_some_and(|word| is(OF_NOTHING, word))
        || words(&lower).take(4).any(|word| is(EARLY, word))
        || stands_for_something(sentence)
}

/// Whether a sentence begins with "das", "die" or the like without a noun to
/// it: "Das war weit", but not "Das Rad" or "Das kleine Zelt".
fn stands_for_something(sentence: &str) -> bool {
    /// Verbs that end like adjectives, and other words of that kind. Those in
    /// "-te" and "-ten" are too many to tell.
    const NO_ADJECTIVES: &str = "\
        alle alles aßen begannen blieben fanden fielen fuhren gaben gewannen gingen haben \
        halfen hingen kamen lagen liefen ließen nahmen riefen sahen sangen saßen schienen \
        schliefen schwammen standen stiegen trafen tranken trugen waren wurde wurden zogen";
    /// So only these are none, without their endings.
    const IN_T: &str = "\
        acht alt bekannt best breit bunt dicht dritt echt erst fest feucht fünft gesamt glatt \
        gut hart höchst jüngst kalt kleinst kürzest kältest laut leicht letzt längst matt nett \
        neunt nächst recht rot sanft satt schlecht schnellst schönst sechst siebt spät spätest \
        steilst tiefst verschneit viert weit weitest wärmst zart zehnt zweit ältest größt";
    let mut words = words(sentence);
    let first = words.next().unwrap_or_default().to_lowercase();
    if !["das", "der", "die", "den", "dem"].contains(&&*first) {
        return false;
    }
    let is_noun = |word: &str| word.starts_with(char::is_uppercase);
    let Some(next) = words.next() else {
        return true;
    };
    let is = |list: &str, word: &str| list.split_whitespace().any(|w| w == word);
    let stem = ["en", "er", "es", "e"]
        .iter()
        .find_map(|end| next.strip_suffix(end));
    let in_t = next.ends_with("te") || next.ends_with("ten");
    let adjective = stem.is_some_and(|stem| !is(NO_ADJECTIVES, next) && (!in_t || is(IN_T, stem)));
    !is_noun(next) && !(adjective && words.take(3).any(is_noun))
}

#[cfg(test)]
mod tests;
