//! Sending tours to Base, for Trail: pairing, the status of the tours and the
//! sending itself.
//!
//! Type conversion only, plus one thing the core cannot do for the apps: which
//! sending `pause_sending` and `cancel_sending` mean (see [`Gate`]).
//!
//! # Threads
//!
//! Everything that uses the network or the disk blocks its thread; each method
//! says what it may wait for. Call them from a thread that may wait
//! (`Task.detached`), never from the main thread. No lock of this crate is held
//! while `on_progress` runs, so the observer may call any method; what happens
//! then is told at [`SendObserver::on_progress`].

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_app::wire::PairCode;
use core_app::{
    PairedBase, SendControl, SendPhase, SendProgress, SendStatus, SendSummary, SentTour,
    TourToSend, TourTransfer, TransferError,
};

use crate::track::track_id;
use crate::{CoreApp, CoreError};

/// Hands the progress of a sending to the app.
#[uniffi::export(with_foreign)]
pub trait SendObserver: Send + Sync {
    /// Something happened in the sending of a tour. Called on the thread of
    /// `send_tours`, between two steps of the sending, with no lock of the core
    /// held, so this may take its time and may call any method of `CoreApp`.
    ///
    /// `pause_sending` and `cancel_sending` work from here. `send_tours`,
    /// `pair_with_base` and `unpair_base` fail at once with `transfer_busy`,
    /// because this sending is running, and `refresh_waiting` returns `false`
    /// without a request. Nothing here waits for the sending, which is
    /// waiting for this call.
    fn on_progress(&self, progress: SendProgressInfo);
}

/// The Base that Trail is paired with. Holds no key.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PairedBaseInfo {
    pub base_id: String,
    /// Where it was last.
    pub address: String,
    pub paired_at_ms: i64,
}

/// How far the sending of a tour got.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TourTransferInfo {
    pub track_id: String,
    /// `not_sent`, `sent`, `incomplete`, `updates`, `waiting` or
    /// `deleted_in_base`.
    pub status: String,
    /// Photos and notes that Base could not take over; 0 unless the status is
    /// `incomplete`.
    pub missing: u32,
    /// Whether the tour is among those that are sent all at once.
    pub in_batch: bool,
}

/// A tour to send.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TourToSendInput {
    pub track_id: String,
    /// The offset of local time at the start of the tour, as for `export_tour`.
    pub utc_offset_min: i32,
}

/// What became of a tour that was sent.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SentTourInfo {
    pub track_id: String,
    /// As in `TourTransferInfo`, like `missing`.
    pub status: String,
    pub missing: u32,
    /// The code of the error that ended the sending of this tour.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SendSummaryInfo {
    /// Without the tours that were not begun or were deleted meanwhile, and
    /// without the tour whose status could not be read, which ended the
    /// sending (see `stopped`).
    pub tours: Vec<SentTourInfo>,
    /// Why the tours after these were not begun: the code of an error
    /// (also that of a status that could not be read), `paused` or
    /// `cancelled`.
    pub stopped: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SendProgressInfo {
    pub track_id: String,
    /// Of the tour, from 0.
    pub index: u32,
    pub total: u32,
    /// `comparing`, `packing`, `uploading` or `importing`.
    pub phase: String,
    /// Confirmed by Base; 0, like `total_bytes`, except while uploading.
    pub done_bytes: u64,
    pub total_bytes: u64,
}

// --- which sending ----------------------------------------------------------------

/// Decides which sending is running, so that `pause_sending` and
/// `cancel_sending` reach it and nothing else.
///
/// The core refuses a second sending or a change of the pairing while one is
/// under way, but only once the call is in it, and `send_tours` gives no way to
/// tell whether it got that far. So the decision is made here, first, and the
/// core's refusal only matters if another `CoreApp` on the same folder is
/// busy. A control belongs to its call only: it is registered once the call
/// has been let through and removed when that call ends, and only then if it
/// is still the registered one.
#[derive(Default)]
pub(crate) struct Gate {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The control of the sending that is running.
    sending: Option<Arc<SendControl>>,
    /// A pairing is being made or ended.
    changing: bool,
}

