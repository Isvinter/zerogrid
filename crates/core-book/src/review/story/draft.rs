//! A chapter on its way to a text.

use std::cmp::Reverse;

use uuid::Uuid;

use super::{ChapterText, Reading, length};
use crate::checks::{ChapterRules, Left, Unsaid};
use crate::review::again::Again;
use crate::review::orders::{NOT_SURE, first_order};
use crate::review::proof::key_of;
use crate::write::{one_line, without_marks};

/// A chapter as its writer gets to know it.
pub(in crate::review) struct Subject {
    pub id: Uuid,
    pub title: String,
    /// All that may be told, one line each; notes between marks.
    pub facts: String,
    /// What is printed if nobody writes.
    pub plain: String,
    pub unsaid: Unsaid,
    /// `None`: it is written for the first time.
    pub again: Option<Again>,
}

impl Subject {
    pub fn tells(&self) -> bool {
        !self.facts.trim().is_empty()
    }

    /// The words of the user for this text, empty if there are none.
    pub fn wish(&self) -> &str {
        self.again.as_ref().map_or("", |again| again.wish.said())
    }

    /// The text that is there if the user wrote it, else empty.
    pub fn own(&self) -> &str {
        self.again.as_ref().map_or("", Again::own)
    }

    /// Whether a text has what the wish tells, if it tells something.
    pub fn has_wished(&self, sentences: &[String]) -> bool {
        let again = self.again.as_ref();
        again.is_none_or(|again| again.has_wished(&sentences.join(" ")))
    }

    /// What is left of a text is worth this beside another: first that it has what the wish
    /// tells, then, if it is written again, that it has few holes, then its length.
    pub fn worth(&self, sentences: &[String], holes: usize) -> impl Ord + use<> {
        let holes = self.again.as_ref().map(|_| Reverse(holes));
        let is_there = !sentences.is_empty();
        let has_wished = self.has_wished(sentences);
        (has_wished, is_there, holes, length(sentences))
    }

    /// The sentences of a text, unless it is none beside the one that is there already:
    /// then why. `fell`: some of its answer did.
    pub fn if_new(&self, sentences: Vec<String>, fell: bool) -> Result<Vec<String>, String> {
        let against = self.again.as_ref();
        let against = against.and_then(|again| again.is_old(&sentences, fell));
        against.map_or(Ok(sentences), Err)
    }
}

/// A chapter that is not finished.
pub(super) struct Draft<'a> {
    pub subject: &'a Subject,
    /// The title and the facts, as the writer sees them.
    known: String,
    /// What its text may rest on, as it is read against: the same, and apart from it what
    /// the user says in an own text and in a wish.
    pub known_to_all: String,
    /// The order of its first turn.
    pub first: String,
    pub order: String,
    /// What was written of it in a run before, to be read now.
    pub begun: Option<Left>,
    /// The sentences of the last answer that was of use, with those that fell.
    pub answer: Vec<String>,
    /// How many holes the best text has.
    pub holes: usize,
    /// Its turn is the one it is in, its best text the best so far.
    pub reading: Reading,
}

impl<'a> Draft<'a> {
    pub fn of(subject: &'a Subject) -> Self {
        let title = one_line(&without_marks(&subject.title));
        let known = format!("Titel des Kapitels: {title}\n{}", subject.facts);
        let (mut first, mut known_to_all) = (first_order(&known), known.clone());
        if let Some(again) = &subject.again {
            first.push_str(&again.told());
            known_to_all.push_str(&again.for_the_prover());
        }
        Draft {
            subject,
            order: first.clone(),
            first,
            reading: Reading {
                known: key_of(&known_to_all),
                turn: 1,
                ..Reading::default()
            },
            known,
            known_to_all,
            begun: None,
            answer: Vec::new(),
            holes: 0,
        }
    }

    /// Takes over what a run before has of it.
    pub fn go_on_with(&mut self, kept: &ChapterText, examples: &[String]) {
        // The facts may be others by now.
        let rest = kept.text().map(|text| {
            let mut rest = self.rules(examples).rest(text);
            rest.headless |= kept.is_headless();
            rest.with_a_beginning()
        });
        self.begun = rest.filter(|rest| !rest.sentences.is_empty());
        if let ChapterText::Draft { reading, .. } = kept
            && self.begun.is_some()
            && reading.known == self.reading.known
        {
            self.reading = reading.clone();
        }
    }

    /// The sentences of the last answer that do not stand, and why: the prover said it of those
    /// that `failed`.
    pub fn fallen(
        &self,
        stand: &[String],
        failed: &[(String, String)],
        examples: &[String],
    ) -> Vec<(String, String)> {
        let rules = self.rules(examples);
        let why = |sentence: &String| {
            let of_prover = failed.iter().find(|(what, _)| what == sentence);
            let of_prover = of_prover.map(|(_, why)| why.clone());
            let why = of_prover.or_else(|| rules.sentence(sentence).err());
            (sentence.clone(), why.unwrap_or_else(|| NOT_SURE.to_owned()))
        };
        let fallen = self.answer.iter().filter(|one| !stand.contains(one));
        fallen.map(why).collect()
    }

    pub fn rules<'b>(&'b self, examples: &'b [String]) -> ChapterRules<'b> {
        ChapterRules {
            known: &self.known,
            examples,
            unsaid: &self.subject.unsaid,
            wish: self.subject.wish(),
            own: self.subject.own(),
        }
    }
}
