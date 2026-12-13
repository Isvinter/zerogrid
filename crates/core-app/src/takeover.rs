//! Looking at a tour or route someone sent, and making it one's own.
//!
//! What is taken over is a copy with ids of its own: the sender's entry, the
//! message and the copy do not touch each other any more. The ids are derived
//! from the account and the message (`core_sync::chat::taken_id`), so taking
//! over twice, or on two devices of the account, gives one entry.
//!
//! The content was written by someone else: values the rest of the app could
//! not work with are refused here ([`AppError::AttachmentDamaged`]) or, of a
//! photo or note, left out.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use core_storage::{MediaKind, MediaSource, MessageFile, NewMedia, PartRow, Storage, StorageError};
use core_sync::chat::taken_id;
use core_sync::content::{Attachment, MediaData, SectionData};
use core_sync::points::{MAX_POINTS_BYTES, decode_points};
use core_track::{Activity, Segment, TourValues, Track, TrackPoint, TrackStats, tour_values};
use serde::Serialize;
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, line_of, now_ms};
use crate::attachments::{AttachmentFile, file_error, own_copy, state_of};
use crate::media::{MEDIA_DIR, check};
use crate::messages::owner;
use crate::plan::RoutePlan;
use crate::receive::sync_dir;
use crate::routes::{on_earth, plan_on_earth, stored_profile_label};
use crate::sync::message_files::{self, Staged};
use crate::sync::{place_media, read_plan_file, safe_ext};

/// The largest points file that is read: a packed one is not larger than the
/// largest one unpacked, with room for the packing.
const MAX_POINTS_FILE_BYTES: u64 = MAX_POINTS_BYTES as u64 + (1 << 20);
/// The years 0 to 9999: times outside are no times, and reckoning with them
/// could overflow.
const TIMES_MS: std::ops::RangeInclusive<i64> = -62_167_219_200_000..=253_402_300_799_999;

/// A tour in a message as it is shown before it is taken over.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TourPreview {
    pub name: Option<String>,
    pub activity: Activity,
    /// One list of `[lon, lat]` positions per section.
    pub line: Vec<Vec<[f64; 2]>>,
    /// Computed from the points, as when it is taken over.
    pub stats: TrackStats,
    /// Its photos and notes known here so far, by time.
    pub media: Vec<PreviewMedia>,
}

/// A photo or note of a [`TourPreview`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreviewMedia {
    /// The part of the message; its file is [`App::message_file`] of it.
    pub id: Uuid,
    pub kind: MediaKind,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub time_ms: Option<i64>,
    pub text: Option<String>,
    /// [`AttachmentFile::Here`] also for a note without a file.
    pub file: AttachmentFile,
}

/// What a message was taken over as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TakenKind {
    Tour,
    Route,
}

/// Outcome of [`App::take_over`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TakenOver {
    /// The own tour or route.
    pub item: Uuid,
    pub kind: TakenKind,
    /// How many photos and notes came with this call.
    pub added: u32,
    /// How many of those sent could not be taken, as they or their file are
    /// not here; taking over again later adds them. Not those deleted since.
    pub missing: u32,
    /// The tour or route was there before.
    pub existed: bool,
}

/// What a message carries, read under the lock of the app.
struct Source {
    message: Uuid,
    /// The open account.
    me: Uuid,
    sender: Uuid,
    /// `None` without one, or if this version cannot read it.
    attachment: Option<Attachment>,
    parts: Vec<PartRow>,
    /// By the message or part they belong to.
    files: HashMap<Uuid, MessageFile>,
}

impl Source {
    fn read(storage: &Storage, message: Uuid) -> Result<Source, AppError> {
        let me = owner(storage).ok_or(AppError::NotSignedIn)?;
        let row = storage.sync_message(message)?;
        if row.deleted {
            return Err(StorageError::NotFound(message).into());
        }
        let json = row.attachment_json.as_deref();
        let files = storage.message_files_of(message)?.into_iter();
        Ok(Source {
            message,
            me,
            sender: row.sender,
            attachment: json.and_then(|json| serde_json::from_str(json).ok()),
            parts: storage.message_parts(message)?,
            files: files.map(|file| (file.item, file)).collect(),
        })
    }

