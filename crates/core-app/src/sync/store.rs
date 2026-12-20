//! The store of a sync round on the app's storage and media folder.
//!
//! Every call takes the lock of the app for itself and nothing longer:
//! files are hashed and copied without it, and the round calls the store
//! only between its requests to the server. A call that fails half-way
//! leaves what the next round repairs: a file is held only once its row says
//! so, a row says so only once its file is in place, and a file the row does
//! not name is at worst left over in the media folder.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::fs::File;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::Instant;

use core_storage::{MessageFile, Scope, Storage, StorageError, SyncFile, SyncKind};
use core_sync::content::{
    CHAT_STATE_FORMAT, GEAR_FORMAT, LOGBOOK_FORMAT, MEDIA_FORMAT, MESSAGE_FORMAT,
    MESSAGE_PART_FORMAT, PACK_LIST_FORMAT, PACK_MODULE_FORMAT, PROFILE_FORMAT, RECORDING_FORMAT,
    ROUTE_FORMAT, TRACK_FORMAT,
};
use core_sync::items::{
    FileRef, Item, KIND_CHAT_STATE, KIND_FLIGHT, KIND_GEAR, KIND_MEDIA, KIND_MESSAGE,
    KIND_MESSAGE_PART, KIND_PACK_LIST, KIND_PACK_MODULE, KIND_PROFILE, KIND_RECORDING, KIND_ROUTE,
    KIND_TRACK, ROLE_FILE, ROLE_IGC, ROLE_PLAN, ROLE_POINTS, ServerItem, reason, sha_hex,
};
use core_sync::points::{decode_points, encode_points};
use core_sync::store::{
    FileJob, LocalItem, LocalState, MAX_FILE_BYTES, ReadSeek, Store, StoreError, Took,
};
use core_sync::wire::Contact;
use core_track::TrackPoint;
use uuid::Uuid;

use super::SYNC_LEVEL;
use super::entry::{self, Context, Draft, Hashed, Taken};
use super::files::{SYNC_DIR, file_ref, hash_file, place, safe_ext, sha_of, track_points};
use super::message_files::{self, Staged};
use super::route::{self, route_plan_file};
use super::runner::tell_messages;
use super::{flight, message, pack, profile, recording, richer};
use crate::app::{ScopedInner, Shared, now_ms};
use crate::attachments::kind_of;
use crate::flights::files as originals;
use crate::media::{is_media_path, remove_media_files_named};
use crate::receive::sync_dir;
use crate::routes::NewPlan;

/// The text of the error of a store whose disk is full.
pub(super) const DEVICE_FULL: &str = "no space left on this device";
/// The text of the error of a store whose account was removed from the device.
const GONE: &str = "the account is not on this device";

/// The reason of a problem of an entry whose file cannot be read.
pub(super) const MISSING_FILE: &str = "missing_file";
/// The reason of a problem of an entry whose file the server would not take.
const TOO_LARGE: &str = "too_large";

/// The entries of one account as a `core_sync::Store`. Every call takes the lock of the app
/// for itself and sees `Scope::Owner(user)`, whoever is signed in meanwhile.
pub(crate) struct AppStore {
    shared: Arc<Shared>,
    user: Uuid,
    /// Base holds every file; Trail fetches photos and voice notes when asked.
    fetch_all: bool,
    /// Files above this size are never offered for upload.
    max_file_bytes: u64,
    /// The tours whose points or media files arrived in this round.
    arrived: Vec<Uuid>,
    /// The routes whose entry or plan this round took.
    arrived_routes: Vec<Uuid>,
    /// Base: recordings and the flight log are synchronised too.
    flights: bool,
    /// The recordings whose files arrived in this round.
    arrived_recordings: Vec<Uuid>,
    /// Whether taking a flight in this round set recordings waiting again,
    /// to be settled after the round.
    released: bool,
    /// Changed entries of kinds this store does not send: left out of every
    /// call of `changed` once found, so that no pass is spent on them again.
    left_out: HashSet<Uuid>,
    /// The server of this round delivers messages: messages and read marks
    /// are sent. Taken from the server are they always.
    messages: bool,
    /// It also takes messages with attachments, and their parts.
    attachments: bool,
    /// The conversations whose messages or read marks this round took or
    /// sent, or whose files it fetched.
    chats: Vec<Uuid>,
    /// Whether this round took a message of someone not among the contacts.
    unknown_sender: bool,
    /// Whether this round took a message of somebody else that a live
    /// position begins or ends.
    live_message: bool,
    /// The contacts changed before this round, and the listener did not hear
    /// of it yet.
    contacts_changed: bool,
    /// A round of the runner: the listener hears of messages before the
    /// files, and the files make way for another round.
    by_runner: bool,
    /// Since when this round moves files.
    files_since: Option<Instant>,
    /// This round fetched the server's state: body data may go (see
    /// [`profile::step`]).
    pulled: bool,
    /// The mark of the key the body data sent in this round are sealed with.
    profile_mark: Option<String>,
}

/// A store error for a full disk says only that, so that the runner can tell it.
fn err<E: Display + 'static>(e: E) -> StoreError {
    let any: &dyn Any = &e;
    let full = any
        .downcast_ref::<StorageError>()
        .is_some_and(StorageError::is_full)
        || any.downcast_ref::<io::Error>().is_some_and(|e| {
            matches!(
                e.kind(),
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
            )
        });
    match full {
        true => StoreError(DEVICE_FULL.into()),
        false => StoreError(e.to_string()),
    }
}

/// The kind of entry a file of `role` belongs to.
fn kind_of_role(role: &str) -> SyncKind {
    match role {
        ROLE_POINTS => SyncKind::Track,
        ROLE_PLAN => SyncKind::Route,
        ROLE_IGC => SyncKind::Recording,
        _ => SyncKind::Media,
    }
}

/// The files to move, each content once.
#[derive(Default)]
struct Jobs {
    list: Vec<FileJob>,
    index: HashMap<[u8; 32], usize>,
}

impl Jobs {
    /// What one entry needs at once is not held back for another.
    fn add(&mut self, job: FileJob) {
        match self.index.get(&job.sha256) {
            Some(&at) => {
                let known = &mut self.list[at];
                known.force |= job.force;
                known.large &= job.large;
            }
            None => {
                self.index.insert(job.sha256, self.list.len());
                self.list.push(job);
            }
        }
    }
}

impl AppStore {
    pub(crate) fn new(shared: Arc<Shared>, user: Uuid, fetch_all: bool) -> AppStore {
        AppStore {
            shared,
            user,
            fetch_all,
            max_file_bytes: MAX_FILE_BYTES,
            arrived: Vec::new(),
            arrived_routes: Vec::new(),
            flights: false,
            arrived_recordings: Vec::new(),
            released: false,
            left_out: HashSet::new(),
            messages: false,
            attachments: false,
            chats: Vec::new(),
            unknown_sender: false,
            live_message: false,
            contacts_changed: false,
            by_runner: false,
            files_since: None,
            pulled: false,
            profile_mark: None,
        }
    }

