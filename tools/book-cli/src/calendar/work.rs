//! What a run leaves for the next one: the copies of the photos, the faces on
//! them and the marks of each model.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use core_book::{BookError, Done, Judgement, PHOTOS};
use serde::{Deserialize, Serialize};
use tempfile::{NamedTempFile, TempDir};
use uuid::Uuid;

use super::faces::Face;
use crate::live;
use crate::target::{is_new, not_written};

/// Also tells the folder of an earlier run from any other one.
const STATE: &str = "work.json";
const FACES: &str = "faces";
/// So that a folder that stayed, as after Ctrl-C, can be found.
const TEMPORARY: &str = "zerogrid-kalender-";

pub struct Work {
    pub folder: PathBuf,
    /// Gone at the end with all that is in it, unless the folder has a name.
    temporary: Option<TempDir>,
    /// Who judges; `None`: nobody.
    model: Option<String>,
    state: Mutex<State>,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    /// Without marks: these are of a model each.
    photos: Done,
    marks: BTreeMap<String, BTreeMap<Uuid, Option<Judgement>>>,
}

impl Work {
    pub fn open(named: Option<&Path>, model: Option<&str>) -> Result<Work, String> {
        let (folder, temporary) = match named {
            Some(folder) => (folder.to_owned(), None),
            None => {
                let made = tempfile::Builder::new().prefix(TEMPORARY).tempdir();
                let made = made.map_err(|e| {
                    format!("Ein Ordner für die Kopien lässt sich nicht anlegen: {e}")
                })?;
                (made.path().to_owned(), Some(made))
            }
        };
        let work = Work {
            state: Mutex::new(state_in(&folder)?),
            folder,
            temporary,
            model: model.map(str::to_owned),
        };
        for name in [PHOTOS, FACES] {
            let folder = work.folder.join(name);
            std::fs::create_dir_all(&folder).map_err(|e| not_written(&folder, &e))?;
        }
        work.keep(&work.done())
            .map_err(|e| not_written(&work.folder.join(STATE), &std::io::Error::other(e)))?;
        Ok(work)
    }

    /// What is finished of the photos, with the marks of this model only.
    pub fn done(&self) -> Done {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let marks = self.model.as_ref().and_then(|name| state.marks.get(name));
        Done {
            marks: marks.cloned().unwrap_or_default(),
            ..state.photos.clone()
        }
    }

    pub fn keep(&self, done: &Done) -> Result<(), BookError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.photos = Done {
            marks: BTreeMap::new(),
            ..done.clone()
        };
        if let Some(model) = &self.model {
            state.marks.insert(model.clone(), done.marks.clone());
        }
        self.write(STATE, &*state)
            .map_err(|e| BookError::Io(e.to_string()))
    }

    /// The faces found on a photo; `None` if nobody looked yet.
    pub fn faces(&self, photo: Uuid) -> Option<Vec<Face>> {
        let file = self.folder.join(FACES).join(format!("{photo}.json"));
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    pub fn keep_faces(&self, photo: Uuid, faces: &[Face]) -> Result<(), String> {
        let name = format!("{FACES}/{photo}.json");
        let written = self.write(&name, &faces);
        written.map_err(|e| not_written(&self.folder.join(name), &e))
    }

    /// Writes a file whole or not at all, for the user's eyes only. Nothing in
    /// a folder that goes at the end.
    pub fn write(&self, name: &str, content: &impl Serialize) -> std::io::Result<()> {
        if self.temporary.is_some() {
            return Ok(());
        }
        let mut file = NamedTempFile::new_in(&self.folder)?;
        file.write_all(&serde_json::to_vec(content)?)?;
        file.persist(self.folder.join(name))?;
        Ok(())
    }
}

/// What an earlier run left in `folder`, if it is not new.
fn state_in(folder: &Path) -> Result<State, String> {
    live::check_outside(folder)?;
    if is_new(folder) {
        return Ok(State::default());
    }
    let state = folder.join(STATE);
    let Ok(json) = std::fs::read(&state) else {
        return Err(format!(
            "„{}“ muss ein neuer oder leerer Ordner sein, oder einer von einem früheren Aufruf.",
            folder.display()
        ));
    };
    serde_json::from_slice(&json).map_err(|_| {
        format!(
            "„{}“ ist beschädigt. Nimm einen neuen Ordner.",
            state.display()
        )
    })
}
