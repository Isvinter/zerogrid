//! What makes another text of one that is there.

use std::collections::BTreeSet;

use super::small::is_small;
use super::wished::folded;
use super::{BETWEEN, alike, negates, numbers, words};

/// So many words in a row are the same words, not only the same facts.
const RUN: usize = 3;

/// How to tell what a wish tells with "wir", which a text does not say.
pub(crate) const WITHOUT_WE: &str = "\
Sage es ohne „wir“ und „ich“, aber lass es nicht weg: Aus „wir saßen am Abend in …“ \
wird „der Abend klang in … aus“, aus „wir fuhren nach …“ wird „die Fahrt ging nach …“.";

/// The words by which one knows that a text has what is `told`: of those that neither the
/// `facts` nor the text of `now` have, else of those that only `now` has not.
pub(crate) fn news_of(told: &str, facts: &str, now: &str) -> Vec<String> {
    let of = |known: &str| {
        let known: Vec<String> = words(known).map(folded).collect();
        let is_new = |word: &&str| !known.iter().any(|other| is_kin(other, &folded(word)));
        // "am 2. Tag" only says when, as "abends" does.
        let all: Vec<&str> = words(told).collect();
        let next = all.iter().skip(1).map(Some).chain([None]);
        let counts_time = |word: &str, next: Option<&&str>| {
            word.starts_with(|c: char| c.is_ascii_digit()) && next.is_some_and(|next| is_time(next))
        };
        let all = all.iter().zip(next);
        let all = all.filter(|(word, next)| !counts_time(word, *next));
        let all = all.map(|(word, _)| *word);
        let all: Vec<&str> = all.filter(says_much).filter(is_new).collect();
        // Names, things and numbers say it; the verb may be another one.
        let things = |word: &&str| !word.starts_with(char::is_lowercase);
        let named: Vec<&str> = all.iter().copied().filter(things).collect();
        let all = if named.is_empty() { all } else { named };
        all.into_iter().map(folded).collect::<BTreeSet<String>>()
    };
    let both = of(&format!("{facts}\n{now}"));
    let all = if both.is_empty() { of(now) } else { both };
    all.into_iter().collect()
}

fn is_time(word: &str) -> bool {
    const TIMES: &str = "\
        abend abende abends mittag mittags morgen nachmittag nacht schluss tag tage tagen tages \
        vormittag woche wochen";
    let lower = word.to_lowercase();
    TIMES.split_whitespace().any(|time| time == lower)
}

/// Whether a word is more than a little one, and more than the time of something.
fn says_much(word: &&str) -> bool {
    let lower = word.to_lowercase();
    let is = |list: &str| list.split_whitespace().any(|other| other == lower);
    let long = !word.starts_with(char::is_lowercase) || word.chars().count() > 3;
    // The first word of a clause has a capital, whatever it is.
    long && !is_small(word) && !is(BETWEEN) && !is_time(word) && !negates(&lower) && !is_us(&lower)
}

/// Whether a text has some of these `news`: one of three is enough, as a model says it in its
/// own words, and numbers in letters. Also if there are none.
pub(crate) fn has_some(text: &str, news: &[String]) -> bool {
    let all: Vec<String> = words(text).map(folded).collect();
    let numbers = numbers(text);
    let is_there = |new: &String| numbers.contains(new) || all.iter().any(|w| is_kin(w, new));
    let said = news.iter().filter(|new| is_there(new));
    said.count() >= news.len().div_ceil(3)
}

/// "abends" and "Abend", but not "wir" and "Wirtschaft".
fn is_kin(a: &str, b: &str) -> bool {
    a == b || a.len().min(b.len()) > 3 && alike(a, b)
}

/// How many of a hundred words of a text stand there in the same words as in the `other`:
/// in a row of three or more, wherever that is.
pub(crate) fn shared(text: &str, other: &str) -> usize {
    let [text, other] = [text, other].map(|text| words(text).map(folded).collect::<Vec<_>>());
    let rows: BTreeSet<&[String]> = other.windows(RUN).collect();
    let mut same = vec![false; text.len()];
    for (at, row) in text.windows(RUN).enumerate() {
        if rows.contains(row) {
            same[at..at + RUN].fill(true);
        }
    }
    let same = same.into_iter().filter(|same| *same).count();
    same * 100 / text.len().max(1)
}

/// Whether somebody tells of themselves in a text.
pub(crate) fn speaks_of_us(text: &str) -> bool {
    words(&text.to_lowercase()).any(is_us)
}

