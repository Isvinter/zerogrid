//! What Trail keeps about sending: its pairing, the status of each tour and
//! the packages on their way.
//!
//! A package is `<tour>.zip` in [`OUTBOX_DIR`] and belongs to the upload in
//! the entry of its tour. It comes before that and goes after it, so one
//! without an upload is left over. Every change happens under one lock of
//! `Shared::inner` with the check that the tour and the pairing the sending
//! began with are still there ([`Outbox::change`]). So nothing about a tour
//! that was deleted comes back. Each change lasts through a power failure
//! before anything that relies on it happens.
//!
//! Only whoever has the [`Turn`] of the folder adds or replaces packages and
//! changes the pairing. Asking for answers ([`Refresh`]) gives way to that.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use core_storage::{Aborted, PairedBaseRow, Presence, SentRow, Storage, StorageError, TrackRecord};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::wire::{self, PairCode, UploadState};
use crate::app::{Shared, now_ms};
use crate::package::io_error;
use crate::receive::sync_dir;
use crate::{AppError, TourMarks, TransferError};
use core_transfer::client::SendControl;

const OUTBOX_DIR: &str = "outbox";
/// The setting with the id of this installation, which Base remembers with
/// the pairing.
const INSTALLATION_ID: &str = "transfer.installation_id";

// --- what is shown ------------------------------------------------------------

/// The Base that Trail sends its tours to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedBase {
    pub base_id: Uuid,
    /// Where it was last.
    pub address: String,
    pub paired_at_ms: i64,
}

/// How far the sending of a tour to the paired Base got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendStatus {
    NotSent,
    /// Base has everything that it can take over.
    Sent,
    /// Base could not take over some photos or notes.
    Incomplete,
    /// There is something new for Base since it was sent.
    Updates,
    /// Base asks its user.
    Waiting,
    DeletedInBase,
}

/// A tour with its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourTransfer {
    pub track_id: Uuid,
    pub status: SendStatus,
    /// Photos and notes that Base could not take over; 0 unless the status is
    /// [`SendStatus::Incomplete`].
    pub missing: u32,
    /// Whether it is among those to be sent all at once.
    pub in_batch: bool,
}

// --- what is stored -----------------------------------------------------------

/// [`SentRow::status`]: the last state that was completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Completed {
    NotSent,
    Sent,
    Incomplete,
    DeletedInBase,
}

impl Completed {
    const ALL: [Completed; 4] = [
        Completed::NotSent,
        Completed::Sent,
        Completed::Incomplete,
        Completed::DeletedInBase,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Completed::NotSent => "not_sent",
            Completed::Sent => "sent",
            Completed::Incomplete => "incomplete",
            Completed::DeletedInBase => "deleted_in_base",
        }
    }
}

/// [`SentRow::pending_json`]: an upload that Base asks its user about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Pending {
    pub(super) id: Uuid,
    /// That sent it. Base tells nothing about it to any other one, such as
    /// the one that this Trail is after pairing again.
    pub(super) device_id: Uuid,
    /// Of its package.
    pub(super) marks: TourMarks,
}

/// [`SentRow::upload_json`]: a package, and its upload once Base began it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Upload {
    pub(super) id: Option<Uuid>,
    pub(super) size: u64,
    #[serde(with = "wire::hex32")]
    pub(super) sha256: [u8; 32],
    /// Of the package.
    pub(super) marks: TourMarks,
    /// See [`crate::package::TourContent::stamp`].
    #[serde(with = "wire::hex32")]
    pub(super) stamp: [u8; 32],
}

/// What is stored of a tour for one Base.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Entry {
    pub(super) completed: Completed,
    pub(super) missing: u32,
    /// What Base had when the state was completed.
    pub(super) done: Option<TourMarks>,
    /// Set as long as the status is "waiting". The fields above then keep what
    /// was before.
    pub(super) pending: Option<Pending>,
    pub(super) upload: Option<Upload>,
}

