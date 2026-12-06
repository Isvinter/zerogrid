//! Imports the packages that arrived, and asks the user of Base before
//! anything is replaced or created again. A package is a tour or, for an
//! upload of the kind `flight`, an IGC file, which the import of flights
//! takes in (`flights/import.rs`, which takes its own locks).
//!
//! What is to be done is in the database: each upload in the state
//! `Importing`, to be imported or, if it has an answer, to have that carried
//! out. [`ImportQueue`] only says in which order. Each receiver has a thread
//! that works on the queue of the app, one upload at a time for all of them.
//!
//! While a package is checked and unpacked, no lock is held but, where `.part`
//! files are written, `Shared::media_parts`. Nothing else changes or deletes
//! an upload in this state, nor its package (see `uploads`). Still, whatever
//! the import stores it stores only if the entry is as it was ([`unchanged`]).
//!
//! The entry changes last, after everything else that follows from a result.
//! So after a crash the same is done again, which changes nothing that is
//! done already. With the entry, everything before it lasts through a power
//! failure: only then may the device learn of a result and the package, which
//! may be the only copy here, be deleted (by `clean_up` if need be).

use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

use core_storage::{Scope, Storage, StorageError, UploadRow};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::uploads::{RESERVE, Upload, is_declined, is_no_space, uploads};
use super::{FreeSpace, Receiver, TransferEvent};
use crate::accounts::scope_of;
use crate::app::Shared;
use crate::flights::import_flight_in;
use crate::media::MEDIA_DIR;
use crate::tour_import::{import_tour_in, unpacked_size};
use crate::transfer::package_marks;
use crate::transfer::wire::{KIND_FLIGHT, UploadState};
use crate::{AppError, FlightImport, FlightMode, ImportMode, TourImport, TourMarks, TransferError};

/// What the user is asked about a tour or a flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    /// Its track is another one than in Base: take that over? Only for tours.
    Changed,
    /// It was deleted in Base: create it again?
    Deleted,
}

/// What a question is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    #[default]
    Tour,
    Flight,
}

/// A question to the user, see [`Receiver::answer_question`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub upload_id: Uuid,
    /// The tour, or the recording of a flight.
    pub tour_id: Uuid,
    /// Name of the tour; `None` for a flight.
    pub name: Option<String>,
    /// Name of the device that sent it.
    pub device: String,
    pub kind: QuestionKind,
    /// Whether it is about a tour or a flight.
    #[serde(default)]
    pub item: ItemKind,
    /// When the deleted flight began; `None` for a tour.
    #[serde(default)]
    pub start_ms: Option<i64>,
}

/// What is stored of a question.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Asked {
    kind: QuestionKind,
    name: Option<String>,
    /// As in [`UploadState::Waiting`], which a failed answer leads back to.
    missing: u32,
    /// The marks of the package, without its media; `None` for a flight.
    #[serde(default)]
    marks: Option<TourMarks>,
    /// When the deleted flight began; `None` for a tour.
    #[serde(default)]
    start_ms: Option<i64>,
}

/// What "yes" does, which is also how it is stored.
fn yes(kind: QuestionKind) -> (ImportMode, &'static str) {
    match kind {
        QuestionKind::Changed => (ImportMode::ReplaceTrack, "replace_track"),
        QuestionKind::Deleted => (ImportMode::Recreate, "recreate"),
    }
}

impl Upload {
    /// Whether the user is asked about it, or the answer is being carried out.
    fn asked(&self) -> bool {
        !self.ended() && self.stored.question.is_some()
    }

    /// The question that waits for an answer.
    fn waiting(&self) -> Option<&Asked> {
        let waiting = matches!(self.stored.state, UploadState::Waiting { .. });
        self.stored.question.as_ref().filter(|_| waiting)
    }

    /// The question whose "yes" is to be carried out, and how; `None` if the
    /// package is to be imported.
    fn answered(&self) -> Option<(&Asked, ImportMode)> {
        let asked = self.stored.question.as_ref()?;
        let (mode, answer) = yes(asked.kind);
        (self.row.answer.as_deref() == Some(answer)).then_some((asked, mode))
    }

    /// When it was created, unique among the uploads.
    fn age(&self) -> (i64, Uuid) {
        (self.row.created_at, self.row.id)
    }

    fn set(&mut self, state: UploadState, question: Option<Asked>) {
        self.stored.state = state;
        self.stored.question = question;
        self.row.answer = None;
    }

    fn ask(&mut self, question: Asked) {
        let missing = question.missing;
        self.set(UploadState::Waiting { missing }, Some(question));
    }
}

// --- the queue ----------------------------------------------------------------

/// The uploads to work on, for all receivers of the app together. Nothing else
/// is locked while this is.
#[derive(Default)]
pub(crate) struct ImportQueue {
    state: Mutex<QueueState>,
    changed: Condvar,
}

#[derive(Default)]
struct QueueState {
    /// By [`Upload::age`], so those created first come first. May hold some
    /// that are done already.
    uploads: BTreeSet<(i64, Uuid)>,
    /// Whether a thread is working on one, until its events are delivered.
    running: bool,
}

