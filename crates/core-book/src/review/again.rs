//! The text of one chapter of a finished review, written again.

use std::cell::RefCell;
use std::fmt;
use std::sync::atomic::AtomicBool;

use uuid::Uuid;

use super::facts::keywords_in;
use super::orders::{LACKS_THE_WISH, again_told, own_for_the_prover, wish_for_the_prover};
use super::story::{Subject, write_all};
use super::texts::unsaid_but;
use super::{ChapterTexts, ChapterTold, ReviewWriters, TextRun};
use crate::checks::{Told, has_some, news_of, same, shared, split};
use crate::work::{Halt, OnGone};
use crate::write::{Wish, one_line, without_marks};

/// So many words at the start of two texts make them begin alike.
const BEGINNING: usize = 2;
/// A text of fewer words is none, whatever was wished for.
const FEWEST: usize = 5;
/// A text that has more than so many of a hundred words as they stand in the one of now is
/// nearly that one. Twelve that a model wrote without a wish had 0 to 27 (four of them), 52 to
/// 60 (three) and 72 to 90 (five); those with 90 had only a few other words.
const MOST_SHARED: usize = 50;

/// What a chapter is told from a second time.
pub struct Rewriting<'a> {
    pub told: &'a ChapterTold,
    /// As it is printed.
    pub title: &'a str,
    /// The text that is printed now.
    pub now: &'a str,
    /// Whether that is the user's own text, [`ReviewChapter::own_text`](super::ReviewChapter).
    /// What it says is true then, as what a wish says. Else it proves nothing.
    pub own: bool,
    /// What the user wants of the new one, at most [`WISH_CHARS`](crate::WISH_CHARS). It
    /// releases no place near home, and with one nothing that the user wrote does.
    pub wish: Option<&'a str>,
    /// The settlements near home, as [`Named::near_home`](super::Named::near_home).
    pub near_home: &'a [String],
}

/// Without texts, names and the wish, which are private.
impl fmt::Debug for Rewriting<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Rewriting")
            .field("told", self.told)
            .field("has_text", &!self.now.is_empty())
            .field("own", &self.own)
            .field("has_wish", &self.wish.is_some())
            .finish_non_exhaustive()
    }
}

/// Another text for a chapter of a finished review, written and read like the first, so that
/// it rests on the facts of the chapter and on what the user says. `None`: nothing passes,
/// there is nothing to tell, or one of the models is missing. Stores nothing. With a model
/// that does not answer any more it ends with [`Halt::Gone`], with `stop`, which is read
/// before each request, with [`Halt::Stopped`].
pub fn rewrite_chapter(
    of: &Rewriting,
    writers: &ReviewWriters,
    stop: &AtomicBool,
) -> Result<Option<String>, Halt> {
    Ok(rewrite_chapter_in_steps(of, writers, stop)?.0)
}

/// One step on the way to a text of [`rewrite_chapter`]. It is private, so it has no `Debug`.
pub struct Attempt {
    /// Whether the prover read this of the answer before, else it is an answer of the writer.
    pub read: bool,
    pub text: String,
    /// What was said against it, in German.
    pub against: Vec<String>,
}

/// [`rewrite_chapter`] with all that was tried, for those who want to see how it works.
pub fn rewrite_chapter_in_steps(
    of: &Rewriting,
    writers: &ReviewWriters,
    stop: &AtomicBool,
) -> Result<(Option<String>, Vec<Attempt>), Halt> {
    // What nobody reads is no proposal.
    if writers.writer.is_none() || writers.prover.is_none() {
        return Ok((None, Vec::new()));
    }
    let Rewriting {
        told, near_home, ..
    } = of;
    let mut again = Again {
        now: one_line(&without_marks(of.now)),
        is_own: of.own,
        wish: Wish::of(of.wish),
        news: Vec::new(),
        held: Vec::new(),
        attempts: RefCell::default(),
    };
    let says_something = !(again.own().is_empty() && again.wish.is_empty());
    // What is too little for a text may be enough together with the words of the user.
    let facts = match told.facts.trim().is_empty() && says_something {
        true => &told.plain,
        false => &told.facts,
    };
    let places = told.days.iter().flat_map(|day| &day.places);
    let keywords = keywords_in(facts);
    // Nobody can tell for sure whether a wish wants a place near home in the text or hidden, so
    // with one the user releases none. Who wants it types it into the text.
    let unsaid = match again.wish.is_empty() {
        true => unsaid_but(near_home, places, keywords).but_in(again.own()),
        false => unsaid_but(near_home, places, ""),
    };
    let typed = [keywords, again.own(), again.wish.said()].join("\n");
    again.held = unsaid.typed_in(&typed);
    // What names such a place is not missed.
    let tells = Told::of(again.wish.said()).told;
    let tells = tells
        .lines()
        .filter(|line| unsaid.typed_in(line).is_empty());
    again.news = news_of(&tells.collect::<Vec<_>>().join("\n"), facts, &again.now);
    let subject = Subject {
        id: Uuid::nil(),
        title: of.title.to_owned(),
        facts: facts.clone(),
        plain: String::new(),
        unsaid,
        again: Some(again),
    };
    let run = TextRun {
        progress: &|_, _, _| {},
        keep: &|_| Ok(()),
        stop,
        on_gone: OnGone::Stop,
    };
    let mut done = ChapterTexts::new();
    let subjects = [subject];
    write_all(&subjects, writers, &mut done, &run)?;
    let text = done.values().find_map(|text| text.text());
    let attempts = subjects.into_iter().filter_map(|subject| subject.again);
    let attempts = attempts.flat_map(|again| again.attempts.into_inner());
    Ok((text.map(str::to_owned), attempts.collect()))
}

