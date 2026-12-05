//! Takes packages in, piece by piece, and says what Base has of a tour or a
//! flight. The package of a flight is its IGC file.
//!
//! An upload is an entry in the database and a file in [`INCOMING_DIR`], which
//! comes after the entry and goes after it: a file without an entry is left
//! over. A position is confirmed once its bytes are safely in the file and the
//! entry says so. Every step first makes up for what a crash left behind.
//!
//! Locks are taken in this order: the turn of a device that begins an upload,
//! the lock of one upload, `Receiver::auth`, `Shared::inner`. The first two are
//! [`IdLocks`], and only they are held while a file is read or written. An
//! entry may disappear while only the lock of its upload is held. So whoever
//! changes it checks, under the same lock of `Shared::inner`, that it is still
//! there and its device still paired ([`own_upload`]). Whoever deletes it then
//! waits for the lock of the upload to delete the file, so that nothing writes
//! to that any more. Only `finish`, with both locks, ends the state
//! `Receiving`. From then on neither an upload nor its package is touched by
//! anything here, until it has ended; `import` alone goes on with it, and
//! changes the entry under the lock of `Shared::inner` only.
//!
//! What Base has of a flight is read under `Shared::flight_files`, which comes
//! before `Shared::inner` (see `flights/files.rs`), with no other lock held.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use core_storage::{DeviceRow, Presence, Storage, StorageError, UploadRow};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::import::Asked;
use super::{Authorized, Receiver, Reply};
use crate::accounts::scope_of;
use crate::app::{ScopedInner, Shared};
use crate::flights::files::{self, MAX_IGC_BYTES};
use crate::transfer::wire::{
    self, BeginUpload, CompareReply, CompareState, KIND_FLIGHT, KIND_TOUR, UploadReply, UploadState,
};
use crate::{AppError, TourMarks, TransferError, recording_id};

/// Folder of the packages, next to the database: `<upload>.part` until
/// `finish`, then `<upload>.zip`.
const INCOMING_DIR: &str = "incoming";
/// Free space that must remain besides the package and what is unpacked of it.
pub(super) const RESERVE: u64 = 1 << 30;
/// An unfinished upload is deleted this long after its last new piece.
const PARTIAL_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// One lock for each id in use. They belong to the app, so that all its
/// receivers share them.
#[derive(Default)]
pub(crate) struct IdLocks(Mutex<HashMap<Uuid, Weak<Mutex<()>>>>);

impl IdLocks {
    fn get(&self, id: Uuid) -> Arc<Mutex<()>> {
        let mut locks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(&id).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::default();
        locks.insert(id, Arc::downgrade(&lock));
        lock
    }
}

/// A panic while the lock was held leaves no more behind than a crash.
fn hold(lock: &Mutex<()>) -> MutexGuard<'_, ()> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What [`UploadRow::state_json`] holds.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Stored {
    /// The position in `Receiving` means nothing here, see [`Upload::state`].
    pub(super) state: UploadState,
    /// What the user is asked while the state is `Waiting`. It stays while the
    /// answer, [`UploadRow::answer`], is carried out in the state `Importing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) question: Option<Asked>,
    /// What a flight is called, [`BeginUpload::name`]. Only shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
}

#[derive(Clone)]
pub(super) struct Upload {
    pub(super) row: UploadRow,
    pub(super) stored: Stored,
}

impl Upload {
    pub(super) fn read(row: UploadRow) -> Result<Upload, StorageError> {
        let stored = serde_json::from_str(&row.state_json)
            .map_err(|e| StorageError::Corrupt(format!("state of an upload: {e}")))?;
        Ok(Upload { row, stored })
    }

    fn to_row(&self) -> Result<UploadRow, AppError> {
        let state_json =
            serde_json::to_string(&self.stored).map_err(|_| TransferError::Internal)?;
        Ok(UploadRow {
            state_json,
            ..self.row.clone()
        })
    }

    fn save(&self, storage: &mut Storage) -> Result<(), AppError> {
        Ok(storage.save_transfer_upload(&self.to_row()?)?)
    }

    /// Like `save`, and makes it and everything stored before last through a
    /// power failure.
    pub(super) fn save_lasting(&self, storage: &mut Storage) -> Result<(), AppError> {
        Ok(storage.save_transfer_upload_lasting(&self.to_row()?)?)
    }

    /// The state with the confirmed position, which is [`UploadRow::received`].
    fn state(&self) -> UploadState {
        match &self.stored.state {
            UploadState::Receiving { .. } => UploadState::Receiving {
                offset: self.row.received,
            },
            state => state.clone(),
        }
    }

