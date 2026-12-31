//! Photos and notes of a track. The app writes their files into the folder
//! [`MEDIA_DIR`] next to the database and names them by their path relative
//! to the database's folder; the core keeps the metadata, assigns them to a
//! section and removes the files with them.

use std::path::{Component, Path};

use core_storage::{
    MediaKind, MediaRecord, MediaSource, NewMedia, Storage, StorageError, SyncFile,
};
use core_sync::items::ROLE_FILE;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::App;
use crate::AppError;
use crate::app::now_ms;

/// Folder of the media files, inside the folder of the database.
pub(crate) const MEDIA_DIR: &str = "media";

/// A photo or note to be added to a track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaInput {
    pub kind: MediaKind,
    pub source: MediaSource,
    /// Path relative to the folder of the database, `media/<name>`; required
    /// for photos and voice notes.
    pub file: Option<String>,
    /// Required for text notes.
    pub text: Option<String>,
    /// When it was taken; without, the beginning of its section.
    pub time_ms: Option<i64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

/// Where the file of a medium is, as far as this device knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    /// No file belongs to it, or it is here.
    Here,
    /// Will come by itself.
    Fetching,
    /// Lies at the server; this device fetches it when asked.
    OnDemand,
    /// No device has uploaded it yet.
    NotUploaded,
    /// Should be here and is not.
    Missing,
}

/// A stored photo or note with the section it belongs to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaDetail {
    pub record: MediaRecord,
    /// Index of its section as in [`crate::SectionDetail::index`]; `None` for
    /// the whole track.
    pub section: Option<usize>,
    pub file_state: FileState,
}

/// The media of a track with the indexes of their sections.
pub(crate) fn media_details(
    storage: &Storage,
    data_dir: &Path,
    track: Uuid,
) -> Result<Vec<MediaDetail>, AppError> {
    let segments = storage.segment_ids(track)?;
    storage
        .list_media(track)?
        .into_iter()
        .map(|record| detail(storage, data_dir, &segments, record))
        .collect()
}

fn detail(
    storage: &Storage,
    data_dir: &Path,
    segments: &[Uuid],
    record: MediaRecord,
) -> Result<MediaDetail, AppError> {
    let section = record
        .segment_id
        .and_then(|id| segments.iter().position(|&s| s == id));
    // Without an account nothing is synchronised and there is no row.
    let synced = storage.sync_file(record.id, ROLE_FILE)?;
    let file_state = file_state(data_dir, &record, synced.as_ref());
    Ok(MediaDetail {
        record,
        section,
        file_state,
    })
}

fn detail_of(storage: &Storage, data_dir: &Path, id: Uuid) -> Result<MediaDetail, AppError> {
    let record = storage.media(id)?;
    let segments = storage.segment_ids(record.track_id)?;
    detail(storage, data_dir, &segments, record)
}

/// Whether the file a medium names lies in the media folder.
pub(crate) fn file_is_here(data_dir: &Path, record: &MediaRecord) -> bool {
    record
        .file
        .as_deref()
        .is_some_and(|file| is_media_path(file) && data_dir.join(file).is_file())
}

/// A file this device does not hold is told by its row; otherwise it is
/// here, or missing if the medium names one that is not there.
fn file_state(data_dir: &Path, record: &MediaRecord, synced: Option<&SyncFile>) -> FileState {
    match synced {
        Some(row) if !row.held => match (row.at_server, row.wanted > 0) {
            (true, true) => FileState::Fetching,
            (true, false) => FileState::OnDemand,
            (false, _) => FileState::NotUploaded,
        },
        _ if record.file.is_none() || file_is_here(data_dir, record) => FileState::Here,
        _ => FileState::Missing,
    }
}

/// The rows of the file of the medium `id` say it is not here any more, so
/// that it is fetched again if the medium lives again. No row: nothing to do.
pub(crate) fn not_held(storage: &mut Storage, id: Uuid) -> Result<(), StorageError> {
    if let Some(row) = storage.sync_file(id, ROLE_FILE)?
        && row.held
    {
        storage.put_sync_file(&SyncFile { held: false, ..row })?;
    }
    Ok(())
}

/// Removes the files of media; one already gone is no error, nor one that
/// cannot be removed (the records are deleted already).
pub(crate) fn remove_media_files(data_dir: &Path, media: &[MediaRecord]) {
    for file in media.iter().filter_map(|m| m.file.as_deref()) {
        remove_media_file(data_dir, file);
    }
}

/// Like [`remove_media_files`], for files named relative to `data_dir`.
pub(crate) fn remove_media_files_named(data_dir: &Path, files: &[String]) {
    for file in files {
        remove_media_file(data_dir, file);
    }
}

fn remove_media_file(data_dir: &Path, file: &str) {
    if is_media_path(file) {
        let _ = std::fs::remove_file(data_dir.join(file));
    }
}

