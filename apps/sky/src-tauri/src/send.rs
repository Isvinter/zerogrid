//! Pairing with ZeroGrid Base and sending flights to it.
//!
//! The pairing and the status of the flights are kept by
//! [`FlightOutbox`](core_transfer::flight_out::FlightOutbox) in a folder of their own,
//! `transfer` in the app's data folder: not in the Documents folder, which the Files app
//! shows, and out of the backup on iOS, since it holds the key.
//!
//! The flight goes first: flights are sent only while the vario is stopped, and "Start"
//! or the app going to the background pauses a running send at once, without waiting
//! for it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_transfer::TransferError;
use core_transfer::client::SendControl;
use core_transfer::flight_out::{
    FlightFile, FlightOutbox, FlightSummary, FlightTransfer, PairedBase,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_vario_sensors::{QrScan, VarioSensorsExt};
use vario_engine::flights;

use crate::{AppState, flights_dir, share, smoke, transfer_log};

/// The event with the progress of sending, and at the end `{ "summary": … }`.
const EVENT: &str = "flight-send";

const WHILE_RUNNING: &str = "Senden geht nur, wenn Sky gestoppt ist.";
const ALREADY_SENDING: &str = "Es wird schon gesendet.";
const PAIR_CODE_FOR_MAPS: &str = "Das ist ein Kopplungscode. Bitte „Mit Base koppeln“ nutzen.";
const MAP_CODE_FOR_PAIRING: &str =
    "Das ist kein Kopplungscode. Base zeigt ihn unter „Gerät koppeln“.";
const NO_FOLDER: &str = "Kein Ordner für das Senden.";
const ACCOUNT_CODE_FOR_OTHERS: &str =
    "Das ist ein Code für ein Konto. Bitte unter „Konto“ scannen.";
const NOT_AN_ACCOUNT_CODE: &str = "Das ist kein Code für ein Konto.";
const NOT_A_ZEROGRID_CODE: &str = "Das ist kein Code von ZeroGrid.";
const PAIR_CODE_PREFIX: &str = "zerogrid://pair?";
/// An invitation and a code of "Gerät hinzufügen" (`core_sync::link`).
const ACCOUNT_CODE_PREFIXES: [&str; 2] = ["zerogrid://invite?", "zerogrid://login?"];

// --- the lock ----------------------------------------------------------------------

/// Lets at most one send run, never while the vario runs, and stops what talks to
/// Base when the vario starts.
#[derive(Default)]
pub struct SendGate {
    state: Mutex<GateState>,
}

#[derive(Default)]
struct GateState {
    /// The running send.
    sending: Option<Arc<SendControl>>,
    /// Pairing and asking Base about waiting flights; may run beside each other.
    side: Vec<Arc<SendControl>>,
}

impl SendGate {
    /// Begins a send. `running`: whether the vario runs; check it under the lock of
    /// the session, so that `start` cannot slip in between (see `start`).
    pub fn begin(&self, running: bool) -> Result<Arc<SendControl>, &'static str> {
        if running {
            return Err(WHILE_RUNNING);
        }
        let mut state = self.state();
        if state.sending.is_some() {
            return Err(ALREADY_SENDING);
        }
        let control = Arc::new(SendControl::new());
        state.sending = Some(control.clone());
        Ok(control)
    }

    /// The send has ended.
    pub fn end(&self) {
        self.state().sending = None;
    }

    /// Pauses whatever talks to Base and returns at once; the send ends cleanly on
    /// its own thread and goes on with the next tap. For "Start", and when the app goes
    /// to the background.
    pub fn pause_for_start(&self) {
        let state = self.state();
        for control in state.sending.iter().chain(&state.side) {
            control.pause();
        }
    }

    /// Cancels the running send, if any.
    pub fn cancel(&self) {
        if let Some(control) = &self.state().sending {
            control.cancel();
        }
    }

    /// A control for pairing or asking Base, paused like a send; it is forgotten when
    /// the returned guard is dropped.
    fn side_task(&self) -> SideTask<'_> {
        let control = Arc::new(SendControl::new());
        self.state().side.push(control.clone());
        SideTask {
            gate: self,
            control,
        }
    }

    fn state(&self) -> MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// See [`SendGate::side_task`].