    /// Where the file of `item` (the message or a part) lies, if it is here.
    fn file(&self, data_dir: &Path, item: Uuid) -> Option<PathBuf> {
        let file = self.files.get(&item).filter(|file| file.held)?;
        let path = message_files::path(data_dir, self.me, &file.sha256);
        path.is_file().then_some(path)
    }

    /// How many parts were sent that this device has not heard of yet.
    fn parts_to_come(&self) -> u32 {
        match self.attachment {
            Some(Attachment::Tour { parts, .. }) => parts_to_come(parts, self.parts.len()),
            _ => 0,
        }
    }
}

/// How many of the `sent` parts of a tour this device has not heard of yet,
/// of which it knows `known`.
pub(crate) fn parts_to_come(sent: u32, known: usize) -> u32 {
    sent.saturating_sub(u32::try_from(known).unwrap_or(u32::MAX))
}

/// A tour read from a message and checked.
struct SentTour {
    track: Track,
    activity: Activity,
    values: TourValues,
    /// The ids its sections have in the message.
    sections: Vec<Uuid>,
}

/// The tour of `source`; [`StorageError::NotFound`] if it carries none.
fn read_tour(data_dir: &Path, source: &Source) -> Result<SentTour, AppError> {
    let Some(attachment) = &source.attachment else {
        return Err(StorageError::NotFound(source.message).into());
    };
    let Attachment::Tour {
        name,
        activity,
        sections,
        ..
    } = attachment
    else {
        return Err(StorageError::NotFound(source.message).into());
    };
    // Flights are never taken over, whatever part names one.
    let flight = |section: &SectionData| section.activity == Some(Activity::Flight);
    let ids: HashSet<Uuid> = sections.iter().map(|section| section.id).collect();
    if !attachment.valid() || sections.iter().any(flight) || ids.len() != sections.len() {
        return Err(AppError::AttachmentDamaged);
    }
    let path = source.file(data_dir, source.message);
    let points = read_points(&path.ok_or(AppError::AttachmentNotHere)?)?;
    if points.len() != sections.len() {
        return Err(AppError::AttachmentDamaged);
    }
    let segments = sections.iter().zip(points);
    let track = Track {
        name: name.clone(),
        activity: Some(*activity),
        segments: segments
            .map(|(section, points)| Segment {
                points,
                activity: section.activity,
                reason: section.reason,
            })
            .collect(),
    };
    let values = tour_values(&track);
    // Unsound ones could not be read again once stored.
    if !values.is_sound() {
        return Err(AppError::AttachmentDamaged);
    }
    Ok(SentTour {
        track,
        activity: *activity,
        values,
        sections: sections.iter().map(|section| section.id).collect(),
    })
}

fn read_points(path: &Path) -> Result<Vec<Vec<TrackPoint>>, AppError> {
    let gone = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => AppError::AttachmentNotHere,
        _ => file_error(e),
    };
    // Not read into memory first: its length is whatever was sent.
    if std::fs::metadata(path).map_err(gone)?.len() > MAX_POINTS_FILE_BYTES {
        return Err(AppError::AttachmentDamaged);
    }
    let bytes = std::fs::read(path).map_err(gone)?;
    let sections = decode_points(&bytes).map_err(|_| AppError::AttachmentDamaged)?;
    match sections.iter().flatten().all(usable) {
        true => Ok(sections),
        false => Err(AppError::AttachmentDamaged),
    }
}

/// Whether everything can be stored, drawn and reckoned with.
fn usable(point: &TrackPoint) -> bool {
    on_earth(point.lat, point.lon)
        && point.ele.is_none_or(f64::is_finite)
        && point.time_ms.is_none_or(|time| TIMES_MS.contains(&time))
        && point.h_accuracy_m.is_none_or(f32::is_finite)
        && point.speed_mps.is_none_or(f32::is_finite)
}

/// The plan of the route of `source` as it is stored;
/// [`StorageError::NotFound`] if it carries none.
fn read_route(data_dir: &Path, source: &Source) -> Result<String, AppError> {
    let attachment = source.attachment.as_ref();
    let Some(route) = attachment.filter(|a| matches!(a, Attachment::Route { .. })) else {
        return Err(StorageError::NotFound(source.message).into());
    };
    if !route.valid() {
        return Err(AppError::AttachmentDamaged);
    }
    let path = source.file(data_dir, source.message);
    let plan = read_plan_file(&path.ok_or(AppError::AttachmentNotHere)?);
    plan.filter(|plan| plan_on_earth(plan))
        .ok_or(AppError::AttachmentDamaged)
}