impl Gate {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Fails with `transfer_busy` if something is under way.
    fn begin_sending(&self) -> Result<Sending<'_>, CoreError> {
        let mut state = self.state();
        if state.sending.is_some() || state.changing {
            return Err(busy());
        }
        let control = Arc::new(SendControl::new());
        state.sending = Some(Arc::clone(&control));
        Ok(Sending {
            gate: self,
            control,
        })
    }

    /// Fails with `transfer_busy` if something is under way.
    fn begin_change(&self) -> Result<Change<'_>, CoreError> {
        let mut state = self.state();
        if state.sending.is_some() || state.changing {
            return Err(busy());
        }
        state.changing = true;
        Ok(Change(self))
    }

    /// The control of the sending that is running, if there is one.
    fn running(&self) -> Option<Arc<SendControl>> {
        self.state().sending.clone()
    }
}

fn busy() -> CoreError {
    CoreError::from(core_app::AppError::from(TransferError::Busy))
}

/// A sending that is running; the registration ends with it.
struct Sending<'a> {
    gate: &'a Gate,
    control: Arc<SendControl>,
}

impl Drop for Sending<'_> {
    fn drop(&mut self) {
        let mut state = self.gate.state();
        if state
            .sending
            .as_ref()
            .is_some_and(|registered| Arc::ptr_eq(registered, &self.control))
        {
            state.sending = None;
        }
    }
}

/// A pairing is being made or ended.
struct Change<'a>(&'a Gate);

impl Drop for Change<'_> {
    fn drop(&mut self) {
        self.0.state().changing = false;
    }
}

// --- conversion -------------------------------------------------------------------

fn paired_info(base: PairedBase) -> PairedBaseInfo {
    PairedBaseInfo {
        base_id: base.base_id.to_string(),
        address: base.address,
        paired_at_ms: base.paired_at_ms,
    }
}

fn status_name(status: SendStatus) -> &'static str {
    match status {
        SendStatus::NotSent => "not_sent",
        SendStatus::Sent => "sent",
        SendStatus::Incomplete => "incomplete",
        SendStatus::Updates => "updates",
        SendStatus::Waiting => "waiting",
        SendStatus::DeletedInBase => "deleted_in_base",
    }
}