impl Entry {
    /// What cannot be read counts as missing, which is never taken for
    /// something Base has.
    fn read(row: Option<&SentRow>) -> Entry {
        fn json<T: DeserializeOwned>(text: Option<&String>) -> Option<T> {
            serde_json::from_str(text?).ok()
        }
        let status = row.map(|row| &row.status[..]);
        Entry {
            completed: Completed::ALL
                .into_iter()
                .find(|completed| Some(completed.as_str()) == status)
                .unwrap_or(Completed::NotSent),
            missing: row.map_or(0, |row| u32::try_from(row.missing).unwrap_or(u32::MAX)),
            done: json(row.and_then(|row| row.done_json.as_ref())),
            pending: json(row.and_then(|row| row.pending_json.as_ref())),
            upload: json(row.and_then(|row| row.upload_json.as_ref())),
        }
    }

    fn to_row(&self, base_id: Uuid, tour_id: Uuid) -> Result<SentRow, AppError> {
        fn json(value: Option<&impl Serialize>) -> Result<Option<String>, AppError> {
            let json = value.map(serde_json::to_string).transpose();
            json.map_err(|_| TransferError::Internal.into())
        }
        Ok(SentRow {
            base_id,
            tour_id,
            status: self.completed.as_str().to_owned(),
            missing: u64::from(self.missing),
            done_json: json(self.done.as_ref())?,
            pending_json: json(self.pending.as_ref())?,
            upload_json: json(self.upload.as_ref())?,
            updated_at: now_ms(),
        })
    }

    /// The status of a tour that now has these marks.
    fn status(&self, marks: &TourMarks) -> TourTransfer {
        let news = |known: Option<&TourMarks>| known.is_none_or(|known| marks.has_news(known));
        let (status, in_batch) = match (&self.pending, self.completed) {
            (Some(pending), _) => (SendStatus::Waiting, news(Some(&pending.marks))),
            (None, Completed::NotSent) => (SendStatus::NotSent, true),
            (None, Completed::DeletedInBase) => (SendStatus::DeletedInBase, false),
            (None, _) if news(self.done.as_ref()) => (SendStatus::Updates, true),
            (None, Completed::Sent) => (SendStatus::Sent, false),
            (None, Completed::Incomplete) => (SendStatus::Incomplete, false),
        };
        TourTransfer {
            track_id: marks.tour_id,
            status,
            missing: match status {
                SendStatus::Incomplete => self.missing,
                _ => 0,
            },
            in_batch,
        }
    }

    /// Takes in what Base signed to `device_id` about its upload `id`. That
    /// counts for the marks stored with this upload, and for nothing if it is
    /// neither the stored upload nor the one that waits. An upload that waits
    /// is always older than the stored one, whose import ended its question.
    fn apply(&mut self, device_id: Uuid, id: Uuid, state: &UploadState) {
        let uploaded = self.upload.as_ref().filter(|upload| upload.id == Some(id));
        let waited = self.pending.as_ref().filter(|pending| pending.id == id);
        let marks = match (uploaded, waited) {
            (Some(upload), _) => upload.marks.clone(),
            (None, Some(pending)) => pending.marks.clone(),
            (None, None) => return,
        };
        let uploaded = uploaded.is_some();
        match state {
            UploadState::Receiving { .. } | UploadState::Importing => return,
            UploadState::Waiting { .. } => {
                self.pending = Some(Pending {
                    id,
                    device_id,
                    marks,
                });
            }
            UploadState::Done { missing } => {
                self.completed = match missing {
                    0 => Completed::Sent,
                    _ => Completed::Incomplete,
                };
                self.missing = *missing;
                self.done = Some(marks);
                self.pending = None;
            }
            UploadState::DeletedInBase => {
                self.completed = Completed::DeletedInBase;
                self.missing = 0;
                self.pending = None;
            }
            UploadState::Superseded => {
                self.forget_pending(id);
                if uploaded {
                    // Base ended all older questions first. About that of
                    // another device, it can never be asked.
                    self.settle_earlier(device_id);
                }
            }
            UploadState::Failed { .. } => self.forget_pending(id),
        }
        if uploaded {
            self.upload = None;
        }
    }

