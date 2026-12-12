//! The files of users, stored by their SHA-256:
//! `<data>/files/<user>/<aa>/<sha256>` once complete and
//! `<data>/incoming/<user>/<sha256>.part` while an upload runs.
//!
//! The database lock is held for short steps only, never while a file is
//! hashed or copied. Moving a file in place and writing its row happen under
//! the lock, so `cleanup` never sees one without the other.
//!
//! Files of messages reach other users by `Files::deliver` (`deliveries`).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_sync::items::{FileState, sha_from_hex, sha_hex};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::access::{Access, allowed};
use crate::accounts::Caller;
use crate::db::Db;
use crate::deliveries::{owes, settle_unneeded};
use crate::items::{renumber_naming, update_need};
use crate::library::{file_len, free_bytes, hash_and_sync, sync_dir};

/// Bytes of one file at most.
pub const MAX_FILE_BYTES: u64 = 1 << 30;
/// How long a file without a living item is kept.
pub const KEEP_UNUSED_MS: i64 = 30 * 24 * 3600 * 1000;
/// How long a begun upload is kept.
pub const KEEP_INCOMING_MS: i64 = 7 * 24 * 3600 * 1000;

/// Free bytes that must be left on the disk besides a new file.
pub(crate) const RESERVE_BYTES: u64 = 1 << 30;

const FILES: &str = "files";
const INCOMING: &str = "incoming";
const PART: &str = ".part";
/// A copy on its way to a recipient, in the recipient's folder of `incoming`.
const COPY: &str = ".copy";

#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    #[error("forbidden")]
    Forbidden,
    #[error("no such file")]
    NotFound,
    #[error("the file is too large")]
    TooLarge,
    #[error("wrong offset: {received} bytes received")]
    WrongOffset { received: u64 },
    #[error("the file is incomplete: {received} bytes received")]
    Incomplete { received: u64 },
    #[error("the file does not match its SHA-256")]
    Checksum,
    #[error("not enough free space")]
    NoSpace,
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
}

/// The files of all users in `<data>`.
pub struct Files {
    pub(crate) db: Arc<Db>,
    pub(crate) data: PathBuf,
    /// The uploads being appended to, as user and SHA. Never the database lock.
    appending: Arc<Mutex<HashSet<(Uuid, String)>>>,
    /// Held while a `.copy` file is in use. Taken before the database lock,
    /// never while holding it.
    copying: Mutex<()>,
    /// Runs once in `commit` between checking the file and taking the lock
    /// again. Only tests set it, to change the upload in that moment.
    after_commit_check: Mutex<Option<CommitHook>>,
}

/// See [`Files::after_commit_check`].
type CommitHook = Box<dyn FnOnce(&Files) + Send>;

/// The right to append to one upload, from the offset check until dropped.
/// Another append to the same upload meanwhile is a wrong offset.
#[derive(Debug)]
pub struct Append {
    /// The `.part` file to append to.
    pub path: PathBuf,
    /// Bytes that may still come.
    pub remaining: u64,
    appending: Arc<Mutex<HashSet<(Uuid, String)>>>,
    key: (Uuid, String),
}

impl Drop for Append {
    fn drop(&mut self) {
        self.appending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.key);
    }
}

/// Sizes are at most `MAX_FILE_BYTES` and fit.
pub(crate) fn sql_size(size: u64) -> i64 {
    i64::try_from(size).unwrap_or(i64::MAX)
}

/// Removes a file; one that is not there is fine.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Makes a file just put into `dir` of `files` last; for a new folder, its
/// parents as well.
pub(crate) fn sync_dirs(dir: &Path, new_dir: bool) -> io::Result<()> {
    sync_dir(dir)?;
    if new_dir {
        for parent in dir.ancestors().skip(1).take(3) {
            sync_dir(parent)?;
        }
    }
    Ok(())
}

/// The size of the user's complete file.
pub(crate) fn complete_size(
    conn: &Connection,
    user: Uuid,
    hex: &str,
) -> rusqlite::Result<Option<u64>> {
    conn.prepare_cached("SELECT size FROM files WHERE user_id = ?1 AND sha256 = ?2")?
        .query_row(params![user, hex], |r| {
            Ok(u64::try_from(r.get::<_, i64>(0)?).unwrap_or(0))
        })
        .optional()
}

