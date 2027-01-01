//! Where the photos are, and whether anything changed since they were read.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs::{self, File, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use rusqlite::params;
use uuid::Uuid;

use super::{Library, mtime_ns, owner_key, path_of};
use crate::read::spread;
use crate::{LibraryError, Owner};

/// A file as it was when it was read.
pub(crate) struct Kept {
    pub folder: Uuid,
    /// Whether the folder was connected when it was last looked at.
    pub is_ready: bool,
    pub path: PathBuf,
    size: i64,
    mtime_ns: i64,
}

impl Kept {
    fn is(&self, meta: &Metadata) -> bool {
        meta.is_file() && meta.len() as i64 == self.size && mtime_ns(meta) == Some(self.mtime_ns)
    }

    /// No link is followed.
    pub fn is_there(&self) -> bool {
        fs::symlink_metadata(&self.path).is_ok_and(|meta| self.is(&meta))
    }
}

/// No link is followed.
fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

struct Root {
    id: Uuid,
    path: PathBuf,
    /// Its photos and where they are in it, without missing ones.
    files: Vec<(Uuid, PathBuf)>,
}

impl Root {
    /// Whether one of its files is there: some spread over all are looked for first,
    /// and all only if none of these is. Without any the folder itself counts. An
    /// empty mount point has none of them.
    fn is_connected(&self) -> bool {
        // Some disks are only mounted when their folder is entered.
        if fs::read_dir(&self.path).is_err() {
            return false;
        }
        let is_there = |(_, file): &(Uuid, PathBuf)| is_file(&self.path.join(file));
        let files = &self.files;
        files.is_empty() || spread(files).any(is_there) || files.iter().any(is_there)
    }
}

/// Without `Debug`: paths are private.
#[derive(Default)]
pub struct Reachable {
    /// A file of each photo that is in a folder that is connected now. Whether it is
    /// there is only looked at if there are several to choose from.
    pub files: HashMap<Uuid, PathBuf>,
    /// The folders that are not connected.
    pub away: Vec<Uuid>,
}

impl Library {
    /// Where the photos of all folders are now. Opens no file and looks only for a
    /// few of each folder, and for the photos that have several, so it is quick for
    /// many.
    pub fn reachable(&self, owner: Owner) -> Result<Reachable, LibraryError> {
        let mut found = Reachable::default();
        for folder in self.roots(owner)? {
            // The disk may be slow or hang, so it is not asked under the lock.
            if !folder.is_connected() {
                found.away.push(folder.id);
                continue;
            }
            for (photo, file) in folder.files {
                match found.files.entry(photo) {
                    Entry::Vacant(place) => drop(place.insert(folder.path.join(file))),
                    Entry::Occupied(mut place) => {
                        if !is_file(place.get()) {
                            place.insert(folder.path.join(file));
                        }
                    }
                }
            }
        }
        Ok(found)
    }

    /// The folders that are not connected, always in the same order. A disk that is taken
    /// off is no change of a row, so [`Library::changes`] does not tell of it.
    pub fn away(&self, owner: Owner) -> Result<Vec<Uuid>, LibraryError> {
        let roots = self.roots(owner)?.into_iter();
        let away = roots.filter(|folder| !folder.is_connected());
        Ok(away.map(|folder| folder.id).collect())
    }

    fn roots(&self, owner: Owner) -> Result<Vec<Root>, LibraryError> {
        let mut conn = self.conn();
        // Both are read of one state.
        let tx = conn.transaction()?;
        let mut stmt = tx.prepare("SELECT id, path FROM folders WHERE owner = ?1 ORDER BY id")?;
        let roots = stmt.query_map([owner_key(owner)], |row| {
            let path = path_of(&row.get::<_, Vec<u8>>(1)?);
            Ok(Root {
                id: row.get(0)?,
                path,
                files: Vec::new(),
            })
        })?;
        let mut stmt = tx.prepare(
            "SELECT photo, path FROM files WHERE folder = ?1 AND missing = 0 ORDER BY path",
        )?;
        let mut all = Vec::new();
        for root in roots {
            let mut root = root?;
            let files = stmt.query_map([root.id], |row| {
                Ok((row.get(0)?, path_of(&row.get::<_, Vec<u8>>(1)?)))
            })?;
            root.files = files.collect::<Result<_, _>>()?;
            all.push(root);
        }
        Ok(all)
    }