    fn receiving(&self) -> bool {
        matches!(self.stored.state, UploadState::Receiving { .. })
    }

    pub(super) fn importing(&self) -> bool {
        matches!(self.stored.state, UploadState::Importing)
    }

    /// Whether nothing happens to it any more and its package is not needed.
    pub(super) fn ended(&self) -> bool {
        match self.stored.state {
            UploadState::Receiving { .. }
            | UploadState::Importing
            | UploadState::Waiting { .. } => false,
            UploadState::Done { .. }
            | UploadState::DeletedInBase
            | UploadState::Superseded
            | UploadState::Failed { .. } => true,
        }
    }

    fn is_for(&self, begin: &BeginUpload) -> bool {
        let row = &self.row;
        (row.kind == begin.kind && row.item_id == begin.item_id)
            && (row.size == begin.size && row.sha256 == begin.sha256)
    }

    fn reply(&self, status: u16) -> Answer {
        json(
            status,
            &UploadReply {
                id: self.row.id,
                state: self.state(),
            },
        )
    }
}

/// All uploads, the oldest first, without those whose state cannot be read:
/// nothing may be done to them.
pub(super) fn uploads(storage: &Storage) -> Result<Vec<Upload>, StorageError> {
    let rows = storage.list_transfer_uploads()?;
    Ok(rows
        .into_iter()
        .filter_map(|row| Upload::read(row).ok())
        .collect())
}

/// Deletes the entries of those unfinished uploads that `which` is true for.
/// The caller passes them on to [`Shared::delete_files`] without any lock.
pub(super) fn delete_partials(
    storage: &mut Storage,
    which: impl Fn(&UploadRow) -> bool,
) -> Result<Vec<Uuid>, StorageError> {
    let mut deleted = Vec::new();
    for upload in uploads(storage)? {
        if upload.receiving() && which(&upload.row) {
            storage.delete_transfer_upload(upload.row.id)?;
            deleted.push(upload.row.id);
        }
    }
    Ok(deleted)
}

/// Deletes the results of a device for a tour that it has a newer one for.
fn delete_old_results(storage: &mut Storage) -> Result<(), StorageError> {
    let mut newer = HashSet::new();
    for upload in uploads(storage)?.iter().rev().filter(|u| !u.receiving()) {
        let first = newer.insert((upload.row.device_id, upload.row.item_id));
        if !first && upload.ended() {
            storage.delete_transfer_upload(upload.row.id)?;
        }
    }
    Ok(())
}

/// Why a request has no result.
enum Refusal {
    /// Its device was removed and gets no signed answer.
    Removed,
    /// Status and code of a signed error.
    Error(u16, &'static str),
}

const BAD_REQUEST: Refusal = Refusal::Error(400, "bad_request");
const NOT_FOUND: Refusal = Refusal::Error(404, "not_found");
const NOT_CANCELLABLE: Refusal = Refusal::Error(409, "not_cancellable");
const INTERNAL: Refusal = Refusal::Error(500, "internal");
const BASE_FULL: Refusal = Refusal::Error(507, "base_full");

impl From<StorageError> for Refusal {
    fn from(_: StorageError) -> Self {
        INTERNAL
    }
}

impl From<TransferError> for Refusal {
    fn from(_: TransferError) -> Self {
        INTERNAL
    }
}

impl From<AppError> for Refusal {
    fn from(_: AppError) -> Self {
        INTERNAL
    }
}

/// Whether the disk or the quota of the user has no room left.
pub(super) fn is_no_space(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        match is_no_space(&error) {
            true => BASE_FULL,
            false => INTERNAL,
        }
    }
}

/// Status and body of a signed answer.
type Answer = Result<(u16, Vec<u8>), Refusal>;

fn json(status: u16, value: &impl Serialize) -> Answer {
    let body = serde_json::to_vec(value).map_err(|_| INTERNAL)?;
    Ok((status, body))
}

fn parse<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T, Refusal> {
    serde_json::from_slice(body).map_err(|_| BAD_REQUEST)
}

/// The device that sent `request`, if it is still paired.
fn sender(storage: &Storage, request: &Authorized) -> Result<DeviceRow, Refusal> {
    storage
        .transfer_device(request.device_id())?
        .filter(|device| device.installation_id == request.installation_id())
        .ok_or(Refusal::Removed)
}

