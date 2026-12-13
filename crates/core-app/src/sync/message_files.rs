//! The files of messages and their parts on the disk: `chat/<account>/<SHA>`
//! inside the folder of the database, one for each content, and what a round
//! writes into their rows (`core_storage::MessageFile`).
//!
//! A file there never changes, and goes once no row of its account names it.
//! Three rules keep one that is needed from being removed. A file comes in
//! under a name of its own ([`Staged`]), without the lock of the app, as it
//! may be large. It gets its place ([`Staged::place`]) under the same hold
//! of that lock as the row that names it is written. And nothing is removed
//! but under that lock ([`remove_unnamed`]). So whoever removes sees either
//! neither the file nor its row, or both.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use core_storage::{MessageFile, Scope, Storage, StorageError, SyncMessage};
use core_sync::content::Attachment;
use core_sync::items::{FileRef, ROLE_FILE, sha_from_hex, sha_hex};
use uuid::Uuid;

use super::files::{hash_file, sha_of};
use crate::receive::sync_dir;

/// Folder of the files of messages, inside the folder of the database.
const CHAT_DIR: &str = "chat";
/// The extension of a file on its way in; its name is the id made then.
const STAGED: &str = "new";
/// How old a file on its way in must be to count as left over by a crash.
const LEFTOVER: Duration = Duration::from_secs(3600);

fn folder(data_dir: &Path, user: Uuid) -> PathBuf {
    data_dir.join(CHAT_DIR).join(user.to_string())
}

/// Where the file with this content of the messages of `user` lies.
pub(crate) fn path(data_dir: &Path, user: Uuid, sha256: &[u8; 32]) -> PathBuf {
    folder(data_dir, user).join(sha_hex(sha256))
}

/// The contents in the folder of `user`; none if it cannot be read.
pub(crate) fn on_disk(data_dir: &Path, user: Uuid) -> HashSet<[u8; 32]> {
    let Ok(entries) = fs::read_dir(folder(data_dir, user)) else {
        return HashSet::new();
    };
    let names = entries.flatten().map(|entry| entry.file_name());
    names
        .filter_map(|name| name.to_str().and_then(sha_from_hex))
        .collect()
}

/// A file on its way into the folder of an account. Without
/// [`Staged::place`] it goes when dropped.
pub(crate) struct Staged {
    folder: PathBuf,
    path: PathBuf,
}

impl Staged {
    fn new(data_dir: &Path, user: Uuid) -> io::Result<Staged> {
        let folder = folder(data_dir, user);
        fs::create_dir_all(&folder)?;
        let path = folder.join(format!("{}.{STAGED}", Uuid::now_v7()));
        Ok(Staged { folder, path })
    }

    /// From a file of the app that never changes: a hard link, or a copy
    /// where there can be none. The bytes of a source just written need
    /// [`Staged::last`].
    pub(crate) fn link(data_dir: &Path, user: Uuid, source: &Path) -> io::Result<Staged> {
        let staged = Staged::new(data_dir, user)?;
        if fs::hard_link(source, &staged.path).is_err() {
            staged.fill(source)?;
        }
        Ok(staged)
    }

    /// From any other file: a copy, as whoever has it may change it.
    pub(crate) fn copy(data_dir: &Path, user: Uuid, source: &Path) -> io::Result<Staged> {
        let staged = Staged::new(data_dir, user)?;
        staged.fill(source)?;
        Ok(staged)
    }

    pub(crate) fn write(data_dir: &Path, user: Uuid, bytes: &[u8]) -> io::Result<Staged> {
        let staged = Staged::new(data_dir, user)?;
        fs::write(&staged.path, bytes)?;
        staged.last()?;
        Ok(staged)
    }

    fn fill(&self, source: &Path) -> io::Result<()> {
        // Not `fs::copy`, which would take over that it is read-only.
        io::copy(&mut File::open(source)?, &mut File::create(&self.path)?)?;
        self.last()
    }

    /// Its bytes last through a power failure before a row names them.
    pub(super) fn last(&self) -> io::Result<()> {
        File::options().write(true).open(&self.path)?.sync_all()
    }

    /// Where it lies until it is placed. Whoever takes it away from there
    /// gives it another place.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// SHA-256 and size.
    pub(crate) fn hash(&self) -> io::Result<([u8; 32], u64)> {
        hash_file(&self.path)
    }

    /// Gives it its place, also over a file there, which has the same
    /// content. Under the lock of the app, held until its row is written.
    pub(crate) fn place(&self, sha256: &[u8; 32]) -> io::Result<()> {
        fs::rename(&self.path, self.folder.join(sha_hex(sha256)))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        // Nothing is left to remove once it has its place, unless the file
        // there was the same one: then renaming leaves both names.
        let _ = fs::remove_file(&self.path);
    }
}

/// The names in the folder of `user` last.
pub(crate) fn last(data_dir: &Path, user: Uuid) {
    let _ = sync_dir(&folder(data_dir, user));
}

/// Removes the files of `user` no row names any more. `storage` is the one
/// of the app under its lock and sees the entries of `user`; else nothing
/// is removed. Returns whether the folder was looked through, or is not there.
pub(crate) fn remove_unnamed(storage: &Storage, data_dir: &Path, user: Uuid) -> bool {
    if storage.scope() != Scope::Owner(user) {
        return false;
    }
    let entries = match fs::read_dir(folder(data_dir, user)) {
        Ok(entries) => entries,
        Err(e) => return e.kind() == io::ErrorKind::NotFound,
    };
    let Ok(named) = storage.message_file_shas() else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let sha256 = name.to_str().and_then(sha_from_hex);
        if sha256.is_some_and(|sha256| !named.contains(&sha256)) {
            let _ = fs::remove_file(entry.path());
        }
    }
    true
}

