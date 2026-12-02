//! Pairing Sky with Base, sending its flights there and asking for the answers
//! to the questions they raised.
//!
//! A flight is sent in steps, like a tour of Trail but without a package:
//! take the result of an upload that is stored, compare, announce the file,
//! send its pieces, finish it and wait for the result of the import. Every
//! step begins with what is stored (see `store.rs`) and what Base says, so
//! sending can end anywhere and be begun again. Only an answer that Base
//! signed changes a status.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde::de::IgnoredAny;
use uuid::Uuid;

use super::store::{
    Entry, FlightFile, FlightOutbox, FlightSendStatus, PairedBase, Pairing, UploadRef,
};
use crate::client::{
    Client, DEFAULT_POLL, DEFAULT_RETRY_DELAYS, Failure, PROOF_AGE, Patience, Peer, SendControl,
    Stop, error_of, origin,
};
use crate::wire::{
    self, BeginUpload, CompareReply, CompareState, PairCode, PairRequest, Secret, UploadReply,
    UploadState,
};
use crate::{MAX_IGC_BYTES, TransferError, recording_id};

/// How often a flight is begun again, because Base forgot its upload or the
/// result of an older one says nothing about what it has now.
const ATTEMPTS: usize = 4;
/// How many pieces in a row may get Base no further.
const SETBACKS: usize = 3;
/// How long cancelling may take.
const CANCEL_TIME: Duration = Duration::from_secs(1);
/// How often a request is made again before Base counts as unreachable. On the
/// iPhone the first pairing failed once with nobody answering and worked right
/// after.
const FIRST_CONTACT_RETRIES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FlightPhase {
    /// Also while Sky asks what became of an earlier upload.
    Comparing,
    Uploading,
    /// Base checks the file and takes the flight in.
    Importing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlightProgress {
    pub file_name: String,
    /// Of the file, from 0.
    pub index: usize,
    pub total: usize,
    pub phase: FlightPhase,
    /// Confirmed by Base; 0, like `total_bytes`, except while uploading.
    pub done_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SentFlight {
    pub file_name: String,
    /// As [`FlightOutbox::statuses`] says now.
    pub status: FlightSendStatus,
    /// Why the sending of this file ended: the code of a [`TransferError`],
    /// `flight_file` (unreadable), `flight_too_large`, or the code of the
    /// error of the import in Base.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlightSummary {
    /// One for each file up to the one that ended the sending, in order. In a
    /// batch also those that were left as they are.
    pub flights: Vec<SentFlight>,
    /// Why the files after these were not begun: the code of an error,
    /// `paused` or `cancelled`.
    pub stopped: Option<String>,
}

// --- one at a time ----------------------------------------------------------------

/// What sending needs to keep in the outbox.
pub(crate) struct Sending {
    timing: Mutex<Timing>,
    busy: Mutex<Busy>,
    /// Whenever there is a turn or one refresh less.
    changed: Condvar,
}

#[derive(Clone)]
struct Timing {
    retry_delays: Vec<Duration>,
    poll: Duration,
    proof_age: Duration,
}

#[derive(Default)]
struct Busy {
    /// Something is sent or the pairing changes.
    turn: bool,
    /// Base is asked for answers, with what stops that.
    refresh: Option<Arc<SendControl>>,
}

impl Default for Sending {
    fn default() -> Self {
        Sending {
            timing: Mutex::new(Timing {
                retry_delays: DEFAULT_RETRY_DELAYS.to_vec(),
                poll: DEFAULT_POLL,
                proof_age: PROOF_AGE,
            }),
            busy: Mutex::default(),
            changed: Condvar::new(),
        }
    }
}

impl Sending {
    fn busy(&self) -> MutexGuard<'_, Busy> {
        lock(&self.busy)
    }

    /// Does not wait for a refresh, but stops it: its sessions could otherwise
    /// end those of a sending, as Base keeps only a few of a device.
    fn take_turn(&self) -> Result<Turn<'_>, TransferError> {
        let mut busy = self.busy();
        if busy.turn {
            return Err(TransferError::Busy);
        }
        busy.turn = true;
        if let Some(refresh) = &busy.refresh {
            refresh.pause();
        }
        self.changed.notify_all();
        Ok(Turn(self))
    }

    /// Waits for another refresh. `None` while someone has the turn.
    fn begin_refresh(&self) -> Option<Refresh<'_>> {
        let mut busy = self.busy();
        loop {
            if busy.turn {
                return None;
            }
            if busy.refresh.is_none() {
                let control = Arc::new(SendControl::new());
                busy.refresh = Some(Arc::clone(&control));
                return Some(Refresh {
                    sending: self,
                    control,
                });
            }
            busy = self
                .changed
                .wait(busy)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// The right to send or to change the pairing, given back when dropped.
struct Turn<'a>(&'a Sending);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.busy().turn = false;
    }
}