impl Receiver {
    /// `Shared::inner` seeing the entries of the owner of the device that
    /// sent `request`, with that device, if it is still paired.
    fn inner_for(&self, request: &Authorized) -> Result<(ScopedInner<'_>, DeviceRow), Refusal> {
        let mut inner = self.shared.inner_as(None);
        let device = sender(&inner.storage, request)?;
        inner.act_as(scope_of(device.owner));
        Ok((inner, device))
    }
}

/// An upload of the device that sent `request`, if both are still there.
fn own_upload(storage: &Storage, request: &Authorized, id: Uuid) -> Result<Upload, Refusal> {
    let device = sender(storage, request)?;
    let row = storage
        .transfer_upload(id)?
        .filter(|row| row.device_id == device.id)
        .ok_or(NOT_FOUND)?;
    Ok(Upload::read(row)?)
}

/// What a signed request other than `pair` asks for.
enum Endpoint {
    Compare,
    CompareFlight(Uuid),
    Begin,
    Piece { id: Uuid, offset: u64 },
    Finish(Uuid),
    State(Uuid),
    Cancel(Uuid),
    LastOf(Uuid),
}

impl Endpoint {
    /// Accepts exactly what the protocol says. Ids get no further as text.
    fn parse(method: &str, target: &str) -> Option<Endpoint> {
        let path = target.strip_prefix(wire::PATH_PREFIX)?;
        let (path, query) = match path.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (path, None),
        };
        let parts: Vec<&str> = path.split('/').collect();
        Some(match (method, &parts[..], query) {
            ("POST", ["compare"], None) => Endpoint::Compare,
            ("POST", ["uploads"], None) => Endpoint::Begin,
            ("PUT", ["uploads", id], Some(query)) => Endpoint::Piece {
                id: wire::parse_id(id)?,
                offset: parse_offset(query)?,
            },
            ("POST", ["uploads", id, "finish"], None) => Endpoint::Finish(wire::parse_id(id)?),
            ("GET", ["uploads", id], None) => Endpoint::State(wire::parse_id(id)?),
            ("DELETE", ["uploads", id], None) => Endpoint::Cancel(wire::parse_id(id)?),
            ("GET", ["tours", id], None) => Endpoint::LastOf(wire::parse_id(id)?),
            ("GET", ["flights", id], None) => Endpoint::CompareFlight(wire::parse_id(id)?),
            _ => return None,
        })
    }

    fn has_body(&self) -> bool {
        matches!(
            self,
            Endpoint::Compare | Endpoint::Begin | Endpoint::Piece { .. }
        )
    }
}

fn parse_offset(query: &str) -> Option<u64> {
    let digits = query.strip_prefix("offset=")?;
    let offset: u64 = digits.parse().ok()?;
    (offset.to_string() == digits).then_some(offset)
}

// --- files --------------------------------------------------------------------

