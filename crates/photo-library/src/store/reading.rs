//! What reading a folder writes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Transaction, params};
use uuid::Uuid;

use super::{Library, bytes, check_folder, owner_key, path_of};
use crate::preview::Made;
use crate::{LeftOut, LibraryError, Owner, Taken};

/// A photo file as it was read.
pub(crate) struct NewFile {
    /// Relative to the folder.
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
    pub print: [u8; 32],
    pub taken: Option<Taken>,
    pub place: Option<[f64; 2]>,
    /// If there is none yet and one could be made.
    pub preview: Option<Made>,
}

/// A file as it was stored.
pub(crate) struct Known {
    pub size: u64,
    pub mtime_ns: i64,
    pub print: [u8; 32],
    /// `false` if it was missing, or is known only with content that was replaced.
    pub is_there: bool,
}

/// What could not be read.
pub(crate) struct Unreadable {
    /// Relative to the folder.
    pub path: PathBuf,
    /// Size and time of change, if it was read and is no whole picture.
    pub broken: Option<(u64, i64)>,
}

/// What a reading to the end found.
pub(crate) struct Ending<'a> {
    /// The path of the folder without links.
    pub real: &'a Path,
    /// Known files that were not found, relative to the folder.
    pub gone: &'a [PathBuf],
    /// Whether every folder and file could be opened, so that nothing that is gone
    /// can be in one of them.
    pub complete: bool,
    pub left_out: LeftOut,
    pub unreadable: &'a [Unreadable],
    pub now_ms: i64,
}

fn check_place(
    tx: &Transaction,
    owner: &[u8],
    folder: Uuid,
    at: &Path,
) -> Result<(), LibraryError> {
    check_folder(tx, owner, folder)?;
    let sql = "SELECT path = ?2 FROM folders WHERE id = ?1";
    match tx.query_row(sql, params![folder, bytes(at)], |row| row.get(0))? {
        true => Ok(()),
        false => Err(LibraryError::Moved),
    }
}

