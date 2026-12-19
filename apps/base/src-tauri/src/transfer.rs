//! Pairing devices with Base, the list of paired devices, and the stand-ins
//! "phone" and "Sky" of the self-test. What the page may know of the pairing
//! key is only the QR code, and with `OUTDOOR_PAIR_CODE_COPY=1` the text for
//! "Code kopieren".

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use core_app::{
    App, AppError, AppListener, DeviceInfo, ImportMode, MediaInput, Pairing, Question, Receiver,
    RecordingStatus, SendControl, TourToSend, TransferEvent,
};
use core_share::qr_svg;
use core_storage::{MediaKind, MediaSource, Scope};
use core_track::Activity;
use core_transfer::flight_out::{FlightFile, FlightOutbox, FlightSendStatus};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::error::{CommandError, CommandResult};
use crate::share::{self, blocking};

/// Set to `1` to let the page copy the pairing code ("Code kopieren").
const COPY_ENV: &str = "OUTDOOR_PAIR_CODE_COPY";
/// Set to a tour package to run the pairing self-test (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_TRANSFER_ENV: &str = "OUTDOOR_SELFTEST_TRANSFER";
/// `prepare` or `verify`: runs the part of that self-test around a restart.
pub(crate) const SELFTEST_PHASE_ENV: &str = "OUTDOOR_SELFTEST_TRANSFER_PHASE";
/// How long a command waits for the receiver, which is made after the window.
const RECEIVER_WAIT: Duration = Duration::from_secs(10);

fn copy_enabled(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new("1"))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|now| i64::try_from(now.as_millis()).ok())
        .unwrap_or(0)
}

// --- the receiver -------------------------------------------------------------

/// Whether the page, showing the entries of `viewer`, hears of `event`. What
/// came for another account is not lost: its tours and questions are in the
/// database and show once that account is open.
pub fn shown(event: &TransferEvent, viewer: Scope) -> bool {
    let owner = match event {
        // Only say that a list changed; the lists follow the account.
        TransferEvent::Devices | TransferEvent::Questions => return true,
        TransferEvent::Received { owner, .. }
        | TransferEvent::FlightReceived { owner, .. }
        | TransferEvent::Failed { owner, .. } => *owner,
    };
    match viewer {
        Scope::Unowned => owner.is_none(),
        Scope::Owner(user) => owner == Some(user),
        Scope::Nobody => false,
    }
}

enum Slot {
    /// Not made yet: the window is built first.
    Pending,
    Ready(Arc<Receiver>),
    Failed(CommandError),
}

/// The receiving side of Base and what belongs to pairing. Without the
/// receiver Base only shares read-only.
pub struct Transfer {
    slot: Mutex<Slot>,
    made: Condvar,
    pairings: Pairings,
    phone: Phone,
    sky: Sky,
}

impl Transfer {
    pub fn new(phone_dir: PathBuf, sky_dir: PathBuf) -> Self {
        let keep_code = std::env::var_os(SELFTEST_TRANSFER_ENV).is_some();
        Self {
            slot: Mutex::new(Slot::Pending),
            made: Condvar::new(),
            pairings: Pairings::new(keep_code),
            phone: Phone::new(phone_dir),
            sky: Sky::new(sky_dir),
        }
    }

