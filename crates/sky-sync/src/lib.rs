//! The account of ZeroGrid Sky and the synchronisation of its flight
//! recordings with the server: each readable IGC file with a detected
//! takeoff in the flights folder goes to the account as an entry of the kind
//! `recording`, and the recordings of the account come into the folder.
//! Sky takes no other kind.
//!
//! Its files lie in a folder of their own (`sync`, next to `transfer`, not
//! in the documents and not in the backup): `account.json` ([`account`]),
//! `state.json` ([`state`]) and `parts/` for downloads that are not
//! complete. The round works on [`store`]; signing in and out is in
//! [`session`], when rounds run by themselves in [`pace`].

mod account;
mod error;
pub mod pace;
mod session;
mod state;
mod store;

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use core_sync::error::SyncError;
use core_sync::round::{Policy, Report, RoundError, run_round};
use core_sync::sync_client::SyncClient;
use core_transfer::recording_id;
use core_transfer::wire::sha256;
use serde::Serialize;
use vario_engine::flights::{self, is_flight_file_name};

pub use error::SkySyncError;

use account::Account;
use state::Folder;
use store::{FolderStore, GONE, flight_names, modified_ns, now_ms, read_limited, unchanged};

/// What `SyncInfo::problem` says.
mod problem {
    pub const UNREACHABLE: &str = "unreachable";
    pub const SIGNED_OUT: &str = "signed_out";
    pub const CLOCK: &str = "clock";
    pub const STORAGE: &str = "storage";
}

/// Everything of the synchronisation of Sky; `dir` is a folder of its own next to `transfer`.
pub struct SkySync {
    folder: Folder,
    pace: Mutex<Pace>,
    /// What the last round that ended did, for tests.
    last_report: Mutex<Option<Report>>,
}

impl fmt::Debug for SkySync {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SkySync").finish_non_exhaustive()
    }
}

/// The rounds of this run of the app.
#[derive(Debug, Default)]
struct Pace {
    running: bool,
    /// When the last round ended that was not cancelled.
    last_end: Option<Instant>,
    failures: u32,
    problem: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountInfo {
    pub login: String,
    pub display: String,
    pub server: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FlightSync {
    Synced,
    Waiting,
    /// unreadable or no takeoff
    NotSynced,
    Problem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncInfo {
    pub account: Option<AccountInfo>,
    pub running: bool,
    pub last_sync_at_ms: Option<i64>,
    /// `unreachable`, `signed_out` (the server no longer knows this device), `clock`, `storage`.
    pub problem: Option<String>,
    pub waiting: u32,
    pub problems: u32,
}

/// One way of signing in. Holds a password or a code only for the call;
/// `Debug` shows neither.
pub enum SignIn {
    Password {
        login: String,
        password: String,
    },
    /// `code`: the code, or a scanned `zerogrid://invite?…`.
    Invite {
        code: String,
        password: String,
    },
    /// `code`: the code, or a scanned `zerogrid://login?…`.
    DeviceCode {
        code: String,
    },
}

impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignIn::Password { login, .. } => f
                .debug_struct("Password")
                .field("login", login)
                .finish_non_exhaustive(),
            SignIn::Invite { .. } => f.debug_struct("Invite").finish_non_exhaustive(),
            SignIn::DeviceCode { .. } => f.debug_struct("DeviceCode").finish_non_exhaustive(),
        }
    }
}

impl SkySync {
    pub fn open(dir: &Path, flights_dir: &Path) -> SkySync {
        store::remove_placing(flights_dir);
        SkySync {
            folder: Folder::open(dir, flights_dir),
            pace: Mutex::new(Pace::default()),
            last_report: Mutex::new(None),
        }
    }

    fn pace(&self) -> MutexGuard<'_, Pace> {
        self.pace.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn info(&self) -> SyncInfo {
        let (account, state) = {
            let mut locked = self.folder.lock();
            (locked.account(), locked.state().clone())
        };
        let (running, problem) = {
            let pace = self.pace();
            (pace.running, pace.problem)
        };
        let Some(account) = account else {
            return SyncInfo {
                account: None,
                running,
                last_sync_at_ms: None,
                problem: None,
                waiting: 0,
                problems: 0,
            };
        };
        let problem = match account.token {
            Some(_) => problem,
            None => Some(problem::SIGNED_OUT),
        };
        let entries = state.entries.values();
        let waiting = entries.filter(|e| !e.synced() && !e.has_problem()).count();
        let problems = state.entries.values().filter(|e| e.has_problem()).count();
        SyncInfo {
            account: Some(account.info()),
            running,
            last_sync_at_ms: account.last_sync_at_ms,
            problem: problem.map(str::to_owned),
            waiting: u32::try_from(waiting).unwrap_or(u32::MAX),
            problems: u32::try_from(problems + state.refused.len()).unwrap_or(u32::MAX),
        }
    }