    /// Counts on with every row that is written, whatever it is of: what was read
    /// before still holds while this number is the same.
    pub fn changes(&self) -> u64 {
        self.conn().total_changes()
    }

    /// The photos that [`Library::photos`] finds, by their contents, and nothing else of
    /// them.
    pub fn photo_ids(&self, owner: Owner) -> Result<HashMap<[u8; 32], Uuid>, LibraryError> {
        let conn = self.conn();
        // The `+`: as in `Library::photos`.
        let mut stmt = conn.prepare(
            "SELECT print, id FROM photos p WHERE +owner = ?1 AND EXISTS
                 (SELECT 1 FROM files WHERE photo = p.id AND missing = 0)",
        )?;
        let ids = stmt.query_map([owner_key(owner)], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    /// As [`Library::changes`], but without what was written of faces and persons
    /// alone: the photos, their labels and the prints of tours are the same while
    /// this number is.
    pub fn photo_changes(&self) -> u64 {
        let conn = self.conn();
        conn.total_changes() - self.of_people.load(Ordering::Relaxed)
    }

    /// A file with this content that is there now. One that changed since it
    /// was read does not count.
    pub fn file(&self, owner: Owner, photo: Uuid) -> Result<Option<PathBuf>, LibraryError> {
        // The disk may be slow or hang, so it is not asked under the lock.
        let known = self.files_of(owner, photo)?;
        Ok(known.into_iter().find(Kept::is_there).map(|kept| kept.path))
    }

    /// As [`Library::file`], opened: what is read from it is what was looked at.
    pub fn open_file(
        &self,
        owner: Owner,
        photo: Uuid,
    ) -> Result<Option<(PathBuf, File)>, LibraryError> {
        let open = |kept: Kept| {
            // Looked at first: opening a pipe would wait.
            let file = kept.is_there().then(|| File::open(&kept.path).ok())??;
            let same = file.metadata().is_ok_and(|meta| kept.is(&meta));
            same.then_some((kept.path, file))
        };
        Ok(self.files_of(owner, photo)?.into_iter().find_map(open))
    }

    /// Where the photo is, and whether it is there now; if not, where it was.
    /// `None` if no folder has it any more.
    pub fn place(
        &self,
        owner: Owner,
        photo: Uuid,
    ) -> Result<Option<(PathBuf, bool)>, LibraryError> {
        let mut known = self.files_of(owner, photo)?;
        let here = known.iter().position(Kept::is_there);
        let place = (!known.is_empty()).then(|| known.swap_remove(here.unwrap_or(0)));
        Ok(place.map(|kept| (kept.path, here.is_some())))
    }

    /// The folders that have the photo, also those where its file is missing.
    pub(crate) fn folders_of(&self, owner: Owner, photo: Uuid) -> Result<Vec<Uuid>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT DISTINCT f.folder FROM files f JOIN folders o ON o.id = f.folder
             WHERE f.photo = ?1 AND o.owner = ?2",
        )?;
        let rows = stmt.query_map(params![photo, owner_key(owner)], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The files that are not missing.
    pub(crate) fn files_of(&self, owner: Owner, photo: Uuid) -> Result<Vec<Kept>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT o.path, f.path, f.size, f.mtime_ns, o.id, o.state = 'ready'
             FROM files f JOIN folders o ON o.id = f.folder
             WHERE f.photo = ?1 AND o.owner = ?2 AND f.missing = 0
             ORDER BY f.folder, f.path",
        )?;
        let rows = stmt.query_map(params![photo, owner_key(owner)], |row| {
            let folder = path_of(&row.get::<_, Vec<u8>>(0)?);
            let file = path_of(&row.get::<_, Vec<u8>>(1)?);
            Ok(Kept {
                path: folder.join(file),
                size: row.get(2)?,
                mtime_ns: row.get(3)?,
                folder: row.get(4)?,
                is_ready: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