impl ImportQueue {
    fn state(&self) -> MutexGuard<'_, QueueState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds an upload that is stored as `Importing`.
    pub(super) fn add(&self, upload: &Upload) {
        self.state().uploads.insert(upload.age());
        self.changed.notify_all();
    }

    /// Ends the thread that has `closed`, after what it is working on.
    pub(super) fn close(&self, closed: &AtomicBool) {
        let state = self.state();
        closed.store(true, Ordering::SeqCst);
        drop(state);
        self.changed.notify_all();
    }

    /// Waits for the next upload; the caller works on it and then calls
    /// `finished`. `None` once `closed`.
    fn next(&self, closed: &AtomicBool) -> Option<Uuid> {
        let mut state = self.state();
        loop {
            if closed.load(Ordering::SeqCst) {
                return None;
            }
            if !state.running
                && let Some((_, id)) = state.uploads.pop_first()
            {
                state.running = true;
                return Some(id);
            }
            let woken = self.changed.wait(state);
            state = woken.unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn finished(&self) {
        self.state().running = false;
        self.changed.notify_all();
    }

    fn wait_idle(&self, timeout: Duration) -> bool {
        let waited = self
            .changed
            .wait_timeout_while(self.state(), timeout, |state| {
                state.running || !state.uploads.is_empty()
            });
        let (state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        !state.running && state.uploads.is_empty()
    }
}

// --- the receiver -------------------------------------------------------------

impl Receiver {
    /// Deletes what earlier imports left behind, begins with what is stored
    /// as to be done, and goes on with whatever comes until `self` is dropped.
    pub(super) fn start_imports(&self) -> Result<(), AppError> {
        delete_media_parts(&self.shared);
        // Of every owner, whoever is signed in.
        let rows = self
            .shared
            .inner()
            .storage
            .transfer_uploads_of_all_owners()?;
        let stored = rows.into_iter().filter_map(|row| Upload::read(row).ok());
        for upload in stored.filter(Upload::importing) {
            self.shared.imports.add(&upload);
        }
        let shared = Arc::clone(&self.shared);
        let free_space = Arc::clone(&self.options.free_space);
        let closed = Arc::clone(&self.closed);
        std::thread::Builder::new()
            .name("tour-import".to_owned())
            .spawn(move || {
                while let Some(id) = shared.imports.next(&closed) {
                    let worked = catch_unwind(AssertUnwindSafe(|| {
                        work_on(&shared, &free_space, id);
                    }));
                    if worked.is_err() {
                        tell_error(&shared, "storing the result of an import panicked");
                    }
                    shared.imports.finished();
                }
            })
            .map_err(|_| TransferError::Internal)?;
        Ok(())
    }

    /// The questions to the signed-in account that wait for an answer, the
    /// oldest first.
    pub fn questions(&self) -> Result<Vec<Question>, AppError> {
        let uploads = uploads(&self.shared.inner().storage)?;
        let question = |upload: &Upload| {
            let asked = upload.waiting()?;
            Some(Question {
                upload_id: upload.row.id,
                tour_id: upload.row.item_id,
                name: asked.name.clone(),
                device: upload.row.device_name.clone(),
                kind: asked.kind,
                item: match upload.row.kind.as_str() {
                    KIND_FLIGHT => ItemKind::Flight,
                    _ => ItemKind::Tour,
                },
                start_ms: asked.start_ms,
            })
        };
        Ok(uploads.iter().filter_map(question).collect())
    }

    /// Answers a question. "No" takes effect at once. "Yes" is stored and then
    /// carried out like an import. If that fails, the question is asked again,
    /// unless the package was damaged. [`StorageError::NotFound`] if there is
    /// no such question (any more), or it is one to another account.
    pub fn answer_question(&self, upload_id: Uuid, yes: bool) -> Result<(), AppError> {
        let upload = {
            let mut inner = self.shared.inner();
            answer(&mut inner.storage, upload_id, yes)?
        };
        if upload.ended() {
            // What is left of it is deleted when Base cleans up.
            let _ = self.shared.delete_files(&[upload_id]);
        }
        tell(&self.shared, &TransferEvent::Questions);
        if upload.importing() {
            self.shared.imports.add(&upload);
        }
        Ok(())
    }

    /// Waits until there is nothing left to import and the listener was told
    /// of everything. Returns `false` if that takes longer than `timeout`.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        self.shared.imports.wait_idle(timeout)
    }
}

/// Stores the answer to a question and, if it is "no", what follows from it.
fn answer(storage: &mut Storage, id: Uuid, is_yes: bool) -> Result<Upload, AppError> {
    let row = storage.transfer_upload(id)?;
    let row = row.filter(|row| scope_of(row.owner) == storage.scope());
    let mut upload = Upload::read(row.ok_or(StorageError::NotFound(id))?)?;
    let asked = upload.waiting().ok_or(StorageError::NotFound(id))?.clone();
    if is_yes {
        let (_, answer) = yes(asked.kind);
        upload.set(UploadState::Importing, Some(asked));
        upload.row.answer = Some(answer.to_owned());
    } else {
        let state = match asked.kind {
            QuestionKind::Changed => {
                let marks = asked.marks.as_ref().ok_or(TransferError::Internal)?;
                decline(storage, marks)?;
                UploadState::Done {
                    missing: asked.missing,
                }
            }
            QuestionKind::Deleted => UploadState::DeletedInBase,
        };
        upload.set(state, None);
    }
    upload.save_lasting(storage)?;
    Ok(upload)
}

/// Remembers that the user does not want this track, unless Base has it by
/// now.
fn decline(storage: &mut Storage, marks: &TourMarks) -> Result<(), AppError> {
    let has_it = match TourMarks::stored(storage, marks.tour_id) {
        Ok(stored) => stored.same_track(marks),
        // It was deleted meanwhile.
        Err(AppError::Storage(StorageError::NotFound(_))) => false,
        Err(e) => return Err(e),
    };
    if has_it {
        storage.delete_transfer_declined(marks.tour_id)?;
    } else {
        let json = serde_json::to_string(marks).map_err(|_| TransferError::Internal)?;
        storage.save_transfer_declined(marks.tour_id, &json)?;
    }
    Ok(())
}

/// Deletes the files that imports (and added photos) left in the media folder
/// when Base ended. Does nothing while there may be others in use; they are
/// deleted some other time.
fn delete_media_parts(shared: &Shared) {
    let _alone = match shared.media_parts.try_write() {
        Ok(alone) => alone,
        Err(TryLockError::Poisoned(alone)) => alone.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    let Ok(entries) = fs::read_dir(shared.data_dir.join(MEDIA_DIR)) else {
        return;
    };
    for entry in entries.flatten() {
        let is_part = entry.file_name().as_encoded_bytes().ends_with(b".part");
        // Not what a link points to.
        if is_part && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

// --- the listener -------------------------------------------------------------

/// Tells the listener, with no lock held. If it panics, everything goes on.
pub(super) fn tell(shared: &Shared, event: &TransferEvent) {
    let _ = catch_unwind(AssertUnwindSafe(|| shared.listener.on_transfer(event)));
}

fn tell_error(shared: &Shared, message: &str) {
    let _ = catch_unwind(AssertUnwindSafe(|| shared.listener.on_error(message)));
}

// --- the import ---------------------------------------------------------------

/// Why nothing came of an import.
struct Failure {
    /// Its code is what the device is told, unless there is `code`.
    error: TransferError,
    /// A more exact code for the device.
    code: Option<&'static str>,
    /// Only for the listener of Base.
    reason: String,
    /// Whether the package is not the announced one (any more). Then a "yes"
    /// cannot be tried again.
    damaged: bool,
}

impl Failure {
    fn new(error: TransferError, reason: impl Into<String>) -> Failure {
        Failure {
            error,
            code: None,
            reason: reason.into(),
            damaged: false,
        }
    }

    fn code(&self) -> &'static str {
        self.code.unwrap_or_else(|| self.error.code())
    }

    /// A file that cannot be a flight is as good as damaged: it stays what it
    /// is, so a "yes" would fail again.
    fn of_flight(error: AppError) -> Failure {
        match error {
            AppError::FlightRecording(_) | AppError::FlightTooLarge => Failure {
                code: Some(error.code()),
                ..Failure::damaged(&error.to_string())
            },
            error => error.into(),
        }
    }

    fn damaged(reason: &str) -> Failure {
        Failure {
            damaged: true,
            ..Failure::new(TransferError::Rejected, reason)
        }
    }
}

impl From<AppError> for Failure {
    fn from(error: AppError) -> Self {
        let kind = match &error {
            AppError::TourPackage(_) | AppError::MediaEntry(_) => TransferError::Rejected,
            AppError::Storage(e) if e.is_refusal() => TransferError::Rejected,
            AppError::MediaNoSpace(_) => TransferError::BaseFull,
            AppError::Storage(e) if e.is_full() => TransferError::BaseFull,
            _ => TransferError::Internal,
        };
        Failure::new(kind, error.to_string())
    }
}

impl From<StorageError> for Failure {
    fn from(error: StorageError) -> Self {
        AppError::from(error).into()
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        let kind = match is_no_space(&error) {
            true => TransferError::BaseFull,
            false => TransferError::Internal,
        };
        Failure::new(kind, error.to_string())
    }
}

/// Imports an upload or carries out its answer, stores the result and tells
/// the listener. If not even a failure can be stored, the upload stays as it
/// is, and the next receiver opened tries again. One that the first sign-in
/// took over while it was imported is tried again at once.
fn work_on(shared: &Shared, free_space: &FreeSpace, id: Uuid) {
    let found = shared.inner().storage.transfer_upload(id);
    let upload = match found.and_then(|row| row.map(Upload::read).transpose()) {
        Ok(Some(upload)) if upload.importing() => upload,
        Ok(_) => return,
        Err(e) => return tell_error(shared, &format!("an upload cannot be read: {e}")),
    };
    // Everything is for the owner of the upload, whoever is signed in.
    let owner = scope_of(upload.row.owner);
    let imported = catch_unwind(AssertUnwindSafe(|| {
        import(shared, free_space, &upload, owner)
    }));
    let imported = imported.unwrap_or_else(|_| {
        let reason = "the import panicked";
        Err(Failure::new(TransferError::Internal, reason))
    });
    if imported.is_err() && claimed_meanwhile(shared, &upload) {
        // Nothing is created without owner after the first sign-in: tried
        // again at once, for the owner it has now. That happens only once.
        shared.imports.add(&upload);
        return;
    }
    let stored = imported.or_else(|failure| {
        let reason = format!("something received was not imported: {}", failure.reason);
        let stored = store_failure(shared, &upload, &failure, owner);
        tell_error(shared, &reason);
        stored
    });
    match stored {
        Ok(stored) => {
            // What came in goes on to the server (after a failure the round finds nothing).
            shared.changed_locally();
            if stored.ended {
                // What is left of it is deleted when Base cleans up.
                let _ = shared.delete_files(&[id]);
            }
            for event in &stored.events {
                tell(shared, event);
            }
        }
        Err(e) => {
            let reason = format!("the result of an import was not stored: {}", e.reason);
            tell_error(shared, &reason);
        }
    }
}

/// Whether the first sign-in gave `upload`, read without owner, one since.
fn claimed_meanwhile(shared: &Shared, upload: &Upload) -> bool {
    let now = shared.inner().storage.transfer_upload(upload.row.id);
    upload.row.owner.is_none() && matches!(now, Ok(Some(row)) if row.owner.is_some())
}

/// What is left to do once a result is stored.
struct StoredResult {
    ended: bool,
    events: Vec<TransferEvent>,
}

/// Imports `upload`, seeing the entries of `owner`, its owner.
fn import(
    shared: &Shared,
    free_space: &FreeSpace,
    upload: &Upload,
    owner: Scope,
) -> Result<StoredResult, Failure> {
    if upload.row.kind == KIND_FLIGHT {
        return import_flight(shared, upload, owner);
    }
    let package = shared.package_path(upload.row.id);
    check_bytes(&package, &upload.row)?;
    let marks = package_marks(&package)?;
    if marks.tour_id != upload.row.item_id {
        let reason = "the package is of another tour than announced";
        return Err(Failure::new(TransferError::Rejected, reason));
    }
    check_space(shared, free_space, &package)?;
    if !supersede_others(shared, upload, owner)? {
        return Ok(superseded());
    }
    let mode = match upload.answered() {
        Some((_, mode)) => mode,
        None => ImportMode::Default,
    };
    let import = import_tour_in(shared, &package, mode, Some(owner))?;
    store_result(shared, upload, mode, marks, import, owner)
}

fn superseded() -> StoredResult {
    StoredResult {
        ended: true,
        events: Vec::new(),
    }
}

/// Imports an IGC file. Its id is that of its recording, which `begin`
/// checked, so every upload of it has the same bytes.
fn import_flight(shared: &Shared, upload: &Upload, owner: Scope) -> Result<StoredResult, Failure> {
    let package = shared.package_path(upload.row.id);
    check_bytes(&package, &upload.row)?;
    // As large as announced, which is no more than a flight may be.
    let bytes = fs::read(&package)?;
    if !supersede_others(shared, upload, owner)? {
        return Ok(superseded());
    }
    // The only question about a flight is whether to create it again.
    let mode = match upload.answered() {
        Some(_) => FlightMode::Recreate,
        None => FlightMode::Default,
    };
    let name = match &upload.stored.name {
        Some(name) => name.clone(),
        None => format!("{}.igc", upload.row.item_id),
    };
    let import = import_flight_in(shared, &bytes, &name, mode, Some(owner));
    let import = import.map_err(Failure::of_flight)?;
    store_flight_result(shared, upload, import, owner)
}

/// Checks that the package is exactly what was announced. Nothing else may be
/// read from it before.
fn check_bytes(package: &Path, row: &UploadRow) -> Result<(), Failure> {
    let found = match fs::symlink_metadata(package) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(Failure::damaged("the package is missing"));
        }
        found => found?,
    };
    if !found.is_file() || found.len() != row.size {
        return Err(Failure::damaged("the package has not the announced size"));
    }
    let mut file = File::open(package)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(length) => hash.update(&buffer[..length]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    if <[u8; 32]>::from(hash.finalize()) != row.sha256 {
        return Err(Failure::damaged("the package has another checksum"));
    }
    Ok(())
}

/// Checks that there is space for everything in the package, and the reserve.
fn check_space(shared: &Shared, free_space: &FreeSpace, package: &Path) -> Result<(), Failure> {
    let needed = unpacked_size(package)?.and_then(|size| size.checked_add(RESERVE));
    let dir = shared.data_dir.join(MEDIA_DIR);
    fs::create_dir_all(&dir)?;
    let free = free_space(&dir)?;
    if needed.is_none_or(|needed| free < needed) {
        let reason = "there is not enough space to unpack the package";
        return Err(Failure::new(TransferError::BaseFull, reason));
    }
    Ok(())
}

/// Fails if the entry of `upload` is not the one it was read from any more.
fn unchanged(storage: &Storage, upload: &Upload) -> Result<(), Failure> {
    if storage.transfer_upload(upload.row.id)?.as_ref() == Some(&upload.row) {
        return Ok(());
    }
    let reason = "its entry was changed meanwhile";
    Err(Failure::new(TransferError::Internal, reason))
}

/// Only the newest question about a tour counts, also if an older one has been
/// answered but that was not carried out yet. So `upload`, whose package is
/// good, ends all older ones, from any device. But if there is one about a
/// newer upload, `upload` itself ends, and this returns `false`.
fn supersede_others(shared: &Shared, upload: &Upload, owner: Scope) -> Result<bool, Failure> {
    let (go_on, ended) = {
        let mut inner = shared.inner_as(Some(owner));
        let storage = &mut inner.storage;
        unchanged(storage, upload)?;
        let same_tour = |other: &Upload| {
            (other.row.kind == upload.row.kind && other.row.item_id == upload.row.item_id)
                && other.row.id != upload.row.id
        };
        let mut ended: Vec<Upload> = uploads(storage)?;
        ended.retain(|other| other.asked() && same_tour(other));
        let go_on = ended.iter().all(|other| other.age() < upload.age());
        if !go_on {
            ended = vec![upload.clone()];
        }
        for other in &mut ended {
            other.set(UploadState::Superseded, None);
            other.save_lasting(storage)?;
        }
        (go_on, ended)
    };
    if go_on && !ended.is_empty() {
        let ids: Vec<Uuid> = ended.iter().map(|other| other.row.id).collect();
        // What is left of them is deleted when Base cleans up.
        let _ = shared.delete_files(&ids);
        tell(shared, &TransferEvent::Questions);
    }
    Ok(go_on)
}

/// Stores what came of an import: it is done, or the user is asked. The
/// entry comes last, see above.
fn store_result(
    shared: &Shared,
    upload: &Upload,
    mode: ImportMode,
    marks: TourMarks,
    import: TourImport,
    owner: Scope,
) -> Result<StoredResult, Failure> {
    let mut inner = shared.inner_as(Some(owner));
    let storage = &mut inner.storage;
    unchanged(storage, upload)?;
    let mut unknown = HashSet::new();
    for id in &marks.media {
        if !storage.media_known(*id)? {
            unknown.insert(*id);
        }
    }
    let missing = u32::try_from(unknown.len()).unwrap_or(u32::MAX);
    let marks = TourMarks {
        media: Vec::new(),
        ..marks
    };

    let mut events = Vec::new();
    let track_differs = mode == ImportMode::Default
        && matches!(
            import,
            TourImport::Merged {
                track_changed: true,
                ..
            }
        );
    let question = match &import {
        TourImport::Deleted { name, .. } => Some((QuestionKind::Deleted, name)),
        TourImport::Merged { track, .. } if track_differs && !is_declined(storage, &marks)? => {
            Some((QuestionKind::Changed, &track.name))
        }
        _ => None,
    };
    let question = question.map(|(kind, name)| Asked {
        kind,
        name: name.clone(),
        missing,
        marks: Some(marks),
        start_ms: None,
    });

    let received = match import {
        TourImport::Imported { track, added } => Some((track, added, true)),
        TourImport::Merged {
            track,
            added,
            track_changed,
        } => {
            let replaced = mode == ImportMode::ReplaceTrack && track_changed;
            (added > 0 || replaced).then_some((track, added, false))
        }
        TourImport::Deleted { .. } => None,
    };
    if let Some((track, added, is_new)) = received {
        events.push(TransferEvent::Received {
            track_id: track.id,
            name: track.name,
            device: upload.row.device_name.clone(),
            added,
            missing,
            is_new,
            owner: upload.row.owner,
        });
    }

    let mut result = upload.clone();
    match question {
        Some(question) => {
            result.ask(question);
            events.push(TransferEvent::Questions);
        }
        None => {
            // Base has the track of the package now, or the user just decided:
            // what was declined before does not matter any more.
            if !track_differs {
                storage.delete_transfer_declined(upload.row.item_id)?;
            }
            result.set(UploadState::Done { missing }, None);
        }
    }
    set_last_sent(storage, upload, &mut events)?;
    result.save_lasting(storage)?;
    Ok(StoredResult {
        ended: result.ended(),
        events,
    })
}

/// Stores what came of the import of a flight, like [`store_result`]. Only
/// whether to create a deleted flight again is asked here; whether a
/// recording is of a flight that is there already is the question of the
/// recording, which no device waits for.
fn store_flight_result(
    shared: &Shared,
    upload: &Upload,
    import: FlightImport,
    owner: Scope,
) -> Result<StoredResult, Failure> {
    let mut inner = shared.inner_as(Some(owner));
    let storage = &mut inner.storage;
    unchanged(storage, upload)?;
    let recording = upload.row.item_id;
    let received = |flight| -> Result<TransferEvent, Failure> {
        let row = storage.recording(recording)?;
        let row = row.ok_or(StorageError::NotFound(recording))?;
        Ok(TransferEvent::FlightReceived {
            recording,
            flight,
            start_ms: row.times().0,
            device: upload.row.device_name.clone(),
            owner: upload.row.owner,
        })
    };
    let mut events = Vec::new();
    let mut result = upload.clone();
    match import {
        FlightImport::Imported { flight } => {
            events.push(received(Some(flight))?);
            result.set(UploadState::Done { missing: 0 }, None);
        }
        FlightImport::Waiting { .. } => {
            events.push(received(None)?);
            events.push(TransferEvent::Questions);
            result.set(UploadState::Done { missing: 0 }, None);
        }
        FlightImport::Known { .. } => result.set(UploadState::Done { missing: 0 }, None),
        FlightImport::Deleted { start_ms, .. } => {
            result.ask(Asked {
                kind: QuestionKind::Deleted,
                name: None,
                missing: 0,
                marks: None,
                start_ms: Some(start_ms),
            });
            events.push(TransferEvent::Questions);
        }
    }
    set_last_sent(storage, upload, &mut events)?;
    result.save_lasting(storage)?;
    Ok(StoredResult {
        ended: result.ended(),
        events,
    })
}

/// Notes when the device of `upload` last sent something.
fn set_last_sent(
    storage: &mut Storage,
    upload: &Upload,
    events: &mut Vec<TransferEvent>,
) -> Result<(), Failure> {
    if let Some(device) = storage.transfer_device(upload.row.device_id)? {
        // When it was sent, not when it was imported or answered. The answer
        // to an older question must not set it back.
        let sent_at = upload.row.updated_at;
        let last = device.last_sent_at.map_or(sent_at, |at| at.max(sent_at));
        storage.set_transfer_device_last_sent(device.id, last)?;
        events.push(TransferEvent::Devices);
    }
    Ok(())
}

/// Stores that an import failed. After an answer the question is asked again,
/// if that makes sense.
fn store_failure(
    shared: &Shared,
    upload: &Upload,
    failure: &Failure,
    owner: Scope,
) -> Result<StoredResult, Failure> {
    let code = failure.code().to_owned();
    let mut events = vec![TransferEvent::Failed {
        device: upload.row.device_name.clone(),
        code: code.clone(),
        owner: upload.row.owner,
    }];
    let mut result = upload.clone();
    match upload.answered() {
        Some((asked, _)) if !failure.damaged => {
            result.ask(asked.clone());
            events.push(TransferEvent::Questions);
        }
        _ => result.set(UploadState::Failed { code }, None),
    }
    let mut inner = shared.inner_as(Some(owner));
    unchanged(&inner.storage, upload)?;
    result.save_lasting(&mut inner.storage)?;
    Ok(StoredResult {
        ended: result.ended(),
        events,
    })
}

#[cfg(test)]
mod tests {
    use core_storage::{MediaKind, MediaSource};

    use serde_json::json;

    use super::*;
    use crate::receive::uploads::tests::{Dir, options};
    use crate::{App, MediaInput};

    const LONG: Duration = Duration::from_secs(60);

    const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>T</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

    /// The package of a tour with two photos.
    fn package(dir: &Dir) -> (Uuid, std::path::PathBuf) {
        let trail = dir.open();
        let tour = trail.import_gpx(GPX, None).unwrap()[0].id;
        for name in ["a.jpg", "b.jpg"] {
            fs::write(trail.media_dir().join(name), name).unwrap();
            let photo = MediaInput {
                kind: MediaKind::Photo,
                source: MediaSource::Camera,
                file: Some(format!("media/{name}")),
                text: None,
                time_ms: None,
                lat: None,
                lon: None,
            };
            trail.add_track_media(tour, Some(0), photo).unwrap();
        }
        let zip = dir.path().join("tour.zip");
        trail.export_tour(tour, &zip, 0).unwrap();
        (tour, zip)
    }

    fn media_files(app: &App) -> usize {
        fs::read_dir(app.media_dir()).unwrap().count()
    }

    /// Hands a package over to the import, like `finish`.
    fn hand_over(app: &App, tour: Uuid, zip: &Path, created_at: i64) -> Uuid {
        hand_over_bytes(app, "tour", tour, &fs::read(zip).unwrap(), created_at)
    }

    /// Hands a package of `kind` about `item` over to the import.
    fn hand_over_bytes(app: &App, kind: &str, item: Uuid, bytes: &[u8], created_at: i64) -> Uuid {
        let mut upload = Upload {
            row: UploadRow {
                id: Uuid::now_v7(),
                device_id: Uuid::nil(),
                device_name: "T".into(),
                kind: kind.into(),
                item_id: item,
                size: bytes.len() as u64,
                sha256: crate::wire::sha256(bytes),
                received: bytes.len() as u64,
                state_json: String::new(),
                answer: None,
                created_at,
                updated_at: 0,
                owner: None,
            },
            stored: crate::receive::uploads::Stored {
                state: UploadState::Importing,
                question: None,
                name: None,
            },
        };
        let path = app.shared.package_path(upload.row.id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        upload.set(UploadState::Importing, None);
        upload
            .save_lasting(&mut app.shared.inner().storage)
            .unwrap();
        app.shared.imports.add(&upload);
        upload.row.id
    }

    fn state(app: &App, id: Uuid) -> UploadState {
        let row = app.shared.inner().storage.transfer_upload(id).unwrap();
        Upload::read(row.unwrap()).unwrap().stored.state
    }

    const ALEX: Uuid = Uuid::from_u128(0xa1);

    /// What the first sign-in of `user` stores, as `store_session` does.
    fn claim(shared: &Shared, user: Uuid) {
        let row = core_storage::AccountRow {
            user_id: user,
            login: "alex".into(),
            display: "Alex".into(),
            server: "http://192.0.2.1:8080".into(),
            device_id: Uuid::from_u128(0xd1),
            token: None,
            verifier: None,
            cursor: 0,
            added_at: 1,
            last_login_at: None,
            last_sync_at: None,
            sync_level: 1,
        };
        let mut inner = shared.inner();
        let claimed = inner.storage.transaction(|storage| {
            storage.save_account(&row)?;
            storage.claim_unowned(user)
        });
        claimed.unwrap();
        inner.storage.set_scope(Scope::Owner(user));
    }

    fn unowned_tours_and_flights(app: &App) -> (u64, u64) {
        let counts = app.shared.inner().storage.unowned_counts().unwrap();
        (counts.tours, counts.flights)
    }

    #[test]
    fn a_tour_received_while_the_first_account_claims_goes_to_it() {
        let (trail, base) = (Dir::new("claim-trail"), Dir::new("claim-base"));
        let (tour, zip) = package(&trail);
        let app = base.open();
        // No receiver: nothing works on it but this test.
        let id = hand_over(&app, tour, &zip, 1);
        let row = app.shared.inner().storage.transfer_upload(id).unwrap();
        let upload = Upload::read(row.unwrap()).unwrap();
        // As `work_on` and `import` do: the owner is read once, before the
        // import ...
        let owner = scope_of(upload.row.owner);
        assert_eq!(owner, Scope::Unowned);
        assert!(matches!(
            supersede_others(&app.shared, &upload, owner),
            Ok(true)
        ));
        // ... and the first sign-in claims while the files are copied.
        claim(&app.shared, ALEX);
        let package = app.shared.package_path(id);
        let imported = import_tour_in(&app.shared, &package, ImportMode::Default, Some(owner));
        assert_eq!(unowned_tours_and_flights(&app), (0, 0));
        assert!(
            matches!(imported, Err(AppError::Storage(StorageError::NoOwner))),
            "{imported:?}"
        );

        // Tried again, it goes to the new owner.
        work_on(&app.shared, &options().free_space, id);
        assert_eq!(state(&app, id), UploadState::Done { missing: 0 });
        assert!(app.list_tracks().unwrap().iter().any(|t| t.id == tour));
        assert_eq!(unowned_tours_and_flights(&app), (0, 0));
    }

    #[test]
    fn a_flight_received_while_the_first_account_claims_goes_to_it() {
        const GAGGLE: &[u8] = include_bytes!("../../../../fixtures/flights/gaggle.igc");
        let base = Dir::new("claim-flight-base");
        let app = base.open();
        let shared = Arc::clone(&app.shared);
        // Between reading the upload's owner and storing the flight.
        *app.shared.before_flight.lock().unwrap() = Some(Box::new(move || claim(&shared, ALEX)));
        let receiver = app.receiver(options()).unwrap();
        let recording = core_transfer::recording_id(&crate::wire::sha256(GAGGLE));
        let id = hand_over_bytes(&app, KIND_FLIGHT, recording, GAGGLE, 1);
        assert!(receiver.wait_idle(LONG));
        assert!(app.shared.before_flight.lock().unwrap().is_none());
        assert_eq!(unowned_tours_and_flights(&app), (0, 0));
        assert_eq!(state(&app, id), UploadState::Done { missing: 0 });
        let recordings = app.shared.inner().storage.recordings().unwrap();
        assert!(recordings.iter().any(|row| row.id == recording));
    }

    #[test]
    fn panic_while_storing_undoes_everything() {
        let (trail, base) = (Dir::new("panic-trail"), Dir::new("panic-base"));
        let (tour, zip) = package(&trail);
        let app = base.open();
        let receiver = app.receiver(options()).unwrap();
        *app.shared.before_commit.lock().unwrap() =
            Some(Box::new(|_| panic!("expected in this test")));
        let failed = hand_over(&app, tour, &zip, 1);
        assert!(receiver.wait_idle(LONG));
        let code = "transfer_internal".to_owned();
        assert_eq!(state(&app, failed), UploadState::Failed { code });
        assert!(app.list_tracks().unwrap().is_empty());

        // Nothing written later ends up in a transaction that stayed open.
        let other = app.import_gpx(GPX, None).unwrap()[0].id;
        drop((receiver, app));
        let app = base.open();
        let tours = || app.list_tracks().unwrap().into_iter().map(|t| t.id);
        assert!(tours().eq([other]));

        // The same thread goes on after a panic, too.
        let receiver = app.receiver(options()).unwrap();
        *app.shared.before_commit.lock().unwrap() =
            Some(Box::new(|_| panic!("expected in this test")));
        hand_over(&app, tour, &zip, 2);
        let done = hand_over(&app, tour, &zip, 3);
        assert!(receiver.wait_idle(LONG));
        assert_eq!(state(&app, done), UploadState::Done { missing: 0 });
        assert_eq!(tours().count(), 2);
        for photo in app.tour_marks(tour).unwrap().media {
            assert!(app.media_path(photo).unwrap().is_file());
        }
    }

    #[test]
    #[cfg(unix)]
    fn failed_sync_of_the_files_undoes_everything() {
        use std::os::unix::fs::PermissionsExt;

        let (trail, base) = (Dir::new("sync-trail"), Dir::new("sync-base"));
        let (tour, zip) = package(&trail);
        let app = base.open();
        let media = app.media_dir();
        // It can be written to but not opened, unless by root.
        let allow = |dir: &Path, mode| {
            fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
        };
        allow(&media, 0o300);
        let for_all = File::open(&media).is_ok();
        allow(&media, 0o700);
        if for_all {
            return;
        }
        let dir = media.clone();
        *app.shared.before_commit.lock().unwrap() = Some(Box::new(move |_| allow(&dir, 0o300)));
        let failed = app.import_tour(&zip, ImportMode::Default);
        allow(&media, 0o700);
        assert_eq!(failed.unwrap_err().code(), "media_file");
        assert!(app.list_tracks().unwrap().is_empty());
        assert_eq!(media_files(&app), 0);

        // Without new files there is nothing to sync.
        app.import_tour(&zip, ImportMode::Default).unwrap();
        let dir = media.clone();
        *app.shared.before_commit.lock().unwrap() = Some(Box::new(move |_| allow(&dir, 0o300)));
        let again = app.import_tour(&zip, ImportMode::Default);
        allow(&media, 0o700);
        assert!(matches!(
            again.unwrap(),
            TourImport::Merged { added: 0, .. }
        ));
        assert_eq!(app.tour_marks(tour).unwrap().media.len(), 2);
    }

    #[test]
    fn files_stay_if_the_outcome_is_unclear() {
        let (trail, base) = (Dir::new("unclear-trail"), Dir::new("unclear-base"));
        let (tour, zip) = package(&trail);
        let app = base.open();
        // SQLite ends the transaction before its COMMIT, which then fails.
        let db = rusqlite::Connection::open(base.path().join("app.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TRIGGER ends BEFORE INSERT ON transfer_declined
             BEGIN SELECT RAISE(ROLLBACK, 'expected in this test'); END",
        )
        .unwrap();
        *app.shared.before_commit.lock().unwrap() = Some(Box::new(move |storage| {
            storage.save_transfer_declined(tour, "").unwrap_err();
        }));
        let failed = app.import_tour(&zip, ImportMode::Default);
        assert_eq!(failed.unwrap_err().code(), "storage");
        assert!(app.list_tracks().unwrap().is_empty());
        assert_eq!(media_files(&app), 2);
        // They are in nobody's way.
        app.import_tour(&zip, ImportMode::Default).unwrap();
        for photo in app.tour_marks(tour).unwrap().media {
            assert!(app.media_path(photo).unwrap().is_file());
        }
    }

    #[test]
    fn only_unused_media_parts_are_deleted() {
        let dir = Dir::new("media-parts");
        let app = dir.open();
        let part = app.media_dir().join("x.part");
        fs::write(&part, b"x").unwrap();
        let in_use = app.shared.keep_media_parts();
        let _one = app.receiver(options()).unwrap();
        assert!(part.exists());
        drop(in_use);
        let _two = app.receiver(options()).unwrap();
        assert!(!part.exists());
    }

    #[test]
    fn stored_questions_about_tours_are_still_read() {
        let trail = Dir::new("stored-trail");
        let (tour, zip) = package(&trail);
        let marks = package_marks(&zip).unwrap();
        // As Base stored them before there were flights.
        let old = json!({
            "state": { "kind": "waiting", "missing": 1 },
            "question": { "kind": "changed", "name": "T", "missing": 1, "marks": marks },
        });
        let stored: crate::receive::uploads::Stored = serde_json::from_value(old).unwrap();
        let asked = stored.question.unwrap();
        assert_eq!(asked.marks.unwrap().tour_id, tour);
        assert_eq!((asked.start_ms, stored.name), (None, None));
    }

    #[test]
    fn errors_have_the_code_of_their_cause() {
        let code = |error: AppError| Failure::from(error).error.code();
        let text = || "x".to_owned();
        assert_eq!(code(AppError::TourPackage(text())), "transfer_rejected");
        assert_eq!(code(AppError::MediaEntry(text())), "transfer_rejected");
        assert_eq!(code(AppError::MediaNoSpace(text())), "transfer_base_full");
        assert_eq!(code(AppError::MediaFile(text())), "transfer_internal");
        assert_eq!(code(AppError::RecordingActive), "transfer_internal");
        let refused = StorageError::Invalid(text());
        assert_eq!(code(refused.into()), "transfer_rejected");
        let corrupt = StorageError::Corrupt(text());
        assert_eq!(code(corrupt.into()), "transfer_internal");
        let full = io::Error::from(io::ErrorKind::StorageFull);
        assert_eq!(Failure::from(full).error, TransferError::BaseFull);
    }
}