    /// Stores what making the receiver came to.
    pub fn set(&self, receiver: Result<Arc<Receiver>, AppError>) {
        *self.slot() = match receiver {
            Ok(receiver) => Slot::Ready(receiver),
            Err(e) => Slot::Failed(CommandError::from(e)),
        };
        self.made.notify_all();
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The receiver, waiting a little for it if it is not made yet.
    pub fn receiver(&self) -> CommandResult<Arc<Receiver>> {
        let (slot, _) = self
            .made
            .wait_timeout_while(self.slot(), RECEIVER_WAIT, |slot| {
                matches!(slot, Slot::Pending)
            })
            .unwrap_or_else(PoisonError::into_inner);
        match &*slot {
            Slot::Ready(receiver) => Ok(Arc::clone(receiver)),
            Slot::Failed(e) => Err(CommandError::unavailable(&e.message)),
            Slot::Pending => Err(CommandError::unavailable("not ready")),
        }
    }

    /// The receiver if there is one now; never waits.
    pub fn receiver_now(&self) -> Option<Arc<Receiver>> {
        match &*self.slot() {
            Slot::Ready(receiver) => Some(Arc::clone(receiver)),
            _ => None,
        }
    }

    /// Why there is no receiver, once that is known. The code is always
    /// `transfer_unavailable`, which the page has a text for; the cause is in
    /// the message.
    pub fn failure(&self) -> Option<CommandError> {
        match &*self.slot() {
            Slot::Failed(e) => Some(CommandError::unavailable(&e.message)),
            _ => None,
        }
    }

    /// Ends the sessions and the open code; for when the share stops.
    pub fn end_access(&self) {
        if let Some(receiver) = self.receiver_now() {
            receiver.end_sessions();
            self.pairings.close(&receiver, None);
        }
    }

    /// Closes the open code only; for when the address shown changes.
    pub fn close_code(&self) {
        if let Some(receiver) = self.receiver_now() {
            self.pairings.close(&receiver, None);
        }
    }
}

// --- the code that is shown ----------------------------------------------------

struct Current {
    serial: u64,
    /// The devices when the code was made; `None` if they could not be read.
    before: Option<Vec<Uuid>>,
}

#[derive(Default)]
struct PairState {
    serial: u64,
    current: Option<Current>,
    /// The latest code, for the self-test's "phone" only.
    last_code: Option<String>,
}

/// The code shown now. Every code gets a number, so that the cleanup of an
/// older request cannot close a newer code.
pub struct Pairings {
    state: Mutex<PairState>,
    keep_code: bool,
}

pub struct Started {
    pub serial: u64,
    pub pairing: Pairing,
}

/// The newest device in `now` that was not in `before`.
fn new_device<'a>(before: &[Uuid], now: &'a [DeviceInfo]) -> Option<&'a DeviceInfo> {
    now.iter().rev().find(|device| !before.contains(&device.id))
}

impl Pairings {
    pub fn new(keep_code: bool) -> Self {
        Self {
            state: Mutex::default(),
            keep_code,
        }
    }

    fn state(&self) -> MutexGuard<'_, PairState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes a code for `address`; an earlier one becomes invalid.
    pub fn start(
        &self,
        receiver: &Receiver,
        address: &str,
        now_ms: i64,
    ) -> Result<Started, AppError> {
        let mut state = self.state();
        // Before the code exists, so that a device paired with it is not in it.
        let before = receiver
            .devices()
            .ok()
            .map(|devices| devices.iter().map(|device| device.id).collect());
        let pairing = receiver.start_pairing(address, now_ms)?;
        state.serial += 1;
        let serial = state.serial;
        state.current = Some(Current { serial, before });
        if self.keep_code {
            state.last_code = Some(pairing.code.to_url());
        }
        Ok(Started { serial, pairing })
    }

    /// Closes the code `only`, or whatever is open without a number. Returns
    /// whether it closed one that was shown.
    pub fn close(&self, receiver: &Receiver, only: Option<u64>) -> bool {
        let mut state = self.state();
        let current = state.current.as_ref().map(|current| current.serial);
        if only.is_some() && only != current {
            return false;
        }
        receiver.close_pairing();
        state.current.take().is_some()
    }

    /// The name of the device that was paired since the code `serial` was made.
    pub fn added_device(&self, receiver: &Receiver, serial: u64) -> Option<String> {
        let state = self.state();
        let current = state.current.as_ref().filter(|c| c.serial == serial)?;
        let before = current.before.as_ref()?;
        let devices = receiver.devices().ok()?;
        new_device(before, &devices).map(|device| device.name.clone())
    }

    pub fn last_code(&self) -> Option<String> {
        self.state().last_code.clone()
    }
}

// --- commands ---------------------------------------------------------------------

/// What the page needs to show a code. Not `Debug`: `code` is a key.
#[derive(Serialize)]
pub struct PairingView {
    /// Tells this code from a newer one; the page closes by it.
    id: u64,
    qr_svg: String,
    expires_at_ms: i64,
    /// Only with `OUTDOOR_PAIR_CODE_COPY=1`.
    code: Option<String>,
}

