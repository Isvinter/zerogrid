//! Flight recordings between the storage and the server, in Base only: the
//! entry of a recording with its IGC file (`Store::changed`), the server's
//! state written into its rows (`Store::take`), and a fetched IGC file that
//! becomes a recording (`Store::downloaded`).
//!
//! The id of a recording comes from its file, which never changes: an entry
//! is only made, deleted or made anew. A recording that is not here yet is
//! awaited (see [`Storage::await_recording`]); its row is made only once its
//! file arrived and reads as a flight, as an import makes it. Settling it
//! (its own flight or a question) follows after the round, see
//! [`settle_arrived`].
//!
//! Whoever reads or changes rows of recordings or their originals holds
//! `Shared::flight_files`, taken before the lock of the app.

use std::path::Path;

use core_storage::{
    Aborted, PutSynced, Scope, Storage, StorageError, SyncFile, SyncKind, SyncMark,
};
use core_sync::content::{LogbookData, RECORDING_FORMAT, RecordingData};
use core_sync::items::{FileRef, Item, KIND_RECORDING, ROLE_IGC, sha_from_hex};
use core_sync::store::{LocalItem, Took};
use uuid::Uuid;

use super::entry::{Context, Draft, Taken, atomically, held_file, not_taken};
use super::files::file_ref;
use super::flight::place_pending;
use super::store::MISSING_FILE;
use crate::AppError;
use crate::app::{Shared, now_ms};
use crate::flights::files::{self, MAX_IGC_BYTES};
use crate::flights::{create_flight, read_flight, recording_id, settled, without_recording};
use crate::media::not_held;
use crate::transfer::wire;

/// The reason of a problem of a server state that cannot be taken.
const INVALID: &str = "invalid";
/// The reason of a problem of a recording that is one of another account here.
const OTHER_OWNER: &str = "other_owner";

fn corrupt(e: serde_json::Error) -> StorageError {
    StorageError::Corrupt(e.to_string())
}

/// The entry of a changed recording as it goes to the server: what its row
/// says, its time from its mark, and its original as the file `igc`. A live
/// one whose original is not here as the file of its SHA (missing, changed or
/// cut short) and whose file the server's state does not name cannot be
/// sent: it gets a problem and is left out ([`StorageError::NotFound`]).
///
/// Hashes the original under the caller's locks; `AppStore` hashes it before
/// it takes the lock of the app and calls [`draft_hashed`].
pub(super) fn draft_recording(
    storage: &mut Storage,
    data_dir: &Path,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let sha256 = storage.sync_recording(id)?.sha256;
    let original = files::verified_size(data_dir, id, &sha256);
    draft_hashed(storage, id, mark, original)
}

/// Like [`draft_recording`]; `original` is the size of the original if it
/// hashed to the recording's SHA just before, else `None`.
pub(super) fn draft_hashed(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
    original: Option<u64>,
) -> Result<Draft, StorageError> {
    let row = storage.sync_recording(id)?;
    let mut item = Item {
        kind: KIND_RECORDING.into(),
        id,
        parent: None,
        updated_at_ms: mark.updated_at_ms,
        deleted: row.deleted,
        format: RECORDING_FORMAT,
        data: serde_json::Value::Null,
        files: Vec::new(),
    };
    if !row.deleted {
        let prev = storage.sync_file(id, ROLE_IGC)?;
        let file = match (original, prev) {
            (Some(size), prev) => {
                let held = held_file(id, ROLE_IGC, row.sha256, size, prev.as_ref());
                storage.put_sync_file(&held)?;
                file_ref(ROLE_IGC, &row.sha256, size)
            }
            // Not here as it was (any more), but named by the server's state.
            (None, Some(prev)) if prev.at_server || !prev.held => {
                file_ref(ROLE_IGC, &prev.sha256, prev.size)
            }
            (None, _) => {
                storage.set_sync_problem(id, mark.rev, MISSING_FILE)?;
                return Err(StorageError::NotFound(id));
            }
        };
        let data = RecordingData {
            file_name: row.file_name,
            device: row.device,
            first_ms: row.first_ms,
            last_ms: row.last_ms,
        };
        item.data = serde_json::to_value(data).map_err(corrupt)?;
        item.files.push(file);
    }
    Ok(Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    }))
}

/// The one file of a live server state, if it is one this device can take:
/// exactly one file, of the role `igc`, not larger than any IGC file, whose
/// content gives the entry's id.
fn igc_of(remote: &Item) -> Option<([u8; 32], &FileRef)> {
    let [named] = remote.files.as_slice() else {
        return None;
    };
    let sha256 = sha_from_hex(&named.sha256)?;
    let fits =
        named.role == ROLE_IGC && named.size <= MAX_IGC_BYTES && recording_id(&sha256) == remote.id;
    fits.then_some((sha256, named))
}

