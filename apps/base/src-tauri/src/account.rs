//! Accounts in Base: signing in, locking and unlocking, the devices of the
//! account and its password. The core decides; this passes on what it says,
//! tells the page with `account-changed` whenever the account may have
//! changed, and keeps work that writes from running across such a change.
//!
//! Work of the account that was open stays its own: every command that
//! writes tours, flights, routes or notes runs as a job (see
//! [`Accounts::job`]), and a change of the account waits up to two seconds
//! for the jobs that run, else it answers `busy` and nothing changes. A job
//! that comes after the change sees the new account. Reads are no jobs: they
//! never wait for a change.
//!
//! Sign-in and unlock ask the server and switch the scope in one call of the
//! core, so the change is held during that request, too; only jobs wait
//! meanwhile, never reads.
//!
//! No password or code is logged, and none goes into an error.

use std::sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError};
use std::time::{Duration, Instant};

use core_app::{
    AccountDevice, AccountInfo, AccountsOverview, App, AppError, SessionState, SignIn, Unlocked,
};
use core_share::qr_svg;
use core_storage::Scope;
use core_sync::link::{CodeLink, parse_code_link};
use core_sync::text::{display_code, normalize_name};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::book_selftest::SELFTEST_BOOKS_ENV;
use crate::books::{Books, owner_of};
use crate::calendars::{Calendars, Count};
use crate::commands::{SELFTEST_ACCOUNTS_ENV, SELFTEST_MESSAGES_ENV};
use crate::error::{Claim, CommandError, CommandResult};
use crate::faces;
use crate::following::Following;
use crate::library::{self, Photos};
use crate::photo_labels::PhotoLabels;
use crate::reviews::Reviews;
use crate::selftest::SELFTEST_SYNC_ENV;
use crate::share::blocking;
use crate::transfer::Transfer;

/// Sent with the new [`AccountOverview`] after the account may have changed.
pub const CHANGED_EVENT: &str = "account-changed";
/// What Base is called at the server when the computer has no usable name.
const FALLBACK_DEVICE_NAME: &str = "Base";
/// The most characters of a device name (see `core_sync::text::normalize_name`).
const MAX_NAME_CHARS: usize = 64;

/// Whose entries the page shows; the events of the receiver are filtered by it.
pub struct Viewer(Mutex<Scope>);

impl Viewer {
    /// Shows nothing until it is told whose entries the page shows.
    pub fn new() -> Self {
        Self(Mutex::new(Scope::Nobody))
    }

    pub fn scope(&self) -> Scope {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the scope from the core. Should that fail, it shows nothing:
    /// what is not shown waits in the database.
    pub fn refresh(&self, app: &App) {
        let scope = match app.accounts() {
            Ok(overview) => scope_of(&overview),
            Err(e) => {
                eprintln!("error: cannot read the accounts: {e}");
                Scope::Nobody
            }
        };
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = scope;
    }
}

/// The scope of the storage the overview tells of.
fn scope_of(overview: &AccountsOverview) -> Scope {
    match (overview.state, &overview.current) {
        (SessionState::NoAccounts, _) => Scope::Unowned,
        (SessionState::SignedIn, Some(current)) => Scope::Owner(current.user_id),
        (SessionState::SignedIn, None) | (SessionState::SignedOut, _) => Scope::Nobody,
    }
}

/// Managed state: the viewer and the gate between jobs and changes of the account.
pub struct Accounts {
    viewer: Arc<Viewer>,
    gate: RwLock<()>,
}

impl Accounts {
    pub fn new(viewer: Arc<Viewer>) -> Self {
        Self {
            viewer,
            gate: RwLock::new(()),
        }
    }

    /// Whose entries the page shows.
    pub fn scope(&self) -> Scope {
        self.viewer.scope()
    }

    /// Held by a command that writes entries for as long as it runs: the
    /// account does not change meanwhile. Must not be held while asking for
    /// a change.
    pub fn job(&self) -> RwLockReadGuard<'_, ()> {
        self.gate.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Held while the account changes; waits for the jobs that run.
    #[cfg(test)]
    fn change(&self) -> RwLockWriteGuard<'_, ()> {
        self.gate.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// Like `change`, but waits at most `wait` for the jobs that run. It
    /// only tries, so reads and new jobs never queue up behind it.
    fn try_change(&self, wait: Duration) -> Option<RwLockWriteGuard<'_, ()>> {
        let until = Instant::now() + wait;
        loop {
            match self.gate.try_write() {
                Ok(guard) => return Some(guard),
                Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
                Err(TryLockError::WouldBlock) => {}
            }
            if Instant::now() >= until {
                return None;
            }
            std::thread::sleep(CHANGE_POLL);
        }
    }
}

