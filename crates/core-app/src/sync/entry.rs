//! Entries between the storage and the server: an entry built from its row
//! (`Store::changed`) and the server's state written into the rows
//! (`Store::take`).

use std::path::Path;
use std::str::FromStr;

use core_storage::{
    MAX_EXTRA_LOAD_G, MediaKind, MediaRecord, MediaSource, PutSynced, Storage, StorageError,
    SyncFile, SyncKind, SyncMark, SyncMedia, SyncTrack, TrackState,
};
use core_sync::content::{
    MEDIA_FORMAT, MediaData, SectionData, TRACK_FORMAT, TakenData, TrackData, TrackValues,
};
use core_sync::items::{
    FileRef, Item, KIND_MEDIA, KIND_TRACK, ROLE_FILE, ROLE_POINTS, sha_from_hex,
};
use core_sync::store::{LocalItem, Took};
use core_track::Activity;
use uuid::Uuid;

use super::files::{file_ref, media_name, place, safe_ext, sha_of, track_points};
use super::flight::{draft_flight, flight_section};
use super::message::{draft_chat_state, draft_message, draft_message_part};
use super::pack::{draft_gear, draft_pack_list, draft_pack_module};
use super::recording::draft_recording;
use super::route::draft_route;
use crate::app::now_ms;
use crate::flights::section_id_of;
use crate::media::{MEDIA_DIR, is_media_path, not_held};
use crate::receive::sync_dir;

/// An entry to send, built under the lock.
pub(super) enum Draft {
    Ready(LocalItem),
    /// Its file, `path` relative to the folder of the database, is hashed
    /// without the lock; `prev` is its row as it was.
    Hash {
        local: LocalItem,
        path: String,
        prev: Option<SyncFile>,
    },
}

fn corrupt(e: serde_json::Error) -> StorageError {
    StorageError::Corrupt(e.to_string())
}

/// The entry of a changed track, medium, route, recording, flight, piece of
/// gear, packing module, packing list, message, part of one or read mark as
/// it goes to the server; `data_dir` is the folder of the database. Whoever
/// drafts a recording holds `Shared::flight_files`.
pub(super) fn draft(
    storage: &mut Storage,
    data_dir: &Path,
    kind: SyncKind,
    id: Uuid,
) -> Result<Draft, StorageError> {
    let mark = storage
        .sync_mark(kind, id)?
        .ok_or(StorageError::NotFound(id))?;
    match kind {
        SyncKind::Track => draft_track(storage, id, mark),
        SyncKind::Media => draft_media(storage, id, mark),
        SyncKind::Route => draft_route(storage, id, mark),
        SyncKind::Recording => draft_recording(storage, data_dir, id, mark),
        SyncKind::Flight => draft_flight(storage, id, mark),
        SyncKind::Gear => draft_gear(storage, id, mark),
        SyncKind::PackModule => draft_pack_module(storage, id, mark),
        SyncKind::PackList => draft_pack_list(storage, id, mark),
        SyncKind::Message => draft_message(storage, id, mark),
        SyncKind::MessagePart => draft_message_part(storage, id, mark),
        SyncKind::ChatState => draft_chat_state(storage, id, mark),
        // Drafted by `profile::draft`, which needs the state of the round.
        SyncKind::Profile => Err(StorageError::Invalid(
            "body data are drafted with the round".into(),
        )),
    }
}

