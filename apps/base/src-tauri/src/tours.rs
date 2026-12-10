//! Tauri commands of the tours section: importing tour packages from Trail,
//! adding photos from disk, notes and the text and audio of media.

use std::path::Path;

use core_app::{App, ImportMode, MediaDetail, MediaInput, TourImport};
use core_storage::{MediaKind, MediaSource};
use serde::Serialize;
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::account::Accounts;
use crate::commands::blocking_job;
use crate::error::CommandResult;
use crate::media;

/// What became of the pictures to be added.
#[derive(Serialize)]
pub struct AddedPhotos {
    added: Vec<MediaDetail>,
    /// The paths of those that could not be added.
    failed: Vec<String>,
}

/// Adds the pictures one after the other. One that fails does not undo the ones
/// already added, nor stop the rest.
fn add_photos(app: &App, track: Uuid, paths: &[String], local_offset_min: i32) -> AddedPhotos {
    let mut result = AddedPhotos {
        added: Vec::new(),
        failed: Vec::new(),
    };
    for path in paths {
        match app.add_photo_file(track, Path::new(path), local_offset_min) {
            Ok(photo) => result.added.push(photo),
            Err(e) => {
                eprintln!("error: {path}: {e}");
                result.failed.push(path.clone());
            }
        }
    }
    result
}

/// Imports the tour package (ZIP) at `path`.
#[tauri::command]
pub async fn tour_import(
    handle: AppHandle,
    path: String,
    mode: ImportMode,
) -> CommandResult<TourImport> {
    let import = blocking_job(handle.clone(), move |app| {
        app.import_tour(Path::new(&path), mode)
    })
    .await?;
    crate::stats::refresh_in_background(&handle);
    Ok(import)
}

/// `local_offset_min`: minutes east of UTC of the computer's zone at the track's
/// start, for EXIF times that carry no offset.
#[tauri::command]
pub async fn tour_add_photos(
    handle: AppHandle,
    track: Uuid,
    paths: Vec<String>,
    local_offset_min: i32,
) -> CommandResult<AddedPhotos> {
    blocking_job(handle, move |app| {
        Ok(add_photos(app, track, &paths, local_offset_min))
    })
    .await
}

#[tauri::command]
pub async fn note_add(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    track: Uuid,
    section: Option<usize>,
    text: String,
) -> CommandResult<MediaDetail> {
    let _job = accounts.job();
    Ok(app.add_track_media(
        track,
        section,
        MediaInput {
            kind: MediaKind::Text,
            source: MediaSource::Typed,
            file: None,
            text: Some(text),
            time_ms: None,
            lat: None,
            lon: None,
        },
    )?)
}

#[tauri::command]
pub async fn media_set_text(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    id: Uuid,
    text: String,
) -> CommandResult<MediaDetail> {
    let _job = accounts.job();
    Ok(app.set_media_text(id, &text)?)
}

#[tauri::command]
pub async fn media_delete(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    id: Uuid,
) -> CommandResult<()> {
    let _job = accounts.job();
    Ok(media::delete_photo(&app, id)?)
}

#[tauri::command]
pub async fn media_delete_audio(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    id: Uuid,
) -> CommandResult<MediaDetail> {
    let _job = accounts.job();
    Ok(app.delete_media_audio(id)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_app::{AppListener, RecordingStatus};
    use core_location::{Fix, SourceStatus};
    use std::path::PathBuf;
    use std::sync::Arc;

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk><trkseg>
        <trkpt lat="47.0" lon="11.0"><time>2027-01-15T08:00:00Z</time></trkpt>
        <trkpt lat="47.001" lon="11.0"><time>2027-01-15T08:01:00Z</time></trkpt>
        </trkseg></trk></gpx>"#;

    fn fixture(name: &str) -> String {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/tours/src");
        dir.join(name).to_string_lossy().into_owned()
    }

    fn open(name: &str) -> (App, Uuid) {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("base-tours-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
        let track = app
            .import_gpx(GPX, Some(core_track::Activity::Hike))
            .unwrap()[0]
            .id;
        (app, track)
    }

    #[test]
    fn a_failing_photo_keeps_the_others() {
        let (app, track) = open("partial");
        let paths = [fixture("a.jpg"), fixture("missing.jpg"), fixture("b.jpg")];
        let result = add_photos(&app, track, &paths, 0);
        assert_eq!(result.added.len(), 2);
        assert_eq!(result.failed, [paths[1].clone()]);
        assert_eq!(app.track_detail(track).unwrap().media.len(), 2);
    }

    #[test]
    fn every_failing_photo_is_named() {
        let (app, track) = open("all-fail");
        let paths = [fixture("missing.jpg"), fixture("voice.m4a")];
        let result = add_photos(&app, track, &paths, 0);
        assert!(result.added.is_empty());
        assert_eq!(result.failed, paths);
        let none = add_photos(&app, track, &[], 0);
        assert!(none.added.is_empty() && none.failed.is_empty());
        let unknown = add_photos(&app, Uuid::now_v7(), &[fixture("a.jpg")], 0);
        assert_eq!(unknown.failed, [fixture("a.jpg")]);
    }
}
