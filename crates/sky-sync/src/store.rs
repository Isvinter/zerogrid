//! The store of a sync round over the flights folder: before each round the
//! folder is read into `state.json` ([`scan`]); the round then takes the
//! server's recordings, sends Sky's own and moves their IGC files.
//!
//! Every call takes the lock of the folder for itself and checks that the
//! sign-in it runs for is still the one stored: a round that goes on after
//! signing out writes nothing. A file of a recording counts as here only
//! while it lies in the folder as it was hashed. A file that vanished is no
//! deletion: its entry wants it back. Only [`crate::SkySync::delete_flight`]
//! deletes.

use std::collections::HashSet;
use std::fmt::Display;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use core_sync::content::{RECORDING_FORMAT, RecordingData};
use core_sync::items::{
    FileRef, Item, KIND_RECORDING, ROLE_IGC, ServerItem, sha_from_hex, sha_hex,
};
use core_sync::store::{FileJob, LocalItem, LocalState, ReadSeek, Store, StoreError, Took};
use core_transfer::wire::sha256;
use core_transfer::{MAX_IGC_BYTES, recording_id};
use flight_core::flight_recording::FlightRecording;
use flight_core::flightlog;
use flight_core::time::UtcDateTime;
use uuid::Uuid;
use vario_engine::flights;

use crate::account::Account;
use crate::state::{Entry, Folder, Locked, State, sync_dir};

/// The text of the error of a store whose sign-in is gone.
pub(crate) const GONE: &str = "the account is not on this device";
/// The reason of a problem of an entry whose file is not here as it was hashed.
pub(crate) const MISSING_FILE: &str = "missing_file";
/// The reason of a refused server entry: not a recording Sky can take.
const INVALID: &str = "invalid";
/// A time further ahead than this is set to now before a round.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// The start of the names of fetched files on their way into the flights folder.
const PLACING: &str = ".sky-sync-";

pub(crate) fn now_ms() -> i64 {
    let elapsed = UNIX_EPOCH.elapsed().unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

fn err(e: impl Display) -> StoreError {
    StoreError(e.to_string())
}

/// A name the flight list shows, and that can never reach outside the folder.
pub(crate) fn is_flight_file_name(name: &str) -> bool {
    name.ends_with(".igc")
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && !name.contains("..")
}

/// The content of a file, or `None` if it cannot be read or is larger than any IGC file.
pub(crate) fn read_limited(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_IGC_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_IGC_BYTES).then_some(bytes)
}

pub(crate) fn modified_ns(meta: &Metadata) -> Option<u64> {
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_nanos()).ok()
}

/// The recording of a file of the flight list if it goes to the account:
/// readable, with a detected takeoff, not too large (`bytes` is `None`
/// then), and a flight as Base reads it.
pub(crate) fn sendable(
    flight: &flights::FlightEntry,
    bytes: Option<&[u8]>,
) -> Option<FlightRecording> {
    let shown = flight.summary.is_some() && flight.takeoff_detected;
    FlightRecording::read(bytes.filter(|_| shown)?).ok()
}

/// Reads the flights folder into `state` (see the module): new files that
/// go to the account get an entry, known ones are hashed again only if
/// their size or time changed, and a live entry whose file is gone wants it back.
pub(crate) fn scan(state: &mut State, flights_dir: &Path, now: i64) -> io::Result<()> {
    let listed = flights::list(flights_dir)?;
    let present: HashSet<&str> = listed.iter().map(|f| f.file_name.as_str()).collect();
    for flight in &listed {
        let name = flight.file_name.as_str();
        let path = flights_dir.join(name);
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let (size, modified) = (meta.len(), modified_ns(&meta));
        let known = state.by_file_name(name);
        if let Some(entry) = known.and_then(|id| state.entries.get(&id))
            && entry.size == size
            && modified.is_some()
            && entry.modified_ns == modified
        {
            continue;
        }
        let bytes = read_limited(&path);
        if let Some(entry) = known.and_then(|id| state.entries.get_mut(&id)) {
            if bytes.as_deref().map(sha256) == Some(entry.sha256) {
                (entry.size, entry.modified_ns) = (size, modified);
                continue;
            }
            // Another file under its name: its own is gone.
            entry.wanted = true;
            entry.modified_ns = None;
        }
        let Some(bytes) = bytes else {
            continue;
        };
        let Some(recording) = sendable(flight, Some(&bytes)) else {
            continue;
        };
        let file = Found {
            name,
            sha256: sha256(&bytes),
            size,
            modified,
            last_ms: recording.points.last().map_or(now, |p| p.time_ms),
        };
        adopt(state, &file, &present, now);
    }
    for entry in state.entries.values_mut() {
        if entry.here()
            && !entry
                .file_name
                .as_deref()
                .is_some_and(|n| present.contains(n))
        {
            entry.wanted = true;
            entry.modified_ns = None;
        }
    }
    Ok(())
}