/// The overview and the server address, as `account_overview` gives it and
/// `account-changed` carries it.
#[derive(Serialize, Clone)]
pub struct AccountOverview {
    #[serde(flatten)]
    overview: AccountsOverview,
    server: String,
}

fn overview(app: &App) -> Result<AccountOverview, AppError> {
    Ok(AccountOverview {
        overview: app.accounts()?,
        server: app.account_server()?,
    })
}

/// A running recording keeps the account as it is: `busy`.
fn account_error(e: AppError) -> CommandError {
    match e {
        AppError::RecordingActive => CommandError::new("busy", e.to_string()),
        e => e.into(),
    }
}

/// How long a change of the account waits for the jobs that run before it
/// answers `busy`.
const CHANGE_WAIT: Duration = Duration::from_secs(2);
/// How often it tries meanwhile.
const CHANGE_POLL: Duration = Duration::from_millis(20);

/// Runs `operation`, a read, without regard to changes of the account: it
/// never waits for one.
pub(crate) fn run_read<T>(
    app: &App,
    operation: impl FnOnce(&App) -> Result<T, AppError>,
) -> Result<T, AppError> {
    operation(app)
}

/// Runs `operation`, which writes entries, as a job: the account stays until
/// it is done.
pub(crate) fn run_job<T>(
    accounts: &Accounts,
    app: &App,
    operation: impl FnOnce(&App) -> Result<T, AppError>,
) -> Result<T, AppError> {
    let _job = accounts.job();
    operation(app)
}

/// Like [`run_job`], for a step of something longer that began in the account
/// `owner` (`None`: without accounts). If another one is open by now, or nobody
/// is signed in, it does nothing: `account_changed`.
pub(crate) fn run_job_of<T>(
    accounts: &Accounts,
    app: &App,
    owner: Option<Uuid>,
    operation: impl FnOnce(&App) -> Result<T, AppError>,
) -> CommandResult<T> {
    let _job = accounts.job();
    if owner_of(accounts.scope()).ok() != Some(owner) {
        return Err(CommandError::new(
            "account_changed",
            "another account is open",
        ));
    }
    Ok(operation(app)?)
}

/// Runs `change` once no job runs, waiting at most `wait`, else `busy` and
/// nothing changes. Returns its result and whether the page shows another
/// scope now. With another account, the route being planned goes, as it is
/// the last one's and "save" would store it for the new one.
fn switch<T>(
    accounts: &Accounts,
    app: &App,
    wait: Duration,
    change: impl FnOnce(&App) -> Result<T, AppError>,
) -> (CommandResult<T>, bool) {
    let Some(_change) = accounts.try_change(wait) else {
        return (
            Err(CommandError::new("busy", "entries are still being saved")),
            false,
        );
    };
    let before = accounts.viewer.scope();
    let result = change(app);
    accounts.viewer.refresh(app);
    // After the core switched: from now on the events of the receiver
    // are filtered for the new scope. Under the change, so no job runs
    // in between.
    let changed = accounts.viewer.scope() != before;
    if changed {
        app.start_new_route();
    }
    (result.map_err(account_error), changed)
}

/// What is not in the database of the entries and follows the accounts.
#[derive(Clone, Copy)]
pub(crate) struct Belongings<'a> {
    pub books: &'a Books,
    pub calendars: &'a Calendars,
    pub reviews: &'a Reviews,
    pub labels: &'a PhotoLabels,
    pub photos: &'a Photos,
}

fn with_belongings<T>(handle: &AppHandle, operation: impl FnOnce(Belongings) -> T) -> T {
    operation(Belongings {
        books: &handle.state::<Books>(),
        calendars: &handle.state::<Calendars>(),
        reviews: &handle.state::<Reviews>(),
        labels: &handle.state::<PhotoLabels>(),
        photos: &handle.state::<Photos>(),
    })
}

