//! Pairing with Base, sending tours to it and asking for its answers.
//!
//! A tour is sent in steps: take the result of an upload that is already
//! stored, ask whether one that waits was answered, compare, write the
//! package, announce it, send its pieces, finish it and wait for the result of
//! the import. Every step begins with what is stored (see `outbox.rs`) and
//! what Base says, so sending can end anywhere and be begun again. Only an
//! answer that Base signed changes a status, see `Entry::apply` and
//! `Sender::compare`.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use core_storage::{PairedBaseRow, TrackState};
use serde::de::IgnoredAny;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::outbox::{
    Completed, Outbox, OutboxError, PairedBase, Refresh, SendStatus, TourTransfer, Turn, Upload,
    paired_base, statuses,
};
use crate::app::{no_flight, now_ms};
use crate::package::{TourContent, io_error};
use crate::transfer::package_marks;
use crate::{App, AppError, TourMarks, TransferError};
use core_transfer::client::{
    Client, Failure, PROOF_AGE, Patience, Peer, SendControl, Stop, error_of, origin,
};
use core_transfer::client::{DEFAULT_POLL, DEFAULT_RETRY_DELAYS};
use core_transfer::wire::{
    self, BeginUpload, CompareReply, CompareState, PairCode, PairRequest, Secret, UploadReply,
    UploadState,
};

/// How often a tour is begun again, because Base forgot its upload or the
/// result of an older one says nothing about what it has now.
const ATTEMPTS: usize = 4;
/// How many pieces in a row may get Base no further.
const SETBACKS: usize = 3;
/// How long cancelling may take.
const CANCEL_TIME: Duration = Duration::from_secs(1);

