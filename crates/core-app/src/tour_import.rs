//! Taking in a tour package exported by Trail (see [`crate::package`]). The
//! package's ids stay the identity of the tour, its sections and media. After
//! the first import Base is authoritative: a second import only adds media
//! Base does not know, and replaces the track or recreates a deleted tour only
//! when asked to.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use core_gpx::parse_gpx;
use core_storage::{MediaKind, NewMedia, Presence, Scope, Storage, TrackRecord};
use core_sync::items::ROLE_POINTS;
use core_track::{Activity, Track, tour_values};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::app::{Shared, now_ms};
use crate::media::{MEDIA_DIR, check};
use crate::receive::sync_dir;
use crate::transfer::TourMarks;
use crate::{App, AppError, MediaInfo, PACKAGE_FORMAT, PACKAGE_VERSION, TourManifest};

/// `tour.json` and `track.gpx` are read into memory up to this size.
const MAX_TEXT_BYTES: u64 = 256 * 1024 * 1024;

/// What to do where Base and the package disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// Add new media only; report a changed track or a deleted tour. New media
    /// of a section Base does not have go to the section of their time.
    Default,
    /// As `Default`, and take over a changed track from the package. Media of
    /// a section go to the new section of their time, media of the whole tour
    /// stay there.
    ReplaceTrack,
    /// Create a tour deleted in Base anew from the package.
    Recreate,
}

/// Outcome of [`App::import_tour`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TourImport {
    /// The tour was new to Base (or recreated); `added` media came with it.
    Imported { track: TrackRecord, added: usize },
    /// Base knew the tour; `added` media were new. `track_changed`: the
    /// package's activity, sections (also only their activity or reason) or
    /// numbers of points differ from Base's.
    Merged {
        track: TrackRecord,
        added: usize,
        track_changed: bool,
    },
    /// The tour was deleted in Base; nothing was imported.
    Deleted {
        track_id: Uuid,
        name: Option<String>,
    },
}

/// The section whose `[start, end]` holds `time_ms`; else the last one that
/// started before it; `None` before all of them. `sections` are in order.
pub(crate) fn section_for_time(sections: &[(Uuid, i64, i64)], time_ms: i64) -> Option<Uuid> {
    sections
        .iter()
        .find(|(_, start, end)| *start <= time_ms && time_ms <= *end)
        .or_else(|| {
            sections
                .iter()
                .rev()
                .find(|(_, start, _)| *start <= time_ms)
        })
        .map(|(id, _, _)| *id)
}

/// Time ranges of a track's segments that have times, for [`section_for_time`].
pub(crate) fn section_ranges(track: &Track, ids: &[Uuid]) -> Vec<(Uuid, i64, i64)> {
    track
        .segments
        .iter()
        .zip(ids)
        .filter_map(|(segment, id)| {
            let mut times = segment.points.iter().filter_map(|p| p.time_ms);
            let start = times.next()?;
            let end = times.next_back().unwrap_or(start);
            Some((*id, start, end))
        })
        .collect()
}

fn invalid(reason: impl Into<String>) -> AppError {
    AppError::TourPackage(reason.into())
}

/// A checked package: its manifest and track, ready to be stored.
pub(crate) struct Package {
    archive: ZipArchive<File>,
    pub(crate) manifest: TourManifest,
    /// The track with the tour's name and activity.
    pub(crate) track: Track,
}

fn read_text(archive: &mut ZipArchive<File>, name: &str) -> Result<String, AppError> {
    let entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(ZipError::FileNotFound) => return Err(invalid(format!("`{name}` is missing"))),
        Err(e) => return Err(invalid(format!("`{name}`: {e}"))),
    };
    let mut text = String::new();
    entry
        .take(MAX_TEXT_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| invalid(format!("`{name}`: {e}")))?;
    if text.len() as u64 > MAX_TEXT_BYTES {
        return Err(invalid(format!("`{name}` is too large")));
    }
    Ok(text)
}

