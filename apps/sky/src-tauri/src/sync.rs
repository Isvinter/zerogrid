//! The account of Sky and the synchronisation of its flights with the ZeroGrid Server.
//!
//! The work is done by [`sky_sync::SkySync`]; its files lie in `sync` in the app's data
//! folder, next to `transfer`: not in the Documents folder, and out of the backup on
//! iOS, since `account.json` holds the access of this device.
//!
//! The flight goes first, as with sending to Base: a round runs only while the vario
//! is stopped, at most one at a time, and "Start" or the app going to the background
//! cancels it at once without waiting for it ([`SyncGate`]). Sending to Base and a
//! round may run beside each other.
//!
//! The page decides when a round runs (opening the app, coming back to the foreground,
//! after "Stop", after deleting a flight, and regularly while it is visible and
//! stopped); [`SkySync`] decides whether an unforced one is due.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use serde::Serialize;
use sky_sync::{FlightSync, SignIn, SkySync, SkySyncError, SyncInfo};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_vario_sensors::{QrScan, VarioSensorsExt};

use crate::send::{self, CodeKind, blocking, keep_out_of_backup};
use crate::{AppState, flights_dir, share, smoke};

/// The event with the [`SyncInfo`] at the end of each round.
pub const EVENT: &str = "account-sync";

// --- the lock ----------------------------------------------------------------------

/// Why a round did not begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The vario runs.
    WhileRunning,
    /// Another round runs.
    Busy,
}

/// Lets at most one round run, never while the vario runs, and cancels it when the
/// vario starts or the app goes to the background.
#[derive(Default)]
pub struct SyncGate {
    state: Mutex<GateState>,
}

#[derive(Default)]
struct GateState {
    /// The cancel flag of the running round.
    round: Option<Arc<AtomicBool>>,
    /// A forced round was asked for while one ran: the running one does another.
    again: bool,
}

impl SyncGate {
    /// Begins a round. `running`: whether the vario runs; check it under the lock of
    /// the session, so that `start` cannot slip in between (see `start`). `forced`: a
    /// forced round that is refused as busy is done by the running one afterwards.
    pub fn begin(&self, running: bool, forced: bool) -> Result<RoundTicket<'_>, Refused> {
        if running {
            return Err(Refused::WhileRunning);
        }
        let mut state = self.state();
        if state.round.is_some() {
            state.again |= forced;
            return Err(Refused::Busy);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        state.round = Some(cancel.clone());
        state.again = false;
        Ok(RoundTicket { gate: self, cancel })
    }

    /// Cancels the running round and returns at once; it ends on its own thread. For
    /// "Start", the app going to the background, signing out and a new server.
    pub fn cancel(&self) {
        let mut state = self.state();
        if let Some(cancel) = &state.round {
            cancel.store(true, Ordering::SeqCst);
        }
        state.again = false;
    }

    fn state(&self) -> MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The right to run one round; the gate is free again when it is dropped.
pub struct RoundTicket<'a> {
    gate: &'a SyncGate,
    cancel: Arc<AtomicBool>,
}

impl RoundTicket<'_> {
    /// Set when the round must end at once.
    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.cancel
    }

    /// Whether a forced round was asked for meanwhile; asks only once.
    fn again(&self) -> bool {
        let mut state = self.gate.state();
        let again = state.again && !self.cancel.load(Ordering::SeqCst);
        state.again = false;
        again
    }
}

impl Drop for RoundTicket<'_> {
    fn drop(&mut self) {
        let mut state = self.gate.state();
        if state
            .round
            .as_ref()
            .is_some_and(|cancel| Arc::ptr_eq(cancel, &self.cancel))
        {
            state.round = None;
        }
    }
}

// --- state ---------------------------------------------------------------------------

/// Managed by Tauri: the synchronisation of this run of the app.
pub struct AccountSync {
    sync: Option<Arc<SkySync>>,
    dir: Option<PathBuf>,
    pub gate: SyncGate,
}

