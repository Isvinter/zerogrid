//! Synchronisation of tours, saved routes, gear, packing modules and lists,
//! messages and read marks, the sealed body data and (Base) flight recordings
//! and the flight log with the server of the account: the store a round of
//! `core_sync` works on (`store.rs`; routes in `route.rs`, recordings in
//! `recording.rs`, the flight log in `flight.rs`, gear, modules and lists in
//! `pack.rs`, messages, their parts, read marks and contacts in `message.rs`,
//! the files of messages in `message_files.rs`, body data in `profile.rs`), the
//! thread that runs the rounds by itself (`runner.rs`), the thread that keeps
//! a request open at the server and asks for a round when something new
//! arrives there (`watch.rs`), what the app tells of it (`status.rs`), and
//! removing an account from the device (`remove.rs`).

mod entry;
mod files;
mod flight;
mod message;
pub(crate) mod message_files;
mod pack;
mod profile;
mod recording;
mod remove;
mod richer;
mod route;
mod runner;
mod status;
mod store;
mod watch;

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use core_storage::{Scope, Storage, StorageError, SyncFile, SyncState, Unsynced};
use core_sync::error::SyncError;
use core_sync::items::{
    KIND_FLIGHT, KIND_GEAR, KIND_MEDIA, KIND_PACK_LIST, KIND_PACK_MODULE, KIND_PROFILE, KIND_ROUTE,
    KIND_TRACK, ROLE_FILE, ROLE_POINTS,
};
use core_sync::round::{Policy, Progress, Report, RoundError, run_round};
use core_sync::store::StoreError;
use core_sync::sync_client::SyncClient;
use core_sync::wire::AppKind;
use uuid::Uuid;

pub(crate) use entry::media_data;
pub(crate) use files::{place as place_media, safe_ext, track_points};
pub(crate) use message::ChatMemo;
pub(crate) use profile::{body_sync, has_data as has_body_data, open_held};
pub(crate) use route::{read_plan_file, route_plan_file};
pub(crate) use runner::Runner;
pub use runner::SyncTiming;
use runner::{Outcome, Then};
pub(crate) use status::problem_of;
use status::status_now;
pub use status::{SyncPhase, SyncProblem, SyncStatus};
pub(crate) use store::AppStore;

use crate::accounts::address_in;
use crate::app::{Inner, Shared, now_ms};
use crate::{App, AppError};

/// What this version synchronises: 1 tours, 2 also routes, 3 also flights,
/// 4 also gear, packing modules and lists, 5 also messages, 6 also their
/// attachments, 7 also body data.
pub(crate) const SYNC_LEVEL: u32 = 7;

/// Settings key of the switch "Fotos und Sprachnotizen auch über Mobilfunk".
const MOBILE_DATA_SETTING: &str = "sync.mobile_data";

/// Whether the points of a tour are not on this device yet: the server's
/// state of it names points this device does not hold.
pub(crate) fn points_not_here(storage: &Storage, track: Uuid) -> Result<bool, StorageError> {
    Ok(storage
        .sync_file(track, ROLE_POINTS)?
        .is_some_and(|row| !row.held))
}

fn mobile_data(storage: &Storage) -> Result<bool, StorageError> {
    Ok(storage.setting(MOBILE_DATA_SETTING)?.as_deref() == Some("true"))
}

impl Shared {
    /// Something of the open account changed here: a round follows soon.
    pub(crate) fn changed_locally(&self) {
        self.sync.local_change();
    }

    /// A message of the open account waits to be sent: a round as soon as
    /// one may run, not after the pause other changes wait for. Held or
    /// paused, it waits like any other round.
    pub(crate) fn message_waiting(&self) {
        self.sync.ask_now();
    }
}

impl App {
    pub fn sync_status(&self) -> Result<SyncStatus, AppError> {
        status_now(&self.shared)
    }

    /// The state of each tour of the open account.
    pub fn sync_states(&self) -> Result<HashMap<Uuid, SyncState>, AppError> {
        Ok(self.shared.inner().storage.sync_states()?)
    }

    /// A round as soon as possible; also retries files that failed.
    pub fn sync_now(&self) {
        // What cannot be cleared stays as it is; the round runs all the same.
        let _ = self.shared.inner().storage.clear_failed_files();
        self.shared.sync.sync_now();
    }

