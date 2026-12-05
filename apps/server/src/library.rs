//! The package library on disk: published versions, running uploads and the
//! catalog.
//!
//! ```text
//! <root>/
//!   catalog.json                    what is offered right now
//!   packages/<id>/<version>/        a finished version (manifest.json and its files)
//!   uploads/<id>/<version>/         a running upload (manifest.json, <file>.part)
//! ```
//!
//! A version that was replaced or removed carries a file `.retired` with the
//! Unix seconds of that moment; [`Library::cleanup`] deletes it once it is
//! `keep_old` old. Catalog changes are serialised by one mutex; the HTTP layer
//! appends to upload files itself, at the paths [`Library::upload_target`]
//! returns.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use core_maps::{Catalog, CatalogEntry, FORMAT, RegionManifest, is_plain_name};
use sha2::{Digest, Sha256};

const CATALOG: &str = "catalog.json";
const CATALOG_TMP: &str = "catalog.json.tmp";
const PACKAGES: &str = "packages";
const UPLOADS: &str = "uploads";
const MANIFEST: &str = "manifest.json";
const RETIRED: &str = ".retired";
const PART: &str = ".part";
/// Uploads without any change for this long are deleted.
const STALE_UPLOAD: Duration = Duration::from_secs(7 * 24 * 3600);
const CHUNK_LEN: usize = 1 << 20;

/// How many bytes of one file of an upload are already there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    pub name: String,
    pub received: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("invalid manifest: {0}")]
    InvalidManifest(String),
    #[error("this version is already published")]
    AlreadyPublished { same_manifest: bool },
    #[error("not enough free space: {needed_bytes} bytes needed, {free_bytes} free")]
    NoSpace { needed_bytes: u64, free_bytes: u64 },
    #[error("no such upload")]
    UnknownUpload,
    #[error("the manifest lists no such file")]
    UnknownFile,
    #[error("wrong offset, {received} bytes are there")]
    WrongOffset { received: u64 },
    #[error("more bytes than the manifest lists")]
    TooLarge,
    #[error("this file is being written by another request")]
    UploadBusy,
    #[error("files rejected: {}", .0.join(", "))]
    FilesRejected(Vec<String>),
    #[error("no such package")]
    UnknownPackage,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub struct Library {
    root: PathBuf,
    keep_old: Duration,
    min_free_bytes: u64,
    /// What `catalog.json` holds; its lock serialises all catalog changes.
    catalog: Mutex<Catalog>,
    /// Bytes upload writes may still store before failing; `None` is no limit.
    /// Only tests set it, to stand in for a full disk.
    write_budget: Mutex<Option<u64>>,
    /// Upload files a request is writing right now, as `<id>/<version>/<file>`.
    writing: Mutex<HashSet<String>>,
    /// Runs once in `commit` between checking the files and taking the lock
    /// again. Only tests set it, to change the upload in that moment.
    after_commit_check: Mutex<Option<CommitHook>>,
}

/// See [`Library::after_commit_check`].
type CommitHook = Box<dyn FnOnce(&Library) + Send>;

/// Marks one upload file as being written; released when dropped.
pub struct WriteGuard<'a> {
    library: &'a Library,
    key: String,
}

impl Drop for WriteGuard<'_> {
    fn drop(&mut self) {
        self.library
            .writing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.key);
    }
}

impl Library {
    /// Opens (or creates) the library at `root`, brings the catalog in line
    /// with `packages/` and cleans up.
    pub fn open(
        root: &Path,
        keep_old: Duration,
        min_free_bytes: u64,
        now: SystemTime,
    ) -> Result<Library, LibraryError> {
        fs::create_dir_all(root.join(PACKAGES))?;
        fs::create_dir_all(root.join(UPLOADS))?;
        let library = Library {
            root: root.to_path_buf(),
            keep_old,
            min_free_bytes,
            catalog: Mutex::new(empty_catalog()),
            write_budget: Mutex::new(None),
            writing: Mutex::default(),
            after_commit_check: Mutex::new(None),
        };
        {
            let mut catalog = library.lock();
            let stored = fs::read_to_string(root.join(CATALOG))
                .ok()
                .and_then(|text| Catalog::parse(&text, CATALOG).ok());
            // Rebuilding always and comparing covers a missing or broken
            // file, a listed version whose directory is gone and a crash
            // between moving a version and writing the catalog.
            let built = library.rebuild(now)?;
            if stored.as_ref() != Some(&built) {
                library.write_catalog(&built)?;
            }
            *catalog = built;
        }
        library.cleanup(now)?;
        Ok(library)
    }