impl AccountSync {
    /// Opens the synchronisation in the folder `sync`; call once, when the app starts.
    pub fn open(app: &AppHandle) -> AccountSync {
        let dir = app
            .path()
            .app_data_dir()
            .ok()
            .map(|data| sync_dir(&data, smoke::enabled()));
        let sync = match (&dir, flights_dir(app)) {
            (Some(dir), Some(flights)) => Some(Arc::new(SkySync::open(dir, &flights))),
            _ => None,
        };
        AccountSync {
            sync,
            dir,
            gate: SyncGate::default(),
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The synchronisation, if the app has its folders.
    pub fn get(&self) -> Option<Arc<SkySync>> {
        self.sync.clone()
    }

    fn sync(&self) -> Result<Arc<SkySync>, AccountError> {
        self.get().ok_or_else(|| AccountError::code("no_folder"))
    }
}

/// Where the synchronisation keeps its files: `sync` in the app's data folder on every
/// platform (on iOS "Application Support", not "Documents"). The smoke test keeps its
/// own, like its flights.
fn sync_dir(app_data_dir: &Path, smoke_test: bool) -> PathBuf {
    if smoke_test {
        std::env::temp_dir().join("vario-smoke-test-sync")
    } else {
        app_data_dir.join("sync")
    }
}

// --- errors --------------------------------------------------------------------------

/// What the page gets when an account command fails: a code it has a text for, the
/// server a scanned code names (`other_server`), and how long to wait
/// (`too_many_attempts`). Holds no password, code or access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountError {
    code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    server: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_after_s: Option<u64>,
}

impl AccountError {
    fn code(code: &'static str) -> AccountError {
        AccountError {
            code,
            server: None,
            retry_after_s: None,
        }
    }
}

impl From<SkySyncError> for AccountError {
    fn from(error: SkySyncError) -> Self {
        match error {
            SkySyncError::Sync(SyncError::TooManyAttempts { retry_after_s }) => AccountError {
                retry_after_s: Some(retry_after_s),
                ..AccountError::code("too_many_attempts")
            },
            SkySyncError::Sync(error) => AccountError::code(sync_code(&error)),
            SkySyncError::OtherServer { server } => AccountError {
                server: Some(server),
                ..AccountError::code("other_server")
            },
            SkySyncError::NotSignedIn => AccountError::code("not_signed_in"),
            SkySyncError::NoSuchFlight => AccountError::code("no_such_flight"),
            SkySyncError::Storage(_) => AccountError::code("storage"),
        }
    }
}

fn sync_code(error: &SyncError) -> &'static str {
    match error {
        SyncError::BadAddress => "bad_address",
        SyncError::Unreachable => "unreachable",
        SyncError::NotAServer => "not_a_server",
        SyncError::AccountsOff => "accounts_off",
        SyncError::WrongCredentials => "wrong_credentials",
        SyncError::InvalidCode => "invalid_code",
        SyncError::ExpiredCode => "expired_code",
        SyncError::WeakPassword => "weak_password",
        SyncError::TooManyAttempts { .. } => "too_many_attempts",
        SyncError::SignedOut => "signed_out",
        SyncError::Disabled => "disabled",
        SyncError::NotFound => "not_found",
        SyncError::Unsupported => "unsupported",
        SyncError::Server(_) => "server_error",
        SyncError::NoSync => "no_sync",
        SyncError::ClockAhead => "clock",
        SyncError::ChecksumMismatch => "checksum",
        SyncError::ServerFull => "server_full",
        SyncError::TooLarge => "too_large",
        SyncError::Cancelled => "cancelled",
        SyncError::LocalFile => "local_file",
        SyncError::DeviceFull => "device_full",
    }
}

/// Runs `work` on a thread meant for blocking work, with the synchronisation.
async fn with_sync<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &SkySync) -> Result<T, AccountError> + Send + 'static,
) -> Result<T, AccountError> {
    let joined = tauri::async_runtime::spawn_blocking(move || {
        let sync = app.state::<AccountSync>().sync()?;
        work(&app, &sync)
    })
    .await;
    joined.map_err(|_| AccountError::code("internal"))?
}

// --- signing in ----------------------------------------------------------------------

