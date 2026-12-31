//! What is kept of the texts while they are written, so that a run can go on.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How far the text of a chapter is.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChapterText {
    /// It keeps the fixed rules, but was not read against the facts yet, or not
    /// all of it stood.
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
    /// The text a run may begin with. `None`: nothing is left to do.
    pub(super) fn begun(&self, proves: bool) -> Option<&str> {
        match self {
            ChapterText::Draft(text) => Some(text),
            ChapterText::Finished {
                text: Some(text),
                proved: false,
            } if proves => Some(text),
            ChapterText::Finished { .. } => None,
        }
    }
}

/// By the chapter.
pub type ChapterTexts = BTreeMap<Uuid, ChapterText>;
