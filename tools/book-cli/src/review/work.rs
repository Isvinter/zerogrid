//! What a run leaves for the next one: the copies of the photos, the marks of each model
//! and the texts of the chapters.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use core_book::review::{ChapterText, ChapterTexts, ReviewDone};
use core_book::{BookError, PHOTOS};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::target::not_written;
use crate::work::{Folder, Judged};

/// Not that of a calendar: its folder is no place for a review.
pub const STATE: &str = "review-work.json";
/// What was made, and what its texts are told from.
pub const REVIEW: &str = "review.json";
pub const TOLD: &str = "told.json";

/// Who does what.
#[derive(Clone)]
pub struct Names {
    pub photos: String,
    /// `None`: nobody writes.
    pub texts: Option<String>,
}

pub struct Work {
    pub folder: Folder,
    names: Option<Names>,
    state: Mutex<State>,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    photos: Judged,
    /// By the models that wrote and read them.
    texts: BTreeMap<String, Texts>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Texts {
    texts: ChapterTexts,
    facts: BTreeMap<Uuid, Uuid>,
}

impl Names {
    /// Of the texts, if anybody writes them. No name of a model has a space.
    fn of_texts(&self) -> Option<String> {
        let texts = self.texts.as_ref()?;
        Some(format!("{texts} {}", self.photos))
    }
}

impl Work {
    /// `names`: `None` without a model.
    pub fn open(named: Option<&Path>, names: Option<Names>) -> Result<Work, String> {
        let (folder, state) = Folder::open(named, "rueckblick", STATE)?;
        folder.make(PHOTOS)?;
        let work = Work {
            state: Mutex::new(state),
            folder,
            names,
        };
        work.keep(&work.done())
            .map_err(|e| not_written(&work.folder.path.join(STATE), &std::io::Error::other(e)))?;
        Ok(work)
    }

    /// What is finished, with the marks and texts of these models only. What failed is
    /// tried again: a folder may be connected by now, and a model answer better.
    pub fn done(&self) -> ReviewDone {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let names = self.names.as_ref();
        let mut photos = state.photos.done(names.map(|names| names.photos.as_str()));
        photos.unreadable.clear();
        let texts = names.and_then(Names::of_texts);
        let texts = texts.and_then(|names| state.texts.get(&names));
        let Texts { mut texts, facts } = texts.cloned().unwrap_or_default();
        texts.retain(|_, text| !matches!(text, ChapterText::Finished { text: None, .. }));
        ReviewDone {
            photos,
            texts,
            facts,
        }
    }

    /// Writes a file for a look at what was made, if the folder stays.
    pub fn keep_made(&self, name: &str, made: &impl Serialize) -> Result<(), String> {
        let written = self.folder.write(name, made);
        written.map_err(|e| not_written(&self.folder.path.join(name), &e))
    }

    pub fn keep(&self, done: &ReviewDone) -> Result<(), BookError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let names = self.names.as_ref();
        let judge = names.map(|names| names.photos.as_str());
        state.photos.keep(judge, &done.photos);
        if let Some(names) = names.and_then(Names::of_texts) {
            let texts = Texts {
                texts: done.texts.clone(),
                facts: done.facts.clone(),
            };
            state.texts.insert(names, texts);
        }
        let written = self.folder.write(STATE, &*state);
        written.map_err(|e| BookError::Io(e.to_string()))
    }
}
