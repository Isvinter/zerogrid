//! A store in memory, with the bytes of files in a throw-away folder. It
//! keeps the rules a real store must keep: `take` writes only if `rev` is
//! still `seen`, `accepted` marks only that `rev` as synchronised, a file is
//! held if its bytes are there. Deleting a tour drops its photos, as they
//! count as deleted with it.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::path::PathBuf;

use core_sync::items::{FileRef, Item, KIND_MEDIA, KIND_TRACK, ROLE_FILE, ServerItem, sha_hex};
use core_sync::store::{FileJob, LocalItem, LocalState, ReadSeek, Store, StoreError, Took};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use uuid::Uuid;

struct Entry {
    item: Item,
    rev: i64,
    synced: i64,
}

pub struct MemoryStore {
    dir: TempDir,
    cursor: i64,
    entries: BTreeMap<Uuid, Entry>,
    /// Files the server is known to hold completely.
    server_has: HashSet<[u8; 32]>,
    /// Switch: the next so many `accepted` are lost.
    pub drop_accepted: u32,
    /// Switch: files the user asked for.
    pub force: HashSet<[u8; 32]>,
    /// Switch: `changed` returns all changed entries, whatever `limit` says.
    pub ignore_limit: bool,
    /// Switch: failed files are offered again, as by a store that re-hashes.
    pub relist_failed: bool,
    /// Switch: another round is always wanted.
    pub always_wanted: bool,
    /// The files moved, whenever `entries_done` was called.
    pub entries_done: Vec<usize>,
    moved: usize,
    pub upload_failed: Vec<[u8; 32]>,
    pub download_failed: Vec<[u8; 32]>,
    pub rejected: Vec<(Uuid, String)>,
}

fn err(e: impl std::fmt::Display) -> StoreError {
    StoreError(e.to_string())
}

fn sha_of(file: &FileRef) -> [u8; 32] {
    core_sync::items::sha_from_hex(&file.sha256).unwrap()
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("files")).unwrap();
        fs::create_dir_all(dir.path().join("parts")).unwrap();
        MemoryStore {
            dir,
            cursor: 0,
            entries: BTreeMap::new(),
            server_has: HashSet::new(),
            drop_accepted: 0,
            force: HashSet::new(),
            ignore_limit: false,
            relist_failed: false,
            always_wanted: false,
            entries_done: Vec::new(),
            moved: 0,
            upload_failed: Vec::new(),
            download_failed: Vec::new(),
            rejected: Vec::new(),
        }
    }

    fn file_path(&self, sha: &[u8; 32]) -> PathBuf {
        self.dir.path().join("files").join(sha_hex(sha))
    }

    /// A local change by the user.
    pub fn edit(&mut self, item: Item) {
        if item.deleted {
            self.drop_children(item.id);
        }
        let entry = self.entries.entry(item.id).or_insert(Entry {
            item: item.clone(),
            rev: 0,
            synced: 0,
        });
        entry.item = item;
        entry.rev += 1;
    }

    /// Keeps `bytes` as a local file and names it.
    pub fn add_file(&mut self, bytes: &[u8]) -> FileRef {
        let sha: [u8; 32] = Sha256::digest(bytes).into();
        fs::write(self.file_path(&sha), bytes).unwrap();
        FileRef {
            role: ROLE_FILE.into(),
            sha256: sha_hex(&sha),
            size: bytes.len() as u64,
            present: false,
        }
    }

    /// Switch: the local bytes change after hashing.
    pub fn corrupt(&mut self, sha: &[u8; 32]) {
        let path = self.file_path(sha);
        let mut bytes = fs::read(&path).unwrap();
        bytes[0] ^= 0xff;
        fs::write(path, bytes).unwrap();
    }

    pub fn holds(&self, sha: &[u8; 32]) -> bool {
        self.file_path(sha).is_file()
    }

    pub fn get(&self, id: Uuid) -> Option<&Item> {
        self.entries.get(&id).map(|e| &e.item)
    }

    pub fn is_changed(&self, id: Uuid) -> bool {
        self.entries.get(&id).is_some_and(|e| e.rev > e.synced)
    }

    pub fn cursor_value(&self) -> i64 {
        self.cursor
    }

    fn drop_children(&mut self, parent: Uuid) {
        self.entries.retain(|_, e| e.item.parent != Some(parent));
    }

    fn alive(&self, id: Uuid) -> bool {
        self.entries.get(&id).is_some_and(|e| !e.item.deleted)
    }

    /// Files of living entries the server knows, with the given test.
    fn jobs(&self, skip: &HashSet<[u8; 32]>, wanted: impl Fn(&[u8; 32]) -> bool) -> Vec<FileJob> {
        let mut seen = HashSet::new();
        let mut jobs = Vec::new();
        for entry in self.entries.values() {
            let living = !entry.item.deleted && entry.item.parent.is_none_or(|p| self.alive(p));
            if !living || entry.synced == 0 {
                continue;
            }
            for file in &entry.item.files {
                let sha = sha_of(file);
                if !skip.contains(&sha) && wanted(&sha) && seen.insert(sha) {
                    jobs.push(FileJob {
                        sha256: sha,
                        size: file.size,
                        large: file.role == ROLE_FILE,
                        force: self.force.contains(&sha),
                    });
                }
            }
        }
        jobs
    }

    fn note_present(&mut self, files: &[FileRef]) {
        for file in files.iter().filter(|f| f.present) {
            self.server_has.insert(sha_of(file));
        }
    }
}