/// Signs in at the server entered under "ZeroGrid Server". The device is called by the
/// name iOS gives (the server knows it is Sky). The folder holds the access afterwards:
/// it is kept out of the backup before and after.
fn sign_in(app: &AppHandle, sync: &SkySync, how: SignIn) -> Result<SyncInfo, AccountError> {
    let server = share::load_server(app);
    let device = app
        .vario_sensors()
        .device_name()
        .unwrap_or_else(|_| "Gerät".to_owned());
    let dir = app.state::<AccountSync>().dir().map(Path::to_path_buf);
    keep_out_of_backup(app, dir.as_deref());
    let signed_in = sync.sign_in(&server, &device, how);
    keep_out_of_backup(app, dir.as_deref());
    signed_in?;
    Ok(sync.info())
}

// --- commands ------------------------------------------------------------------------

#[tauri::command]
pub async fn account_info(app: AppHandle) -> Result<SyncInfo, AccountError> {
    with_sync(app, |_, sync| Ok(sync.info())).await
}

/// Whether the server entered under "ZeroGrid Server" has accounts. `false` without an
/// address and when it cannot be reached.
#[tauri::command]
pub async fn account_available(app: AppHandle) -> Result<bool, AccountError> {
    blocking(move || {
        let server = share::load_server(&app);
        if server.is_empty() {
            return Ok(false);
        }
        Ok(AccountClient::new(&server)
            .and_then(|client| client.status())
            .is_ok_and(|status| status.accounts))
    })
    .await
    .map_err(|_| AccountError::code("internal"))
}

/// The flights that would go to the account at the first sign-in.
#[tauri::command]
pub async fn account_claim_count(app: AppHandle) -> Result<u32, AccountError> {
    with_sync(app, |_, sync| Ok(sync.flights_to_claim()?)).await
}

#[tauri::command]
pub async fn account_sign_in(
    app: AppHandle,
    login: String,
    password: String,
) -> Result<SyncInfo, AccountError> {
    with_sync(app, move |app, sync| {
        sign_in(app, sync, SignIn::Password { login, password })
    })
    .await
}

/// Redeems an invitation (typed, or a scanned `zerogrid://invite?…`) with a new password.
#[tauri::command]
pub async fn account_redeem_invite(
    app: AppHandle,
    code: String,
    password: String,
) -> Result<SyncInfo, AccountError> {
    with_sync(app, move |app, sync| {
        sign_in(app, sync, SignIn::Invite { code, password })
    })
    .await
}

/// Scans the code of an invitation or of "Gerät hinzufügen" in Base; other codes are
/// refused with a hint.
#[tauri::command]
pub async fn account_scan_code(app: AppHandle) -> Result<QrScan, String> {
    let scan = blocking(move || app.vario_sensors().scan_qr()).await?;
    Ok(send::only(scan, CodeKind::Account))
}

/// Uses a code: with a password an invitation, without one a code of "Gerät
/// hinzufügen". A code may be a scanned link.
#[tauri::command]
pub async fn account_use_code(
    app: AppHandle,
    code: String,
    password: Option<String>,
) -> Result<SyncInfo, AccountError> {
    with_sync(app, move |app, sync| {
        let how = match password.filter(|password| !password.is_empty()) {
            Some(password) => SignIn::Invite { code, password },
            None => SignIn::DeviceCode { code },
        };
        sign_in(app, sync, how)
    })
    .await
}

/// Signs out; the flights stay. A running round is cancelled first.
#[tauri::command]
pub async fn account_sign_out(app: AppHandle) -> Result<SyncInfo, AccountError> {
    app.state::<AccountSync>().gate.cancel();
    with_sync(app, |_, sync| {
        sync.sign_out();
        Ok(sync.info())
    })
    .await
}

