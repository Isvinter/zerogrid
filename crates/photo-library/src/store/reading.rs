//! What reading a folder writes.

use std::path::{Path, PathBuf};

use rusqlite::{Transaction, params};
use uuid::Uuid;

use super::{Library, bytes, check_folder, owner_key};
use crate::{LeftOut, LibraryError, Owner, Taken};

/// A photo file as it was read.
#[cfg_attr(not(test), expect(dead_code, reason = "reading folders comes next"))]
pub(crate) struct NewFile {
    /// Relative to the folder.
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
    pub print: [u8; 32],
    pub taken: Option<Taken>,
    pub place: Option<[f64; 2]>,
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
#[cfg_attr(not(test), expect(dead_code, reason = "reading folders comes next"))]
impl Library {
    /// Stores files that are new, changed or back again.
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
            }
            Ok(())
        })
    }

    /// The folder was read to the end; `gone`: known files that were not found,
    /// relative to it.
    pub(crate) fn end_reading(
        &self,
        owner: Owner,
        folder: Uuid,
        at: &Path,
        gone: &[PathBuf],
        left_out: &LeftOut,
        now_ms: i64,
    ) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_place(tx, &owner, folder, at)?;
            let mut missing =
                tx.prepare("UPDATE files SET missing = 1 WHERE folder = ?1 AND path = ?2")?;
            for path in gone {
                missing.execute(params![folder, bytes(path)])?;
            }
            // All paths were seen: replaced content that did not turn up is gone.
            tx.execute(
                "UPDATE files SET missing = 1 WHERE folder = ?1 AND missing = 2",
                [folder],
            )?;
            tx.execute(
                "UPDATE folders SET state = 'ready', read_at = ?2, videos = ?3, raw = ?4,
                     links = ?5, unreadable = ?6
                 WHERE id = ?1",
                params![
                    folder,
                    now_ms,
                    left_out.videos as i64,
                    left_out.raw as i64,
                    left_out.links as i64,
                    left_out.unreadable as i64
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
