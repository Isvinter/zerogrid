//! `photos.sqlite`: folders, their files, the photos these are, and labels.
//!
//! Every photo has a row in `files`, also when its path now holds other content:
//! so it is known in which folder it was, and it goes only with that row, by
//! [`Library::tidy`] or with the folder.

mod claim;
mod reading;
#[cfg(test)]
mod tests;
mod tours;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use uuid::Uuid;

use crate::preview::Previews;
use crate::{Folder, FolderState, Label, LeftOut, LibraryError, LibraryPhoto, Owner, Taken};

pub(crate) use reading::{Ending, Known, NewFile};
pub use tours::{Content, TourPrint};

const FILE: &str = "photos.sqlite";

const SCHEMA_VERSION: u32 = 1;

/// `owner` is empty without an account, not NULL: two NULLs are never the same
/// for UNIQUE. Paths are bytes, those of files relative to their folder.
const SCHEMA: &str = "
    -- `real_path`: without links, to find folders inside each other.
    -- `read_at`: of the last reading to the end at this path.
    CREATE TABLE folders (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL,
        path BLOB NOT NULL, real_path BLOB NOT NULL,
        state TEXT NOT NULL, read_at INTEGER,
        videos INTEGER NOT NULL DEFAULT 0, raw INTEGER NOT NULL DEFAULT 0,
        links INTEGER NOT NULL DEFAULT 0, unreadable INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE TABLE photos (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL, print BLOB NOT NULL,
        local_ms INTEGER, day_only INTEGER NOT NULL, lat REAL, lon REAL,
        UNIQUE (owner, print)
    ) STRICT;
    -- To see whether any owner still has a content.
    CREATE INDEX photos_by_print ON photos (print);
    -- `missing`: 0 is there, at most one of a path; 1 was not found by a reading of
    -- everything; 2 is not at its path any more, but there was no such reading since:
    -- the content may still turn up at another path. Only 1 is ever tidied.
    CREATE TABLE files (
        folder BLOB NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
        path BLOB NOT NULL, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
        photo BLOB NOT NULL REFERENCES photos (id), missing INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (folder, path, photo)
    ) STRICT;
    CREATE INDEX files_by_photo ON files (photo, missing);
    -- The first of what the last reading to the end could not read; `folders` has
    -- the number of all.
    CREATE TABLE unreadable (
        folder BLOB NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
        path BLOB NOT NULL, PRIMARY KEY (folder, path)
    ) STRICT;
    CREATE TABLE labels (
        photo BLOB PRIMARY KEY NOT NULL REFERENCES photos (id) ON DELETE CASCADE,
        kind TEXT NOT NULL, people INTEGER NOT NULL, words_json TEXT NOT NULL,
        sentence TEXT NOT NULL, model TEXT NOT NULL, version INTEGER NOT NULL,
        made_at INTEGER NOT NULL
    ) STRICT;
    -- The contents of the photos of tours, which are kept elsewhere.
    CREATE TABLE tour_prints (
        media BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL,
        size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, print BLOB NOT NULL
    ) STRICT;
    CREATE INDEX tour_prints_by_print ON tour_prints (print);
";

/// The photos with their labels, for [`read_photo`].
const PHOTO: &str = "SELECT p.id, p.print, p.local_ms, p.day_only, p.lat, p.lon, l.kind, l.people,
         l.words_json, l.sentence, l.model, l.version, l.made_at
     FROM photos p LEFT JOIN labels l ON l.photo = p.id";

/// SQL condition for photos no folder has any more, not even as missing.
const WITHOUT_FILE: &str = "NOT EXISTS (SELECT 1 FROM files WHERE photo = photos.id)";

/// SQL condition for the files of the owner `?1` that are tidied away.
const TO_TIDY: &str = "missing = 1 AND folder IN
     (SELECT id FROM folders WHERE owner = ?1 AND state = 'ready' AND read_at IS NOT NULL)";

/// The photo folders of all accounts of this device.
pub struct Library {
    conn: Mutex<Connection>,
    pub(crate) previews: Previews,
}

fn owner_key(owner: Owner) -> Vec<u8> {
    owner.map_or_else(Vec::new, |user| user.as_bytes().to_vec())
}

fn bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

fn path_of(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(bytes))
}