pub(crate) fn open_package(zip: &Path) -> Result<Package, AppError> {
    let file = File::open(zip).map_err(|e| invalid(e.to_string()))?;
    let mut archive = ZipArchive::new(file).map_err(|_| invalid("not a ZIP file"))?;

    let json: serde_json::Value = serde_json::from_str(&read_text(&mut archive, "tour.json")?)
        .map_err(|e| invalid(format!("`tour.json`: {e}")))?;
    if json.get("format").and_then(|f| f.as_str()) != Some(PACKAGE_FORMAT) {
        return Err(invalid("`tour.json` is not a ZeroGrid tour"));
    }
    let version = json.get("version").and_then(serde_json::Value::as_u64);
    if version != Some(u64::from(PACKAGE_VERSION)) {
        return Err(invalid(format!(
            "version {} of the package is not supported",
            version.map_or("?".to_owned(), |v| v.to_string())
        )));
    }
    let manifest: TourManifest =
        serde_json::from_value(json).map_err(|e| invalid(format!("`tour.json`: {e}")))?;

    let doc = parse_gpx(&read_text(&mut archive, "track.gpx")?)
        .map_err(|e| invalid(format!("`track.gpx`: {e}")))?;
    let [track] = <[Track; 1]>::try_from(doc.tracks)
        .map_err(|_| invalid("`track.gpx` must hold exactly one track"))?;
    if track.segments.len() != manifest.sections.len() {
        return Err(invalid(format!(
            "`track.gpx` has {} sections, `tour.json` {}",
            track.segments.len(),
            manifest.sections.len()
        )));
    }
    let unique: HashSet<Uuid> = manifest.sections.iter().map(|s| s.id).collect();
    if unique.len() != manifest.sections.len() {
        return Err(invalid("`tour.json` names a section twice"));
    }
    // Flights are never taken over from a package, whatever part names one.
    let flight = Activity::Flight;
    if manifest.tour.activity == flight
        || manifest.tour.activities.contains(&flight)
        || manifest
            .sections
            .iter()
            .any(|s| s.activity == flight.as_str())
        || track.segments.iter().any(|s| s.activity == Some(flight))
    {
        return Err(invalid("a package cannot hold a flight"));
    }
    let track = Track {
        name: manifest.tour.name.clone(),
        activity: Some(manifest.tour.activity),
        ..track
    };
    Ok(Package {
        archive,
        manifest,
        track,
    })
}

/// What all entries of a package say they take unpacked, in bytes; `None` if
/// that is more than can be counted. None can be unpacked to more than it says
/// (see [`copy_entry`]).
pub(crate) fn unpacked_size(zip: &Path) -> Result<Option<u64>, AppError> {
    let file = File::open(zip).map_err(|e| invalid(e.to_string()))?;
    let archive = ZipArchive::new(file).map_err(|_| invalid("not a ZIP file"))?;
    let mut sizes = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index_data(i);
        sizes.push(entry.map_err(|e| invalid(e.to_string()))?.size());
    }
    Ok(sum(sizes))
}

fn sum(sizes: impl IntoIterator<Item = u64>) -> Option<u64> {
    sizes.into_iter().try_fold(0, u64::checked_add)
}

/// The entry of a medium's file in the package and the extension it keeps:
/// only `fotos/<id>.<ext>` for photos and `notizen/<id>.m4a` for voice notes,
/// `<id>` its own.
fn package_entry(media: &MediaInfo) -> Option<(&str, String)> {
    let file = media.file.as_deref()?;
    let (folder, name) = file.split_once('/')?;
    let (stem, ext) = name.rsplit_once('.')?;
    let fits = match media.kind {
        MediaKind::Photo => folder == "fotos",
        MediaKind::Voice => folder == "notizen" && ext == "m4a",
        MediaKind::Text => false,
    };
    let safe_ext =
        !ext.is_empty() && ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric());
    (fits && safe_ext && stem == media.id.to_string()).then(|| (file, ext.to_ascii_lowercase()))
}

/// A medium's file copied out of the package under a name of this import
/// alone; it gets its final name only once its record is stored.
struct Staged {
    id: Uuid,
    /// `media/<id>.<ext>.<unique>.part`, relative to the data folder.
    temp: String,
    ext: String,
}

