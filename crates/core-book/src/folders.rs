//! Folders named by an id, one for each book or calendar, and how their files
//! are written: whole or not at all, and never over one that cannot be read.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::store::{PHOTOS, StoreError};

/// The ending of a file that is being written, and after what time it surely
/// is none any more.
const PART: &str = "part";
pub(crate) const PART_AGE: Duration = Duration::from_secs(60 * 60);
/// Before the id: a folder that is not a book yet, and one that is none any more.
pub(crate) const NEW: &str = ".neu-";
pub(crate) const AWAY: &str = ".weg-";

/// Who may read the files, on Unix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Readers {
    /// As the user has set it for all new files.
    Usual,
    OnlyTheUser,
}

/// All folders of one kind, in the folder `root`.
#[derive(Debug, Clone)]
pub(crate) struct Folders {
    root: PathBuf,
    readers: Readers,
}

impl Folders {
    /// Also clears away what a crash left of writing, making or deleting one.
    pub fn at(root: PathBuf, readers: Readers) -> Folders {
        let folders = Folders { root, readers };
        clear_parts(&folders.root);
        for name in folders.names().unwrap_or_default() {
            if let Some(id) = id_of(&name) {
                let folder = folders.folder(id);
                alone(id, || {
                    clear_parts(&folder);
                    clear_parts(&folder.join(PHOTOS));
                });
            }
            let id = name.strip_prefix(NEW).or(name.strip_prefix(AWAY));
            if let Some(id) = id.and_then(id_of) {
                // Another thread may be just making or deleting it. What
                // cannot be removed now is tried again next time.
                let _ = alone(id, || fs::remove_dir_all(folders.root.join(&name)));
            }
        }
        folders
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn folder(&self, id: Uuid) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// Makes a new one with the folder of the copies in it, as a run never makes
    /// that. It is there only once `fill` has written its files, which gets the folder
    /// and the id.
    pub fn add(
        &self,
        fill: impl FnOnce(&Path, Uuid) -> Result<(), StoreError>,
    ) -> Result<Uuid, StoreError> {
        let id = Uuid::now_v7();
        let new = self.root.join(format!("{NEW}{id}"));
        alone(id, || {
            let made = fs::create_dir_all(new.join(PHOTOS))
                .map_err(StoreError::from)
                .and_then(|()| fill(&new, id))
                .and_then(|()| Ok(sync_dir(&new)?))
                .and_then(|()| Ok(fs::rename(&new, self.folder(id))?))
                .and_then(|()| Ok(sync_dir(&self.root)?));
            if made.is_err() {
                let _ = fs::remove_dir_all(&new);
            }
            made.map(|()| id)
        })
    }

    /// To be called within [`alone`].
    pub fn remove(&self, id: Uuid) -> Result<(), StoreError> {
        let away = self.root.join(format!("{AWAY}{id}"));
        // Left if it could not be removed before; it would be in the way.
        let _ = fs::remove_dir_all(&away);
        fs::rename(self.folder(id), &away)?;
        // From here on it is gone; `at` removes what is left now.
        let _ = sync_dir(&self.root);
        let _ = fs::remove_dir_all(&away);
        Ok(())
    }

    /// Does `work` to all, each [`alone`], even if it fails for one; an error too
    /// if they cannot be looked for. `work` tells whether it counts.
    pub fn for_all(
        &self,
        work: impl Fn(Uuid) -> Result<bool, StoreError>,
    ) -> Result<usize, StoreError> {
        let mut count = 0;
        let mut failed = None;
        for id in self.ids()? {
            match alone(id, || work(id)) {
                Ok(counts) => count += usize::from(counts),
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        failed.map_or(Ok(count), Err)
    }

    /// The newest first.
    pub fn newest_first(&self) -> Vec<Uuid> {
        let mut ids = self.ids().unwrap_or_default();
        // Ids of version 7 begin with the time.
        ids.sort_by(|a, b| b.cmp(a));
        ids
    }

    fn ids(&self) -> io::Result<Vec<Uuid>> {
        Ok(self.names()?.iter().filter_map(|n| id_of(n)).collect())
    }

    /// The names of the folders in `root`; none if there is no such folder.
    fn names(&self) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(&self.root) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                names.extend(entry.file_name().into_string().ok());
            }
        }
        Ok(names)
    }