/// A file of the folder that goes to the account.
struct Found<'a> {
    name: &'a str,
    sha256: [u8; 32],
    size: u64,
    modified: Option<u64>,
    last_ms: i64,
}

/// Gives `file` its entry: a new one at the time of its end, one deleted
/// here lives again (a change at `now`), one that wanted its file has it.
/// A copy of a file that lies here under another name is left alone.
fn adopt(state: &mut State, file: &Found<'_>, present: &HashSet<&str>, now: i64) {
    let id = recording_id(&file.sha256);
    let Some(entry) = state.entries.get_mut(&id) else {
        state.entries.insert(
            id,
            Entry {
                file_name: Some(file.name.to_owned()),
                sha256: file.sha256,
                size: file.size,
                modified_ns: file.modified,
                rev: 1,
                server_rev: 0,
                updated_at_ms: file.last_ms,
                deleted: false,
                at_server: false,
                wanted: false,
                failed: false,
                problem: None,
            },
        );
        return;
    };
    let elsewhere = entry.here()
        && entry
            .file_name
            .as_deref()
            .is_some_and(|n| n != file.name && present.contains(n));
    if elsewhere {
        return;
    }
    if entry.deleted {
        entry.deleted = false;
        entry.at_server = false;
        entry.rev += 1;
        entry.updated_at_ms = now.max(entry.updated_at_ms + 1);
        entry.problem = None;
    }
    entry.file_name = Some(file.name.to_owned());
    (entry.size, entry.modified_ns) = (file.size, file.modified);
    entry.wanted = false;
    entry.failed = false;
    if entry.problem.as_deref() == Some(MISSING_FILE) {
        entry.problem = None;
    }
}

/// Changed entries more than a day ahead of `now` get `now` (rule of
/// `core-app`): a clock that was wrong when the flight was recorded.
pub(crate) fn restamp_future(state: &mut State, now: i64) {
    for entry in state.entries.values_mut() {
        if entry.changed() && entry.updated_at_ms > now.saturating_add(DAY_MS) {
            entry.updated_at_ms = now;
            entry.rev += 1;
            entry.problem = None;
        }
    }
}

/// Marks the recording `id` as deleted here, a change at `now`.
pub(crate) fn mark_deleted(state: &mut State, id: Uuid, sha256: [u8; 32], size: u64, now: i64) {
    match state.entries.get_mut(&id) {
        Some(entry) => {
            entry.rev += 1;
            entry.updated_at_ms = now.max(entry.updated_at_ms + 1);
            forget_file(entry);
        }
        // Not known yet: the server's state, if it has one, must not bring it back.
        None => {
            state.entries.insert(
                id,
                Entry {
                    file_name: None,
                    sha256,
                    size,
                    modified_ns: None,
                    rev: 1,
                    server_rev: 0,
                    updated_at_ms: now,
                    deleted: true,
                    at_server: false,
                    wanted: false,
                    failed: false,
                    problem: None,
                },
            );
        }
    }
}

/// The entry is deleted: it has no file and wants none.
fn forget_file(entry: &mut Entry) {
    entry.deleted = true;
    entry.file_name = None;
    entry.modified_ns = None;
    entry.at_server = false;
    entry.wanted = false;
    entry.failed = false;
    entry.problem = None;
}

