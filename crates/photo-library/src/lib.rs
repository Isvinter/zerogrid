//! Photo folders the user named, their photos and what these show, in a
//! database of its own: `photos.sqlite`. Nothing is ever written in a folder.
//!
//! A photo is its content, not its path: files with the same bytes are one
//! photo, also across the folders of an account. Every entry has an owner, and
//! every query names it.
//!
//! The faces on the photos of folders and tours are here too, with the persons
//! the user named and what they said of each face.

mod date;
mod face_pictures;
mod people;
mod preview;
mod read;
mod store;

use std::fmt;
use std::io;
use std::path::PathBuf;

use thiserror::Error;
use uuid::Uuid;

pub use people::{Group, Limits, Named, People, Standing, sort_out};
pub use read::{ReadEnd, ReadProgress, Seen, print_of};
pub use store::{
    Answer, Before, Content, FacePlace, FaceRow, Library, NewFace, Person, Reachable, TourPrint,
    Verdict, Whom,
};

/// Whose folders and photos; `None`: of this device, without an account.
pub type Owner = Option<Uuid>;

/// Without paths and values: SQLite names the file in some of its messages.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum LibraryError {
    /// The extended result code of SQLite; `None` if a value could not be read.
    #[error("database error {code:?}")]
    Database { code: Option<i32> },
    #[error(
        "database has schema version {found}, this app supports up to {supported}; \
         it was written by a newer version"
    )]
    SchemaTooNew { found: u32, supported: u32 },
    #[error("the folder is in a known one, contains one or is known itself")]
    Nested,
    #[error("there is no such folder on the disk")]
    NoFolder,
    #[error("no such folder in the library")]
    NotFound,
    /// Its path was changed while it was read; nothing was stored.
    #[error("the folder was moved meanwhile")]
    Moved,
    #[error("the file is a database of something else")]
    Foreign,
    #[error("a name has 1 to 60 characters, and none that control the output")]
    BadName,
    /// Turned off, maybe while faces were searched; nothing was stored.
    #[error("no faces are kept for this owner")]
    FacesOff,
    #[error("the picture of a face cannot be written: {0:?}")]
    Unwritable(io::ErrorKind),
}

impl From<rusqlite::Error> for LibraryError {
    fn from(error: rusqlite::Error) -> Self {
        let code = error.sqlite_error().map(|e| e.extended_code);
        LibraryError::Database { code }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Folder {
    pub id: Uuid,
    pub path: PathBuf,
    /// When it was last read to the end; `None` also after it was moved.
    pub read_at_ms: Option<i64>,
    pub state: FolderState,
    /// Photos with a file here that is not missing.
    pub photos: usize,
    /// Photos whose file here is missing, or now has other content, and that
    /// have no other file. Known after a reading that could open everything.
    pub missing: usize,
    pub left_out: LeftOut,
}

/// Without the path, which is private.
impl fmt::Debug for Folder {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Folder")
            .field("id", &self.id)
            .field("read_at_ms", &self.read_at_ms)
            .field("state", &self.state)
            .field("photos", &self.photos)
            .field("missing", &self.missing)
            .field("left_out", &self.left_out)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderState {
    Ready,
    /// Not connected when it was last looked at. Its photos stay.
    Away,
}

/// Files of a folder that are no photos of the library.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftOut {
    pub videos: usize,
    pub raw: usize,
    pub links: usize,
    pub unreadable: usize,
}

/// When a photo was taken, in local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    pub local_ms: i64,
    /// From a file name.
    pub day_only: bool,
}

#[derive(Clone, PartialEq)]
pub struct LibraryPhoto {
    pub id: Uuid,
    /// Those with a file of it that is not missing; at least one.
    pub folders: Vec<Uuid>,
    /// SHA-256 of the content.
    pub print: [u8; 32],
    pub taken: Option<Taken>,
    /// Latitude and longitude.
    pub place: Option<[f64; 2]>,
    pub label: Option<Label>,
}

/// Without place, time and print, which are private.
impl fmt::Debug for LibraryPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("LibraryPhoto")
            .field("id", &self.id)
            .field("folders", &self.folders.len())
            .field("has_time", &self.taken.is_some())
            .field("has_place", &self.place.is_some())
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

/// What a photo shows, as a model on this computer described it.
#[derive(Clone, PartialEq, Eq)]
pub struct Label {
    /// Name of the kind, such as `landscape`; the library takes any.
    pub kind: String,
    /// How many people are clearly to be seen.
    pub people: u32,
    pub words: Vec<String>,
    pub sentence: String,
    /// The model that described it.
    pub model: String,
    /// Version of the request to the model.
    pub version: u32,
    pub made_at_ms: i64,
}

/// Without what it says of a photo, which is private.
impl fmt::Debug for Label {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Label")
            .field("kind", &self.kind)
            .field("people", &self.people)
            .field("words", &self.words.len())
            .field("sentence_chars", &self.sentence.chars().count())
            .field("model", &self.model)
            .field("version", &self.version)
            .field("made_at_ms", &self.made_at_ms)
            .finish()
    }
}