impl Store for MemoryStore {
    fn cursor(&mut self) -> Result<i64, StoreError> {
        Ok(self.cursor)
    }

    fn set_cursor(&mut self, seq: i64) -> Result<(), StoreError> {
        self.cursor = seq;
        Ok(())
    }

    fn state(&mut self, kind: &str, id: Uuid) -> Result<Option<LocalState>, StoreError> {
        Ok(self
            .entries
            .get(&id)
            .filter(|e| e.item.kind == kind)
            .map(|e| LocalState {
                rev: e.rev,
                changed: e.rev > e.synced,
                updated_at_ms: e.item.updated_at_ms,
            }))
    }

    fn take(&mut self, item: &ServerItem, seen: Option<i64>) -> Result<Took, StoreError> {
        let remote = &item.item;
        if ![KIND_TRACK, KIND_MEDIA].contains(&remote.kind.as_str()) || remote.format != 1 {
            return Ok(Took::Skipped);
        }
        if self.entries.get(&remote.id).map(|e| e.rev) != seen {
            return Ok(Took::Changed);
        }
        if remote.parent.is_some_and(|p| !self.alive(p)) {
            return Ok(Took::Skipped);
        }
        let revived = self
            .entries
            .get(&remote.id)
            .is_some_and(|e| e.item.deleted && !remote.deleted);
        if remote.deleted {
            self.drop_children(remote.id);
        }
        self.note_present(&remote.files);
        let rev = seen.unwrap_or(0) + 1;
        self.entries.insert(
            remote.id,
            Entry {
                item: remote.clone(),
                rev,
                synced: rev,
            },
        );
        Ok(if revived { Took::Revived } else { Took::Done })
    }

    fn changed(
        &mut self,
        limit: usize,
        skip: &HashSet<Uuid>,
    ) -> Result<Vec<LocalItem>, StoreError> {
        let mut found: Vec<LocalItem> = self
            .entries
            .values()
            .filter(|e| e.rev > e.synced && !skip.contains(&e.item.id))
            .map(|e| LocalItem {
                item: e.item.clone(),
                rev: e.rev,
            })
            .collect();
        found.sort_by_key(|l| l.item.parent.is_some());
        if !self.ignore_limit {
            found.truncate(limit);
        }
        Ok(found)
    }

    fn accepted(
        &mut self,
        _kind: &str,
        id: Uuid,
        rev: i64,
        files: &[FileRef],
    ) -> Result<(), StoreError> {
        if self.drop_accepted > 0 {
            self.drop_accepted -= 1;
            return Ok(());
        }
        self.note_present(files);
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.synced = entry.synced.max(rev);
        }
        Ok(())
    }

    fn rejected(
        &mut self,
        _kind: &str,
        id: Uuid,
        _rev: i64,
        reason: &str,
    ) -> Result<(), StoreError> {
        self.rejected.push((id, reason.to_owned()));
        Ok(())
    }

    fn entries_done(&mut self) {
        self.entries_done.push(self.moved);
    }

    fn round_wanted(&mut self) -> bool {
        self.always_wanted
    }

    fn uploads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError> {
        Ok(self.jobs(skip, |sha| {
            self.holds(sha)
                && !self.server_has.contains(sha)
                && (self.relist_failed || !self.upload_failed.contains(sha))
        }))
    }

    fn open_file(&mut self, sha256: &[u8; 32]) -> Result<Box<dyn ReadSeek>, StoreError> {
        Ok(Box::new(File::open(self.file_path(sha256)).map_err(err)?))
    }

    fn uploaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        self.server_has.insert(*sha256);
        self.moved += 1;
        Ok(())
    }

    fn upload_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        self.upload_failed.push(*sha256);
        Ok(())
    }

    fn downloads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError> {
        Ok(self.jobs(skip, |sha| {
            !self.holds(sha)
                && self.server_has.contains(sha)
                && (self.relist_failed || !self.download_failed.contains(sha))
        }))
    }

    fn part_path(&mut self, sha256: &[u8; 32]) -> Result<PathBuf, StoreError> {
        Ok(self
            .dir
            .path()
            .join("parts")
            .join(format!("{}.part", sha_hex(sha256))))
    }

    fn downloaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        let part = self.part_path(sha256)?;
        self.moved += 1;
        fs::rename(part, self.file_path(sha256)).map_err(err)
    }

    fn download_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        self.download_failed.push(*sha256);
        Ok(())
    }
}
