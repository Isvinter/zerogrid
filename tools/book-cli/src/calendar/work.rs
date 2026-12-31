//! What a run leaves for the next one: the copies of the photos, the faces on
//! them and the marks of each model.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use core_book::{BookError, Done, PHOTOS};
use uuid::Uuid;

use super::faces::Face;
use crate::target::not_written;
use crate::work::{Folder, Judged};

const STATE: &str = "work.json";
const FACES: &str = "faces";

pub struct Work {
    pub folder: Folder,
    /// Who judges; `None`: nobody.
    model: Option<String>,
    state: Mutex<Judged>,
}

impl Work {
    pub fn open(named: Option<&Path>, model: Option<&str>) -> Result<Work, String> {
        let (folder, state) = Folder::open(named, "kalender", STATE)?;
        for name in [PHOTOS, FACES] {
            folder.make(name)?;
        }
        let work = Work {
            state: Mutex::new(state),
            folder,
            model: model.map(str::to_owned),
        };
        work.keep(&work.done())
            .map_err(|e| not_written(&work.folder.path.join(STATE), &std::io::Error::other(e)))?;
        Ok(work)
    }

    /// What is finished of the photos, with the marks of this model only.
    pub fn done(&self) -> Done {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.done(self.model.as_deref())
    }

    pub fn keep(&self, done: &Done) -> Result<(), BookError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.keep(self.model.as_deref(), done);
        let written = self.folder.write(STATE, &*state);
        written.map_err(|e| BookError::Io(e.to_string()))
    }

    /// The faces found on a photo; `None` if nobody looked yet.
    pub fn faces(&self, photo: Uuid) -> Option<Vec<Face>> {
        let file = self.folder.path.join(FACES).join(format!("{photo}.json"));
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    pub fn keep_faces(&self, photo: Uuid, faces: &[Face]) -> Result<(), String> {
        let name = format!("{FACES}/{photo}.json");
        let written = self.folder.write(&name, &faces);
        written.map_err(|e| not_written(&self.folder.path.join(name), &e))
    }
}