/// A tour for [`App::send_tours`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourToSend {
    pub track_id: Uuid,
    /// See [`App::export_tour`].
    pub utc_offset_min: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendPhase {
    /// Also while Trail asks what became of an earlier upload.
    Comparing,
    Packing,
    Uploading,
    /// Base checks the package and takes the tour over.
    Importing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendProgress {
    pub track_id: Uuid,
    /// Of the tour, from 0.
    pub index: usize,
    pub total: usize,
    pub phase: SendPhase,
    /// Confirmed by Base; 0, like `total_bytes`, except while uploading.
    pub done_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendSummary {
    /// Without the tours that were not begun or were deleted meanwhile, and
    /// without the tour whose status could not be read, which ended the
    /// sending (see `stopped`).
    pub tours: Vec<SentTour>,
    /// Why the tours after these were not begun: the code of an error
    /// (also that of a status that could not be read), `paused` or
    /// `cancelled`.
    pub stopped: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentTour {
    pub track_id: Uuid,
    /// As in [`TourTransfer`], like `missing`.
    pub status: SendStatus,
    pub missing: u32,
    /// The code of the error that ended the sending of this tour.
    pub error: Option<String>,
}

/// What sending needs to keep in the app.
pub(crate) struct Sending {
    retry_delays: Mutex<Vec<Duration>>,
    poll_interval: Mutex<Duration>,
    proof_age: Mutex<Duration>,
}

impl Default for Sending {
    fn default() -> Self {
        Sending {
            retry_delays: Mutex::new(DEFAULT_RETRY_DELAYS.to_vec()),
            poll_interval: Mutex::new(DEFAULT_POLL),
            proof_age: Mutex::new(PROOF_AGE),
        }
    }
}

// --- the app --------------------------------------------------------------------

impl App {
    /// Pairs with the Base that shows `code`, the content of its QR code, and
    /// tells it the name of this device. Replaces an earlier pairing, but only
    /// once Base confirmed the new one; then the address in the code also becomes
    /// the source of the catalog. The status of the tours is kept for
    /// each Base.
    pub fn pair_with_base(&self, code: &str, device_name: &str) -> Result<PairedBase, AppError> {
        let code = PairCode::parse(code)?;
        let _turn = Turn::take(&self.shared)?;
        let mut client = self.client(
            code.base_id,
            code.device_id,
            *code.key.as_bytes(),
            vec![code.address.clone()],
        )?;
        let request = PairRequest {
            name: device_name.to_owned(),
        };
        let control = SendControl::new();
        let paired: Result<Map<String, Value>, Failure> =
            client.post(wire::PAIR_TARGET, &request, &Patience::new(&control));
        match paired {
            Ok(_) => {
                let base = self.shared.store_pairing(&code)?;
                // One code for both: maps and routes come from the same Base. Only
                // now, so that a code Base refused changes nothing. The pairing
                // stands even if the address could not be written.
                let _ = self.set_catalog_source(&code.address);
                Ok(base)
            }
            // Base does not know this code (any more).
            Err(Failure::Failed(TransferError::NotPaired)) => {
                Err(TransferError::PairExpired.into())
            }
            Err(failure) => Err(failure.into()),
        }
    }

    pub fn paired_base(&self) -> Result<Option<PairedBase>, AppError> {
        Ok(self.shared.inner().storage.paired_base()?.map(paired_base))
    }

    /// Forgets the pairing and what is half sent, but not the status of the
    /// tours. Base still lists the device. Fails while something is being
    /// sent.
    pub fn unpair_base(&self) -> Result<(), AppError> {
        let _turn = Turn::take(&self.shared)?;
        self.shared.replace_pairing(None)
    }

    /// The status of every finished tour; empty without a pairing.
    pub fn tour_transfers(&self) -> Result<Vec<TourTransfer>, AppError> {
        let tours = self.list_tracks()?;
        let ids: Vec<Uuid> = tours.iter().map(|track| track.id).collect();
        statuses(&self.shared, &ids)
    }

    /// Sends tours to the paired Base, one after the other, and returns when
    /// it is done or stopped. Use a thread that may take its time; `progress`
    /// is called on it. What was interrupted before goes on where it was.
    ///
    /// With `batch`, tours that do not count for it (see
    /// [`TourTransfer::in_batch`]) are left as they are. An error of a single
    /// tour is in its [`SentTour`]; this only fails if nothing could be begun,
    /// or if a status cannot be read before any tour has a result. Once one
    /// has, a status that cannot be read ends the sending instead, and
    /// `stopped` is the code of that error. The tour it concerns is then not
    /// in the summary, so reload [`App::tour_transfers`].
    pub fn send_tours(
        &self,
        tours: &[TourToSend],
        batch: bool,
        control: &SendControl,
        progress: &mut dyn FnMut(SendProgress),
    ) -> Result<SendSummary, AppError> {
        let _turn = Turn::take(&self.shared)?;
        let base = self.shared.inner().storage.paired_base()?;
        let base = base.ok_or(TransferError::NotPaired)?;
        let mut sender = Sender {
            app: self,
            outbox: Outbox::new(&self.shared, &base),
            client: self.client_of(&base)?,
            control,
            batch,
            progress,
            total: tours.len(),
            index: 0,
            poll_interval: *lock(&self.shared.sending.poll_interval),
            upload: None,
            announced: false,
            importing: false,
        };
        let mut summary = SendSummary {
            tours: Vec::new(),
            stopped: None,
        };
        for (index, tour) in tours.iter().enumerate() {
            // Stopping concerns the tour being sent, not the one after it.
            if index > 0
                && let Err(End::Stopped(stop)) = sender.check()
            {
                summary.stopped = Some(stop_code(stop).to_owned());
                break;
            }
            sender.index = index;
            let ended = sender.send(tour);
            remember_address(&sender.client, &sender.outbox);
            let (error, stopped) = match ended {
                Ok(()) => (None, None),
                Err(End::Gone) => continue,
                Err(End::Stopped(stop)) => (None, Some(stop_code(stop))),
                Err(End::Failed(e)) => (Some(e.code()), stops_batch(&e).then_some(e.code())),
            };
            summary.stopped = stopped.map(str::to_owned);
            match sender.outbox.status(tour.track_id) {
                Ok(now) => summary.tours.push(SentTour {
                    track_id: tour.track_id,
                    status: now.status,
                    missing: now.missing,
                    error: error.map(str::to_owned),
                }),
                Err(OutboxError::Gone) => {}
                // What was sent before stays reported; only a call without
                // any result of its own fails.
                Err(OutboxError::Failed(e)) if summary.tours.is_empty() => return Err(e),
                Err(OutboxError::Failed(e)) => {
                    summary.stopped = Some(e.code().to_owned());
                }
            }
            if summary.stopped.is_some() {
                break;
            }
        }
        Ok(summary)
    }

    /// Asks Base what became of the tours that wait for its user. Returns
    /// whether the status of any changed. Makes no request if none waits, or
    /// while this process sends tours or changes the pairing in the same
    /// folder, also if that only begins meanwhile. What was stored until then
    /// still counts.
    pub fn refresh_waiting(&self) -> Result<bool, AppError> {
        let Some(refreshing) = Refresh::begin(&self.shared) else {
            return Ok(false);
        };
        let Some(base) = self.shared.inner().storage.paired_base()? else {
            return Ok(false);
        };
        let outbox = Outbox::new(&self.shared, &base);
        let waiting = outbox.waiting()?;
        if waiting.is_empty() {
            return Ok(false);
        }
        let mut client = self.client_of(&base)?;
        // Also ends a request that is under way.
        let patience = Patience::new(refreshing.control());
        let mut changed = false;
        let mut failed = None;
        for tour in waiting {
            let Ok(before) = outbox.status(tour) else {
                continue;
            };
            let refreshed = refresh(&mut client, &outbox, tour, &patience);
            changed |= outbox.status(tour).is_ok_and(|after| after != before);
            if patience.check().is_err() {
                return Ok(changed);
            }
            if let Err(End::Failed(e)) = refreshed {
                let stops = stops_batch(&e);
                failed.get_or_insert(e);
                if stops {
                    break;
                }
            }
        }
        remember_address(&client, &outbox);
        match failed {
            Some(e) if !changed => Err(e),
            _ => Ok(changed),
        }
    }

    /// Where the packages are that are being sent. The folder is created; it
    /// need not be backed up.
    pub fn outbox_dir(&self) -> PathBuf {
        let dir = self.shared.outbox_dir();
        // If that fails, so does writing a package, which then says why.
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// How long to wait before each further attempt, for tests.
    #[doc(hidden)]
    pub fn set_transfer_retry_delays(&self, delays: Vec<Duration>) {
        *lock(&self.shared.sending.retry_delays) = delays;
    }

    /// How long to wait before asking again for the result of an import, for
    /// tests.
    #[doc(hidden)]
    pub fn set_transfer_poll_interval(&self, interval: Duration) {
        *lock(&self.shared.sending.poll_interval) = interval;
    }

    /// How old the last proof of Base may be when a request begins, for tests.
    #[doc(hidden)]
    pub fn set_transfer_proof_age(&self, age: Duration) {
        *lock(&self.shared.sending.proof_age) = age;
    }

    fn client_of(&self, base: &PairedBaseRow) -> Result<Client, AppError> {
        let mut addresses = vec![base.address.clone()];
        // Base also serves the maps, so it may have moved there.
        if let Some(maps) = origin(&self.catalog_source()?)
            && maps.trim_end_matches('/') != base.address.trim_end_matches('/')
        {
            addresses.push(maps);
        }
        self.client(base.base_id, base.device_id, base.key, addresses)
    }

    fn client(
        &self,
        base_id: Uuid,
        device_id: Uuid,
        key: [u8; 32],
        addresses: Vec<String>,
    ) -> Result<Client, AppError> {
        let peer = Peer {
            base_id,
            device_id,
            key: Secret::from(key),
            installation_id: self.shared.installation_id()?,
            addresses,
        };
        let delays = lock(&self.shared.sending.retry_delays).clone();
        let proof_age = *lock(&self.shared.sending.proof_age);
        Ok(Client::new(peer, delays, proof_age))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// If that fails, the next time finds Base the same way.
fn remember_address(client: &Client, outbox: &Outbox) {
    if let Some(address) = client.proven_address() {
        let _ = outbox.store_address(address);
    }
}

fn stop_code(stop: Stop) -> &'static str {
    match stop {
        Stop::Cancelled => "cancelled",
        Stop::Paused | Stop::TimedOut => "paused",
    }
}

/// Whether the next tour would most likely fail for the same reason.
fn stops_batch(error: &AppError) -> bool {
    match error {
        AppError::Transfer(e) => !matches!(e, TransferError::Rejected | TransferError::Internal),
        AppError::ExportNoSpace => true,
        _ => false,
    }
}

/// Why the sending of a tour ended without a result.
#[derive(Debug)]
enum End {
    /// The tour was deleted.
    Gone,
    Stopped(Stop),
    Failed(AppError),
}

impl From<OutboxError> for End {
    fn from(error: OutboxError) -> Self {
        match error {
            OutboxError::Gone => End::Gone,
            OutboxError::Failed(e) => End::Failed(e),
        }
    }
}

impl From<AppError> for End {
    fn from(error: AppError) -> Self {
        OutboxError::from(error).into()
    }
}

impl From<TransferError> for End {
    fn from(error: TransferError) -> Self {
        End::Failed(error.into())
    }
}

impl From<Failure> for End {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Stopped(stop) => End::Stopped(stop),
            failure => End::Failed(failure.into()),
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

fn compare(
    client: &mut Client,
    marks: &TourMarks,
    patience: &Patience,
) -> Result<CompareState, Failure> {
    let target = format!("{}compare", wire::PATH_PREFIX);
    let reply: CompareReply = client.post(&target, marks, patience)?;
    Ok(reply.state)
}

/// Takes in what became of the upload that waits.
///
/// If another device sent it, which Trail was before it paired again, Base
/// does not know it as one of this device. It can only say whether it has all
/// that was asked about by now. Anything else could also be while the question
/// is open, so the tour still waits, until something newer settles that.
fn refresh_pending(
    client: &mut Client,
    outbox: &Outbox,
    tour: Uuid,
    patience: &Patience,
) -> Result<(), End> {
    let Some(pending) = outbox.entry(tour)?.pending else {
        return Ok(());
    };
    if pending.device_id != outbox.device_id() {
        if compare(client, &pending.marks, patience)? == CompareState::Complete {
            outbox.change(tour, |entry| {
                if entry.pending.as_ref() == Some(&pending) {
                    entry.pending = None;
                    entry.complete(pending.marks.clone());
                }
            })?;
        }
        return Ok(());
    }
    match state_of(client, pending.id, patience)? {
        Some(state) => outbox.apply(tour, pending.id, &state)?,
        None => {
            outbox.change(tour, |entry| entry.forget_pending(pending.id))?;
        }
    }
    Ok(())
}

/// Like [`refresh_pending`], without sending the tour. A newer upload comes
/// first: its import ends the question of the older one, and it may wait
/// itself.
fn refresh(
    client: &mut Client,
    outbox: &Outbox,
    tour: Uuid,
    patience: &Patience,
) -> Result<(), End> {
    let newer = outbox.entry(tour)?.upload.and_then(|upload| upload.id);
    if let Some(id) = newer {
        match state_of(client, id, patience)? {
            Some(UploadState::Importing) => return Ok(()),
            Some(state) => outbox.apply(tour, id, &state)?,
            // Sending the tour will find out, too.
            None => {}
        }
    }
    refresh_pending(client, outbox, tour, patience)
}

// --- sending ------------------------------------------------------------------------

/// How a step ended that did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// The tour has its status.
    Done,
    /// It is to be begun again with what is stored now.
    Again,
}

struct Sender<'a> {
    app: &'a App,
    outbox: Outbox,
    client: Client,
    control: &'a SendControl,
    batch: bool,
    progress: &'a mut dyn FnMut(SendProgress),
    total: usize,
    poll_interval: Duration,

    // About the tour being sent. Its entry may be deleted at any time.
    index: usize,
    /// What has to be deleted in Base if the tour is deleted or cancelled.
    upload: Option<Uuid>,
    /// Base may have begun an upload whose id is not known yet.
    announced: bool,
    /// Base said that it imports the upload, so it cannot be cancelled.
    importing: bool,
}

impl Sender<'_> {
    fn patience(&self) -> Patience<'_> {
        Patience::new(self.control)
    }

    fn check(&self) -> Result<(), End> {
        self.patience().check().map_err(End::Stopped)
    }

    fn tell(&mut self, tour: Uuid, phase: SendPhase, done_bytes: u64, total_bytes: u64) {
        (self.progress)(SendProgress {
            track_id: tour,
            index: self.index,
            total: self.total,
            phase,
            done_bytes,
            total_bytes,
        });
    }

    fn send(&mut self, tour: &TourToSend) -> Result<(), End> {
        self.upload = None;
        self.announced = false;
        self.importing = false;
        let id = tour.track_id;
        let mut sent = self.begin(tour);
        // `cancel` also counts if `pause` was noticed or something failed
        // first.
        let ended = matches!(sent, Err(End::Stopped(_) | End::Failed(_)));
        let cancelled = matches!(self.check(), Err(End::Stopped(Stop::Cancelled)));
        if ended && cancelled && !self.importing {
            sent = self.cancel(id);
        }
        if matches!(sent, Err(End::Gone)) {
            self.abandon();
        }
        sent
    }

    fn begin(&mut self, tour: &TourToSend) -> Result<(), End> {
        let id = tour.track_id;
        let track = self.outbox.track(id)?;
        if track.state != TrackState::Finished {
            return Err(AppError::RecordingActive.into());
        }
        no_flight(track.activity)?;
        for _ in 0..ATTEMPTS {
            self.importing = false;
            self.check()?;
            if self.attempt(tour)? == Next::Done {
                return Ok(());
            }
        }
        Err(TransferError::Interrupted.into())
    }

    /// Whether a batch leaves the tour as it is.
    fn skips(&self, tour: Uuid) -> Result<bool, End> {
        Ok(self.batch && !self.outbox.status(tour)?.in_batch)
    }

    fn attempt(&mut self, tour: &TourToSend) -> Result<Next, End> {
        let id = tour.track_id;
        let entry = self.outbox.entry(id)?;
        if let Some(upload) = entry.upload
            && let Some(upload_id) = upload.id
        {
            return self.resume(tour, upload_id, &upload);
        }
        if entry.pending.is_some() {
            self.tell(id, SendPhase::Comparing, 0, 0);
            let patience = Patience::new(self.control);
            refresh_pending(&mut self.client, &self.outbox, id, &patience)?;
        }
        if self.skips(id)? || self.compare(id)? == Next::Done {
            return Ok(Next::Done);
        }
        let (upload, package) = self.package(tour)?;
        self.announce(id, &upload, package)
    }

    /// Goes on with an upload that Base began.
    fn resume(&mut self, tour: &TourToSend, upload_id: Uuid, upload: &Upload) -> Result<Next, End> {
        let id = tour.track_id;
        self.upload = Some(upload_id);
        self.tell(id, SendPhase::Comparing, 0, 0);
        self.check()?;
        let patience = Patience::new(self.control);
        let Some(state) = state_of(&mut self.client, upload_id, &patience)? else {
            return self.forget(id, upload_id);
        };
        if !matches!(state, UploadState::Receiving { .. }) {
            // It has to be known before anything newer is sent. It counts for
            // what its package has.
            let result = self.result(id, upload_id, state)?;
            // Nor does an error say anything about what the tour has now.
            return match result {
                Some(UploadState::Superseded) => Ok(Next::Again),
                result if self.is_current(tour, upload)? => ended(result),
                _ => Ok(Next::Again),
            };
        }
        if self.skips(id)? {
            return Ok(Next::Done);
        }
        // Finishing it would restore the tour or ask about it again, which a
        // batch never does.
        let completed = self.outbox.entry(id)?.completed;
        if self.batch && completed == Completed::DeletedInBase && self.compare(id)? == Next::Done {
            // Base has everything, but would still count its size.
            if self.outbox.entry(id)?.upload.is_none() {
                self.abandon();
            }
            return Ok(Next::Done);
        }
        if self.is_current(tour, upload)?
            && let Some(package) = self.outbox.open_package(id, upload).map_err(io_error)?
        {
            return self.upload(id, upload_id, upload.size, package, state);
        }
        // Base would count its size in addition to that of the new one.
        match self.delete(upload_id, &Patience::new(self.control)) {
            Ok(()) => self.forget(id, upload_id),
            Err(e) if e.is_refusal("not_found") => self.forget(id, upload_id),
            Err(e) if e.is_refusal("not_cancellable") => Ok(Next::Again),
            Err(e) => Err(e.into()),
        }
    }

    /// Drops an upload that Base does not have (any more).
    fn forget(&mut self, tour: Uuid, upload_id: Uuid) -> Result<Next, End> {
        self.outbox.change(tour, |entry| {
            if entry
                .upload
                .as_ref()
                .is_some_and(|u| u.id == Some(upload_id))
            {
                entry.upload = None;
            }
        })?;
        self.upload = None;
        Ok(Next::Again)
    }

    /// Compares what the tour has now with what Base has. `Again` means that
    /// there is something to send.
    fn compare(&mut self, tour: Uuid) -> Result<Next, End> {
        self.tell(tour, SendPhase::Comparing, 0, 0);
        self.check()?;
        let marks = self.outbox.marks(tour)?;
        let patience = Patience::new(self.control);
        let state = compare(&mut self.client, &marks, &patience)?;
        let device_id = self.outbox.device_id();
        self.outbox.change(tour, |entry| {
            let complete = matches!(entry.completed, Completed::Sent)
                && entry
                    .done
                    .as_ref()
                    .is_some_and(|done| !marks.has_news(done));
            match state {
                CompareState::Complete => {
                    entry.complete(marks.clone());
                    entry.settle_earlier(device_id);
                    entry.upload = None;
                }
                CompareState::Deleted => {
                    entry.completed = Completed::DeletedInBase;
                    entry.missing = 0;
                }
                CompareState::Updates
                    if !complete && entry.completed != Completed::DeletedInBase => {}
                // What was completed does not hold any more, for example
                // because Base has an older state of its data again.
                CompareState::New | CompareState::Updates => {
                    entry.completed = Completed::NotSent;
                    entry.missing = 0;
                    entry.done = None;
                }
            }
        })?;
        Ok(match state {
            CompareState::Complete => Next::Done,
            CompareState::Deleted if self.batch => Next::Done,
            _ => Next::Again,
        })
    }

    // --- the package ----------------------------------------------------------

    fn content(&self, tour: &TourToSend) -> Result<TourContent, End> {
        let content = self.app.tour_content(tour.track_id, tour.utc_offset_min);
        content.map_err(|e| self.cause(tour.track_id, e))
    }

    /// Whether the package of `upload` has what the tour has now.
    fn is_current(&self, tour: &TourToSend, upload: &Upload) -> Result<bool, End> {
        Ok(self.content(tour)?.stamp()? == upload.stamp)
    }

    /// Why a package really could not be read or written: it also fails when
    /// stopped or when the tour is deleted.
    fn cause(&self, tour: Uuid, error: AppError) -> End {
        if let Err(end) = self.check() {
            return end;
        }
        match self.outbox.entry(tour) {
            Ok(_) => error.into(),
            Err(e) => e.into(),
        }
    }

    /// The package of the tour as it is now, which is stored.
    fn package(&mut self, tour: &TourToSend) -> Result<(Upload, File), End> {
        let id = tour.track_id;
        self.tell(id, SendPhase::Packing, 0, 0);
        self.check()?;
        // Left from an announcement that failed.
        if let Some(upload) = self.outbox.entry(id)?.upload {
            if self.is_current(tour, &upload)?
                && let Some(package) = self.outbox.open_package(id, &upload).map_err(io_error)?
            {
                return Ok((upload, package));
            }
            self.outbox.change(id, |entry| entry.upload = None)?;
        }
        for _ in 0..2 {
            if let Some(upload) = self.build(tour)? {
                let package = self.outbox.open_package(id, &upload).map_err(io_error)?;
                let package = package.ok_or(TransferError::Interrupted)?;
                return Ok((upload, package));
            }
        }
        Err(TransferError::Interrupted.into())
    }

    /// Writes and stores the package; `None` if the tour changed meanwhile.
    fn build(&self, tour: &TourToSend) -> Result<Option<Upload>, End> {
        let id = tour.track_id;
        let content = self.content(tour)?;
        let stamp = content.stamp()?;
        let part = self.outbox.part(id)?;
        let stopped = || self.check().is_err();
        content
            .write(part.path(), now_ms(), &stopped)
            .map_err(|e| self.cause(id, e))?;
        if self.content(tour)?.stamp()? != stamp {
            return Ok(None);
        }
        let marks = package_marks(part.path())?;
        let (size, sha256) =
            hash(part.path(), &stopped).map_err(|e| self.cause(id, io_error(e)))?;
        let upload = Upload {
            id: None,
            size,
            sha256,
            marks,
            stamp,
        };
        self.outbox.add_package(id, part, &upload)?;
        Ok(Some(upload))
    }

    // --- the upload -------------------------------------------------------------

    /// Has Base begin the upload, and sends it.
    fn announce(&mut self, tour: Uuid, upload: &Upload, package: File) -> Result<Next, End> {
        self.check()?;
        self.announced = true;
        let patience = Patience::new(self.control);
        let reply = begin_upload(&mut self.client, tour, upload, &patience)?;
        self.upload = Some(reply.id);
        self.announced = false;
        if !matches!(
            reply.state,
            UploadState::Receiving { .. } | UploadState::Importing
        ) {
            return Err(TransferError::Internal.into());
        }
        // Stored before the first piece.
        let entry = self.outbox.change(tour, |entry| {
            if let Some(stored) = entry.upload.as_mut().filter(|stored| **stored == *upload) {
                stored.id = Some(reply.id);
            }
        })?;
        if entry.upload.and_then(|stored| stored.id) != Some(reply.id) {
            // The tour was deleted and came back meanwhile.
            return Err(End::Gone);
        }
        if reply.state == UploadState::Importing {
            return ended(self.result(tour, reply.id, reply.state)?);
        }
        self.upload(tour, reply.id, upload.size, package, reply.state)
    }

    /// Sends the pieces that Base does not have, and waits for the result.
    fn upload(
        &mut self,
        tour: Uuid,
        upload_id: Uuid,
        size: u64,
        mut package: File,
        mut state: UploadState,
    ) -> Result<Next, End> {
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
            let stored = self.outbox.entry(tour)?.upload.and_then(|upload| upload.id);
            if stored != Some(upload_id) {
                return Ok(Next::Again);
            }
            self.tell(tour, SendPhase::Uploading, offset, size);
            self.check()?;

            let finishes = offset == size;
            let patience = Patience::new(self.control);
            let reply = if finishes {
                let body = Vec::new();
                about_upload(
                    &mut self.client,
                    "POST",
                    upload_id,
                    "/finish",
                    body,
                    &patience,
                )
            } else {
                let piece = read_piece(&mut package, offset, size)
                    .map_err(|e| self.cause(tour, io_error(e)))?;
                let rest = format!("?offset={offset}");
                about_upload(&mut self.client, "PUT", upload_id, &rest, piece, &patience)
            };
            state = match reply {
                Ok(state) => state,
                Err(e) if e.is_refusal("not_found") => return self.forget(tour, upload_id),
                Err(e) => {
                    if e.is_refusal("bad_request") {
                        // It would be refused again and again.
                        let _ = self.delete(upload_id, &patience);
                        self.forget(tour, upload_id)?;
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
                state => return ended(self.result(tour, upload_id, state)?),
            }
        }
    }

    /// Waits for the result of an upload that is complete, and stores it.
    /// `cancel` does not end that. `None` if Base forgot the upload.
    fn result(
        &mut self,
        tour: Uuid,
        upload_id: Uuid,
        mut state: UploadState,
    ) -> Result<Option<UploadState>, End> {
        self.importing = true;
        let patience = Patience::despite_cancel(self.control);
        while state == UploadState::Importing {
            // The tour may have been deleted.
            self.outbox.entry(tour)?;
            self.tell(tour, SendPhase::Importing, 0, 0);
            patience.sleep(self.poll_interval).map_err(End::Stopped)?;
            let next = state_of(&mut self.client, upload_id, &patience)?;
            let Some(next) = next else {
                self.forget(tour, upload_id)?;
                return Ok(None);
            };
            state = next;
        }
        if matches!(state, UploadState::Receiving { .. }) {
            return Err(TransferError::Interrupted.into());
        }
        self.outbox.apply(tour, upload_id, &state)?;
        self.upload = None;
        if matches!(state, UploadState::Failed { .. } | UploadState::Superseded) {
            // It may have ended the question of an older one before. If that
            // cannot be found out now, it is the next time.
            let _ = refresh_pending(&mut self.client, &self.outbox, tour, &patience);
        }
        Ok(Some(state))
    }

    // --- stopping -----------------------------------------------------------------

    fn delete(&mut self, upload_id: Uuid, patience: &Patience) -> Result<(), Failure> {
        let target = upload_target(upload_id);
        let deleted = self
            .client
            .request::<IgnoredAny>("DELETE", &target, Vec::new(), patience);
        deleted.map(|_| ())
    }

    /// Deletes the upload of the tour and its package. If Base cannot be
    /// reached, what it has ends there by itself. If it already imports the
    /// upload, waits for the result instead.
    fn cancel(&mut self, tour: Uuid) -> Result<(), End> {
        let patience = Patience::limited(self.control, CANCEL_TIME);
        if let Some(upload) = self.outbox.entry(tour)?.upload {
            self.upload = self.upload.or(upload.id);
            if self.upload.is_none() && self.announced {
                // Announcing the same again gives the same upload.
                let reply = begin_upload(&mut self.client, tour, &upload, &patience);
                self.upload = reply.ok().map(|reply| reply.id);
            }
        }
        if let Some(upload_id) = self.upload
            && let Err(e) = self.delete(upload_id, &patience)
            && e.is_refusal("not_cancellable")
            && let result @ Some(_) = self.result(tour, upload_id, UploadState::Importing)?
        {
            return ended(result).map(|_| ());
        }
        self.outbox.change(tour, |entry| entry.upload = None)?;
        Err(End::Stopped(Stop::Cancelled))
    }

    /// Deletes an upload that is not needed any more, if Base can be reached.
    fn abandon(&mut self) {
        if let Some(upload_id) = self.upload.take() {
            let patience = Patience::limited(self.control, CANCEL_TIME);
            let _ = self.delete(upload_id, &patience);
        }
    }
}

/// What a result means for the upload that was just sent.
fn ended(result: Option<UploadState>) -> Result<Next, End> {
    match result {
        Some(UploadState::Failed { code }) => Err(error_of(&code).into()),
        Some(_) => Ok(Next::Done),
        None => Ok(Next::Again),
    }
}

fn begin_upload(
    client: &mut Client,
    tour: Uuid,
    upload: &Upload,
    patience: &Patience,
) -> Result<UploadReply, Failure> {
    let begin = BeginUpload {
        kind: wire::KIND_TOUR.to_owned(),
        item_id: tour,
        size: upload.size,
        sha256: upload.sha256,
        name: None,
    };
    let target = format!("{}uploads", wire::PATH_PREFIX);
    client.post(&target, &begin, patience)
}

/// Size and SHA-256 of a file. Fails soon after `stopped` becomes true.
fn hash(path: &Path, stopped: &dyn Fn() -> bool) -> io::Result<(u64, [u8; 32])> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut buf = vec![0; 1 << 16];
    loop {
        if stopped() {
            return Err(io::Error::other("stopped"));
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok((size, hash.finalize().into()));
        }
        hash.update(&buf[..n]);
        size += n as u64;
    }
}

/// The piece of the package at `offset`, which is before its end.
fn read_piece(package: &mut File, offset: u64, size: u64) -> io::Result<Vec<u8>> {
    let length = wire::MAX_CHUNK.min(size - offset);
    let mut piece = vec![0; usize::try_from(length).map_err(io::Error::other)?];
    package.seek(SeekFrom::Start(offset))?;
    package.read_exact(&mut piece)?;
    Ok(piece)
}

impl From<Failure> for AppError {
    /// Where nothing can be stopped or goes on after a refusal.
    fn from(failure: Failure) -> Self {
        AppError::Transfer(match failure {
            Failure::Stopped(_) => TransferError::Interrupted,
            Failure::Refused(code) => error_of(&code),
            Failure::Failed(error) => error,
        })
    }
}
