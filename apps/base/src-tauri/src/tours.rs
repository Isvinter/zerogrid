//! Tauri commands of the tours section: importing tour packages from Trail,
//! adding photos from disk, notes, the text and audio of media, and the sport
//! of a tour and of its sections.

use std::path::Path;

use core_app::{App, AppError, ImportMode, MediaDetail, MediaInput, TourImport, TrackDetail};
use core_storage::{MediaKind, MediaSource};
use core_track::Activity;
use serde::Serialize;
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::account::Accounts;
use crate::commands::{blocking_job, blocking_job_of};
use crate::error::CommandResult;
use crate::media;
use crate::photo_labels::commands::read_tours_in_background;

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

/// Gives every section of the tour but the rests the sport `activity`.
fn set_activity(app: &App, id: Uuid, activity: Activity) -> Result<TrackDetail, AppError> {
    app.set_track_activity(id, activity)?;
    app.track_detail(id)
}

/// Sets the extra load of a tour in grams (`None` for none); the detail
/// carries the energy again.
fn set_extra_load(app: &App, id: Uuid, grams: Option<u32>) -> Result<TrackDetail, AppError> {
    app.set_tour_extra_load(id, grams)?;
    app.track_detail(id)
}

fn set_section_activity(
    app: &App,
    id: Uuid,
    index: usize,
    activity: Activity,
) -> Result<TrackDetail, AppError> {
    app.set_section_activity(id, index, activity)
}

/// Imports the tour package (ZIP) at `path`.
#[tauri::command]
pub async fn tour_import(
    handle: AppHandle,
    path: String,
    mode: ImportMode,
    account: Option<Uuid>,
) -> CommandResult<TourImport> {
    let import = blocking_job_of(handle.clone(), account, move |app| {
        app.import_tour(Path::new(&path), mode)
    })
    .await?;
    crate::stats::refresh_in_background(&handle);
    read_tours_in_background(&handle);
    Ok(import)
}

/// Changes the sport of the whole tour; the values are computed anew, and the
/// background refresh then brings back the terrain values.
#[tauri::command]
pub async fn track_set_activity(
    handle: AppHandle,
    id: Uuid,
    activity: Activity,
) -> CommandResult<TrackDetail> {
    let detail = blocking_job(handle.clone(), move |app| set_activity(app, id, activity)).await?;
    crate::stats::refresh_in_background(&handle);
    Ok(detail)
}

/// Sets the extra load carried on a tour (`None` or 0 for none).
#[tauri::command]
pub async fn track_set_extra_load(
    handle: AppHandle,
    id: Uuid,
    grams: Option<u32>,
) -> CommandResult<TrackDetail> {
    blocking_job(handle, move |app| set_extra_load(app, id, grams)).await
}

/// Changes the sport of one section, which must not be a rest.
#[tauri::command]
pub async fn track_set_section_activity(
    handle: AppHandle,
    id: Uuid,
    index: usize,
    activity: Activity,
) -> CommandResult<TrackDetail> {
    let detail = blocking_job(handle.clone(), move |app| {
        set_section_activity(app, id, index, activity)
    })
    .await?;
    crate::stats::refresh_in_background(&handle);
    Ok(detail)
}

/// `local_offset_min`: minutes east of UTC of the computer's zone at the track's
/// start, for EXIF times that carry no offset.
#[tauri::command]
pub async fn tour_add_photos(
    handle: AppHandle,
    track: Uuid,
    paths: Vec<String>,
    local_offset_min: i32,
    account: Option<Uuid>,
) -> CommandResult<AddedPhotos> {
    let added = blocking_job_of(handle.clone(), account, move |app| {
        Ok(add_photos(app, track, &paths, local_offset_min))
    })
    .await?;
    read_tours_in_background(&handle);
    Ok(added)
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
    let _alone = crate::whisper::writing_text();
    Ok(app.set_media_text(id, &text)?)
}