/// Copies an entry that says it has `size` bytes, and fails if it has more.
fn copy_entry(source: impl Read, size: u64, out: &mut impl Write) -> io::Result<()> {
    let copied = io::copy(&mut source.take(size.saturating_add(1)), out)?;
    if copied > size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "larger than the package says",
        ));
    }
    Ok(())
}

/// An error while writing the media file `name`, or while unpacking it.
fn media_error(name: &str, error: &io::Error) -> AppError {
    let message = format!("`{name}`: {error}");
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            AppError::MediaNoSpace(message)
        }
        // Only what the system reports has a number, not what the unpacking
        // finds wrong with the data.
        _ if error.raw_os_error().is_none() => AppError::MediaEntry(message),
        _ => AppError::MediaFile(message),
    }
}

/// Copies one entry to a temporary file of its own in the media folder.
fn extract(
    archive: &mut ZipArchive<File>,
    entry: &str,
    data_dir: &Path,
    id: Uuid,
    ext: &str,
) -> Result<Option<Staged>, AppError> {
    let source = match archive.by_name(entry) {
        Ok(source) => source,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(invalid(format!("`{entry}`: {e}"))),
    };
    // Unique, so that imports running at the same time never share a file.
    let temp = format!("{MEDIA_DIR}/{id}.{ext}.{}.part", Uuid::now_v7().simple());
    let path = data_dir.join(&temp);
    let size = source.size();
    let copied = File::create_new(&path).and_then(|mut out| {
        copy_entry(source, size, &mut out)?;
        out.sync_all()
    });
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&path);
        return Err(media_error(entry, &e));
    }
    let ext = ext.to_owned();
    Ok(Some(Staged { id, temp, ext }))
}

/// Gives a staged file its final name, `media/<id>.<ext>`, or
/// `media/<id>-<unique>.<ext>` if that is taken: a file that is there already
/// may belong to another record or be left over from a crash, and is never
/// replaced. Called with the lock held.
fn place(data_dir: &Path, staged: &Staged) -> Result<String, AppError> {
    let Staged { id, temp, ext } = staged;
    let mut target = format!("{MEDIA_DIR}/{id}.{ext}");
    while data_dir.join(&target).symlink_metadata().is_ok() {
        target = format!("{MEDIA_DIR}/{id}-{}.{ext}", Uuid::now_v7().simple());
    }
    std::fs::rename(data_dir.join(temp), data_dir.join(&target))
        .map_err(|e| media_error(&target, &e))?;
    Ok(target)
}

impl App {
    /// Imports a tour package exported by Trail; see [`TourImport`] for the
    /// outcomes and [`ImportMode`] for the choices. A package that cannot be
    /// read is refused with [`AppError::TourPackage`] and nothing is stored.
    pub fn import_tour(&self, zip: &Path, mode: ImportMode) -> Result<TourImport, AppError> {
        let imported = import_tour_in(&self.shared, zip, mode, None)?;
        self.shared.changed_locally();
        Ok(imported)
    }
}

/// What [`App::import_tour`] does, seeing the entries of `owner`; `None`:
/// those of the scope of the app.
pub(crate) fn import_tour_in(
    shared: &Shared,
    zip: &Path,
    mode: ImportMode,
    owner: Option<Scope>,
) -> Result<TourImport, AppError> {
    let mut package = open_package(zip)?;
    let id = package.manifest.tour.id;
    let data_dir = &shared.data_dir;
    let _parts = shared.keep_media_parts();

    // Which files are likely needed; decided for good below with the lock held.
    let wanted: Vec<Uuid> = {
        let inner = shared.inner_as(owner);
        if inner.recording_track() == Some(id) {
            return Err(AppError::RecordingActive);
        }
        let presence = inner.storage.track_presence(id)?;
        refuse_flight(&inner.storage, id)?;
        if presence == Presence::Deleted && mode != ImportMode::Recreate {
            return Ok(deleted(&package.manifest));
        }
        let mut wanted = Vec::new();
        for media in &package.manifest.media {
            // Recreating purges the tour's own media, which are known as tombstones.
            let recreate = presence == Presence::Deleted;
            if recreate || !inner.storage.media_known(media.id)? {
                wanted.push(media.id);
            }
        }
        wanted
    };

    // Copying the files may take long; without holding the app's lock.
    let mut staged: Vec<Staged> = Vec::new();
    let copied = (|| {
        std::fs::create_dir_all(data_dir.join(MEDIA_DIR))
            .map_err(|e| media_error(MEDIA_DIR, &e))?;
        for media in &package.manifest.media {
            if !wanted.contains(&media.id) || staged.iter().any(|s| s.id == media.id) {
                continue;
            }
            let Some((entry, ext)) = package_entry(media) else {
                continue;
            };
            if let Some(s) = extract(&mut package.archive, entry, data_dir, media.id, &ext)? {
                staged.push(s);
            }
        }
        Ok(())
    })();
    let result = copied.and_then(|()| store_tour(shared, &package, mode, &staged, owner));
    // Whatever was not placed under its final name.
    for s in &staged {
        let _ = std::fs::remove_file(data_dir.join(&s.temp));
    }
    result
}