/// Shows a code for the address that is shown for the share. Only while it runs.
#[tauri::command]
pub async fn transfer_pair_start(handle: AppHandle) -> CommandResult<PairingView> {
    blocking(handle, |handle| {
        let transfer = handle.state::<Transfer>();
        let receiver = transfer.receiver()?;
        let copy = copy_enabled(std::env::var_os(COPY_ENV).as_deref());
        // The share cannot stop between the check and the code.
        share::with_shown_url(handle, |url| {
            let started = transfer.pairings.start(&receiver, url, now_ms())?;
            let code = started.pairing.code.to_url();
            Ok(PairingView {
                id: started.serial,
                qr_svg: qr_svg(&code),
                expires_at_ms: started.pairing.expires_at_ms,
                code: copy.then_some(code),
            })
        })
    })
    .await
}

/// Closes the code `id`, or whatever is open without one.
#[tauri::command]
pub async fn transfer_pair_close(handle: AppHandle, id: Option<u64>) -> CommandResult<()> {
    blocking(handle, move |handle| {
        let transfer = handle.state::<Transfer>();
        // Nothing to close without a receiver.
        if let Some(receiver) = transfer.receiver_now() {
            transfer.pairings.close(&receiver, id);
        }
        Ok(())
    })
    .await
}

/// The name of the device paired with the code `id`, if there is one.
#[tauri::command]
pub async fn transfer_pair_check(handle: AppHandle, id: u64) -> CommandResult<Option<String>> {
    blocking(handle, move |handle| {
        let transfer = handle.state::<Transfer>();
        let receiver = transfer.receiver()?;
        Ok(transfer.pairings.added_device(&receiver, id))
    })
    .await
}

#[tauri::command]
pub async fn transfer_devices(handle: AppHandle) -> CommandResult<Vec<DeviceInfo>> {
    blocking(handle, |handle| {
        Ok(handle.state::<Transfer>().receiver()?.devices()?)
    })
    .await
}

#[tauri::command]
pub async fn transfer_device_remove(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking(handle, move |handle| {
        Ok(handle.state::<Transfer>().receiver()?.remove_device(id)?)
    })
    .await
}

/// The questions that wait for an answer; none if tours cannot be received.
#[tauri::command]
pub async fn transfer_questions(handle: AppHandle) -> CommandResult<Vec<Question>> {
    blocking(handle, |handle| {
        match handle.state::<Transfer>().receiver() {
            Ok(receiver) => Ok(receiver.questions()?),
            // The start of the page must not fail for it, nor every event after.
            Err(e) if e.code == "transfer_unavailable" => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    })
    .await
}

/// Stores the answer to a question; the import carries "yes" out afterwards.
#[tauri::command]
pub async fn transfer_answer(handle: AppHandle, upload_id: Uuid, yes: bool) -> CommandResult<()> {
    blocking(handle, move |handle| {
        let receiver = handle.state::<Transfer>().receiver()?;
        Ok(receiver.answer_question(upload_id, yes)?)
    })
    .await
}

// --- the "phone" of the self-test ----------------------------------------------------

struct PhoneListener;

impl AppListener for PhoneListener {
    fn on_position(&self, _: &core_location::Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &core_location::SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// A second app in a folder of its own, which sends like Trail.
struct Phone {
    dir: PathBuf,
    app: Mutex<Option<Arc<App>>>,
}

impl Phone {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            app: Mutex::new(None),
        }
    }

    /// Made on first use. The lock is not held afterwards, so that nothing
    /// that uses the network holds it.
    fn app(&self) -> CommandResult<Arc<App>> {
        let mut app = self.app.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(app) = app.as_ref() {
            return Ok(Arc::clone(app));
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| CommandError::io("phone", &e))?;
        let made = Arc::new(App::open(
            &self.dir.join("outdoor.sqlite"),
            Arc::new(PhoneListener),
        )?);
        made.set_transfer_retry_delays(vec![Duration::from_millis(100)]);
        *app = Some(Arc::clone(&made));
        Ok(made)
    }
}

// --- the "Sky" of the self-test ----------------------------------------------------

/// Sky's sender in a folder of its own, which sends flights like Sky.
struct Sky {
    dir: PathBuf,
    outbox: Mutex<Option<Arc<FlightOutbox>>>,
}

impl Sky {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            outbox: Mutex::new(None),
        }
    }

    /// Made on first use; only one may use the folder. The lock is not held
    /// afterwards, as for the "phone".
    fn outbox(&self) -> CommandResult<Arc<FlightOutbox>> {
        let mut outbox = self.outbox.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(outbox) = outbox.as_ref() {
            return Ok(Arc::clone(outbox));
        }
        std::fs::create_dir_all(self.dir.join("flights"))
            .map_err(|e| CommandError::io("sky", &e))?;
        let made = Arc::new(FlightOutbox::open(&self.dir));
        made.set_timing(
            vec![Duration::from_millis(100)],
            Duration::from_millis(200),
            core_transfer::client::PROOF_AGE,
        );
        *outbox = Some(Arc::clone(&made));
        Ok(made)
    }
}