/// One round. `forced`: "Jetzt abgleichen" or a change here (after "Stop", after
/// deleting); otherwise it runs only when due. While another round runs the answer
/// is the state at once (a forced one is then done by the running round afterwards).
/// The page also gets the state as the event `account-sync`.
#[tauri::command]
pub async fn account_sync(app: AppHandle, forced: bool) -> Result<SyncInfo, AccountError> {
    with_sync(app, move |app, sync| {
        let account = app.state::<AccountSync>();
        let begun = {
            // Held while beginning, so that "Start" either sees the round or comes first.
            let state = app.state::<AppState>();
            let session = state.session();
            account.gate.begin(session.is_some(), forced)
        };
        let ticket = match begun {
            Ok(ticket) => ticket,
            Err(Refused::WhileRunning) => return Err(AccountError::code("while_running")),
            Err(Refused::Busy) => return Ok(sync.info()),
        };
        let before = sync.info();
        let mut round = sync.round(forced, ticket.cancel_flag());
        while round.is_ok() && ticket.again() {
            round = sync.round(true, ticket.cancel_flag());
        }
        drop(ticket);
        let info = sync.info();
        // An unforced round that was not due changed nothing: no need to tell the page,
        // which reads the flight list again for each event while it is open.
        if forced || info != before {
            let _ = app.emit(EVENT, &info);
        }
        round.map_err(AccountError::from)
    })
    .await
}

/// The state of each flight of the list, by file name; empty without an account.
#[tauri::command]
pub async fn flight_sync_states(
    app: AppHandle,
) -> Result<HashMap<String, FlightSync>, AccountError> {
    with_sync(app, |_, sync| Ok(sync.flight_states()?)).await
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn refuses_while_running() {
        let gate = SyncGate::default();
        assert_eq!(gate.begin(true, true).err(), Some(Refused::WhileRunning));
        // Nothing was left behind: once stopped, a round may begin.
        assert!(gate.begin(false, false).is_ok());
    }

    #[test]
    fn start_cancels_a_round() {
        let gate = Arc::new(SyncGate::default());
        let (began, round_began) = std::sync::mpsc::channel();
        let round = std::thread::spawn({
            let gate = gate.clone();
            move || {
                let ticket = gate.begin(false, true).unwrap();
                began.send(()).unwrap();
                // Stands for a round that waits for the server.
                let waited = Instant::now();
                while !ticket.cancel_flag().load(Ordering::SeqCst) {
                    assert!(waited.elapsed() < Duration::from_secs(10), "not cancelled");
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        });
        round_began.recv().unwrap();

        let cancelled = Instant::now();
        gate.cancel();
        assert!(cancelled.elapsed() < Duration::from_millis(50));
        round.join().unwrap();
        // The round ended by itself and freed the gate.
        assert!(gate.begin(false, false).is_ok());
    }

    #[test]
    fn one_round_at_a_time() {
        let gate = SyncGate::default();
        let first = gate.begin(false, false).unwrap();
        assert_eq!(gate.begin(false, false).err(), Some(Refused::Busy));
        // A forced round asked for meanwhile is done by the running one, once.
        assert_eq!(gate.begin(false, true).err(), Some(Refused::Busy));
        assert!(first.again());
        assert!(!first.again());
        drop(first);
        let second = gate.begin(false, false).unwrap();
        // Cancelled: nothing is done again.
        assert_eq!(gate.begin(false, true).err(), Some(Refused::Busy));
        gate.cancel();
        assert!(!second.again());
        drop(second);
        assert!(gate.begin(false, false).is_ok());
    }

    #[test]
    fn errors_carry_no_secret() {
        let error = AccountError::from(SkySyncError::OtherServer {
            server: "http://198.51.100.7:8770/".into(),
        });
        let json = serde_json::to_string(&error).unwrap();
        assert_eq!(
            json,
            r#"{"code":"other_server","server":"http://198.51.100.7:8770/"}"#
        );
        let error = AccountError::from(SkySyncError::Sync(SyncError::TooManyAttempts {
            retry_after_s: 30,
        }));
        assert_eq!(
            serde_json::to_string(&error).unwrap(),
            r#"{"code":"too_many_attempts","retryAfterS":30}"#
        );
        assert_eq!(
            AccountError::from(SkySyncError::Sync(SyncError::WrongCredentials)).code,
            "wrong_credentials"
        );
    }

    #[test]
    fn the_sync_folder_is_not_the_documents_folder() {
        let app_data = Path::new("/var/mobile/App/Library/Application Support/app.sky");
        assert_eq!(sync_dir(app_data, false), app_data.join("sync"));
        assert_eq!(
            sync_dir(app_data, true),
            std::env::temp_dir().join("vario-smoke-test-sync")
        );
    }
}