/// "wir" and the like, in lower case.
pub(super) fn is_us(word: &str) -> bool {
    const US: &str = "ich mich mir mein meine meinem meinen meiner meines \
                      wir uns unser unsere unserem unseren unserer unseres man";
    US.split_whitespace().any(|us| us == word)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::Told;

    fn news_of(wish: &str, facts: &str, now: &str) -> Vec<String> {
        super::news_of(&Told::of(wish).told, facts, now)
    }

    #[test]
    fn a_text_has_what_is_told_if_some_of_its_words_are_there() {
        const FACTS: &str = "Stichworte: Eis am Hafen, Paul";
        const NOW: &str = "Am Hafen gab es Eis.";
        let inn = "Schreib, dass wir am letzten Abend in der Wirtschaft „Zum Goldenen Anker“ \
                   saßen.";
        for (wish, text, has) in [
            (
                inn,
                "Der letzte Abend klang in der Wirtschaft „Zum Goldenen Anker“ aus.",
                true,
            ),
            (inn, "Zuletzt gab es im Goldenen Anker noch Eis.", true),
            (inn, "Am letzten Abend gab es Eis.", false),
            (inn, "Saßen wir am Hafen?", false),
            ("Emma war am zweiten Tag dabei", "Auch Emma kam mit.", true),
            (
                "Emma war am zweiten Tag dabei",
                "Am zweiten Tag gab es Eis.",
                false,
            ),
            // The facts have Paul as well.
            ("Paul hat Pfannkuchen gebacken", "Und Paul war da.", false),
            ("Paul hat Pfannkuchen gebacken", "Es gab Pfannkuchen.", true),
            // And all of this, but the text of now has not.
            ("Schreib, dass Paul da war", "Am Hafen war Rast.", false),
            ("Schreib, dass Paul da war", "Und Paul war da.", true),
            ("wir waren total erschöpft", "Erschöpft ging es heim.", true),
            ("wir waren total erschöpft", "Und dann ging es heim.", false),
            // The first word has a capital and is no thing.
            (
                "Im Gasthof hat Emma gesungen",
                "Im Hafen gab es Eis.",
                false,
            ),
            ("Im Gasthof hat Emma gesungen", "Emma sang am Abend.", true),
            (
                "Im Zelt hat es die ganze Nacht geregnet",
                "Im Hafen gab es den ganzen Tag Eis.",
                false,
            ),
            (
                "Im Zelt hat es die ganze Nacht geregnet",
                "Regen fiel auf das Zelt.",
                true,
            ),
            (
                "Nach dem Gewitter kam Oma dazu",
                "Nach dem Eis kam das Meer.",
                false,
            ),
            (
                "Nach dem Gewitter kam Oma dazu",
                "Das Gewitter zog ab.",
                true,
            ),
            (
                "Als Oma ankam, gab es Suppe",
                "Als Ziel lag das Meer da.",
                false,
            ),
            ("Später war Oma da", "Später gab es Eis.", false),
            // The day alone is not what it tells.
            ("am 2. tag gabs regen", "Am zweiten Tag gab es Regen.", true),
            ("am 2. tag gabs regen", "Am zweiten Tag gab es Eis.", false),
            ("am 2. tag gabs regen", "Am 2. Tag gab es Eis.", false),
            // Any other number is, also in letters.
            ("es hatte 30 grad", "Bei dreißig Grad gab es Eis.", true),
            ("es hatte 30 grad", "Bei 20 Grad gab es Eis.", false),
            (
                "am 2. tag waren es 80 km",
                "Am zweiten Tag waren es achtzig Kilometer.",
                true,
            ),
            // The verb does not stand for it.
            (
                "wir sind 120 km gefahren",
                "Gefahren wurde mit dem Rad ans Meer.",
                false,
            ),
        ] {
            let news = news_of(wish, FACTS, NOW);
            assert_eq!(has_some(text, &news), has, "{wish}: {text} {news:?}");
        }
        // Nothing is told, or nothing that is not there already.
        for wish in [
            "kürzer",
            "mehr vom Essen",
            "ohne Paul",
            "Eis gab es am Hafen",
            "lustig",
            "poetisch",
            "etwas mehr Humor",
            "Etwas mehr vom Essen",
            "zu trocken",
            "für Kinder",
            "Der Anfang gefällt mir, das Ende ist langweilig",
            "Schreib mehr über die Menschen, die wir getroffen haben.",
            "",
        ] {
            assert!(news_of(wish, FACTS, NOW).is_empty(), "{wish}");
        }
        assert!(has_some("", &[]));
    }

    #[test]
    fn the_same_words_in_a_row_are_shared() {
        let now = "Im August ging es ans Meer, und am Hafen gab es Eis.";
        for (text, percent) in [
            (now, 100),
            ("Am Hafen gab es Eis. Im August ging es ans Meer!", 100),
            ("Im Juli ging es ans Meer, und am Hafen gab es Eis.", 83),
            ("Das Meer, der Hafen und ein Eis: So war der August.", 0),
            ("Im August gab es Eis am Meer.", 42),
            ("", 0),
        ] {
            assert_eq!(shared(text, now), percent, "{text}");
        }
        assert_eq!(shared(now, ""), 0);
    }
}