    pub fn catalog_json(&self) -> Result<Vec<u8>, LibraryError> {
        serde_json::to_vec_pretty(&*self.lock()).map_err(|e| io::Error::other(e).into())
    }

    /// Path and length of `manifest.json` or a file the manifest lists; `None` otherwise.
    pub fn package_file(&self, id: &str, version: &str, name: &str) -> Option<(PathBuf, u64)> {
        if !is_plain_name(id) || !is_plain_name(version) {
            return None;
        }
        let dir = self.package_dir(id, version);
        if name != MANIFEST {
            let text = fs::read_to_string(dir.join(MANIFEST)).ok()?;
            let manifest = RegionManifest::parse(&text, MANIFEST).ok()?;
            if !manifest.files.iter().any(|file| file.name == name) {
                return None;
            }
        }
        let path = dir.join(name);
        let meta = fs::metadata(&path).ok()?;
        meta.is_file().then_some((path, meta.len()))
    }

    /// Begins an upload or resumes the one with the same manifest. Reports how
    /// many bytes of each file are already there.
    pub fn begin_upload(
        &self,
        manifest_json: &[u8],
        now: SystemTime,
    ) -> Result<(RegionManifest, Vec<Received>), LibraryError> {
        let text = std::str::from_utf8(manifest_json)
            .map_err(|_| LibraryError::InvalidManifest("not UTF-8".into()))?;
        let manifest = check_manifest(text)?;
        let (id, version) = (manifest.id.as_str(), manifest.version.as_str());
        let mut catalog = self.lock();
        if let Some(published) = self.published(&mut catalog, &manifest, manifest_json, now)? {
            return Err(published);
        }

        // At most one upload per id: drop other versions and other manifests.
        let id_dir = self.root.join(UPLOADS).join(id);
        for (name, path) in subdirs(&id_dir)? {
            if name != version {
                fs::remove_dir_all(path)?;
            }
        }
        let dir = id_dir.join(version);
        if dir.exists() && fs::read(dir.join(MANIFEST)).ok().as_deref() != Some(manifest_json) {
            fs::remove_dir_all(&dir)?;
        }

        let mut received = Vec::with_capacity(manifest.files.len());
        let mut total: u64 = 0;
        for file in &manifest.files {
            let path = upload_file(&dir, &file.name);
            let mut len = file_len(&path)?;
            if len > file.size {
                fs::remove_file(&path)?;
                len = 0;
            }
            total = total.saturating_add(len);
            received.push(Received {
                name: file.name.clone(),
                received: len,
            });
        }

        let free_bytes = self.free_bytes()?;
        let needed_bytes = manifest
            .size
            .saturating_sub(total)
            .saturating_add(self.min_free_bytes);
        if free_bytes < needed_bytes {
            remove_if_empty(&id_dir)?;
            return Err(LibraryError::NoSpace {
                needed_bytes,
                free_bytes,
            });
        }

        fs::create_dir_all(&dir)?;
        let manifest_path = dir.join(MANIFEST);
        if !manifest_path.exists() {
            // On the disk before the upload counts: received bytes are
            // only resumed under the manifest they belong to.
            let mut file = File::create(&manifest_path)?;
            file.write_all(manifest_json)?;
            file.sync_all()?;
            sync_dir(&dir)?;
            sync_dir(&id_dir)?;
            sync_dir(&self.root.join(UPLOADS))?;
        }
        // Resuming counts as activity for the stale-upload rule.
        File::options()
            .write(true)
            .open(&manifest_path)?
            .set_modified(now)?;
        drop(catalog);
        Ok((manifest, received))
    }

