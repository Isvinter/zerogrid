//! The original IGC files of the recordings. They are never changed, and only
//! deleted once their recording is.
//!
//! A file comes before the row of its recording and goes after that is
//! deleted. One without a row stays: the database may have been lost, or be
//! an older one. A later import of the same file, or the newer database,
//! finds it again. Only the import that added a file removes it if it fails.
//!
//! Whoever makes a recording live checks in the same transaction that its
//! file is there. Whoever deletes originals does so in a transaction, too
//! ([`remove_unused`], [`sweep`]). So neither can come between the steps of
//! the other, not even from another app with the same folder.
//!
//! `Shared::flight_files` is held by whoever reads or changes the files or
//! the rows of recordings. It is taken before `Shared::inner`, never after it.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use core_storage::{RecordingRow, Storage};
use uuid::Uuid;

use crate::AppError;
use crate::app::Shared;
use crate::receive::sync_dir;
use crate::transfer::wire::{parse_id, sha256};

/// Folder of the original files, next to the database: `<recording>.igc`, and
/// `<recording>.igc.<unique>.part` while one is written.
pub const FLIGHTS_DIR: &str = "flights";
pub use core_transfer::MAX_IGC_BYTES;

fn path(data_dir: &Path, id: Uuid) -> PathBuf {
    data_dir.join(FLIGHTS_DIR).join(format!("{id}.igc"))
}

pub(super) fn file_error(what: impl std::fmt::Display, error: &io::Error) -> AppError {
    AppError::FlightFile(format!("{what}: {error}"))
}

/// Reads at most one byte more than a file may have.
pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let file = File::open(path)?;
    file.take(MAX_IGC_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Writes an original, in place of what is there under its name. It lasts
/// through a power failure once this returns. After an error either the old
/// or the new file is there.
pub(crate) fn store(data_dir: &Path, id: Uuid, bytes: &[u8]) -> Result<(), AppError> {
    let dir = data_dir.join(FLIGHTS_DIR);
    let path = path(data_dir, id);
    let temp = dir.join(format!("{id}.igc.{}.part", Uuid::now_v7().simple()));
    let write = || {
        fs::create_dir_all(&dir)?;
        let mut out = File::create_new(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&temp, &path)?;
        sync_dir(&dir)?;
        // The folder itself may be new. An empty path is the current folder.
        let parent = Some(data_dir).filter(|dir| !dir.as_os_str().is_empty());
        sync_dir(parent.unwrap_or(Path::new(".")))
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&temp);
        file_error(id, &e)
    })
}

/// Makes an original that is there last through a power failure, with its
/// name in the folder. A file that was written before may still be in a
/// cache only, for example after a crash of another app.
pub(crate) fn make_lasting(data_dir: &Path, id: Uuid) -> Result<(), AppError> {
    let sync = || {
        // Elsewhere than on Unix only a file opened for writing can be synced.
        let file = File::options()
            .read(true)
            .write(!cfg!(unix))
            .open(path(data_dir, id))?;
        file.sync_all()?;
        sync_dir(&data_dir.join(FLIGHTS_DIR))
    };
    sync().map_err(|e| file_error(id, &e))
}

/// The original of a recording, exactly as it was imported.
pub(crate) fn load(data_dir: &Path, row: &RecordingRow) -> Result<Vec<u8>, AppError> {
    let bytes = read(&path(data_dir, row.id)).map_err(|e| file_error(row.id, &e))?;
    if sha256(&bytes) != row.sha256 {
        return Err(AppError::FlightFile(format!("{} was changed", row.id)));
    }
    Ok(bytes)
}

/// Writes a copy of an original to `target`, in place of a file there, but
/// never into the folder of the originals, whatever links lead there. After
/// an error what was there before is still there, and nothing else.
pub(super) fn export(data_dir: &Path, target: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let failed = |e: io::Error| AppError::Export(format!("{}: {e}", target.display()));
    let name = target.file_name();
    let name = name.ok_or_else(|| failed(io::ErrorKind::InvalidInput.into()))?;
    // An empty path is the current folder.
    let parent = target.parent().filter(|dir| !dir.as_os_str().is_empty());
    let parent = parent.unwrap_or(Path::new(".")).canonicalize();
    let parent = parent.map_err(failed)?;
    let target = parent.join(name);
    // A link that leads nowhere is refused, as it could lead there.
    let existing = match target.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        found => Some(found.and_then(|_| target.canonicalize()).map_err(failed)?),
    };
    let originals = data_dir.join(FLIGHTS_DIR).canonicalize().map_err(failed)?;
    let is_original = |path: &Path| path.starts_with(&originals);
    if is_original(&target) || existing.as_deref().is_some_and(is_original) {
        return Err(AppError::FlightExportFolder);
    }
    // A name of its own, as a long one may have no room for an addition.
    let temp = parent.join(format!("{}.part", Uuid::now_v7().simple()));
    let write = || {
        let mut out = File::create_new(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&temp, &target)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&temp);
        failed(e)
    })
}

