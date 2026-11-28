//! Taking in a tour package exported by Trail (see [`crate::package`]). The
//! package's ids stay the identity of the tour, its sections and media. After
//! the first import Base is authoritative: a second import only adds media
//! Base does not know, and replaces the track or recreates a deleted tour only
//! when asked to.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use core_gpx::parse_gpx;
use core_storage::{MediaKind, NewMedia, Presence, Storage, TrackRecord};
use core_track::{StatsParams, Track, compute_section_stats};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::app::now_ms;
use crate::media::{MEDIA_DIR, check};
use crate::{App, AppError, MediaInfo, PACKAGE_FORMAT, PACKAGE_VERSION, TourManifest};

/// `tour.json` and `track.gpx` are read into memory up to this size.
const MAX_TEXT_BYTES: u64 = 256 * 1024 * 1024;

/// What to do where Base and the package disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// Add new media only; report a changed track or a deleted tour.
    Default,
    /// As `Default`, and take over a changed track from the package.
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
    /// package's sections or points differ from Base's.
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
fn section_ranges(track: &Track, ids: &[Uuid]) -> Vec<(Uuid, i64, i64)> {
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
struct Package {
    archive: ZipArchive<File>,
    manifest: TourManifest,
    /// The track with the tour's name and activity.
    track: Track,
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

fn open_package(zip: &Path) -> Result<Package, AppError> {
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

/// Files written into the media folder during one import.
#[derive(Default)]
struct Written {
    /// Per medium its path relative to the data folder.
    files: Vec<(Uuid, String)>,
}

impl Written {
    fn file_of(&self, id: Uuid) -> Option<&str> {
        self.files
            .iter()
            .find(|(m, _)| *m == id)
            .map(|(_, f)| f.as_str())
    }

    /// Removes the files of all media but `kept`.
    fn remove_except(&self, data_dir: &Path, kept: &HashSet<Uuid>) {
        for (id, file) in &self.files {
            if !kept.contains(id) {
                let _ = std::fs::remove_file(data_dir.join(file));
            }
        }
    }
}

/// Copies one entry to `media/<id>.<ext>`, through a `.part` file.
fn extract(
    archive: &mut ZipArchive<File>,
    entry: &str,
    data_dir: &Path,
    id: Uuid,
    ext: &str,
) -> Result<Option<String>, AppError> {
    let mut source = match archive.by_name(entry) {
        Ok(source) => source,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(invalid(format!("`{entry}`: {e}"))),
    };
    let file = format!("{MEDIA_DIR}/{id}.{ext}");
    let dest = data_dir.join(&file);
    let part = data_dir.join(format!("{file}.part"));
    let copied = File::create(&part)
        .and_then(|mut out| {
            io::copy(&mut source, &mut out)?;
            out.sync_all()
        })
        .and_then(|()| std::fs::rename(&part, &dest));
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&part);
        return Err(AppError::MediaFile(format!("`{entry}`: {e}")));
    }
    Ok(Some(file))
}

impl App {
    /// Imports a tour package exported by Trail; see [`TourImport`] for the
    /// outcomes and [`ImportMode`] for the choices. A package that cannot be
    /// read is refused with [`AppError::TourPackage`] and nothing is stored.
    pub fn import_tour(&self, zip: &Path, mode: ImportMode) -> Result<TourImport, AppError> {
        let mut package = open_package(zip)?;
        let id = package.manifest.tour.id;
        let data_dir = self.shared.data_dir.clone();

        // Which files are needed; decided again below with the lock held.
        let wanted: Vec<Uuid> = {
            let inner = self.shared.inner();
            if inner.recording_track() == Some(id) {
                return Err(AppError::RecordingActive);
            }
            let presence = inner.storage.track_presence(id)?;
            if presence == Presence::Deleted && mode != ImportMode::Recreate {
                return Ok(deleted(&package.manifest));
            }
            let mut wanted = Vec::new();
            for media in &package.manifest.media {
                let gone = presence != Presence::Live;
                if gone || !inner.storage.media_known(media.id)? {
                    wanted.push(media.id);
                }
            }
            wanted
        };

        // Copying the files may take long; without holding the app's lock.
        let mut written = Written::default();
        let copied = (|| {
            std::fs::create_dir_all(data_dir.join(MEDIA_DIR))
                .map_err(|e| AppError::MediaFile(e.to_string()))?;
            for media in &package.manifest.media {
                if !wanted.contains(&media.id) || written.file_of(media.id).is_some() {
                    continue;
                }
                let Some((entry, ext)) = package_entry(media) else {
                    continue;
                };
                if let Some(file) = extract(&mut package.archive, entry, &data_dir, media.id, &ext)?
                {
                    written.files.push((media.id, file));
                }
            }
            Ok(())
        })();
        if let Err(e) = copied {
            written.remove_except(&data_dir, &HashSet::new());
            return Err(e);
        }

        let mut kept = HashSet::new();
        let mut created = false;
        let result = self.store_tour(&package, mode, &written, &mut kept, &mut created);
        if result.is_err() && created {
            // Nothing of the tour stays, so neither do its files.
            let _ = self.shared.inner().storage.purge_track(id);
            kept.clear();
        }
        written.remove_except(&data_dir, &kept);
        result
    }

    /// Stores what the package adds. `kept` collects the media whose files
    /// were taken over; `created` tells whether the track was created.
    fn store_tour(
        &self,
        package: &Package,
        mode: ImportMode,
        written: &Written,
        kept: &mut HashSet<Uuid>,
        created: &mut bool,
    ) -> Result<TourImport, AppError> {
        let manifest = &package.manifest;
        let track = &package.track;
        let id = manifest.tour.id;
        let section_ids: Vec<Uuid> = manifest.sections.iter().map(|s| s.id).collect();
        let (stats, _) = compute_section_stats(track, StatsParams::for_activity);
        let now = now_ms();

        let mut inner = self.shared.inner();
        let storage = &mut inner.storage;
        let presence = storage.track_presence(id)?;
        let track_changed = match presence {
            Presence::Deleted if mode != ImportMode::Recreate => return Ok(deleted(manifest)),
            Presence::Deleted | Presence::Absent => {
                if presence == Presence::Deleted {
                    storage.purge_track(id)?;
                }
                storage.import_track_with_ids(
                    id,
                    &section_ids,
                    track,
                    manifest.tour.activity,
                    &stats,
                    now,
                )?;
                *created = true;
                None
            }
            Presence::Live => {
                let changed = differs(storage, id, &section_ids, track)?;
                if changed && mode == ImportMode::ReplaceTrack {
                    storage.replace_segments(id, &section_ids, track, &stats, now)?;
                }
                Some(changed)
            }
        };
        let current = storage.segment_ids(id)?;

        let mut added = 0;
        let mut seen = HashSet::new();
        for media in &manifest.media {
            if !seen.insert(media.id) || storage.media_known(media.id)? {
                continue;
            }
            let file = written.file_of(media.id);
            let text = media.text.as_deref();
            if check(&self.shared.data_dir, media.kind, media.source, file, text).is_err() {
                continue;
            }
            storage.add_media_with_id(
                media.id,
                &NewMedia {
                    track_id: id,
                    segment_id: media.section_id.filter(|s| current.contains(s)),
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

        let replaced = track_changed == Some(true) && mode == ImportMode::ReplaceTrack;
        if replaced {
            // The sections are new: each medium goes to the one of its time.
            let ranges = section_ranges(track, &current);
            for media in storage.list_media(id)? {
                let Some(time) = media.time_ms else {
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
}

fn deleted(manifest: &TourManifest) -> TourImport {
    TourImport::Deleted {
        track_id: manifest.tour.id,
        name: manifest.tour.name.clone(),
    }
}

/// Whether the package's sections or their numbers of points differ from the stored track.
fn differs(
    storage: &Storage,
    id: Uuid,
    section_ids: &[Uuid],
    track: &Track,
) -> Result<bool, AppError> {
    if storage.segment_ids(id)? != section_ids {
        return Ok(true);
    }
    let stored = storage.load_track(id)?;
    Ok(stored
        .segments
        .iter()
        .map(|s| s.points.len())
        .ne(track.segments.iter().map(|s| s.points.len())))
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
}