/// The row of an IGC file that is to be fetched: always.
fn wanted_igc(id: Uuid, sha256: [u8; 32], named: &FileRef, prev: Option<&SyncFile>) -> SyncFile {
    SyncFile {
        item: id,
        role: ROLE_IGC.to_owned(),
        sha256,
        size: named.size,
        held: false,
        at_server: named.present,
        wanted: prev.map_or(1, |prev| prev.wanted.max(1)),
        failed: false,
    }
}

/// Takes the server's state of a recording whose `rev` here is `seen`,
/// checked by the caller. Whoever calls this holds `Shared::flight_files`.
///
/// A live one that is not here is awaited: its file is fetched, and its row
/// made with it ([`recording_arrived`]). One that lives here is synchronised;
/// its file is held if its original lies here, else fetched. One deleted
/// here is made anew once its file arrived. A deletion deletes it here, and
/// its flight follows ([`without_recording`]); see [`take_deletion`].
pub(super) fn take_recording(
    storage: &mut Storage,
    cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let id = remote.id;
    if remote.deleted {
        return take_deletion(storage, cx, remote, mark);
    }
    let data = serde_json::from_value::<RecordingData>(remote.data.clone()).ok();
    let (Some(data), Some((sha256, named))) = (data, igc_of(remote)) else {
        return refused(storage, id, mark);
    };
    let Some(mark) = mark else {
        return atomically(storage, |storage| {
            match storage.await_recording(id, &data.file_name) {
                Ok(()) => {}
                // It cannot be this account's here; shown as a problem.
                Err(StorageError::OtherOwner) => {
                    storage.set_awaited_problem(id, OTHER_OWNER)?;
                    return Ok(Taken::only(Took::Skipped));
                }
                Err(e) => return Err(e),
            }
            let prev = storage.sync_file(id, ROLE_IGC)?;
            storage.put_sync_file(&wanted_igc(id, sha256, named, prev.as_ref()))?;
            Ok(Taken::only(Took::Done))
        });
    };
    let row = storage.sync_recording(id)?;
    // Another file under its id: it cannot be the same recording.
    if row.sha256 != sha256 {
        return not_taken(storage, SyncKind::Recording, id, Some(mark));
    }
    let here = !row.deleted && files::size(cx.data_dir, id) == Some(named.size);
    atomically(storage, |storage| {
        let prev = storage.sync_file(id, ROLE_IGC)?;
        let file = match here {
            true => SyncFile {
                at_server: named.present,
                ..held_file(id, ROLE_IGC, sha256, named.size, prev.as_ref())
            },
            // Missing here, or deleted here: made anew with it.
            false => wanted_igc(id, sha256, named, prev.as_ref()),
        };
        storage.put_sync_file(&file)?;
        storage.set_synced(SyncKind::Recording, id, mark.rev)?;
        Ok(Taken::only(Took::Done))
    })
}

/// A server state this version cannot take. One that is here stays as it
/// is (see [`not_taken`]); one that is not is shown as a problem, and
/// nothing of it is fetched.
fn refused(storage: &mut Storage, id: Uuid, mark: Option<SyncMark>) -> Result<Taken, StorageError> {
    if mark.is_some() {
        return not_taken(storage, SyncKind::Recording, id, mark);
    }
    storage.set_awaited_problem(id, INVALID)?;
    Ok(Taken::only(Took::Skipped))
}