/// The announced size of the user's begun upload.
fn incoming_size(conn: &Connection, user: Uuid, hex: &str) -> rusqlite::Result<Option<u64>> {
    conn.query_row(
        "SELECT size FROM incoming WHERE user_id = ?1 AND sha256 = ?2",
        params![user, hex],
        |r| Ok(u64::try_from(r.get::<_, i64>(0)?).unwrap_or(0)),
    )
    .optional()
}

/// The entries of `dir` as name and path; none if it does not exist.
fn entries(dir: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let list = match fs::read_dir(dir) {
        Ok(list) => list,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for entry in list {
        let entry = entry?;
        if let Some(name) = entry.file_name().to_str() {
            found.push((name.to_owned(), entry.path()));
        }
    }
    Ok(found)
}

/// `name` if it is a SHA-256 as the server writes it.
fn sha_name(name: &str) -> Option<&str> {
    sha_from_hex(name)
        .is_some_and(|sha| sha_hex(&sha) == name)
        .then_some(name)
}

impl Files {
    pub fn new(db: Arc<Db>, data: &Path) -> Files {
        Files {
            db,
            data: data.to_path_buf(),
            appending: Arc::default(),
            copying: Mutex::new(()),
            after_commit_check: Mutex::new(None),
        }
    }

    pub(crate) fn file_path(&self, user: Uuid, hex: &str) -> PathBuf {
        self.data
            .join(FILES)
            .join(user.to_string())
            .join(&hex[..2])
            .join(hex)
    }

    fn part_path(&self, user: Uuid, hex: &str) -> PathBuf {
        self.data
            .join(INCOMING)
            .join(user.to_string())
            .join(format!("{hex}{PART}"))
    }

    pub(crate) fn copy_path(&self, user: Uuid, hex: &str) -> PathBuf {
        self.data
            .join(INCOMING)
            .join(user.to_string())
            .join(format!("{hex}{COPY}"))
    }

    /// The right to use `.copy` files, for one at a time.
    pub(crate) fn copying(&self) -> MutexGuard<'_, ()> {
        self.copying.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Begins or continues an upload. `complete` if the user has the file already.
    pub fn begin(
        &self,
        caller: &Caller,
        sha: [u8; 32],
        size: u64,
        now_ms: i64,
    ) -> Result<FileState, FilesError> {
        let user = caller.user.id;
        if !allowed(caller, user, Access::Write) {
            return Err(FilesError::Forbidden);
        }
        if size > MAX_FILE_BYTES {
            return Err(FilesError::TooLarge);
        }
        let hex = sha_hex(&sha);
        let part = self.part_path(user, &hex);
        let conn = self.db.lock();
        if let Some(size) = complete_size(&conn, user, &hex)? {
            return Ok(FileState {
                received: size,
                complete: true,
            });
        }
        if free_bytes(&self.data)? < size.saturating_add(RESERVE_BYTES) {
            return Err(FilesError::NoSpace);
        }
        let same = incoming_size(&conn, user, &hex)? == Some(size);
        let mut received = if same { file_len(&part)? } else { 0 };
        if !same || received > size || !part.is_file() {
            // Another size, a leftover without its row, too many bytes or a
            // `.part` lost after a crash: start over.
            received = 0;
            if let Some(dir) = part.parent() {
                fs::create_dir_all(dir)?;
            }
            File::create(&part)?;
        }
        if !same {
            conn.execute(
                "INSERT INTO incoming (user_id, sha256, size, started_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (user_id, sha256) DO UPDATE SET
                     size = excluded.size, started_at = excluded.started_at",
                params![user, hex, sql_size(size), now_ms],
            )?;
        }
        Ok(FileState {
            received,
            complete: false,
        })
    }

    /// The `.part` file to append to at `offset`, which must be its length,
    /// and how many bytes may still come. See `claim_append`.
    pub fn append_target(
        &self,
        caller: &Caller,
        sha: [u8; 32],
        offset: u64,
    ) -> Result<(PathBuf, u64), FilesError> {
        let append = self.claim_append(caller, sha, offset)?;
        Ok((append.path.clone(), append.remaining))
    }

    /// `append_target` that keeps the upload to itself until the returned
    /// `Append` is dropped: an append of another device at the same time
    /// gets `WrongOffset` instead of writing too.
    pub fn claim_append(
        &self,
        caller: &Caller,
        sha: [u8; 32],
        offset: u64,
    ) -> Result<Append, FilesError> {
        let user = caller.user.id;
        if !allowed(caller, user, Access::Write) {
            return Err(FilesError::Forbidden);
        }
        let hex = sha_hex(&sha);
        let part = self.part_path(user, &hex);
        let size = incoming_size(&self.db.lock(), user, &hex)?.ok_or(FilesError::NotFound)?;
        let key = (user, hex);
        let claimed = self
            .appending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.clone());
        if !claimed {
            let received = file_len(&part)?;
            return Err(FilesError::WrongOffset { received });
        }
        // From here on, also on an error, dropping `append` gives the upload free again.
        let mut append = Append {
            path: part,
            remaining: 0,
            appending: self.appending.clone(),
            key,
        };
        let received = file_len(&append.path)?;
        append.remaining = size.saturating_sub(received);
        if offset != received {
            return Err(FilesError::WrongOffset { received });
        }
        Ok(append)
    }

    /// Checks size and SHA-256, moves the file in place, bumps the numbers of the items that name it.
    /// `true` if items got a new number, so the caller's devices have news.
    pub fn commit(&self, caller: &Caller, sha: [u8; 32], now_ms: i64) -> Result<bool, FilesError> {
        let user = caller.user.id;
        if !allowed(caller, user, Access::Write) {
            return Err(FilesError::Forbidden);
        }
        let hex = sha_hex(&sha);
        let part = self.part_path(user, &hex);
        let target = self.file_path(user, &hex);
        let size = {
            let conn = self.db.lock();
            if complete_size(&conn, user, &hex)?.is_some() {
                return Ok(false);
            }
            incoming_size(&conn, user, &hex)?.ok_or(FilesError::NotFound)?
        };

        // Without the lock: hashing a large file takes a while.
        let received = file_len(&part)?;
        if received < size {
            return Err(FilesError::Incomplete { received });
        }
        let wrong = received > size || hash_and_sync(&part)? != hex;
        let hook = self
            .after_commit_check
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(hook) = hook {
            hook(self);
        }
        if wrong {
            let conn = self.db.lock();
            let removed = conn.execute(
                "DELETE FROM incoming WHERE user_id = ?1 AND sha256 = ?2 AND size = ?3",
                params![user, hex, sql_size(size)],
            )?;
            // Begun again with another size meanwhile: that `.part` is new.
            if removed > 0 {
                remove(&part)?;
            }
            return Err(FilesError::Checksum);
        }
        let Some(dir) = target.parent() else {
            return Err(io::Error::other("a file without a folder").into());
        };
        let new_dir = !dir.is_dir();
        fs::create_dir_all(dir)?;

        let mut conn = self.db.lock();
        if complete_size(&conn, user, &hex)?.is_some() {
            // Another device committed the same upload meanwhile.
            return Ok(false);
        }
        if incoming_size(&conn, user, &hex)? != Some(size) {
            return Err(FilesError::NotFound);
        }
        fs::rename(&part, &target)?;
        sync_dirs(dir, new_dir)?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM incoming WHERE user_id = ?1 AND sha256 = ?2",
            params![user, hex],
        )?;
        tx.execute(
            "INSERT INTO files (user_id, sha256, size, complete_at, unneeded_since)
             VALUES (?1, ?2, ?3, ?4, NULL)",
            params![user, hex, sql_size(size), now_ms],
        )?;
        update_need(&tx, user, &hex, now_ms)?;
        // The other devices learn through `changes` that the file is here.
        let renumbered = renumber_naming(&tx, user, &hex)?;
        tx.commit()?;
        Ok(renumbered)
    }

    /// Runs `hook` once in the next `commit`, after the file was checked and
    /// before the lock is taken again. For tests.
    #[doc(hidden)]
    pub fn after_commit_check(&self, hook: impl FnOnce(&Files) + Send + 'static) {
        *self
            .after_commit_check
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(hook));
    }

    pub fn open(&self, caller: &Caller, sha: [u8; 32]) -> Result<(File, u64), FilesError> {
        let user = caller.user.id;
        if !allowed(caller, user, Access::Read) {
            return Err(FilesError::Forbidden);
        }
        let hex = sha_hex(&sha);
        let size = complete_size(&self.db.lock(), user, &hex)?.ok_or(FilesError::NotFound)?;
        match File::open(self.file_path(user, &hex)) {
            Ok(file) => Ok((file, size)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(FilesError::NotFound),
            Err(e) => Err(e.into()),
        }
    }

    /// Removes files without a living item for 30 days and uploads begun 7
    /// days ago. A file that is still owed to somebody stays until it is
    /// delivered; what nobody needs any more is not owed any longer.
    pub fn cleanup(&self, now_ms: i64) -> Result<(), FilesError> {
        // Debts left over only keep files longer: the rest goes on.
        if let Err(e) = settle_unneeded(&self.db.lock()) {
            eprintln!("zerogrid-server: settling of deliveries failed: {e}");
        }
        let unused_before = now_ms.saturating_sub(KEEP_UNUSED_MS);
        let unused: Vec<(Uuid, String)> = self
            .db
            .lock()
            .prepare("SELECT user_id, sha256 FROM files WHERE unneeded_since <= ?1")?
            .query_map([unused_before], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (user, hex) in unused {
            // Row first, then file; an item pushed meanwhile keeps both.
            let conn = self.db.lock();
            // One lost on the disk pays no debt; without its row it can be uploaded again.
            if owes(&conn, user, &hex)? && self.file_path(user, &hex).is_file() {
                continue;
            }
            let removed = conn.execute(
                "DELETE FROM files WHERE user_id = ?1 AND sha256 = ?2 AND unneeded_since <= ?3",
                params![user, hex, unused_before],
            )?;
            if removed > 0 {
                remove(&self.file_path(user, &hex))?;
            }
        }

        let begun_before = now_ms.saturating_sub(KEEP_INCOMING_MS);
        let stale: Vec<(Uuid, String)> = self
            .db
            .lock()
            .prepare("SELECT user_id, sha256 FROM incoming WHERE started_at <= ?1")?
            .query_map([begun_before], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (user, hex) in stale {
            let conn = self.db.lock();
            let removed = conn.execute(
                "DELETE FROM incoming WHERE user_id = ?1 AND sha256 = ?2 AND started_at <= ?3",
                params![user, hex, begun_before],
            )?;
            if removed > 0 {
                remove(&self.part_path(user, &hex))?;
            }
        }

        self.remove_strays()
    }

    /// Removes files and `.part` files without their row, as a crash between
    /// the two steps leaves them, and `.copy` files nobody works on.
    fn remove_strays(&self) -> Result<(), FilesError> {
        for (user_name, user_dir) in entries(&self.data.join(FILES))? {
            let Ok(user) = Uuid::parse_str(&user_name) else {
                continue;
            };
            for (_, prefix_dir) in entries(&user_dir)? {
                for (name, path) in entries(&prefix_dir)? {
                    let Some(hex) = sha_name(&name) else {
                        continue;
                    };
                    let conn = self.db.lock();
                    if complete_size(&conn, user, hex)?.is_none() {
                        remove(&path)?;
                    }
                }
            }
        }
        for (user_name, user_dir) in entries(&self.data.join(INCOMING))? {
            let Ok(user) = Uuid::parse_str(&user_name) else {
                continue;
            };
            for (name, path) in entries(&user_dir)? {
                if name.strip_suffix(COPY).and_then(sha_name).is_some() {
                    let _copying = self.copying();
                    remove(&path)?;
                    continue;
                }
                let Some(hex) = name.strip_suffix(PART).and_then(sha_name) else {
                    continue;
                };
                let conn = self.db.lock();
                if incoming_size(&conn, user, hex)?.is_none() {
                    remove(&path)?;
                }
            }
        }
        Ok(())
    }
}
