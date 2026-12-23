//! What messages carry along: pictures, places, saved routes, tours, and the
//! begin or end of a live position (see `live/mod.rs`). How
//! they are sent, how a conversation shows them, and their files. The rounds
//! carry them (`sync/message.rs`); where the files lie and when they go says
//! `sync/message_files.rs`.
//!
//! A message holds a copy of what it was sent with: the original may change
//! or go, here as at the recipient, and neither touches the other.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use core_storage::{
    MediaRecord, MessageFile, MessageRow, NewMessage, NewPart, PartRow, Presence, Scope, Storage,
    StorageError, SyncFile, SyncTrack, TrackState,
};
use core_sync::chat::{chat_id, message_text_ok, taken_id};
use core_sync::content::{
    ATTACHMENT_ADDRESS_MAX, ATTACHMENT_NAME_MAX, Attachment, CallOutcome, MediaData, SectionData,
    TrackValues,
};
use core_sync::items::{ROLE_FILE, ROLE_PLAN, ROLE_POINTS};
use core_sync::store::MAX_FILE_BYTES;
use core_sync::wire::AppKind;
use core_track::{Activity, TrackStats};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, now_ms};
use crate::live::{LONGEST_MS, SILENT_LIMIT_MS};
use crate::media::{fits, is_media_path};
use crate::messages::{owner, recipient};
use crate::sync::message_files::{self, Staged, message_of};
use crate::sync::{media_data, points_not_here, route_plan_file, safe_ext, track_points};
use crate::takeover::{medium_id, parts_to_come, read_part};

/// "1" if pictures are sent as they are, see [`App::full_pictures`].
const FULL_PICTURES_KEY: &str = "chat.full_pictures";

/// A place to send.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacePoint {
    pub lat: f64,
    pub lon: f64,
    pub name: String,
    pub address: Option<String>,
}

/// A tour on its way to a contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SentTour {
    /// The message.
    pub id: Uuid,
    /// How many photos and notes could not go along: their file is nowhere
    /// to be had, or too large.
    pub left_out: u32,
}

/// Where the file of an attachment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentFile {
    Here,
    /// Not at the server yet.
    Waiting,
    /// Will come by itself.
    Loading,
    /// At the server; fetched when asked.
    NotFetched,
    /// It could not be fetched; or, of an own message, not be sent.
    Failed,
}

/// What a message carries, as the conversation shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AttachmentView {
    Image {
        width: u32,
        height: u32,
        file: AttachmentFile,
    },
    Point {
        lat: f64,
        lon: f64,
        name: String,
        address: Option<String>,
    },
    Route {
        name: String,
        profile: String,
        distance_m: f64,
        ascent_m: Option<f64>,
        file: AttachmentFile,
        /// The own route made from it, if it lives here.
        taken: Option<Uuid>,
    },
    Tour {
        name: Option<String>,
        activity: Activity,
        started_at_ms: Option<i64>,
        stats: Option<TrackStats>,
        /// Photos and notes known here so far.
        photos: u32,
        notes: u32,
        /// How many photos and notes were sent.
        parts: u32,
        /// How many of them are here with their file.
        parts_here: u32,
        file: AttachmentFile,
        /// The own tour made from it, if it lives here.
        taken: Option<Uuid>,
        /// What taking over again would still lack: photos and notes sent
        /// that the own tour does not have, those the user deleted from it
        /// not counted. 0 while there is no own tour.
        missing: u32,
        /// How many of those could be added now. 0 while there is no own tour.
        can_add: u32,
    },
    /// The sender began to send the own live position, or no longer does.
    Live {
        begins: bool,
        /// When it ends by itself, by the clock of this device; `None` until
        /// it is stopped, and for an end.
        until_ms: Option<i64>,
        /// Whether the live position that begins here goes on, as far as the
        /// messages of the conversation say, see [`running_lives`].
        running: bool,
    },
    /// A voice call that is over.
    Call {
        outcome: CallOutcome,
        duration_s: Option<u32>,
    },
    /// Of a newer version.
    Unknown,
}

/// A file that goes with a message or a part.
struct OutFile {
    role: &'static str,
    sha256: [u8; 32],
    size: u64,
    /// `None` where the server has the file, or gets it from another device.
    staged: Option<Staged>,
    at_server: bool,
}

/// What is sent, its files on their way in.
struct Outgoing {
    attachment: Attachment,
    file: Option<OutFile>,
    parts: Vec<(MediaData, Option<OutFile>)>,
}