/// The server deleted a recording. Not here: one awaited is not any more.
/// Live here: it is deleted, its original goes once no recording needs it
/// (also of another account), and its flight follows (see
/// [`without_recording`]); a flight left with nothing is deleted as by
/// `App::delete_track`. What happens to the flight is a local change of it.
fn take_deletion(
    storage: &mut Storage,
    cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let id = remote.id;
    let Some(mark) = mark else {
        storage.forget_awaited_recording(id)?;
        return Ok(Taken::only(Took::Skipped));
    };
    if mark.deleted {
        return atomically(storage, |storage| {
            // Not made anew any more.
            if storage
                .sync_file(id, ROLE_IGC)?
                .is_some_and(|file| !file.held)
            {
                storage.delete_sync_file(id, ROLE_IGC)?;
            }
            storage.set_synced(SyncKind::Recording, id, mark.rev)?;
            Ok(Taken::only(Took::Done))
        });
    }
    let flight = storage.sync_recording(id)?.flight;
    let data_dir = cx.data_dir;
    let now = now_ms();
    // Lasting: the files must not be gone if it comes back after a power failure.
    let deleted = settled(data_dir, storage, |storage| {
        let put = storage.put_server_recording_deleted(id, remote.updated_at_ms, mark.rev)?;
        if put == PutSynced::Changed {
            return Ok(None);
        }
        storage.delete_sync_file(id, ROLE_IGC)?;
        let Some(flight) = flight else {
            return Ok(Some(Vec::new()));
        };
        if without_recording(storage, data_dir, flight, id, now)? {
            return Ok(Some(Vec::new()));
        }
        let media = storage.list_media(flight)?;
        storage.delete_track(flight, now)?;
        storage.delete_transfer_sent_for(flight)?;
        // Their files are fetched again if the flight lives again.
        for medium in &media {
            not_held(storage, medium.id)?;
        }
        Ok(Some(media.into_iter().filter_map(|m| m.file).collect()))
    });
    let Some(remove) = deleted.map_err(storage_error)? else {
        return Ok(Taken::only(Took::Changed));
    };
    files::remove_unused(data_dir, storage, &[id]);
    Ok(Taken {
        took: Took::Done,
        remove,
        package: None,
    })
}

/// The storage's error behind an error of the app; others as damage.
pub(super) fn storage_error(error: AppError) -> StorageError {
    match error {
        AppError::Storage(e) => e,
        other => StorageError::Corrupt(other.to_string()),
    }
}

/// The checked file at `part` becomes a recording of the account, or the one it has again.
///
/// It is read and its takeoff detected without any lock, as an import does.
/// If it cannot be read, is too large or is not the file of its id, its row
/// fails (tried again after "Jetzt abgleichen", like a plan that cannot be
/// read) and nothing is stored. Otherwise its original is stored and the
/// recording made for the owner of the account, synchronised at once: it
/// waits to be settled, or gets its unconfirmed flight if no takeoff was
/// detected, as after an import. One that is here but lacked its original
/// gets it back. Returns whether a recording was made or completed; if the
/// entry changed meanwhile, nothing happens.
pub(super) fn recording_arrived(
    shared: &Shared,
    owner: Scope,
    row: &SyncFile,
    part: &Path,
) -> Result<bool, AppError> {
    let Scope::Owner(user) = owner else {
        return Ok(false);
    };
    let id = row.item;
    let data_dir = &shared.data_dir;
    let file_name = {
        let _files = shared.flight_files();
        let inner = shared.inner_as(Some(owner));
        match inner.storage.recording(id)? {
            Some(known) => Some(known.file_name),
            None => inner.storage.awaited_recording(id)?,
        }
    };
    let Some(file_name) = file_name else {
        return Ok(false);
    };
    // Without any lock: it may take long.
    let read = files::read(part).ok().and_then(|bytes| {
        let (new, recording) = read_flight(shared, &bytes, &file_name).ok()?;
        let fits = new.id == id && new.sha256 == row.sha256 && wire::sha256(&bytes) == row.sha256;
        fits.then_some((bytes, new, recording))
    });

    let _files = shared.flight_files();
    let mut inner = shared.inner_as(Some(owner));
    let storage = &mut inner.storage;
    if storage.account(user)?.is_none() {
        return Ok(false);
    }
    // Still the file the entry wants.
    let Some(wanted) = storage
        .sync_file(id, ROLE_IGC)?
        .filter(|now| now.sha256 == row.sha256 && !now.held)
    else {
        return Ok(false);
    };
    let Some((bytes, new, recording)) = read else {
        storage.put_sync_file(&SyncFile {
            failed: true,
            ..wanted
        })?;
        return Ok(false);
    };
    let held = SyncFile {
        held: true,
        failed: false,
        ..wanted
    };
    let known = storage.recording(id)?;
    match &known {
        // Its original was missing: back in place. Settled after the round.
        Some(known) if !known.deleted => {
            if files::load(data_dir, known).is_err() {
                files::store(data_dir, id, &bytes)?;
            }
            let placed = storage.transaction(|storage| {
                storage.put_sync_file(&held)?;
                // A flight that waited for its original to give it its track.
                place_in_pending(storage, data_dir, id)?;
                Ok::<_, AppError>(())
            });
            placed.map_err(|aborted| aborted.error)?;
            return Ok(true);
        }
        // Deleted here since its state was taken: not made anew.
        Some(_)
            if storage
                .sync_mark(SyncKind::Recording, id)?
                .is_some_and(|mark| mark.rev > mark.synced_rev) =>
        {
            storage.delete_sync_file(id, ROLE_IGC)?;
            return Ok(false);
        }
        Some(_) | None => {}
    }
    let recreate = known.is_some();
    let is_new_file = !files::exists(data_dir, id);
    files::store(data_dir, id, &bytes)?;
    let now = now_ms();
    let store = |storage: &mut Storage| {
        if recreate {
            storage.clear_apart(id, now)?;
            storage.update_recording(&new, now)?;
        } else {
            storage.add_recording(&new)?;
        }
        // Named by a flight of the server: placed there, without a question.
        let placed = place_in_pending(storage, data_dir, id)?;
        if !placed && !new.waiting {
            create_flight(storage, &new, &recording, false, now)?;
        }
        // What the server has: no change of it.
        let mark = storage.sync_mark(SyncKind::Recording, id)?;
        let mark = mark.ok_or(StorageError::NotFound(id))?;
        storage.set_synced(SyncKind::Recording, id, mark.rev)?;
        storage.put_sync_file(&held)?;
        storage.forget_awaited_recording(id)?;
        if !files::exists(data_dir, id) {
            return Err(AppError::FlightFile(format!("{id} is gone")));
        }
        Ok(())
    };
    let stored = storage.lasting(|storage| Ok::<_, AppError>(storage.transaction(store)));
    let stored = match stored {
        Ok(stored) => stored,
        Err(error) => Err(Aborted {
            error,
            rolled_back: true,
        }),
    };
    match stored {
        Ok(()) => Ok(true),
        Err(aborted) => {
            if is_new_file && aborted.rolled_back {
                files::remove_unused(data_dir, storage, &[id]);
            }
            match aborted.error {
                // Another account's here: shown as a problem, nothing changes.
                AppError::Storage(StorageError::OtherOwner) => {
                    storage.set_awaited_problem(id, OTHER_OWNER)?;
                    Ok(false)
                }
                error => Err(error),
            }
        }
    }
}

