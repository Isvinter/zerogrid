//! Synchronisation of tours for Trail: its status, what starts and stops it,
//! and the files of a tour fetched on demand.
//!
//! Nothing runs before the app calls `sync_resume`: opening the core does
//! not, so that the first round knows whether the network is free of charge.

use std::collections::HashMap;

use uuid::Uuid;

use crate::media::media_id;
use crate::track::track_id;
use crate::{CoreApp, CoreError};
use core_app::{FileState, SyncPhase, SyncProblem, SyncState, SyncStatus, Unsynced};

/// The state of the synchronisation.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncInfo {
    /// `off`, `idle`, `running` or `retrying`.
    pub phase: String,
    /// When the last round ended well, in milliseconds since the epoch.
    pub last_ok_ms: Option<i64>,
    /// Empty, or the snake_case name of `SyncProblem`: `unreachable`,
    /// `not_a_server`, `no_sync`, `no_server_address`, `other_server`,
    /// `signed_out`, `disabled`, `clock`, `server_full`, `device_full`,
    /// `unsupported` or `internal`.
    pub problem: String,
    /// Entries still to send.
    pub entries: u64,
    pub uploads: u64,
    pub downloads: u64,
    /// Files neither here nor at the server (another device has to upload them).
    pub elsewhere: u64,
    /// Entries the server refused and files that could not be fetched;
    /// "Jetzt abgleichen" tries them again.
    pub problems: u64,
    /// Photos and voice notes that wait for Wi-Fi.
    pub held_back: u64,
}

/// What of the account is not at the server yet.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct UnsyncedInfo {
    pub tours: u64,
    pub media: u64,
    /// Routes not sent yet; routes taken from the server do not count.
    pub routes: u64,
    /// Gear, packing modules and packing lists changed since the server
    /// last had them.
    pub gear: u64,
    pub modules: u64,
    pub lists: u64,
    /// Messages changed since the server last had them; deleted ones do
    /// not count.
    pub messages: u64,
    /// The body data are not safely at the server.
    pub body: bool,
}