/// A medium of a tour to send, read under the lock.
struct OutMedium {
    record: MediaRecord,
    synced: Option<SyncFile>,
}

/// What became of the file of a medium.
enum Found {
    /// It goes, if it has one.
    Goes(Option<OutFile>),
    LeftOut,
}

pub(crate) fn file_error(e: io::Error) -> AppError {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            AppError::MediaNoSpace(e.to_string())
        }
        _ => AppError::MediaFile(e.to_string()),
    }
}

pub(crate) fn to_json(value: &impl Serialize) -> Result<String, AppError> {
    serde_json::to_string(value).map_err(|e| StorageError::Corrupt(e.to_string()).into())
}

/// At most `max` characters of `text`, as the server takes them.
fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

/// The text of a message with an attachment as it is stored.
fn checked_text(text: &str) -> Result<&str, AppError> {
    let text = text.trim();
    match message_text_ok(text, true) {
        true => Ok(text),
        false => Err(AppError::MessageText),
    }
}

impl App {
    /// Whether this device sends pictures as they are instead of made
    /// smaller, whoever is signed in; off unless set.
    pub fn full_pictures(&self) -> Result<bool, AppError> {
        let value = self.shared.inner().storage.setting(FULL_PICTURES_KEY)?;
        Ok(value.is_some_and(|value| value == "1"))
    }

    pub fn set_full_pictures(&self, on: bool) -> Result<(), AppError> {
        let value = if on { "1" } else { "0" };
        let storage = &mut self.shared.inner().storage;
        Ok(storage.set_setting(FULL_PICTURES_KEY, value, now_ms())?)
    }

    /// Sends the prepared picture `file` of `width` × `height` to `peer`
    /// with `text`, which may be empty; a copy of it is kept, so `file` may go
    /// afterwards. [`AppError::AttachmentTooLarge`] above what a server
    /// takes. Like all that send here: the checks of [`App::send_message`],
    /// nothing is stored on an error, and a round is asked for at once.
    pub fn send_picture(
        &self,
        peer: Uuid,
        file: &Path,
        width: u32,
        height: u32,
        text: &str,
    ) -> Result<Uuid, AppError> {
        let text = checked_text(text)?;
        let me = recipient(&self.shared.inner().storage, peer)?;
        if std::fs::metadata(file).map_err(file_error)?.len() > MAX_FILE_BYTES {
            return Err(AppError::AttachmentTooLarge);
        }
        let staged = Staged::copy(&self.shared.data_dir, me, file).map_err(file_error)?;
        let (sha256, size) = staged.hash().map_err(file_error)?;
        if size > MAX_FILE_BYTES {
            return Err(AppError::AttachmentTooLarge);
        }
        let ext = file.to_str().and_then(safe_ext);
        let attachment = Attachment::Image {
            width,
            height,
            ext: ext.unwrap_or_else(|| "jpg".into()),
        };
        let out = Outgoing {
            attachment,
            file: Some(OutFile {
                role: ROLE_FILE,
                sha256,
                size,
                staged: Some(staged),
                at_server: false,
            }),
            parts: Vec::new(),
        };
        self.send(me, peer, text, out)
    }

    /// Sends a place to `peer`, see [`App::send_picture`]. Name and address
    /// are cut to what a server takes.
    pub fn send_point(&self, peer: Uuid, point: &PlacePoint, text: &str) -> Result<Uuid, AppError> {
        let text = checked_text(text)?;
        let me = recipient(&self.shared.inner().storage, peer)?;
        let address = point.address.as_deref();
        let out = Outgoing {
            attachment: Attachment::Point {
                lat: point.lat,
                lon: point.lon,
                name: cut(&point.name, ATTACHMENT_NAME_MAX),
                address: address.map(|address| cut(address, ATTACHMENT_ADDRESS_MAX)),
            },
            file: None,
            parts: Vec::new(),
        };
        self.send(me, peer, text, out)
    }