/// Places the recording `id` in each flight whose waiting server state
/// names it (see [`place_pending`]). Returns whether there was one.
fn place_in_pending(storage: &mut Storage, data_dir: &Path, id: Uuid) -> Result<bool, AppError> {
    let mut placed = false;
    for flight in storage.flights_pending()? {
        let pending = storage.sync_flight(flight)?.pending;
        let names = pending
            .as_deref()
            .and_then(|json| serde_json::from_str::<LogbookData>(json).ok())
            .is_some_and(|data| data.recordings.iter().any(|r| r.id == id));
        if names {
            place_pending(storage, data_dir, flight)?;
            placed = true;
        }
    }
    Ok(placed)
}

/// Settles the recordings `arrived` in a round of `user`, as after an import:
/// a flight of its own or a question; also, if `taken` (the round took
/// flights, whose recordings may wait again or whose answers changed), those
/// that wait. What comes of it is a local change, and a round follows soon.
/// Returns the flights the arrived ones are in or asked about, for the
/// listener; what goes wrong is only reported, and settled again when the
/// app is opened.
pub(super) fn settle_arrived(
    shared: &Shared,
    user: Uuid,
    arrived: &[Uuid],
    taken: bool,
) -> Vec<Uuid> {
    if arrived.is_empty() && !taken {
        return Vec::new();
    }
    let settled_now = {
        let _files = shared.flight_files();
        let mut inner = shared.inner_as(Some(Scope::Owner(user)));
        let storage = &mut inner.storage;
        let waits = |storage: &Storage| {
            let recordings = storage.readable_recordings()?;
            Ok::<_, AppError>(recordings.iter().any(|row| row.waiting))
        };
        match arrived.is_empty() {
            // Only taken flights: nothing to do unless a recording waits.
            true => waits(storage).map(|waits| waits.then(Vec::new)),
            false => Ok(Some(Vec::new())),
        }
        .and_then(|settle| {
            let Some(mut flights) = settle else {
                return Ok(None);
            };
            settled(&shared.data_dir, storage, |_| Ok(()))?;
            for id in arrived {
                let row = storage.recording(*id)?;
                flights.extend(row.and_then(|row| row.flight.or(row.asked)));
            }
            Ok(Some(flights))
        })
    };
    match settled_now {
        Ok(None) => Vec::new(),
        Ok(Some(flights)) => {
            shared.changed_locally();
            flights
        }
        Err(e) => {
            let message = format!("could not check the waiting flights: {e}");
            shared.listener.on_error(&message);
            Vec::new()
        }
    }
}