/// Removes `dir/name` if it is the file of `sha256`; another file there stays.
fn remove_if_same(dir: &Path, name: &str, sha: &[u8; 32]) -> io::Result<()> {
    let path = dir.join(name);
    if read_limited(&path).is_none_or(|bytes| &sha256(&bytes) != sha) {
        return Ok(());
    }
    match fs::remove_file(&path) {
        Ok(()) => sync_dir(dir),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The one IGC file of a live server state, if Sky can take it: a recording
/// of format 1 with its data, exactly one file `igc` not larger than any IGC
/// file, whose content gives the entry's id.
fn acceptable(remote: &Item) -> Option<([u8; 32], &FileRef, RecordingData)> {
    if remote.format != RECORDING_FORMAT {
        return None;
    }
    let data = serde_json::from_value::<RecordingData>(remote.data.clone()).ok()?;
    let [named] = remote.files.as_slice() else {
        return None;
    };
    let sha = sha_from_hex(&named.sha256)?;
    let fits =
        named.role == ROLE_IGC && named.size <= MAX_IGC_BYTES && recording_id(&sha) == remote.id;
    fits.then_some((sha, named, data))
}

/// The name a fetched file gets: the one of its entry if the flight list
/// shows such names, else the one Sky gives a recording with its start.
fn name_for(entry: &Entry, recording: &FlightRecording) -> String {
    match entry
        .file_name
        .as_deref()
        .filter(|n| is_flight_file_name(n))
    {
        Some(name) => name.to_owned(),
        None => {
            let start_ms = recording.points.first().map_or(0, |p| p.time_ms);
            flightlog::file_name(UtcDateTime::from_unix_seconds(start_ms.div_euclid(1000)))
        }
    }
}

/// `dir/name`, or with `-2`, `-3`, … before the ending if that is taken.
fn unused_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let stem = name.strip_suffix(".igc").unwrap_or(name);
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}.igc")))
        .find(|path| fs::symlink_metadata(path).is_err())
        .unwrap_or(first)
}