fn draft_track(storage: &mut Storage, id: Uuid, mark: SyncMark) -> Result<Draft, StorageError> {
    let track = storage.sync_track(id)?;
    let mut item = Item {
        kind: KIND_TRACK.into(),
        id,
        parent: None,
        updated_at_ms: track.updated_at_ms,
        deleted: track.deleted,
        format: TRACK_FORMAT,
        data: serde_json::Value::Null,
        files: Vec::new(),
    };
    if !track.deleted {
        let counts = track.counts;
        let data = TrackData {
            name: track.name,
            activity: track.activity,
            ended_at_ms: track.ended_at_ms,
            created_at_ms: track.created_at_ms,
            stats: track.stats,
            sections: track
                .sections
                .into_iter()
                .map(|(id, activity, reason)| SectionData {
                    id,
                    activity,
                    reason,
                })
                .collect(),
            // Unreadable stored values are not sent; those of newer rules as stored.
            values: track.values.as_deref().and_then(TrackValues::from_json),
            taken: track.taken_from.map(|from| TakenData { from, counts }),
            extra_load_g: track.extra_load_g,
        };
        item.data = serde_json::to_value(data).map_err(corrupt)?;
        item.files.push(points_ref(storage, id)?);
    }
    Ok(Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    }))
}

/// The points file of a track: encoded anew and kept as held, unless the
/// points of the server's state are not here yet; then those are named, so
/// that a change of the name does not take the points away.
fn points_ref(storage: &mut Storage, id: Uuid) -> Result<FileRef, StorageError> {
    let prev = storage.sync_file(id, ROLE_POINTS)?;
    if let Some(prev) = prev.as_ref().filter(|prev| !prev.held) {
        return Ok(file_ref(ROLE_POINTS, &prev.sha256, prev.size));
    }
    let bytes = track_points(storage, id)?;
    let sha256 = sha_of(&bytes);
    let size = bytes.len() as u64;
    storage.put_sync_file(&held_file(id, ROLE_POINTS, sha256, size, prev.as_ref()))?;
    Ok(file_ref(ROLE_POINTS, &sha256, size))
}

/// The row of a file this device holds, hashed just now. It stays at the
/// server if it is the same file; held files of this device are wanted, so
/// that they come back if their entry lives again after being deleted here.
pub(super) fn held_file(
    item: Uuid,
    role: &str,
    sha256: [u8; 32],
    size: u64,
    prev: Option<&SyncFile>,
) -> SyncFile {
    let same = prev.is_some_and(|prev| prev.sha256 == sha256);
    SyncFile {
        item,
        role: role.to_owned(),
        sha256,
        size,
        held: true,
        at_server: same && prev.is_some_and(|prev| prev.at_server),
        wanted: prev.map_or(1, |prev| prev.wanted.max(1)),
        failed: false,
    }
}

fn draft_media(storage: &mut Storage, id: Uuid, mark: SyncMark) -> Result<Draft, StorageError> {
    let SyncMedia { record, deleted } = storage.sync_media(id)?;
    let mut item = Item {
        kind: KIND_MEDIA.into(),
        id,
        parent: Some(record.track_id),
        updated_at_ms: record.updated_at_ms,
        deleted,
        format: MEDIA_FORMAT,
        data: serde_json::Value::Null,
        files: Vec::new(),
    };
    let rev = mark.rev;
    if deleted {
        return Ok(Draft::Ready(LocalItem { item, rev }));
    }
    // A flight has one section, whose id may be another on each device: its
    // media name it as every device names it.
    let section_id = match record.segment_id {
        Some(_) if storage.stored_activity(record.track_id)? == Some(Activity::Flight) => {
            Some(section_id_of(record.track_id))
        }
        section => section,
    };
    let data = media_data(&record, section_id);
    item.data = serde_json::to_value(data).map_err(corrupt)?;
    let prev = storage.sync_file(id, ROLE_FILE)?;
    // `None` is a file removed here.
    match (record.file, prev) {
        // Not fetched here (yet): the entry names the file it has, so that
        // a change of the text does not tell the server the file is gone.
        // The row tells, not the disk: the old file of a medium whose file
        // was replaced elsewhere may still lie here until the new one
        // arrives, and is never sent as the entry's file.
        (Some(_), Some(prev)) if !prev.held => {
            item.files
                .push(file_ref(ROLE_FILE, &prev.sha256, prev.size));
            Ok(Draft::Ready(LocalItem { item, rev }))
        }
        (Some(path), prev) => Ok(Draft::Hash {
            local: LocalItem { item, rev },
            path,
            prev,
        }),
        // Its file was removed here (the audio of a voice note), fetched or not.
        (None, Some(_)) => {
            storage.delete_sync_file(id, ROLE_FILE)?;
            Ok(Draft::Ready(LocalItem { item, rev }))
        }
        (None, None) => Ok(Draft::Ready(LocalItem { item, rev })),
    }
}