#[tauri::command]
pub async fn media_delete(
    handle: AppHandle,
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    id: Uuid,
) -> CommandResult<()> {
    {
        let _job = accounts.job();
        media::delete_photo(&app, id)?;
    }
    // The faces on it go too.
    read_tours_in_background(&handle);
    Ok(())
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

    /// A hike in two sections.
    const TWO_SECTIONS: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk><trkseg>
        <trkpt lat="47.0" lon="11.0"><ele>900</ele><time>2027-01-15T08:00:00Z</time></trkpt>
        <trkpt lat="47.001" lon="11.0"><ele>910</ele><time>2027-01-15T08:01:00Z</time></trkpt>
        <trkpt lat="47.002" lon="11.0"><ele>920</ele><time>2027-01-15T08:02:00Z</time></trkpt>
        </trkseg><trkseg>
        <trkpt lat="47.002" lon="11.001"><ele>920</ele><time>2027-01-15T08:30:00Z</time></trkpt>
        <trkpt lat="47.003" lon="11.001"><ele>930</ele><time>2027-01-15T08:31:00Z</time></trkpt>
        </trkseg></trk></gpx>"#;

    fn two_sections(name: &str) -> (App, Uuid, PathBuf) {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("base-tours-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("outdoor.sqlite");
        let app = App::open(&db, Arc::new(Quiet)).unwrap();
        let track = app
            .import_gpx(TWO_SECTIONS, Some(core_track::Activity::Hike))
            .unwrap()[0]
            .id;
        (app, track, db)
    }

    /// The stored section values name the sports given.
    fn stored_sports(detail: &core_app::TrackDetail) -> Vec<core_track::Activity> {
        let sections = detail.record.sections.as_ref().expect("section values");
        sections.sections.iter().map(|s| s.activity).collect()
    }

    #[test]
    fn set_section_activity_changes_one_section() {
        use core_track::Activity::{Bike, Hike};
        let (app, track, _) = two_sections("one-section");
        assert_eq!(app.track_detail(track).unwrap().sections.len(), 2);

        let detail = set_section_activity(&app, track, 1, Bike).unwrap();

        let sports: Vec<_> = detail.sections.iter().map(|s| s.activity).collect();
        assert_eq!(sports, [Hike, Bike]);
        assert_eq!(stored_sports(&detail), [Hike, Bike], "values computed anew");
        assert_eq!(detail, app.track_detail(track).unwrap());
    }

    #[test]
    fn set_activity_changes_all_but_rests() {
        use core_track::Activity::{Bike, SkiTour};
        let (app, track, _) = two_sections("all-sections");
        set_section_activity(&app, track, 0, Bike).unwrap();

        let detail = set_activity(&app, track, SkiTour).unwrap();

        assert_eq!(detail.record.activity, SkiTour);
        let sports: Vec<_> = detail.sections.iter().map(|s| s.activity).collect();
        assert_eq!(sports, [SkiTour, SkiTour]);
        assert_eq!(stored_sports(&detail), [SkiTour, SkiTour]);
        assert_eq!(detail, app.track_detail(track).unwrap());
    }

    #[test]
    fn a_flight_refuses() {
        let (app, _, _) = two_sections("flight");
        let igc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/flights/sky.igc");
        app.import_flight(&igc, core_app::FlightMode::Default)
            .unwrap();
        let flight = app
            .list_tracks()
            .unwrap()
            .into_iter()
            .find(|t| t.activity == core_track::Activity::Flight)
            .unwrap()
            .id;

        let code = |r: Result<core_app::TrackDetail, AppError>| {
            r.err().map(|e| crate::error::CommandError::from(e).code)
        };
        let hike = core_track::Activity::Hike;
        assert_eq!(
            code(set_activity(&app, flight, hike)),
            Some("flight_activity")
        );
        assert_eq!(
            code(set_section_activity(&app, flight, 0, hike)),
            Some("flight_activity")
        );
    }

    #[test]
    fn set_extra_load_returns_the_detail_with_energy() {
        let (app, track, _) = two_sections("extra-load");

        let detail = set_extra_load(&app, track, Some(5000)).unwrap();

        assert_eq!(detail.record.extra_load_g, Some(5000));
        assert_eq!(detail.energy.extra_load_g, Some(5000));
        assert_eq!(detail, app.track_detail(track).unwrap());
        let cleared = set_extra_load(&app, track, None).unwrap();
        assert_eq!(cleared.energy.extra_load_g, None);
    }

    #[test]
    fn set_extra_load_of_a_flight_refuses() {
        let (app, _, _) = two_sections("extra-load-flight");
        let igc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/flights/sky.igc");
        app.import_flight(&igc, core_app::FlightMode::Default)
            .unwrap();
        let flight = app
            .list_tracks()
            .unwrap()
            .into_iter()
            .find(|t| t.activity == core_track::Activity::Flight)
            .unwrap()
            .id;

        let error = set_extra_load(&app, flight, Some(1000)).unwrap_err();

        assert_eq!(
            crate::error::CommandError::from(error).code,
            "flight_activity"
        );
    }

    #[test]
    fn a_tour_without_its_points_says_so() {
        use crate::account::tests::{ALEX, with_account};
        let (app, dir) = with_account("tours-no-points", "correct horse battery");
        app.unlock(ALEX, "correct horse battery").unwrap();
        let track = app
            .import_gpx(TWO_SECTIONS, Some(core_track::Activity::Hike))
            .unwrap()[0]
            .id;
        // As after a sync round that could not fetch the points of the tour.
        let mut storage = core_storage::Storage::open(&dir.join("outdoor.sqlite")).unwrap();
        storage.set_scope(core_storage::Scope::Owner(ALEX));
        storage
            .put_sync_file(&core_storage::SyncFile {
                item: track,
                role: core_sync::items::ROLE_POINTS.to_owned(),
                sha256: [0; 32],
                size: 1,
                held: false,
                at_server: true,
                wanted: 1,
                failed: false,
            })
            .unwrap();
        assert!(!app.track_detail(track).unwrap().points_here);

        let code = |r: Result<core_app::TrackDetail, AppError>| {
            r.err().map(|e| crate::error::CommandError::from(e).code)
        };
        let bike = core_track::Activity::Bike;
        assert_eq!(
            code(set_activity(&app, track, bike)),
            Some("not_fetched_yet")
        );
        assert_eq!(
            code(set_section_activity(&app, track, 0, bike)),
            Some("not_fetched_yet")
        );
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