/// The invented flight of the self-test: `fixtures/flights/sky.igc`, next to
/// the folder of the tour package.
fn sky_fixture() -> CommandResult<PathBuf> {
    std::env::var_os(SELFTEST_TRANSFER_ENV)
        .map(PathBuf::from)
        .and_then(|zip| Some(zip.parent()?.parent()?.join("flights/sky.igc")))
        .ok_or_else(|| CommandError::task(&"no flight"))
}

/// "Sky" pairs with the latest code, valid or not.
#[tauri::command]
pub async fn selftest_sky_pair(handle: AppHandle, name: String) -> CommandResult<()> {
    selftest_allowed()?;
    blocking(handle, move |handle| {
        let transfer = handle.state::<Transfer>();
        let code = transfer
            .pairings
            .last_code()
            .ok_or_else(|| CommandError::task(&"no code was made"))?;
        let outbox = transfer.sky.outbox()?;
        outbox
            .pair(&code, &name, &SendControl::new())
            .map_err(AppError::from)?;
        Ok(())
    })
    .await
}

#[derive(Serialize)]
pub struct SkySent {
    /// As Sky has it after sending.
    status: Option<FlightSendStatus>,
    /// The code of the error, if the sending failed.
    error: Option<String>,
}

/// "Sky" sends the invented flight. With `copy`, another file of the same
/// flight: Base asks whether it is the same flight.
#[tauri::command]
pub async fn selftest_sky_send(handle: AppHandle, copy: bool) -> CommandResult<SkySent> {
    selftest_allowed()?;
    let source = sky_fixture()?;
    blocking(handle, move |handle| {
        let sky = &handle.state::<Transfer>().sky;
        let outbox = sky.outbox()?;
        let mut igc = std::fs::read(&source).map_err(|e| CommandError::io("flight", &e))?;
        let name = if copy {
            // A comment, which changes the file but not the flight.
            igc.extend_from_slice(b"LXXXself-test copy\r\n");
            "sky-copy.igc"
        } else {
            "sky.igc"
        };
        let path = sky.dir.join("flights").join(name);
        std::fs::write(&path, &igc).map_err(|e| CommandError::io("flight", &e))?;
        let file = FlightFile {
            path,
            takeoff_detected: true,
            readable: true,
        };
        let summary = outbox
            .send(
                std::slice::from_ref(&file),
                false,
                None,
                &SendControl::new(),
                &mut |_| {},
            )
            .map_err(AppError::from)?;
        let sent = summary.flights.first();
        Ok(SkySent {
            status: sent.map(|flight| flight.status),
            error: sent
                .and_then(|flight| flight.error.clone())
                .or(summary.stopped),
        })
    })
    .await
}

/// The tour package of the pairing self-test, if it is asked for.
#[tauri::command]
pub fn selftest_transfer() -> Option<String> {
    std::env::var(SELFTEST_TRANSFER_ENV).ok()
}

/// Whether "Code kopieren" is to be shown, as the self-test expects it.
#[tauri::command]
pub fn selftest_pair_copy() -> CommandResult<bool> {
    selftest_allowed()?;
    Ok(copy_enabled(std::env::var_os(COPY_ENV).as_deref()))
}

