//! Small pictures of faces, in the data folder: `photo-faces/<id>.jpg`. Unlike
//! previews they cannot always be made again: the photo may be gone.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::LibraryError;
use crate::preview::Made;

const DIR: &str = "photo-faces";
/// In it: those not yet in their place. What a crash leaves there goes at the next start.
const NEW: &str = "new";

fn unwritable(error: io::Error) -> LibraryError {
    LibraryError::Unwritable(error.kind())
}

/// The folder of the pictures.
pub(crate) struct FacePictures(PathBuf);

impl FacePictures {
    pub fn open(data_dir: &Path) -> FacePictures {
        let dir = data_dir.join(DIR);
        let _ = fs::remove_dir_all(dir.join(NEW));
        FacePictures(dir)
    }

    fn path(&self, face: Uuid) -> PathBuf {
        self.0.join(format!("{face}.jpg"))
    }

    /// Its file, if there is one that is not empty.
    pub fn find(&self, face: Uuid) -> Option<PathBuf> {
        let path = self.path(face);
        let is_there = fs::metadata(&path).is_ok_and(|meta| meta.len() > 0);
        is_there.then_some(path)
    }

    /// `None` for an empty picture.
    pub fn make(&self, picture: &[u8]) -> Result<Option<Made>, LibraryError> {
        if picture.is_empty() {
            return Ok(None);
        }
        let made = Made::write(&self.0.join(NEW), picture);
        made.map(Some).map_err(unwritable)
    }

    pub fn put(&self, face: Uuid, made: &Made) -> Result<(), LibraryError> {
        made.put(&self.path(face)).map_err(unwritable)
    }

    pub fn remove(&self, face: Uuid) {
        let _ = fs::remove_file(self.path(face));
    }

    /// Whose pictures are there. Files with other names are not ours.
    pub fn faces(&self) -> Vec<Uuid> {
        let Ok(files) = fs::read_dir(&self.0) else {
            return Vec::new();
        };
        let names = files.filter_map(|file| file.ok()?.file_name().into_string().ok());
        names
            .filter_map(|name| Uuid::try_parse(name.strip_suffix(".jpg")?).ok())
            .collect()
    }
}