/// Writes `bytes` next to `dir/name` and renames it there (or to a free
/// name, see [`unused_path`]): the folder never holds half a file. Returns
/// the path it got.
fn place(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{PLACING}{}.part", Uuid::now_v7().simple()));
    let result = (|| -> io::Result<PathBuf> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        let target = unused_path(dir, name);
        fs::rename(&temp, &target)?;
        Ok(target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    let target = result?;
    sync_dir(dir)?;
    Ok(target)
}

/// Removes fetched files a power failure left on their way into the folder.
pub(crate) fn remove_placing(flights_dir: &Path) {
    let Ok(entries) = fs::read_dir(flights_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(PLACING) && name.ends_with(".part") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The entries of Sky's recordings as a `core_sync::Store`.
pub(crate) struct FolderStore<'a> {
    folder: &'a Folder,
    /// The sign-in the round runs for.
    account: Account,
}

impl<'a> FolderStore<'a> {
    pub fn new(folder: &'a Folder, account: Account) -> FolderStore<'a> {
        FolderStore { folder, account }
    }

    /// The lock of the folder, while the sign-in is still the one of the round.
    fn locked(&self) -> Result<Locked<'a>, StoreError> {
        let locked = self.folder.lock();
        match locked.account() {
            Some(now) if now.same_device(&self.account) && now.token.is_some() => Ok(locked),
            _ => Err(StoreError(GONE.into())),
        }
    }

    /// Changes the state under the lock and writes it if it changed.
    fn change<T>(
        &self,
        f: impl FnOnce(&mut State) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let mut locked = self.locked()?;
        let mut state = locked.state().clone();
        let out = f(&mut state)?;
        locked.save(state).map_err(err)?;
        Ok(out)
    }

    /// Reads the flights folder into the state, before a round.
    pub fn before_round(&self) -> Result<(), StoreError> {
        let flights_dir = &self.folder.flights_dir;
        self.change(|state| {
            let now = now_ms();
            scan(state, flights_dir, now).map_err(err)?;
            restamp_future(state, now);
            Ok(())
        })
    }

    fn part_file(&self, sha: &[u8; 32]) -> PathBuf {
        self.folder.parts_dir().join(sha_hex(sha))
    }

    /// The entry as it goes to the server; `None` if its file is not here
    /// as it was hashed (it gets a problem).
    fn draft(&self, id: Uuid, entry: &mut Entry) -> Option<LocalItem> {
        let mut item = Item {
            kind: KIND_RECORDING.into(),
            id,
            parent: None,
            updated_at_ms: entry.updated_at_ms,
            deleted: entry.deleted,
            format: RECORDING_FORMAT,
            data: serde_json::Value::Null,
            files: Vec::new(),
        };
        if !entry.deleted {
            let read = entry
                .file_name
                .as_deref()
                .filter(|_| entry.here())
                .and_then(|name| read_limited(&self.folder.flights_dir.join(name)))
                .filter(|bytes| sha256(bytes) == entry.sha256)
                .and_then(|bytes| Some((FlightRecording::read(&bytes).ok()?, bytes.len())));
            let (Some((recording, size)), Some(name)) = (read, entry.file_name.clone()) else {
                entry.problem = Some(MISSING_FILE.into());
                return None;
            };
            let data = RecordingData {
                file_name: name,
                device: recording.device.clone(),
                first_ms: recording.points.first().map_or(0, |p| p.time_ms),
                last_ms: recording.points.last().map_or(0, |p| p.time_ms),
            };
            item.data = serde_json::to_value(data).ok()?;
            item.files.push(FileRef {
                role: ROLE_IGC.into(),
                sha256: sha_hex(&entry.sha256),
                size: size as u64,
                present: false,
            });
        }
        Some(LocalItem {
            item,
            rev: entry.rev,
        })
    }

    fn take_live(state: &mut State, remote: &Item) -> Took {
        let id = remote.id;
        let Some((sha, named, data)) = acceptable(remote) else {
            if !state.entries.contains_key(&id) {
                state.refused.insert(id, INVALID.into());
            }
            return Took::Skipped;
        };
        state.refused.remove(&id);
        let shown = Some(data.file_name).filter(|n| is_flight_file_name(n));
        let Some(entry) = state.entries.get_mut(&id) else {
            state.entries.insert(
                id,
                Entry {
                    file_name: shown,
                    sha256: sha,
                    size: named.size,
                    modified_ns: None,
                    rev: 1,
                    server_rev: 1,
                    updated_at_ms: remote.updated_at_ms,
                    deleted: false,
                    at_server: named.present,
                    wanted: true,
                    failed: false,
                    problem: None,
                },
            );
            return Took::Done;
        };
        // Another file under its id cannot be the same recording.
        if entry.sha256 != sha {
            return Took::Skipped;
        }
        if entry.deleted {
            // Lives again: its file is fetched.
            entry.deleted = false;
            entry.wanted = true;
            entry.failed = false;
            entry.file_name = shown;
            entry.size = named.size;
        }
        // The server has the file now: one that failed is tried again.
        if named.present && !entry.at_server {
            entry.failed = false;
        }
        entry.at_server = named.present;
        entry.server_rev = entry.rev;
        entry.updated_at_ms = remote.updated_at_ms;
        entry.problem = None;
        Took::Done
    }

    fn take_deletion(state: &mut State, flights_dir: &Path, remote: &Item) -> io::Result<Took> {
        state.refused.remove(&remote.id);
        let Some(entry) = state.entries.get_mut(&remote.id) else {
            return Ok(Took::Skipped);
        };
        if !entry.deleted {
            if let Some(name) = entry.file_name.as_deref().filter(|_| entry.here()) {
                remove_if_same(flights_dir, name, &entry.sha256)?;
            }
            forget_file(entry);
        }
        entry.server_rev = entry.rev;
        entry.updated_at_ms = remote.updated_at_ms;
        entry.problem = None;
        Ok(Took::Done)
    }
}

impl Store for FolderStore<'_> {
    fn cursor(&mut self) -> Result<i64, StoreError> {
        let locked = self.locked()?;
        Ok(locked.account().map_or(0, |a| a.cursor))
    }

    fn set_cursor(&mut self, seq: i64) -> Result<(), StoreError> {
        let locked = self.locked()?;
        let Some(mut account) = locked.account() else {
            return Err(StoreError(GONE.into()));
        };
        account.cursor = seq;
        account.write(&self.folder.dir).map_err(err)
    }

    fn state(&mut self, kind: &str, id: Uuid) -> Result<Option<LocalState>, StoreError> {
        if kind != KIND_RECORDING {
            return Ok(None);
        }
        let mut locked = self.locked()?;
        Ok(locked.state().entries.get(&id).map(|entry| LocalState {
            rev: entry.rev,
            changed: entry.changed(),
            updated_at_ms: entry.updated_at_ms,
        }))
    }

    fn take(&mut self, item: &ServerItem, seen: Option<i64>) -> Result<Took, StoreError> {
        let remote = &item.item;
        // Sky keeps nothing but recordings.
        if remote.kind != KIND_RECORDING {
            return Ok(Took::Skipped);
        }
        let flights_dir = self.folder.flights_dir.clone();
        let mut unwanted = None;
        let took = self.change(|state| {
            if state.entries.get(&remote.id).map(|e| e.rev) != seen {
                return Ok(Took::Changed);
            }
            match remote.deleted {
                true => {
                    unwanted = state.entries.get(&remote.id).map(|e| e.sha256);
                    Self::take_deletion(state, &flights_dir, remote).map_err(err)
                }
                false => Ok(Self::take_live(state, remote)),
            }
        })?;
        // What was fetched of its file is not needed any more.
        if let Some(sha) = unwanted {
            let _ = fs::remove_file(self.part_file(&sha));
        }
        Ok(took)
    }

    fn changed(
        &mut self,
        limit: usize,
        skip: &HashSet<Uuid>,
    ) -> Result<Vec<LocalItem>, StoreError> {
        self.change(|state| {
            let mut out = Vec::new();
            for (id, entry) in &mut state.entries {
                if out.len() >= limit {
                    break;
                }
                if !entry.changed() || entry.problem.is_some() || skip.contains(id) {
                    continue;
                }
                out.extend(self.draft(*id, entry));
            }
            Ok(out)
        })
    }

    fn accepted(
        &mut self,
        kind: &str,
        id: Uuid,
        rev: i64,
        files: &[FileRef],
    ) -> Result<(), StoreError> {
        if kind != KIND_RECORDING {
            return Ok(());
        }
        self.change(|state| {
            let Some(entry) = state.entries.get_mut(&id) else {
                return Ok(());
            };
            entry.server_rev = entry.server_rev.max(rev.min(entry.rev));
            if !entry.deleted {
                let hex = sha_hex(&entry.sha256);
                if let Some(file) = files.iter().find(|f| f.role == ROLE_IGC && f.sha256 == hex) {
                    entry.at_server = file.present;
                }
            }
            Ok(())
        })
    }

    fn rejected(&mut self, kind: &str, id: Uuid, rev: i64, reason: &str) -> Result<(), StoreError> {
        if kind != KIND_RECORDING {
            return Ok(());
        }
        self.change(|state| {
            if let Some(entry) = state.entries.get_mut(&id)
                && entry.rev == rev
            {
                entry.problem = Some(reason.to_owned());
            }
            Ok(())
        })
    }

    fn uploads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError> {
        let mut locked = self.locked()?;
        let mut seen = HashSet::new();
        let jobs = locked
            .state()
            .entries
            .values()
            .filter(|e| e.here() && !e.at_server && e.server_rev > 0 && e.problem.is_none())
            .filter(|e| e.size <= MAX_IGC_BYTES && !skip.contains(&e.sha256))
            .filter(|e| seen.insert(e.sha256))
            .map(|e| job(e.sha256, e.size))
            .collect();
        Ok(jobs)
    }

    fn open_file(&mut self, sha256: &[u8; 32]) -> Result<Box<dyn ReadSeek>, StoreError> {
        let mut locked = self.locked()?;
        let name = locked
            .state()
            .entries
            .values()
            .find(|e| e.here() && &e.sha256 == sha256)
            .and_then(|e| e.file_name.clone())
            .ok_or_else(|| StoreError(MISSING_FILE.into()))?;
        let file = File::open(self.folder.flights_dir.join(name)).map_err(err)?;
        Ok(Box::new(file))
    }

    fn uploaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        self.change(|state| {
            for entry in state.entries.values_mut() {
                if !entry.deleted && &entry.sha256 == sha256 {
                    entry.at_server = true;
                }
            }
            Ok(())
        })
    }

    fn upload_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        // Hashed anew before the next round.
        self.change(|state| {
            for entry in state.entries.values_mut() {
                if entry.here() && &entry.sha256 == sha256 {
                    entry.modified_ns = None;
                }
            }
            Ok(())
        })
    }

    fn downloads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError> {
        let mut locked = self.locked()?;
        let mut seen = HashSet::new();
        let jobs = locked
            .state()
            .entries
            .values()
            .filter(|e| !e.deleted && e.wanted && e.at_server && !e.failed)
            .filter(|e| e.size <= MAX_IGC_BYTES && !skip.contains(&e.sha256))
            .filter(|e| seen.insert(e.sha256))
            .map(|e| job(e.sha256, e.size))
            .collect();
        Ok(jobs)
    }

    fn part_path(&mut self, sha256: &[u8; 32]) -> Result<PathBuf, StoreError> {
        fs::create_dir_all(self.folder.parts_dir()).map_err(err)?;
        Ok(self.part_file(sha256))
    }

    fn downloaded(&mut self, sha: &[u8; 32]) -> Result<(), StoreError> {
        let part = self.part_file(sha);
        let bytes = read_limited(&part);
        let flights_dir = self.folder.flights_dir.clone();
        let placed = self.change(|state| {
            let Some((id, entry)) = state
                .entries
                .iter_mut()
                .find(|(_, e)| !e.deleted && e.wanted && &e.sha256 == sha)
            else {
                return Ok(());
            };
            let read = bytes
                .filter(|bytes| &sha256(bytes) == sha && recording_id(sha) == *id)
                .and_then(|bytes| Some((FlightRecording::read(&bytes).ok()?, bytes)));
            let Some((recording, bytes)) = read else {
                // Not fetched again until the server has the file anew.
                entry.failed = true;
                return Ok(());
            };
            let path = place(&flights_dir, &name_for(entry, &recording), &bytes).map_err(err)?;
            let meta = fs::metadata(&path).map_err(err)?;
            entry.file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            entry.size = meta.len();
            entry.modified_ns = modified_ns(&meta);
            entry.wanted = false;
            entry.failed = false;
            entry.problem = None;
            Ok(())
        });
        let _ = fs::remove_file(&part);
        placed
    }

    fn download_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        self.change(|state| {
            for entry in state.entries.values_mut() {
                if !entry.deleted && entry.wanted && &entry.sha256 == sha256 {
                    entry.failed = true;
                }
            }
            Ok(())
        })?;
        let _ = fs::remove_file(self.part_file(sha256));
        Ok(())
    }
}