/// The self-test commands do nothing unless it was asked for, and then only
/// with folders of its own (checked at start, and again here).
fn selftest_allowed() -> CommandResult<()> {
    if std::env::var_os(SELFTEST_TRANSFER_ENV).is_none() {
        return Err(CommandError::task(&format!(
            "{SELFTEST_TRANSFER_ENV} is not set"
        )));
    }
    crate::selftest::check().map_err(|reason| CommandError::task(&reason))
}

/// The "phone" pairs with the latest code, valid or not.
#[tauri::command]
pub async fn selftest_phone_pair(handle: AppHandle, name: String) -> CommandResult<()> {
    selftest_allowed()?;
    blocking(handle, move |handle| {
        let transfer = handle.state::<Transfer>();
        let code = transfer
            .pairings
            .last_code()
            .ok_or_else(|| CommandError::task(&"no code was made"))?;
        let phone = transfer.phone.app()?;
        phone.pair_with_base(&code, &name)?;
        Ok(())
    })
    .await
}

#[derive(Serialize)]
pub struct PhoneSent {
    tours: usize,
    /// The code of the first error, if the sending failed.
    error: Option<String>,
}

/// The "phone" takes in the tour package `zip` and sends all its tours.
#[tauri::command]
pub async fn selftest_phone_send(handle: AppHandle, zip: String) -> CommandResult<PhoneSent> {
    selftest_allowed()?;
    blocking(handle, move |handle| {
        let phone = handle.state::<Transfer>().phone.app()?;
        phone.import_tour(Path::new(&zip), ImportMode::Default)?;
        send_all(&phone)
    })
    .await
}

/// The "phone" sends all its tours again, with what changed in them.
#[tauri::command]
pub async fn selftest_phone_resend(handle: AppHandle) -> CommandResult<PhoneSent> {
    selftest_allowed()?;
    blocking(handle, |handle| {
        let phone = handle.state::<Transfer>().phone.app()?;
        send_all(&phone)
    })
    .await
}

fn send_all(phone: &App) -> CommandResult<PhoneSent> {
    let tours: Vec<TourToSend> = phone
        .tour_transfers()?
        .into_iter()
        .map(|tour| TourToSend {
            track_id: tour.track_id,
            utc_offset_min: 0,
        })
        .collect();
    let summary = phone.send_tours(&tours, false, &SendControl::new(), &mut |_| {})?;
    let error = summary
        .tours
        .iter()
        .find_map(|tour| tour.error.clone())
        .or(summary.stopped);
    Ok(PhoneSent {
        tours: summary.tours.len(),
        error,
    })
}

/// The "phone" makes a tour of its own for each name, which it does not send yet.
/// Returns their ids.
#[tauri::command]
pub async fn selftest_phone_new_tours(
    handle: AppHandle,
    names: Vec<String>,
) -> CommandResult<Vec<Uuid>> {
    selftest_allowed()?;
    blocking(handle, move |handle| {
        let phone = handle.state::<Transfer>().phone.app()?;
        let mut ids = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let lat = 47.0 + 0.01 * i as f64;
            let gpx = format!(
                r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>{name}</name><type>hike</type>
 <trkseg><trkpt lat="{lat}" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="{lat2}" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#,
                name = xml_escape(name),
                lat2 = lat + 0.001,
            );
            ids.extend(phone.import_gpx(&gpx, None)?.iter().map(|track| track.id));
        }
        Ok(ids)
    })
    .await
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The "phone" adds photos to a tour: `found` with their files, `lost` whose
/// file is gone again, which Base can only count.
#[tauri::command]
pub async fn selftest_phone_photos(
    handle: AppHandle,
    tour: Uuid,
    found: u32,
    lost: u32,
) -> CommandResult<()> {
    selftest_allowed()?;
    let source = std::env::var_os(SELFTEST_TRANSFER_ENV)
        .map(PathBuf::from)
        .and_then(|zip| zip.parent().map(|dir| dir.join("src/a.jpg")))
        .ok_or_else(|| CommandError::task(&"no picture"))?;
    blocking(handle, move |handle| {
        let phone = handle.state::<Transfer>().phone.app()?;
        let picture = std::fs::read(&source).map_err(|e| CommandError::io("picture", &e))?;
        for i in 0..found + lost {
            let name = format!("{}.jpg", Uuid::now_v7());
            let path = phone.media_dir().join(&name);
            std::fs::write(&path, &picture).map_err(|e| CommandError::io("photo", &e))?;
            phone.add_track_media(
                tour,
                Some(0),
                MediaInput {
                    kind: MediaKind::Photo,
                    source: MediaSource::Camera,
                    file: Some(format!("media/{name}")),
                    text: None,
                    time_ms: None,
                    lat: None,
                    lon: None,
                },
            )?;
            if i >= found {
                std::fs::remove_file(&path).map_err(|e| CommandError::io("photo", &e))?;
            }
        }
        Ok(())
    })
    .await
}