    /// Sends the saved route `route` with its plan to `peer`, see
    /// [`App::send_picture`]. [`AppError::AttachmentNotHere`] while its plan
    /// is not on this device.
    pub fn send_route(&self, peer: Uuid, route: Uuid, text: &str) -> Result<Uuid, AppError> {
        let text = checked_text(text)?;
        let (me, route, plan) = {
            let inner = self.shared.inner();
            let me = recipient(&inner.storage, peer)?;
            let found = inner.storage.sync_route(route)?;
            if found.deleted {
                return Err(StorageError::NotFound(route).into());
            }
            let plan = route_plan_file(&inner.storage, route)?;
            (me, found, plan.ok_or(AppError::AttachmentNotHere)?)
        };
        let out = Outgoing {
            attachment: Attachment::Route {
                name: cut(&route.name, ATTACHMENT_NAME_MAX),
                profile: route.profile,
                distance_m: route.distance_m,
                ascent_m: route.ascent_m,
            },
            file: Some(self.bytes_file(me, ROLE_PLAN, &plan)?),
            parts: Vec::new(),
        };
        self.send(me, peer, text, out)
    }

    /// Sends the tour `track` to `peer`, `with_media` with its photos and
    /// notes, see [`App::send_picture`]. Only a finished tour, no flight.
    /// [`AppError::AttachmentNotHere`] while its points are not on this
    /// device. A photo whose file is not here goes all the same if the
    /// server has it or gets it from another device of the account.
    pub fn send_tour(
        &self,
        peer: Uuid,
        track: Uuid,
        with_media: bool,
        text: &str,
    ) -> Result<SentTour, AppError> {
        let text = checked_text(text)?;
        let (me, tour, started_at_ms, points, media) = {
            let inner = self.shared.inner();
            let storage = &inner.storage;
            let me = recipient(storage, peer)?;
            let record = storage.track(track)?;
            if record.activity == Activity::Flight {
                return Err(AppError::FlightActivity);
            }
            if record.state != TrackState::Finished {
                return Err(AppError::RecordingActive);
            }
            if points_not_here(storage, track)? {
                return Err(AppError::AttachmentNotHere);
            }
            let mut media = Vec::new();
            if with_media {
                for record in storage.list_media(track)? {
                    let synced = storage.sync_file(record.id, ROLE_FILE)?;
                    media.push(OutMedium { record, synced });
                }
            }
            let tour = storage.sync_track(track)?;
            let points = track_points(storage, track)?;
            (me, tour, record.started_at_ms, points, media)
        };
        // Without the lock: photos are hashed.
        let file = self.bytes_file(me, ROLE_POINTS, &points)?;
        let mut parts = Vec::new();
        let mut left_out = 0;
        for medium in media {
            match self.medium_file(me, &medium)? {
                Found::Goes(file) => {
                    let section = medium.record.segment_id;
                    parts.push((media_data(&medium.record, section), file));
                }
                Found::LeftOut => left_out += 1,
            }
        }
        let count = u32::try_from(parts.len())
            .map_err(|_| StorageError::Invalid("too many photos and notes".into()))?;
        let out = Outgoing {
            attachment: tour_attachment(tour, started_at_ms, count),
            file: Some(file),
            parts,
        };
        let id = self.send(me, peer, text, out)?;
        Ok(SentTour { id, left_out })
    }

    fn bytes_file(&self, me: Uuid, role: &'static str, bytes: &[u8]) -> Result<OutFile, AppError> {
        let staged = message_files::stage_bytes(&self.shared.data_dir, me, bytes);
        let (staged, sha256, size) = staged.map_err(file_error)?;
        Ok(OutFile {
            role,
            sha256,
            size,
            staged: Some(staged),
            at_server: false,
        })
    }