fn count(row: &Row<'_>, column: usize) -> rusqlite::Result<usize> {
    Ok(row.get::<_, u32>(column)? as usize)
}

/// Nanoseconds since 1970, also before it.
pub(crate) fn mtime_ns(meta: &fs::Metadata) -> Option<i64> {
    let changed = meta.modified().ok()?;
    match changed.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos()).ok(),
        Err(before) => i64::try_from(before.duration().as_nanos())
            .ok()
            .map(|ns| -ns),
    }
}

/// The path as it is kept, and the one without links.
fn existing_folder(path: &Path) -> Result<(PathBuf, PathBuf), LibraryError> {
    let real = fs::canonicalize(path).map_err(|_| LibraryError::NoFolder)?;
    if !real.is_dir() {
        return Err(LibraryError::NoFolder);
    }
    let path = std::path::absolute(path).map_err(|_| LibraryError::NoFolder)?;
    Ok((path, real))
}

/// Refuses a folder that overlaps with one of the owner, other than `itself`.
fn check_nested(
    tx: &Transaction,
    owner: &[u8],
    itself: Option<Uuid>,
    path: &Path,
    real: &Path,
) -> Result<(), LibraryError> {
    let mut stmt =
        tx.prepare("SELECT path, real_path FROM folders WHERE owner = ?1 AND id IS NOT ?2")?;
    let mut rows = stmt.query(params![owner, itself])?;
    while let Some(row) = rows.next()? {
        let known = path_of(&row.get::<_, Vec<u8>>(0)?);
        let known_real = path_of(&row.get::<_, Vec<u8>>(1)?);
        // By components, so `/a/fotos2` is not in `/a/fotos`.
        if known == path || known_real.starts_with(real) || real.starts_with(&known_real) {
            return Err(LibraryError::Nested);
        }
    }
    Ok(())
}

fn check_folder(tx: &Transaction, owner: &[u8], folder: Uuid) -> Result<(), LibraryError> {
    tx.query_row(
        "SELECT 1 FROM folders WHERE id = ?1 AND owner = ?2",
        params![folder, owner],
        |_| Ok(()),
    )
    .optional()?
    .ok_or(LibraryError::NotFound)
}

fn read_folder(row: &Row<'_>) -> rusqlite::Result<Folder> {
    let state: String = row.get(2)?;
    Ok(Folder {
        id: row.get(0)?,
        path: path_of(&row.get::<_, Vec<u8>>(1)?),
        state: match state.as_str() {
            "ready" => FolderState::Ready,
            _ => FolderState::Away,
        },
        read_at_ms: row.get(3)?,
        left_out: LeftOut {
            videos: count(row, 4)?,
            raw: count(row, 5)?,
            links: count(row, 6)?,
            unreadable: count(row, 7)?,
        },
        photos: count(row, 8)?,
        missing: count(row, 9)?,
    })
}

/// A photo without its folders.
fn read_photo(row: &Row<'_>) -> rusqlite::Result<LibraryPhoto> {
    let (local_ms, day_only) = (row.get::<_, Option<i64>>(2)?, row.get(3)?);
    let (lat, lon) = (row.get::<_, Option<f64>>(4)?, row.get::<_, Option<f64>>(5)?);
    Ok(LibraryPhoto {
        id: row.get(0)?,
        folders: Vec::new(),
        print: row.get(1)?,
        taken: local_ms.map(|local_ms| Taken { local_ms, day_only }),
        place: lat.zip(lon).map(|(lat, lon)| [lat, lon]),
        label: read_label(row),
    })
}