    /// Ends the waiting for an answer to what was sent as another device than
    /// `device_id`, because of something newer.
    pub(super) fn settle_earlier(&mut self, device_id: Uuid) {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.device_id != device_id)
        {
            self.pending = None;
        }
    }

    /// Base has exactly these marks.
    pub(super) fn complete(&mut self, marks: TourMarks) {
        self.completed = Completed::Sent;
        self.missing = 0;
        self.done = Some(marks);
    }

    /// What was before counts again, unless another upload waits by now.
    pub(super) fn forget_pending(&mut self, id: Uuid) {
        if self.pending.as_ref().is_some_and(|p| p.id == id) {
            self.pending = None;
        }
    }
}

/// Why something about a tour cannot be read or stored.
#[derive(Debug)]
pub(super) enum OutboxError {
    /// The tour was deleted.
    Gone,
    Failed(AppError),
}

impl From<AppError> for OutboxError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Storage(e) if e.is_full() => OutboxError::Failed(AppError::ExportNoSpace),
            error => OutboxError::Failed(error),
        }
    }
}

impl From<StorageError> for OutboxError {
    fn from(error: StorageError) -> Self {
        AppError::from(error).into()
    }
}

// --- one at a time --------------------------------------------------------------

/// What any app of this process does in which folder.
struct Busy {
    /// Where something is being sent, or the pairing changed.
    turns: BTreeSet<PathBuf>,
    /// Where Base is being asked for answers, with what stops that.
    refreshes: BTreeMap<PathBuf, Arc<SendControl>>,
}

/// Locked before `Shared::inner`, never after it, and never while waiting for
/// the network.
static BUSY: Mutex<Busy> = Mutex::new(Busy {
    turns: BTreeSet::new(),
    refreshes: BTreeMap::new(),
});
/// Whenever there is one more turn or one refresh less.
static BUSY_CHANGED: Condvar = Condvar::new();

