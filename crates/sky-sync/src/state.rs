//! `state.json`: what Sky knows of each recording of the account; the
//! folder `sync` with its lock ([`Folder`]); and how its files are written.
//! A file that cannot be read counts as empty. Every change writes the whole
//! file next to it as `<name>.<uuid>.part` and renames it, so a file is old
//! or new.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::account::Account;

pub(crate) const STATE_FILE: &str = "state.json";
/// The folder of unfinished downloads, one file `<sha256>` each.
const PARTS_DIR: &str = "parts";
const STATE_VERSION: u32 = 1;
/// The ending of a file written half; removed when Sky opens the folder.
const PART: &str = ".part";

/// One recording of the account, as Sky knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    /// The name of its file in the flights folder; for one still to be
    /// fetched the name it is to get, if the server's entry gives a usable one.
    pub file_name: Option<String>,
    #[serde(with = "sha_text")]
    pub sha256: [u8; 32],
    pub size: u64,
    /// The modification time of the file when it was last hashed, in
    /// nanoseconds since the epoch; `None`: to be hashed again.
    pub modified_ns: Option<u64>,
    pub rev: i64,
    /// The `rev` the server has.
    pub server_rev: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    /// The server holds the complete file.
    pub at_server: bool,
    /// The file is not in the flights folder and is fetched once the server has it.
    pub wanted: bool,
    /// Fetching it failed, or what came is not a flight: not fetched again
    /// until the server has the file anew.
    pub failed: bool,
    /// Why the entry cannot go to the server, see `store`.
    pub problem: Option<String>,
}

impl Entry {
    /// The entry has changes the server does not have.
    pub fn changed(&self) -> bool {
        self.rev > self.server_rev
    }

    /// Its file lies in the flights folder under `file_name`.
    pub fn here(&self) -> bool {
        !self.deleted && !self.wanted && self.file_name.is_some()
    }

    /// Nothing of it is left to do: the server has it and its file.
    pub fn synced(&self) -> bool {
        !self.changed() && (self.deleted || (self.at_server && !self.wanted))
    }

    /// A problem the user sees: it cannot go up, or its file cannot come.
    pub fn has_problem(&self) -> bool {
        self.problem.is_some() || (self.failed && self.wanted && !self.deleted)
    }
}

/// A file of the flights folder that is no entry's file, as it was last
/// hashed: a flight without a detected takeoff, one that cannot be read as a
/// flight, or a copy of a recording that lies here under another name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Seen {
    #[serde(with = "sha_text")]
    pub sha256: [u8; 32],
    pub size: u64,
    pub modified_ns: Option<u64>,
    /// It goes to the account by itself (see `store::sendable`).
    pub sendable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct State {
    pub version: u32,
    pub entries: BTreeMap<Uuid, Entry>,
    /// Recordings of the server that Sky cannot take (not a file of its id,
    /// too large, …), with the reason; shown as problems.
    #[serde(default)]
    pub refused: BTreeMap<Uuid, String>,
    /// The other files of the flights folder by name, so that they are not
    /// hashed again each round and a recording of the server that lies here
    /// already is not fetched.
    #[serde(default)]
    pub others: BTreeMap<String, Seen>,
}

impl Default for State {
    fn default() -> Self {
        State {
            version: STATE_VERSION,
            entries: BTreeMap::new(),
            refused: BTreeMap::new(),
            others: BTreeMap::new(),
        }
    }
}

impl State {
    /// The state in `dir`; empty if there is none or it cannot be read.
    pub fn read(dir: &Path) -> State {
        read_json::<State>(dir, STATE_FILE)
            .filter(|state| state.version == STATE_VERSION)
            .unwrap_or_default()
    }

    pub fn write(&self, dir: &Path) -> io::Result<()> {
        write_json(dir, STATE_FILE, self)
    }

    /// The name of a file of the folder that is no entry's file and holds `sha256`.
    pub fn other_with(&self, sha256: &[u8; 32]) -> Option<String> {
        self.others
            .iter()
            .find(|(_, seen)| &seen.sha256 == sha256)
            .map(|(name, _)| name.clone())
    }

    /// The entry whose file lies in the folder under `name`.
    pub fn by_file_name(&self, name: &str) -> Option<Uuid> {
        self.entries
            .iter()
            .find(|(_, entry)| entry.here() && entry.file_name.as_deref() == Some(name))
            .map(|(id, _)| *id)
    }
}

/// The folder `sync` and the flights folder, with the lock that holds
/// reading and changing of their files together.
pub(crate) struct Folder {
    pub dir: PathBuf,
    pub flights_dir: PathBuf,
    /// The state as last read or written; `None`: read it at the next need.
    cache: Mutex<Option<State>>,
}

/// The files of [`Folder`] while its lock is held.
pub(crate) struct Locked<'a> {
    folder: &'a Folder,
    cache: MutexGuard<'a, Option<State>>,
}

impl Folder {
    /// Removes what a power failure left of earlier writes.
    pub fn open(dir: &Path, flights_dir: &Path) -> Folder {
        remove_leftovers(dir);
        Folder {
            dir: dir.to_path_buf(),
            flights_dir: flights_dir.to_path_buf(),
            cache: Mutex::new(None),
        }
    }