    /// The file of a medium to send. One that lies here is hashed and linked;
    /// one that does not is named as its row does, if the server has it or
    /// gets it from the device that does.
    fn medium_file(&self, me: Uuid, medium: &OutMedium) -> Result<Found, AppError> {
        let Some(path) = &medium.record.file else {
            return Ok(Found::Goes(None));
        };
        let synced = medium.synced.as_ref();
        // What lies here while its row says it is not held is an older file.
        if synced.is_none_or(|row| row.held) && is_media_path(path) {
            let source = self.shared.data_dir.join(path);
            match self.linked_file(me, &source, synced) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                found => return found.map_err(file_error),
            }
        }
        // Held by its row, but gone from this disk: only the server has it, if at all.
        let named = synced.filter(|row| (row.at_server || !row.held) && row.size <= MAX_FILE_BYTES);
        Ok(match named {
            Some(row) => Found::Goes(Some(OutFile {
                role: ROLE_FILE,
                sha256: row.sha256,
                size: row.size,
                staged: None,
                at_server: row.at_server,
            })),
            None => Found::LeftOut,
        })
    }

    fn linked_file(&self, me: Uuid, source: &Path, synced: Option<&SyncFile>) -> io::Result<Found> {
        if std::fs::metadata(source)?.len() > MAX_FILE_BYTES {
            return Ok(Found::LeftOut);
        }
        let staged = Staged::link(&self.shared.data_dir, me, source)?;
        let (sha256, size) = staged.hash()?;
        Ok(Found::Goes(Some(OutFile {
            role: ROLE_FILE,
            sha256,
            size,
            staged: Some(staged),
            at_server: synced.is_some_and(|row| row.sha256 == sha256 && row.at_server),
        })))
    }

    /// Stores the message with its parts and files for the account `me`, all
    /// or nothing, and asks for a round.
    fn send(&self, me: Uuid, peer: Uuid, text: &str, out: Outgoing) -> Result<Uuid, AppError> {
        if !out.attachment.valid() {
            return Err(StorageError::Invalid("an attachment out of range".into()).into());
        }
        let id = Uuid::now_v7();
        let data_dir = &self.shared.data_dir;
        let message = NewMessage {
            id,
            chat: chat_id(me, peer),
            peer,
            sent_at_ms: now_ms(),
            text: text.to_owned(),
            attachment_json: Some(to_json(&out.attachment)?),
        };
        {
            let mut inner = self.shared.inner();
            // Signed out, or the contact gone, while the files were read.
            if recipient(&inner.storage, peer)? != me {
                return Err(AppError::NotSignedIn);
            }
            let fetch_all = inner.account_state.kind() == AppKind::Base;
            let row = |item: Uuid, file: &OutFile, large: bool| MessageFile {
                item,
                role: file.role.to_owned(),
                sha256: file.sha256,
                size: file.size,
                held: file.staged.is_some(),
                at_server: file.at_server,
                wanted: message_files::wanted(file.role, fetch_all),
                failed: false,
                large,
            };
            let files: Vec<MessageFile> = out.file.iter().map(|f| row(id, f, false)).collect();
            let mut parts = Vec::with_capacity(out.parts.len());
            for (data, file) in &out.parts {
                let id = Uuid::now_v7();
                parts.push(NewPart {
                    id,
                    data_json: to_json(data)?,
                    file: file.as_ref().map(|file| row(id, file, true)),
                });
            }
            let of_parts = out.parts.iter().filter_map(|(_, file)| file.as_ref());
            let placed = out.file.iter().chain(of_parts).try_for_each(|file| {
                let staged = file.staged.as_ref();
                staged.map_or(Ok(()), |staged| staged.place(&file.sha256))
            });
            let stored = placed.map_err(file_error).and_then(|()| {
                let stored = inner.storage.add_message_with(&message, &files, &parts);
                stored.map_err(AppError::from)
            });
            if let Err(e) = stored {
                message_files::remove_unnamed(&inner.storage, data_dir, me);
                return Err(e);
            }
        }
        if out.file.is_some() {
            message_files::last(data_dir, me);
        }
        self.shared.message_waiting();
        Ok(id)
    }

    /// The file of a picture in a message, or of a photo or voice note of a
    /// tour in one (`id` is the part), of the open account; `None` unless it
    /// is here.
    pub fn message_file(&self, id: Uuid) -> Option<PathBuf> {
        let path = {
            let inner = self.shared.inner();
            let me = owner(&inner.storage)?;
            if message_of(&inner.storage, id).ok()?.deleted {
                return None;
            }
            let file = inner.storage.message_file(id, ROLE_FILE).ok()??;
            let held = file.held.then_some(file.sha256)?;
            message_files::path(&self.shared.data_dir, me, &held)
        };
        path.is_file().then_some(path)
    }

    /// Wants the files of a message and of its parts, `force` also over
    /// mobile data, and tries those that failed again, or are gone from the
    /// disk; a round to fetch them is asked for.
    pub fn fetch_message_files(&self, id: Uuid, force: bool) -> Result<(), AppError> {
        {
            let mut inner = self.shared.inner();
            if inner.storage.sync_message(id)?.deleted {
                return Err(StorageError::NotFound(id).into());
            }
            let level = if force { 2 } else { 1 };
            let Some(me) = owner(&inner.storage) else {
                return Err(AppError::NotSignedIn);
            };
            // Gone from the disk although a row says it is here.
            let gone = |file: &MessageFile| {
                let path = message_files::path(&self.shared.data_dir, me, &file.sha256);
                file.at_server && !path.is_file()
            };
            let files = inner.storage.message_files_of(id)?;
            for file in files.into_iter().filter(|file| !file.held || gone(file)) {
                inner.storage.put_message_file(&MessageFile {
                    held: false,
                    wanted: file.wanted.max(level),
                    failed: false,
                    ..file
                })?;
            }
        }
        self.shared.sync.ask_now();
        Ok(())
    }
}