    /// The app is closing: cancels the running round, waits for it at most
    /// five seconds and ends the thread of the synchronisation and, without
    /// waiting, those of the live position and of calls. Afterwards nothing starts a round
    /// or a thread again. May be called more than once and before the `App`
    /// is dropped, which does the same.
    pub fn sync_shutdown(&self) {
        self.shared.live.close();
        self.shared.calls.close();
        self.shared.sync.close();
    }

    /// Trail: the app is in the foreground (again); rounds may run.
    pub fn sync_resume(&self) {
        self.shared.sync.resume();
    }

    /// Trail: the app leaves the foreground; a running round stops at the next step.
    pub fn sync_pause(&self) {
        self.shared.sync.pause();
    }

    /// Trail: whether the connection is free of charge (Wi-Fi). Base never calls it (always true).
    pub fn sync_set_unmetered(&self, unmetered: bool) {
        self.shared.sync.set_unmetered(unmetered);
    }

    /// Whether photos and voice notes go over mobile data too; off unless switched on.
    pub fn sync_mobile_data(&self) -> Result<bool, AppError> {
        Ok(mobile_data(&self.shared.inner().storage)?)
    }

    pub fn set_sync_mobile_data(&self, on: bool) -> Result<(), AppError> {
        let value = if on { "true" } else { "false" };
        self.shared
            .inner()
            .storage
            .set_setting(MOBILE_DATA_SETTING, value, now_ms())?;
        if on {
            // What waited for Wi-Fi may go now.
            self.shared.sync.ask_now();
        }
        Ok(())
    }

    /// Trail: the tour was opened; its photos and voice notes are wanted. `force`: also over mobile data.
    pub fn sync_fetch_track(&self, track: Uuid, force: bool) -> Result<(), AppError> {
        {
            let mut inner = self.shared.inner();
            inner.storage.track(track)?;
            inner
                .storage
                .want_track_files(track, if force { 2 } else { 1 })?;
        }
        self.shared.sync.ask_now();
        Ok(())
    }

    /// "Jetzt laden" at a photo or voice note: fetched also over mobile data,
    /// also if it failed before.
    pub fn sync_fetch_media(&self, media: Uuid) -> Result<(), AppError> {
        {
            let mut inner = self.shared.inner();
            inner.storage.media(media)?;
            if let Some(row) = inner.storage.sync_file(media, ROLE_FILE)? {
                inner.storage.put_sync_file(&SyncFile {
                    wanted: 2,
                    failed: false,
                    ..row
                })?;
            }
        }
        self.shared.sync.ask_now();
        Ok(())
    }

    /// What of the open account is not at the server yet.
    pub fn account_unsynced(&self) -> Result<Unsynced, AppError> {
        let inner = self.shared.inner();
        let Scope::Owner(user) = inner.storage.scope() else {
            return Err(AppError::NotSignedIn);
        };
        let own_mark = profile::own_mark(&inner.storage, user)?;
        Ok(inner.storage.unsynced(own_mark.as_deref())?)
    }
}

/// Tells the listener the status, with no lock held: when phase or problem
/// changed, or `always`.
pub(super) fn publish(shared: &Shared, always: bool) {
    let Ok(status) = status_now(shared) else {
        return;
    };
    let changed = shared.sync.told(status.phase, status.problem);
    if changed || always {
        let told = catch_unwind(AssertUnwindSafe(|| shared.listener.on_sync(&status)));
        drop(told);
    }
}

/// The open account, ready for a round.
struct Ready {
    user: Uuid,
    server: String,
    token: String,
    /// Base holds every file.
    fetch_all: bool,
    mobile_data: bool,
}

/// Who is signed in, with access, at the address set: read anew for each
/// round. `Err(problem)`: no round, and no request at all.
fn ready(shared: &Shared) -> Result<Result<Ready, Option<SyncProblem>>, AppError> {
    let inner = shared.inner();
    let Scope::Owner(user) = inner.storage.scope() else {
        return Ok(Err(None));
    };
    let (server, token) = match access_of(&inner, user)? {
        Ok(access) => access,
        Err(problem) => return Ok(Err(problem)),
    };
    Ok(Ok(Ready {
        user,
        server,
        token,
        fetch_all: inner.account_state.kind() == AppKind::Base,
        mobile_data: mobile_data(&inner.storage)?,
    }))
}