/// A photo or note of a tour in a message. A place or a time that cannot be
/// is left out; `None` for a kind this version does not know.
pub(crate) struct SentMedium {
    pub(crate) kind: MediaKind,
    pub(crate) source: MediaSource,
    pub(crate) data: MediaData,
}

pub(crate) fn read_part(part: &PartRow) -> Option<SentMedium> {
    let mut data: MediaData = serde_json::from_str(&part.data_json).ok()?;
    if !matches!((data.lat, data.lon), (Some(lat), Some(lon)) if on_earth(lat, lon)) {
        (data.lat, data.lon) = (None, None);
    }
    data.time_ms = data.time_ms.filter(|time| TIMES_MS.contains(time));
    Some(SentMedium {
        kind: MediaKind::from_str(&data.kind).ok()?,
        source: MediaSource::from_str(&data.source).ok()?,
        data,
    })
}

impl App {
    /// The tour in `message`, to be looked at; nothing is stored or planned.
    /// [`AppError::AttachmentNotHere`] while its points are not on this
    /// device, [`AppError::AttachmentDamaged`] if they cannot be read, and
    /// [`StorageError::NotFound`] if the message carries no tour.
    pub fn message_tour(&self, message: Uuid) -> Result<TourPreview, AppError> {
        let source = Source::read(&self.shared.inner().storage, message)?;
        let tour = read_tour(&self.shared.data_dir, &source)?;
        let on_disk = message_files::on_disk(&self.shared.data_dir, source.me);
        let media = source.parts.iter().filter_map(|part| {
            let SentMedium { kind, data, .. } = read_part(part)?;
            let file = match source.files.get(&part.id) {
                None if kind != MediaKind::Photo => AttachmentFile::Here,
                file => state_of(file, &on_disk),
            };
            Some(PreviewMedia {
                id: part.id,
                kind,
                lat: data.lat,
                lon: data.lon,
                time_ms: data.time_ms,
                text: data.text,
                file,
            })
        });
        let mut media: Vec<PreviewMedia> = media.collect();
        media.sort_by_key(|medium| (medium.time_ms.is_none(), medium.time_ms));
        Ok(TourPreview {
            line: line_of(&tour.track),
            name: tour.track.name,
            activity: tour.activity,
            stats: tour.values.stats,
            media,
        })
    }

    /// The route in `message`, to be looked at, with the errors of
    /// [`App::message_tour`]. The planned route stays as it is.
    pub fn message_route(&self, message: Uuid) -> Result<RoutePlan, AppError> {
        let source = Source::read(&self.shared.inner().storage, message)?;
        let plan = read_route(&self.shared.data_dir, &source)?;
        self.plan_to_show(&plan)
    }

    /// Makes the tour or route in `message`, one of another account, an own
    /// one; [`AppError::NotATakeover`] for any other message. The errors of
    /// [`App::message_tour`] hold here too, and then nothing is stored.
    ///
    /// If it was taken over before and not deleted since, it stays as it is,
    /// whatever the user changed, and only gets the photos and notes that
    /// were missing; those the user deleted stay away. Once it is deleted, it
    /// can be taken over anew.
    pub fn take_over(&self, message: Uuid) -> Result<TakenOver, AppError> {
        let taken = loop {
            let source = Source::read(&self.shared.inner().storage, message)?;
            if source.sender == source.me {
                return Err(AppError::NotATakeover);
            }
            let taken = match source.attachment {
                Some(Attachment::Route { .. }) => Some(self.take_over_route(&source)?),
                Some(Attachment::Tour { .. }) => self.take_over_tour(&source)?,
                _ => return Err(AppError::NotATakeover),
            };
            // Not `None` again unless the user deletes it once more.
            if let Some(taken) = taken {
                break taken;
            }
        };
        if !taken.existed || taken.added > 0 {
            self.shared.changed_locally();
        }
        Ok(taken)
    }