/// Stores all the package adds or, on an error or a panic, nothing of it, with
/// the lock held throughout. Staged files get their final names only for media
/// that are stored. These names last through a power failure before anything
/// that names them does.
fn store_tour(
    shared: &Shared,
    package: &Package,
    mode: ImportMode,
    staged: &[Staged],
    owner: Option<Scope>,
) -> Result<TourImport, AppError> {
    let data_dir = &shared.data_dir;
    let mut inner = shared.inner_as(owner);
    let mut placed: Vec<(Uuid, String)> = Vec::new();
    let mut kept = HashSet::new();
    let result = inner.storage.transaction(|storage| {
        let files = (&mut placed, &mut kept);
        let import = store_locked(storage, data_dir, package, mode, staged, files)?;
        #[cfg(test)]
        {
            let hook = shared.before_commit.lock().unwrap().take();
            if let Some(hook) = hook {
                hook(storage);
            }
        }
        if !placed.is_empty() {
            sync_dir(&data_dir.join(MEDIA_DIR)).map_err(|e| media_error(MEDIA_DIR, &e))?;
        }
        Ok(import)
    });
    // Better a file too many than a medium without its file: unless it is
    // certain that nothing was stored, those of stored media stay. After a
    // panic, which does not get here, all of them do.
    if result.as_ref().is_err_and(|aborted| aborted.rolled_back) {
        kept.clear();
    }
    for (id, file) in &placed {
        if !kept.contains(id) {
            let _ = std::fs::remove_file(data_dir.join(file));
        }
    }
    result.map_err(|aborted| aborted.error)
}

/// What [`store_locked`] did: files it placed, media it stored.
type Done<'a> = (&'a mut Vec<(Uuid, String)>, &'a mut HashSet<Uuid>);

