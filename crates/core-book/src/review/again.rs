//! The text of one chapter of a finished review, written again.

use std::fmt;
use std::sync::atomic::AtomicBool;

use uuid::Uuid;

use super::facts::keywords_in;
use super::orders::{again_told, own_for_the_prover, wish_for_the_prover};
use super::story::{Subject, write_all};
use super::texts::unsaid_but;
use super::{ChapterTexts, ChapterTold, ReviewWriters, TextRun};
use crate::checks::{Unsaid, asked_for, same, split};
use crate::work::{Halt, OnGone};
use crate::write::{Wish, one_line, without_marks};

/// So many words at the start of two texts make them begin alike.
const BEGINNING: usize = 2;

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
    /// What the user wants of the new one, at most [`WISH_CHARS`](crate::WISH_CHARS).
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
    // What nobody reads is no proposal.
    if writers.writer.is_none() || writers.prover.is_none() {
        return Ok(None);
    }
    let Rewriting {
        told, near_home, ..
    } = of;
    let again = Again {
        now: one_line(&without_marks(of.now)),
        is_own: of.own,
        wish: Wish::of(of.wish),
    };
    let says_something = !(again.own().is_empty() && again.wish.is_empty());
    // What is too little for a text may be enough together with the words of the user.
    let facts = match told.facts.trim().is_empty() && says_something {
        true => &told.plain,
        false => &told.facts,
    };
    let places = told.days.iter().flat_map(|day| &day.places);
    let own = [
        keywords_in(facts),
        &asked_for(again.wish.said()),
        &again.own_but_what_is_to_go(near_home),
    ];
    let subject = Subject {
        id: Uuid::nil(),
        title: of.title.to_owned(),
        facts: facts.clone(),
        plain: String::new(),
        unsaid: unsaid_but(near_home, places, &own),
        again: Some(again),
    };
    let run = TextRun {
        progress: &|_, _, _| {},
        keep: &|_| Ok(()),
        stop,
        on_gone: OnGone::Stop,
    };
    let mut done = ChapterTexts::new();
    write_all(&[subject], writers, &mut done, &run)?;
    let text = done.values().find_map(|text| text.text());
    Ok(text.map(str::to_owned))
}

/// What there is beside the facts when a chapter is not written for the first time.
pub(super) struct Again {
    /// On one line, empty if there is none.
    now: String,
    is_own: bool,
    pub wish: Wish,
}

impl Again {
    /// The text of now if the user wrote it, else empty.
    pub fn own(&self) -> &str {
        if self.is_own { &self.now } else { "" }
    }

    /// The end of the order.
    pub fn told(&self) -> String {
        again_told(&self.now, self.is_own, &self.wish)
    }

    pub fn for_the_prover(&self) -> String {
        own_for_the_prover(self.own()) + &wish_for_the_prover(&self.wish)
    }

    /// The own text without the sentences that name a place `near_home` which the wish does
    /// not want to be told any more.
    fn own_but_what_is_to_go(&self, near_home: &[String]) -> String {
        let wish = self.wish.said();
        let not_asked_for = Unsaid::of(near_home, &asked_for(wish));
        let to_go: Vec<String> = not_asked_for
            .all_in(wish)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let to_go = Unsaid::of(&to_go, "");
        let mut stays = split(self.own());
        stays.retain(|sentence| to_go.in_it(sentence).is_none());
        stays.join(" ")
    }

    /// Why these sentences are no other text, if they are none: they are that of now, only
    /// a part of it although nobody wished for that, or the wish itself.
    pub fn is_old(&self, sentences: &[String]) -> Option<String> {
        let text = sentences.join(" ");
        let now = split(&self.now);
        let is_there = |sentence: &String| now.iter().any(|other| same(other, sentence));
        if same(&text, &self.now) || self.wish.is_empty() && sentences.iter().all(is_there) {
            return Some("Diesen Text gibt es schon: Schreibe einen anderen.".to_owned());
        }
        self.wish.not_repeated(text).err()
    }

    /// What to do better if nobody wished for anything and a text begins like that of now.
    /// That is dull, but not wrong.
    pub fn begins_alike(&self, text: &str) -> Option<String> {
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