    /// Claims upload file `name` for one writer: while the guard lives, a
    /// second claim fails with `UploadBusy`, so two requests never append to
    /// the same file at once.
    pub fn claim_upload_file(
        &self,
        id: &str,
        version: &str,
        name: &str,
    ) -> Result<WriteGuard<'_>, LibraryError> {
        let key = format!("{id}/{version}/{name}");
        let mut writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if !writing.insert(key.clone()) {
            return Err(LibraryError::UploadBusy);
        }
        Ok(WriteGuard { library: self, key })
    }

    /// File to append to and how many bytes may still come. Fails unless `offset` equals what is there.
    pub fn upload_target(
        &self,
        id: &str,
        version: &str,
        name: &str,
        offset: u64,
    ) -> Result<(PathBuf, u64), LibraryError> {
        let _catalog = self.lock();
        let (dir, manifest, _) = self.read_upload(id, version)?;
        let file = manifest
            .files
            .iter()
            .find(|file| file.name == name)
            .ok_or(LibraryError::UnknownFile)?;
        let path = upload_file(&dir, name);
        let len = file_len(&path)?;
        if len > file.size {
            return Err(LibraryError::TooLarge);
        }
        if offset != len {
            return Err(LibraryError::WrongOffset { received: len });
        }
        Ok((path, file.size - len))
    }

    /// Checks every file of the upload and publishes it as the version of its id.
    pub fn commit(&self, id: &str, version: &str, now: SystemTime) -> Result<(), LibraryError> {
        let (dir, manifest, manifest_json) = {
            let _catalog = self.lock();
            self.read_upload(id, version)?
        };

        // Checksums take long on large packages: computed without the lock,
        // so the catalog stays readable meanwhile.
        let mut rejected = Vec::new();
        let mut bad = Vec::new();
        for file in &manifest.files {
            let path = upload_file(&dir, &file.name);
            let len = file_len(&path)?;
            if len > file.size {
                // Too long can never become right: start the file over.
                rejected.push(file.name.clone());
                bad.push(path);
            } else if len < file.size {
                rejected.push(file.name.clone());
            } else if hash_and_sync(&path)? != file.sha256 {
                rejected.push(file.name.clone());
                bad.push(path);
            }
        }

        let hook = self
            .after_commit_check
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(hook) = hook {
            hook(self);
        }

        let mut catalog = self.lock();
        // The upload may have been replaced or aborted while checking.
        if self.read_upload(id, version)?.2 != manifest_json {
            return Err(LibraryError::UnknownUpload);
        }
        if !rejected.is_empty() {
            for path in bad {
                fs::remove_file(path)?;
            }
            return Err(LibraryError::FilesRejected(rejected));
        }
        // Aborted and begun again with the same manifest while checking, the
        // directory holds other files than those checked: they must at least
        // all be there with their lengths, or an empty version would be listed.
        let missing = incomplete_files(&dir, &manifest);
        if !missing.is_empty() {
            return Err(LibraryError::FilesRejected(missing));
        }
        if let Some(published) = self.published(&mut catalog, &manifest, &manifest_json, now)? {
            if matches!(
                published,
                LibraryError::AlreadyPublished {
                    same_manifest: true
                }
            ) {
                // The same bytes are published already; the upload is spare.
                fs::remove_dir_all(&dir)?;
                remove_if_empty(&self.root.join(UPLOADS).join(id))?;
            }
            return Err(published);
        }
        for file in &manifest.files {
            let part = dir.join(format!("{}{PART}", file.name));
            if part.exists() {
                fs::rename(&part, dir.join(&file.name))?;
            }
        }
        let packages = self.root.join(PACKAGES);
        let target = self.package_dir(id, version);
        fs::create_dir_all(packages.join(id))?;
        fs::rename(&dir, &target)?;
        sync_dir(&target)?;
        sync_dir(&packages.join(id))?;
        sync_dir(&packages)?;
        remove_if_empty(&self.root.join(UPLOADS).join(id))?;
        self.list(&mut catalog, &manifest, now)
    }

    pub fn abort_upload(&self, id: &str, version: &str) -> Result<(), LibraryError> {
        let _catalog = self.lock();
        if !is_plain_name(id) || !is_plain_name(version) {
            return Err(LibraryError::UnknownUpload);
        }
        let id_dir = self.root.join(UPLOADS).join(id);
        let dir = id_dir.join(version);
        if !dir.is_dir() {
            return Err(LibraryError::UnknownUpload);
        }
        fs::remove_dir_all(&dir)?;
        remove_if_empty(&id_dir)?;
        Ok(())
    }

    /// Takes the region out of the catalog; its files follow after `keep_old`.
    pub fn remove_package(&self, id: &str, now: SystemTime) -> Result<(), LibraryError> {
        let mut catalog = self.lock();
        let index = catalog
            .regions
            .iter()
            .position(|entry| entry.id == id)
            .ok_or(LibraryError::UnknownPackage)?;
        let mut next = catalog.clone();
        let entry = next.regions.remove(index);
        // Mark first: a crash before the catalog is written must not bring
        // the region back on the next start.
        mark_retired(&self.package_dir(id, &entry.version), now)?;
        self.write_catalog(&next)?;
        *catalog = next;
        Ok(())
    }

    /// Deletes retired versions after `keep_old` and uploads idle for seven days.
    pub fn cleanup(&self, now: SystemTime) -> Result<(), LibraryError> {
        let catalog = self.lock();
        let now_secs = unix_secs(now);
        for (id, id_dir) in subdirs(&self.root.join(PACKAGES))? {
            for (version, dir) in subdirs(&id_dir)? {
                if listed(&catalog, &id, &version) {
                    continue;
                }
                let stamp = match fs::read_to_string(dir.join(RETIRED)) {
                    Ok(text) => text.trim().parse::<u64>().ok(),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e.into()),
                };
                match stamp {
                    Some(retired) if retired <= now_secs => {
                        if now_secs - retired >= self.keep_old.as_secs() {
                            fs::remove_dir_all(&dir)?;
                        }
                    }
                    // A stamp from a clock that ran ahead (or a broken one)
                    // restarts the waiting time instead of deleting.
                    _ => mark_retired(&dir, now)?,
                }
            }
            remove_if_empty(&id_dir)?;
        }
        for (_, id_dir) in subdirs(&self.root.join(UPLOADS))? {
            for (_, dir) in subdirs(&id_dir)? {
                let newest = newest_change(&dir)?;
                if now
                    .duration_since(newest)
                    .is_ok_and(|idle| idle >= STALE_UPLOAD)
                {
                    fs::remove_dir_all(&dir)?;
                }
            }
            remove_if_empty(&id_dir)?;
        }
        Ok(())
    }

    /// Free bytes on the library's disk for users without special rights.
    pub fn free_bytes(&self) -> Result<u64, LibraryError> {
        Ok(free_bytes(&self.root)?)
    }

    /// Makes upload writes fail with "no space" once `bytes` more have been
    /// stored; `None` lifts the limit. For tests.
    #[doc(hidden)]
    pub fn fail_writes_after(&self, bytes: Option<u64>) {
        *self
            .write_budget
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = bytes;
    }

    /// Runs `hook` once in the next `commit`, after the files were checked
    /// and before the lock is taken again. For tests.
    #[doc(hidden)]
    pub fn after_commit_check(&self, hook: impl FnOnce(&Library) + Send + 'static) {
        *self
            .after_commit_check
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(hook));
    }

    /// How many of `len` bytes the next upload write may store: all of them
    /// unless a test limited the writes.
    pub(crate) fn allowed_write(&self, len: usize) -> usize {
        let mut budget = self
            .write_budget
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match budget.as_mut() {
            None => len,
            Some(left) => {
                let allowed = usize::try_from(*left).map_or(len, |left| left.min(len));
                *left -= allowed as u64;
                allowed
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, Catalog> {
        self.catalog.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn package_dir(&self, id: &str, version: &str) -> PathBuf {
        self.root.join(PACKAGES).join(id).join(version)
    }

    /// `AlreadyPublished` if `packages/<id>/<version>` exists, `None` if the
    /// version may be uploaded. A retired copy with the same manifest is
    /// listed again instead; one with another manifest blocks the version
    /// until cleanup deletes it, because phones may still be reading it.
    fn published(
        &self,
        catalog: &mut MutexGuard<'_, Catalog>,
        manifest: &RegionManifest,
        manifest_json: &[u8],
        now: SystemTime,
    ) -> Result<Option<LibraryError>, LibraryError> {
        let (id, version) = (manifest.id.as_str(), manifest.version.as_str());
        let dir = self.package_dir(id, version);
        let stored = match fs::read(dir.join(MANIFEST)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !dir.exists() => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        let same_manifest = stored == manifest_json;
        if same_manifest && !listed(catalog, id, version) {
            if !files_complete(&dir, manifest) {
                return Ok(Some(LibraryError::AlreadyPublished {
                    same_manifest: false,
                }));
            }
            match fs::remove_file(dir.join(RETIRED)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => sync_dir(&dir)?,
            }
            self.list(catalog, manifest, now)?;
        }
        Ok(Some(LibraryError::AlreadyPublished { same_manifest }))
    }

    /// Makes the version in `packages/` the one listed for its id; the
    /// version listed before is retired.
    fn list(
        &self,
        catalog: &mut MutexGuard<'_, Catalog>,
        manifest: &RegionManifest,
        now: SystemTime,
    ) -> Result<(), LibraryError> {
        let (id, version) = (manifest.id.as_str(), manifest.version.as_str());
        let mut next = (**catalog).clone();
        if let Some(previous) = next.regions.iter().position(|entry| entry.id == id) {
            let old = next.regions.remove(previous);
            mark_retired(&self.package_dir(id, &old.version), now)?;
        }
        next.regions
            .push(CatalogEntry::of(manifest, package_path(id, version)));
        next.regions.sort_by(|a, b| a.id.cmp(&b.id));
        self.write_catalog(&next)?;
        **catalog = next;
        Ok(())
    }

    /// Directory, manifest and manifest bytes of a running upload.
    fn read_upload(
        &self,
        id: &str,
        version: &str,
    ) -> Result<(PathBuf, RegionManifest, Vec<u8>), LibraryError> {
        if !is_plain_name(id) || !is_plain_name(version) {
            return Err(LibraryError::UnknownUpload);
        }
        let dir = self.root.join(UPLOADS).join(id).join(version);
        let bytes = match fs::read(dir.join(MANIFEST)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(LibraryError::UnknownUpload);
            }
            Err(e) => return Err(e.into()),
        };
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| LibraryError::InvalidManifest("not UTF-8".into()))?;
        let manifest = check_manifest(text)?;
        Ok((dir, manifest, bytes))
    }

    /// The catalog `packages/` calls for: per id the highest version that is
    /// not retired and has a valid manifest and files of the listed lengths. Other versions not yet retired
    /// (left by a crash) are retired now.
    fn rebuild(&self, now: SystemTime) -> Result<Catalog, LibraryError> {
        let mut catalog = empty_catalog();
        for (id, id_dir) in subdirs(&self.root.join(PACKAGES))? {
            let mut active = Vec::new();
            for (version, dir) in subdirs(&id_dir)? {
                if !dir.join(RETIRED).exists() {
                    active.push((version, dir));
                }
            }
            let best = active
                .iter()
                .filter_map(|(version, dir)| {
                    let text = fs::read_to_string(dir.join(MANIFEST)).ok()?;
                    let manifest = check_manifest(&text).ok()?;
                    let valid = manifest.id == id
                        && &manifest.version == version
                        && files_complete(dir, &manifest);
                    valid.then_some(manifest)
                })
                .max_by(|a, b| a.version.cmp(&b.version));
            for (version, dir) in &active {
                if best.as_ref().is_none_or(|best| &best.version != version) {
                    mark_retired(dir, now)?;
                }
            }
            if let Some(manifest) = best {
                let path = package_path(&id, &manifest.version);
                catalog.regions.push(CatalogEntry::of(&manifest, path));
            }
        }
        Ok(catalog)
    }

    /// Replaces `catalog.json` as a whole.
    fn write_catalog(&self, catalog: &Catalog) -> Result<(), LibraryError> {
        let json = serde_json::to_vec_pretty(catalog).map_err(io::Error::other)?;
        let tmp = self.root.join(CATALOG_TMP);
        fs::write(&tmp, json)?;
        File::open(&tmp)?.sync_all()?;
        fs::rename(&tmp, self.root.join(CATALOG))?;
        sync_dir(&self.root)?;
        Ok(())
    }
}

fn empty_catalog() -> Catalog {
    Catalog {
        format: FORMAT,
        regions: Vec::new(),
    }
}

fn listed(catalog: &Catalog, id: &str, version: &str) -> bool {
    catalog
        .regions
        .iter()
        .any(|entry| entry.id == id && entry.version == version)
}

fn package_path(id: &str, version: &str) -> String {
    format!("{PACKAGES}/{id}/{version}")
}

/// The checks of the apps plus those the server needs to use the manifest
/// for paths and space.
fn check_manifest(text: &str) -> Result<RegionManifest, LibraryError> {
    let invalid = LibraryError::InvalidManifest;
    let manifest = RegionManifest::parse(text, MANIFEST).map_err(|e| invalid(e.to_string()))?;
    if !is_plain_name(&manifest.version) {
        return Err(invalid(format!(
            "unexpected version {:?}",
            manifest.version
        )));
    }
    let mut names = HashSet::new();
    let mut sum: u64 = 0;
    for file in &manifest.files {
        if file.name == MANIFEST || !names.insert(file.name.as_str()) {
            return Err(invalid(format!("unexpected file name {:?}", file.name)));
        }
        // An empty file would never be sent, so the upload could not end.
        if file.size == 0 {
            return Err(invalid(format!("{} is empty", file.name)));
        }
        sum = sum
            .checked_add(file.size)
            .ok_or_else(|| invalid("file sizes overflow".into()))?;
    }
    if sum != manifest.size {
        return Err(invalid(format!(
            "size {} is not the sum of the files, {sum}",
            manifest.size
        )));
    }
    Ok(manifest)
}

/// The file of an upload: the final name if a commit got that far, else the part file.
fn upload_file(dir: &Path, name: &str) -> PathBuf {
    let done = dir.join(name);
    if done.is_file() {
        done
    } else {
        dir.join(format!("{name}{PART}"))
    }
}

/// Length of a file; 0 if it does not exist.
pub(crate) fn file_len(path: &Path) -> io::Result<u64> {
    match fs::metadata(path) {
        Ok(meta) => Ok(meta.len()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

/// Free bytes on the disk of `dir` for users without special rights.
pub(crate) fn free_bytes(dir: &Path) -> io::Result<u64> {
    let disk = rustix::fs::statvfs(dir).map_err(io::Error::from)?;
    disk.f_bavail
        .checked_mul(disk.f_frsize)
        .ok_or_else(|| io::Error::other("the free space cannot be counted"))
}

/// SHA-256 of a file, which is also flushed to the disk.
pub(crate) fn hash_and_sync(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0u8; CHUNK_LEN];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        hasher.update(&chunk[..n]);
    }
    file.sync_all()?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn unix_secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn mark_retired(dir: &Path, now: SystemTime) -> io::Result<()> {
    let mut file = File::create(dir.join(RETIRED))?;
    file.write_all(unix_secs(now).to_string().as_bytes())?;
    file.sync_all()?;
    sync_dir(dir)
}

pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

/// The files of an upload that are not there with the length the manifest
/// lists. Looks at the metadata only.
fn incomplete_files(dir: &Path, manifest: &RegionManifest) -> Vec<String> {
    manifest
        .files
        .iter()
        .filter(|file| {
            !fs::metadata(upload_file(dir, &file.name))
                .is_ok_and(|meta| meta.is_file() && meta.len() == file.size)
        })
        .map(|file| file.name.clone())
        .collect()
}

/// Whether every file the manifest lists is there with its length.
fn files_complete(dir: &Path, manifest: &RegionManifest) -> bool {
    manifest.files.iter().all(|file| {
        fs::metadata(dir.join(&file.name))
            .is_ok_and(|meta| meta.is_file() && meta.len() == file.size)
    })
}

/// Subdirectories with UTF-8 names, sorted; none if `dir` does not exist.
fn subdirs(dir: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut dirs = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string() {
            dirs.push((name, entry.path()));
        }
    }
    dirs.sort();
    Ok(dirs)
}

fn remove_if_empty(dir: &Path) -> io::Result<()> {
    match fs::read_dir(dir) {
        Ok(mut entries) => match entries.next() {
            None => fs::remove_dir(dir),
            Some(_) => Ok(()),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// When anything in an upload directory last changed.
fn newest_change(dir: &Path) -> io::Result<SystemTime> {
    let mut newest = fs::metadata(dir)?.modified()?;
    for entry in fs::read_dir(dir)? {
        newest = newest.max(entry?.metadata()?.modified()?);
    }
    Ok(newest)
}