/// Runs in the transaction of [`store_tour`].
fn store_locked(
    storage: &mut Storage,
    data_dir: &Path,
    package: &Package,
    mode: ImportMode,
    staged: &[Staged],
    (placed, kept): Done<'_>,
) -> Result<TourImport, AppError> {
    let manifest = &package.manifest;
    let track = &package.track;
    let id = manifest.tour.id;
    let section_ids: Vec<Uuid> = manifest.sections.iter().map(|s| s.id).collect();
    let values = tour_values(track);
    let now = now_ms();

    let presence = storage.track_presence(id)?;
    refuse_flight(storage, id)?;
    // Media of the whole tour, which a replaced track leaves there. Replacing
    // moves media of sections that are gone there too, so this comes first.
    let mut whole_tour = HashSet::new();
    let track_changed = match presence {
        Presence::Deleted if mode != ImportMode::Recreate => return Ok(deleted(manifest)),
        Presence::Deleted | Presence::Absent => {
            // A change declined in place of another track says nothing about
            // the new one.
            storage.delete_transfer_declined(id)?;
            if presence == Presence::Deleted {
                // Its rows of the synchronisation go with it.
                storage.purge_track(id)?;
            }
            storage.import_track_with_ids(
                id,
                &section_ids,
                track,
                manifest.tour.activity,
                &values,
                now,
            )?;
            // Only for a tour made here now: one that is there keeps its own.
            if let Some(taken) = &manifest.tour.taken {
                storage.set_track_taken(id, &taken.from, taken.counts)?;
            }
            None
        }
        Presence::Live => {
            let changed = differs(storage, id, &section_ids, track)?;
            if changed && mode == ImportMode::ReplaceTrack {
                let media = storage.list_media(id)?.into_iter();
                whole_tour.extend(media.filter(|m| m.segment_id.is_none()).map(|m| m.id));
                storage.delete_transfer_declined(id)?;
                storage.replace_segments(id, &section_ids, track, &values, now)?;
                // The points are these now: the next round hashes them anew
                // instead of naming those of a server's state not fetched here.
                storage.delete_sync_file(id, ROLE_POINTS)?;
            }
            Some(changed)
        }
    };
    let current = storage.segment_ids(id)?;
    let replaced = track_changed == Some(true) && mode == ImportMode::ReplaceTrack;
    // The sections of the track that stays although the package has another one.
    let kept_ranges = match track_changed {
        Some(true) if !replaced => section_ranges(&storage.load_track(id)?, &current),
        _ => Vec::new(),
    };

    let mut added = 0;
    let mut seen = HashSet::new();
    for media in &manifest.media {
        // Known media stay as Base has them, files included.
        if !seen.insert(media.id) || storage.media_known(media.id)? {
            continue;
        }
        let file = staged
            .iter()
            .find(|s| s.id == media.id)
            .map(|s| place(data_dir, s))
            .transpose()?;
        if let Some(file) = &file {
            placed.push((media.id, file.clone()));
        }
        let file = file.as_deref();
        let text = media.text.as_deref();
        if check(data_dir, media.kind, media.source, file, text).is_err() {
            continue;
        }
        let segment_id = match media.section_id {
            Some(section) if current.contains(&section) => Some(section),
            Some(_) => media
                .time_ms
                .and_then(|time| section_for_time(&kept_ranges, time)),
            None => {
                whole_tour.insert(media.id);
                None
            }
        };
        storage.add_media_with_id(
            media.id,
            &NewMedia {
                track_id: id,
                segment_id,
                kind: media.kind,
                source: media.source,
                time_ms: media.time_ms,
                lat: media.lat,
                lon: media.lon,
                file,
                text,
            },
            media.transcribed,
            media.created_at_ms,
            media.updated_at_ms,
        )?;
        kept.insert(media.id);
        added += 1;
    }

    if replaced {
        // The sections are new: each medium of one goes to the one of its time.
        let ranges = section_ranges(track, &current);
        for media in storage.list_media(id)? {
            let Some(time) = media.time_ms.filter(|_| !whole_tour.contains(&media.id)) else {
                continue;
            };
            let section = section_for_time(&ranges, time);
            if section != media.segment_id {
                storage.set_media_segment(media.id, section, now)?;
            }
        }
    }

    let track = storage.track(id)?;
    Ok(match track_changed {
        None => TourImport::Imported { track, added },
        Some(track_changed) => TourImport::Merged {
            track,
            added,
            track_changed,
        },
    })
}

/// A flight in Base, live or deleted, is never replaced by a tour of its id.
fn refuse_flight(storage: &Storage, id: Uuid) -> Result<(), AppError> {
    match storage.stored_activity(id)? {
        Some(Activity::Flight) => Err(AppError::FlightActivity),
        _ => Ok(()),
    }
}

fn deleted(manifest: &TourManifest) -> TourImport {
    TourImport::Deleted {
        track_id: manifest.tour.id,
        name: manifest.tour.name.clone(),
    }
}