/// The "phone" changes the track of a tour: the first section that is no rest
/// gets the next activity in line.
#[tauri::command]
pub async fn selftest_phone_track(handle: AppHandle, tour: Uuid) -> CommandResult<()> {
    selftest_allowed()?;
    blocking(handle, move |handle| {
        let phone = handle.state::<Transfer>().phone.app()?;
        let detail = phone.track_detail(tour)?;
        let section = detail
            .sections
            .iter()
            .find(|section| section.reason != core_track::SegmentReason::Rest)
            .ok_or_else(|| CommandError::task(&"no section"))?;
        // The next one in line, so that each call makes another change.
        let all = Activity::TOURS;
        let at = all
            .iter()
            .position(|activity| *activity == section.activity);
        let next = all[at.map_or(0, |at| (at + 1) % all.len())];
        phone.set_section_activity(tour, section.index, next)?;
        Ok(())
    })
    .await
}

/// Takes the right to write from the folder of Base's media, or gives it back:
/// what is received then cannot be stored. Only for the self-test.
#[tauri::command]
pub async fn selftest_media_readonly(handle: AppHandle, on: bool) -> CommandResult<()> {
    selftest_allowed()?;
    blocking(handle, move |handle| {
        let dir = handle.state::<App>().media_dir();
        set_writable(&dir, !on).map_err(|e| CommandError::io("media", &e))
    })
    .await
}