/// Whether anything is there under the name of an original.
pub(crate) fn exists(data_dir: &Path, id: Uuid) -> bool {
    path(data_dir, id).symlink_metadata().is_ok()
}

/// The size of the original of a recording, if it is there as the file of
/// `sha256`: neither missing, nor changed, nor cut short.
pub(crate) fn verified_size(data_dir: &Path, id: Uuid, sha256: &[u8; 32]) -> Option<u64> {
    let bytes = read(&path(data_dir, id)).ok()?;
    let fits =
        bytes.len() as u64 <= MAX_IGC_BYTES && &crate::transfer::wire::sha256(&bytes) == sha256;
    fits.then_some(bytes.len() as u64)
}

/// The size of the original of a recording, if it is a file there.
pub(crate) fn size(data_dir: &Path, id: Uuid) -> Option<u64> {
    let meta = fs::symlink_metadata(path(data_dir, id)).ok()?;
    meta.is_file().then_some(meta.len())
}

/// Deletes those of the originals whose recordings are deleted or have no row,
/// so only for a flight that was deleted or a file that a failed import added.
/// Not inside a transaction. After an error the files stay. The recordings of
/// every owner count, whatever the scope: a file is one recording's, and the
/// same file may be refused for another account.
pub(crate) fn remove_unused(data_dir: &Path, storage: &mut Storage, ids: &[Uuid]) {
    if ids.is_empty() {
        return;
    }
    let _ = storage.transaction(|storage| {
        let states = storage.recording_states_of_all_owners()?;
        for id in ids.iter().filter(|id| states.get(id) != Some(&false)) {
            let _ = fs::remove_file(path(data_dir, *id));
        }
        Ok::<_, AppError>(())
    });
}

/// Deletes the originals whose recordings are deleted and the unfinished
/// files, but none without a row, and nothing at all unless the states of all
/// recordings can be read. To be called inside a transaction. Goes on after
/// an error with one file. Sees the recordings of every owner, whatever the
/// scope, also while nobody is signed in.
pub(crate) fn sweep(data_dir: &Path, storage: &Storage) -> Result<(), AppError> {
    let files = match fs::read_dir(data_dir.join(FLIGHTS_DIR)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        files => files.map_err(|e| file_error(FLIGHTS_DIR, &e))?,
    };
    let states = storage.recording_states_of_all_owners()?;
    let mut result = Ok(());
    for file in files {
        let swept = file.and_then(|file| {
            let name = file.file_name();
            let name = name.to_str().unwrap_or_default();
            let deleted = original_of(name).is_some_and(|id| states.get(&id) == Some(&true));
            // Not a folder, nor what a link points to.
            if (deleted || is_part(name)) && file.file_type()?.is_file() {
                fs::remove_file(file.path())?;
            }
            Ok(())
        });
        if let Err(e) = swept {
            result = Err(file_error(FLIGHTS_DIR, &e));
        }
    }
    result
}

fn original_of(name: &str) -> Option<Uuid> {
    parse_id(name.strip_suffix(".igc")?)
}

fn is_part(name: &str) -> bool {
    let parts = name
        .strip_suffix(".part")
        .and_then(|name| name.rsplit_once('.'));
    parts.is_some_and(|(original, unique)| {
        original_of(original).is_some()
            && Uuid::try_parse(unique).is_ok_and(|id| id.simple().to_string() == unique)
    })
}

impl Shared {
    /// Sweeps when the app is opened; what goes wrong is only reported.
    pub(crate) fn sweep_flight_files(&self) {
        let _files = self.flight_files();
        if !self.data_dir.join(FLIGHTS_DIR).exists() {
            return;
        }
        let swept = self
            .inner()
            .storage
            .transaction(|storage| sweep(&self.data_dir, storage));
        if let Err(aborted) = swept {
            let message = format!("could not clean up the flight files: {}", aborted.error);
            self.listener.on_error(&message);
        }
    }
}