    /// Flights in the folder that would go to the account (readable, takeoff detected).
    pub fn flights_to_claim(&self) -> Result<u32, SkySyncError> {
        let dir = &self.folder.flights_dir;
        let count = flight_names(dir)?
            .iter()
            .filter(|name| {
                read_limited(&dir.join(name)).is_some_and(|b| store::sendable(&b).is_some())
            })
            .count();
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// One round. `forced`: "Jetzt abgleichen" or a local change; otherwise nothing happens before
    /// the next round is due. Ends at once when `cancel` is set.
    pub fn round(&self, forced: bool, cancel: &AtomicBool) -> Result<SyncInfo, SkySyncError> {
        let account = self.folder.lock().account();
        let Some((account, token)) = account.and_then(|a| a.token.clone().map(|token| (a, token)))
        else {
            return Ok(self.info());
        };
        {
            let mut pace = self.pace();
            let due = forced
                || pace
                    .last_end
                    .is_none_or(|end| Instant::now() >= pace::next_round_at(end, pace.failures));
            if pace.running || !due {
                drop(pace);
                return Ok(self.info());
            }
            pace.running = true;
        }
        let result = self.run(&account, &token, forced, cancel);
        let mut problem = None;
        let mut failed = false;
        // Cancelled, or the sign-in changed meanwhile: nothing to keep of it.
        let mut no_outcome = false;
        match &result {
            Ok(report) => {
                if report.rejected_clock > 0 {
                    problem = Some(problem::CLOCK);
                }
                self.synced_at(&account, now_ms());
            }
            Err(RoundError::Sync(SyncError::Cancelled)) => no_outcome = true,
            Err(RoundError::Sync(SyncError::SignedOut)) => {
                self.drop_access(&account, &token);
                problem = Some(problem::SIGNED_OUT);
            }
            Err(RoundError::Store(e)) if e.0 == GONE => no_outcome = true,
            Err(error) => {
                problem = Some(problem_of(error));
                failed = true;
            }
        }
        {
            let mut pace = self.pace();
            pace.running = false;
            if !no_outcome {
                pace.last_end = Some(Instant::now());
                pace.problem = problem;
                pace.failures = if failed {
                    pace.failures.saturating_add(1)
                } else {
                    0
                };
            }
        }
        if let Ok(report) = result {
            *self
                .last_report
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(report);
        }
        Ok(self.info())
    }

    fn run(
        &self,
        account: &Account,
        token: &str,
        forced: bool,
        cancel: &AtomicBool,
    ) -> Result<Report, RoundError> {
        let mut store = FolderStore::new(&self.folder, account.clone());
        store.before_round(forced, cancel)?;
        // The access goes to nobody but the server it was issued by.
        let client = SyncClient::new(&account.server, token)?;
        let policy = Policy { large_files: false };
        run_round(&client, &mut store, policy, cancel, &mut |_| {})
    }

    /// The round ended well: when, in the account of the same sign-in.
    fn synced_at(&self, account: &Account, at_ms: i64) {
        let locked = self.folder.lock();
        if let Some(mut now) = locked.account()
            && now.same_device(account)
        {
            now.last_sync_at_ms = Some(at_ms);
            let _ = now.write(&self.folder.dir);
        }
    }

    /// The server no longer knows this device: its access goes here too,
    /// unless a new sign-in replaced it meanwhile. The flights stay.
    fn drop_access(&self, account: &Account, token: &str) {
        let locked = self.folder.lock();
        if let Some(mut now) = locked.account()
            && now.same_device(account)
            && now.token.as_deref() == Some(token)
        {
            now.token = None;
            let _ = now.write(&self.folder.dir);
        }
    }

    /// The state of each flight of the folder, by file name; empty without an
    /// account. A file shows the state of the entry whose recording it holds,
    /// also a copy under a second name or one without a detected takeoff the
    /// account has; one that is no entry's file waits if it goes to the
    /// account by itself, else it is not synchronised.
    pub fn flight_states(&self) -> Result<HashMap<String, FlightSync>, SkySyncError> {
        let (account, state) = {
            let mut locked = self.folder.lock();
            (locked.account(), locked.state().clone())
        };
        if account.is_none() {
            return Ok(HashMap::new());
        }
        let dir = &self.folder.flights_dir;
        let mut states = HashMap::new();
        for name in flight_names(dir)? {
            let meta = fs::metadata(dir.join(&name)).ok();
            let same = |size: u64, modified: Option<u64>| {
                meta.as_ref()
                    .is_some_and(|meta| unchanged(meta.len(), modified_ns(meta), (size, modified)))
            };
            let own = state
                .by_file_name(&name)
                .and_then(|id| state.entries.get(&id))
                .filter(|e| same(e.size, e.modified_ns));
            // Not as the scan saw it, or no entry's file: by its content.
            let (entry, sendable) = match own {
                Some(entry) => (Some(entry), true),
                None => {
                    let seen = state
                        .others
                        .get(&name)
                        .filter(|seen| same(seen.size, seen.modified_ns));
                    let (sha, sendable) = match seen {
                        Some(seen) => (Some(seen.sha256), seen.sendable),
                        None => match read_limited(&dir.join(&name)) {
                            Some(bytes) => {
                                (Some(sha256(&bytes)), store::sendable(&bytes).is_some())
                            }
                            None => (None, false),
                        },
                    };
                    let entry = sha
                        .and_then(|sha| state.entries.get(&recording_id(&sha)))
                        .filter(|e| !e.deleted);
                    (entry, sendable)
                }
            };
            let shown = match entry {
                Some(e) if e.has_problem() => FlightSync::Problem,
                Some(e) if e.synced() => FlightSync::Synced,
                Some(_) => FlightSync::Waiting,
                // Not read yet by a round: goes up with the next one if it can.
                None if sendable => FlightSync::Waiting,
                None => FlightSync::NotSynced,
            };
            states.insert(name, shown);
        }
        Ok(states)
    }

    /// Deletes a flight of the folder; with an account the deletion goes everywhere.
    pub fn delete_flight(&self, file_name: &str) -> Result<(), SkySyncError> {
        if !is_flight_file_name(file_name) {
            return Err(SkySyncError::NoSuchFlight);
        }
        let dir = &self.folder.flights_dir;
        let path = dir.join(file_name);
        let mut locked = self.folder.lock();
        if !path.is_file() {
            return Err(SkySyncError::NoSuchFlight);
        }
        if locked.account().is_none() {
            flights::delete(dir, file_name)?;
            return Ok(());
        }
        let bytes = read_limited(&path);
        // The file goes first: if writing the state fails, it comes back
        // from the server rather than being deleted everywhere by mistake.
        flights::delete(dir, file_name)?;
        state::sync_dir(dir)?;
        let Some(bytes) = bytes else {
            return Ok(());
        };
        let sha = core_transfer::wire::sha256(&bytes);
        let id = core_transfer::recording_id(&sha);
        let mut state = locked.state().clone();
        let copy_left = state.entries.get(&id).is_some_and(|e| {
            e.deleted
                || (e.here()
                    && e.file_name.as_deref() != Some(file_name)
                    && e.file_name
                        .as_deref()
                        .is_some_and(|n| dir.join(n).is_file()))
        });
        if !copy_left {
            store::mark_deleted(&mut state, id, sha, bytes.len() as u64, now_ms());
        }
        locked.save(state)?;
        Ok(())
    }

    /// What the last round that ended did. For tests.
    #[doc(hidden)]
    pub fn last_report(&self) -> Option<Report> {
        self.last_report
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A new sign-in or none: the rounds start afresh.
    fn reset_pace(&self) {
        let mut pace = self.pace();
        pace.last_end = None;
        pace.failures = 0;
        pace.problem = None;
    }
}

/// The problem a failed round shows.
fn problem_of(error: &RoundError) -> &'static str {
    match error {
        RoundError::Store(_) => problem::STORAGE,
        RoundError::Sync(SyncError::ClockAhead) => problem::CLOCK,
        RoundError::Sync(SyncError::DeviceFull | SyncError::LocalFile) => problem::STORAGE,
        RoundError::Sync(SyncError::SignedOut) => problem::SIGNED_OUT,
        RoundError::Sync(_) => problem::UNREACHABLE,
    }
}

#[cfg(test)]
pub(crate) fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sky-sync-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    #[allow(clippy::unwrap_used)]
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_be_shared_between_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<SkySync>();
    }

    #[test]
    fn debug_of_a_sign_in_hides_secrets() {
        let ways = [
            SignIn::Password {
                login: "alex".into(),
                password: "correct horse".into(),
            },
            SignIn::Invite {
                code: "ABCD-EFGH-JKMN".into(),
                password: "correct horse".into(),
            },
            SignIn::DeviceCode {
                code: "ABCD-EFGH-JKMN".into(),
            },
        ];
        for way in ways {
            let text = format!("{way:?}");
            assert!(!text.contains("horse") && !text.contains("ABCD"), "{text}");
        }
    }
}