/// What a crash left in the folder of `user`: the files nothing names, and
/// those on their way in for more than an hour. Their age is that of their
/// name: a linked file is as old as its source. `storage` and what it
/// returns as for [`remove_unnamed`].
pub(super) fn sweep(storage: &Storage, data_dir: &Path, user: Uuid) -> bool {
    if !remove_unnamed(storage, data_dir, user) {
        return false;
    }
    let entries = match fs::read_dir(folder(data_dir, user)) {
        Ok(entries) => entries,
        Err(e) => return e.kind() == io::ErrorKind::NotFound,
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let began = name
            .to_str()
            .and_then(|name| name.strip_suffix(STAGED)?.strip_suffix('.'))
            .and_then(|id| Uuid::parse_str(id).ok()?.get_timestamp())
            .map(|at| Duration::new(at.to_unix().0, at.to_unix().1));
        if began.is_some_and(|began| now.saturating_sub(began) > LEFTOVER) {
            let _ = fs::remove_file(entry.path());
        }
    }
    true
}

/// Removes every file of `user`, with the folder.
pub(super) fn remove_all(data_dir: &Path, user: Uuid) {
    let _ = fs::remove_dir_all(folder(data_dir, user));
}

/// Whether this device fetches a file of `role` by itself: Base
/// (`fetch_all`) every one; Trail pictures, and photos and voice notes of
/// tours, but points and plans only when asked.
pub(crate) fn wanted(role: &str, fetch_all: bool) -> u8 {
    u8::from(fetch_all || role == ROLE_FILE)
}

/// The message `item` is, or is a part of.
pub(crate) fn message_of(storage: &Storage, item: Uuid) -> Result<SyncMessage, StorageError> {
    match storage.sync_message(item) {
        Err(StorageError::NotFound(_)) => {
            storage.sync_message(storage.sync_message_part(item)?.message)
        }
        found => found,
    }
}

/// Stores `file`; one of an item that is gone is nothing to store.
pub(super) fn put(storage: &mut Storage, file: &MessageFile) -> Result<(), StorageError> {
    match storage.put_message_file(file) {
        Err(StorageError::NotFound(_)) => Ok(()),
        stored => stored,
    }
}

/// The file rows of a message the server's state names `files` for: the one
/// its attachment has, if this version knows it.
pub(super) fn take_of_message(
    storage: &mut Storage,
    message: Uuid,
    attachment_json: Option<&str>,
    files: &[FileRef],
    fetch_all: bool,
) -> Result<(), StorageError> {
    let attachment = attachment_json.and_then(|json| serde_json::from_str::<Attachment>(json).ok());
    match attachment.and_then(|attachment| attachment.role()) {
        Some(role) => take(storage, message, role, files, fetch_all, false),
        None => Ok(()),
    }
}

/// Brings the row of the file `role` of `item` in line with what the
/// server's state names among `files`. The same file: only whether the
/// server has it. A new one is wanted as this device wants such files, or
/// held at once if a message here has the same content.
pub(super) fn take(
    storage: &mut Storage,
    item: Uuid,
    role: &str,
    files: &[FileRef],
    fetch_all: bool,
    large: bool,
) -> Result<(), StorageError> {
    let Some(named) = files.iter().find(|file| file.role == role) else {
        return Ok(());
    };
    // Refused before: see `entry::well_formed_files`.
    let Some(sha256) = sha_from_hex(&named.sha256) else {
        return Ok(());
    };
    let file = match storage.message_file(item, role)? {
        Some(row) if row.sha256 == sha256 => {
            if row.at_server == named.present {
                return Ok(());
            }
            MessageFile {
                at_server: named.present,
                ..row
            }
        }
        _ => {
            let same = storage.message_files_by_sha(&sha256)?;
            MessageFile {
                item,
                role: role.to_owned(),
                sha256,
                size: named.size,
                held: same
                    .iter()
                    .any(|row| row.held && !row.failed && row.size == named.size),
                at_server: named.present,
                wanted: wanted(role, fetch_all),
                failed: false,
                large,
            }
        }
    };
    put(storage, &file)
}

/// The server's answer to an entry of a message or part: which of its files it has.
pub(super) fn note_present(
    storage: &mut Storage,
    item: Uuid,
    files: &[FileRef],
) -> Result<(), StorageError> {
    for named in files {
        let Some(row) = storage.message_file(item, &named.role)? else {
            continue;
        };
        if sha_from_hex(&named.sha256) == Some(row.sha256) && row.at_server != named.present {
            let file = MessageFile {
                at_server: named.present,
                ..row
            };
            put(storage, &file)?;
        }
    }
    Ok(())
}

/// Whether the file at `path` has the content `sha256`; `None` if that
/// cannot be told now, as it is there but cannot be read.
pub(super) fn is_whole(path: &Path, sha256: &[u8; 32]) -> Option<bool> {
    match hash_file(path) {
        Ok((found, _)) => Some(&found == sha256),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

/// A staged file of `bytes` with its SHA-256 and size.
pub(crate) fn stage_bytes(
    data_dir: &Path,
    user: Uuid,
    bytes: &[u8],
) -> io::Result<(Staged, [u8; 32], u64)> {
    let staged = Staged::write(data_dir, user, bytes)?;
    Ok((staged, sha_of(bytes), bytes.len() as u64))
}