/// The label from column 6 on; `None` if there is none or it cannot be read:
/// the photo is then labelled anew.
fn read_label(row: &Row<'_>) -> Option<Label> {
    let words: String = row.get(8).ok()?;
    Some(Label {
        kind: row.get(6).ok()?,
        people: row.get(7).ok()?,
        words: serde_json::from_str(&words).ok()?,
        sentence: row.get(9).ok()?,
        model: row.get(10).ok()?,
        version: row.get(11).ok()?,
        made_at_ms: row.get(12).ok()?,
    })
}

fn prepare(conn: &mut Connection) -> Result<(), LibraryError> {
    // First of all, as switching to WAL would already change the file.
    let found: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if found > SCHEMA_VERSION {
        return Err(LibraryError::SchemaTooNew {
            found,
            supported: SCHEMA_VERSION,
        });
    }
    if found == 0 {
        let used = "SELECT EXISTS (SELECT 1 FROM sqlite_schema)";
        if conn.query_row(used, [], |row| row.get(0))? {
            return Err(LibraryError::Foreign);
        }
    }
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    if found == 0 {
        let tx = conn.transaction()?;
        tx.execute_batch(SCHEMA)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        tx.commit()?;
    }
    Ok(())
}

impl Library {
    /// Opens or creates `photos.sqlite` in this folder. A file that is newer,
    /// broken or of something else is left as it is.
    pub fn open(data_dir: &Path) -> Result<Library, LibraryError> {
        let mut conn = Connection::open(data_dir.join(FILE))?;
        // Closing would otherwise write what a crash left in the log into a
        // file that is refused.
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        prepare(&mut conn)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
        Ok(Library {
            conn: Mutex::new(conn),
            previews: Previews::open(data_dir),
        })
    }

