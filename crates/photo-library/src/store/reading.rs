//! What reading a folder writes.

use std::path::PathBuf;

use rusqlite::params;
use uuid::Uuid;

use super::{Library, bytes, check_folder, owner_key};
use crate::{LeftOut, LibraryError, Owner, Taken};

#[cfg_attr(not(test), expect(dead_code, reason = "reading folders comes next"))]
/// A photo file as it was read.
pub(crate) struct NewFile {
    /// Relative to the folder.
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
    pub print: [u8; 32],
    pub taken: Option<Taken>,
    pub place: Option<[f64; 2]>,
}

#[cfg_attr(not(test), expect(dead_code, reason = "reading folders comes next"))]
impl Library {
    /// Stores files that are new, changed or back again.
    pub(crate) fn put_files(
        &self,
        owner: Owner,
        folder: Uuid,
        files: &[NewFile],
    ) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_folder(tx, &owner, folder)?;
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
                 ON CONFLICT (folder, path) DO UPDATE SET size = excluded.size,
                     mtime_ns = excluded.mtime_ns, photo = excluded.photo, missing = 0",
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
        gone: &[PathBuf],
        left_out: &LeftOut,
        now_ms: i64,
    ) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_folder(tx, &owner, folder)?;
            let mut missing =
                tx.prepare("UPDATE files SET missing = 1 WHERE folder = ?1 AND path = ?2")?;
            for path in gone {
                missing.execute(params![folder, bytes(path)])?;
            }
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
    pub(crate) fn set_away(&self, owner: Owner, folder: Uuid) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write(|tx| {
            check_folder(tx, &owner, folder)?;
            tx.execute("UPDATE folders SET state = 'away' WHERE id = ?1", [folder])?;
            Ok(())
        })
    }
}