/// As [`switch`], with the books: one that is being made stops first, or a calendar or
/// a review, and is not waited for, as it writes to nothing but its own folder.
/// With an account open afterwards, the books made without one become its.
/// Labelling the photos of the last account stops too; what a model says after
/// that is not stored. So do the reading of its photo folders and the search for
/// faces, once the account has changed: a wrong password does not end them. The
/// folders, persons and faces of no account follow the books, and so do calendars,
/// birthdays and reviews.
pub(crate) fn switch_with_books<T>(
    accounts: &Accounts,
    app: &App,
    with: Belongings,
    wait: Duration,
    change: impl FnOnce(&App) -> Result<T, AppError>,
) -> (CommandResult<T>, bool) {
    let Belongings {
        books,
        calendars,
        reviews,
        labels,
        photos,
    } = with;
    // Before the wait, or one voice note after the other would keep it waiting.
    books.making().stop();
    let (result, changed) = switch(accounts, app, wait, |app| {
        // One may have been started since; from here on none can be.
        books.making().stop();
        let before = accounts.scope();
        let result = change(app);
        accounts.viewer.refresh(app);
        // Here, as a run that waits to begin for the new account is not meant.
        if accounts.scope() != before {
            labels.stop();
            photos.stop();
            photos.forget_found();
            reviews.forget_gathered();
            photos.faces.close();
            // Before anybody can read or change them for the new account.
            photos.claim(accounts.scope());
            calendars.claim(accounts.scope());
            reviews.claim(accounts.scope());
        }
        result
    });
    if changed {
        books.claim(accounts.scope());
    }
    (result, changed)
}

/// Changes the account (see [`switch_with_books`]), then tells the page whose
/// entries it shows now. An open pairing code ends with another account: the
/// device would belong to whoever saw the code first.
fn change_account<T>(
    handle: &AppHandle,
    change: impl FnOnce(&App) -> Result<T, AppError>,
) -> CommandResult<T> {
    let app = handle.state::<App>();
    let accounts = handle.state::<Accounts>();
    let (result, changed) = with_belongings(handle, |with| {
        switch_with_books(&accounts, &app, with, CHANGE_WAIT, change)
    });
    if changed {
        handle.state::<Transfer>().close_code();
    }
    // Also after an error, should the account have changed all the same.
    if result.is_ok() || changed {
        match overview(&app) {
            Ok(overview) => {
                if let Err(e) = handle.emit(CHANGED_EVENT, overview) {
                    eprintln!("error: cannot emit {CHANGED_EVENT}: {e}");
                }
            }
            Err(e) => eprintln!("error: cannot read the accounts: {e}"),
        }
    }
    if changed {
        library::commands::start_by_itself(handle);
        faces::commands::start_by_itself(handle);
    }
    result
}

/// The name Base has at the server: the computer's, else "Base". The
/// accounts, sync, messages and books self-tests always say "Base": their pictures show no real names.
fn device_name() -> String {
    let selftest = [
        SELFTEST_ACCOUNTS_ENV,
        SELFTEST_SYNC_ENV,
        SELFTEST_MESSAGES_ENV,
        SELFTEST_BOOKS_ENV,
    ]
    .iter()
    .any(|name| std::env::var_os(name).is_some());
    device_name_from(selftest, host_name().as_deref())
}

fn device_name_from(selftest: bool, host: Option<&str>) -> String {
    if selftest {
        return FALLBACK_DEVICE_NAME.to_owned();
    }
    host.map(|host| host.trim().chars().take(MAX_NAME_CHARS).collect::<String>())
        .and_then(|name| normalize_name(&name))
        .unwrap_or_else(|| FALLBACK_DEVICE_NAME.to_owned())
}

fn host_name() -> Option<String> {
    if let Ok(name) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        return Some(name);
    }
    let output = std::process::Command::new("hostname").output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The code of "Gerät hinzufügen" as the page shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    /// The QR code of the whole link, for the camera of the phone.
    svg: String,
    /// `XXXX-XXXX-XXXX`, to be typed.
    code: String,
    expires_in_s: u64,
}

#[tauri::command]
pub async fn account_overview(handle: AppHandle) -> CommandResult<AccountOverview> {
    blocking(handle, |handle| Ok(overview(&handle.state::<App>())?)).await
}

#[tauri::command]
pub async fn account_set_server(handle: AppHandle, address: String) -> CommandResult<String> {
    blocking(handle, move |handle| {
        Ok(handle.state::<App>().set_account_server(&address)?)
    })
    .await
}