#[cfg(unix)]
fn set_writable(dir: &Path, writable: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if writable { 0o755 } else { 0o555 };
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_writable(_: &Path, _: bool) -> std::io::Result<()> {
    Err(std::io::Error::other("not supported here"))
}

/// Which part of the self-test around a restart is asked for, if any.
#[tauri::command]
pub fn selftest_transfer_phase() -> Option<String> {
    std::env::var(SELFTEST_PHASE_ENV).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_app::{App, AppListener, DeviceInfo, ReceiverOptions, RecordingStatus};
    use std::sync::Arc;
    use uuid::Uuid;

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &core_location::Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &core_location::SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("base-transfer-{}", Uuid::now_v7()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn receiver(&self) -> (App, Arc<core_app::Receiver>) {
            let app = App::open(&self.0.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
            let options = ReceiverOptions {
                free_space: Arc::new(|_| Ok(u64::MAX)),
            };
            let receiver = app.receiver(options).unwrap();
            (app, receiver)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const ADDRESS: &str = "http://192.0.2.1:8765/";

    fn device(id: u128, name: &str) -> DeviceInfo {
        DeviceInfo {
            id: Uuid::from_u128(id),
            name: name.to_owned(),
            paired_at_ms: 0,
            last_sent_at_ms: None,
        }
    }

    #[test]
    fn only_a_device_added_since_the_code_counts() {
        let before = [Uuid::from_u128(1), Uuid::from_u128(2)];
        let same = [device(1, "a"), device(2, "b")];
        assert_eq!(new_device(&before, &same), None);
        // One that sent something meanwhile is still the same device.
        let mut sent = same.clone();
        sent[0].last_sent_at_ms = Some(5);
        assert_eq!(new_device(&before, &sent), None);
        // One that was removed meanwhile is no new one.
        assert_eq!(new_device(&before, &same[..1]), None);
        let added = [device(1, "a"), device(2, "b"), device(3, "c")];
        assert_eq!(
            new_device(&before, &added).map(|d| d.name.as_str()),
            Some("c")
        );
        assert_eq!(new_device(&[], &same).map(|d| d.name.as_str()), Some("b"));
    }

    #[test]
    fn an_older_request_cannot_close_a_newer_code() {
        let scratch = Scratch::new();
        let (_app, receiver) = scratch.receiver();
        let pairings = Pairings::new(false);
        let old = pairings.start(&receiver, ADDRESS, 1_000).unwrap();
        let new = pairings.start(&receiver, ADDRESS, 2_000).unwrap();
        assert!(new.serial > old.serial);
        assert!(receiver.active(3_000));
        // The cleanup of the old request: the new code stays.
        assert!(!pairings.close(&receiver, Some(old.serial)));
        assert!(receiver.active(3_000));
        assert!(pairings.close(&receiver, Some(new.serial)));
        assert!(!receiver.active(3_000));
        // Closing twice is harmless.
        assert!(!pairings.close(&receiver, Some(new.serial)));
    }

    #[test]
    fn closing_without_a_number_closes_whatever_is_open() {
        let scratch = Scratch::new();
        let (_app, receiver) = scratch.receiver();
        let pairings = Pairings::new(false);
        pairings.start(&receiver, ADDRESS, 1_000).unwrap();
        assert!(pairings.close(&receiver, None));
        assert!(!receiver.active(2_000));
        // A page that was loaded again closes a code it never knew about.
        receiver.start_pairing(ADDRESS, 1_000).unwrap();
        pairings.close(&receiver, None);
        assert!(!receiver.active(2_000));
    }

    #[test]
    fn the_code_is_kept_for_the_self_test_only() {
        let scratch = Scratch::new();
        let (_app, receiver) = scratch.receiver();
        let off = Pairings::new(false);
        off.start(&receiver, ADDRESS, 1_000).unwrap();
        assert_eq!(off.last_code(), None);
        let on = Pairings::new(true);
        on.start(&receiver, ADDRESS, 1_000).unwrap();
        let code = on.last_code().unwrap();
        assert!(code.starts_with("zerogrid://pair?"));
        // Still there after closing: the self-test tries the closed code.
        on.close(&receiver, None);
        assert_eq!(on.last_code(), Some(code));
    }

    #[test]
    fn no_device_is_new_right_after_the_code() {
        let scratch = Scratch::new();
        let (_app, receiver) = scratch.receiver();
        let pairings = Pairings::new(false);
        let started = pairings.start(&receiver, ADDRESS, 1_000).unwrap();
        assert_eq!(pairings.added_device(&receiver, started.serial), None);
        // Nothing for a number that is not the current one.
        assert_eq!(pairings.added_device(&receiver, started.serial + 1), None);
        assert_eq!(pairings.added_device(&receiver, 0), None);
    }

    #[test]
    fn ending_access_closes_the_code_and_waits_for_nothing() {
        let scratch = Scratch::new();
        let (_app, receiver) = scratch.receiver();
        let transfer = Transfer::new(scratch.0.join("phone"), scratch.0.join("sky"));
        transfer.set(Ok(Arc::clone(&receiver)));
        transfer
            .pairings
            .start(&receiver, ADDRESS, now_ms())
            .unwrap();
        assert!(receiver.active(now_ms()));
        transfer.end_access();
        assert!(!receiver.active(now_ms()));
        // Without a receiver there is nothing to end.
        let none = Transfer::new(scratch.0.join("phone"), scratch.0.join("sky"));
        none.end_access();
        assert!(none.receiver_now().is_none());
    }

    #[test]
    fn a_receiver_that_failed_is_unavailable_for_the_page() {
        let scratch = Scratch::new();
        let transfer = Transfer::new(scratch.0.join("phone"), scratch.0.join("sky"));
        assert!(transfer.failure().is_none());
        transfer.set(Err(core_app::AppError::RecordingActive));
        let failure = transfer.failure().expect("the failure is kept");
        assert_eq!(failure.code, "transfer_unavailable");
        let Err(unavailable) = transfer.receiver() else {
            panic!("there is no receiver");
        };
        assert_eq!(unavailable.code, "transfer_unavailable");
    }

    #[test]
    fn the_copy_variable_must_be_exactly_one() {
        assert!(copy_enabled(Some("1".as_ref())));
        for other in ["", "0", "true", "yes", "11", " 1", "1 "] {
            assert!(!copy_enabled(Some(other.as_ref())), "{other:?}");
        }
        assert!(!copy_enabled(None));
    }
}