/// The right to ask Base for answers. Its control is paused as soon as
/// someone takes the turn.
struct Refresh<'a> {
    sending: &'a Sending,
    control: Arc<SendControl>,
}

impl Drop for Refresh<'_> {
    fn drop(&mut self) {
        self.sending.busy().refresh = None;
        self.sending.changed.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// --- the outbox -----------------------------------------------------------------

impl FlightOutbox {
    /// Pairs with the Base that shows `code`, the content of its QR code, and
    /// tells it `device_name`. Replaces an earlier pairing, but only once Base
    /// confirmed the new one. The status of the flights is kept for each Base.
    pub fn pair(
        &self,
        code: &str,
        device_name: &str,
        control: &SendControl,
    ) -> Result<PairedBase, TransferError> {
        let code = PairCode::parse(code)?;
        let _turn = self.sending.take_turn()?;
        let key = *code.key.as_bytes();
        let addresses = vec![code.address.clone()];
        let mut client = self.client(code.base_id, code.device_id, key, addresses)?;
        let request = PairRequest {
            name: device_name.to_owned(),
        };
        let paired: Result<IgnoredAny, Failure> =
            client.post(wire::PAIR_TARGET, &request, &Patience::new(control));
        match paired {
            Ok(_) => {
                let pairing = Pairing {
                    base_id: code.base_id,
                    device_id: code.device_id,
                    key,
                    address: code.address,
                    paired_at_ms: now_ms(),
                };
                self.set_pairing(Some(pairing))?;
                self.paired().ok_or(TransferError::Internal)
            }
            // Base does not know this code (any more).
            Err(Failure::Failed(TransferError::NotPaired)) => Err(TransferError::PairExpired),
            Err(failure) => Err(error_of_failure(failure)),
        }
    }

    /// Forgets the pairing, but not the status of the flights. Base still
    /// lists the device. Fails while something is being sent.
    pub fn unpair(&self) -> Result<(), TransferError> {
        let _turn = self.sending.take_turn()?;
        self.set_pairing(None)
    }

    /// Sends flights to the paired Base, one after the other, and returns
    /// when it is done or stopped. Use a thread that may take its time;
    /// `progress` is called on it. What was interrupted before goes on where
    /// it was. `map_source` is where Sky gets its maps; Base may be there.
    ///
    /// With `batch`, files that do not count for it (see
    /// [`FlightTransfer::in_batch`](super::FlightTransfer::in_batch)) are left
    /// as they are. An error of a single file is in its [`SentFlight`]; this
    /// only fails if nothing could be begun.
    pub fn send(
        &self,
        flights: &[FlightFile],
        batch: bool,
        map_source: Option<&str>,
        control: &SendControl,
        progress: &mut dyn FnMut(FlightProgress),
    ) -> Result<FlightSummary, TransferError> {
        let _turn = self.sending.take_turn()?;
        let pairing = self.pairing().ok_or(TransferError::NotPaired)?;
        let mut sender = Sender {
            outbox: self,
            base: pairing.base_id,
            client: self.client_of(&pairing, map_source)?,
            control,
            batch,
            progress,
            poll: lock(&self.sending.timing).poll,
            total: flights.len(),
            index: 0,
            file_name: String::new(),
            upload: None,
            announced: false,
            importing: false,
        };
        let mut summary = FlightSummary {
            flights: Vec::new(),
            stopped: None,
        };
        for (index, flight) in flights.iter().enumerate() {
            // Stopping concerns the file being sent, not the one after it.
            if index > 0
                && let Err(stop) = Patience::new(control).check()
            {
                summary.stopped = Some(stop_code(stop).to_owned());
                break;
            }
            sender.index = index;
            sender.file_name = file_name(&flight.path);
            let (recording, ended) = sender.send(flight);
            self.remember_address(&sender.client);
            let (error, stopped) = match ended {
                Ok(()) => (None, None),
                Err(End::Stopped(stop)) => (None, Some(stop_code(stop).to_owned())),
                Err(end) => {
                    let (code, stops) = end.code();
                    (Some(code.clone()), stops.then_some(code))
                }
            };
            let entry = recording.and_then(|id| self.entry(pairing.base_id, id));
            summary.flights.push(SentFlight {
                file_name: sender.file_name.clone(),
                status: entry.map(|entry| entry.status).unwrap_or_default(),
                error,
            });
            summary.stopped = stopped;
            if summary.stopped.is_some() {
                break;
            }
        }
        Ok(summary)
    }

    /// Asks Base what became of the flights that wait for its user (see
    /// [`FlightSendStatus::ConfirmInBase`]). Returns whether the status of
    /// any changed. Makes no request if none waits, or while something is
    /// sent or the pairing changes, also if that only begins meanwhile. What
    /// was stored until then still counts.
    pub fn refresh_waiting(
        &self,
        map_source: Option<&str>,
        control: &SendControl,
    ) -> Result<bool, TransferError> {
        let Some(refreshing) = self.sending.begin_refresh() else {
            return Ok(false);
        };
        let Some(pairing) = self.pairing() else {
            return Ok(false);
        };
        let base = pairing.base_id;
        let waiting: Vec<Uuid> = self
            .entries(base)
            .into_iter()
            .filter(|(_, entry)| entry.status == FlightSendStatus::ConfirmInBase)
            .map(|(recording, _)| recording)
            .collect();
        if waiting.is_empty() {
            return Ok(false);
        }
        let mut client = self.client_of(&pairing, map_source)?;
        let patience = Patience::new(&refreshing.control).also(control);
        let mut changed = false;
        let mut failed = None;
        for recording in waiting {
            let before = self.entry(base, recording);
            let refreshed = refresh(self, base, &mut client, recording, &patience);
            changed |= self.entry(base, recording) != before;
            if patience.check().is_err() {
                return Ok(changed);
            }
            match refreshed {
                Ok(()) => {}
                Err(End::Stopped(_)) => return Ok(changed),
                Err(end) => {
                    let error = end.error();
                    failed.get_or_insert(error);
                    if stops_batch(error) {
                        break;
                    }
                }
            }
        }
        self.remember_address(&client);
        match failed {
            Some(error) if !changed => Err(error),
            _ => Ok(changed),
        }
    }

    /// How long to wait before each further attempt, before asking again for
    /// the result of an import, and how old the last proof of Base may be
    /// when a request begins. For tests.
    #[doc(hidden)]
    pub fn set_timing(&self, retry_delays: Vec<Duration>, poll: Duration, proof_age: Duration) {
        *lock(&self.sending.timing) = Timing {
            retry_delays,
            poll,
            proof_age,
        };
    }

    fn client(
        &self,
        base_id: Uuid,
        device_id: Uuid,
        key: [u8; 32],
        addresses: Vec<String>,
    ) -> Result<Client, TransferError> {
        let peer = Peer {
            base_id,
            device_id,
            key: Secret::from(key),
            installation_id: self.installation_id()?,
            addresses,
        };
        let timing = lock(&self.sending.timing).clone();
        let mut client = Client::new(peer, timing.retry_delays, timing.proof_age);
        client.retry_first_contact(FIRST_CONTACT_RETRIES);
        Ok(client)
    }

    fn client_of(
        &self,
        pairing: &Pairing,
        map_source: Option<&str>,
    ) -> Result<Client, TransferError> {
        let mut addresses = vec![pairing.address.clone()];
        // Base also serves the maps, so it may have moved there.
        if let Some(maps) = map_source.and_then(origin)
            && maps.trim_end_matches('/') != pairing.address.trim_end_matches('/')
        {
            addresses.push(maps);
        }
        self.client(pairing.base_id, pairing.device_id, pairing.key, addresses)
    }

    /// If that fails, the next time finds Base the same way.
    fn remember_address(&self, client: &Client) {
        let Some(address) = client.proven_address() else {
            return;
        };
        if let Some(mut pairing) = self.pairing()
            && pairing.address != address
        {
            address.clone_into(&mut pairing.address);
            let _ = self.set_pairing(Some(pairing));
        }
    }
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| {
        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
    })
}