/// A medium as it travels, in the section `section_id`; its file goes apart.
pub(crate) fn media_data(record: &MediaRecord, section_id: Option<Uuid>) -> MediaData {
    MediaData {
        kind: record.kind.as_str().into(),
        source: record.source.as_str().into(),
        time_ms: record.time_ms,
        lat: record.lat,
        lon: record.lon,
        section_id,
        text: record.text.clone(),
        transcribed: record.transcribed,
        original_name: record.original_name.clone(),
        created_at_ms: record.created_at_ms,
        ext: record.file.as_deref().and_then(safe_ext),
    }
}

/// What taking the server's state needs besides the storage.
pub(super) struct Context<'a> {
    pub fetch_all: bool,
    /// Base: the flight log is synchronised, and so are the media of flights.
    pub flights: bool,
    /// The track being recorded, which is never touched.
    pub recording: Option<Uuid>,
    /// The folder of the database.
    pub data_dir: &'a Path,
    /// The file a medium names here, hashed without the lock: see [`file_to_check`].
    pub hashed: Option<Hashed>,
}

/// A medium's file as it lies here: its name and what it hashed to.
pub(super) struct Hashed {
    pub path: String,
    pub sha256: [u8; 32],
    pub size: u64,
}

/// Whether the file a medium names here lies in the media folder.
fn lies_here(data_dir: &Path, file: Option<&str>) -> bool {
    file.is_some_and(|file| is_media_path(file) && data_dir.join(file).is_file())
}

/// The file of the medium `remote` names here, if it is to be hashed before
/// the server's state is taken: it lies here, its row says it is held (or
/// there is none yet, as for every medium before the first round), and the
/// server names another file than the row. If it is the server's file, it is
/// kept instead of fetched again.
pub(super) fn file_to_check(
    storage: &Storage,
    data_dir: &Path,
    remote: &Item,
) -> Result<Option<String>, StorageError> {
    if remote.kind != KIND_MEDIA || remote.deleted {
        return Ok(None);
    }
    let Some(sha256) = remote
        .files
        .iter()
        .find(|f| f.role == ROLE_FILE)
        .and_then(|f| sha_from_hex(&f.sha256))
    else {
        return Ok(None);
    };
    let record = match storage.sync_media(remote.id) {
        Ok(media) => media.record,
        Err(StorageError::NotFound(_)) => return Ok(None),
        Err(e) => return Err(e),
    };
    if !lies_here(data_dir, record.file.as_deref()) {
        return Ok(None);
    }
    let check = match storage.sync_file(remote.id, ROLE_FILE)? {
        None => true,
        Some(row) => row.held && row.sha256 != sha256,
    };
    Ok(record.file.filter(|_| check))
}

/// What became of a taken entry, and what is left to do once the rows are written.
pub(super) struct Taken {
    pub took: Took,
    /// Files to remove, relative to the folder of the database.
    pub remove: Vec<String>,
    /// The track whose package for sending is to be removed.
    pub package: Option<Uuid>,
}

impl Taken {
    pub(super) fn only(took: Took) -> Taken {
        Taken {
            took,
            remove: Vec::new(),
            package: None,
        }
    }
}