    /// For a round of the runner, see [`super::runner`].
    pub(crate) fn by_runner(self) -> AppStore {
        AppStore {
            by_runner: true,
            ..self
        }
    }

    /// Base: recordings and the flight log are synchronised too. Trail leaves both kinds out.
    pub(crate) fn with_flights(self) -> AppStore {
        AppStore {
            flights: true,
            ..self
        }
    }

    /// The kind of entry this store synchronises; `None` for one it does not
    /// know, which no entry here has. Base and Trail know messages and read
    /// marks (Sky has a store of its own, which skips them).
    fn kind_of(&self, kind: &str) -> Option<SyncKind> {
        match kind {
            KIND_TRACK => Some(SyncKind::Track),
            KIND_MEDIA => Some(SyncKind::Media),
            KIND_ROUTE => Some(SyncKind::Route),
            KIND_RECORDING if self.flights => Some(SyncKind::Recording),
            KIND_FLIGHT if self.flights => Some(SyncKind::Flight),
            KIND_GEAR => Some(SyncKind::Gear),
            KIND_PACK_MODULE => Some(SyncKind::PackModule),
            KIND_PACK_LIST => Some(SyncKind::PackList),
            KIND_MESSAGE => Some(SyncKind::Message),
            KIND_MESSAGE_PART => Some(SyncKind::MessagePart),
            KIND_CHAT_STATE => Some(SyncKind::ChatState),
            KIND_PROFILE => Some(SyncKind::Profile),
            _ => None,
        }
    }

    /// Whether changed entries of `kind` are sent from here.
    fn sends(&self, kind: SyncKind) -> bool {
        match kind {
            SyncKind::Track
            | SyncKind::Media
            | SyncKind::Route
            | SyncKind::Gear
            | SyncKind::PackModule
            | SyncKind::PackList
            // Only once this round fetched the server's state, see `drafts`.
            | SyncKind::Profile => true,
            SyncKind::Recording | SyncKind::Flight => self.flights,
            // Only to a server that delivers them; one with an attachment
            // waits besides, see `drafts`.
            SyncKind::Message | SyncKind::ChatState => self.messages,
            SyncKind::MessagePart => self.messages && self.attachments,
        }
    }

    /// Whether the server of this round delivers messages, and those with
    /// attachments, see [`message::before_round`].
    pub(crate) fn set_messages(&mut self, messages: bool, attachments: bool) {
        self.messages = messages;
        self.attachments = attachments;
    }

    /// Removes what a crash left of the files of the account's messages.
    /// Returns whether it could.
    pub(crate) fn sweep_message_files(&self) -> bool {
        self.inner()
            .is_ok_and(|inner| message_files::sweep(&inner.storage, self.data_dir(), self.user))
    }

    /// Drops what is kept of messages deleted here and has been sent, or can
    /// no longer be; `gone`: so is something else already. The files that
    /// nothing names any more go too.
    fn release_sent(&self, storage: &mut Storage, gone: bool) -> Result<(), StoreError> {
        if storage.release_sent().map_err(err)? || gone {
            message_files::remove_unnamed(storage, self.data_dir(), self.user);
        }
        Ok(())
    }

