//! What is kept of the texts while they are written, so that a run can go on.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How far the text of a chapter is.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChapterText {
    /// It keeps the fixed rules, but was not read against the facts yet, or not
    /// all of it stood: only to be printed after a prover has read it.
    Draft(String),
    Finished {
        /// `None`: nothing came of it, so it stays plain.
        text: Option<String>,
        /// Whether a model read it against the facts.
        proved: bool,
    },
}

/// Without the text, which is private.
impl fmt::Debug for ChapterText {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ChapterText::Draft(_) => f.write_str("Draft"),
            ChapterText::Finished { text, proved } => f
                .debug_struct("Finished")
                .field("written", &text.is_some())
                .field("proved", proved)
                .finish(),
        }
    }
}

impl ChapterText {
    /// Whether there is nothing left to do. `proves`: there is a prover.
    pub(super) fn is_over(&self, proves: bool) -> bool {
        match self {
            ChapterText::Draft(_) => false,
            ChapterText::Finished { text, proved } => *proved || !proves || text.is_none(),
        }
    }

    pub(super) fn text(&self) -> Option<&str> {
        match self {
            ChapterText::Draft(text) => Some(text),
            ChapterText::Finished { text, .. } => text.as_deref(),
        }
    }
}

/// By the chapter.
pub type ChapterTexts = BTreeMap<Uuid, ChapterText>;