/// The server of `user` and the access to it, if that server is the one set.
/// `Err(problem)`: no request at all; `None` without such an account.
pub(crate) fn access_of(
    inner: &Inner,
    user: Uuid,
) -> Result<Result<(String, String), Option<SyncProblem>>, AppError> {
    let Some(row) = inner.storage.account(user)? else {
        return Ok(Err(None));
    };
    let Some(token) = row.token else {
        return Ok(Err(Some(SyncProblem::SignedOut)));
    };
    // The access goes to nobody but the server it was issued by.
    let address = address_in(&inner.storage, inner.account_state.kind())?;
    if address.is_empty() {
        return Ok(Err(Some(SyncProblem::NoServerAddress)));
    }
    if address != row.server {
        return Ok(Err(Some(SyncProblem::OtherServer)));
    }
    Ok(Ok((row.server, token)))
}

/// One round of the runner, if one may run.
fn round_once(shared: &Arc<Shared>, cancel: &AtomicBool, unmetered: bool) -> Outcome {
    let ready = match ready(shared) {
        Ok(Ok(ready)) => ready,
        Ok(Err(problem)) => return Outcome::new(SyncPhase::Off, problem, Then::Again),
        Err(_) => {
            let problem = Some(SyncProblem::Internal);
            return Outcome::new(SyncPhase::Retrying, problem, Then::Retry);
        }
    };
    let user = ready.user;
    shared.sync.round_of(user);
    if !shared.sync.set_running() {
        // Another account was signed in meanwhile; its own round follows.
        return Outcome::new(SyncPhase::Idle, None, Then::Again);
    }
    publish(shared, false);
    let mut store = AppStore::new(Arc::clone(shared), user, ready.fetch_all).by_runner();
    if ready.fetch_all {
        store = store.with_flights();
    }
    if let Err(e) = store.before_round() {
        let problem = problem_of(&RoundError::Store(e));
        return Outcome::new(SyncPhase::Retrying, Some(problem), Then::Retry);
    }
    let policy = Policy {
        large_files: unmetered || ready.mobile_data,
    };
    let every = shared.sync.timing().progress_every;
    let mut last: Option<Instant> = None;
    let mut progress = |_: Progress| {
        if last.is_none_or(|at| at.elapsed() >= every) {
            last = Some(Instant::now());
            publish(shared, true);
        }
    };
    let result = SyncClient::new(&ready.server, &ready.token)
        .map_err(RoundError::from)
        .and_then(|client| {
            if message::before_round(shared, user, &client, &mut store, None, None) {
                store.note_contacts_changed();
            }
            run_round(&client, &mut store, policy, cancel, &mut progress)
        });
    // Also after a round that failed later on.
    message::after_round(shared, user, &mut store);
    let arrived = store.take_arrived_recordings();
    let flights = recording::settle_arrived(shared, user, &arrived, store.take_released());
    // What the pull stored stays stored whatever ends the round: told in
    // every case, unless it was before the files.
    let mut messages = store.take_messages();
    let mut outcome = match result {
        Ok(report) => {
            let arrived = Arrived {
                tours: store.take_arrived(),
                routes: store.take_arrived_routes(),
                messages: messages.take(),
            };
            finished(shared, user, &report, arrived)
        }
        Err(RoundError::Sync(SyncError::Cancelled)) => {
            Outcome::new(SyncPhase::Idle, None, Then::Again)
        }
        Err(RoundError::Sync(SyncError::SignedOut)) => {
            drop_access(shared, user, &ready.token);
            let problem = Some(SyncProblem::SignedOut);
            Outcome::new(SyncPhase::Off, problem, Then::Wait)
        }
        Err(RoundError::Sync(SyncError::Disabled)) => {
            let problem = Some(SyncProblem::Disabled);
            Outcome::new(SyncPhase::Off, problem, Then::Wait)
        }
        Err(error) => Outcome::new(SyncPhase::Retrying, Some(problem_of(&error)), Then::Retry),
    };
    // Told only while the account is the one signed in, see `runner::run`.
    if messages.is_some() {
        outcome.messages = messages;
    }
    if !flights.is_empty() {
        outcome.tours.extend(flights);
        outcome.tours.sort_unstable();
        outcome.tours.dedup();
    }
    outcome
}

/// What a round that went well brought besides the entries it took.
struct Arrived {
    /// The tours whose files arrived.
    tours: Vec<Uuid>,
    /// The routes whose plan arrived.
    routes: Vec<Uuid>,
    /// The conversations it changed that the listener did not hear of yet;
    /// `Some` also with none, if the contacts changed before it.
    messages: Option<Vec<Uuid>>,
}