struct SideTask<'a> {
    gate: &'a SendGate,
    control: Arc<SendControl>,
}

impl SideTask<'_> {
    fn control(&self) -> &SendControl {
        &self.control
    }
}

impl Drop for SideTask<'_> {
    fn drop(&mut self) {
        self.gate
            .state()
            .side
            .retain(|control| !Arc::ptr_eq(control, &self.control));
    }
}

// --- state ---------------------------------------------------------------------------

/// Managed by Tauri. There must be only one outbox for the folder: opening one
/// deletes what a write left behind, also that of a running one.
pub struct Transfer {
    outbox: Option<Arc<FlightOutbox>>,
    dir: Option<PathBuf>,
    pub gate: SendGate,
}

impl Transfer {
    /// Opens the outbox in the transfer folder and starts the log beside it; call
    /// once, when the app starts.
    pub fn open(app: &AppHandle) -> Transfer {
        let data = app.path().app_data_dir().ok();
        let dir = data
            .as_deref()
            .map(|data| transfer_dir(data, smoke::enabled()));
        if let Some(parent) = dir.as_deref().and_then(Path::parent) {
            transfer_log::start(parent);
        }
        Transfer {
            outbox: dir.as_deref().map(|dir| Arc::new(FlightOutbox::open(dir))),
            dir,
            gate: SendGate::default(),
        }
    }

    fn outbox(&self) -> Result<Arc<FlightOutbox>, String> {
        self.outbox.clone().ok_or_else(|| NO_FOLDER.to_owned())
    }
}

/// Where pairing and status are kept: `transfer` in the app's data folder on every
/// platform (on iOS "Application Support", not "Documents"). The smoke test keeps its
/// own, like its flights.
fn transfer_dir(app_data_dir: &Path, smoke_test: bool) -> PathBuf {
    if smoke_test {
        std::env::temp_dir().join("vario-smoke-test-transfer")
    } else {
        app_data_dir.join("transfer")
    }
}

/// Creates a folder that holds a key or an access (`transfer`, `sync`) and keeps it out
/// of the device's backup (on iOS; elsewhere only the folder is created). Waits for the
/// main thread on iOS, so never call it there. A failure is only logged: it is tried
/// again at the next start and at the next pairing or sign-in.
pub(crate) fn keep_out_of_backup(app: &AppHandle, dir: Option<&Path>) {
    let Some(dir) = dir else { return };
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    if let Err(error) = std::fs::create_dir_all(dir) {
        eprintln!("could not create the {name} folder: {error}");
        return;
    }
    if let Err(error) = app.vario_sensors().exclude_from_backup(dir) {
        eprintln!("could not keep the {name} folder out of the backup: {error}");
    }
}

/// At every start, off the main thread: keeps the transfer and the sync folder out of
/// the backup, also when they were not at pairing or sign-in (a failed call, or a
/// pairing of an older build).
pub fn keep_out_of_backup_on_start(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("transfer-backup".to_owned())
        .spawn(move || {
            keep_out_of_backup(&app, app.state::<Transfer>().dir.as_deref());
            keep_out_of_backup(&app, app.state::<crate::sync::AccountSync>().dir());
        });
    if let Err(error) = spawned {
        eprintln!("could not start keeping the transfer folder out of the backup: {error}");
    }
}

// --- codes ---------------------------------------------------------------------------

/// What a scanned QR code is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeKind {
    /// Pairing with Base, `zerogrid://pair?…`.
    Pair,
    /// Signing in to an account, `zerogrid://invite?…` or `zerogrid://login?…`.
    Account,
    /// Anything else: the address of the share of the maps.
    Map,
}