    fn take_over_route(&self, source: &Source) -> Result<TakenOver, AppError> {
        let (me, message) = (source.me, source.message);
        let own = |storage: &Storage| own_copy(storage, me, message, Storage::route_presence);
        let taken = |item: Uuid, existed: bool| TakenOver {
            item,
            kind: TakenKind::Route,
            added: 0,
            missing: 0,
            existed,
        };
        let (id, live) = own(&self.shared.inner().storage)?;
        if live {
            return Ok(taken(id, true));
        }
        // Without the lock.
        let plan = read_route(&self.shared.data_dir, source)?;
        let Some(Attachment::Route {
            name,
            distance_m,
            ascent_m,
            ..
        }) = &source.attachment
        else {
            return Err(AppError::NotATakeover);
        };
        let profile = stored_profile_label(&plan)?;
        let name = match name.trim() {
            "" => "Route",
            name => name,
        };
        let mut inner = self.shared.inner();
        let from = sender_name(&inner.storage, source)?;
        let (id, live) = own(&inner.storage)?;
        if !live {
            inner.storage.import_route_with_id(
                id,
                name,
                &profile,
                *distance_m,
                *ascent_m,
                &plan,
                Some(&from),
                now_ms(),
            )?;
        }
        Ok(taken(id, live))
    }