/// Fails with `claim_needed` if a sign-in would take over photo folders, persons,
/// calendars, birthdays or reviews, or could not as the list of birthdays is unreadable,
/// and the user has not agreed. Without any, the core asks for the rest by itself.
pub(crate) fn ask_to_take_over(app: &App, with: Belongings, claim: bool) -> CommandResult<()> {
    let Belongings {
        calendars,
        reviews,
        photos,
        ..
    } = with;
    // Without a server there is no sign-in, which the core says.
    if claim || app.account_server()?.is_empty() {
        return Ok(());
    }
    // Some go to somebody else, whoever signs in now; see `Photos::claim`.
    let (folders, persons) = match photos.library() {
        _ if photos.are_meant_for_somebody() => (0, 0),
        Ok(_) => (
            photos.count(Scope::Unowned)?,
            photos.person_count(Scope::Unowned)?,
        ),
        // A sign-in need not wait for a database that cannot be opened.
        Err(_) => (0, 0),
    };
    let count = match calendars.are_meant_for_somebody() {
        true => Count::default(),
        false => calendars.count(Scope::Unowned),
    };
    let reviews = match reviews.are_meant_for_somebody() {
        true => 0,
        false => reviews.count(Scope::Unowned),
    };
    if folders == 0 && persons == 0 && count.is_nothing() && reviews == 0 {
        return Ok(());
    }
    let entries = app.accounts()?.unowned.unwrap_or_default();
    let mut error = CommandError::new(
        "claim_needed",
        "photos, persons, calendars or reviews would be taken over",
    );
    error.claim = Some(Box::new(Claim {
        entries,
        folders,
        persons,
        calendars: count.calendars,
        own_days: count.own_days,
        days_unread: count.days_unread,
        reviews,
    }));
    Err(error)
}

fn ask_before_sign_in(handle: &AppHandle, claim: bool) -> CommandResult<()> {
    with_belongings(handle, |with| {
        ask_to_take_over(&handle.state::<App>(), with, claim)
    })
}

#[tauri::command]
pub async fn account_sign_in(
    handle: AppHandle,
    login: String,
    password: String,
    claim: bool,
) -> CommandResult<AccountInfo> {
    blocking(handle, move |handle| {
        ask_before_sign_in(handle, claim)?;
        change_account(handle, |app| {
            app.sign_in(SignIn::Password { login, password }, &device_name(), claim)
        })
    })
    .await
}

#[tauri::command]
pub async fn account_redeem_invite(
    handle: AppHandle,
    code: String,
    password: String,
    claim: bool,
) -> CommandResult<AccountInfo> {
    blocking(handle, move |handle| {
        ask_before_sign_in(handle, claim)?;
        change_account(handle, |app| {
            app.sign_in(SignIn::Invite { code, password }, &device_name(), claim)
        })
    })
    .await
}

#[tauri::command]
pub async fn account_unlock(
    handle: AppHandle,
    user_id: Uuid,
    password: String,
) -> CommandResult<Unlocked> {
    blocking(handle, move |handle| {
        change_account(handle, |app| app.unlock(user_id, &password))
    })
    .await
}

/// Locks once the commands that save entries are done (`busy` if they take
/// longer than two seconds, or while a recording runs). Saves the page still
/// holds back are not seen here: the page flushes notes, the flight log and
/// names before it calls this, as it does before closing (`answerClose` in
/// `main.ts`).
#[tauri::command]
pub async fn account_lock(handle: AppHandle) -> CommandResult<()> {
    blocking(handle, |handle| change_account(handle, App::lock)).await
}

#[tauri::command]
pub async fn account_devices(handle: AppHandle) -> CommandResult<Vec<AccountDevice>> {
    blocking(handle, |handle| {
        Ok(handle.state::<App>().account_devices()?)
    })
    .await
}

#[tauri::command]
pub async fn account_remove_device(handle: AppHandle, device_id: Uuid) -> CommandResult<()> {
    blocking(handle, move |handle| {
        Ok(handle.state::<App>().remove_account_device(device_id)?)
    })
    .await
}

/// An account that is no longer on this device.
#[derive(Debug)]
pub(crate) struct Removed {
    pub user: Uuid,
    /// Whether its photo folders are gone too; else `library_left`.
    pub folders: CommandResult<()>,
    /// Whether its calendars and birthdays are gone too; else `calendars_left`.
    pub calendars: CommandResult<()>,
    /// Whether its reviews are gone too; else `reviews_left`.
    pub reviews: CommandResult<()>,
}