fn busy() -> MutexGuard<'static, Busy> {
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn turn_key(shared: &Shared) -> PathBuf {
    let dir = &shared.data_dir;
    // The database is called the same for an empty path.
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

/// The right to send or to change the pairing, given back when dropped.
pub(super) struct Turn(PathBuf);

impl Turn {
    /// Does not wait for a [`Refresh`], but stops it: its sessions could
    /// otherwise end those of a sending, as Base keeps only a few of a device.
    pub(super) fn take(shared: &Shared) -> Result<Turn, AppError> {
        let key = turn_key(shared);
        let mut busy = busy();
        if !busy.turns.insert(key.clone()) {
            return Err(TransferError::Busy.into());
        }
        if let Some(refresh) = busy.refreshes.get(&key) {
            refresh.pause();
        }
        BUSY_CHANGED.notify_all();
        Ok(Turn(key))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        busy().turns.remove(&self.0);
    }
}

/// The right to ask Base for answers, given back when dropped. It ends, and
/// [`Refresh::control`] is paused, as soon as someone takes the [`Turn`].
pub(super) struct Refresh {
    key: PathBuf,
    control: Arc<SendControl>,
}

impl Refresh {
    /// Waits for another refresh. `None` if someone has the [`Turn`].
    pub(super) fn begin(shared: &Shared) -> Option<Refresh> {
        let key = turn_key(shared);
        let mut busy = busy();
        loop {
            if busy.turns.contains(&key) {
                return None;
            }
            if !busy.refreshes.contains_key(&key) {
                let control = Arc::new(SendControl::new());
                busy.refreshes.insert(key.clone(), Arc::clone(&control));
                return Some(Refresh { key, control });
            }
            let woken = BUSY_CHANGED.wait(busy);
            busy = woken.unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub(super) fn control(&self) -> &SendControl {
        &self.control
    }
}

impl Drop for Refresh {
    fn drop(&mut self) {
        busy().refreshes.remove(&self.key);
        BUSY_CHANGED.notify_all();
    }
}

// --- files ----------------------------------------------------------------------

/// The file a package is written to before it gets its name. Deleted when
/// dropped, if it is still there.
pub(super) struct Part(PathBuf);

impl Part {
    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The tour whose package, finished or not, has this name.
fn tour_of_file(name: &str) -> Option<(Uuid, bool)> {
    let (id, finished) = match name.strip_suffix(".part") {
        Some(name) => (name.strip_suffix(".zip")?, false),
        None => (name.strip_suffix(".zip")?, true),
    };
    Some((wire::parse_id(id)?, finished))
}

impl Shared {
    pub(super) fn outbox_dir(&self) -> PathBuf {
        self.data_dir.join(OUTBOX_DIR)
    }

    fn package_of(&self, tour: Uuid) -> PathBuf {
        self.outbox_dir().join(format!("{tour}.zip"))
    }

    /// Deletes the package of a tour whose upload is not stored any more. The
    /// caller still has the lock under which that was changed. What cannot be
    /// deleted is when the app is opened again.
    pub(crate) fn delete_package(&self, tour: Uuid) {
        let _ = fs::remove_file(self.package_of(tour));
    }

    /// Deletes what earlier sendings left over, unless something is being sent
    /// by another app of this process, whose packages may have no entry yet.
    pub(crate) fn clean_outbox(&self) {
        let busy = busy();
        if !busy.turns.contains(&turn_key(self)) {
            // Nobody can begin to send meanwhile.
            let _ = self.delete_leftovers();
        }
    }

    /// Deletes the packages without an upload and the unfinished ones. Nobody
    /// may be sending. Whose the tours are does not matter: a package stays
    /// while its tour is there, also while nobody is signed in.
    pub(super) fn delete_leftovers(&self) -> Result<(), AppError> {
        let files = match fs::read_dir(self.outbox_dir()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            files => files.map_err(io_error)?,
        };
        let inner = self.inner();
        let storage = &inner.storage;
        let mut needed = HashSet::new();
        if let Some(base) = storage.paired_base()? {
            for row in storage.list_transfer_sent(base.base_id)? {
                let presence = storage.track_presence_of_all_owners(row.tour_id)?;
                let live = presence == Presence::Live;
                if live && Entry::read(Some(&row)).upload.is_some() {
                    needed.insert(row.tour_id);
                }
            }
        }
        for file in files.flatten() {
            let name = file.file_name();
            let Some((tour, finished)) = name.to_str().and_then(tour_of_file) else {
                continue;
            };
            // Not a folder, nor what a link points to.
            let is_file = file.file_type().is_ok_and(|kind| kind.is_file());
            if is_file && !(finished && needed.contains(&tour)) {
                let _ = fs::remove_file(file.path());
            }
        }
        Ok(())
    }

    // --- the pairing --------------------------------------------------------

    /// The id of this installation. The first call makes it up.
    pub(super) fn installation_id(&self) -> Result<Uuid, AppError> {
        let mut inner = self.inner();
        match inner.storage.setting(INSTALLATION_ID)? {
            // Never replaced by a new one: Base would not know it any more.
            Some(id) => wire::parse_id(&id).ok_or(TransferError::Internal.into()),
            None => {
                let id = wire::random_id()?;
                inner.storage.lasting(|storage| {
                    storage.set_setting(INSTALLATION_ID, &id.to_string(), now_ms())
                })?;
                Ok(id)
            }
        }
    }

    /// Stores a pairing that Base confirmed, in place of the earlier one. The
    /// status of the tours stays, also for another Base. But uploads belong to
    /// the device that began them. The caller has the [`Turn`].
    pub(super) fn store_pairing(&self, code: &PairCode) -> Result<PairedBase, AppError> {
        let row = PairedBaseRow {
            base_id: code.base_id,
            device_id: code.device_id,
            key: *code.key.as_bytes(),
            address: code.address.clone(),
            paired_at: now_ms(),
        };
        self.replace_pairing(Some(&row))?;
        Ok(paired_base(row))
    }

    /// Replaces or deletes the pairing. The caller has the [`Turn`].
    pub(super) fn replace_pairing(&self, new: Option<&PairedBaseRow>) -> Result<(), AppError> {
        let replace = |storage: &mut Storage| -> Result<(), StorageError> {
            let same = |old: &PairedBaseRow| {
                new.is_some_and(|n| (n.base_id, n.device_id) == (old.base_id, old.device_id))
            };
            if let Some(old) = storage.paired_base()?.filter(|old| !same(old)) {
                for row in storage.list_transfer_sent(old.base_id)? {
                    if row.upload_json.is_some() {
                        storage.save_transfer_sent(&SentRow {
                            upload_json: None,
                            ..row
                        })?;
                    }
                }
            }
            match new {
                Some(new) => storage.save_paired_base(new),
                None => storage.delete_paired_base(),
            }
        };
        self.inner().storage.lasting(|storage| {
            let replaced = storage.transaction(replace);
            replaced.map_err(|aborted| aborted.error)
        })?;
        // What cannot be deleted now is when the app is opened again.
        let _ = self.delete_leftovers();
        Ok(())
    }
}

pub(super) fn paired_base(row: PairedBaseRow) -> PairedBase {
    PairedBase {
        base_id: row.base_id,
        address: row.address,
        paired_at_ms: row.paired_at,
    }
}

// --- the outbox -----------------------------------------------------------------

/// What is stored for the pairing that something began with.
pub(super) struct Outbox {
    shared: Arc<Shared>,
    base_id: Uuid,
    device_id: Uuid,
}

impl Outbox {
    pub(super) fn new(shared: &Arc<Shared>, base: &PairedBaseRow) -> Outbox {
        Outbox {
            shared: Arc::clone(shared),
            base_id: base.base_id,
            device_id: base.device_id,
        }
    }

    /// What Trail is for Base.
    pub(super) fn device_id(&self) -> Uuid {
        self.device_id
    }

    /// Takes in what Base signed about the upload `id` of this device, see
    /// [`Entry::apply`].
    pub(super) fn apply(
        &self,
        tour: Uuid,
        id: Uuid,
        state: &UploadState,
    ) -> Result<(), OutboxError> {
        self.change(tour, |entry| entry.apply(self.device_id, id, state))?;
        Ok(())
    }

    /// The pairing, if it is still the same.
    fn pairing(&self, storage: &Storage) -> Result<PairedBaseRow, OutboxError> {
        storage
            .paired_base()?
            .filter(|base| (base.base_id, base.device_id) == (self.base_id, self.device_id))
            .ok_or(OutboxError::Failed(TransferError::NotPaired.into()))
    }

    /// Remembers where Base proved itself.
    pub(super) fn store_address(&self, address: &str) -> Result<(), OutboxError> {
        let mut inner = self.shared.inner();
        let pairing = self.pairing(&inner.storage)?;
        if pairing.address != address {
            inner.storage.save_paired_base(&PairedBaseRow {
                address: address.to_owned(),
                ..pairing
            })?;
        }
        Ok(())
    }

    fn read(&self, storage: &Storage, tour: Uuid) -> Result<Entry, OutboxError> {
        self.pairing(storage)?;
        if storage.track_presence(tour)? != Presence::Live {
            return Err(OutboxError::Gone);
        }
        let row = storage.transfer_sent(self.base_id, tour)?;
        Ok(Entry::read(row.as_ref()))
    }

    pub(super) fn track(&self, tour: Uuid) -> Result<TrackRecord, OutboxError> {
        let inner = self.shared.inner();
        self.read(&inner.storage, tour)?;
        Ok(inner.storage.track(tour)?)
    }

    pub(super) fn entry(&self, tour: Uuid) -> Result<Entry, OutboxError> {
        self.read(&self.shared.inner().storage, tour)
    }

    /// The entries of the tours that wait for an answer.
    pub(super) fn waiting(&self) -> Result<Vec<Uuid>, AppError> {
        let rows = self
            .shared
            .inner()
            .storage
            .list_transfer_sent(self.base_id)?;
        let waits = |row: &SentRow| Entry::read(Some(row)).pending.is_some();
        Ok(rows
            .into_iter()
            .filter(waits)
            .map(|row| row.tour_id)
            .collect())
    }

    pub(super) fn marks(&self, tour: Uuid) -> Result<TourMarks, OutboxError> {
        let inner = self.shared.inner();
        self.read(&inner.storage, tour)?;
        Ok(TourMarks::stored(&inner.storage, tour)?)
    }

    pub(super) fn status(&self, tour: Uuid) -> Result<TourTransfer, OutboxError> {
        let inner = self.shared.inner();
        let entry = self.read(&inner.storage, tour)?;
        Ok(entry.status(&TourMarks::stored(&inner.storage, tour)?))
    }

    /// Changes the entry of a tour, if tour and pairing are still there, and
    /// returns what it is then. Deletes the package if there is no upload any
    /// more. If it cannot be stored, nothing changes.
    pub(super) fn change(
        &self,
        tour: Uuid,
        change: impl FnOnce(&mut Entry),
    ) -> Result<Entry, OutboxError> {
        self.change_after(tour, |entry| {
            change(entry);
            Ok(())
        })
    }

    /// Like `change`, if `change` does not fail. It comes after the check that
    /// tour and pairing are still there, and before the entry is stored.
    fn change_after(
        &self,
        tour: Uuid,
        change: impl FnOnce(&mut Entry) -> Result<(), AppError>,
    ) -> Result<Entry, OutboxError> {
        let mut inner = self.shared.inner();
        let (before, after) = inner.storage.lasting(|storage| {
            let changed = storage.transaction(|storage| {
                let before = self.read(storage, tour)?;
                let mut after = before.clone();
                change(&mut after)?;
                if after != before {
                    storage.save_transfer_sent(&after.to_row(self.base_id, tour)?)?;
                }
                Ok((before, after))
            });
            changed.map_err(|aborted: Aborted<OutboxError>| aborted.error)
        })?;
        if before.upload.is_some() && after.upload.is_none() {
            self.shared.delete_package(tour);
        }
        Ok(after)
    }

    // --- packages -----------------------------------------------------------

    /// Where to write a new package.
    pub(super) fn part(&self, tour: Uuid) -> Result<Part, AppError> {
        fs::create_dir_all(self.shared.outbox_dir()).map_err(io_error)?;
        let name = format!("{tour}.zip.part");
        Ok(Part(self.shared.outbox_dir().join(name)))
    }

    /// Stores a package that was written and synced, with its upload. Both
    /// come at once, so that the package of a tour that was deleted meanwhile
    /// never gets there.
    pub(super) fn add_package(
        &self,
        tour: Uuid,
        part: Part,
        upload: &Upload,
    ) -> Result<(), OutboxError> {
        // If the entry is not stored, the package is left over, and replaced
        // by the next one or deleted when the app is opened again: it may have
        // been stored in spite of the error.
        self.change_after(tour, |entry| {
            fs::rename(part.path(), self.shared.package_of(tour)).map_err(io_error)?;
            sync_dir(&self.shared.outbox_dir()).map_err(io_error)?;
            entry.upload = Some(upload.clone());
            Ok(())
        })?;
        Ok(())
    }

    /// Opens the package of an upload, `None` if it is not there completely.
    pub(super) fn open_package(&self, tour: Uuid, upload: &Upload) -> io::Result<Option<File>> {
        let path = self.shared.package_of(tour);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Ok(found) if found.is_file() && found.len() == upload.size => {
                File::open(path).map(Some)
            }
            Ok(_) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// The statuses of `tours` for the paired Base; empty without one.
pub(super) fn statuses(shared: &Shared, tours: &[Uuid]) -> Result<Vec<TourTransfer>, AppError> {
    let (rows, base) = {
        let inner = shared.inner();
        let Some(base) = inner.storage.paired_base()? else {
            return Ok(Vec::new());
        };
        (inner.storage.list_transfer_sent(base.base_id)?, base)
    };
    let mut statuses = Vec::with_capacity(tours.len());
    for tour in tours {
        // The lock is free in between: counting points takes a while.
        let marks = match TourMarks::stored(&shared.inner().storage, *tour) {
            Ok(marks) => marks,
            Err(AppError::Storage(StorageError::NotFound(_))) => continue,
            Err(e) => return Err(e),
        };
        let row = rows
            .iter()
            .find(|row| (row.base_id, row.tour_id) == (base.base_id, *tour));
        statuses.push(Entry::read(row).status(&marks));
    }
    Ok(statuses)
}

#[cfg(test)]
mod tests {
    use core_storage::{PairedBaseRow, Scope, TrackState};
    use core_track::Activity;

    use super::*;

    struct Quiet;

    impl crate::AppListener for Quiet {
        fn on_position(&self, _: &core_location::Fix) {}
        fn on_recording(&self, _: &crate::RecordingStatus) {}
        fn on_source_status(&self, _: &core_location::SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    #[test]
    fn leftovers_keep_the_packages_of_every_owner() {
        let dir = std::env::temp_dir().join(format!("core-app-outbox-owners-{}", Uuid::now_v7()));
        fs::create_dir_all(&dir).unwrap();
        let app = crate::App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
        let shared = &app.shared;
        let alex = Scope::Owner(Uuid::from_u128(0xa1));
        let tour = {
            let mut inner = shared.inner_as(Some(alex));
            let storage = &mut inner.storage;
            let tour = storage
                .create_track(None, Activity::Hike, TrackState::Finished, 1)
                .unwrap();
            let base = PairedBaseRow {
                base_id: Uuid::now_v7(),
                device_id: Uuid::now_v7(),
                key: [1; 32],
                address: "http://127.0.0.1:1/".into(),
                paired_at: 0,
            };
            storage.save_paired_base(&base).unwrap();
            let row = entry().to_row(base.base_id, tour).unwrap();
            storage.save_transfer_sent(&row).unwrap();
            tour
        };
        fs::create_dir_all(shared.outbox_dir()).unwrap();
        fs::write(shared.package_of(tour), b"x").unwrap();
        for scope in [Scope::Nobody, Scope::Owner(Uuid::from_u128(0xb2)), alex] {
            shared.inner().storage.set_scope(scope);
            shared.delete_leftovers().unwrap();
            assert!(shared.package_of(tour).exists(), "{scope:?}");
        }
        shared.inner().storage.delete_track(tour, 2).unwrap();
        shared.inner().storage.set_scope(Scope::Nobody);
        shared.delete_leftovers().unwrap();
        assert!(!shared.package_of(tour).exists());
        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    fn marks(media: &[u128]) -> TourMarks {
        TourMarks {
            tour_id: Uuid::from_u128(1),
            activity: Some(Activity::Hike),
            sections: Vec::new(),
            media: media.iter().map(|id| Uuid::from_u128(*id)).collect(),
        }
    }

    const DEVICE: Uuid = Uuid::from_u128(40);
    /// What Trail was before it paired again.
    const EARLIER: Uuid = Uuid::from_u128(41);

    /// An entry that was sent with one photo, waits with two and has an upload
    /// with three.
    fn entry() -> Entry {
        Entry {
            completed: Completed::Sent,
            missing: 0,
            done: Some(marks(&[1])),
            pending: Some(Pending {
                id: Uuid::from_u128(10),
                device_id: DEVICE,
                marks: marks(&[1, 2]),
            }),
            upload: Some(Upload {
                id: Some(Uuid::from_u128(20)),
                size: 1,
                sha256: [1; 32],
                marks: marks(&[1, 2, 3]),
                stamp: [2; 32],
            }),
        }
    }

    fn applied(id: u128, state: UploadState) -> Entry {
        let mut entry = entry();
        entry.apply(DEVICE, Uuid::from_u128(id), &state);
        entry
    }

    #[test]
    fn newer_result_settles_the_question_of_an_earlier_device() {
        let failed = UploadState::Failed { code: "x".into() };
        for (state, settles) in [
            (UploadState::Receiving { offset: 1 }, false),
            (UploadState::Importing, false),
            // Maybe before the older questions were ended.
            (failed, false),
            (UploadState::Superseded, true),
            (UploadState::DeletedInBase, true),
            (UploadState::Done { missing: 0 }, true),
        ] {
            let mut entry = entry();
            let earlier = entry.pending.as_mut().unwrap();
            earlier.device_id = EARLIER;
            entry.apply(DEVICE, Uuid::from_u128(20), &state);
            assert_eq!(entry.pending.is_none(), settles, "{state:?}");
        }
        let mut entry = entry();
        entry.pending.as_mut().unwrap().device_id = EARLIER;
        let waiting = UploadState::Waiting { missing: 0 };
        entry.apply(DEVICE, Uuid::from_u128(20), &waiting);
        let pending = entry.pending.unwrap();
        assert_eq!(pending.id, Uuid::from_u128(20));
        assert_eq!(pending.device_id, DEVICE);
    }

    #[test]
    fn results_count_for_the_marks_of_their_upload() {
        let before = entry();
        let failed = || UploadState::Failed { code: "x".into() };
        let all = [
            UploadState::Receiving { offset: 1 },
            UploadState::Importing,
            UploadState::Waiting { missing: 1 },
            UploadState::Done { missing: 0 },
            UploadState::DeletedInBase,
            UploadState::Superseded,
            failed(),
        ];
        for (i, state) in all.into_iter().enumerate() {
            // Nothing else changes anything, nor does what is not a result.
            assert_eq!(applied(30, state.clone()), before);
            if i < 2 {
                assert_eq!(applied(10, state.clone()), before);
                assert_eq!(applied(20, state), before);
            }
        }

        let done = applied(20, UploadState::Done { missing: 2 });
        assert_eq!((done.completed, done.missing), (Completed::Incomplete, 2));
        assert_eq!(done.done, Some(marks(&[1, 2, 3])));
        assert!(done.pending.is_none() && done.upload.is_none());

        let done = applied(10, UploadState::Done { missing: 0 });
        assert_eq!(done.done, Some(marks(&[1, 2])));
        assert!(done.pending.is_none() && done.upload == before.upload);

        let waits = applied(20, UploadState::Waiting { missing: 0 });
        let pending = waits.pending.unwrap();
        assert_eq!(pending.id, Uuid::from_u128(20));
        assert_eq!(pending.marks, marks(&[1, 2, 3]));
        assert!(waits.upload.is_none() && waits.done == before.done);
        let waits = applied(10, UploadState::Waiting { missing: 0 });
        assert_eq!(waits, before);

        for state in [failed(), UploadState::Superseded] {
            // The older one may still wait.
            let ended = applied(20, state.clone());
            assert!(ended.upload.is_none() && ended.pending == before.pending);
            let ended = applied(10, state);
            assert!(ended.pending.is_none() && ended.upload == before.upload);
            assert_eq!(ended.completed, Completed::Sent);
            assert_eq!(ended.done, before.done);
        }

        let deleted = applied(20, UploadState::DeletedInBase);
        assert_eq!(deleted.completed, Completed::DeletedInBase);
        assert!(deleted.pending.is_none() && deleted.upload.is_none());
    }

    #[test]
    fn entries_are_read_as_stored_and_never_as_more() {
        let (base, tour) = (Uuid::from_u128(5), Uuid::from_u128(1));
        let row = entry().to_row(base, tour).unwrap();
        assert_eq!(Entry::read(Some(&row)), entry());
        let damaged = SentRow {
            done_json: Some("{".into()),
            pending_json: None,
            ..row.clone()
        };
        let status = Entry::read(Some(&damaged)).status(&marks(&[]));
        assert_eq!(status.status, SendStatus::Updates);
        let unknown = SentRow {
            status: "x".into(),
            pending_json: None,
            ..row
        };
        let status = Entry::read(Some(&unknown)).status(&marks(&[1]));
        assert_eq!(status.status, SendStatus::NotSent);
    }
}