pub fn code_kind(text: &str) -> CodeKind {
    let text = text.trim();
    if text.starts_with(PAIR_CODE_PREFIX) {
        CodeKind::Pair
    } else if ACCOUNT_CODE_PREFIXES
        .iter()
        .any(|prefix| text.starts_with(prefix))
    {
        CodeKind::Account
    } else {
        CodeKind::Map
    }
}

/// `scan` if it found a code of the kind `wanted`, was cancelled or failed; otherwise
/// a hint for the user instead of the code.
pub fn only(scan: QrScan, wanted: CodeKind) -> QrScan {
    match &scan.address {
        Some(code) if code_kind(code) != wanted => QrScan {
            address: None,
            message: Some(
                match (wanted, code_kind(code)) {
                    (CodeKind::Account, _) => NOT_AN_ACCOUNT_CODE,
                    (_, CodeKind::Account) => ACCOUNT_CODE_FOR_OTHERS,
                    (CodeKind::Map, _) => PAIR_CODE_FOR_MAPS,
                    (CodeKind::Pair, _) => MAP_CODE_FOR_PAIRING,
                }
                .to_owned(),
            ),
        },
        _ => scan,
    }
}

/// A scanned code, sorted by what it is for, so that every scanner of the app takes
/// every code of ZeroGrid and the page passes it on to where it belongs.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ScannedCode {
    /// "pair", "account" or "map"; `None` when cancelled, failed or foreign.
    pub kind: Option<&'static str>,
    /// The code as scanned, without surrounding blanks.
    pub code: Option<String>,
    /// Why there is no code, in words for the user; `None` when cancelled.
    pub message: Option<String>,
}

pub fn scanned(scan: QrScan) -> ScannedCode {
    let Some(text) = scan.address else {
        return ScannedCode {
            kind: None,
            code: None,
            message: scan.message,
        };
    };
    let text = text.trim();
    let kind = match code_kind(text) {
        CodeKind::Pair => Some("pair"),
        CodeKind::Account => Some("account"),
        CodeKind::Map => share::scanned_source(text).map(|_| "map"),
    };
    match kind {
        Some(kind) => ScannedCode {
            kind: Some(kind),
            code: Some(text.to_owned()),
            message: None,
        },
        None => ScannedCode {
            kind: None,
            code: None,
            message: Some(NOT_A_ZEROGRID_CODE.to_owned()),
        },
    }
}

/// Scans any code of ZeroGrid: the pairing code of Base, a code for an account, or
/// the plain address of the share.
#[tauri::command]
pub async fn scan_code(app: AppHandle) -> Result<ScannedCode, String> {
    let scan = blocking(move || app.vario_sensors().scan_qr()).await?;
    Ok(scanned(scan))
}

// --- flights -------------------------------------------------------------------------

fn flight_file(dir: &Path, entry: &flights::FlightEntry) -> FlightFile {
    FlightFile {
        path: dir.join(&entry.file_name),
        takeoff_detected: entry.takeoff_detected,
        readable: entry.summary.is_some(),
    }
}

/// The flights the flight list shows; hidden session files are not among them.
fn listed_flights(dir: &Path) -> Result<Vec<FlightFile>, String> {
    let entries = flights::list(dir).map_err(|error| error.to_string())?;
    Ok(entries
        .iter()
        .map(|entry| flight_file(dir, entry))
        .collect())
}

/// The flights with these names, in this order. Only names the flight list shows are
/// taken; anything else (a session file, a path) refuses them all.
fn chosen_flights(dir: &Path, names: &[String]) -> Result<Vec<FlightFile>, String> {
    let entries = flights::list(dir).map_err(|error| error.to_string())?;
    names
        .iter()
        .map(|name| {
            entries
                .iter()
                .find(|entry| &entry.file_name == name)
                .map(|entry| flight_file(dir, entry))
                .ok_or_else(|| format!("Diesen Flug gibt es nicht: {name}"))
        })
        .collect()
}

fn map_source(app: &AppHandle) -> Option<String> {
    Some(share::load_source(app)).filter(|source| !source.is_empty())
}

/// The UI shows a text for each code.
fn error_code(error: TransferError) -> String {
    error.code().to_owned()
}