fn job(sha256: [u8; 32], size: u64) -> FileJob {
    FileJob {
        sha256,
        size,
        // IGC files are small; they go over mobile data too.
        large: false,
        force: false,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn flight_file_names() {
        assert!(is_flight_file_name("2026-11-26-101500.igc"));
        assert!(!is_flight_file_name(".session-2026-11-26-101500.igc"));
        assert!(!is_flight_file_name("../x.igc"));
        assert!(!is_flight_file_name("a/b.igc"));
        assert!(!is_flight_file_name("notes.txt"));
    }

    #[test]
    fn future_times_are_restamped_once() {
        let now = 1_800_000_000_000;
        let mut state = State::default();
        let entry = Entry {
            file_name: Some("a.igc".into()),
            sha256: [1; 32],
            size: 1,
            modified_ns: None,
            rev: 1,
            server_rev: 0,
            updated_at_ms: now + DAY_MS + 1,
            deleted: false,
            at_server: false,
            wanted: false,
            failed: false,
            problem: Some(core_sync::items::reason::CLOCK_AHEAD.into()),
        };
        state.entries.insert(Uuid::from_u128(1), entry.clone());
        // Synchronised ones keep their time.
        let synced = Entry {
            server_rev: 1,
            ..entry.clone()
        };
        state.entries.insert(Uuid::from_u128(2), synced.clone());
        restamp_future(&mut state, now);
        let first = &state.entries[&Uuid::from_u128(1)];
        assert_eq!(
            (first.updated_at_ms, first.rev, &first.problem),
            (now, 2, &None)
        );
        assert_eq!(state.entries[&Uuid::from_u128(2)], synced);
        let before = state.clone();
        restamp_future(&mut state, now);
        assert_eq!(state, before);
    }
}