/// A round that went well: when, which tours and routes it took, whether it
/// took gear, packing modules or lists, and the conversations it took.
fn finished(shared: &Shared, user: Uuid, report: &Report, arrived: Arrived) -> Outcome {
    let messages = arrived.messages;
    let (tours, routes, pack, body, messages) = {
        let mut inner = shared.inner_as(None);
        let open = inner.storage.scope() == Scope::Owner(user);
        inner.act_as(Scope::Owner(user));
        // For the status, and it ends the first round of the account here:
        // only before it are deletions never sent kept (see
        // `AppStore::before_round`). If this write fails, that rule runs once
        // more at the next round, which affects only deletions never sent.
        let _ = inner.storage.set_account_synced_at(user, now_ms());
        match open {
            true => (
                tours_of(&inner.storage, report, arrived.tours),
                routes_of(report, arrived.routes),
                took_pack(report),
                took_body(report),
                messages,
            ),
            false => (Vec::new(), Vec::new(), false, false, None),
        }
    };
    let problem = (report.rejected_clock > 0).then_some(SyncProblem::Clock);
    Outcome {
        // As before, if not all files were looked at.
        held_back: (!report.cut_short).then_some(u64::from(report.held_back)),
        tours,
        routes,
        pack,
        body,
        messages,
        ..Outcome::new(SyncPhase::Idle, problem, Then::Done)
    }
}

/// The tours the round took or revived, media as their tour, and those whose
/// files arrived, each once.
fn tours_of(storage: &Storage, report: &Report, arrived: Vec<Uuid>) -> Vec<Uuid> {
    let mut tours: Vec<Uuid> = report
        .touched
        .iter()
        .filter_map(|(kind, id)| match kind.as_str() {
            KIND_TRACK | KIND_FLIGHT => Some(*id),
            KIND_MEDIA => storage.sync_media(*id).ok().map(|m| m.record.track_id),
            _ => None,
        })
        .collect();
    tours.extend(arrived);
    tours.sort_unstable();
    tours.dedup();
    tours
}

/// The routes the round took or revived, and those whose plan arrived, each once.
fn routes_of(report: &Report, arrived: Vec<Uuid>) -> Vec<Uuid> {
    let mut routes: Vec<Uuid> = report
        .touched
        .iter()
        .filter(|(kind, _)| kind == KIND_ROUTE)
        .map(|(_, id)| *id)
        .collect();
    routes.extend(arrived);
    routes.sort_unstable();
    routes.dedup();
    routes
}

/// Whether the round took gear, packing modules or packing lists.
fn took_pack(report: &Report) -> bool {
    report
        .touched
        .iter()
        .any(|(kind, _)| matches!(kind.as_str(), KIND_GEAR | KIND_PACK_MODULE | KIND_PACK_LIST))
}

/// Whether the round took the body data. An entry held for the password
/// counts too: telling once more than needed does no harm.
fn took_body(report: &Report) -> bool {
    report.touched.iter().any(|(kind, _)| kind == KIND_PROFILE)
}

/// The server no longer knows this device: its access goes here too, unless
/// it was replaced meanwhile by a new sign-in.
fn drop_access(shared: &Shared, user: Uuid, token: &str) {
    {
        let mut inner = shared.inner();
        if let Ok(Some(mut row)) = inner.storage.account(user)
            && row.token.as_deref() == Some(token)
        {
            row.token = None;
            let _ = inner.storage.save_account(&row);
            shared.live_access_gone(&mut inner, user);
            shared.calls.access_gone(user);
        }
    }
    shared.live_changed();
}

/// One round for the account `user` with its stored access, whoever is
/// signed in and wherever the runner is; files above `max_file_bytes` count
/// as too large; `delivers`, if given, says whether the server delivers
/// messages instead of asking it. See [`crate::testing`].
pub(crate) fn round_by_hand(
    app: &App,
    user: Uuid,
    policy: Policy,
    max_file_bytes: u64,
    delivers: Option<bool>,
) -> Result<Report, RoundError> {
    round_by_hand_to(app, user, policy, max_file_bytes, delivers, None)
}