fn file_name(path: &Path) -> String {
    let name = path.file_name();
    name.map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn stop_code(stop: Stop) -> &'static str {
    match stop {
        Stop::Cancelled => "cancelled",
        Stop::Paused | Stop::TimedOut => "paused",
    }
}

/// Whether the next file would most likely fail for the same reason.
fn stops_batch(error: TransferError) -> bool {
    !matches!(error, TransferError::Rejected | TransferError::Internal)
}

/// Where nothing can be stopped or goes on after a refusal.
fn error_of_failure(failure: Failure) -> TransferError {
    match failure {
        Failure::Stopped(_) => TransferError::Interrupted,
        Failure::Refused(code) => error_of(&code),
        Failure::Failed(error) => error,
    }
}

/// Why the sending of a file ended without a result.
#[derive(Debug)]
enum End {
    Stopped(Stop),
    Failed(TransferError),
    /// Sky's own files could not be written.
    Local(TransferError),
    /// The import in Base failed with this code.
    ImportFailed(String),
    /// The file cannot be sent, for a reason with this code.
    File(&'static str),
}

impl End {
    /// The code to report, and whether it ends the sending.
    fn code(self) -> (String, bool) {
        match self {
            End::Stopped(stop) => (stop_code(stop).to_owned(), true),
            End::Failed(error) => (error.code().to_owned(), stops_batch(error)),
            End::Local(error) => (error.code().to_owned(), true),
            End::ImportFailed(code) => {
                let stops = stops_batch(error_of(&code));
                (code, stops)
            }
            End::File(code) => (code.to_owned(), false),
        }
    }