/// Whether the track `id` is one that is synchronised here, or absent: not
/// the one being recorded, nor an unfinished one. A flight only as the parent
/// of media (`of_media`) where the flight log is synchronised; never as a
/// track of its own.
fn may_take_track(
    storage: &Storage,
    cx: &Context<'_>,
    id: Uuid,
    of_media: bool,
) -> Result<bool, StorageError> {
    if cx.recording == Some(id) {
        return Ok(false);
    }
    if storage.stored_activity(id)? == Some(Activity::Flight) && !(of_media && cx.flights) {
        return Ok(false);
    }
    // `None`: deleted or absent. Only the state is read: a tour with other
    // damage must not stop the rounds.
    let state = storage.stored_state(id)?;
    Ok(state.is_none_or(|state| state == TrackState::Finished))
}

/// Writing refused for this entry, as nothing here may take it: skipped.
pub(super) fn skipped_if_refused(
    put: Result<PutSynced, StorageError>,
) -> Result<Option<PutSynced>, StorageError> {
    match put {
        Ok(put) => Ok(Some(put)),
        Err(StorageError::OtherOwner | StorageError::Invalid(_) | StorageError::NotFound(_)) => {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// The server's state cannot be taken here (`Skipped`). A change made here
/// would be sent and answered "stale" in every round: the server's state
/// holds there, the one here stays as it is and counts as synchronised.
/// Nothing is deleted.
pub(super) fn not_taken(
    storage: &mut Storage,
    kind: SyncKind,
    id: Uuid,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    if let Some(mark) = mark
        && mark.rev > mark.synced_rev
    {
        storage.set_synced(kind, id, mark.rev)?;
    }
    Ok(Taken::only(Took::Skipped))
}

pub(super) fn took(put: PutSynced) -> Took {
    match put {
        PutSynced::Done => Took::Done,
        PutSynced::Changed => Took::Changed,
        PutSynced::Revived => Took::Revived,
    }
}

/// Runs `work` in one transaction: the entry and the rows of its files are
/// written together or not at all.
pub(super) fn atomically<T>(
    storage: &mut Storage,
    work: impl FnOnce(&mut Storage) -> Result<T, StorageError>,
) -> Result<T, StorageError> {
    storage.transaction(work).map_err(|aborted| aborted.error)
}

/// What one transaction of `take_*` did: `None` if writing was refused.
type Written = Option<(PutSynced, Vec<String>)>;

/// Takes the server's state of a track whose `rev` here is `seen`, checked by the caller.
pub(super) fn take_track(
    storage: &mut Storage,
    cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let id = remote.id;
    let seen = mark.map(|m| m.rev);
    // Never sent from here either.
    if !may_take_track(storage, cx, id, false)? {
        return Ok(Taken::only(Took::Skipped));
    }
    let track = if remote.deleted {
        // Nothing to delete here.
        if mark.is_none() {
            return Ok(Taken::only(Took::Skipped));
        }
        SyncTrack {
            deleted: true,
            updated_at_ms: remote.updated_at_ms,
            ..storage.sync_track(id)?
        }
    } else {
        let Ok(data) = serde_json::from_value::<TrackData>(remote.data.clone()) else {
            return not_taken(storage, SyncKind::Track, id, mark);
        };
        if data.activity == Activity::Flight {
            return not_taken(storage, SyncKind::Track, id, mark);
        }
        // The earlier one stays: an import is stamped with its own time, the
        // recording device knows the real one.
        let created_at_ms = match mark {
            Some(_) => match storage.sync_track(id) {
                Ok(here) => here.created_at_ms.min(data.created_at_ms),
                Err(StorageError::NotFound(_)) => data.created_at_ms,
                Err(e) => return Err(e),
            },
            None => data.created_at_ms,
        };
        SyncTrack {
            id,
            name: data.name,
            activity: data.activity,
            ended_at_ms: data.ended_at_ms,
            stats: data.stats,
            created_at_ms,
            updated_at_ms: remote.updated_at_ms,
            deleted: false,
            sections: data
                .sections
                .into_iter()
                .map(|s| (s.id, s.activity, s.reason))
                .collect(),
            values: data
                .values
                .as_ref()
                .map(TrackValues::to_json)
                .transpose()
                .map_err(corrupt)?,
            counts: data.taken.as_ref().is_none_or(|taken| taken.counts),
            taken_from: data.taken.map(|taken| taken.from),
            // A value out of range, which no app of the account sets, counts as none.
            extra_load_g: data
                .extra_load_g
                .filter(|g| (1..=MAX_EXTRA_LOAD_G).contains(g)),
        }
    };

    if !remote.deleted {
        let written: Written = atomically(storage, |storage| {
            let Some(put) = skipped_if_refused(storage.put_synced_track(&track, seen))? else {
                return Ok(None);
            };
            if put == PutSynced::Changed {
                return Ok(Some((put, Vec::new())));
            }
            let remove = take_files(storage, cx, id, ROLE_POINTS, &remote.files, None, &mut None)?;
            Ok(Some((put, remove)))
        })?;
        let Some((put, remove)) = written else {
            return not_taken(storage, SyncKind::Track, id, mark);
        };
        return Ok(Taken {
            took: took(put),
            remove,
            package: None,
        });
    }

    // Deleted: its media and their files go as by `App::delete_track`.
    let was_live = mark.is_some_and(|m| !m.deleted);
    let media = match was_live {
        true => storage.list_media(id)?,
        false => Vec::new(),
    };
    // Lasting: the files must not be gone if the track comes back after a
    // power failure.
    let put = storage.lasting(|storage| {
        atomically(storage, |storage| {
            let put = skipped_if_refused(storage.put_synced_track(&track, seen))?;
            if put.is_some_and(|put| put != PutSynced::Changed) && was_live {
                storage.delete_transfer_sent_for(id)?;
                for m in &media {
                    not_held(storage, m.id)?;
                }
            }
            Ok(put)
        })
    })?;
    let Some(put) = put else {
        return not_taken(storage, SyncKind::Track, id, mark);
    };
    if put == PutSynced::Changed || !was_live {
        return Ok(Taken::only(took(put)));
    }
    Ok(Taken {
        took: took(put),
        remove: media.into_iter().filter_map(|m| m.file).collect(),
        package: Some(id),
    })
}

/// Takes the server's state of a medium whose `rev` here is `seen`, checked by the caller.
pub(super) fn take_media(
    storage: &mut Storage,
    cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let id = remote.id;
    let seen = mark.map(|m| m.rev);
    let local = match mark {
        Some(_) => Some(storage.sync_media(id)?),
        None => None,
    };
    // A medium of a flight where the flight log is not synchronised (Trail)
    // stays; it is never sent from there either.
    if let Some(local) = &local
        && !may_take_track(storage, cx, local.record.track_id, true)?
    {
        return Ok(Taken::only(Took::Skipped));
    }
    let parent_here = match remote.parent {
        Some(parent) => {
            storage.sync_mark(SyncKind::Track, parent)?.is_some()
                && may_take_track(storage, cx, parent, true)?
        }
        None => false,
    };
    // The server's state cannot be written without its tour.
    if !parent_here {
        return not_taken(storage, SyncKind::Media, id, mark);
    }
    let media = match (&local, remote.deleted) {
        (None, true) => match deleted_unseen(storage, remote)? {
            Some(media) => media,
            None => return Ok(Taken::only(Took::Skipped)),
        },
        (Some(local), true) => {
            let mut record = local.record.clone();
            record.updated_at_ms = remote.updated_at_ms;
            SyncMedia {
                record,
                deleted: true,
            }
        }
        (_, false) => match media_of(remote) {
            Some(record) => SyncMedia {
                record,
                deleted: false,
            },
            None => return not_taken(storage, SyncKind::Media, id, mark),
        },
    };
    let of_flight = !media.deleted
        && cx.flights
        && storage.stored_activity(media.record.track_id)? == Some(Activity::Flight);
    let ext = remote
        .data
        .get("ext")
        .and_then(|ext| ext.as_str())
        .and_then(|ext| safe_ext(&format!("x.{ext}")));
    // The old file moved to the name of the new one's extension, until the
    // transaction holds; moved back if it does not.
    let mut renamed = None;
    let written: Result<Written, StorageError> = atomically(storage, |storage| {
        let mut media = media;
        if of_flight {
            // Whatever id its section has on the device that sent it.
            let flight = media.record.track_id;
            let named = media.record.segment_id;
            media.record.segment_id = flight_section(storage, flight, named, now_ms())?;
        }
        let Some(put) = skipped_if_refused(storage.put_synced_media(&media, seen))? else {
            return Ok(None);
        };
        if put == PutSynced::Changed {
            return Ok(Some((put, Vec::new())));
        }
        let remove = if remote.deleted {
            let was_live = local.as_ref().is_some_and(|l| !l.deleted);
            match (was_live, local.as_ref().and_then(|l| l.record.file.clone())) {
                (true, Some(file)) => {
                    not_held(storage, id)?;
                    vec![file]
                }
                _ => Vec::new(),
            }
        } else {
            let (files, ext) = (&remote.files, ext.as_deref());
            take_files(storage, cx, id, ROLE_FILE, files, ext, &mut renamed)?
        };
        Ok(Some((put, remove)))
    });
    let written = match written {
        Ok(written) => written,
        Err(e) => {
            if let Some((old, placeholder)) = renamed {
                let _ = std::fs::rename(cx.data_dir.join(placeholder), cx.data_dir.join(old));
            }
            return Err(e);
        }
    };
    let Some((put, remove)) = written else {
        return not_taken(storage, SyncKind::Media, id, mark);
    };
    Ok(Taken {
        took: took(put),
        remove,
        package: None,
    })
}

/// What is kept of a medium another device deleted before this one ever had
/// it: for a tour taken over from a message the deletion itself, as taking
/// over here again would give the medium the same id and bring it back (see
/// `takeover.rs`). `None` for any other tour: nothing to delete here.
fn deleted_unseen(storage: &Storage, remote: &Item) -> Result<Option<SyncMedia>, StorageError> {
    let Some(track_id) = remote.parent else {
        return Ok(None);
    };
    if !storage.is_taken_over(track_id)? {
        return Ok(None);
    }
    Ok(Some(SyncMedia {
        // A deletion says nothing of what the medium was.
        record: MediaRecord {
            id: remote.id,
            track_id,
            segment_id: None,
            kind: MediaKind::Text,
            source: MediaSource::Typed,
            time_ms: None,
            lat: None,
            lon: None,
            file: None,
            text: None,
            transcribed: false,
            created_at_ms: remote.updated_at_ms,
            updated_at_ms: remote.updated_at_ms,
            rev: 0,
            original_name: None,
        },
        deleted: true,
    }))
}

/// The record of a medium from the server's state; `None` if this version
/// cannot read it. Its file is left as it is.
fn media_of(remote: &Item) -> Option<MediaRecord> {
    let data: MediaData = serde_json::from_value(remote.data.clone()).ok()?;
    Some(MediaRecord {
        id: remote.id,
        track_id: remote.parent?,
        segment_id: data.section_id,
        kind: MediaKind::from_str(&data.kind).ok()?,
        source: MediaSource::from_str(&data.source).ok()?,
        time_ms: data.time_ms,
        lat: data.lat,
        lon: data.lon,
        file: None,
        text: data.text,
        transcribed: data.transcribed,
        created_at_ms: data.created_at_ms,
        updated_at_ms: remote.updated_at_ms,
        rev: 0,
        original_name: data.original_name,
    })
}

/// Whether every file the server's state names has a SHA this version can
/// read; an entry with one it cannot is not taken.
pub(super) fn well_formed_files(item: &Item) -> bool {
    item.files.iter().all(|f| sha_from_hex(&f.sha256).is_some())
}

/// Brings the row of the file `role` of entry `id` in line with what the
/// server's state names. Returns the files to remove.
///
/// The same file: only whether the server has it. A medium's file that lies
/// here and hashed to the server's (`Context::hashed`): held here, kept. Another
/// or a new one: not held here, wanted as this device wants such files
/// (points always, a medium's file if it fetches all); the old bytes of a
/// medium stay until the new ones arrive (moved to `media/<id>.<ext>` if the
/// new file has another extension `ext`, recorded in `renamed`), and without
/// them it names `media/<id>.<ext>`, where the file will lie. No file any
/// more: the row and the file go.
fn take_files(
    storage: &mut Storage,
    cx: &Context<'_>,
    id: Uuid,
    role: &str,
    files: &[FileRef],
    ext: Option<&str>,
    renamed: &mut Option<(String, String)>,
) -> Result<Vec<String>, StorageError> {
    let prev = storage.sync_file(id, role)?;
    let mut remove = Vec::new();
    match files.iter().find(|f| f.role == role) {
        Some(named) => {
            // Refused before: see `well_formed_files`.
            let Some(sha256) = sha_from_hex(&named.sha256) else {
                return Ok(remove);
            };
            let file = match role {
                ROLE_FILE => storage.sync_media(id)?.record.file,
                _ => None,
            };
            // The file here, hashed just before, is the server's: kept.
            let same_here = role == ROLE_FILE
                && cx.hashed.as_ref().is_some_and(|hashed| {
                    hashed.sha256 == sha256
                        && hashed.size == named.size
                        && file.as_deref() == Some(hashed.path.as_str())
                });
            match prev {
                Some(prev) if prev.sha256 == sha256 => {
                    if prev.at_server != named.present {
                        storage.put_sync_file(&SyncFile {
                            at_server: named.present,
                            ..prev
                        })?;
                    }
                }
                prev if same_here => {
                    storage.put_sync_file(&SyncFile {
                        at_server: named.present,
                        ..held_file(id, role, sha256, named.size, prev.as_ref())
                    })?;
                }
                prev => {
                    let wanted = u8::from(role == ROLE_POINTS || cx.fetch_all);
                    storage.put_sync_file(&SyncFile {
                        item: id,
                        role: role.to_owned(),
                        sha256,
                        size: named.size,
                        held: false,
                        at_server: named.present,
                        wanted: prev.map_or(wanted, |prev| prev.wanted.max(wanted)),
                        failed: false,
                    })?;
                    // A file that lies here stays, readable, until the new
                    // one arrives and takes its place (see `file_arrived`);
                    // otherwise the medium names where the new one will lie.
                    if role == ROLE_FILE && !lies_here(cx.data_dir, file.as_deref()) {
                        let name = media_name(id, ext);
                        storage.set_synced_media_file(id, Some(&name))?;
                    } else if role == ROLE_FILE
                        && let Some(old) = file
                        && ext.is_some()
                        && safe_ext(&old).as_deref() != ext
                    {
                        // The new one has another extension: the old bytes
                        // move to a name with it, so that the name tells the
                        // new file's extension until it arrives. Failing
                        // that, the old name stays.
                        let source = cx.data_dir.join(&old);
                        if let Ok(placeholder) = place(cx.data_dir, &source, id, ext) {
                            // Lasting before the row names it. After a crash
                            // before that, the state is taken again and the
                            // medium names `media/<id>.<ext>`, where the old
                            // bytes now lie, until the new file arrives.
                            let _ = sync_dir(&cx.data_dir.join(MEDIA_DIR));
                            *renamed = Some((old, placeholder.clone()));
                            storage.set_synced_media_file(id, Some(&placeholder))?;
                        }
                    }
                }
            }
        }
        None => {
            if prev.is_some() {
                storage.delete_sync_file(id, role)?;
            }
            if role == ROLE_FILE {
                let file = storage.sync_media(id)?.record.file;
                if file.is_some() {
                    storage.set_synced_media_file(id, None)?;
                    remove.extend(file);
                }
            }
        }
    }
    // Never a file outside the media folder, whatever a row says.
    remove.retain(|file| is_media_path(file));
    Ok(remove)
}