/// The length of a file, `None` if there is none.
fn file_len(path: &Path) -> io::Result<Option<u64>> {
    match fs::metadata(path) {
        Ok(found) if found.is_dir() => Err(io::ErrorKind::IsADirectory.into()),
        Ok(found) => Ok(Some(found.len())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn delete_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Makes new and renamed files in a folder last through a power failure.
/// Elsewhere than on Unix a folder cannot be opened for that.
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

/// Writes `piece` after the first `received` bytes, in place of whatever
/// unconfirmed bytes follow them.
fn write_piece(dir: &Path, part: &Path, received: u64, piece: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(part)?;
    if file.metadata()?.len() > received {
        file.set_len(received)?;
    }
    file.seek(SeekFrom::Start(received))?;
    file.write_all(piece)?;
    file.sync_data()?;
    if received == 0 {
        sync_dir(dir)?;
    }
    Ok(())
}

/// Gives a package that arrived completely its final name, without whatever
/// follows its `size` bytes.
fn complete(dir: &Path, part: &Path, package: &Path, size: u64) -> io::Result<()> {
    let file = OpenOptions::new().write(true).open(part)?;
    if file.metadata()?.len() > size {
        file.set_len(size)?;
        file.sync_all()?;
    }
    drop(file);
    fs::rename(part, package)?;
    sync_dir(dir)
}

/// The upload a file in the folder belongs to; `None` if its name is not one
/// that uploads have.
fn upload_of_file(name: &str) -> Option<Uuid> {
    let id = name
        .strip_suffix(".part")
        .or_else(|| name.strip_suffix(".zip"))?;
    wire::parse_id(id)
}

impl Shared {
    fn incoming_dir(&self) -> PathBuf {
        self.data_dir.join(INCOMING_DIR)
    }

    fn part_path(&self, id: Uuid) -> PathBuf {
        self.incoming_dir().join(format!("{id}.part"))
    }

    pub(super) fn package_path(&self, id: Uuid) -> PathBuf {
        self.incoming_dir().join(format!("{id}.zip"))
    }

    /// Deletes the files of uploads whose entries are deleted. Waits for
    /// whoever is still writing to one. The caller holds no lock but the turn
    /// of a device. Tries all of them before it fails.
    pub(super) fn delete_files(&self, ids: &[Uuid]) -> Result<(), AppError> {
        let mut result = Ok(());
        for id in ids {
            let lock = self.upload_locks.get(*id);
            let _held = hold(&lock);
            for path in [self.part_path(*id), self.package_path(*id)] {
                if delete_file(&path).is_err() {
                    result = Err(TransferError::Internal.into());
                }
            }
        }
        result
    }
}

impl Receiver {
    /// The uploads there are files of, with or without an entry.
    fn uploads_with_files(&self) -> io::Result<HashSet<Uuid>> {
        let entries = match fs::read_dir(self.shared.incoming_dir()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(HashSet::new()),
            entries => entries?,
        };
        let mut ids = HashSet::new();
        for entry in entries {
            ids.extend(entry?.file_name().to_str().and_then(upload_of_file));
        }
        Ok(ids)
    }

    /// Deletes unfinished uploads that got no new piece for seven days or whose
    /// device is not paired any more, files without an entry or of an upload
    /// that ended, and results there is a newer one of. Runs when the receiver
    /// is opened and whenever an upload begins. Sees the uploads of every
    /// owner, whoever is signed in.
    pub fn clean_up(&self, now_ms: i64) -> Result<(), AppError> {
        // Before the entries: a file comes after its entry, whose id is never
        // used again. So a file seen now that has no entry then is left over.
        let files = self.uploads_with_files();
        let deleted = {
            let mut inner = self.shared.inner();
            let storage = &mut inner.storage;
            let devices: HashSet<Uuid> = storage
                .transfer_devices_of_all_owners()?
                .into_iter()
                .map(|device| device.id)
                .collect();
            // Each owner's uploads are changed in the scope of that owner.
            let mut owners = Vec::new();
            for row in storage.transfer_uploads_of_all_owners()? {
                let owner = scope_of(row.owner);
                if !owners.contains(&owner) {
                    owners.push(owner);
                }
            }
            let mut deleted = Vec::new();
            for owner in owners {
                storage.with_scope(owner, |storage| {
                    deleted.extend(delete_partials(storage, |row| {
                        now_ms.saturating_sub(row.updated_at) >= PARTIAL_MS
                            || !devices.contains(&row.device_id)
                    })?);
                    delete_old_results(storage)
                })?;
            }
            // Those whose state cannot be read keep their files.
            let needed: HashSet<Uuid> = storage
                .transfer_uploads_of_all_owners()?
                .into_iter()
                .filter(|row| !Upload::read(row.clone()).is_ok_and(|upload| upload.ended()))
                .map(|row| row.id)
                .collect();
            deleted.extend(files.iter().flatten().filter(|id| !needed.contains(id)));
            deleted
        };
        self.shared.delete_files(&deleted)?;
        match files {
            Ok(_) => Ok(()),
            Err(_) => Err(TransferError::Internal.into()),
        }
    }

    /// Answers every signed request but `pair`. Its body is the signed one.
    pub(super) fn transfer(&self, request: &Authorized, body: &[u8], now_ms: i64) -> Reply {
        match self.try_transfer(request, body, now_ms) {
            Ok((status, body)) => request.reply(status, body),
            Err(Refusal::Error(status, code)) => request.error(status, code),
            Err(Refusal::Removed) => Reply::refused(401),
        }
    }

    fn try_transfer(&self, request: &Authorized, body: &[u8], now_ms: i64) -> Answer {
        let endpoint = Endpoint::parse(request.method(), request.target()).ok_or(NOT_FOUND)?;
        if matches!(endpoint, Endpoint::CompareFlight(_)) && !self.takes_flights() {
            return Err(NOT_FOUND);
        }
        if !endpoint.has_body() && !body.is_empty() {
            return Err(BAD_REQUEST);
        }
        match endpoint {
            Endpoint::Compare => self.compare(request, &parse(body)?),
            Endpoint::CompareFlight(recording) => self.compare_flight(request, recording),
            Endpoint::Begin => self.begin(request, &parse(body)?, now_ms),
            Endpoint::Piece { id, offset } => self.piece(request, id, offset, body, now_ms),
            Endpoint::Finish(id) => self.finish(request, id, now_ms),
            Endpoint::State(id) => {
                let lock = self.shared.upload_locks.get(id);
                let _held = hold(&lock);
                self.open(request, id)?.reply(200)
            }
            Endpoint::Cancel(id) => self.cancel(request, id),
            Endpoint::LastOf(tour_id) => self.last_of(request, tour_id),
        }
    }

    /// What Base has of a tour. Changes nothing.
    fn compare(&self, request: &Authorized, marks: &TourMarks) -> Answer {
        let (inner, _) = self.inner_for(request)?;
        let storage = &inner.storage;
        let state = match storage.track_presence(marks.tour_id)? {
            Presence::Absent => CompareState::New,
            Presence::Deleted => CompareState::Deleted,
            Presence::Live if has_all(storage, marks)? => CompareState::Complete,
            Presence::Live => CompareState::Updates,
        };
        json(200, &CompareReply { state })
    }

    /// What Base has of a flight: `Complete` only if it can hand out its
    /// original, which lasts. Without that the device sends it, and the
    /// import makes up for it. Changes nothing else.
    fn compare_flight(&self, request: &Authorized, recording: Uuid) -> Answer {
        let data_dir = &self.shared.data_dir;
        let _files = self.shared.flight_files();
        let row = {
            let (inner, _) = self.inner_for(request)?;
            inner.storage.recording(recording)?
        };
        let state = match row {
            Some(row) if row.deleted => CompareState::Deleted,
            Some(row)
                if files::load(data_dir, &row).is_ok()
                    && files::make_lasting(data_dir, recording).is_ok() =>
            {
                CompareState::Complete
            }
            _ => CompareState::New,
        };
        json(200, &CompareReply { state })
    }

    // --- uploads ------------------------------------------------------------

    fn begin(&self, request: &Authorized, begin: &BeginUpload, now_ms: i64) -> Answer {
        // The database cannot count further than `i64`.
        let possible = begin.size > 0 && i64::try_from(begin.size).is_ok();
        let fits = match begin.kind.as_str() {
            KIND_TOUR => true,
            // The id of a flight is that of its file.
            KIND_FLIGHT => {
                self.takes_flights()
                    && begin.size <= MAX_IGC_BYTES
                    && begin.item_id == recording_id(&begin.sha256)
            }
            _ => false,
        };
        if !possible || !fits {
            return Err(BAD_REQUEST);
        }
        // What cannot be deleted now is no reason to refuse something new.
        let _ = self.clean_up(now_ms);

        // One after the other, so that the same request twice at the same time
        // gets the same upload.
        let turn = self.shared.upload_locks.get(request.device_id());
        let _turn = hold(&turn);
        let (upload, replaced) = match self.begun(request, begin)? {
            Some(upload) if !upload.receiving() => (upload, Vec::new()),
            Some(upload) => {
                let missing = begin.size.saturating_sub(upload.row.received);
                self.check_space(missing, begin.size)?;
                // Normally there are none, unless Base ended right after it
                // stored the new one.
                let (mut inner, _) = self.inner_for(request)?;
                own_upload(&inner.storage, request, upload.row.id)?;
                let replaced = delete_others(&mut inner.storage, &upload.row)?;
                (upload, replaced)
            }
            None => {
                self.check_space(begin.size, begin.size)?;
                self.add_upload(request, begin, now_ms)?
            }
        };
        // What is left of them is deleted when Base cleans up.
        let _ = self.shared.delete_files(&replaced);
        upload.reply(200)
    }

    /// The upload that an earlier, same request began, if it is still being
    /// received or imported.
    fn begun(&self, request: &Authorized, begin: &BeginUpload) -> Result<Option<Upload>, Refusal> {
        let goes_on = |upload: &Upload| upload.receiving() || upload.importing();
        let found = {
            let (inner, device) = self.inner_for(request)?;
            uploads(&inner.storage)?
                .into_iter()
                .rfind(|u| u.row.device_id == device.id && u.is_for(begin) && goes_on(u))
        };
        let Some(found) = found else {
            return Ok(None);
        };
        let lock = self.shared.upload_locks.get(found.row.id);
        let _held = hold(&lock);
        match self.open(request, found.row.id) {
            Ok(upload) => Ok(Some(upload).filter(goes_on)),
            // It was cancelled meanwhile.
            Err(Refusal::Error(404, _)) => Ok(None),
            Err(refusal) => Err(refusal),
        }
    }

    /// Refuses unless there is space for the `missing` bytes of a package of
    /// `size` bytes, for what is unpacked of it, and for the reserve.
    fn check_space(&self, missing: u64, size: u64) -> Result<(), Refusal> {
        let needed = missing
            .checked_add(size)
            .and_then(|bytes| bytes.checked_add(RESERVE))
            .ok_or(BASE_FULL)?;
        let dir = self.shared.incoming_dir();
        fs::create_dir_all(&dir)?;
        if (self.options.free_space)(&dir)? < needed {
            return Err(BASE_FULL);
        }
        Ok(())
    }

    /// Adds an upload in place of the unfinished ones of its device, whose ids
    /// it returns, too.
    fn add_upload(
        &self,
        request: &Authorized,
        begin: &BeginUpload,
        now_ms: i64,
    ) -> Result<(Upload, Vec<Uuid>), Refusal> {
        let id = wire::random_id()?;
        let (mut inner, device) = self.inner_for(request)?;
        let storage = &mut inner.storage;
        // Which upload is newer must not depend on a clock that was set back.
        // Imports go by that order, for all owners.
        let newest = storage.transfer_uploads_of_all_owners()?.pop();
        let created_at = newest.map_or(now_ms, |u| now_ms.max(u.created_at.saturating_add(1)));
        let upload = Upload {
            row: UploadRow {
                id,
                device_id: device.id,
                device_name: device.name,
                kind: begin.kind.clone(),
                item_id: begin.item_id,
                size: begin.size,
                sha256: begin.sha256,
                received: 0,
                state_json: String::new(),
                answer: None,
                created_at,
                updated_at: now_ms,
                owner: device.owner,
            },
            stored: Stored {
                state: UploadState::Receiving { offset: 0 },
                question: None,
                name: begin.name.clone().filter(|_| begin.kind == KIND_FLIGHT),
            },
        };
        upload.save(storage)?;
        let replaced = delete_others(storage, &upload.row)?;
        Ok((upload, replaced))
    }

    /// Reads an upload and makes up for what a crash left behind. The caller
    /// holds its lock.
    fn open(&self, request: &Authorized, id: Uuid) -> Result<Upload, Refusal> {
        let mut upload = own_upload(&self.shared.inner().storage, request, id)?;
        if !upload.receiving() {
            return Ok(upload);
        }
        let (part, package) = (self.shared.part_path(id), self.shared.package_path(id));
        let length = match file_len(&part)? {
            Some(length) => length,
            None => match file_len(&package)? {
                // `finish` renamed the file but did not store the new state.
                Some(length) => {
                    fs::rename(&package, &part)?;
                    length
                }
                None => 0,
            },
        };
        // Stored before anything is written: bytes that come after a missing
        // end must not count as those that were confirmed once.
        if length < upload.row.received {
            upload.row.received = length;
            self.store(request, &upload)?;
        }
        Ok(upload)
    }

    /// Stores a changed upload, unless it or its device was deleted meanwhile.
    /// The caller holds its lock.
    fn store(&self, request: &Authorized, upload: &Upload) -> Result<(), Refusal> {
        let (mut inner, _) = self.inner_for(request)?;
        own_upload(&inner.storage, request, upload.row.id)?;
        upload.save(&mut inner.storage)?;
        Ok(())
    }

    fn piece(
        &self,
        request: &Authorized,
        id: Uuid,
        offset: u64,
        piece: &[u8],
        now_ms: i64,
    ) -> Answer {
        let lock = self.shared.upload_locks.get(id);
        let _held = hold(&lock);
        let mut upload = self.open(request, id)?;
        let end = u64::try_from(piece.len())
            .ok()
            .filter(|length| *length > 0)
            .and_then(|length| offset.checked_add(length))
            .filter(|end| *end <= upload.row.size)
            .ok_or(BAD_REQUEST)?;
        // After `finish` every piece is a repeated one.
        if !upload.receiving() || end <= upload.row.received {
            return upload.reply(200);
        }
        if offset != upload.row.received {
            return upload.reply(409);
        }
        write_piece(
            &self.shared.incoming_dir(),
            &self.shared.part_path(id),
            offset,
            piece,
        )?;
        upload.row.received = end;
        upload.row.updated_at = now_ms;
        self.store(request, &upload)?;
        upload.reply(200)
    }

    /// Hands a complete package over to the import, which checks it.
    fn finish(&self, request: &Authorized, id: Uuid, now_ms: i64) -> Answer {
        let lock = self.shared.upload_locks.get(id);
        let _held = hold(&lock);
        let mut upload = self.open(request, id)?;
        if !upload.receiving() {
            return upload.reply(200);
        }
        if upload.row.received != upload.row.size {
            return upload.reply(409);
        }
        // First the file: what is being imported always has its package.
        complete(
            &self.shared.incoming_dir(),
            &self.shared.part_path(id),
            &self.shared.package_path(id),
            upload.row.size,
        )?;
        upload.stored.state = UploadState::Importing;
        upload.row.updated_at = now_ms;
        self.store(request, &upload)?;
        self.shared.imports.add(&upload);
        upload.reply(200)
    }

    fn cancel(&self, request: &Authorized, id: Uuid) -> Answer {
        {
            let (mut inner, _) = self.inner_for(request)?;
            if !own_upload(&inner.storage, request, id)?.receiving() {
                return Err(NOT_CANCELLABLE);
            }
            inner.storage.delete_transfer_upload(id)?;
        }
        // What is left of it is deleted when Base cleans up.
        let _ = self.shared.delete_files(&[id]);
        json(200, &serde_json::json!({}))
    }

    /// The last result of this device for a tour, or that it is being
    /// imported. An unfinished upload has no result and hides none.
    fn last_of(&self, request: &Authorized, tour_id: Uuid) -> Answer {
        let found = {
            let (inner, device) = self.inner_for(request)?;
            uploads(&inner.storage)?.into_iter().rfind(|u| {
                let row = &u.row;
                (row.device_id == device.id && !u.receiving())
                    && (row.kind == KIND_TOUR && row.item_id == tour_id)
            })
        };
        found.ok_or(NOT_FOUND)?.reply(200)
    }
}

/// Deletes the entries of the other unfinished uploads of the device of `row`.
fn delete_others(storage: &mut Storage, row: &UploadRow) -> Result<Vec<Uuid>, StorageError> {
    delete_partials(storage, |other| {
        other.device_id == row.device_id && other.id != row.id
    })
}

/// Whether the user declined to take over this track.
pub(super) fn is_declined(storage: &Storage, marks: &TourMarks) -> Result<bool, StorageError> {
    Ok(storage
        .transfer_declined(marks.tour_id)?
        .and_then(|declined| serde_json::from_str::<TourMarks>(&declined).ok())
        .is_some_and(|declined| declined.same_track(marks)))
}

/// Whether Base has everything of a tour it has: the same track, or one its
/// user declined, and all its media, even if they were deleted here.
fn has_all(storage: &Storage, marks: &TourMarks) -> Result<bool, AppError> {
    let same_track = TourMarks::stored(storage, marks.tour_id)?.same_track(marks)
        || is_declined(storage, marks)?;
    if !same_track {
        return Ok(false);
    }
    for id in &marks.media {
        if !storage.media_known(*id)? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
pub(super) mod tests {
    use core_storage::Scope;

    use super::*;
    use crate::receive::ReceiverOptions;
    use crate::{App, AppListener};

    #[test]
    fn a_full_disk_or_a_quota_is_base_full() {
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded] {
            let refusal = Refusal::from(io::Error::from(kind));
            assert!(
                matches!(refusal, Refusal::Error(507, "base_full")),
                "{kind:?}"
            );
        }
        let other = Refusal::from(io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(matches!(other, Refusal::Error(500, "internal")));
    }

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &core_location::Fix) {}
        fn on_recording(&self, _: &crate::RecordingStatus) {}
        fn on_source_status(&self, _: &core_location::SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    /// A folder for an app, removed at the end.
    pub(in crate::receive) struct Dir(PathBuf);

    impl Dir {
        pub(in crate::receive) fn new(name: &str) -> Dir {
            let name = format!("core-app-receive-{name}-{}", Uuid::now_v7());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }

        pub(in crate::receive) fn path(&self) -> &Path {
            &self.0
        }

        pub(in crate::receive) fn open(&self) -> App {
            App::open(&self.0.join("app.sqlite"), Arc::new(Quiet)).unwrap()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(in crate::receive) fn options() -> ReceiverOptions {
        ReceiverOptions {
            free_space: Arc::new(|_| Ok(1 << 40)),
        }
    }

    fn device_row() -> DeviceRow {
        DeviceRow {
            id: Uuid::now_v7(),
            installation_id: Uuid::now_v7(),
            name: "T".into(),
            key: [1; 32],
            paired_at: 0,
            last_sent_at: None,
            owner: None,
        }
    }

    /// An upload of `device` that is being received.
    fn receiving(device: &DeviceRow, now_ms: i64) -> Upload {
        Upload {
            row: UploadRow {
                id: Uuid::now_v7(),
                device_id: device.id,
                device_name: device.name.clone(),
                kind: KIND_TOUR.into(),
                item_id: Uuid::now_v7(),
                size: 2,
                sha256: [0; 32],
                received: 1,
                state_json: String::new(),
                answer: None,
                created_at: now_ms,
                updated_at: now_ms,
                owner: None,
            },
            stored: Stored {
                state: UploadState::Receiving { offset: 1 },
                question: None,
                name: None,
            },
        }
    }

    #[test]
    fn clean_up_keeps_the_uploads_of_every_owner() {
        let dir = Dir::new("owners");
        let app = dir.open();
        let receiver = app.receiver_without_imports(options()).unwrap();
        let shared = &receiver.shared;
        let now = crate::app::now_ms();
        let alex = Scope::Owner(Uuid::from_u128(0xa1));
        let kim = Scope::Owner(Uuid::from_u128(0xb2));
        let device = device_row();
        let upload = receiving(&device, now);
        let id = upload.row.id;
        {
            let mut inner = shared.inner_as(Some(alex));
            inner.storage.save_transfer_device(&device).unwrap();
            upload.save(&mut inner.storage).unwrap();
        }
        fs::create_dir_all(shared.incoming_dir()).unwrap();
        fs::write(shared.part_path(id), b"x").unwrap();
        for scope in [kim, Scope::Nobody, Scope::Unowned] {
            shared.inner().storage.set_scope(scope);
            receiver.clean_up(now).unwrap();
            assert!(shared.part_path(id).exists(), "{scope:?}");
            let storage = &shared.inner().storage;
            assert!(storage.transfer_upload(id).unwrap().is_some(), "{scope:?}");
            assert!(storage.transfer_device(device.id).unwrap().is_some());
        }
        // What is left over goes, whoever is signed in.
        let stray = shared.part_path(Uuid::now_v7());
        fs::write(&stray, b"x").unwrap();
        receiver.clean_up(now).unwrap();
        assert!(!stray.exists());
        // And so does an unfinished upload of a device that is gone.
        shared
            .inner_as(Some(alex))
            .storage
            .delete_transfer_device(device.id)
            .unwrap();
        receiver.clean_up(now).unwrap();
        assert!(!shared.part_path(id).exists());
        assert!(
            shared
                .inner()
                .storage
                .transfer_upload(id)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn delete_files_waits_for_the_writer() {
        let dir = Dir::new("waits");
        let app = dir.open();
        let receiver = app.receiver_without_imports(options()).unwrap();
        let shared = &receiver.shared;
        fs::create_dir_all(shared.incoming_dir()).unwrap();
        // More than once: if the removal did not wait, it might still happen
        // to come after the file.
        for _ in 0..50 {
            let device = DeviceRow {
                id: Uuid::now_v7(),
                installation_id: Uuid::now_v7(),
                name: "T".into(),
                key: [1; 32],
                paired_at: 0,
                last_sent_at: None,
                owner: None,
            };
            let upload = Upload {
                row: UploadRow {
                    id: Uuid::now_v7(),
                    device_id: device.id,
                    device_name: device.name.clone(),
                    kind: KIND_TOUR.into(),
                    item_id: Uuid::now_v7(),
                    size: 1,
                    sha256: [0; 32],
                    received: 0,
                    state_json: String::new(),
                    answer: None,
                    created_at: 0,
                    updated_at: 0,
                    owner: None,
                },
                stored: Stored {
                    state: UploadState::Receiving { offset: 0 },
                    question: None,
                    name: None,
                },
            };
            {
                let mut inner = shared.inner();
                inner.storage.save_transfer_device(&device).unwrap();
                upload.save(&mut inner.storage).unwrap();
            }
            let id = upload.row.id;
            let part = shared.part_path(id);
            let lock = shared.upload_locks.get(id);
            let writing = hold(&lock);
            std::thread::scope(|scope| {
                let removal = scope.spawn(|| receiver.remove_device(device.id));
                let entry = || shared.inner().storage.transfer_upload(id).unwrap();
                while entry().is_some() {
                    std::thread::yield_now();
                }
                // Until the removal has asked for the lock, too, or did not
                // care for it.
                while Arc::strong_count(&lock) < 2 && !removal.is_finished() {
                    std::thread::yield_now();
                }
                fs::write(&part, b"x").unwrap();
                drop(writing);
                removal.join().unwrap().unwrap();
            });
            assert!(!part.exists());
        }
    }
}