/// The tour as it travels.
fn tour_attachment(tour: SyncTrack, started_at_ms: Option<i64>, parts: u32) -> Attachment {
    let sections = tour.sections.into_iter();
    Attachment::Tour {
        name: tour.name.map(|name| cut(&name, ATTACHMENT_NAME_MAX)),
        activity: tour.activity,
        started_at_ms,
        ended_at_ms: tour.ended_at_ms,
        stats: tour.stats,
        sections: sections
            .map(|(id, activity, reason)| SectionData {
                id,
                activity,
                reason,
            })
            .collect(),
        values: tour.values.as_deref().and_then(TrackValues::from_json),
        parts,
    }
}

/// The type of a stored attachment; `unknown` for one of a newer version.
pub(crate) fn kind_of(attachment_json: &str) -> String {
    let attachment = serde_json::from_str::<Attachment>(attachment_json);
    let kind = attachment.as_ref().map_or("unknown", Attachment::kind);
    kind.to_owned()
}

/// What the list of conversations calls a stored attachment: its type, but
/// `live_end` for the message that a live position is over and `call_missed`
/// for a call the one called missed.
pub(crate) fn preview_of(attachment_json: &str) -> String {
    match serde_json::from_str::<Attachment>(attachment_json) {
        Ok(Attachment::Live { begins: false, .. }) => "live_end".to_owned(),
        Ok(Attachment::Call { outcome, .. }) if outcome.missed() => "call_missed".to_owned(),
        _ => kind_of(attachment_json),
    }
}

/// `on_disk`: the contents in the folder of the account. A row may name a
/// file that is gone from there: it is fetched when asked, and one that
/// never reached the server can no longer be sent.
pub(crate) fn state_of(file: Option<&MessageFile>, on_disk: &HashSet<[u8; 32]>) -> AttachmentFile {
    match file {
        Some(file) if file.failed => AttachmentFile::Failed,
        Some(file) if file.held => match on_disk.contains(&file.sha256) {
            true => AttachmentFile::Here,
            false if file.at_server => AttachmentFile::NotFetched,
            false => AttachmentFile::Failed,
        },
        Some(file) if file.at_server => match file.wanted {
            0 => AttachmentFile::NotFetched,
            _ => AttachmentFile::Loading,
        },
        _ => AttachmentFile::Waiting,
    }
}

/// How many unknown ids [`own_copy`] looks past.
const LOOK_AHEAD: u32 = 8;

/// The id the account `me` has or would have what `message` carries under,
/// and whether it lives here: the copy that lives here, else the first id
/// after the last one known here as deleted that no message or part has. The
/// server keeps an id for one entry only, and a sender can work these ids
/// out: a copy under the id of a message would never get there. A copy deleted on another
/// device before this one ever had it is not known here, so some unknown ids
/// are looked past for one that is.
pub(crate) fn own_copy(
    storage: &Storage,
    me: Uuid,
    message: Uuid,
    presence: impl Fn(&Storage, Uuid) -> Result<Presence, StorageError>,
) -> Result<(Uuid, bool), StorageError> {
    let id = |attempt| taken_id(me, message, message, attempt);
    let (mut free, mut attempt) = (0, 0);
    while attempt < free + LOOK_AHEAD {
        match presence(storage, id(attempt))? {
            Presence::Live => return Ok((id(attempt), true)),
            Presence::Absent if attempt == free && is_of_message(storage, id(attempt))? => {
                free = attempt + 1;
            }
            Presence::Absent => {}
            Presence::Deleted => free = attempt + 1,
        }
        attempt += 1;
    }
    Ok((id(free), false))
}

/// Whether a message here, also a deleted one, or a part has this id.
fn is_of_message(storage: &Storage, id: Uuid) -> Result<bool, StorageError> {
    match message_files::message_of(storage, id) {
        Ok(_) => Ok(true),
        Err(StorageError::NotFound(_)) => Ok(false),
        Err(e) => Err(e),
    }
}