/// Whether the package's activity, its sections, their activities or reasons
/// or their numbers of points differ from the stored track. A section without
/// an activity has the tour's.
fn differs(
    storage: &Storage,
    id: Uuid,
    section_ids: &[Uuid],
    track: &Track,
) -> Result<bool, AppError> {
    let stored = TourMarks::stored(storage, id)?;
    let package = TourMarks::of_track(id, section_ids, track, Vec::new());
    Ok(!stored.same_track(&package))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_for_time_picks_containing_then_previous() {
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let sections = [(a, 100, 200), (b, 200, 300), (c, 400, 500)];
        assert_eq!(section_for_time(&sections, 150), Some(a));
        assert_eq!(section_for_time(&sections, 200), Some(a));
        assert_eq!(section_for_time(&sections, 250), Some(b));
        // Between sections: the one before.
        assert_eq!(section_for_time(&sections, 350), Some(b));
        assert_eq!(section_for_time(&sections, 450), Some(c));
        // After all: the last one.
        assert_eq!(section_for_time(&sections, 900), Some(c));
        assert_eq!(section_for_time(&sections, 99), None);
        assert_eq!(section_for_time(&[], 150), None);
    }

    fn info(id: Uuid, kind: MediaKind, file: &str) -> MediaInfo {
        MediaInfo {
            id,
            kind,
            source: core_storage::MediaSource::Camera,
            section_id: None,
            time_ms: None,
            lat: None,
            lon: None,
            file: Some(file.to_owned()),
            text: None,
            transcribed: false,
            created_at_ms: 0,
            updated_at_ms: 0,
            rev: 0,
        }
    }

    #[test]
    fn files_get_a_free_name_or_an_error() {
        let dir = std::env::temp_dir().join(format!("core-app-place-{}", Uuid::now_v7()));
        std::fs::create_dir_all(dir.join(MEDIA_DIR)).unwrap();
        let id = Uuid::from_u128(7);
        let staged = || {
            let temp = format!("{MEDIA_DIR}/{}.part", Uuid::now_v7());
            std::fs::write(dir.join(&temp), &temp).unwrap();
            let ext = "jpg".to_owned();
            Staged { id, temp, ext }
        };
        let (first, second) = (staged(), staged());
        assert_eq!(place(&dir, &first).unwrap(), format!("media/{id}.jpg"));
        let other = place(&dir, &second).unwrap();
        assert!(other.starts_with(&format!("media/{id}-")), "{other}");
        for (file, staged) in [(format!("media/{id}.jpg"), &first), (other, &second)] {
            assert_eq!(
                std::fs::read_to_string(dir.join(file)).unwrap(),
                staged.temp
            );
        }
        // The staged file is gone: an error, not a medium without its file.
        let error = place(&dir, &first).unwrap_err();
        assert_eq!(error.code(), "media_file");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn entries_are_copied_up_to_their_size() {
        let copy = |content: &[u8], size| {
            let mut source = content;
            let mut out = Vec::new();
            let copied = copy_entry(&mut source, size, &mut out);
            (copied.map_err(|e| e.kind()), out.len(), source.len())
        };
        assert_eq!(copy(b"abcd", 4), (Ok(()), 4, 0));
        assert_eq!(copy(b"abcd", u64::MAX), (Ok(()), 4, 0));
        // Not read any further than needed to know.
        let larger = Err(io::ErrorKind::InvalidData);
        assert_eq!(copy(b"abcdefgh", 4), (larger, 5, 3));
    }

    #[test]
    fn sizes_are_added_without_overflow() {
        assert_eq!(sum([]), Some(0));
        assert_eq!(sum([u64::MAX - 1, 1]), Some(u64::MAX));
        assert_eq!(sum([u64::MAX, 1]), None);
        assert_eq!(sum([1 << 63, 1 << 63, 5]), None);
    }

    #[test]
    fn media_errors_say_whose_fault_it_is() {
        let kind = |error: io::Error| {
            let error = media_error("x", &error);
            // The same for whoever imports a file.
            assert_eq!(error.code(), "media_file");
            assert!(error.to_string().starts_with("media file: `x`: "));
            match error {
                AppError::MediaNoSpace(_) => "full",
                AppError::MediaEntry(_) => "entry",
                _ => "other",
            }
        };
        assert_eq!(kind(io::ErrorKind::StorageFull.into()), "full");
        assert_eq!(kind(io::ErrorKind::QuotaExceeded.into()), "full");
        assert_eq!(kind(io::ErrorKind::InvalidData.into()), "entry");
        assert_eq!(kind(File::open("/no/such/file").unwrap_err()), "other");
        #[cfg(target_os = "linux")]
        {
            let mut full = std::fs::OpenOptions::new();
            let full = full.write(true).open("/dev/full");
            let error = full.unwrap().write_all(b"x").unwrap_err();
            assert_eq!(kind(error), "full");
        }
    }

    #[test]
    fn package_entries_are_only_the_own_files() {
        let id = Uuid::from_u128(7);
        let photo = |file: &str| package_entry(&info(id, MediaKind::Photo, file)).map(|(_, e)| e);
        let voice = |file: &str| package_entry(&info(id, MediaKind::Voice, file)).map(|(_, e)| e);
        assert_eq!(photo(&format!("fotos/{id}.JPG")).as_deref(), Some("jpg"));
        assert_eq!(voice(&format!("notizen/{id}.m4a")).as_deref(), Some("m4a"));
        for bad in [
            format!("fotos/{}.jpg", Uuid::from_u128(8)),
            format!("notizen/{id}.jpg"),
            format!("fotos/../{id}.jpg"),
            format!("fotos/x/{id}.jpg"),
            format!("/fotos/{id}.jpg"),
            format!("fotos/{id}"),
            format!("fotos/{id}.j/g"),
            format!("fotos/{id}."),
            "fotos/../../evil.jpg".to_owned(),
        ] {
            assert_eq!(photo(&bad), None, "{bad}");
        }
        assert_eq!(voice(&format!("notizen/{id}.mp3")), None);
    }

    /// A package with the id of a flight in Base, live or deleted, is refused
    /// in every mode; the flight stays as it is.
    #[test]
    fn a_flight_keeps_its_activity() {
        use core_track::{Activity, Segment, TrackPoint};

        const GPX: &str = r#"<gpx><trk><type>hike</type><trkseg><trkpt lat="47" lon="11"><time>2026-01-01T00:00:00Z</time></trkpt><trkpt lat="47.001" lon="11"><time>2026-01-01T00:01:00Z</time></trkpt></trkseg></trk></gpx>"#;
        struct Quiet;
        impl crate::AppListener for Quiet {
            fn on_position(&self, _: &core_location::Fix) {}
            fn on_recording(&self, _: &crate::RecordingStatus) {}
            fn on_source_status(&self, _: &core_location::SourceStatus) {}
            fn on_error(&self, _: &str) {}
        }
        let dir =
            std::env::temp_dir().join(format!("core-app-flight-keeps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["a", "b"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let open = |sub: &str| {
            App::open(
                &dir.join(sub).join("app.sqlite"),
                std::sync::Arc::new(Quiet),
            )
            .unwrap()
        };
        let (trail, base) = (open("a"), open("b"));
        let id = trail.import_gpx(GPX, None).unwrap()[0].id;
        let zip = dir.join("tour.zip");
        trail.export_tour(id, &zip, 60).unwrap();

        // The flight in Base has the id of the package's tour.
        let track = Track {
            name: None,
            activity: Some(Activity::Flight),
            segments: vec![Segment {
                points: vec![TrackPoint::new(45.5, -20.0), TrackPoint::new(45.51, -20.0)],
                activity: None,
                reason: core_track::SegmentReason::Start,
            }],
        };
        let section = Uuid::now_v7();
        let values = tour_values(&track);
        base.shared
            .inner()
            .storage
            .import_track_with_ids(id, &[section], &track, Activity::Flight, &values, now_ms())
            .unwrap();

        let modes = [
            ImportMode::Default,
            ImportMode::ReplaceTrack,
            ImportMode::Recreate,
        ];
        let check = |when: &str| {
            for mode in modes {
                let err = base.import_tour(&zip, mode).unwrap_err();
                assert_eq!(err.code(), "flight_activity", "{when} {mode:?}");
            }
        };
        check("live");
        for activity in [Activity::Hike, Activity::Flight] {
            assert_eq!(
                base.set_track_activity(id, activity).unwrap_err().code(),
                "flight_activity"
            );
            assert_eq!(
                base.set_section_activity(id, 0, activity)
                    .unwrap_err()
                    .code(),
                "flight_activity"
            );
        }
        assert_eq!(base.list_tracks().unwrap()[0].activity, Activity::Flight);

        // Deleted: no tour comes back from a package, and Base is not asked.
        base.delete_track(id).unwrap();
        check("deleted");
        assert!(base.list_tracks().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