/// The snake_case serde name of a unit variant of the core; the one place
/// these names come from, so that they cannot drift from the core's.
pub(crate) fn serde_name(value: Result<serde_json::Value, serde_json::Error>) -> String {
    match value {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

pub(crate) fn phase_name(phase: SyncPhase) -> String {
    serde_name(serde_json::to_value(phase))
}

pub(crate) fn problem_name(problem: Option<SyncProblem>) -> String {
    problem.map_or_else(String::new, |p| serde_name(serde_json::to_value(p)))
}

pub(crate) fn state_name(state: SyncState) -> String {
    serde_name(serde_json::to_value(state))
}

/// The `sync` text of `id` in `states`: empty if it has no state.
pub(crate) fn sync_name(states: &HashMap<Uuid, SyncState>, id: Uuid) -> String {
    states.get(&id).map_or_else(String::new, |s| state_name(*s))
}

pub(crate) fn file_state_name(state: FileState) -> String {
    serde_name(serde_json::to_value(state))
}

pub(crate) fn sync_info(status: &SyncStatus) -> SyncInfo {
    SyncInfo {
        phase: phase_name(status.phase),
        last_ok_ms: status.last_ok_ms,
        problem: problem_name(status.problem),
        entries: status.backlog.entries,
        uploads: status.backlog.uploads,
        downloads: status.backlog.downloads,
        elsewhere: status.backlog.elsewhere,
        problems: status.backlog.problems,
        held_back: status.held_back,
    }
}

impl From<Unsynced> for UnsyncedInfo {
    fn from(unsynced: Unsynced) -> Self {
        UnsyncedInfo {
            tours: unsynced.tours,
            media: unsynced.media,
            routes: unsynced.routes,
            gear: unsynced.gear,
            modules: unsynced.modules,
            lists: unsynced.lists,
            messages: unsynced.messages,
            body: unsynced.body,
        }
    }
}

#[uniffi::export]
impl CoreApp {
    pub fn sync_status(&self) -> Result<SyncInfo, CoreError> {
        Ok(sync_info(&self.app.sync_status()?))
    }

    /// "Jetzt abgleichen": a round as soon as possible (in the foreground);
    /// also retries files that failed.
    pub fn sync_now(&self) {
        self.app.sync_now();
    }

    /// The app is in the foreground (again), on a connection free of charge
    /// (Wi-Fi) or not: rounds may run. Opening the core does not call it.
    pub fn sync_resume(&self, unmetered: bool) {
        // First the network, so that the first round already knows it.
        self.app.sync_set_unmetered(unmetered);
        self.app.sync_resume();
    }

    /// The app leaves the foreground; a running round stops at its next step.
    pub fn sync_pause(&self) {
        self.app.sync_pause();
    }

    /// The network changed: whether it is free of charge (Wi-Fi).
    pub fn sync_set_unmetered(&self, unmetered: bool) {
        self.app.sync_set_unmetered(unmetered);
    }

    /// Whether photos and voice notes go over mobile data too; off unless switched on.
    pub fn sync_mobile_data(&self) -> Result<bool, CoreError> {
        Ok(self.app.sync_mobile_data()?)
    }

    pub fn set_sync_mobile_data(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.app.set_sync_mobile_data(on)?)
    }

    /// The tour was opened: its photos and voice notes are wanted (over
    /// mobile data only if that is switched on).
    pub fn sync_fetch_track(&self, id: String) -> Result<(), CoreError> {
        Ok(self.app.sync_fetch_track(track_id(&id)?, false)?)
    }

    /// "Jetzt laden" at a photo or voice note: fetched also over mobile data,
    /// also if it failed before.
    pub fn sync_fetch_media(&self, id: String) -> Result<(), CoreError> {
        Ok(self.app.sync_fetch_media(media_id(&id)?)?)
    }

    /// What of the account is not at the server yet, for the question before
    /// signing out; `not_signed_in` without an account.
    pub fn account_unsynced(&self) -> Result<UnsyncedInfo, CoreError> {
        Ok(self.app.account_unsynced()?.into())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use core_app::testing::{SyncTiming, set_sync_timing};
    use core_app::{FileState, SyncPhase, SyncProblem, SyncState};

    use super::{file_state_name, phase_name, problem_name, state_name};
    use crate::CoreApp;
    use crate::account::tests::{Dir, PASSWORD, fix, invite, open, server};

    const WAIT: Duration = Duration::from_secs(10);

    /// Waits until `done` holds, at most `WAIT`.
    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < WAIT, "waited in vain for: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A round soon after a change, not after three seconds.
    fn quick(app: &CoreApp) {
        set_sync_timing(
            &app.app,
            SyncTiming {
                after_change: Duration::from_millis(50),
                watch_wait: Duration::ZERO,
                ..SyncTiming::default()
            },
        );
    }

    fn sync_requests(server: &zerogrid_server::testing::RunningServer) -> usize {
        let lines = server.log_lines();
        lines.iter().filter(|l| l.contains("/api/v1/sync/")).count()
    }

    /// Signed in as `alex`, with a finished tour, not in the foreground yet.
    fn with_tour(dir: &Dir) -> (zerogrid_server::testing::RunningServer, Arc<CoreApp>) {
        let server = server(&dir.sub("a"));
        let app = open(&dir.sub("app"));
        quick(&app);
        app.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        app.start_recording("hike".into()).unwrap();
        for i in 0..20 {
            app.handle_fix(fix(i));
        }
        app.stop_recording().unwrap().unwrap();
        (server, app)
    }

    #[test]
    fn status_without_account_is_off() {
        let dir = Dir::new("sync-off");
        let app = open(&dir.sub("app"));
        let status = app.sync_status().unwrap();
        assert_eq!(status.phase, "off");
        assert_eq!(status.problem, "");
        assert_eq!(status.last_ok_ms, None);
        assert_eq!(
            (status.entries, status.uploads, status.downloads),
            (0, 0, 0)
        );
        assert_eq!(
            (status.elsewhere, status.problems, status.held_back),
            (0, 0, 0)
        );
        assert!(!app.sync_mobile_data().unwrap());
        app.set_sync_mobile_data(true).unwrap();
        assert!(app.sync_mobile_data().unwrap());
        // Without an account there is nothing to tell.
        assert_eq!(app.account_unsynced().unwrap_err().code(), "not_signed_in");
    }

    #[test]
    fn summary_carries_the_sync_state() {
        let dir = Dir::new("sync-state");
        let (_server, app) = with_tour(&dir);
        assert_eq!(app.list_tracks().unwrap()[0].sync, "waiting");
        app.sync_resume(true);
        // The tour is synced before the round ends and records its time.
        wait_until("the tour synced and the round ended", || {
            app.list_tracks().unwrap()[0].sync == "synced"
                && app.sync_status().unwrap().last_ok_ms.is_some()
        });
        let status = app.sync_status().unwrap();
        assert!(status.last_ok_ms.is_some());
        assert_eq!(status.problem, "");
        assert_eq!(app.account_unsynced().unwrap().tours, 0);
    }

    #[test]
    fn no_round_before_resume() {
        let dir = Dir::new("sync-resume");
        let (server, app) = with_tour(&dir);
        // Nothing to wait for: the absence of a request.
        std::thread::sleep(Duration::from_millis(500));
        app.sync_now();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(sync_requests(&server), 0, "{:#?}", server.log_lines());
        assert_eq!(app.list_tracks().unwrap()[0].sync, "waiting");

        // On mobile data the tour goes all the same; only files wait for Wi-Fi.
        app.sync_resume(false);
        wait_until("the tour synced", || {
            app.list_tracks().unwrap()[0].sync == "synced"
        });
        assert!(sync_requests(&server) > 0);

        app.sync_pause();
        let requests = sync_requests(&server);
        let id = app.list_tracks().unwrap()[0].id.clone();
        app.rename_track(id, "While paused".into()).unwrap();
        app.sync_now();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(sync_requests(&server), requests);
    }

    #[test]
    fn fetching_unknown_entries_fails() {
        let dir = Dir::new("sync-fetch");
        let app = open(&dir.sub("app"));
        let unknown = uuid::Uuid::now_v7().to_string();
        assert_eq!(
            app.sync_fetch_track(unknown.clone()).unwrap_err().code(),
            "storage"
        );
        assert_eq!(app.sync_fetch_media(unknown).unwrap_err().code(), "storage");
        assert_eq!(
            app.sync_fetch_track("no id".into()).unwrap_err().code(),
            "track_id"
        );
    }

    #[test]
    fn every_variant_has_its_own_name() {
        // Exhaustive matches: a new variant does not compile until it is listed here.
        fn phases(p: SyncPhase) -> SyncPhase {
            match p {
                SyncPhase::Off | SyncPhase::Idle | SyncPhase::Running | SyncPhase::Retrying => p,
            }
        }
        fn problems(p: SyncProblem) -> SyncProblem {
            match p {
                SyncProblem::Unreachable
                | SyncProblem::NotAServer
                | SyncProblem::NoSync
                | SyncProblem::NoServerAddress
                | SyncProblem::OtherServer
                | SyncProblem::SignedOut
                | SyncProblem::Disabled
                | SyncProblem::Clock
                | SyncProblem::ServerFull
                | SyncProblem::DeviceFull
                | SyncProblem::Unsupported
                | SyncProblem::Internal => p,
            }
        }
        fn states(s: SyncState) -> SyncState {
            match s {
                SyncState::Synced
                | SyncState::Waiting
                | SyncState::Incomplete
                | SyncState::Error => s,
            }
        }
        fn files(f: FileState) -> FileState {
            match f {
                FileState::Here
                | FileState::Fetching
                | FileState::OnDemand
                | FileState::NotUploaded
                | FileState::Missing => f,
            }
        }
        fn distinct(names: Vec<String>) {
            assert!(names.iter().all(|n| !n.is_empty()), "{names:?}");
            let unique: HashSet<&String> = names.iter().collect();
            assert_eq!(unique.len(), names.len(), "{names:?}");
        }

        let all_phases = [
            SyncPhase::Off,
            SyncPhase::Idle,
            SyncPhase::Running,
            SyncPhase::Retrying,
        ];
        let names: Vec<String> = all_phases.map(|p| phase_name(phases(p))).into();
        assert_eq!(names, ["off", "idle", "running", "retrying"]);
        distinct(names);

        let all_problems = [
            SyncProblem::Unreachable,
            SyncProblem::NotAServer,
            SyncProblem::NoSync,
            SyncProblem::NoServerAddress,
            SyncProblem::OtherServer,
            SyncProblem::SignedOut,
            SyncProblem::Disabled,
            SyncProblem::Clock,
            SyncProblem::ServerFull,
            SyncProblem::DeviceFull,
            SyncProblem::Unsupported,
            SyncProblem::Internal,
        ];
        let names: Vec<String> = all_problems.map(|p| problem_name(Some(problems(p)))).into();
        assert_eq!(names[1], "not_a_server");
        distinct(names);
        assert_eq!(problem_name(None), "");

        let all_states = [
            SyncState::Synced,
            SyncState::Waiting,
            SyncState::Incomplete,
            SyncState::Error,
        ];
        let names: Vec<String> = all_states.map(|s| state_name(states(s))).into();
        assert_eq!(names, ["synced", "waiting", "incomplete", "error"]);
        distinct(names);

        let all_files = [
            FileState::Here,
            FileState::Fetching,
            FileState::OnDemand,
            FileState::NotUploaded,
            FileState::Missing,
        ];
        let names: Vec<String> = all_files.map(|f| file_state_name(files(f))).into();
        assert_eq!(
            names,
            ["here", "fetching", "on_demand", "not_uploaded", "missing"]
        );
        distinct(names);
    }

    #[test]
    fn unsynced_info_carries_the_body_flag() {
        let unsynced = core_app::Unsynced {
            body: true,
            ..core_app::Unsynced::default()
        };
        assert!(super::UnsyncedInfo::from(unsynced).body);
        assert!(!super::UnsyncedInfo::from(core_app::Unsynced::default()).body);
    }
}