/// The own entry made from what `message` of another carries, if it lives here.
fn taken(
    storage: &Storage,
    message: &MessageRow,
    presence: impl Fn(&Storage, Uuid) -> Result<Presence, StorageError>,
) -> Result<Option<Uuid>, StorageError> {
    let Scope::Owner(me) = storage.scope() else {
        return Ok(None);
    };
    if message.sender == me {
        return Ok(None);
    }
    let (id, live) = own_copy(storage, me, message.id, presence)?;
    Ok(live.then_some(id))
}

/// The messages among `rows`, in the order of the conversation, whose live
/// position still runs at `now_ms`: the last one each sender began there,
/// unless the sender ended it or its time is over. Without an end it is over
/// when the server gives up one it never hears of again.
pub(crate) fn running_lives(rows: &[(MessageRow, Option<Carried>)], now_ms: i64) -> HashSet<Uuid> {
    let mut begun = HashMap::new();
    let mut ended = HashSet::new();
    for (row, carried) in rows {
        let attachment = carried.as_ref().and_then(|c| c.attachment.as_ref());
        let Some(Attachment::Live {
            share,
            begins,
            until_ms,
        }) = attachment
        else {
            continue;
        };
        if *begins {
            let until = until_ms.unwrap_or_else(|| {
                let began_ms = carried.as_ref().map_or(row.sent_at_ms, |c| c.began_ms);
                began_ms.saturating_add(SILENT_LIMIT_MS)
            });
            begun.insert(row.sender, (row.id, *share, until));
        } else {
            ended.insert((row.sender, *share));
        }
    }
    begun
        .into_iter()
        .filter(|(sender, (_, share, until))| {
            *until > now_ms && !ended.contains(&(*sender, *share))
        })
        .map(|(_, (message, ..))| message)
        .collect()
}

/// When the live position that `row` begins began and ends, by the clock of
/// this device. The sender's may be wrong, so of a message of another (not
/// `own`) only how long it lasts counts, from when the server took it.
fn live_times(row: &MessageRow, own: bool, until_ms: Option<i64>) -> (i64, Option<i64>) {
    let Some(server_at_ms) = row.server_at_ms.filter(|_| !own) else {
        return (row.sent_at_ms, until_ms);
    };
    let until_ms = until_ms.map(|until| {
        let lasts = until.saturating_sub(row.sent_at_ms).clamp(0, LONGEST_MS);
        server_at_ms.saturating_add(lasts)
    });
    (server_at_ms, until_ms)
}

/// How far back the messages are looked through for a live position that still
/// runs, by when the server took them: longer than any can last, with room for
/// clocks that differ.
const LIVE_LOOK_BACK_MS: i64 = LONGEST_MS + SILENT_LIMIT_MS;

/// Whether the live position of anybody else still runs at `now_ms`, as
/// their messages to the scope's owner say it ([`running_lives`]).
pub(crate) fn others_share(storage: &Storage, now_ms: i64) -> Result<bool, StorageError> {
    let rows = storage.live_messages(now_ms.saturating_sub(LIVE_LOOK_BACK_MS))?;
    let rows = rows.into_iter().map(|row| {
        let carried = Carried::read(storage, &row)?;
        Ok((row, carried))
    });
    let rows = rows.collect::<Result<Vec<_>, StorageError>>()?;
    Ok(!running_lives(&rows, now_ms).is_empty())
}

/// What a message carries, as its rows say it: read under the lock of the
/// app, shown ([`Carried::view`]) without it.
pub(crate) struct Carried {
    /// `None` for one of a newer version. The end of a live position is by
    /// the clock of this device, see [`live_times`].
    attachment: Option<Attachment>,
    /// Of a live position: when it began, by the same clock.
    began_ms: i64,
    message: Uuid,
    files: Vec<MessageFile>,
    parts: Vec<PartRow>,
    taken: Option<Uuid>,
    /// Of a tour taken over: the parts whose photo or note the own tour
    /// does not know, neither as there nor as deleted.
    unknown: Vec<Uuid>,
    /// Of an own message: how many of its files the server lacks.
    waiting: u32,
}