    /// Marks the files `rows` of messages as failed and tells their conversations.
    fn message_files_failed(&mut self, rows: Vec<MessageFile>) -> Result<(), StoreError> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut chats = Vec::new();
        {
            let mut inner = self.inner()?;
            for row in rows {
                // Before: a deleted message keeps nothing that failed.
                if let Ok(message) = message_files::message_of(&inner.storage, row.item) {
                    chats.push(message.chat);
                }
                let failed = MessageFile {
                    failed: true,
                    ..row
                };
                message_files::put(&mut inner.storage, &failed).map_err(err)?;
            }
            self.release_sent(&mut inner.storage, true)?;
        }
        self.chats.extend(chats);
        Ok(())
    }

    /// An own file of messages with the content `sha256` could not be sent
    /// as it is here: it failed if it is gone or has another content. If it
    /// only could not be read now, the next round tries again.
    fn check_message_files(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        let held = |store: &AppStore| -> Result<Vec<MessageFile>, StoreError> {
            let rows = store.inner()?.storage.message_files_by_sha(sha256);
            let rows = rows.map_err(err)?.into_iter();
            Ok(rows.filter(|row| row.held && !row.failed).collect())
        };
        if held(self)?.is_empty() {
            return Ok(());
        }
        // Without the lock: a file may be large.
        let path = message_files::path(self.data_dir(), self.user, sha256);
        if message_files::is_whole(&path, sha256) != Some(false) {
            return Ok(());
        }
        let rows = held(self)?;
        self.message_files_failed(rows)
    }

    /// The file of messages arrived: it gets its place in their folder, and
    /// their conversations are told. `part` stays where it is.
    fn message_file_arrived(&mut self, sha256: &[u8; 32], part: &Path) -> Result<(), StoreError> {
        let awaited = |storage: &Storage| -> Result<Vec<MessageFile>, StoreError> {
            let rows = storage.message_files_by_sha(sha256).map_err(err)?;
            Ok(rows.into_iter().filter(|row| !row.held).collect())
        };
        if awaited(&self.inner()?.storage)?.is_empty() {
            return Ok(());
        }
        let shared = Arc::clone(&self.shared);
        let data_dir = shared.data_dir.as_path();
        // Without the lock, as it may have to be copied.
        let staged = Staged::link(data_dir, self.user, part).map_err(err)?;
        staged.last().map_err(err)?;
        let mut chats = Vec::new();
        {
            let mut inner = self.inner()?;
            let rows = awaited(&inner.storage)?;
            // Deleted meanwhile.
            if rows.is_empty() {
                return Ok(());
            }
            staged.place(sha256).map_err(err)?;
            let stored = inner.storage.transaction(|storage| {
                for row in rows {
                    chats.push(message_files::message_of(storage, row.item)?.chat);
                    let here = MessageFile {
                        held: true,
                        failed: false,
                        ..row
                    };
                    message_files::put(storage, &here)?;
                }
                Ok::<(), StorageError>(())
            });
            if let Err(aborted) = stored {
                message_files::remove_unnamed(&inner.storage, data_dir, self.user);
                return Err(err(aborted.error));
            }
        }
        message_files::last(data_dir, self.user);
        self.chats.extend(chats);
        Ok(())
    }

    /// Whether the account has no contacts yet.
    pub(crate) fn has_no_contacts(&self) -> Result<bool, StoreError> {
        Ok(self.inner()?.storage.contacts().map_err(err)?.is_empty())
    }

    /// The list of the server becomes the contacts of the account; `true` if they changed.
    pub(crate) fn set_contacts(&self, listed: &[Contact]) -> Result<bool, StoreError> {
        let listed: Vec<(Uuid, String)> = listed
            .iter()
            .map(|contact| (contact.id, contact.display.clone()))
            .collect();
        self.inner()?.storage.set_contacts(&listed).map_err(err)
    }

    /// The contacts changed before this round.
    pub(crate) fn note_contacts_changed(&mut self) {
        self.contacts_changed = true;
    }

    /// What the listener is to hear of messages since the last call: the
    /// conversations this round changed, each once; `Some` also with none, if
    /// the contacts changed.
    pub(crate) fn take_messages(&mut self) -> Option<Vec<Uuid>> {
        let contacts = std::mem::take(&mut self.contacts_changed);
        let mut chats = std::mem::take(&mut self.chats);
        chats.sort_unstable();
        chats.dedup();
        (contacts || !chats.is_empty()).then_some(chats)
    }

    /// Whether a message of someone not among the contacts was taken since
    /// the last call; forgets it.
    pub(crate) fn take_unknown_sender(&mut self) -> bool {
        std::mem::take(&mut self.unknown_sender)
    }

    /// Lets the positions of others be looked at if a message said so since
    /// the last call. Call with no lock held.
    pub(crate) fn tell_live_message(&mut self) {
        if std::mem::take(&mut self.live_message) {
            self.shared.live_message_came(self.user);
        }
    }

    /// Whether taking a flight set recordings waiting since the last call; forgets it.
    pub(crate) fn take_released(&mut self) -> bool {
        std::mem::take(&mut self.released)
    }

    /// Recordings whose files arrived in this round and wait to be settled.
    pub(crate) fn take_arrived_recordings(&mut self) -> Vec<Uuid> {
        let mut recordings = std::mem::take(&mut self.arrived_recordings);
        recordings.sort_unstable();
        recordings.dedup();
        recordings
    }

    /// The tours whose points or media files arrived since the last call:
    /// they changed for whoever shows them, although no entry was taken.
    pub(crate) fn take_arrived(&mut self) -> Vec<Uuid> {
        std::mem::take(&mut self.arrived)
    }

    /// The routes whose entry or plan this round took, each once; emptied by the call.
    pub(crate) fn take_arrived_routes(&mut self) -> Vec<Uuid> {
        let mut routes = std::mem::take(&mut self.arrived_routes);
        routes.sort_unstable();
        routes.dedup();
        routes
    }

    /// The tours these file rows belong to.
    fn tours_of(&self, points: &[SyncFile], files: &[SyncFile]) -> Vec<Uuid> {
        let mut tours: Vec<Uuid> = points.iter().map(|row| row.item).collect();
        if let Ok(inner) = self.inner() {
            let media = files
                .iter()
                .filter_map(|row| inner.storage.sync_media(row.item).ok());
            tours.extend(media.map(|medium| medium.record.track_id));
        }
        tours
    }

    /// With a lower limit than the server's, for tests.
    pub(crate) fn with_file_limit(self, max_file_bytes: u64) -> AppStore {
        AppStore {
            max_file_bytes: max_file_bytes.min(MAX_FILE_BYTES),
            ..self
        }
    }

    /// The lock of the app, seeing the entries of `user`. Refused once the
    /// account is no longer on this device: a round that goes on after the
    /// account was removed writes nothing. Checked under the lock the caller
    /// then writes with.
    fn inner(&self) -> Result<ScopedInner<'_>, StoreError> {
        let inner = self.shared.inner_as(Some(Scope::Owner(self.user)));
        match inner.storage.account(self.user) {
            Ok(Some(_)) => Ok(inner),
            Ok(None) => Err(StoreError(GONE.into())),
            Err(e) => Err(err(e)),
        }
    }

    fn data_dir(&self) -> &Path {
        &self.shared.data_dir
    }

    /// Called at the start of each round. First the account is raised to
    /// what this version synchronises ([`SYNC_LEVEL`], see
    /// [`Storage::raise_sync_level`]): once, its cursor goes back to 0, so
    /// that the round fetches anew what an older version read past, and
    /// routes deleted here before they were synchronised count as such.
    /// Then, while the account has never completed a round on this device,
    /// deletions never sent count as synchronised and stay here (see
    /// [`Storage::mark_unsent_deletions_synced`]). What another device still
    /// has comes back instead of being deleted there.
    pub(crate) fn before_round(&self) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        inner
            .storage
            .raise_sync_level(self.user, SYNC_LEVEL)
            .map_err(err)?;
        let first = inner
            .storage
            .account(self.user)
            .map_err(err)?
            .is_some_and(|row| row.last_sync_at.is_none());
        if first {
            inner.storage.mark_unsent_deletions_synced().map_err(err)?;
        }
        Ok(())
    }

    /// The entries of the changed ones in `ids` as they go to the server,
    /// files hashed. One whose file cannot be read gets a problem and is
    /// left out, as are those that vanished meanwhile; their ids are added
    /// to `dropped`.
    fn drafts(
        &mut self,
        ids: &[(SyncKind, Uuid)],
        dropped: &mut Vec<Uuid>,
    ) -> Result<Vec<LocalItem>, StoreError> {
        let mut out = Vec::new();
        for (kind, id) in ids {
            // One entry at a time under the lock, read at the `rev` it is sent with.
            let draft = match kind {
                SyncKind::Profile => {
                    let drafted = {
                        let inner = self.inner()?;
                        profile::draft(&inner.storage, self.user, self.pulled).map_err(err)?
                    };
                    match drafted {
                        Some((local, mark)) => {
                            self.profile_mark = Some(mark);
                            out.push(local);
                        }
                        // Waits for the password, or for the server's state.
                        None => dropped.push(*id),
                    }
                    continue;
                }
                SyncKind::Recording => self.draft_recording(*id)?,
                // It reads the rows of its recordings: before the lock of the app.
                SyncKind::Flight => {
                    let _files = self.shared.flight_files();
                    let mut inner = self.inner()?;
                    entry::draft(&mut inner.storage, self.data_dir(), *kind, *id)
                }
                _ => {
                    let mut inner = self.inner()?;
                    entry::draft(&mut inner.storage, self.data_dir(), *kind, *id)
                }
            };
            let (mut local, path, prev) = match draft {
                // Waits for a server that takes attachments.
                Ok(Draft::Ready(local))
                    if *kind == SyncKind::Message
                        && local.item.format == MESSAGE_FORMAT
                        && !self.attachments =>
                {
                    dropped.push(*id);
                    continue;
                }
                Ok(Draft::Ready(local)) => {
                    out.push(local);
                    continue;
                }
                Ok(Draft::Hash { local, path, prev }) => (local, path, prev),
                Err(StorageError::NotFound(_)) => {
                    dropped.push(*id);
                    continue;
                }
                Err(e) => return Err(err(e)),
            };
            // Without the lock: a file may be large.
            let hashed = match is_media_path(&path) {
                true => hash_file(&self.data_dir().join(&path)).ok(),
                false => None,
            };
            let id = local.item.id;
            let mut inner = self.inner()?;
            // Changed meanwhile: read again by the next call.
            let mark = inner.storage.sync_mark(SyncKind::Media, id).map_err(err)?;
            if mark.is_none_or(|mark| mark.rev != local.rev) {
                dropped.push(id);
                continue;
            }
            match hashed {
                Some((sha256, size)) => {
                    let row = entry::held_file(id, ROLE_FILE, sha256, size, prev.as_ref());
                    match inner.storage.put_sync_file(&row) {
                        Ok(()) => {}
                        // Gone meanwhile.
                        Err(StorageError::NotFound(_)) => {
                            dropped.push(id);
                            continue;
                        }
                        Err(e) => return Err(err(e)),
                    }
                    local.item.files.push(file_ref(ROLE_FILE, &sha256, size));
                    out.push(local);
                }
                None => {
                    // Skipped until it changes again.
                    match inner.storage.set_sync_problem(id, local.rev, MISSING_FILE) {
                        Ok(()) | Err(StorageError::NotFound(_)) => {}
                        Err(e) => return Err(err(e)),
                    }
                    dropped.push(id);
                }
            }
        }
        Ok(out)
    }

    /// The entry of a changed recording. Its original is hashed under
    /// `Shared::flight_files` only, before the lock of the app.
    fn draft_recording(&self, id: Uuid) -> Result<Result<Draft, StorageError>, StoreError> {
        let _files = self.shared.flight_files();
        let sha256 = match self.inner()?.storage.sync_recording(id) {
            Ok(row) => row.sha256,
            Err(e) => return Ok(Err(e)),
        };
        let original = originals::verified_size(self.data_dir(), id, &sha256);
        let mut inner = self.inner()?;
        let mark = match inner.storage.sync_mark(SyncKind::Recording, id) {
            Ok(Some(mark)) => mark,
            Ok(None) => return Ok(Err(StorageError::NotFound(id))),
            Err(e) => return Ok(Err(e)),
        };
        Ok(recording::draft_hashed(
            &mut inner.storage,
            id,
            mark,
            original,
        ))
    }

    /// Whether the entry of a file lives: a track, a route, or a medium of a
    /// track, neither of them deleted; or a recording that is live, awaited
    /// (it has no row, and its file row is seen only then), or deleted here
    /// without a change and made anew with the file that is not held yet.
    fn alive(storage: &Storage, row: &SyncFile) -> Result<bool, StorageError> {
        let kind = kind_of_role(&row.role);
        let mark = storage.sync_mark(kind, row.item)?;
        if kind == SyncKind::Recording {
            return Ok(
                mark.is_none_or(|mark| !mark.deleted || (!row.held && mark.rev == mark.synced_rev))
            );
        }
        let Some(mark) = mark else {
            return Ok(false);
        };
        if mark.deleted {
            return Ok(false);
        }
        if kind != SyncKind::Media {
            return Ok(true);
        }
        let track = storage.sync_media(row.item)?.record.track_id;
        Ok(storage
            .sync_mark(SyncKind::Track, track)?
            .is_some_and(|mark| !mark.deleted))
    }

    /// The rows of `sha256` that are held (`true`) or not, of live entries.
    fn rows(&self, sha256: &[u8; 32], held: bool) -> Result<Vec<SyncFile>, StoreError> {
        let inner = self.inner()?;
        let mut rows = Vec::new();
        for row in inner.storage.sync_files_by_sha(sha256).map_err(err)? {
            if row.held == held && Self::alive(&inner.storage, &row).map_err(err)? {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    /// The points of a track arrived: they replace those here if they fit its
    /// sections, unless those here are the same recording with richer points
    /// (see [`richer`]); then those here stay, and the track counts as changed
    /// so that they go up. Decoded and compared without the lock; each row is
    /// written only if its track did not change meanwhile, else it is left for
    /// the next round.
    fn points_arrived(&self, rows: &[SyncFile], part: &Path) -> Result<(), StoreError> {
        let sections = std::fs::read(part)
            .ok()
            .and_then(|bytes| decode_points(&bytes).ok());
        let mut refused = Vec::new();
        for row in rows {
            let id = row.item;
            let (rev, local) = {
                let inner = self.inner()?;
                let Some(mark) = inner.storage.sync_mark(SyncKind::Track, id).map_err(err)? else {
                    continue;
                };
                let points: Vec<Vec<TrackPoint>> = match inner.storage.load_track(id) {
                    Ok(track) => track.segments.into_iter().map(|s| s.points).collect(),
                    Err(StorageError::NotFound(_)) => continue,
                    Err(e) => return Err(err(e)),
                };
                (mark.rev, points)
            };
            let kept = sections
                .as_deref()
                .filter(|server| richer::keeps_local(&local, server))
                .map(|_| {
                    let slices: Vec<&[TrackPoint]> = local.iter().map(Vec::as_slice).collect();
                    let bytes = encode_points(&slices);
                    (sha_of(&bytes), bytes.len() as u64)
                });
            drop(local);
            let mut inner = self.inner()?;
            let written = inner.storage.transaction(|storage| {
                // Changed meanwhile: the next round looks again.
                if storage
                    .sync_mark(SyncKind::Track, id)?
                    .is_none_or(|mark| mark.rev != rev)
                {
                    return Ok(false);
                }
                if let Some((sha256, size)) = kept {
                    // The points here are what the entry names now, a local
                    // change after the state taken, sent and uploaded next.
                    storage.put_sync_file(&entry::held_file(
                        id,
                        ROLE_POINTS,
                        sha256,
                        size,
                        Some(row),
                    ))?;
                    storage.touch_synced(SyncKind::Track, id, now_ms())?;
                    return Ok(true);
                }
                let replaced = match &sections {
                    Some(sections) => storage.replace_synced_points(id, sections),
                    None => Err(StorageError::Invalid("not a points file".into())),
                };
                let row = match replaced {
                    Ok(()) => SyncFile {
                        held: true,
                        ..row.clone()
                    },
                    // Not the sections it has: tried again after "Jetzt abgleichen".
                    Err(StorageError::Invalid(_)) => SyncFile {
                        failed: true,
                        ..row.clone()
                    },
                    Err(e) => return Err(e),
                };
                storage.put_sync_file(&row)?;
                Ok(false)
            });
            match written.map_err(|aborted| aborted.error) {
                Ok(true) => refused.push((id, row.sha256)),
                Ok(false) => {}
                Err(StorageError::NotFound(_)) => {}
                Err(e) => return Err(err(e)),
            }
        }
        // They go up in a round soon after, as a change made here would, not
        // only at the next regular one; once for each refused file.
        for (track, sha256) in refused {
            self.shared.sync.refused_points(track, sha256);
        }
        Ok(())
    }

    /// The plan of routes arrived: it becomes theirs if it reads as a plan
    /// the planner can work on (see [`route::take_arrived_plan`]). Read and
    /// checked without the lock, against the `rev` of each route from
    /// before the reading. A route loaded in the planner of the open account
    /// follows or is detached (see
    /// [`crate::routes::HeldPlanner::new_plan`]), decided under the locks
    /// the plan is written with. Returns the routes that took it.
    fn plan_arrived(&self, rows: &[SyncFile], part: &Path) -> Result<Vec<Uuid>, StoreError> {
        let mut seen = Vec::new();
        {
            let inner = self.inner()?;
            for row in rows {
                let mark = inner.storage.sync_mark(SyncKind::Route, row.item);
                if let Some(mark) = mark.map_err(err)? {
                    seen.push((row, mark.rev));
                }
            }
        }
        let plan = route::read_plan_file(part);
        let mut taken = Vec::new();
        for (row, rev) in seen {
            // In the order of `guide/app.rs`: the guidance before `inner`.
            let guide = self.shared.guide.lock();
            let guide = guide.unwrap_or_else(PoisonError::into_inner);
            let mut inner = self.inner()?;
            let open = inner.app_scope() == Scope::Owner(self.user);
            let mut planner = open.then(|| self.shared.routing.hold());
            let what = match (&planner, plan.as_deref()) {
                (Some(planner), Some(arrived)) => {
                    let stored = inner.storage.route_plan(row.item).ok();
                    planner.new_plan(row.item, stored.as_deref(), arrived, guide.is_some())
                }
                _ => NewPlan::Untouched,
            };
            match route::take_arrived_plan(&mut inner.storage, row, rev, plan.as_deref()) {
                Ok(true) => {
                    taken.push(row.item);
                    // A plan is followed only while no guidance runs (decided
                    // under the guide slot held here), so there is no guide to
                    // set anew: one started right after this is built on the
                    // followed plan and stays as it was started.
                    if let Some(planner) = planner.as_mut() {
                        planner.apply(what);
                    }
                }
                Ok(false) | Err(StorageError::NotFound(_)) => {}
                Err(e) => return Err(err(e)),
            }
        }
        Ok(taken)
    }

    /// The file of media arrived: each gets its own copy in the media folder.
    fn file_arrived(
        &self,
        sha256: &[u8; 32],
        rows: &[SyncFile],
        part: &Path,
    ) -> Result<(), StoreError> {
        // Copies for all but the last, which takes the part itself; without the lock.
        let mut sources = Vec::new();
        let hex = sha_hex(sha256);
        for (n, _) in rows.iter().enumerate().skip(1) {
            let copy = part.with_file_name(format!("{hex}.{n}.copy"));
            std::fs::copy(part, &copy).map_err(err)?;
            sources.push(copy);
        }
        sources.push(part.to_path_buf());
        let data_dir = self.data_dir();
        let mut inner = match self.inner() {
            Ok(inner) => inner,
            Err(e) => {
                // The copies; the part itself goes with the account or stays for the next round.
                for copy in &sources[..sources.len() - 1] {
                    let _ = std::fs::remove_file(copy);
                }
                return Err(e);
            }
        };
        let mut result = Ok(());
        for (row, source) in rows.iter().zip(&sources) {
            let record = match inner.storage.sync_media(row.item) {
                Ok(media) => media.record,
                Err(StorageError::NotFound(_)) => continue,
                Err(e) => {
                    result = Err(err(e));
                    break;
                }
            };
            let ext = record.file.as_deref().and_then(safe_ext);
            let placed = match place(data_dir, source, row.item, ext.as_deref()) {
                Ok(placed) => placed,
                Err(e) => {
                    result = Err(err(e));
                    break;
                }
            };
            let stored = inner
                .storage
                .transaction(|storage| {
                    storage.set_synced_media_file(row.item, Some(&placed))?;
                    storage.put_sync_file(&SyncFile {
                        held: true,
                        failed: false,
                        ..row.clone()
                    })
                })
                .map_err(|aborted| aborted.error);
            if let Err(e) = stored {
                // Not named by anything: it would only be left over.
                let _ = std::fs::remove_file(data_dir.join(&placed));
                result = Err(err(e));
                break;
            }
            // What the medium named before, if it is not the file just placed.
            if let Some(old) = record.file.filter(|old| *old != placed) {
                remove_media_files_named(data_dir, &[old]);
            }
        }
        drop(inner);
        let _ = sync_dir(&data_dir.join(crate::media::MEDIA_DIR));
        for source in &sources {
            let _ = std::fs::remove_file(source);
        }
        result
    }
}

impl Store for AppStore {
    fn cursor(&mut self) -> Result<i64, StoreError> {
        let row = self.inner()?.storage.account(self.user).map_err(err)?;
        row.map(|row| row.cursor)
            .ok_or_else(|| StoreError(GONE.into()))
    }

    fn set_cursor(&mut self, seq: i64) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        inner
            .storage
            .set_account_cursor(self.user, seq)
            .map_err(err)
    }

    fn state(&mut self, kind: &str, id: Uuid) -> Result<Option<LocalState>, StoreError> {
        let Some(kind) = self.kind_of(kind) else {
            return Ok(None);
        };
        let mut inner = self.inner()?;
        let mark = inner.storage.sync_mark(kind, id).map_err(err)?;
        // Asked only for an entry the server has. A message deleted here
        // that counts as never sent (the answer to its sending was lost) is
        // at the server after all: its deletion must go up.
        if kind == SyncKind::Message
            && mark.is_some_and(|mark| mark.deleted && mark.synced_rev == 0)
        {
            inner.storage.note_message_at_server(id).map_err(err)?;
        }
        drop(inner);
        // A packing entry deleted before the server ever had it is never
        // sent; one the server shows under its id (a list's id is derived
        // from its route, so another device may have sent one) is taken
        // rather than kept apart for ever.
        let packing = matches!(
            kind,
            SyncKind::Gear | SyncKind::PackModule | SyncKind::PackList
        );
        Ok(mark.map(|mark| LocalState {
            rev: mark.rev,
            changed: match kind {
                SyncKind::Message => message::changed_message(mark),
                // It never changes: the server's state is the same part.
                SyncKind::MessagePart => false,
                // The server's state is always taken: it is merged with the
                // body data here, and the merge goes up if it differs. So a
                // device learns of an entry of another key before it sends.
                SyncKind::Profile => false,
                _ => {
                    mark.rev > mark.synced_rev && !(packing && mark.deleted && mark.synced_rev == 0)
                }
            },
            updated_at_ms: mark.updated_at_ms,
        }))
    }

    fn take(&mut self, item: &ServerItem, seen: Option<i64>) -> Result<Took, StoreError> {
        let remote = &item.item;
        // No entry here has a kind this store does not know.
        let Some(kind) = self.kind_of(&remote.kind) else {
            return Ok(Took::Skipped);
        };
        let known = match kind {
            SyncKind::Track => TRACK_FORMAT,
            SyncKind::Media => MEDIA_FORMAT,
            SyncKind::Route => ROUTE_FORMAT,
            SyncKind::Recording => RECORDING_FORMAT,
            SyncKind::Flight => LOGBOOK_FORMAT,
            SyncKind::Gear => GEAR_FORMAT,
            SyncKind::PackModule => PACK_MODULE_FORMAT,
            SyncKind::PackList => PACK_LIST_FORMAT,
            SyncKind::Message => MESSAGE_FORMAT,
            SyncKind::MessagePart => MESSAGE_PART_FORMAT,
            SyncKind::ChatState => CHAT_STATE_FORMAT,
            SyncKind::Profile => PROFILE_FORMAT,
        };
        let shared = Arc::clone(&self.shared);
        let data_dir = shared.data_dir.as_path();
        // Before the lock of the app.
        let flight_kinds = matches!(kind, SyncKind::Recording | SyncKind::Flight);
        let _files = flight_kinds.then(|| shared.flight_files());
        // A file of the medium that lies here is hashed without the lock: if
        // it is the one the server names, it is kept, not fetched again.
        let check = {
            let inner = self.inner()?;
            entry::file_to_check(&inner.storage, data_dir, remote).map_err(err)?
        };
        let hashed = check.and_then(|path| {
            let (sha256, size) = hash_file(&data_dir.join(&path)).ok()?;
            Some(Hashed { path, sha256, size })
        });
        let mut inner = self.inner()?;
        let mark = inner.storage.sync_mark(kind, remote.id).map_err(err)?;
        if mark.map(|mark| mark.rev) != seen {
            return Ok(Took::Changed);
        }
        if kind == SyncKind::Message && message::keeps_deletion(mark, remote) {
            return Ok(Took::Skipped);
        }
        let readable =
            remote.format <= known && (remote.deleted || entry::well_formed_files(remote));
        // The flight a recording deleted by the server leaves, for the listener.
        // The recordings of a flight, to tell which of them its state sets waiting.
        let members = match kind {
            SyncKind::Flight => inner.storage.recordings_of(remote.id).map_err(err)?,
            _ => Vec::new(),
        };
        let left = match (kind, remote.deleted) {
            (SyncKind::Recording, true) => inner.storage.recording(remote.id).map_err(err)?,
            _ => None,
        };
        // A live message with an attachment that the server's state deletes.
        let attachment_gone = kind == SyncKind::Message
            && remote.deleted
            && mark.is_some_and(|mark| !mark.deleted)
            && {
                let message = inner.storage.sync_message(remote.id).map_err(err)?;
                message.attachment_json.is_some()
            };
        let cx = Context {
            fetch_all: self.fetch_all,
            flights: self.flights,
            recording: inner.recording_track(),
            data_dir,
            hashed,
        };
        let taken = match kind {
            // Before the check of the format: a pending change here is never
            // counted as sent by an entry this app cannot read.
            SyncKind::Profile => profile::take(&mut inner.storage, self.user, remote, now_ms()),
            _ if !readable => entry::not_taken(&mut inner.storage, kind, remote.id, mark),
            SyncKind::Track => entry::take_track(&mut inner.storage, &cx, remote, mark),
            SyncKind::Media => entry::take_media(&mut inner.storage, &cx, remote, mark),
            SyncKind::Route => route::take_route(&mut inner.storage, &cx, remote, mark),
            SyncKind::Recording => recording::take_recording(&mut inner.storage, &cx, remote, mark),
            SyncKind::Flight => flight::take_flight(&mut inner.storage, &cx, remote, mark),
            SyncKind::Gear => pack::take_gear(&mut inner.storage, &cx, remote, mark),
            SyncKind::PackModule => pack::take_pack_module(&mut inner.storage, &cx, remote, mark),
            SyncKind::PackList => pack::take_pack_list(&mut inner.storage, &cx, remote, mark),
            SyncKind::Message => message::take_message(&mut inner.storage, &cx, remote, mark),
            SyncKind::MessagePart => {
                message::take_message_part(&mut inner.storage, &cx, remote, mark)
            }
            SyncKind::ChatState => message::take_chat_state(&mut inner.storage, &cx, remote, mark),
        };
        let Taken {
            took,
            remove,
            package,
        } = taken.map_err(err)?;
        // Under the lock it was written with; only the open account's planner.
        if kind == SyncKind::Route
            && remote.deleted
            && took == Took::Done
            && inner.app_scope() == Scope::Owner(self.user)
        {
            self.shared.routing.unload(remote.id);
        }
        // Only once the rows no longer name them.
        remove_media_files_named(&shared.data_dir, &remove);
        if let Some(track) = package {
            shared.delete_package(track);
        }
        // A part the server has, of a message deleted here, is done with too.
        let part_gone = kind == SyncKind::MessagePart
            && message_files::message_of(&inner.storage, remote.id)
                .is_ok_and(|message| message.deleted);
        if attachment_gone || part_gone {
            self.release_sent(&mut inner.storage, attachment_gone)?;
        }
        let mut live_message = false;
        // The conversation, for the listener, and whether its sender is unknown.
        let chat = match (kind, took) {
            (SyncKind::Message, Took::Done | Took::Revived) => {
                let message = inner.storage.sync_message(remote.id).map_err(err)?;
                let unknown = !message.deleted && message.sender != self.user && {
                    let contacts = inner.storage.contacts().map_err(err)?;
                    contacts.iter().all(|contact| contact.id != message.sender)
                };
                let carried = message.attachment_json.as_deref();
                live_message = message.sender != self.user
                    && carried.is_some_and(|json| kind_of(json) == "live");
                Some((message.chat, unknown))
            }
            (SyncKind::MessagePart, Took::Done) => {
                let message = message_files::message_of(&inner.storage, remote.id);
                Some((message.map_err(err)?.chat, false))
            }
            (SyncKind::ChatState, Took::Done | Took::Revived) => {
                let state = inner.storage.sync_chat_state(remote.id).map_err(err)?;
                Some((state.chat, false))
            }
            _ => None,
        };
        let mut released = false;
        if kind == SyncKind::Flight && matches!(took, Took::Done | Took::Revived) {
            for member in &members {
                let now = inner.storage.recording(member.id).map_err(err)?;
                released |=
                    now.is_some_and(|now| now.waiting && now.flight.is_none() && !now.deleted);
            }
        }
        // A deleted flight no longer holds the recordings that wait with a question about it.
        if kind == SyncKind::Flight && remote.deleted && took == Took::Done {
            let recordings = inner.storage.recordings().map_err(err)?;
            released |= recordings
                .iter()
                .any(|row| row.waiting && row.asked == Some(remote.id));
        }
        drop(inner);
        self.released |= released;
        self.live_message |= live_message;
        if let Some((chat, unknown)) = chat {
            self.chats.push(chat);
            self.unknown_sender |= unknown;
        }
        if kind == SyncKind::Route && matches!(took, Took::Done | Took::Revived) {
            self.arrived_routes.push(remote.id);
        }
        if took == Took::Done
            && let Some(flight) = left.and_then(|row| row.flight)
        {
            self.arrived.push(flight);
        }
        Ok(took)
    }

    /// Now it is known which messages deleted here while they were sent the
    /// server never had: nothing of them is owed to anybody. And the body
    /// data may go now, see [`profile::after_pull`].
    fn pulled(&mut self) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        if inner.storage.settle_offers().map_err(err)? {
            message_files::remove_unnamed(&inner.storage, self.data_dir(), self.user);
        }
        profile::after_pull(&mut inner.storage, self.user, now_ms()).map_err(err)?;
        drop(inner);
        self.pulled = true;
        Ok(())
    }

    fn changed(
        &mut self,
        limit: usize,
        skip: &HashSet<Uuid>,
    ) -> Result<Vec<LocalItem>, StoreError> {
        let mut skip = skip.clone();
        loop {
            skip.extend(&self.left_out);
            let ids = {
                let mut inner = self.inner()?;
                inner.storage.restamp_future(now_ms()).map_err(err)?;
                inner.storage.sync_changed(limit, &skip).map_err(err)?
            };
            let (ids, others): (Vec<_>, Vec<_>) =
                ids.into_iter().partition(|(kind, _)| self.sends(*kind));
            let mut dropped: Vec<Uuid> = others.into_iter().map(|(_, id)| id).collect();
            self.left_out.extend(&dropped);
            let found = self.drafts(&ids, &mut dropped)?;
            // Ends: every pass that finds nothing drops at least one more id.
            if !found.is_empty() || dropped.is_empty() {
                return Ok(found);
            }
            skip.extend(dropped);
        }
    }

    fn offer(&mut self, item: &Item) -> Result<bool, StoreError> {
        if item.kind != KIND_MESSAGE || item.deleted {
            return Ok(true);
        }
        let mut inner = self.inner()?;
        inner.storage.note_message_offered(item.id).map_err(err)
    }

    fn accepted(
        &mut self,
        kind: &str,
        id: Uuid,
        rev: i64,
        files: &[FileRef],
    ) -> Result<(), StoreError> {
        let Some(kind) = self.kind_of(kind) else {
            return Ok(());
        };
        let mut inner = self.inner()?;
        if kind == SyncKind::Profile {
            let Some(mark) = self.profile_mark.as_deref() else {
                return Ok(());
            };
            return profile::accepted(&mut inner.storage, self.user, rev, mark).map_err(err);
        }
        match inner.storage.set_synced(kind, id, rev) {
            Ok(()) => {}
            Err(StorageError::NotFound(_)) => return Ok(()),
            Err(e) => return Err(err(e)),
        }
        if matches!(kind, SyncKind::Message | SyncKind::MessagePart) {
            // Before: what is kept of a deleted message may go now.
            let message = message_files::message_of(&inner.storage, id).ok();
            message_files::note_present(&mut inner.storage, id, files).map_err(err)?;
            self.release_sent(&mut inner.storage, false)?;
            drop(inner);
            // The page hears that it was sent.
            self.chats.extend(message.map(|message| message.chat));
            return Ok(());
        }
        for file in files {
            let Some(sha256) = core_sync::items::sha_from_hex(&file.sha256) else {
                continue;
            };
            let row = inner.storage.sync_file(id, &file.role).map_err(err)?;
            if let Some(row) = row
                && row.sha256 == sha256
                && row.at_server != file.present
            {
                inner
                    .storage
                    .put_sync_file(&SyncFile {
                        at_server: file.present,
                        ..row
                    })
                    .map_err(err)?;
            }
        }
        Ok(())
    }

    fn rejected(&mut self, kind: &str, id: Uuid, rev: i64, why: &str) -> Result<(), StoreError> {
        let Some(kind) = self.kind_of(kind) else {
            return Ok(());
        };
        let mut inner = self.inner()?;
        // The conversation of a refused message: the page hears of it as of a
        // taken one, else the message would show as waiting until the next.
        let mut refused_in = None;
        let stored = match kind {
            // In its own row, shown at the message.
            SyncKind::Message | SyncKind::MessagePart => {
                // Before: a part of a deleted message goes with its refusal.
                let message = message_files::message_of(&inner.storage, id).ok();
                refused_in = message.map(|message| message.chat);
                let stored = match kind {
                    SyncKind::Message => inner.storage.set_message_problem(id, rev, why),
                    _ => inner.storage.set_message_part_problem(id, rev, why),
                };
                self.release_sent(&mut inner.storage, true)?;
                stored
            }
            // Goes up again with the next round, once the clock is right.
            SyncKind::ChatState if why == reason::CLOCK_AHEAD => {
                inner.storage.restamp_chat_state(id, rev, now_ms())
            }
            // Left out until it changes again.
            SyncKind::ChatState => inner.storage.set_synced(kind, id, rev),
            _ => inner.storage.set_sync_problem(id, rev, why),
        };
        drop(inner);
        self.chats.extend(refused_in);
        match stored {
            Ok(()) | Err(StorageError::NotFound(_)) => Ok(()),
            Err(e) => Err(err(e)),
        }
    }

    fn entries_done(&mut self) {
        self.tell_live_message();
        if !self.by_runner {
            return;
        }
        if let Some(chats) = self.take_messages() {
            tell_messages(&self.shared, Some(self.user), &chats);
        }
        self.shared.sync.entries_done();
        self.files_since = Some(Instant::now());
    }

    fn round_wanted(&mut self) -> bool {
        let sync = &self.shared.sync;
        let files_first = sync.timing().files_first;
        self.files_since
            .is_some_and(|since| since.elapsed() >= files_first)
            && sync.round_due()
    }

    fn uploads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError> {
        let mut inner = self.inner()?;
        let rows = inner.storage.sync_uploads().map_err(err)?;
        let mut jobs = Jobs::default();
        for row in rows {
            if skip.contains(&row.sha256) {
                continue;
            }
            if row.size > self.max_file_bytes {
                // The server would refuse it: its entry shows the problem,
                // at its present `rev`, and the file is never offered.
                let kind = kind_of_role(&row.role);
                let mark = inner.storage.sync_mark(kind, row.item).map_err(err)?;
                if let Some(mark) = mark {
                    match inner
                        .storage
                        .set_sync_problem(row.item, mark.rev, TOO_LARGE)
                    {
                        Ok(()) | Err(StorageError::NotFound(_)) => {}
                        Err(e) => return Err(err(e)),
                    }
                }
                continue;
            }
            jobs.add(FileJob {
                sha256: row.sha256,
                size: row.size,
                large: row.role == ROLE_FILE,
                force: false,
            });
        }
        for row in inner.storage.message_uploads().map_err(err)? {
            // None is stored that is larger than any server takes.
            if !skip.contains(&row.sha256) && row.size <= self.max_file_bytes {
                jobs.add(FileJob {
                    sha256: row.sha256,
                    size: row.size,
                    large: row.large,
                    force: false,
                });
            }
        }
        Ok(jobs.list)
    }

    fn open_file(&mut self, sha256: &[u8; 32]) -> Result<Box<dyn ReadSeek>, StoreError> {
        // First that of a message, which never changes.
        let of_messages = self.inner()?.storage.message_files_by_sha(sha256);
        let mut of_messages = of_messages.map_err(err)?.into_iter();
        if of_messages.any(|row| row.held && !row.failed) {
            let path = message_files::path(self.data_dir(), self.user, sha256);
            if let Ok(file) = File::open(path) {
                return Ok(Box::new(file));
            }
        }
        for row in self.rows(sha256, true)? {
            if row.role == ROLE_POINTS {
                // Encoded anew; if the points changed, the round finds the
                // file does not fit and the entry is hashed again.
                let bytes = track_points(&self.inner()?.storage, row.item).map_err(err)?;
                if &sha_of(&bytes) == sha256 {
                    return Ok(Box::new(Cursor::new(bytes)));
                }
                continue;
            }
            if row.role == ROLE_IGC {
                // The original, read as it is; before the lock of the app.
                let _files = self.shared.flight_files();
                let stored = self.inner()?.storage.recording(row.item).map_err(err)?;
                let bytes = stored.and_then(|row| originals::load(self.data_dir(), &row).ok());
                if let Some(bytes) = bytes.filter(|bytes| &sha_of(bytes) == sha256) {
                    return Ok(Box::new(Cursor::new(bytes)));
                }
                continue;
            }
            if row.role == ROLE_PLAN {
                // Encoded anew, as the points of a track.
                let bytes = route_plan_file(&self.inner()?.storage, row.item).map_err(err)?;
                if let Some(bytes) = bytes.filter(|bytes| &sha_of(bytes) == sha256) {
                    return Ok(Box::new(Cursor::new(bytes)));
                }
                continue;
            }
            let record = match self.inner()?.storage.sync_media(row.item) {
                Ok(media) => media.record,
                Err(StorageError::NotFound(_)) => continue,
                Err(e) => return Err(err(e)),
            };
            let Some(path) = record.file.filter(|file| is_media_path(file)) else {
                continue;
            };
            if let Ok(file) = File::open(self.data_dir().join(path)) {
                return Ok(Box::new(file));
            }
        }
        Err(StoreError("the file is not on this device".into()))
    }

    fn uploaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        for row in inner.storage.sync_files_by_sha(sha256).map_err(err)? {
            if !row.at_server {
                inner
                    .storage
                    .put_sync_file(&SyncFile {
                        at_server: true,
                        ..row
                    })
                    .map_err(err)?;
            }
        }
        for row in inner.storage.message_files_by_sha(sha256).map_err(err)? {
            if !row.at_server {
                let there = MessageFile {
                    at_server: true,
                    ..row
                };
                message_files::put(&mut inner.storage, &there).map_err(err)?;
            }
        }
        self.release_sent(&mut inner.storage, false)
    }

    fn upload_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        self.check_message_files(sha256)?;
        let mut inner = self.inner()?;
        let rows = inner.storage.sync_files_by_sha(sha256).map_err(err)?;
        // Both or neither: a row gone without a change would never be hashed again.
        let failed = inner.storage.transaction(|storage| {
            for row in rows.into_iter().filter(|row| row.held) {
                // Hashed anew when its entry is read the next time.
                storage.delete_sync_file(row.item, &row.role)?;
                match storage.touch_synced(kind_of_role(&row.role), row.item, now_ms()) {
                    Ok(()) | Err(StorageError::NotFound(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        });
        failed.map_err(|aborted| err(aborted.error))
    }

    fn downloads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError> {
        let mut inner = self.inner()?;
        let mut jobs = Jobs::default();
        for row in inner.storage.sync_downloads().map_err(err)? {
            // Files of deleted entries come back with their entry.
            if skip.contains(&row.sha256) || !Self::alive(&inner.storage, &row).map_err(err)? {
                continue;
            }
            // Named larger than any plan: never fetched, a problem like a
            // file that failed (also again after "Jetzt abgleichen").
            if row.role == ROLE_PLAN && row.size > route::MAX_PLAN_FILE_BYTES {
                let failed = SyncFile {
                    failed: true,
                    ..row
                };
                inner.storage.put_sync_file(&failed).map_err(err)?;
                continue;
            }
            jobs.add(FileJob {
                sha256: row.sha256,
                size: row.size,
                large: row.role == ROLE_FILE,
                force: row.wanted >= 2,
            });
        }
        for row in inner.storage.message_downloads().map_err(err)? {
            if skip.contains(&row.sha256) {
                continue;
            }
            if row.role == ROLE_PLAN && row.size > route::MAX_PLAN_FILE_BYTES {
                let failed = MessageFile {
                    failed: true,
                    ..row
                };
                message_files::put(&mut inner.storage, &failed).map_err(err)?;
                continue;
            }
            jobs.add(FileJob {
                sha256: row.sha256,
                size: row.size,
                large: row.large,
                force: row.wanted >= 2,
            });
        }
        Ok(jobs.list)
    }

    fn part_path(&mut self, sha256: &[u8; 32]) -> Result<PathBuf, StoreError> {
        let dir = self.data_dir().join(SYNC_DIR);
        std::fs::create_dir_all(&dir).map_err(err)?;
        Ok(dir.join(format!("{}.part", sha_hex(sha256))))
    }

    fn downloaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        let part = self.part_path(sha256)?;
        // First, as a medium takes the part itself.
        self.message_file_arrived(sha256, &part)?;
        let rows = self.rows(sha256, false)?;
        let (igc, rows): (Vec<SyncFile>, Vec<SyncFile>) =
            rows.into_iter().partition(|row| row.role == ROLE_IGC);
        for row in &igc {
            let owner = Scope::Owner(self.user);
            if recording::recording_arrived(&self.shared, owner, row, &part).map_err(err)? {
                self.arrived_recordings.push(row.item);
            }
        }
        let (points, rest): (Vec<SyncFile>, Vec<SyncFile>) =
            rows.into_iter().partition(|row| row.role == ROLE_POINTS);
        let (plans, files): (Vec<SyncFile>, Vec<SyncFile>) =
            rest.into_iter().partition(|row| row.role == ROLE_PLAN);
        if !points.is_empty() {
            self.points_arrived(&points, &part)?;
        }
        if !plans.is_empty() {
            let routes = self.plan_arrived(&plans, &part)?;
            self.arrived_routes.extend(routes);
        }
        if !files.is_empty() {
            self.file_arrived(sha256, &files, &part)?;
        }
        let _ = std::fs::remove_file(&part);
        let tours = self.tours_of(&points, &files);
        self.arrived.extend(tours);
        Ok(())
    }

    fn download_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError> {
        {
            let mut inner = self.inner()?;
            for row in inner.storage.sync_files_by_sha(sha256).map_err(err)? {
                if !row.held && !row.failed {
                    inner
                        .storage
                        .put_sync_file(&SyncFile {
                            failed: true,
                            ..row
                        })
                        .map_err(err)?;
                }
            }
        }
        let rows = self.inner()?.storage.message_files_by_sha(sha256);
        let rows = rows.map_err(err)?.into_iter();
        self.message_files_failed(rows.filter(|row| !row.held && !row.failed).collect())?;
        let part = self.part_path(sha256)?;
        let _ = std::fs::remove_file(part);
        Ok(())
    }
}