fn phase_name(phase: SendPhase) -> &'static str {
    match phase {
        SendPhase::Comparing => "comparing",
        SendPhase::Packing => "packing",
        SendPhase::Uploading => "uploading",
        SendPhase::Importing => "importing",
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn transfer_info(transfer: TourTransfer) -> TourTransferInfo {
    TourTransferInfo {
        track_id: transfer.track_id.to_string(),
        status: status_name(transfer.status).into(),
        missing: transfer.missing,
        in_batch: transfer.in_batch,
    }
}

fn sent_info(sent: SentTour) -> SentTourInfo {
    SentTourInfo {
        track_id: sent.track_id.to_string(),
        status: status_name(sent.status).into(),
        missing: sent.missing,
        error: sent.error,
    }
}

fn summary_info(summary: SendSummary) -> SendSummaryInfo {
    SendSummaryInfo {
        tours: summary.tours.into_iter().map(sent_info).collect(),
        stopped: summary.stopped,
    }
}

fn progress_info(progress: &SendProgress) -> SendProgressInfo {
    SendProgressInfo {
        track_id: progress.track_id.to_string(),
        index: count(progress.index),
        total: count(progress.total),
        phase: phase_name(progress.phase).into(),
        done_bytes: progress.done_bytes,
        total_bytes: progress.total_bytes,
    }
}

fn tour_to_send(input: &TourToSendInput) -> Result<TourToSend, CoreError> {
    Ok(TourToSend {
        track_id: track_id(&input.track_id)?,
        utc_offset_min: input.utc_offset_min,
    })
}

// --- the methods ------------------------------------------------------------------

#[uniffi::export]
impl CoreApp {
    /// Pairs with the Base that shows `code`, the content of its QR code, and
    /// tells it `device_name`. An earlier pairing is replaced, but only once
    /// Base has confirmed the new one; the status of the tours is kept for each
    /// Base.
    ///
    /// Blocks while it talks to Base. It needs a `hello` and the pairing
    /// request. Each of the two may take up to 5 s to look up the name, up
    /// to 5 s to connect and up to 120 s in all. Once Base has answered, a
    /// failed attempt is made again after 1, 2 and 4 s, each time with a new
    /// `hello`, so the whole call can take well over 2 minutes. An address
    /// that nobody answers at fails with `transfer_unreachable` after the
    /// first attempt. It cannot be stopped from outside. Fails at once with
    /// `transfer_busy` while `send_tours` or another pairing is running, also
    /// when called from `on_progress`.
    pub fn pair_with_base(
        &self,
        code: String,
        device_name: String,
    ) -> Result<PairedBaseInfo, CoreError> {
        let _change = self.transfer.begin_change()?;
        Ok(paired_info(self.app.pair_with_base(&code, &device_name)?))
    }

    /// The Base that Trail is paired with. A short read of the database; it
    /// waits only for other short uses of it.
    pub fn paired_base(&self) -> Result<Option<PairedBaseInfo>, CoreError> {
        Ok(self.app.paired_base()?.map(paired_info))
    }

    /// Forgets the pairing and what is half sent, but not the status of the
    /// tours. Base still lists the device. Writes the database and deletes
    /// packages, so it can take a moment. Fails at once with `transfer_busy`
    /// while `send_tours` or a pairing is running, also when called from
    /// `on_progress`.
    pub fn unpair_base(&self) -> Result<(), CoreError> {
        let _change = self.transfer.begin_change()?;
        Ok(self.app.unpair_base()?)
    }

    /// Whether `text` is the content of the QR code of a Base, in the form it
    /// has. Does not need the network, never keeps or shows the text, and does
    /// not say whether Base would accept it.
    pub fn is_pair_code(&self, text: String) -> bool {
        PairCode::parse(&text).is_ok()
    }

    /// The address of Base in `text`, if it is the content of the QR code of a
    /// Base. For apps that only read maps from Base and never pair. Does not
    /// need the network, pairs nothing and never returns, keeps or shows the
    /// key.
    pub fn pair_code_address(&self, text: String) -> Option<String> {
        PairCode::parse(&text).ok().map(|code| code.address)
    }

    /// Where the packages are that are being sent; the folder is created. It
    /// need not be backed up. Touches the disk only.
    pub fn outbox_dir(&self) -> String {
        self.app.outbox_dir().display().to_string()
    }

    /// Asks Base what became of the tours that wait for its user. Returns
    /// whether the status of any changed, which `tour_transfers` then shows.
    ///
    /// Returns `false` at once, without a request, while `send_tours` or a
    /// pairing change is running (also when called from `on_progress`). If
    /// another refresh is running, it first waits for that one, for as long as
    /// that one needs, which can be minutes; that wait ends, with `false`, as
    /// soon as a sending or a pairing change begins. So run only one refresh
    /// at a time and do not start another while one is running. Then it
    /// returns `false` without a request if not paired or if no tour waits.
    /// Otherwise it
    /// blocks while it talks to Base, and a tour can take several requests:
    /// one about a newer upload, one about the upload that waits (for a tour
    /// from an earlier pairing a `compare` instead), and a `hello` before
    /// each of them that has no session that Base proved lately. Each `hello`
    /// and each request has the limits of `pair_with_base` (name, connect,
    /// 120 s), and both the address of sending and the address of the maps
    /// are tried for the `hello`. Once Base has answered, a failed request is
    /// repeated after 1, 2 and 4 s. A sending or a pairing change that begins
    /// meanwhile ends the refresh within a moment, with what it has learned so
    /// far stored. Call it when the list of tours is opened, not in a loop.
    pub fn refresh_waiting(&self) -> Result<bool, CoreError> {
        Ok(self.app.refresh_waiting()?)
    }

    /// The status of every finished tour; empty without a pairing. Reads the
    /// database only, no network.
    pub fn tour_transfers(&self) -> Result<Vec<TourTransferInfo>, CoreError> {
        Ok(self
            .app
            .tour_transfers()?
            .into_iter()
            .map(transfer_info)
            .collect())
    }

    /// Sends tours to the paired Base, one after the other, and returns when
    /// they are sent or the sending stopped. What was interrupted before goes
    /// on where it was.
    ///
    /// Blocks for as long as the transfer takes, up to hours for a tour of
    /// gigabytes, so only call it from a thread that may wait. `observer` is
    /// called on that thread; see [`SendObserver::on_progress`]. With `batch`,
    /// tours that are not `in_batch` are left as they are. The error of a
    /// single tour is in its `SentTourInfo`; this only fails if nothing could
    /// be begun: `transfer_not_paired`, `transfer_busy` (a sending or a pairing
    /// is running; it does not touch that one), `track_id` for an id that is no
    /// tour id, or a failure of the database. A failure of the database can
    /// also come later, when the status of a tour cannot be read. If at least
    /// one tour has its result by then, the call does not throw: it returns
    /// those results and the code of the error in `stopped`, and the tour that
    /// failed is missing from them. Otherwise it throws that error. After a
    /// thrown error some tours may have been sent all the same, so read
    /// `tour_transfers` again.
    ///
    /// From the moment this call has been let through, which is before it
    /// reads the pairing or reports anything, `pause_sending` and
    /// `cancel_sending` mean it; a call before that did nothing, as nothing
    /// was running. A call from then on takes effect at the next step of the
    /// core: before each request, between two pieces of a package, while the
    /// package is written and while it waits to try again. One that comes in
    /// before the first step reports no progress, except that an earlier
    /// upload of the tour which Base is already importing is not cancelled:
    /// `importing` is reported while its result is awaited.
    pub fn send_tours(
        &self,
        tours: Vec<TourToSendInput>,
        batch: bool,
        observer: Arc<dyn SendObserver>,
    ) -> Result<SendSummaryInfo, CoreError> {
        let tours = tours
            .iter()
            .map(tour_to_send)
            .collect::<Result<Vec<_>, _>>()?;
        let sending = self.transfer.begin_sending()?;
        let summary = self
            .app
            .send_tours(&tours, batch, &sending.control, &mut |progress| {
                observer.on_progress(progress_info(&progress));
            })?;
        Ok(summary_info(summary))
    }

    /// Stops the sending that is running now and keeps what is needed to go on
    /// later: `send_tours` returns `paused` in `stopped`. Without a sending it
    /// does nothing, also for the next one. Returns at once; works from any
    /// thread and from `on_progress`.
    pub fn pause_sending(&self) {
        if let Some(control) = self.transfer.running() {
            control.pause();
        }
    }

    /// Stops the sending that is running now and deletes its upload and
    /// package, also after `pause_sending`: `send_tours` returns `cancelled` in
    /// `stopped`, after it has deleted them, which takes up to 1 s more. A
    /// tour that Base is already importing cannot be cancelled; its result is
    /// waited for, and `stopped` is then `None` if that was the last tour, or
    /// `cancelled` if more tours follow; if `pause_sending` came first, it
    /// is `paused`, as a pause is still heeded while waiting for the result.
    /// Without a sending it does nothing, also for the next one. Returns at
    /// once; works from any thread and from `on_progress`.
    pub fn cancel_sending(&self) {
        if let Some(control) = self.transfer.running() {
            control.cancel();
        }
    }
}