    /// Writes the whole file or leaves the old one. The bytes are on the disk
    /// before the file gets its name, so a power cut leaves the old or the new
    /// one.
    pub fn write<T: Serialize + DeserializeOwned>(
        &self,
        folder: &Path,
        name: &str,
        value: &T,
    ) -> Result<(), StoreError> {
        let json = serde_json::to_vec(value).ok();
        // Some values are written as something else, NaN as null. Better no new
        // file than one that nobody can read.
        let json = json.filter(|json| parse::<T>(json).is_ok());
        let json = json.ok_or_else(|| StoreError::Io("it cannot be put into a file".into()))?;
        let part = part_of(&folder.join(name));
        let written = self
            .create(&part)
            .and_then(|mut file| {
                file.write_all(&json)?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&part, folder.join(name)));
        if written.is_err() {
            let _ = fs::remove_file(&part);
        }
        Ok(written?)
    }

    fn create(&self, file: &Path) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if self.readers == Readers::OnlyTheUser {
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        }
        options.open(file)
    }

    /// So that a power cut right afterwards does not take it back.
    pub fn write_lasting<T: Serialize + DeserializeOwned>(
        &self,
        folder: &Path,
        name: &str,
        value: &T,
    ) -> Result<(), StoreError> {
        self.write(folder, name, value)?;
        Ok(sync_dir(folder)?)
    }
}

/// Does `work` while nobody else writes to the book. For the whole program, not
/// for one [`Folders`]: two of them may be used at the same time.
pub(crate) fn alone<T>(id: Uuid, work: impl FnOnce() -> T) -> T {
    static BUSY: Mutex<BTreeMap<Uuid, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());
    let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
    let book = Arc::clone(busy.entry(id).or_default());
    drop(busy);
    let _alone = book.lock().unwrap_or_else(PoisonError::into_inner);
    work()
}

/// The id a name stands for, if it is written the way [`Folders`] does it.
pub(crate) fn id_of(name: &str) -> Option<Uuid> {
    let id = Uuid::parse_str(name).ok()?;
    (id.to_string() == name).then_some(id)
}

pub(crate) fn read<T: DeserializeOwned>(file: &Path) -> Result<T, StoreError> {
    parse(&fs::read(file)?)
}

/// Looks at the version first: a newer file may have any shape.
pub(crate) fn read_version<T: DeserializeOwned>(
    file: &Path,
    known: RangeInclusive<u32>,
) -> Result<T, StoreError> {
    #[derive(Deserialize)]
    struct Versioned {
        version: u32,
    }
    let json = fs::read(file)?;
    let found = parse::<Versioned>(&json)?.version;
    if found > *known.end() {
        Err(StoreError::Newer)
    } else if found < *known.start() {
        Err(StoreError::Damaged)
    } else {
        parse(&json)
    }
}

/// Says nothing of what is wrong: that could name words of the book.
fn parse<T: DeserializeOwned>(json: &[u8]) -> Result<T, StoreError> {
    serde_json::from_slice(json).map_err(|_| StoreError::Damaged)
}

/// The temporary file `target` is written as. Base may run twice, and the two
/// must not write into the same one.
pub(crate) fn part_of(target: &Path) -> PathBuf {
    target.with_extension(format!("{}.{PART}", std::process::id()))
}

/// Removes the temporary files a crash left in a folder, but none that another
/// program may be just writing.
fn clear_parts(folder: &Path) {
    let old = |path: &Path| {
        let changed = fs::metadata(path).and_then(|about| about.modified());
        changed.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > PART_AGE))
    };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|end| end == PART) && old(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Makes new names in a folder last through a power cut. Elsewhere than on
/// Unix a folder cannot be opened for that.
pub(crate) fn sync_dir(folder: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}