/// `at` is the path of the folder that was read. If the folder has another one by
/// now, all of these fail with `Moved` and store nothing.
impl Library {
    /// The path of the folder and its files by their path in it.
    pub(crate) fn known_files(
        &self,
        owner: Owner,
        folder: Uuid,
    ) -> Result<(PathBuf, HashMap<PathBuf, Known>), LibraryError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        check_folder(&tx, &owner_key(owner), folder)?;
        let sql = "SELECT path FROM folders WHERE id = ?1";
        let path: Vec<u8> = tx.query_row(sql, [folder], |row| row.get(0))?;
        // Of several with one path, the one that is there comes last and stays.
        let mut stmt = tx.prepare(
            "SELECT f.path, f.size, f.mtime_ns, p.print, f.missing = 0
             FROM files f JOIN photos p ON p.id = f.photo
             WHERE f.folder = ?1 ORDER BY f.missing = 0",
        )?;
        let files = stmt.query_map([folder], |row| {
            let known = Known {
                size: row.get::<_, i64>(1)? as u64,
                mtime_ns: row.get(2)?,
                print: row.get(3)?,
                is_there: row.get(4)?,
            };
            Ok((path_of(&row.get::<_, Vec<u8>>(0)?), known))
        })?;
        Ok((path_of(&path), files.collect::<Result<_, _>>()?))
    }

    /// Files of the folder that were no whole pictures, with size and time of change.
    pub(crate) fn broken_files(
        &self,
        owner: Owner,
        folder: Uuid,
    ) -> Result<HashMap<PathBuf, (u64, i64)>, LibraryError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        check_folder(&tx, &owner_key(owner), folder)?;
        let mut stmt = tx.prepare(
            "SELECT path, size, mtime_ns FROM unreadable
             WHERE folder = ?1 AND size IS NOT NULL",
        )?;
        let files = stmt.query_map([folder], |row| {
            let state = (row.get::<_, i64>(1)? as u64, row.get(2)?);
            Ok((path_of(&row.get::<_, Vec<u8>>(0)?), state))
        })?;
        Ok(files.collect::<Result<_, _>>()?)
    }

    /// Stores files that are new, changed or back again, and puts their previews
    /// in place: only with the photo in the database, so that none is left behind.
    pub(crate) fn put_files(
        &self,
        owner: Owner,
        folder: Uuid,
        at: &Path,
        files: &[NewFile],
    ) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_place(tx, &owner, folder, at)?;
            // A copy may tell a day by its name that the first file did not.
            let mut photo = tx.prepare(
                "INSERT INTO photos (id, owner, print, local_ms, day_only, lat, lon)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (owner, print) DO UPDATE SET
                     local_ms = coalesce(local_ms, excluded.local_ms),
                     day_only = iif(local_ms IS NULL, excluded.day_only, day_only),
                     lat = coalesce(lat, excluded.lat), lon = coalesce(lon, excluded.lon)
                 RETURNING id",
            )?;
            let mut stored = tx.prepare(
                "INSERT INTO files (folder, path, size, mtime_ns, photo)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (folder, path, photo) DO UPDATE SET size = excluded.size,
                     mtime_ns = excluded.mtime_ns, missing = 0",
            )?;
            let mut replaced = tx.prepare(
                "UPDATE files SET missing = 2
                 WHERE folder = ?1 AND path = ?2 AND photo <> ?3 AND missing = 0",
            )?;
            for file in files {
                let id: Uuid = photo.query_row(
                    params![
                        Uuid::now_v7(),
                        owner,
                        file.print,
                        file.taken.map(|taken| taken.local_ms),
                        file.taken.is_some_and(|taken| taken.day_only),
                        file.place.map(|place| place[0]),
                        file.place.map(|place| place[1]),
                    ],
                    |row| row.get(0),
                )?;
                replaced.execute(params![folder, bytes(&file.path), id])?;
                let size = file.size as i64;
                stored.execute(params![folder, bytes(&file.path), size, file.mtime_ns, id])?;
                if let Some(made) = &file.preview {
                    self.previews.put(&file.print, made);
                }
            }
            Ok(())
        })
    }

    /// The folder was read to the end.
    pub(crate) fn end_reading(
        &self,
        owner: Owner,
        folder: Uuid,
        at: &Path,
        ending: &Ending<'_>,
    ) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_place(tx, &owner, folder, at)?;
            let mut missing = tx.prepare(
                "UPDATE files SET missing = 2 WHERE folder = ?1 AND path = ?2 AND missing = 0",
            )?;
            for path in ending.gone {
                missing.execute(params![folder, bytes(path)])?;
            }
            let left_out = ending.left_out;
            // What is gone or was replaced, and did not turn up elsewhere, is missing.
            // It waits on while it may be in what could not be opened.
            if ending.complete {
                tx.execute(
                    "UPDATE files SET missing = 1 WHERE folder = ?1 AND missing = 2",
                    [folder],
                )?;
            }
            tx.execute("DELETE FROM unreadable WHERE folder = ?1", [folder])?;
            let mut unreadable = tx.prepare(
                "INSERT OR IGNORE INTO unreadable (folder, path, size, mtime_ns)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for Unreadable { path, broken } in ending.unreadable {
                let (size, mtime_ns) = broken.unzip();
                let size = size.map(|size| size as i64);
                unreadable.execute(params![folder, bytes(path), size, mtime_ns])?;
            }
            tx.execute(
                "UPDATE folders SET state = 'ready', read_at = ?2, videos = ?3, raw = ?4,
                     links = ?5, unreadable = ?6, real_path = ?7
                 WHERE id = ?1",
                params![
                    folder,
                    ending.now_ms,
                    left_out.videos as i64,
                    left_out.raw as i64,
                    left_out.links as i64,
                    left_out.unreadable as i64,
                    bytes(ending.real)
                ],
            )?;
            Ok(())
        })
    }

    /// The folder is not connected; everything it has stays.
    pub(crate) fn set_away(
        &self,
        owner: Owner,
        folder: Uuid,
        at: &Path,
    ) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_place(tx, &owner, folder, at)?;
            tx.execute("UPDATE folders SET state = 'away' WHERE id = ?1", [folder])?;
            Ok(())
        })
    }
}