/// Runs `work` on a thread meant for blocking work: hashing files and talking to Base
/// take a while.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

// --- commands ------------------------------------------------------------------------

#[tauri::command]
pub fn paired_base(transfer: State<'_, Transfer>) -> Option<PairedBase> {
    transfer.outbox.as_ref()?.paired()
}

/// Scans the pairing code that Base shows; other codes are refused with a hint.
#[tauri::command]
pub async fn scan_pair_code(app: AppHandle) -> Result<QrScan, String> {
    let scan = blocking(move || app.vario_sensors().scan_qr()).await?;
    Ok(only(scan, CodeKind::Pair))
}

/// Pairs with the Base whose code this is. Sky tells it "<device name> (Sky)".
#[tauri::command]
pub async fn pair_base(app: AppHandle, code: String) -> Result<PairedBase, String> {
    blocking(move || {
        let transfer = app.state::<Transfer>();
        let outbox = transfer.outbox()?;
        let device = app
            .vario_sensors()
            .device_name()
            .unwrap_or_else(|_| "Gerät".to_owned());
        // Before the key is written, and again after: the folder holds the key now.
        keep_out_of_backup(&app, transfer.dir.as_deref());
        let paired = {
            let task = transfer.gate.side_task();
            outbox.pair(&code, &format!("{device} (Sky)"), task.control())
        };
        keep_out_of_backup(&app, transfer.dir.as_deref());
        match &paired {
            Ok(base) => {
                transfer_log::write(&format!("paired with {}", base.address));
                // One code for both: the maps come from the same Base. Only now, so
                // that a code Base refused changes nothing; the pairing stands even
                // if the address could not be written.
                if let Err(error) = share::save_source(&app, &base.address) {
                    transfer_log::write(&format!("address of Base not saved: {error}"));
                }
            }
            Err(error) => transfer_log::write(&format!("pairing failed: {}", error.code())),
        }
        paired.map_err(error_code)
    })
    .await
}

/// Forgets the pairing; refused while sending. `async`: writing the file waits for the
/// disk, which the main thread should not.
#[tauri::command]
pub async fn unpair_base(transfer: State<'_, Transfer>) -> Result<(), String> {
    transfer.outbox()?.unpair().map_err(error_code)
}

/// Every flight of the flight list with its status at the paired Base.
#[tauri::command]
pub async fn flight_transfers(app: AppHandle) -> Result<Vec<FlightTransfer>, String> {
    blocking(move || {
        let outbox = app.state::<Transfer>().outbox()?;
        let dir = flights_dir(&app).ok_or("no flights folder")?;
        Ok(outbox.statuses(&listed_flights(&dir)?))
    })
    .await
}

/// What ends the event stream of a send.
#[derive(Clone, Serialize)]
struct SendEnd {
    summary: FlightSummary,
}

/// Begins sending these flights and returns at once; progress and the summary come
/// as `flight-send` events. With `batch`, flights that do not count for "send new
/// ones" are left as they are.
#[tauri::command]
pub async fn send_flights(
    app: AppHandle,
    file_names: Vec<String>,
    batch: bool,
) -> Result<(), String> {
    let transfer = app.state::<Transfer>();
    let outbox = transfer.outbox()?;
    let dir = flights_dir(&app).ok_or("no flights folder")?;
    let flights = chosen_flights(&dir, &file_names)?;
    let control = {
        // Held while beginning, so that "Start" either sees the send or comes first.
        let state = app.state::<AppState>();
        let session = state.session();
        transfer.gate.begin(session.is_some())?
    };
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("flight-send".to_owned())
        .spawn(move || {
            let app = worker;
            // Ends the send and tells the page also if sending panics.
            let mut ending = SendEnding::new(&app.state::<Transfer>().inner().gate, |summary| {
                let _ = app.emit(EVENT, SendEnd { summary });
            });
            let source = map_source(&app);
            let sent = outbox.send(
                &flights,
                batch,
                source.as_deref(),
                &control,
                &mut |progress| {
                    let _ = app.emit(EVENT, progress);
                },
            );
            let summary = sent.unwrap_or_else(|error| FlightSummary {
                flights: Vec::new(),
                stopped: Some(error_code(error)),
            });
            log_summary(&summary);
            ending.summary = Some(summary);
        });
    if let Err(error) = spawned {
        transfer.gate.end();
        return Err(error.to_string());
    }
    Ok(())
}