/// What there is beside the facts when a chapter is not written for the first time.
pub(super) struct Again {
    /// On one line, empty if there is none.
    now: String,
    is_own: bool,
    pub wish: Wish,
    /// Words that show that a text has what the wish tells, empty if it tells nothing.
    news: Vec<String>,
    /// The places that the user names and no text may.
    held: Vec<String>,
    attempts: RefCell<Vec<Attempt>>,
}

impl Again {
    /// The text of now if the user wrote it, else empty.
    pub fn own(&self) -> &str {
        if self.is_own { &self.now } else { "" }
    }

    /// The end of the order.
    pub fn told(&self) -> String {
        again_told(&self.now, self.is_own, &self.wish, &self.held)
    }

    pub fn for_the_prover(&self) -> String {
        own_for_the_prover(self.own()) + &wish_for_the_prover(&self.wish)
    }

    /// Why these sentences are no other text, if they are none: they are that of now, only
    /// a part of it although nobody wished for that, the wish itself, or a word or two.
    pub fn is_old(&self, sentences: &[String]) -> Option<String> {
        let text = sentences.join(" ");
        let now = split(&self.now);
        let is_there = |sentence: &String| now.iter().any(|other| same(other, sentence));
        if same(&text, &self.now) || self.wish.is_empty() && sentences.iter().all(is_there) {
            return Some("Diesen Text gibt es schon: Schreibe einen anderen.".to_owned());
        }
        if text.split_whitespace().count() < FEWEST {
            return Some("Das ist zu kurz: Schreibe ganze Sätze.".to_owned());
        }
        self.wish.not_repeated(text).err()
    }

    /// Whether these are only sentences of the text of now, as the others of this `answer`
    /// fell. Who tells something does not want their text cut short instead.
    pub fn is_remnant(&self, sentences: &[String], answer: &[String]) -> bool {
        let tells = !(self.news.is_empty() && self.held.is_empty());
        let now = split(&self.now);
        let is_there = |sentence: &String| now.iter().any(|other| same(other, sentence));
        tells && sentences.len() < answer.len() && sentences.iter().all(is_there)
    }

    pub fn has_wished(&self, text: &str) -> bool {
        has_some(text, &self.news)
    }

    /// What to do better in a text that breaks no rule but is not what was asked for: it has
    /// nothing of what the wish tells, or without a wish is nearly the text of now.
    pub fn falls_short(&self, text: &str) -> Vec<String> {
        let lacks = (!self.has_wished(text)).then(|| LACKS_THE_WISH.to_owned());
        let same = (self.shares(text) > MOST_SHARED).then(|| {
            "Das ist fast der Text von vorher: Erzähle es mit anderen Sätzen und anderen \
             Verben."
                .to_owned()
        });
        let all = [lacks, same, self.begins_alike(text)];
        all.into_iter().flatten().collect()
    }

    /// So many of a hundred words are those of now. With a wish that is no matter.
    pub fn shares(&self, text: &str) -> usize {
        match self.wish.is_empty() {
            true => shared(text, &self.now),
            false => 0,
        }
    }

    pub fn tried(&self, read: bool, text: &str, against: Vec<String>) {
        let text = text.to_owned();
        let attempt = Attempt {
            read,
            text,
            against,
        };
        self.attempts.borrow_mut().push(attempt);
    }

    fn begins_alike(&self, text: &str) -> Option<String> {
        let beginning = |text: &str| {
            let words = text.split_whitespace().take(BEGINNING);
            words.collect::<Vec<_>>().join(" ")
        };
        let alike = !self.now.is_empty() && same(&beginning(text), &beginning(&self.now));
        let alike = alike && self.wish.is_empty();
        alike.then(|| "Der Anfang ist der von vorher: Fange anders an.".to_owned())
    }
}

#[cfg(test)]
mod tests;