/// Removes the open account with all it owns from this device, once the
/// password is right: it is checked like at `account_unlock` (same codes, and
/// wrong tries count the same), and only then is anything removed. Returns
/// whose it was: the books of the account are left for the caller. Its photo
/// folders, calendars, birthdays and reviews go at once, before any other account can open;
/// that is noted first, so that the next start can do it if Base ends in between.
pub(crate) fn remove_account(
    app: &App,
    with: Belongings,
    password: &str,
) -> Result<Removed, AppError> {
    let Belongings {
        calendars,
        reviews,
        photos,
        ..
    } = with;
    let user = app
        .accounts()?
        .current
        .ok_or(AppError::NotSignedIn)?
        .user_id;
    app.unlock(user, password)?;
    photos.will_forget(user);
    calendars.will_forget(user);
    reviews.will_forget(user);
    if let Err(e) = app.remove_account_from_device() {
        let accounts = app.accounts().map(|overview| overview.accounts);
        if accounts.is_ok_and(|all| all.iter().any(|account| account.user_id == user)) {
            photos.will_not_forget(user);
            calendars.will_not_forget(user);
            reviews.will_not_forget(user);
        }
        return Err(e);
    }
    crate::media::forget_messages(app);
    photos.stop();
    photos.faces.close();
    Ok(Removed {
        user,
        folders: photos.forget(user),
        calendars: calendars.forget(user),
        reviews: reviews.forget(user),
    })
}

/// Removes the open account from this device, after `account-changed` goes
/// out with the new overview. `busy` while a recording runs or entries are
/// still being saved; `books_left`, `calendars_left`, `reviews_left` or `library_left` if
/// the account is gone, but not all of its books, calendars, reviews or photo folders. The
/// password is never logged nor part of an error.
#[tauri::command]
pub async fn account_remove(handle: AppHandle, password: String) -> CommandResult<()> {
    blocking(handle, move |handle| {
        let removed = change_account(handle, |app| {
            with_belongings(handle, |with| remove_account(app, with, &password))
        })?;
        let books = handle.state::<Books>().forget(removed.user);
        let made = books.and(removed.calendars).and(removed.reviews);
        made.and(removed.folders)
    })
    .await
}

#[tauri::command]
pub async fn account_device_code(handle: AppHandle) -> CommandResult<DeviceCode> {
    blocking(handle, |handle| {
        let (link, expires_in_s) = handle.state::<App>().device_login_link()?;
        let Some(CodeLink::Login { code, .. }) = parse_code_link(&link) else {
            return Err(CommandError::new(
                "unknown",
                "the device code cannot be read",
            ));
        };
        Ok(DeviceCode {
            svg: qr_svg(&link),
            code: display_code(&code),
            expires_in_s,
        })
    })
    .await
}