/// One line for each flight that failed, and one for the end.
fn log_summary(summary: &FlightSummary) {
    for flight in &summary.flights {
        if let Some(error) = &flight.error {
            transfer_log::write(&format!("{}: {error}", flight.file_name));
        }
    }
    let stopped = summary.stopped.as_deref().unwrap_or("done");
    let count = summary.flights.len();
    transfer_log::write(&format!("send ended after {count} flights: {stopped}"));
}

/// Ends a send when dropped: frees the gate, then hands the summary on, so that the
/// page unlocks. Without a summary (the send panicked) it hands on one that stopped
/// with `transfer_internal`.
struct SendEnding<'a, F: FnMut(FlightSummary)> {
    gate: &'a SendGate,
    tell: F,
    summary: Option<FlightSummary>,
}

impl<'a, F: FnMut(FlightSummary)> SendEnding<'a, F> {
    fn new(gate: &'a SendGate, tell: F) -> Self {
        SendEnding {
            gate,
            tell,
            summary: None,
        }
    }
}

impl<F: FnMut(FlightSummary)> Drop for SendEnding<'_, F> {
    fn drop(&mut self) {
        // Free before telling the page, which may send again right away.
        self.gate.end();
        let summary = self.summary.take().unwrap_or_else(|| FlightSummary {
            flights: Vec::new(),
            stopped: Some(error_code(TransferError::Internal)),
        });
        (self.tell)(summary);
    }
}

#[tauri::command]
pub fn cancel_send(transfer: State<'_, Transfer>) {
    transfer.gate.cancel();
}