    fn error(self) -> TransferError {
        match self {
            End::Stopped(_) => TransferError::Interrupted,
            End::Failed(error) | End::Local(error) => error,
            End::ImportFailed(code) => error_of(&code),
            End::File(_) => TransferError::Internal,
        }
    }
}

impl From<TransferError> for End {
    fn from(error: TransferError) -> Self {
        End::Failed(error)
    }
}

impl From<Failure> for End {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Stopped(stop) => End::Stopped(stop),
            failure => End::Failed(error_of_failure(failure)),
        }
    }
}

// --- single requests --------------------------------------------------------------

fn upload_target(id: Uuid) -> String {
    format!("{}uploads/{id}", wire::PATH_PREFIX)
}

/// Asks or tells Base something about an upload. Its answer must be about
/// this upload.
fn about_upload(
    client: &mut Client,
    method: &'static str,
    id: Uuid,
    rest: &str,
    body: Vec<u8>,
    patience: &Patience,
) -> Result<UploadState, Failure> {
    let target = format!("{}{rest}", upload_target(id));
    let reply: UploadReply = client.request(method, &target, body, patience)?;
    if reply.id != id {
        return Err(Failure::Failed(TransferError::Internal));
    }
    Ok(reply.state)
}

/// The state of an upload, `None` if Base does not know it (any more).
fn state_of(
    client: &mut Client,
    id: Uuid,
    patience: &Patience,
) -> Result<Option<UploadState>, Failure> {
    match about_upload(client, "GET", id, "", Vec::new(), patience) {
        Ok(state) => Ok(Some(state)),
        Err(e) if e.is_refusal("not_found") => Ok(None),
        Err(e) => Err(e),
    }
}