impl Carried {
    /// `None` for a message of text alone.
    pub(crate) fn read(
        storage: &Storage,
        message: &MessageRow,
    ) -> Result<Option<Carried>, StorageError> {
        let Some(json) = message.attachment_json.as_deref() else {
            return Ok(None);
        };
        let mut carried = Carried {
            attachment: serde_json::from_str(json).ok(),
            began_ms: message.sent_at_ms,
            message: message.id,
            files: Vec::new(),
            parts: Vec::new(),
            taken: None,
            unknown: Vec::new(),
            waiting: 0,
        };
        let own = owner(storage) == Some(message.sender);
        if let Some(Attachment::Live { until_ms, .. }) = &mut carried.attachment {
            (carried.began_ms, *until_ms) = live_times(message, own, *until_ms);
        }
        let Some(attachment) = &carried.attachment else {
            return Ok(Some(carried));
        };
        if attachment.role().is_some() {
            carried.files = storage.message_files_of(message.id)?;
            if own {
                let waiting = carried.files.iter().filter(|file| !file.at_server);
                carried.waiting = u32::try_from(waiting.count()).unwrap_or(u32::MAX);
            }
        }
        match attachment {
            Attachment::Route { .. } => {
                carried.taken = taken(storage, message, Storage::route_presence)?;
            }
            Attachment::Tour { .. } => {
                carried.parts = storage.message_parts(message.id)?;
                carried.taken = taken(storage, message, Storage::track_presence)?;
                if let (Some(track), Some(me)) = (carried.taken, owner(storage)) {
                    for part in &carried.parts {
                        if !storage.media_known(medium_id(me, track, part))? {
                            carried.unknown.push(part.id);
                        }
                    }
                }
            }
            Attachment::Image { .. }
            | Attachment::Point { .. }
            | Attachment::Live { .. }
            | Attachment::Call { .. } => {}
        }
        Ok(Some(carried))
    }

    /// How many files of this message the server still lacks; only an own
    /// message has any.
    pub(crate) fn files_waiting(&self) -> u32 {
        self.waiting
    }