#[tauri::command]
pub async fn account_change_password(
    handle: AppHandle,
    old: String,
    new: String,
) -> CommandResult<()> {
    blocking(handle, move |handle| {
        Ok(handle.state::<App>().change_account_password(&old, &new)?)
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    use core_app::{AppListener, ImportMode, RecordingStatus};
    use core_location::{Fix, SourceStatus};

    use core_app::{OwnedCounts, SyncError, TransferEvent};
    use core_storage::StorageError;

    use super::*;
    use crate::transfer::shown;

    pub(crate) const ALEX: Uuid = Uuid::from_u128(0xa1);
    const KIM: Uuid = Uuid::from_u128(0xb2);

    /// The errors of the accounts and of the server, which have codes of
    /// their own for the page. `error::code_of` names every variant, so a
    /// new one does not compile without a code; this checks the codes.
    fn account_errors() -> Vec<AppError> {
        let counts = OwnedCounts {
            tours: 1,
            routes: 0,
            flights: 2,
            ..OwnedCounts::default()
        };
        let sync = [
            SyncError::BadAddress,
            SyncError::Unreachable,
            SyncError::NotAServer,
            SyncError::AccountsOff,
            SyncError::WrongCredentials,
            SyncError::InvalidCode,
            SyncError::ExpiredCode,
            SyncError::WeakPassword,
            SyncError::TooManyAttempts { retry_after_s: 5 },
            SyncError::SignedOut,
            SyncError::Disabled,
            SyncError::NotFound,
            SyncError::Unsupported,
            SyncError::Server(500),
        ];
        let mut errors = vec![
            AppError::ClaimNeeded(counts),
            AppError::OtherAccountOnDevice,
            AppError::NoServerAddress,
            AppError::NotSignedIn,
            AppError::AccountGone,
            AppError::AccountDisabled,
            AppError::WrongPassword,
            AppError::NoLocalPassword,
            AppError::Storage(StorageError::OtherOwner),
            AppError::NotFetchedYet,
        ];
        errors.extend(sync.into_iter().map(AppError::Sync));
        errors
    }

    #[test]
    fn every_app_error_has_a_code() {
        let codes: Vec<&str> = account_errors()
            .into_iter()
            .map(|e| account_error(e).code)
            .chain([account_error(AppError::RecordingActive).code])
            .collect();
        let unique: HashSet<&str> = codes.iter().copied().collect();
        assert_eq!(unique.len(), codes.len(), "{codes:?}");
        for code in &codes {
            assert!(!code.is_empty());
            // Not one of the core's server codes, nor one that says nothing.
            assert!(!code.starts_with("sync_"), "{code}");
            assert!(!["storage", "unknown"].contains(code), "{code}");
        }
        // Those the page is told of by name.
        for wanted in [
            "claim_needed",
            "wrong_password",
            "account_gone",
            "account_disabled",
            "no_server_address",
            "too_many_attempts",
            "unreachable",
            "not_a_server",
            "accounts_off",
            "invalid_code",
            "expired_code",
            "weak_password",
            "wrong_credentials",
            "no_local_password",
            "bad_address",
            "busy",
            "other_account_entry",
            "not_fetched_yet",
        ] {
            assert!(unique.contains(wanted), "{wanted}");
        }
        // Nobody signed in reads the same wherever it comes from.
        let nobody = CommandError::from(AppError::Storage(StorageError::NoOwner));
        assert_eq!(nobody.code, "not_signed_in");
        // Elsewhere a recording keeps its code.
        assert_eq!(
            CommandError::from(AppError::RecordingActive).code,
            "recording_active"
        );
    }

    fn received(owner: Option<Uuid>) -> TransferEvent {
        TransferEvent::Received {
            track_id: Uuid::from_u128(1),
            name: None,
            device: "Trail".into(),
            added: 1,
            missing: 0,
            is_new: true,
            owner,
        }
    }

    fn flight(owner: Option<Uuid>) -> TransferEvent {
        TransferEvent::FlightReceived {
            recording: Uuid::from_u128(2),
            flight: None,
            start_ms: 0,
            device: "Sky".into(),
            owner,
        }
    }

    fn failed(owner: Option<Uuid>) -> TransferEvent {
        TransferEvent::Failed {
            device: "Trail".into(),
            code: "storage".into(),
            owner,
        }
    }

    #[test]
    fn events_of_others_are_dropped() {
        for event in [received, flight, failed] {
            assert!(shown(&event(Some(ALEX)), Scope::Owner(ALEX)));
            assert!(!shown(&event(Some(KIM)), Scope::Owner(ALEX)));
            assert!(!shown(&event(None), Scope::Owner(ALEX)));
            // Without accounts everything is shown, as before.
            assert!(shown(&event(None), Scope::Unowned));
            assert!(!shown(&event(Some(ALEX)), Scope::Unowned));
            // Locked: nothing of anybody.
            assert!(!shown(&event(Some(ALEX)), Scope::Nobody));
            assert!(!shown(&event(None), Scope::Nobody));
        }
        // These only say that a list changed; the lists follow the account.
        for scope in [Scope::Unowned, Scope::Owner(ALEX), Scope::Nobody] {
            assert!(shown(&TransferEvent::Devices, scope));
            assert!(shown(&TransferEvent::Questions, scope));
        }
    }

    fn overview(state: SessionState, current: Option<Uuid>) -> AccountsOverview {
        let info = |user_id| AccountInfo {
            user_id,
            login: "alex".into(),
            display: "Alex".into(),
            server: "http://base.local:8080/".into(),
            connected: true,
            last_login_at: Some(1),
        };
        AccountsOverview {
            state,
            current: current.map(info),
            accounts: current.into_iter().map(info).collect(),
            unowned: None,
        }
    }

    #[test]
    fn the_page_sees_the_scope_of_the_core() {
        let scope = |state, current| scope_of(&overview(state, current));
        assert_eq!(scope(SessionState::NoAccounts, None), Scope::Unowned);
        assert_eq!(scope(SessionState::SignedOut, None), Scope::Nobody);
        assert_eq!(
            scope(SessionState::SignedIn, Some(ALEX)),
            Scope::Owner(ALEX)
        );
        assert_eq!(scope(SessionState::SignedIn, None), Scope::Nobody);
    }

    #[test]
    fn the_device_is_named_after_the_computer() {
        let name = |host| device_name_from(false, host);
        assert_eq!(name(Some("werkstatt\n")), "werkstatt");
        assert_eq!(name(Some("  \n")), "Base");
        assert_eq!(name(None), "Base");
        let long = "x".repeat(100);
        assert_eq!(name(Some(&long)).chars().count(), 64);
        assert_eq!(name(Some("bad\u{7}name")), "Base");
        // The accounts self-test shows no real name of the computer.
        assert_eq!(device_name_from(true, Some("werkstatt")), "Base");
        assert_eq!(device_name_from(true, None), "Base");
    }

    #[test]
    fn a_change_waits_for_the_jobs_that_run() {
        let accounts = Accounts::new(Arc::new(Viewer::new()));
        let (sender, receiver) = mpsc::channel();
        std::thread::scope(|scope| {
            let job = accounts.job();
            scope.spawn(|| {
                let _change = accounts.change();
                sender.send(()).unwrap();
            });
            // The change waits as long as the job runs.
            assert!(receiver.recv_timeout(Duration::from_millis(200)).is_err());
            drop(job);
            receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        });
        // And a job after it runs.
        drop(accounts.job());
    }

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    fn open(name: &str) -> (App, PathBuf) {
        let dir = std::env::temp_dir().join(format!("base-account-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
        (app, dir)
    }

    /// An account on the device that no server is asked about: the address
    /// differs from the one the access was issued for, so the password is
    /// checked with the verifier on the device.
    pub(crate) fn with_account(name: &str, password: &str) -> (App, PathBuf) {
        use argon2::{Algorithm, Argon2, Params, PasswordHasher, Version};

        let dir = std::env::temp_dir().join(format!("base-account-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("outdoor.sqlite");
        let argon = Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(8, 1, 1, None).unwrap(),
        );
        let verifier = argon
            .hash_password_with_salt(password.as_bytes(), b"0123456789abcdef")
            .unwrap()
            .to_string();
        let mut storage = core_storage::Storage::open(&path).unwrap();
        storage
            .save_account(&core_storage::AccountRow {
                user_id: ALEX,
                login: "alex".into(),
                display: "Alex".into(),
                server: "http://alex.invalid".into(),
                device_id: Uuid::from_u128(0xd1),
                token: Some("token".into()),
                verifier: Some(verifier),
                cursor: 0,
                added_at: 1,
                last_login_at: None,
                last_sync_at: None,
                sync_level: 1,
            })
            .unwrap();
        drop(storage);
        (App::open(&path, Arc::new(Quiet)).unwrap(), dir)
    }

    #[test]
    fn remove_needs_the_password() {
        let (app, dir) = with_account("remove", "correct horse battery");
        let (books, photos) = (Books::new(&dir), Photos::open(&dir));
        let with = Belongings {
            books: &books,
            calendars: &Calendars::new(&dir, Arc::default()),
            reviews: &Reviews::new(&dir, Arc::default()),
            labels: &PhotoLabels::default(),
            photos: &photos,
        };
        // Nobody is signed in yet: nothing to remove.
        let fails =
            |password: &str| account_error(remove_account(&app, with, password).unwrap_err());
        assert_eq!(fails("correct horse battery").code, "not_signed_in");
        app.unlock(ALEX, "correct horse battery").unwrap();
        let wrong = fails("wrong horse battery");
        assert_eq!(wrong.code, "wrong_password");
        assert!(!format!("{wrong:?}{}", wrong.message).contains("wrong horse"));
        let overview = app.accounts().unwrap();
        assert_eq!(overview.accounts.len(), 1, "the account stays");
        assert!(overview.current.is_some());
        remove_account(&app, with, "correct horse battery").unwrap();
        let overview = app.accounts().unwrap();
        assert!(overview.accounts.is_empty());
        assert!(overview.current.is_none());
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_never_wait_for_a_change_of_the_account() {
        let (app, dir) = open("reads");
        let accounts = Accounts::new(Arc::new(Viewer::new()));
        let (sender, receiver) = mpsc::channel();
        let read = std::thread::scope(|scope| {
            let change = accounts.change();
            scope.spawn(|| {
                run_read(&app, |app| app.tours_overview()).unwrap();
                sender.send(()).unwrap();
            });
            let read = receiver.recv_timeout(Duration::from_millis(500)).is_ok();
            // Lets a read that waited go, so that the test ends.
            drop(change);
            read
        });
        assert!(read, "a read waited for the change");
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn jobs_wait_for_a_change_of_the_account() {
        let (app, dir) = open("jobs");
        let accounts = Accounts::new(Arc::new(Viewer::new()));
        let (sender, receiver) = mpsc::channel();
        std::thread::scope(|scope| {
            let change = accounts.change();
            scope.spawn(|| {
                run_job(&accounts, &app, |app| app.tours_overview()).unwrap();
                sender.send(()).unwrap();
            });
            assert!(receiver.recv_timeout(Duration::from_millis(200)).is_err());
            drop(change);
            receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        });
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_while_a_job_runs_is_busy_and_changes_nothing() {
        let (app, dir) = open("busy");
        let accounts = Accounts::new(Arc::new(Viewer::new()));
        accounts.viewer.refresh(&app);
        let before = accounts.viewer.scope();
        let called = AtomicBool::new(false);
        let job = accounts.job();
        let outcome = std::thread::scope(|scope| {
            let attempt = scope.spawn(|| {
                let started = Instant::now();
                let (result, changed) =
                    switch(&accounts, &app, Duration::from_millis(300), |app| {
                        called.store(true, Ordering::SeqCst);
                        app.lock()
                    });
                (result.map_err(|e| e.code), changed, started.elapsed())
            });
            // Bounded: should it wait for the job, it gets the lock after this.
            std::thread::sleep(Duration::from_secs(2));
            drop(job);
            attempt.join().unwrap()
        });
        let (result, changed, took) = outcome;
        assert_eq!(result, Err("busy"));
        assert!(!changed);
        assert!(!called.load(Ordering::SeqCst), "the change ran");
        assert!(took >= Duration::from_millis(300), "{took:?}");
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert_eq!(accounts.viewer.scope(), before);
        // Once the job is done, the change goes through.
        let (result, _) = switch(&accounts, &app, Duration::from_millis(300), App::lock);
        assert!(result.is_ok());
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A hike with times from which Base knows it again.
    const HIKE: &str = r#"<gpx version="1.1"><trk><type>hiking</type><trkseg>
<trkpt lat="47.1" lon="11.1"><time>2024-07-01T08:00:00Z</time></trkpt>
<trkpt lat="47.2" lon="11.2"><time>2024-07-01T09:00:00Z</time></trkpt>
</trkseg></trk></gpx>"#;

    #[test]
    fn an_import_ends_with_its_account() {
        const PASSWORD: &str = "correct horse battery";
        let (app, dir) = with_account("import", PASSWORD);
        let mut storage = core_storage::Storage::open(&dir.join("outdoor.sqlite")).unwrap();
        let kim = core_storage::AccountRow {
            user_id: KIM,
            login: "kim".into(),
            ..storage.account(ALEX).unwrap().unwrap()
        };
        storage.save_account(&kim).unwrap();
        drop(storage);
        let accounts = Accounts::new(Arc::new(Viewer::new()));
        let open = |user| {
            let unlock = |app: &App| app.unlock(user, PASSWORD);
            switch(&accounts, &app, Duration::ZERO, unlock).0.unwrap();
        };
        let take = |owner, xml: &str, mode| {
            run_job_of(&accounts, &app, owner, |app| app.take_gpx(xml, None, mode))
                .map_err(|e| e.code)
        };
        let tours = || app.list_tracks().unwrap().len();
        let later = HIKE.replace("2024", "2025");

        open(ALEX);
        let first = take(Some(ALEX), HIKE, ImportMode::Default).unwrap();
        app.delete_track(first.imported[0].id).unwrap();
        let again = take(Some(ALEX), HIKE, ImportMode::Default).unwrap();
        assert_eq!(again.deleted, vec![first.imported[0].id]);
        // Between two files, and while the question about the deleted one is open.
        open(KIM);
        for (xml, mode) in [
            (later.as_str(), ImportMode::Default),
            (HIKE, ImportMode::Recreate),
        ] {
            assert_eq!(take(Some(ALEX), xml, mode).unwrap_err(), "account_changed");
            assert_eq!(take(None, xml, mode).unwrap_err(), "account_changed");
        }
        assert_eq!(tours(), 0);
        // Nor with nobody signed in, whatever the import began with.
        switch(&accounts, &app, Duration::ZERO, App::lock)
            .0
            .unwrap();
        for owner in [Some(ALEX), Some(KIM), None] {
            let refused = take(owner, &later, ImportMode::Default).unwrap_err();
            assert_eq!(refused, "account_changed");
        }
        // Its own account goes on where it was.
        open(ALEX);
        let back = take(Some(ALEX), HIKE, ImportMode::Recreate).unwrap();
        assert_eq!((back.imported.len(), tours()), (1, 1));
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