/// Asks Base about flights that wait for its user. Only while the vario is stopped;
/// returns whether a status changed.
#[tauri::command]
pub async fn refresh_flight_transfers(app: AppHandle) -> Result<bool, String> {
    blocking(move || {
        let transfer = app.state::<Transfer>();
        let outbox = transfer.outbox()?;
        let task = {
            let state = app.state::<AppState>();
            let session = state.session();
            if session.is_some() {
                return Ok(false);
            }
            transfer.gate.side_task()
        };
        outbox
            .refresh_waiting(map_source(&app).as_deref(), task.control())
            .map_err(|error| {
                transfer_log::write(&format!("asking Base failed: {}", error.code()));
                error_code(error)
            })
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use core_transfer::client::{Patience, Stop};

    use super::*;

    #[test]
    fn scanned_sorts_the_three_kinds() {
        let scan = |text: &str| {
            scanned(QrScan {
                address: Some(text.to_owned()),
                message: None,
            })
        };
        let pair = "zerogrid://pair?v=1&a=http://192.0.2.1:8765/&b=x&d=y&k=z";
        let login =
            "zerogrid://login?v=1&server=http%3A%2F%2F192.0.2.1%3A8770%2F&code=ABCDEFGHJKLM";
        let invite = "zerogrid://invite?v=1&code=ABCDEFGHJKLM";
        let address = "http://192.0.2.1:8765/";
        for (text, kind) in [
            (pair, "pair"),
            (login, "account"),
            (invite, "account"),
            (address, "map"),
        ] {
            let found = scan(text);
            assert_eq!(found.kind, Some(kind), "{text}");
            assert_eq!(found.code.as_deref(), Some(text));
            assert_eq!(found.message, None);
        }
        // Surrounding blanks do not count.
        assert_eq!(scan(&format!(" {pair}\n")).code.as_deref(), Some(pair));
    }

    #[test]
    fn scanned_refuses_foreign_codes() {
        for text in [
            "WIFI:S:x;;",
            "",
            "https://",
            "192.0.2.1:8765",
            "http://a b/",
        ] {
            let found = scanned(QrScan {
                address: Some(text.to_owned()),
                message: None,
            });
            assert_eq!(found.kind, None, "{text}");
            assert_eq!(found.code, None, "{text}");
            assert_eq!(
                found.message.as_deref(),
                Some("Das ist kein Code von ZeroGrid."),
                "{text}"
            );
        }
    }

    #[test]
    fn scanned_passes_cancel_and_failure_through() {
        assert_eq!(
            scanned(QrScan::default()),
            ScannedCode {
                kind: None,
                code: None,
                message: None
            }
        );
        let failed = scanned(QrScan {
            address: None,
            message: Some("Keine Kamera.".to_owned()),
        });
        assert_eq!(failed.kind, None);
        assert_eq!(failed.message.as_deref(), Some("Keine Kamera."));
    }

    #[test]
    fn gate_refuses_while_running() {
        let gate = SendGate::default();
        assert_eq!(
            gate.begin(true).err(),
            Some("Senden geht nur, wenn Sky gestoppt ist.")
        );
        // Nothing was left behind: once stopped, sending may begin.
        assert!(gate.begin(false).is_ok());
    }

    #[test]
    fn gate_refuses_a_second_send() {
        let gate = SendGate::default();
        let _first = gate.begin(false).unwrap();
        assert!(gate.begin(false).is_err());
        gate.end();
        assert!(gate.begin(false).is_ok());
    }

    #[test]
    fn start_pauses_without_waiting() {
        let gate = SendGate::default();
        let control = gate.begin(false).unwrap();
        let sending = std::thread::spawn({
            let control = control.clone();
            // Stands for a send that waits for Base.
            move || Patience::new(&control).sleep(Duration::from_secs(10))
        });

        let began = Instant::now();
        gate.pause_for_start();
        assert!(began.elapsed() < Duration::from_millis(50));
        assert_eq!(Patience::new(&control).check(), Err(Stop::Paused));
        assert_eq!(sending.join().unwrap(), Err(Stop::Paused));
    }

    #[test]
    fn start_also_pauses_refreshing_and_pairing() {
        let gate = SendGate::default();
        let side = gate.side_task();
        gate.pause_for_start();
        assert_eq!(Patience::new(side.control()).check(), Err(Stop::Paused));
        // A side task does not keep sending from beginning.
        assert!(gate.begin(false).is_ok());
    }

    #[test]
    fn a_send_ends_and_tells_the_page_also_when_it_panics() {
        let gate = SendGate::default();
        let told = Mutex::new(Vec::new());
        let _control = gate.begin(false).unwrap();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ending = SendEnding::new(&gate, |summary| told.lock().unwrap().push(summary));
            panic!("a bug while sending");
        }));
        assert!(panicked.is_err());
        // The gate is free again, and the page got a summary that unlocks it.
        assert!(gate.begin(false).is_ok());
        gate.end();
        let told = told.into_inner().unwrap();
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].stopped.as_deref(), Some("transfer_internal"));

        // A send that ends normally hands on its own summary.
        let told = Mutex::new(Vec::new());
        let _control = gate.begin(false).unwrap();
        {
            let mut ending = SendEnding::new(&gate, |summary| told.lock().unwrap().push(summary));
            ending.summary = Some(FlightSummary {
                flights: Vec::new(),
                stopped: Some("paused".to_owned()),
            });
        }
        assert!(gate.begin(false).is_ok());
        assert_eq!(
            told.into_inner().unwrap()[0].stopped.as_deref(),
            Some("paused")
        );
    }

    #[test]
    fn pair_codes_and_map_codes_are_told_apart() {
        let pair = "zerogrid://pair?v=1&a=http://192.0.2.1:8765/&b=x&d=y&k=z";
        assert_eq!(code_kind(pair), CodeKind::Pair);
        assert_eq!(code_kind(&format!("  {pair}\n")), CodeKind::Pair);
        assert_eq!(code_kind("http://192.0.2.1:8765/"), CodeKind::Map);
        assert_eq!(code_kind("https://maps.example/"), CodeKind::Map);

        let scanned = |address: &str| QrScan {
            address: Some(address.to_owned()),
            message: None,
        };
        // Each scan button refuses the other kind with a hint.
        let refused = only(scanned(pair), CodeKind::Map);
        assert_eq!(refused.address, None);
        assert_eq!(
            refused.message.as_deref(),
            Some("Das ist ein Kopplungscode. Bitte „Mit Base koppeln“ nutzen.")
        );
        let refused = only(scanned("http://192.0.2.1:8765/"), CodeKind::Pair);
        assert_eq!(refused.address, None);
        assert!(refused.message.is_some());
        // Its own kind, a cancel and a camera problem pass unchanged.
        assert_eq!(only(scanned(pair), CodeKind::Pair), scanned(pair));
        assert_eq!(only(QrScan::default(), CodeKind::Pair), QrScan::default());
        let problem = QrScan {
            address: None,
            message: Some("Kein Zugriff".to_owned()),
        };
        assert_eq!(only(problem.clone(), CodeKind::Map), problem);
    }

    #[test]
    fn account_codes_go_only_to_the_account() {
        let invite = "zerogrid://invite?v=1&code=ABCDEFGHJKLM";
        let login =
            "zerogrid://login?v=1&server=http%3A%2F%2F192.0.2.1%3A8770%2F&code=ABCDEFGHJKLM";
        assert_eq!(code_kind(invite), CodeKind::Account);
        assert_eq!(code_kind(&format!(" {login}\n")), CodeKind::Account);
        let scanned = |address: &str| QrScan {
            address: Some(address.to_owned()),
            message: None,
        };
        assert_eq!(only(scanned(invite), CodeKind::Account), scanned(invite));
        assert_eq!(only(scanned(login), CodeKind::Account), scanned(login));
        for wanted in [CodeKind::Map, CodeKind::Pair] {
            let refused = only(scanned(invite), wanted);
            assert_eq!(refused.address, None);
            assert_eq!(
                refused.message.as_deref(),
                Some("Das ist ein Code für ein Konto. Bitte unter „Konto“ scannen.")
            );
        }
        let pair = "zerogrid://pair?v=1&a=http://192.0.2.1:8765/&b=x&d=y&k=z";
        for other in [pair, "http://192.0.2.1:8765/"] {
            let refused = only(scanned(other), CodeKind::Account);
            assert_eq!(refused.address, None);
            assert_eq!(
                refused.message.as_deref(),
                Some("Das ist kein Code für ein Konto.")
            );
        }
    }

    #[test]
    fn the_transfer_folder_is_not_the_documents_folder() {
        let app_data = Path::new("/var/mobile/App/Library/Application Support/app.sky");
        let documents = Path::new("/var/mobile/App/Documents");
        let dir = transfer_dir(app_data, false);
        assert_eq!(dir, app_data.join("transfer"));
        assert!(!dir.starts_with(documents));
        assert_eq!(
            transfer_dir(app_data, true),
            std::env::temp_dir().join("vario-smoke-test-transfer")
        );
    }

    #[test]
    fn hidden_and_unknown_names_are_refused() {
        let dir = std::env::temp_dir().join(format!("vario-send-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("2026-11-29-a.igc"), "not a flight").unwrap();
        std::fs::write(dir.join(".session-2026-11-30.igc"), "a session").unwrap();
        std::fs::write(dir.parent().unwrap().join("x.igc"), "elsewhere").ok();

        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let chosen = chosen_flights(&dir, &names(&["2026-11-29-a.igc"])).unwrap();
        assert_eq!(chosen.len(), 1);
        assert_eq!(chosen[0].path, dir.join("2026-11-29-a.igc"));
        assert!(!chosen[0].readable);

        for bad in [".session-2026-11-30.igc", "../x.igc", "missing.igc"] {
            assert!(
                chosen_flights(&dir, &names(&["2026-11-29-a.igc", bad])).is_err(),
                "{bad}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