    /// As the conversation shows it; `on_disk` as for [`state_of`], `running`
    /// whether it is one of [`running_lives`].
    pub(crate) fn view(self, on_disk: &HashSet<[u8; 32]>, running: bool) -> AttachmentView {
        let files: HashMap<Uuid, &MessageFile> =
            self.files.iter().map(|file| (file.item, file)).collect();
        let file = state_of(files.get(&self.message).copied(), on_disk);
        match self.attachment {
            None => AttachmentView::Unknown,
            Some(Attachment::Live {
                begins, until_ms, ..
            }) => AttachmentView::Live {
                begins,
                until_ms,
                running,
            },
            Some(Attachment::Call {
                outcome,
                duration_s,
                ..
            }) => AttachmentView::Call {
                outcome,
                duration_s,
            },
            Some(Attachment::Image { width, height, .. }) => AttachmentView::Image {
                width,
                height,
                file,
            },
            Some(Attachment::Point {
                lat,
                lon,
                name,
                address,
            }) => AttachmentView::Point {
                lat,
                lon,
                name,
                address,
            },
            Some(Attachment::Route {
                name,
                profile,
                distance_m,
                ascent_m,
            }) => AttachmentView::Route {
                name,
                profile,
                distance_m,
                ascent_m,
                file,
                taken: self.taken,
            },
            Some(Attachment::Tour {
                name,
                activity,
                started_at_ms,
                stats,
                parts,
                ..
            }) => {
                // What `take_over` would add or report missing, as it decides.
                let unknown = |part: &&PartRow| self.unknown.contains(&part.id);
                let addable = |part: &PartRow| {
                    let here = |file: &MessageFile| file.held && on_disk.contains(&file.sha256);
                    let file = files.get(&part.id);
                    let Some(sent) = read_part(part) else {
                        return false;
                    };
                    let text = sent.data.text.as_deref();
                    fits(sent.kind, sent.source, file.is_some(), text)
                        && file.is_none_or(|f| here(f))
                };
                let can_add = self.parts.iter().filter(unknown).filter(|p| addable(p));
                let can_add = u32::try_from(can_add.count()).unwrap_or(u32::MAX);
                let unknown_parts = u32::try_from(self.unknown.len()).unwrap_or(u32::MAX);
                let known = self.parts.len();
                let missing = unknown_parts.saturating_add(parts_to_come(parts, known));
                let (mut photos, mut notes, mut parts_here) = (0, 0, 0);
                for part in &self.parts {
                    match serde_json::from_str::<MediaData>(&part.data_json) {
                        Ok(data) if data.kind == "photo" => photos += 1,
                        _ => notes += 1,
                    }
                    let here = files
                        .get(&part.id)
                        .is_none_or(|file| state_of(Some(file), on_disk) == AttachmentFile::Here);
                    parts_here += u32::from(here);
                }
                AttachmentView::Tour {
                    name,
                    activity,
                    started_at_ms,
                    stats,
                    photos,
                    notes,
                    parts,
                    parts_here,
                    file,
                    taken: self.taken,
                    missing: self.taken.map_or(0, |_| missing),
                    can_add,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 100 * 3_600_000;

    /// A message of `sender` with the live position `share`.
    fn live(
        sender: u128,
        share: u128,
        begins: bool,
        sent_at_ms: i64,
        until_ms: Option<i64>,
    ) -> (MessageRow, Option<Carried>) {
        let attachment = Attachment::Live {
            share: Uuid::from_u128(share),
            begins,
            until_ms,
        };
        let row = MessageRow {
            id: Uuid::now_v7(),
            chat: Uuid::from_u128(9),
            sender: Uuid::from_u128(sender),
            peer: None,
            sent_at_ms,
            server_at_ms: Some(sent_at_ms),
            text: String::new(),
            attachment_json: Some(to_json(&attachment).unwrap()),
            problem: None,
            part_problem: None,
        };
        let carried = Carried {
            attachment: Some(attachment),
            began_ms: sent_at_ms,
            message: row.id,
            files: Vec::new(),
            parts: Vec::new(),
            taken: None,
            unknown: Vec::new(),
            waiting: 0,
        };
        (row, Some(carried))
    }

    /// For each of `rows` whether it is said to run.
    fn running(rows: &[(MessageRow, Option<Carried>)]) -> Vec<bool> {
        let running = running_lives(rows, NOW);
        rows.iter()
            .map(|(row, _)| running.contains(&row.id))
            .collect()
    }

    #[test]
    fn times_of_others_count_from_the_server() {
        const HOUR: i64 = 3_600_000;
        let times = |own: bool, server_at_ms: Option<i64>, lasts: Option<i64>| {
            let (mut row, _) = live(1, 1, true, NOW - 3 * HOUR, None);
            row.server_at_ms = server_at_ms;
            live_times(&row, own, lasts.map(|lasts| row.sent_at_ms + lasts))
        };
        let taken = Some(NOW);
        assert_eq!(times(false, taken, Some(HOUR)), (NOW, Some(NOW + HOUR)));
        assert_eq!(times(false, taken, None), (NOW, None));
        // Neither for days nor from before it began.
        let longest = Some(NOW + 24 * HOUR);
        assert_eq!(times(false, taken, Some(90 * HOUR)), (NOW, longest));
        assert_eq!(times(false, taken, Some(i64::MAX / 2)), (NOW, longest));
        assert_eq!(times(false, taken, Some(-HOUR)), (NOW, Some(NOW)));
        // One's own clock is this one.
        let sent = NOW - 3 * HOUR;
        assert_eq!(times(true, taken, Some(HOUR)), (sent, Some(sent + HOUR)));
        assert_eq!(times(true, None, None), (sent, None));
    }

    #[test]
    fn running_follows_the_messages() {
        let sent = NOW - 60_000;
        // It began, and its time is not over.
        assert_eq!(running(&[live(1, 1, true, sent, Some(NOW + 1))]), [true]);
        // Its time is over.
        assert_eq!(running(&[live(1, 1, true, sent, Some(NOW))]), [false]);
        // Without an end it runs twelve hours from the begin.
        let silent = NOW - SILENT_LIMIT_MS;
        assert_eq!(running(&[live(1, 1, true, silent + 1, None)]), [true]);
        assert_eq!(running(&[live(1, 1, true, silent, None)]), [false]);
        // It was ended, but not by the end of another one or by the other member.
        let begins = || live(1, 1, true, sent, None);
        let ends = |sender, share| live(sender, share, false, sent, None);
        assert_eq!(running(&[begins(), ends(1, 1)]), [false, false]);
        assert_eq!(running(&[ends(1, 1), begins()]), [false, false]);
        assert_eq!(running(&[begins(), ends(1, 2)]), [true, false]);
        assert_eq!(running(&[begins(), ends(2, 1)]), [true, false]);
        // The same sender began another one later; each member has one of their own.
        let later = live(1, 2, true, sent, None);
        assert_eq!(running(&[begins(), later]), [false, true]);
        let other = live(2, 2, true, sent, None);
        assert_eq!(running(&[begins(), other]), [true, true]);
    }
}