    /// After a panic elsewhere the connection is still good: its transaction
    /// was rolled back.
    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does all of `change` or nothing.
    fn write<T>(
        &self,
        change: impl FnOnce(&Transaction) -> Result<T, LibraryError>,
    ) -> Result<T, LibraryError> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let done = change(&tx)?;
        tx.commit()?;
        Ok(done)
    }

    /// Deletes photos of the owner, with their previews unless another owner has
    /// the same content; returns how many. The previews go before the change is
    /// stored: if that fails the next reading makes them again, while one left
    /// behind would stay for ever.
    fn delete_photos(
        &self,
        tx: &Transaction,
        owner: &[u8],
        which: &str,
    ) -> Result<usize, LibraryError> {
        let sql = format!("DELETE FROM photos WHERE owner = ?1 AND {which} RETURNING print");
        let mut stmt = tx.prepare(&sql)?;
        let prints = stmt.query_map([owner], |row| row.get(0))?;
        let prints: Vec<[u8; 32]> = prints.collect::<Result<_, _>>()?;
        let mut used = tx.prepare("SELECT 1 FROM photos WHERE print = ?1")?;
        for print in &prints {
            if !used.exists([print])? {
                self.previews.remove(print);
            }
        }
        Ok(prints.len())
    }

    /// In the order they were added.
    pub fn folders(&self, owner: Owner) -> Result<Vec<Folder>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, path, state, read_at, videos, raw, links, unreadable,
                 (SELECT count(DISTINCT photo) FROM files
                  WHERE folder = folders.id AND missing = 0),
                 (SELECT count(DISTINCT photo) FROM files f
                  WHERE folder = folders.id AND missing = 1 AND NOT EXISTS
                      (SELECT 1 FROM files WHERE photo = f.photo AND missing = 0))
             FROM folders WHERE owner = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([owner_key(owner)], read_folder)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Fails with `NoFolder` if it is not there, and with `Nested` if it is in
    /// a folder of this owner, contains one or is one, also through a link.
    pub fn add_folder(&self, owner: Owner, path: &Path) -> Result<Uuid, LibraryError> {
        let (path, real) = existing_folder(path)?;
        let owner = owner_key(owner);
        self.write(|tx| {
            check_nested(tx, &owner, None, &path, &real)?;
            let id = Uuid::now_v7();
            tx.execute(
                "INSERT INTO folders (id, owner, path, real_path, state)
                 VALUES (?1, ?2, ?3, ?4, 'ready')",
                params![id, owner, bytes(&path), bytes(&real)],
            )?;
            Ok(id)
        })
    }

    /// The same folder at another place; fails as [`Library::add_folder`]. It
    /// counts as not read, so that nothing is tidied before it was looked at there.
    pub fn move_folder(&self, owner: Owner, folder: Uuid, path: &Path) -> Result<(), LibraryError> {
        let (path, real) = existing_folder(path)?;
        let owner = owner_key(owner);
        self.write(|tx| {
            check_folder(tx, &owner, folder)?;
            check_nested(tx, &owner, Some(folder), &path, &real)?;
            tx.execute(
                "UPDATE folders SET path = ?2, real_path = ?3, state = 'ready', read_at = NULL
                 WHERE id = ?1",
                params![folder, bytes(&path), bytes(&real)],
            )?;
            Ok(())
        })
    }

    /// Forgets the folder and its photos, except those that another folder of
    /// this owner has too.
    pub fn remove_folder(&self, owner: Owner, folder: Uuid) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_folder(tx, &owner, folder)?;
            tx.execute("DELETE FROM folders WHERE id = ?1", [folder])?;
            self.delete_photos(tx, &owner, WITHOUT_FILE)?;
            Ok(())
        })
    }

    /// Files and subfolders that could not be read, relative to the folder, as its
    /// last reading to the end found them: sorted, and at most 500.
    pub fn unreadable(&self, owner: Owner, folder: Uuid) -> Result<Vec<PathBuf>, LibraryError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        check_folder(&tx, &owner_key(owner), folder)?;
        let mut stmt = tx.prepare("SELECT path FROM unreadable WHERE folder = ?1 ORDER BY path")?;
        let paths = stmt.query_map([folder], |row| Ok(path_of(&row.get::<_, Vec<u8>>(0)?)))?;
        Ok(paths.collect::<Result<_, _>>()?)
    }

    /// One entry per content; without files that are missing. The newest first,
    /// those without a time at the end.
    pub fn photos(&self, owner: Owner) -> Result<Vec<LibraryPhoto>, LibraryError> {
        let owner = owner_key(owner);
        let mut conn = self.conn();
        // Both queries see the same state.
        let tx = conn.transaction()?;
        let mut folders: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        let mut stmt = tx.prepare(
            "SELECT DISTINCT f.photo, f.folder FROM files f JOIN folders o ON o.id = f.folder
             WHERE o.owner = ?1 AND f.missing = 0 ORDER BY f.folder",
        )?;
        let mut rows = stmt.query([&owner])?;
        while let Some(row) = rows.next()? {
            folders.entry(row.get(0)?).or_default().push(row.get(1)?);
        }
        let mut stmt = tx.prepare(&format!(
            "{PHOTO} WHERE p.owner = ?1 ORDER BY p.local_ms IS NULL, p.local_ms DESC, p.id"
        ))?;
        let mut photos = Vec::new();
        for photo in stmt.query_map([&owner], read_photo)? {
            let mut photo = photo?;
            if let Some(folders) = folders.remove(&photo.id) {
                photo.folders = folders;
                photos.push(photo);
            }
        }
        Ok(photos)
    }

    /// A file with this content that is there now. One that changed since it
    /// was read does not count.
    pub fn file(&self, owner: Owner, photo: Uuid) -> Result<Option<PathBuf>, LibraryError> {
        // The disk may be slow or hang, so it is not asked under the lock.
        let known = self.files_of(owner, photo)?;
        let same = |(path, size, changed): &(PathBuf, i64, i64)| {
            fs::symlink_metadata(path).is_ok_and(|meta| {
                meta.is_file() && meta.len() as i64 == *size && mtime_ns(&meta) == Some(*changed)
            })
        };
        Ok(known.into_iter().find(same).map(|(path, ..)| path))
    }

    /// Path, size and time of change of the files that are not missing.
    fn files_of(
        &self,
        owner: Owner,
        photo: Uuid,
    ) -> Result<Vec<(PathBuf, i64, i64)>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT o.path, f.path, f.size, f.mtime_ns
             FROM files f JOIN folders o ON o.id = f.folder
             WHERE f.photo = ?1 AND o.owner = ?2 AND f.missing = 0
             ORDER BY f.folder, f.path",
        )?;
        let rows = stmt.query_map(params![photo, owner_key(owner)], |row| {
            let folder = path_of(&row.get::<_, Vec<u8>>(0)?);
            let file = path_of(&row.get::<_, Vec<u8>>(1)?);
            Ok((folder.join(file), row.get(2)?, row.get(3)?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Stores what a photo shows, in place of what was stored before.
    /// `false`: the photo is gone; nothing is stored.
    pub fn set_label(
        &self,
        owner: Owner,
        photo: Uuid,
        label: &Label,
    ) -> Result<bool, LibraryError> {
        let words = serde_json::Value::from(label.words.as_slice()).to_string();
        // One statement: the photo cannot go between the check and the write.
        let stored = self.conn().execute(
            "INSERT INTO labels (photo, kind, people, words_json, sentence, model, version, made_at)
             SELECT id, ?3, ?4, ?5, ?6, ?7, ?8, ?9 FROM photos WHERE id = ?1 AND owner = ?2
             ON CONFLICT (photo) DO UPDATE SET kind = excluded.kind, people = excluded.people,
                 words_json = excluded.words_json, sentence = excluded.sentence,
                 model = excluded.model, version = excluded.version, made_at = excluded.made_at",
            params![
                photo,
                owner_key(owner),
                label.kind,
                label.people,
                words,
                label.sentence,
                label.model,
                label.version,
                label.made_at_ms
            ],
        )?;
        Ok(stored > 0)
    }

    /// Forgets missing files, and photos that have no other; returns how many
    /// photos. Never in a folder that is away or was not read since it was moved.
    pub fn tidy(&self, owner: Owner) -> Result<usize, LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            tx.execute(&format!("DELETE FROM files WHERE {TO_TIDY}"), [&owner])?;
            self.delete_photos(tx, &owner, WITHOUT_FILE)
        })
    }

    /// How many photos [`Library::tidy`] would forget now.
    pub fn tidy_count(&self, owner: Owner) -> Result<usize, LibraryError> {
        let sql = format!(
            "SELECT count(*) FROM photos WHERE owner = ?1 AND NOT EXISTS
                 (SELECT 1 FROM files WHERE photo = photos.id AND NOT ({TO_TIDY}))"
        );
        let conn = self.conn();
        Ok(conn.query_row(&sql, [owner_key(owner)], |row| count(row, 0))?)
    }

    /// Forgets everything of this account.
    pub fn delete_of(&self, user: Uuid) -> Result<(), LibraryError> {
        let owner = owner_key(Some(user));
        self.write(|tx| {
            tx.execute("DELETE FROM folders WHERE owner = ?1", [&owner])?;
            self.delete_photos(tx, &owner, "1")?;
            tx.execute("DELETE FROM tour_prints WHERE owner = ?1", [&owner])?;
            Ok(())
        })
    }

    /// How many folders, and how many photos [`Library::photos`] finds.
    pub fn counts(&self, owner: Owner) -> Result<(usize, usize), LibraryError> {
        Ok(self.conn().query_row(
            "SELECT (SELECT count(*) FROM folders WHERE owner = ?1),
                 (SELECT count(*) FROM photos WHERE owner = ?1 AND EXISTS
                      (SELECT 1 FROM files WHERE photo = photos.id AND missing = 0))",
            [owner_key(owner)],
            |row| Ok((count(row, 0)?, count(row, 1)?)),
        )?)
    }
}