fn change(
    outbox: &FlightOutbox,
    base: Uuid,
    recording: Uuid,
    change: impl FnOnce(&mut Entry),
) -> Result<(), End> {
    outbox
        .change_entry(base, recording, change)
        .map_err(End::Local)
}

/// Asks Base what it has of the recording and stores that.
fn compare(
    outbox: &FlightOutbox,
    base: Uuid,
    client: &mut Client,
    recording: Uuid,
    patience: &Patience,
) -> Result<CompareState, End> {
    let target = wire::flight_target(recording);
    let reply: Result<CompareReply, Failure> = client.request("GET", &target, Vec::new(), patience);
    let state = match reply {
        Ok(reply) => reply.state,
        // It does not know flights.
        Err(e) if e.is_refusal("not_found") => return Err(TransferError::BaseOutdated.into()),
        Err(e) => return Err(e.into()),
    };
    change(outbox, base, recording, |entry| {
        entry.status = match state {
            CompareState::Complete => FlightSendStatus::Sent,
            CompareState::Deleted => FlightSendStatus::DeletedInBase,
            // What was sent does not hold any more, for example because Base
            // has an older state of its data again.
            CompareState::New | CompareState::Updates => FlightSendStatus::NotSent,
        };
    })?;
    Ok(state)
}

/// Stores the result of an upload, if it is still the one of the recording.
fn apply(
    outbox: &FlightOutbox,
    base: Uuid,
    recording: Uuid,
    upload: Uuid,
    state: &UploadState,
) -> Result<(), End> {
    change(outbox, base, recording, |entry| {
        if entry
            .upload
            .as_ref()
            .is_none_or(|stored| stored.id != upload)
        {
            return;
        }
        match state {
            UploadState::Done { .. } => {
                entry.status = FlightSendStatus::Sent;
                entry.upload = None;
            }
            // The upload is kept to ask for the answer.
            UploadState::Waiting { .. } => entry.status = FlightSendStatus::ConfirmInBase,
            UploadState::DeletedInBase => {
                entry.status = FlightSendStatus::DeletedInBase;
                entry.upload = None;
            }
            UploadState::Superseded | UploadState::Failed { .. } => entry.upload = None,
            UploadState::Receiving { .. } | UploadState::Importing => {}
        }
    })
}

/// Drops an upload that Base does not have (any more).
fn forget(outbox: &FlightOutbox, base: Uuid, recording: Uuid, upload: Uuid) -> Result<(), End> {
    change(outbox, base, recording, |entry| {
        if entry
            .upload
            .as_ref()
            .is_some_and(|stored| stored.id == upload)
        {
            entry.upload = None;
        }
    })
}

/// Takes in what became of a flight that waits, without sending it.
fn refresh(
    outbox: &FlightOutbox,
    base: Uuid,
    client: &mut Client,
    recording: Uuid,
    patience: &Patience,
) -> Result<(), End> {
    let entry = outbox.entry(base, recording).unwrap_or_default();
    if let Some(upload) = entry.upload {
        match state_of(client, upload.id, patience)? {
            Some(
                UploadState::Receiving { .. }
                | UploadState::Importing
                | UploadState::Waiting { .. },
            ) => return Ok(()),
            Some(state @ (UploadState::Done { .. } | UploadState::DeletedInBase)) => {
                return apply(outbox, base, recording, upload.id, &state);
            }
            Some(state) => apply(outbox, base, recording, upload.id, &state)?,
            None => forget(outbox, base, recording, upload.id)?,
        }
    }
    // Base can still say what it has now.
    compare(outbox, base, client, recording, patience).map(|_| ())
}

fn begin_upload(
    client: &mut Client,
    file: &Loaded,
    name: &str,
    patience: &Patience,
) -> Result<UploadReply, Failure> {
    let begin = BeginUpload {
        kind: wire::KIND_FLIGHT.to_owned(),
        item_id: file.recording,
        size: file.size(),
        sha256: file.sha256,
        name: Some(name.to_owned()),
    };
    let target = format!("{}uploads", wire::PATH_PREFIX);
    client.post(&target, &begin, patience)
}