    pub fn lock(&self) -> Locked<'_> {
        Locked {
            folder: self,
            cache: self.cache.lock().unwrap_or_else(PoisonError::into_inner),
        }
    }

    /// Where unfinished downloads are kept.
    pub fn parts_dir(&self) -> PathBuf {
        self.dir.join(PARTS_DIR)
    }
}

impl Locked<'_> {
    pub fn account(&self) -> Option<Account> {
        Account::read(&self.folder.dir)
    }

    pub fn state(&mut self) -> &State {
        let dir = &self.folder.dir;
        self.cache.get_or_insert_with(|| State::read(dir))
    }

    /// Writes `state` if it differs from what is stored.
    pub fn save(&mut self, state: State) -> io::Result<()> {
        if self.cache.as_ref() == Some(&state) {
            return Ok(());
        }
        // Read anew at the next need if the write fails half-way.
        *self.cache = None;
        state.write(&self.folder.dir)?;
        *self.cache = Some(state);
        Ok(())
    }

    /// A new sign-in: its state begins empty, then the account is written.
    pub fn begin(&mut self, account: &Account) -> io::Result<()> {
        self.forget()?;
        account.write(&self.folder.dir)
    }

    /// Forgets account, state and unfinished downloads; the flights stay.
    /// The account goes first: without it nothing reads the rest.
    pub fn forget(&mut self) -> io::Result<()> {
        *self.cache = None;
        Account::remove(&self.folder.dir)?;
        remove_file(&self.folder.dir, STATE_FILE)?;
        match fs::remove_dir_all(self.folder.parts_dir()) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        *self.cache = Some(State::default());
        Ok(())
    }
}

pub(crate) fn read_json<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    let bytes = fs::read(dir.join(name)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Writes `value` as `dir/name` in one piece; only its owner may read it (on Unix).
pub(crate) fn write_json(dir: &Path, name: &str, value: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{name}.{}{PART}", Uuid::now_v7().simple()));
    let result = (|| {
        let mut file = create_private(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temp, dir.join(name))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result?;
    sync_dir(dir)
}

/// Removes `dir/name`; one that is not there is fine.
pub(crate) fn remove_file(dir: &Path, name: &str) -> io::Result<()> {
    match fs::remove_file(dir.join(name)) {
        Ok(()) => sync_dir(dir),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Removes what a power failure left of earlier writes in `dir`.
pub(crate) fn remove_leftovers(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if is_file && entry.file_name().to_string_lossy().ends_with(PART) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

/// Creates a new file that only its owner may read and write (on Unix;
/// `account.json` holds the device token).
fn create_private(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// A SHA-256 as 64 lower-case hex characters.
mod sha_text {
    use core_sync::items::{sha_from_hex, sha_hex};
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(sha: &[u8; 32], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&sha_hex(sha))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<[u8; 32], D::Error> {
        let text = String::deserialize(from)?;
        sha_from_hex(&text).ok_or_else(|| D::Error::custom("not a SHA-256"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::temp_dir;

    fn entry() -> Entry {
        Entry {
            file_name: Some("2026-11-26-101500.igc".into()),
            sha256: [7; 32],
            size: 1234,
            modified_ns: Some(1_700_000_000_000_000_000),
            rev: 2,
            server_rev: 1,
            updated_at_ms: 1_700_000_000_000,
            deleted: false,
            at_server: true,
            wanted: false,
            failed: false,
            problem: Some("missing_file".into()),
        }
    }

    #[test]
    fn state_is_written_and_read() {
        let dir = temp_dir("state-round-trip");
        let mut state = State::default();
        state.entries.insert(Uuid::from_u128(1), entry());
        state.refused.insert(Uuid::from_u128(2), "invalid".into());
        let seen = Seen {
            sha256: [8; 32],
            size: 99,
            modified_ns: Some(1),
            sendable: false,
        };
        state.others.insert("2026-11-26-090000.igc".into(), seen);
        state.write(&dir).unwrap();
        assert_eq!(State::read(&dir), state);
        // Nothing is left over next to it.
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [STATE_FILE]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unreadable_state_counts_as_empty() {
        let dir = temp_dir("state-unreadable");
        assert_eq!(State::read(&dir), State::default());
        fs::write(dir.join(STATE_FILE), b"{ not json").unwrap();
        assert_eq!(State::read(&dir), State::default());
        // Another version is not read either.
        let mut state = State::default();
        state.entries.insert(Uuid::from_u128(1), entry());
        state.version = STATE_VERSION + 1;
        state.write(&dir).unwrap();
        assert_eq!(State::read(&dir), State::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn leftovers_of_a_write_are_removed() {
        let dir = temp_dir("state-leftovers");
        State::default().write(&dir).unwrap();
        fs::write(dir.join(format!("{STATE_FILE}.0123{PART}")), b"{").unwrap();
        remove_leftovers(&dir);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn entry_states() {
        let mut e = entry();
        assert!(e.changed() && e.here() && !e.synced() && e.has_problem());
        e.server_rev = 2;
        e.problem = None;
        assert!(e.synced() && !e.has_problem());
        e.wanted = true;
        assert!(!e.here() && !e.synced());
        e.failed = true;
        assert!(e.has_problem());
    }
}