/// Like [`round_by_hand`]; `attachments`, if given, says whether the server
/// takes messages with attachments instead of asking it.
pub(crate) fn round_by_hand_to(
    app: &App,
    user: Uuid,
    policy: Policy,
    max_file_bytes: u64,
    delivers: Option<bool>,
    attachments: Option<bool>,
) -> Result<Report, RoundError> {
    let (row, kind) = {
        let inner = app.shared.inner();
        (inner.storage.account(user), inner.account_state.kind())
    };
    let row = row.map_err(|e| StoreError(e.to_string()))?;
    let row = row.ok_or_else(|| StoreError("the account is not on this device".into()))?;
    let token = row
        .token
        .ok_or_else(|| StoreError("the account has no access".into()))?;
    let client = SyncClient::new(&row.server, &token)?;
    let mut store = AppStore::new(Arc::clone(&app.shared), user, kind == AppKind::Base)
        .with_file_limit(max_file_bytes);
    if kind == AppKind::Base {
        store = store.with_flights();
    }
    store.before_round()?;
    message::before_round(
        &app.shared,
        user,
        &client,
        &mut store,
        delivers,
        attachments,
    );
    let cancel = AtomicBool::new(false);
    let report = run_round(&client, &mut store, policy, &cancel, &mut |_| {});
    // Settled as by the runner, also after a round that failed later on.
    message::after_round(&app.shared, user, &mut store);
    let arrived = store.take_arrived_recordings();
    recording::settle_arrived(&app.shared, user, &arrived, store.take_released());
    let report = report?;
    // As after a round of the runner.
    let mut inner = app.shared.inner_as(Some(Scope::Owner(user)));
    let _ = inner.storage.set_account_synced_at(user, now_ms());
    Ok(report)
}

/// Tests: whether rounds start by itself.
pub(crate) fn set_manual(app: &App, manual: bool) {
    app.shared.sync.set_manual(manual);
}

/// Tests: whether a round was asked for since the last call; forgets it.
pub(crate) fn take_asked(app: &App) -> bool {
    app.shared.sync.take_asked()
}

/// Tests: other waiting times.
pub(crate) fn set_timing(app: &App, timing: SyncTiming) {
    app.shared.sync.set_timing(timing);
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use core_location::{Fix, SourceStatus};
    use core_sync::store::MAX_FILE_BYTES;
    use zerogrid_server::Config;
    use zerogrid_server::testing::spawn;

    use super::*;
    use crate::{AppListener, MessageState, RecordingStatus, SignIn};

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    fn clock_ms() -> i64 {
        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        i64::try_from(elapsed.as_millis()).unwrap()
    }

    #[test]
    fn nothing_is_sent_to_a_server_without_messages() {
        let dir =
            std::env::temp_dir().join(format!("core-app-unit-{}-no-messages", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        let server = spawn(Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.join("server/library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.join("server/data")),
            public_url: None,
            apple: None,
            calls: None,
        })
        .unwrap();
        let accounts = server.accounts().unwrap();
        let code = accounts.add_user("alex", "Alex", clock_ms()).unwrap();
        accounts.add_user("kim", "Kim", clock_ms()).unwrap();
        let app = App::open(&dir.join("app/app.sqlite"), Arc::new(Quiet)).unwrap();
        set_manual(&app, true);
        app.set_account_server(&server.url).unwrap();
        let way = SignIn::Invite {
            code,
            password: "correct horse".into(),
        };
        let alex = app.sign_in(way, "Base", true).unwrap().user_id;
        let policy = Policy { large_files: true };
        round_by_hand(&app, alex, policy, MAX_FILE_BYTES, None).unwrap();
        let kim = app.contacts().unwrap()[0].id;
        let id = app.send_message(kim, "Hallo").unwrap();

        // A server that does not say it delivers messages gets none.
        let start = server.log_lines().len();
        let report = round_by_hand(&app, alex, policy, MAX_FILE_BYTES, Some(false)).unwrap();
        assert_eq!(report.pushed, 0, "{report:?}");
        let requests = &server.log_lines()[start..];
        assert!(
            requests
                .iter()
                .all(|l| !l.contains("POST /api/v1/sync/items"))
        );
        assert_eq!(
            app.chat_messages(kim).unwrap()[0].state,
            MessageState::Pending
        );

        let report = round_by_hand(&app, alex, policy, MAX_FILE_BYTES, None).unwrap();
        assert_eq!(report.pushed, 1, "{report:?}");
        assert_eq!(app.chat_messages(kim).unwrap()[0].id, id);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