// --- sending ------------------------------------------------------------------------

/// A file as it was read.
struct Loaded {
    bytes: Vec<u8>,
    sha256: [u8; 32],
    recording: Uuid,
}

impl Loaded {
    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }
}

/// The content of a file, or the code of why it cannot be sent.
fn load(flight: &FlightFile) -> Result<Loaded, &'static str> {
    if !flight.readable {
        return Err("flight_file");
    }
    let mut bytes = Vec::new();
    File::open(&flight.path)
        .and_then(|file| file.take(MAX_IGC_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "flight_file")?;
    if bytes.len() as u64 > MAX_IGC_BYTES {
        return Err("flight_too_large");
    }
    let sha256 = wire::sha256(&bytes);
    Ok(Loaded {
        recording: recording_id(&sha256),
        sha256,
        bytes,
    })
}

/// How a step ended that did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// The flight has its status.
    Done,
    /// It is to be begun again with what is stored now.
    Again,
}

/// What a result means for the upload that was just sent.
fn ended(result: Option<UploadState>) -> Result<Next, End> {
    match result {
        Some(UploadState::Failed { code }) => Err(End::ImportFailed(code)),
        // Base has something newer, which a compare tells about.
        Some(UploadState::Superseded) | None => Ok(Next::Again),
        Some(_) => Ok(Next::Done),
    }
}

struct Sender<'a> {
    outbox: &'a FlightOutbox,
    base: Uuid,
    client: Client,
    control: &'a SendControl,
    batch: bool,
    progress: &'a mut dyn FnMut(FlightProgress),
    poll: Duration,
    total: usize,

    // About the file being sent.
    index: usize,
    file_name: String,
    /// What has to be deleted in Base if the sending is cancelled.
    upload: Option<Uuid>,
    /// Base may have begun an upload whose id is not known yet.
    announced: bool,
    /// Base said that it imports the upload, so it cannot be cancelled.
    importing: bool,
}