/// Whether `file` is `media/<name>`: nothing outside the media folder, no subfolders.
pub(crate) fn is_media_path(file: &str) -> bool {
    let mut parts = Path::new(file).components();
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(Component::Normal(dir)), Some(Component::Normal(_)), None) if dir == MEDIA_DIR
    )
}

/// Settings key holding the transcription language.
const WHISPER_LANGUAGE_KEY: &str = "whisper.language";

fn check_file(data_dir: &Path, file: &str) -> Result<(), AppError> {
    if !is_media_path(file) {
        return Err(AppError::MediaFile(format!(
            "`{file}` is not a file in `{MEDIA_DIR}/`"
        )));
    }
    if !data_dir.join(file).is_file() {
        return Err(AppError::MediaFile(format!("`{file}` does not exist")));
    }
    Ok(())
}

fn is_blank(text: Option<&str>) -> bool {
    text.is_none_or(|t| t.trim().is_empty())
}

/// Whether the text is all there is of the medium.
fn needs_text(record: &MediaRecord) -> bool {
    match record.kind {
        MediaKind::Photo => false,
        MediaKind::Voice => record.file.is_none(),
        MediaKind::Text => true,
    }
}

/// Whether kind, source, whether there is a file, and text fit together.
pub(crate) fn fits(
    kind: MediaKind,
    source: MediaSource,
    has_file: bool,
    text: Option<&str>,
) -> bool {
    match kind {
        MediaKind::Photo => {
            matches!(source, MediaSource::Camera | MediaSource::Library) && has_file
        }
        // A voice note keeps its text when its audio is gone.
        MediaKind::Voice => source == MediaSource::Spoken && (has_file || !is_blank(text)),
        MediaKind::Text => source == MediaSource::Typed && !has_file && !is_blank(text),
    }
}

/// Checks that kind, source, file and text fit together, and the file.
pub(crate) fn check(
    data_dir: &Path,
    kind: MediaKind,
    source: MediaSource,
    file: Option<&str>,
    text: Option<&str>,
) -> Result<(), AppError> {
    if !fits(kind, source, file.is_some(), text) {
        return Err(AppError::InvalidMedia);
    }
    file.map_or(Ok(()), |f| check_file(data_dir, f))
}

impl App {
    /// The folder the app writes photos and voice notes into before adding them.
    pub fn media_dir(&self) -> std::path::PathBuf {
        self.shared.data_dir.join(MEDIA_DIR)
    }

    /// The photos and notes of a track, by time; those without one last. Quick, as
    /// nothing of the track itself is read, unlike with [`App::track_detail`].
    pub fn track_media(&self, track: Uuid) -> Result<Vec<MediaRecord>, AppError> {
        Ok(self.shared.inner().storage.list_media(track)?)
    }

    /// The file of a medium, for the app to serve; `None` if the medium is
    /// unknown, deleted or has no file (a voice note whose audio is gone). Only
    /// ever a file directly in `media/`, whatever the record says.
    pub fn media_path(&self, id: Uuid) -> Option<std::path::PathBuf> {
        let file = self.shared.inner().storage.media(id).ok()?.file?;
        is_media_path(&file).then(|| self.shared.data_dir.join(file))
    }

    /// Adds a photo or note to the running recording, taken now at the last
    /// position. It belongs to the last section that has a point: the running
    /// one, the rest, during a pause the one before; before the first point
    /// to the whole track.
    pub fn add_recording_media(
        &self,
        kind: MediaKind,
        source: MediaSource,
        file: Option<&str>,
        text: Option<&str>,
    ) -> Result<MediaDetail, AppError> {
        check(&self.shared.data_dir, kind, source, file, text)?;
        let mut inner = self.shared.inner();
        let (track_id, segment_id) = inner
            .recording_media_target()
            .ok_or(AppError::NoRecording)?;
        let place = inner.last_fix.map(|f| (f.lat, f.lon));
        let id = inner.storage.add_media(
            &NewMedia {
                track_id,
                segment_id,
                kind,
                source,
                time_ms: Some(now_ms()),
                lat: place.map(|p| p.0),
                lon: place.map(|p| p.1),
                file,
                text,
            },
            now_ms(),
        )?;
        self.shared.changed_locally();
        detail_of(&inner.storage, &self.shared.data_dir, id)
    }

