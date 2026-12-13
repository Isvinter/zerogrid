//! What a sync round needs of the place where a device keeps its entries and
//! files. The round touches the store only through these short calls and
//! never holds one across a request to the server.

use std::collections::HashSet;
use std::io::{Read, Seek};
use std::path::PathBuf;

use thiserror::Error;
use uuid::Uuid;

use crate::items::{FileRef, Item, ServerItem};

/// The largest file the server takes; it refuses larger ones.
pub const MAX_FILE_BYTES: u64 = 1 << 30;

/// A failure of the store. Never holds a secret.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("local store: {0}")]
pub struct StoreError(pub String);

/// What the store knows of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalState {
    pub rev: i64,
    /// `rev` is beyond what the server has.
    pub changed: bool,
    pub updated_at_ms: i64,
}

/// An entry with local changes, as it goes to the server.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalItem {
    pub item: Item,
    pub rev: i64,
}

/// The outcome of `Store::take`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Took {
    Done,
    /// The entry changed since `seen`; nothing was written.
    Changed,
    /// Not for this device (unknown kind or format, parent gone); nothing was written.
    Skipped,
    /// A deleted entry lives again; what hangs on it must be fetched anew.
    Revived,
}

/// A file to move in either direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileJob {
    pub sha256: [u8; 32],
    pub size: u64,
    /// Photos and voice notes; points are small.
    pub large: bool,
    /// The user asked for this file; goes over mobile data too.
    pub force: bool,
}

pub trait Store {
    fn cursor(&mut self) -> Result<i64, StoreError>;
    fn set_cursor(&mut self, seq: i64) -> Result<(), StoreError>;
    fn state(&mut self, kind: &str, id: Uuid) -> Result<Option<LocalState>, StoreError>;
    /// Takes the server's state as synchronised if the entry's `rev` is still `seen` (`None`: absent).
    fn take(&mut self, item: &ServerItem, seen: Option<i64>) -> Result<Took, StoreError>;
    /// Everything the server has was taken, and nothing of this round was
    /// sent yet. Called once in each round, never after a pull that failed.
    fn pulled(&mut self) -> Result<(), StoreError> {
        Ok(())
    }
    /// Entries with local changes, parents before children, without those in `skip`.
    fn changed(&mut self, limit: usize, skip: &HashSet<Uuid>)
    -> Result<Vec<LocalItem>, StoreError>;
    /// `item`, read by `changed`, is about to go into a request; from here
    /// on the server may have it although no answer says so. `false`: it must
    /// not go any more and is left out.
    fn offer(&mut self, _item: &Item) -> Result<bool, StoreError> {
        Ok(true)
    }
    /// The server has `rev` of this entry; `files` tell which of its files it holds.
    fn accepted(
        &mut self,
        kind: &str,
        id: Uuid,
        rev: i64,
        files: &[FileRef],
    ) -> Result<(), StoreError>;
    fn rejected(&mut self, kind: &str, id: Uuid, rev: i64, reason: &str) -> Result<(), StoreError>;
    /// The entries of this round went both ways; its files follow.
    fn entries_done(&mut self) {}
    /// Asked between two files, once one of this round is done with: whether
    /// another round is wanted at once. Then this one ends well with the
    /// files that are left, and the next goes on with them.
    fn round_wanted(&mut self) -> bool {
        false
    }
    /// Files this device holds and the server lacks, without those in `skip`.
    /// Never a file above `MAX_FILE_BYTES`: the store marks such a file as a
    /// problem itself.
    fn uploads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError>;
    fn open_file(&mut self, sha256: &[u8; 32]) -> Result<Box<dyn ReadSeek>, StoreError>;
    fn uploaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
    /// The local bytes do not match (any more) or cannot be read.
    fn upload_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
    /// Files this device wants and the server holds, without those in `skip`.
    fn downloads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError>;
    /// Where a download of this file is kept until it is complete; survives a restart.
    fn part_path(&mut self, sha256: &[u8; 32]) -> Result<PathBuf, StoreError>;
    /// The checked file lies at `part_path`; the store puts it where it belongs.
    fn downloaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
    fn download_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
}

/// The local bytes of a file, read for an upload.
pub trait ReadSeek: Read + Seek + Send {}

impl<T: Read + Seek + Send> ReadSeek for T {}