impl Sender<'_> {
    fn check(&self) -> Result<(), End> {
        Patience::new(self.control).check().map_err(End::Stopped)
    }

    fn tell(&mut self, phase: FlightPhase, done_bytes: u64, total_bytes: u64) {
        (self.progress)(FlightProgress {
            file_name: self.file_name.clone(),
            index: self.index,
            total: self.total,
            phase,
            done_bytes,
            total_bytes,
        });
    }

    fn status(&self, recording: Uuid) -> FlightSendStatus {
        let entry = self.outbox.entry(self.base, recording);
        entry.map(|entry| entry.status).unwrap_or_default()
    }

    /// The recording of the file, if it could be read, and how its sending
    /// ended.
    fn send(&mut self, flight: &FlightFile) -> (Option<Uuid>, Result<(), End>) {
        self.upload = None;
        self.announced = false;
        self.importing = false;
        let file = match load(flight) {
            Ok(file) => file,
            Err(_) if self.batch => return (None, Ok(())),
            Err(code) => return (None, Err(End::File(code))),
        };
        let recording = file.recording;
        let in_batch =
            flight.takeoff_detected && self.status(recording) == FlightSendStatus::NotSent;
        if self.batch && !in_batch {
            return (Some(recording), Ok(()));
        }
        let mut sent = self.begin(&file);
        // `cancel` also counts if `pause` was noticed or something failed
        // first.
        let cancelled = matches!(self.check(), Err(End::Stopped(Stop::Cancelled)));
        if sent.is_err() && cancelled && !self.importing {
            sent = self.cancel(&file);
        }
        (Some(recording), sent)
    }

    fn begin(&mut self, file: &Loaded) -> Result<(), End> {
        for _ in 0..ATTEMPTS {
            self.importing = false;
            self.check()?;
            if self.attempt(file)? == Next::Done {
                return Ok(());
            }
        }
        Err(TransferError::Interrupted.into())
    }

    fn attempt(&mut self, file: &Loaded) -> Result<Next, End> {
        let entry = self.outbox.entry(self.base, file.recording);
        if let Some(upload) = entry.and_then(|entry| entry.upload) {
            return self.resume(file, &upload);
        }
        if self.compare(file.recording)? == Next::Done {
            return Ok(Next::Done);
        }
        self.announce(file)
    }

    /// Goes on with an upload that Base began.
    fn resume(&mut self, file: &Loaded, upload: &UploadRef) -> Result<Next, End> {
        self.upload = Some(upload.id);
        self.tell(FlightPhase::Comparing, 0, 0);
        self.check()?;
        let patience = Patience::new(self.control);
        let Some(state) = state_of(&mut self.client, upload.id, &patience)? else {
            return self.forget(file.recording, upload.id);
        };
        if !matches!(state, UploadState::Receiving { .. }) {
            return ended(self.result(file.recording, upload.id, state)?);
        }
        // Only the same content has the same recording, but Base would
        // refuse anything else in the end.
        if upload.size != file.size() || upload.sha256 != file.sha256 {
            self.abandon();
            return self.forget(file.recording, upload.id);
        }
        // Finishing it might ask about a deleted flight, which a batch never
        // does.
        if self.batch && self.compare(file.recording)? == Next::Done {
            // Base would still count its size.
            self.abandon();
            self.forget(file.recording, upload.id)?;
            return Ok(Next::Done);
        }
        self.upload(file, upload.id, state)
    }

    fn forget(&mut self, recording: Uuid, upload: Uuid) -> Result<Next, End> {
        forget(self.outbox, self.base, recording, upload)?;
        self.upload = None;
        Ok(Next::Again)
    }

    /// Compares what the file has with what Base has. `Again` means that
    /// there is something to send.
    fn compare(&mut self, recording: Uuid) -> Result<Next, End> {
        self.tell(FlightPhase::Comparing, 0, 0);
        self.check()?;
        let patience = Patience::new(self.control);
        let state = compare(
            self.outbox,
            self.base,
            &mut self.client,
            recording,
            &patience,
        )?;
        Ok(match state {
            CompareState::Complete => Next::Done,
            CompareState::Deleted if self.batch => Next::Done,
            _ => Next::Again,
        })
    }

    /// Has Base begin the upload, and sends it.
    fn announce(&mut self, file: &Loaded) -> Result<Next, End> {
        self.check()?;
        self.announced = true;
        let patience = Patience::new(self.control);
        let reply = begin_upload(&mut self.client, file, &self.file_name, &patience)?;
        self.upload = Some(reply.id);
        self.announced = false;
        if !matches!(
            reply.state,
            UploadState::Receiving { .. } | UploadState::Importing
        ) {
            return Err(TransferError::Internal.into());
        }
        // Stored before the first piece.
        let upload = UploadRef {
            id: reply.id,
            size: file.size(),
            sha256: file.sha256,
        };
        change(self.outbox, self.base, file.recording, |entry| {
            entry.upload = Some(upload);
        })?;
        if reply.state == UploadState::Importing {
            return ended(self.result(file.recording, reply.id, reply.state)?);
        }
        self.upload(file, reply.id, reply.state)
    }

    /// Sends the pieces that Base does not have, and waits for the result.
    fn upload(&mut self, file: &Loaded, upload: Uuid, mut state: UploadState) -> Result<Next, End> {
        let size = file.size();
        let mut furthest = 0;
        let mut setbacks = 0;
        loop {
            let UploadState::Receiving { offset } = state else {
                return Err(TransferError::Internal.into());
            };
            if offset > size {
                return Err(TransferError::Internal.into());
            }
            self.check()?;
            self.tell(FlightPhase::Uploading, offset, size);
            self.check()?;

            let finishes = offset == size;
            let patience = Patience::new(self.control);
            let reply = if finishes {
                let body = Vec::new();
                about_upload(&mut self.client, "POST", upload, "/finish", body, &patience)
            } else {
                let end = offset + wire::MAX_CHUNK.min(size - offset);
                let range = usize::try_from(offset).ok().zip(usize::try_from(end).ok());
                let range = range.ok_or(TransferError::Internal)?;
                let piece = file.bytes[range.0..range.1].to_vec();
                let rest = format!("?offset={offset}");
                about_upload(&mut self.client, "PUT", upload, &rest, piece, &patience)
            };
            state = match reply {
                Ok(state) => state,
                Err(e) if e.is_refusal("not_found") => {
                    return self.forget(file.recording, upload);
                }
                Err(e) => {
                    if e.is_refusal("bad_request") {
                        // It would be refused again and again.
                        let _ = self.delete(upload, &patience);
                        self.forget(file.recording, upload)?;
                    }
                    return Err(e.into());
                }
            };
            match state {
                UploadState::Receiving { offset: next } => {
                    if next > furthest {
                        furthest = next;
                        setbacks = 0;
                    }
                    if next <= offset {
                        setbacks += 1;
                    }
                    if setbacks > SETBACKS {
                        return Err(TransferError::Interrupted.into());
                    }
                }
                // Before all of it is there, nothing can have come of it.
                _ if !finishes => return Err(TransferError::Internal.into()),
                state => return ended(self.result(file.recording, upload, state)?),
            }
        }
    }

    /// Waits for the result of an upload that is complete, and stores it.
    /// `cancel` does not end that. `None` if Base forgot the upload.
    fn result(
        &mut self,
        recording: Uuid,
        upload: Uuid,
        mut state: UploadState,
    ) -> Result<Option<UploadState>, End> {
        self.importing = true;
        let patience = Patience::despite_cancel(self.control);
        while state == UploadState::Importing {
            self.tell(FlightPhase::Importing, 0, 0);
            patience.sleep(self.poll).map_err(End::Stopped)?;
            let Some(next) = state_of(&mut self.client, upload, &patience)? else {
                self.forget(recording, upload)?;
                return Ok(None);
            };
            state = next;
        }
        if matches!(state, UploadState::Receiving { .. }) {
            return Err(TransferError::Interrupted.into());
        }
        apply(self.outbox, self.base, recording, upload, &state)?;
        self.upload = None;
        Ok(Some(state))
    }

    // --- stopping -----------------------------------------------------------------

    fn delete(&mut self, upload: Uuid, patience: &Patience) -> Result<(), Failure> {
        let target = upload_target(upload);
        let deleted = self
            .client
            .request::<IgnoredAny>("DELETE", &target, Vec::new(), patience);
        deleted.map(|_| ())
    }

    /// Deletes the upload of the file. If Base cannot be reached, what it has
    /// ends there by itself. If it already imports the upload, waits for the
    /// result instead.
    fn cancel(&mut self, file: &Loaded) -> Result<(), End> {
        let patience = Patience::limited(self.control, CANCEL_TIME);
        if self.upload.is_none() {
            let entry = self.outbox.entry(self.base, file.recording);
            self.upload = entry.and_then(|entry| entry.upload).map(|upload| upload.id);
        }
        if self.upload.is_none() && self.announced {
            // Announcing the same again gives the same upload.
            let reply = begin_upload(&mut self.client, file, &self.file_name, &patience);
            self.upload = reply.ok().map(|reply| reply.id);
        }
        if let Some(upload) = self.upload
            && let Err(e) = self.delete(upload, &patience)
            && e.is_refusal("not_cancellable")
            && let result @ Some(_) = self.result(file.recording, upload, UploadState::Importing)?
        {
            return ended(result).map(|_| ());
        }
        change(self.outbox, self.base, file.recording, |entry| {
            entry.upload = None;
        })?;
        self.upload = None;
        Err(End::Stopped(Stop::Cancelled))
    }

    /// Deletes an upload that is not needed any more, if Base can be reached.
    fn abandon(&mut self) {
        if let Some(upload) = self.upload.take() {
            let patience = Patience::limited(self.control, CANCEL_TIME);
            let _ = self.delete(upload, &patience);
        }
    }
}