    /// `None` if the own tour, there at first, was deleted meanwhile: then
    /// the points and all files are needed after all.
    fn take_over_tour(&self, source: &Source) -> Result<Option<TakenOver>, AppError> {
        let (me, message) = (source.me, source.message);
        let data_dir = &self.shared.data_dir;
        let own = |storage: &Storage| own_copy(storage, me, message, Storage::track_presence);
        let (before, unknown) = {
            let inner = self.shared.inner();
            let (id, live) = own(&inner.storage)?;
            let mut unknown = Vec::new();
            for part in &source.parts {
                if !inner.storage.media_known(medium_id(me, id, part))? {
                    unknown.push(part.id);
                }
            }
            ((id, live), unknown)
        };
        // Without the lock: the points are read, the files linked or copied.
        let tour = match before.1 {
            true => None,
            false => Some(read_tour(data_dir, source)?),
        };
        let mut staged = HashMap::new();
        for part in unknown {
            let Some(path) = source.file(data_dir, part) else {
                continue;
            };
            match Staged::link(data_dir, me, &path) {
                Ok(file) => {
                    staged.insert(part, file);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(file_error(e)),
            }
        }

        let mut inner = self.shared.inner();
        let from = sender_name(&inner.storage, source)?;
        let (id, live) = own(&inner.storage)?;
        if tour.is_none() && (id, live) != before {
            return Ok(None);
        }
        let mut placed: Vec<(Uuid, String)> = Vec::new();
        let mut kept = HashSet::new();
        let stored = inner.storage.transaction(|storage| {
            if let Some(tour) = tour.as_ref().filter(|_| !live) {
                let sections = tour.sections.iter().map(|&s| taken_id(me, id, s, 0));
                let sections: Vec<Uuid> = sections.collect();
                let SentTour {
                    track,
                    activity,
                    values,
                    ..
                } = tour;
                storage.import_track_with_ids(id, &sections, track, *activity, values, now_ms())?;
                storage.set_track_taken(id, &from, false)?;
            }
            let sections = storage.segment_ids(id)?;
            let mut missing = source.parts_to_come();
            for part in &source.parts {
                let medium = medium_id(me, id, part);
                // Here already, or deleted by the user, on whatever device.
                if storage.media_known(medium)? {
                    continue;
                }
                let has_file = source.files.contains_key(&part.id);
                let file = staged.get(&part.id);
                let Some(sent) = read_part(part).filter(|_| !has_file || file.is_some()) else {
                    missing += 1;
                    continue;
                };
                let file = match file {
                    Some(staged) => {
                        let ext = sent.data.ext.as_deref();
                        let ext = ext.and_then(|ext| safe_ext(&format!("x.{ext}")));
                        let name = place_media(data_dir, staged.path(), medium, ext.as_deref());
                        let name = name.map_err(file_error)?;
                        placed.push((medium, name.clone()));
                        Some(name)
                    }
                    None => None,
                };
                let (file, text) = (file.as_deref(), sent.data.text.as_deref());
                if check(data_dir, sent.kind, sent.source, file, text).is_err() {
                    missing += 1;
                    continue;
                }
                add_medium(storage, (me, id, &sections), medium, &sent, file)?;
                kept.insert(medium);
            }
            // The names last before the rows that name them do.
            if !placed.is_empty() {
                sync_dir(&data_dir.join(MEDIA_DIR)).map_err(file_error)?;
            }
            Ok::<_, AppError>(missing)
        });
        let added = u32::try_from(kept.len()).unwrap_or(u32::MAX);
        // Better a file too many than a medium without its file: unless it is
        // certain that nothing was stored, those of stored media stay.
        if stored.as_ref().is_err_and(|aborted| aborted.rolled_back) {
            kept.clear();
        }
        for (medium, file) in &placed {
            if !kept.contains(medium) {
                let _ = std::fs::remove_file(data_dir.join(file));
            }
        }
        Ok(Some(TakenOver {
            item: id,
            kind: TakenKind::Tour,
            added,
            missing: stored.map_err(|aborted| aborted.error)?,
            existed: live,
        }))
    }
}

/// The id of the own medium made from `part` in the own tour `track`.
pub(crate) fn medium_id(me: Uuid, track: Uuid, part: &PartRow) -> Uuid {
    taken_id(me, track, part.id, 0)
}

/// The name of the sender as of now, empty if they are none of the contacts.
/// Refused if the account was left or the message deleted since `source` was
/// read.
fn sender_name(storage: &Storage, source: &Source) -> Result<String, AppError> {
    if owner(storage) != Some(source.me) {
        return Err(AppError::NotSignedIn);
    }
    if storage.sync_message(source.message)?.deleted {
        return Err(StorageError::NotFound(source.message).into());
    }
    let mut contacts = storage.contacts()?.into_iter();
    let sender = contacts.find(|contact| contact.id == source.sender);
    Ok(sender.map(|contact| contact.display).unwrap_or_default())
}

/// Stores `sent` as the medium `id` of the own tour `track`, whose sections
/// are `sections`; in none of them if it names another.
fn add_medium(
    storage: &mut Storage,
    (me, track, sections): (Uuid, Uuid, &[Uuid]),
    id: Uuid,
    sent: &SentMedium,
    file: Option<&str>,
) -> Result<(), StorageError> {
    let SentMedium { kind, source, data } = sent;
    let now = now_ms();
    let section = data
        .section_id
        .map(|section| taken_id(me, track, section, 0));
    let created = Some(data.created_at_ms).filter(|time| TIMES_MS.contains(time));
    storage.add_media_with_id(
        id,
        &NewMedia {
            track_id: track,
            segment_id: section.filter(|section| sections.contains(section)),
            kind: *kind,
            source: *source,
            time_ms: data.time_ms,
            lat: data.lat,
            lon: data.lon,
            file,
            text: data.text.as_deref(),
        },
        data.transcribed,
        created.unwrap_or(now),
        now,
    )?;
    match &data.original_name {
        Some(name) => storage.set_media_original_name(id, name),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use core_storage::{AccountRow, Scope, SyncMessage, SyncMessagePart};
    use core_sync::items::{ROLE_FILE, ROLE_POINTS};
    use core_sync::points::encode_points;

    use super::*;

    struct Quiet;
    impl crate::AppListener for Quiet {
        fn on_position(&self, _: &core_location::Fix) {}
        fn on_recording(&self, _: &crate::RecordingStatus) {}
        fn on_source_status(&self, _: &core_location::SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    /// An app with the accounts `me` (open) and `other`, and a tour with a
    /// photo that `peer` sent to `me`.
    struct Device {
        dir: PathBuf,
        app: App,
        me: Uuid,
        other: Uuid,
        message: Uuid,
    }

    impl Drop for Device {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn held(device: &Device, item: Uuid, role: &str, bytes: &[u8]) -> MessageFile {
        let staged = message_files::stage_bytes(&device.dir, device.me, bytes);
        let (staged, sha256, size) = staged.unwrap();
        staged.place(&sha256).unwrap();
        MessageFile {
            item,
            role: role.into(),
            sha256,
            size,
            held: true,
            at_server: true,
            wanted: 1,
            failed: false,
            large: false,
        }
    }

    fn device(name: &str) -> Device {
        let dir = std::env::temp_dir().join(format!("core-app-takeover-{name}-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
        crate::testing::set_sync_manual(&app, true);
        let [me, other, peer] = [1, 2, 3].map(Uuid::from_u128);
        for user_id in [me, other] {
            let row = AccountRow {
                user_id,
                login: user_id.to_string(),
                display: "Someone".into(),
                server: "http://192.0.2.1:8080".into(),
                device_id: Uuid::from_u128(4),
                token: None,
                verifier: None,
                cursor: 0,
                added_at: 1,
                last_login_at: None,
                last_sync_at: None,
                sync_level: 1,
            };
            app.shared.inner().storage.save_account(&row).unwrap();
        }
        app.open_unchecked(me).unwrap();
        let device = Device {
            dir,
            app,
            me,
            other,
            message: Uuid::from_u128(5),
        };
        let (message, part) = (device.message, Uuid::from_u128(6));
        let attachment = serde_json::json!({
            "type": "tour", "name": "Runde", "activity": "hike", "started_at_ms": null,
            "ended_at_ms": null, "stats": null, "parts": 1,
            "sections": [{ "id": Uuid::from_u128(7), "activity": null, "reason": "start" }],
        });
        let photo = serde_json::json!({
            "kind": "photo", "source": "camera", "time_ms": null, "lat": null, "lon": null,
            "section_id": null, "text": null, "transcribed": false, "original_name": null,
            "created_at_ms": 1, "ext": "jpg",
        });
        let points = [TrackPoint::new(47.0, 11.0), TrackPoint::new(47.001, 11.0)];
        let files = [
            held(&device, message, ROLE_POINTS, &encode_points(&[&points])),
            held(&device, part, ROLE_FILE, b"photo"),
        ];
        let mut inner = device.app.shared.inner();
        let storage = &mut inner.storage;
        let row = SyncMessage {
            id: message,
            chat: core_sync::chat::chat_id(me, peer),
            sender: peer,
            peer: Some(me),
            sent_at_ms: 1,
            server_at_ms: Some(1),
            text: String::new(),
            attachment_json: Some(attachment.to_string()),
            updated_at_ms: 1,
            deleted: false,
        };
        storage.put_server_message(&row, None).unwrap();
        let row = SyncMessagePart {
            id: part,
            message,
            data_json: photo.to_string(),
            updated_at_ms: 1,
        };
        storage.put_server_message_part(&row, None).unwrap();
        for file in &files {
            storage.put_message_file(file).unwrap();
        }
        drop(inner);
        device
    }

    /// Nothing of a tour in any account, no medium, no file on its way in.
    fn assert_nothing_taken(device: &Device) {
        for user in [device.me, device.other] {
            let inner = device.app.shared.inner_as(Some(Scope::Owner(user)));
            assert!(inner.storage.list_tracks().unwrap().is_empty());
        }
        let count = |dir: PathBuf| std::fs::read_dir(dir).unwrap().count();
        assert_eq!(count(device.dir.join(MEDIA_DIR)), 0);
        let staged = message_files::on_disk(&device.dir, device.me).len();
        let chat = device.dir.join("chat").join(device.me.to_string());
        assert_eq!(count(chat), staged);
    }

    /// The account is left, or the message deleted, while the points are read
    /// and the files linked.
    #[test]
    fn what_changed_meanwhile_is_seen() {
        let device = device("meanwhile");
        let app = &device.app;
        let source = Source::read(&app.shared.inner().storage, device.message).unwrap();
        let refused = |source: &Source, code: &str| {
            let from = sender_name(&app.shared.inner().storage, source);
            assert_eq!(from.unwrap_err().code(), code);
            let taken = app.take_over_tour(source);
            assert_eq!(taken.unwrap_err().code(), code);
            assert_nothing_taken(&device);
        };
        app.open_unchecked(device.other).unwrap();
        refused(&source, "account_not_signed_in");
        // The other account of this device does not have the message.
        assert_eq!(app.take_over(device.message).unwrap_err().code(), "storage");
        app.lock().unwrap();
        refused(&source, "account_not_signed_in");

        app.open_unchecked(device.me).unwrap();
        let taken = app.take_over(device.message).unwrap();
        assert_eq!((taken.added, taken.missing), (1, 0));
        // The sender is none of the contacts (yet).
        let track = app.shared.inner().storage.track(taken.item).unwrap();
        assert_eq!(track.taken_from.as_deref(), Some(""));
        assert!(!track.counts);
        app.delete_track(taken.item).unwrap();

        app.delete_message(device.message).unwrap();
        let again = app.take_over_tour(&source).unwrap_err();
        assert_eq!(again.code(), "attachment_not_here");
        let from = sender_name(&app.shared.inner().storage, &source);
        assert_eq!(from.unwrap_err().code(), "storage");
        assert_nothing_taken(&device);
    }
}
