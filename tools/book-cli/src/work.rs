//! The folder a calendar or a review is made in, and what a run leaves there for the
//! next one.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use core_book::{Done, Judgement, Kind};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tempfile::{NamedTempFile, TempDir};
use uuid::Uuid;

use crate::live;
use crate::target::{is_new, not_written};

pub struct Folder {
    pub path: PathBuf,
    /// Gone at the end with all that is in it, unless the folder has a name.
    temporary: Option<TempDir>,
}

impl Folder {
    /// The folder `named`, if there is such a one, and what an earlier run kept in its
    /// file `state`, which also tells it from any other folder. `what` is made in it,
    /// so that a temporary one that stayed, as after Ctrl-C, can be found.
    pub fn open<S: Default + DeserializeOwned>(
        named: Option<&Path>,
        what: &str,
        state: &str,
    ) -> Result<(Folder, S), String> {
        let folder = match named {
            Some(path) => Folder {
                path: path.to_owned(),
                temporary: None,
            },
            None => {
                let prefix = format!("zerogrid-{what}-");
                let made = tempfile::Builder::new().prefix(&prefix).tempdir();
                let made = made.map_err(|e| {
                    format!("Ein Ordner für die Kopien lässt sich nicht anlegen: {e}")
                })?;
                Folder {
                    path: made.path().to_owned(),
                    temporary: Some(made),
                }
            }
        };
        let state = state_in(&folder.path, state)?;
        Ok((folder, state))
    }

    /// Where it is, if the user named it: then what is in it stays.
    pub fn named(&self) -> Option<&Path> {
        self.temporary.is_none().then_some(&*self.path)
    }

    /// Makes a folder in it, if it is not there yet.
    pub fn make(&self, name: &str) -> Result<(), String> {
        let folder = self.path.join(name);
        refuse_link(&folder)?;
        std::fs::create_dir_all(&folder).map_err(|e| not_written(&folder, &e))?;
        refuse_links_in(&folder)
    }

    /// Takes a file away that [`Folder::write`] wrote, if it can be done.
    pub fn forget(&self, name: &str) {
        let _ = std::fs::remove_file(self.path.join(name));
    }

    /// Writes a file whole or not at all, for the user's eyes only. Nothing in
    /// a folder that goes at the end.
    pub fn write(&self, name: &str, content: &impl Serialize) -> std::io::Result<()> {
        if self.temporary.is_some() {
            return Ok(());
        }
        self.write_bytes(name, &serde_json::to_vec(content)?)
    }

    /// As [`Folder::write`], whatever becomes of the folder.
    pub fn write_bytes(&self, name: &str, content: &[u8]) -> std::io::Result<()> {
        let mut file = NamedTempFile::new_in(&self.path)?;
        file.write_all(content)?;
        file.persist(self.path.join(name))?;
        Ok(())
    }
}

/// What an earlier run left in `folder`, if it is not new.
fn state_in<S: Default + DeserializeOwned>(folder: &Path, name: &str) -> Result<S, String> {
    live::check_outside(folder)?;
    if is_new(folder) {
        return Ok(S::default());
    }
    refuse_links_in(folder)?;
    let state = folder.join(name);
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

/// What is written into a work folder must stay in it, and a link may lead to the photos
/// themselves. The work folder as a whole may be one: where it is was looked at.
fn refuse_link(path: &Path) -> Result<(), String> {
    match path.is_symlink() {
        true => Err(format!(
            "„{}“ ist ein Link. In einem Arbeitsordner darf keiner sein, nimm einen neuen Ordner.",
            path.display()
        )),
        false => Ok(()),
    }
}

fn refuse_links_in(folder: &Path) -> Result<(), String> {
    let unread = |e| format!("„{}“ lässt sich nicht lesen: {e}", folder.display());
    for entry in folder.read_dir().map_err(unread)? {
        refuse_link(&entry.map_err(unread)?.path())?;
    }
    Ok(())
}

/// What is finished of the photos.
#[derive(Default, Serialize, Deserialize)]
pub struct Judged {
    /// Without marks: these are of a model each.
    photos: Done,
    marks: BTreeMap<String, BTreeMap<Uuid, Option<Judgement>>>,
}

impl Judged {
    /// With the marks of this model only. A photo it failed at is judged again: it need
    /// not fail the next time. Without a model no mark counts, but what any model found
    /// unsuitable or gave no answer for stays out, and it is known what a model saw.
    pub fn done(&self, model: Option<&str>) -> Done {
        let mut done = self.photos.clone();
        match model {
            Some(name) => {
                done.marks = self.marks.get(name).cloned().unwrap_or_default();
                done.marks.retain(|_, mark| mark.is_some());
            }
            None => {
                let marks = || self.marks.values().flatten();
                let is_out = |mark: &Option<Judgement>| {
                    mark.is_none_or(|mark| mark.kind == Kind::Unsuitable)
                };
                done.marks.extend(marks().filter(|(_, mark)| is_out(mark)));
                let is_checked =
                    |mark: &Option<Judgement>| mark.is_none_or(|mark| mark.is_current());
                let checked = marks().filter(|(_, mark)| is_checked(mark));
                done.checked = checked.map(|(id, _)| *id).collect();
            }
        }
        done
    }

    /// As if this photo had never been there.
    pub fn forget(&mut self, photo: Uuid) {
        self.photos.measured.remove(&photo);
        self.photos.unreadable.remove(&photo);
        for marks in self.marks.values_mut() {
            marks.remove(&photo);
        }
    }

    pub fn keep(&mut self, model: Option<&str>, done: &Done) {
        self.photos = Done {
            marks: BTreeMap::new(),
            checked: BTreeSet::new(),
            ..done.clone()
        };
        if let Some(model) = model {
            let before = self.marks.entry(model.to_owned()).or_default();
            // Until it is judged again, it is still known as one the model failed at.
            before.retain(|_, mark| mark.is_none());
            before.extend(done.marks.iter().map(|(id, mark)| (*id, *mark)));
        }
    }
}