    /// Adds a photo or note to section `section` of a track (`None`: the whole
    /// track), finished or being recorded. Without a time it takes the
    /// beginning of the section, or of the track.
    pub fn add_track_media(
        &self,
        track: Uuid,
        section: Option<usize>,
        input: MediaInput,
    ) -> Result<MediaDetail, AppError> {
        let (file, text) = (input.file.as_deref(), input.text.as_deref());
        let mut inner = self.shared.inner();
        let loaded = inner.storage.load_track(track)?;
        let segments = inner.storage.segment_ids(track)?;
        let segment_id = match section {
            None => None,
            Some(i) => Some(*segments.get(i).ok_or(AppError::InvalidSection)?),
        };
        check(&self.shared.data_dir, input.kind, input.source, file, text)?;
        let first_time = |points: &[core_track::TrackPoint]| points.iter().find_map(|p| p.time_ms);
        let start = match section {
            Some(i) => first_time(&loaded.segments[i].points),
            None => loaded.segments.iter().find_map(|s| first_time(&s.points)),
        };
        let id = inner.storage.add_media(
            &NewMedia {
                track_id: track,
                segment_id,
                kind: input.kind,
                source: input.source,
                time_ms: input.time_ms.or(start),
                lat: input.lat,
                lon: input.lon,
                file,
                text,
            },
            now_ms(),
        )?;
        self.shared.changed_locally();
        detail_of(&inner.storage, &self.shared.data_dir, id)
    }

    /// Sets the text of a photo or note; it keeps whether it was transcribed.
    /// An empty text removes it, except where nothing else would be left, from a
    /// text note or a voice note without audio: [`AppError::InvalidMedia`].
    pub fn set_media_text(&self, id: Uuid, text: &str) -> Result<MediaDetail, AppError> {
        let mut inner = self.shared.inner();
        let record = inner.storage.media(id)?;
        let text = (!text.trim().is_empty()).then_some(text);
        if text.is_none() && needs_text(&record) {
            return Err(AppError::InvalidMedia);
        }
        inner
            .storage
            .set_media_text(id, text, record.transcribed, now_ms())?;
        self.shared.changed_locally();
        detail_of(&inner.storage, &self.shared.data_dir, id)
    }

    /// Sets the text transcribed from a voice note; other media have no voice:
    /// [`AppError::InvalidMedia`]. Nothing recognised (an empty text) leaves the
    /// note without text and not transcribed, to be tried again; without its
    /// audio it cannot be, so that is [`AppError::InvalidMedia`] too.
    pub fn set_media_transcript(&self, id: Uuid, text: &str) -> Result<MediaDetail, AppError> {
        let mut inner = self.shared.inner();
        let record = inner.storage.media(id)?;
        let text = (!text.trim().is_empty()).then_some(text);
        if record.kind != MediaKind::Voice || (text.is_none() && needs_text(&record)) {
            return Err(AppError::InvalidMedia);
        }
        inner
            .storage
            .set_media_text(id, text, text.is_some(), now_ms())?;
        self.shared.changed_locally();
        detail_of(&inner.storage, &self.shared.data_dir, id)
    }

    /// The language voice notes are transcribed in: `de` (default) or `auto`.
    pub fn whisper_language(&self) -> Result<String, AppError> {
        let stored = self.shared.inner().storage.setting(WHISPER_LANGUAGE_KEY)?;
        Ok(stored
            .filter(|l| l == "auto")
            .unwrap_or_else(|| "de".to_owned()))
    }

    /// `language` is `de` or `auto`; anything else: [`AppError::InvalidMedia`].
    pub fn set_whisper_language(&self, language: &str) -> Result<(), AppError> {
        if !matches!(language, "de" | "auto") {
            return Err(AppError::InvalidMedia);
        }
        Ok(self
            .shared
            .inner()
            .storage
            .set_setting(WHISPER_LANGUAGE_KEY, language, now_ms())?)
    }

    /// Deletes the audio of a voice note and keeps its text; only for one
    /// that has a text, else [`AppError::InvalidMedia`].
    pub fn delete_media_audio(&self, id: Uuid) -> Result<MediaDetail, AppError> {
        let mut inner = self.shared.inner();
        let record = inner.storage.media(id)?;
        if record.kind != MediaKind::Voice || is_blank(record.text.as_deref()) {
            return Err(AppError::InvalidMedia);
        }
        inner.storage.clear_media_file(id, now_ms())?;
        remove_media_files(&self.shared.data_dir, std::slice::from_ref(&record));
        self.shared.changed_locally();
        detail_of(&inner.storage, &self.shared.data_dir, id)
    }

    /// Deletes a photo or note and its file (only the app's copy; one already
    /// gone is no error).
    pub fn delete_media(&self, id: Uuid) -> Result<(), AppError> {
        let mut inner = self.shared.inner();
        let record = inner.storage.media(id)?;
        let deleted = inner.storage.transaction(|storage| {
            storage.delete_media(id, now_ms())?;
            not_held(storage, id)
        });
        deleted.map_err(|aborted| aborted.error)?;
        remove_media_files(&self.shared.data_dir, std::slice::from_ref(&record));
        self.shared.changed_locally();
        Ok(())
    }
}
