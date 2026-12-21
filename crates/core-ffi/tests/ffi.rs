//! The core as the mobile apps see it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use outdoor_core::{
    CoreApp, CoreError, CoreListener, FixInput, GuidanceInfo, LegInput, MediaInput, RecordingInfo,
    RestSettings, plan_add_waypoint, plan_empty,
};

struct Quiet;
impl CoreListener for Quiet {
    fn on_error(&self, _message: String) {}
    fn on_region_progress(&self, _region: String, _done: u64, _total: u64) {}
    fn on_recording(&self, _status: RecordingInfo) {}
    fn on_guidance(&self, _status: Option<GuidanceInfo>) {}
    fn on_sync(&self, _status: outdoor_core::SyncInfo) {}
    fn on_tours_changed(&self, _tracks: Vec<String>) {}
    fn on_routes_changed(&self, _routes: Vec<String>) {}
    fn on_pack_changed(&self) {}
    fn on_messages_changed(&self) {}
    fn on_live(&self, _status: Option<outdoor_core::LiveInfo>, _ended: String) {}
    fn on_live_positions(&self) {}
    fn on_body_changed(&self) {}
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A fresh data directory and a copy of the `mini` fixture region beside it.
fn setup(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("core-ffi-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let data = base.join("data");
    let package = base.join("import/mini");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&package).unwrap();
    for entry in fs::read_dir(repo().join("fixtures/regions/mini")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), package.join(entry.file_name())).unwrap();
    }
    (data, package)
}

fn open(data: &Path) -> Arc<CoreApp> {
    CoreApp::open(data.display().to_string(), Arc::new(Quiet)).unwrap()
}

/// The slippy-map tile containing a position.
fn tile_of(lat: f64, lon: f64, z: u8) -> (u32, u32) {
    let n = f64::from(1u32 << z);
    let x = ((lon + 180.0) / 360.0 * n).floor();
    let lat = lat.to_radians();
    let y = ((1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * n).floor();
    (x as u32, y as u32)
}

#[test]
fn open_creates_database() {
    let (data, _) = setup("open");
    let core = open(&data);
    assert!(data.join("outdoor.sqlite").is_file());
    let overview = core.overview().unwrap();
    assert!(overview.regions.is_empty());
    assert_eq!(overview.bounds, None);
}

#[test]
fn install_local_then_overview() {
    let (data, package) = setup("install");
    let core = open(&data);
    let region = core
        .install_local_region(package.display().to_string())
        .unwrap();
    assert_eq!(region.id, "mini");
    assert_eq!(region.name, "Sylvenstein (Test)");
    assert_eq!(region.version, "202611130000");
    let overview = core.overview().unwrap();
    assert_eq!(overview.regions.len(), 1);
    assert_eq!(overview.bounds, Some(vec![11.54, 47.57, 11.56, 47.58]));
    assert!(overview.attribution.contains(&"© OpenMapTiles".to_string()));
}

#[test]
fn tile_inside_and_outside() {
    let (data, package) = setup("tile");
    let core = open(&data);
    core.install_local_region(package.display().to_string())
        .unwrap();
    let (x, y) = tile_of(47.575, 11.55, 12);
    let tile = core
        .tile(format!("/basemap/12/{x}/{y}"))
        .unwrap()
        .expect("tile inside mini");
    assert!(!tile.data.is_empty());
    assert_eq!(tile.mime, "application/x-protobuf");
    // Tile 0/0/0 covers the whole world, mini included; take one far away.
    let (x, y) = tile_of(0.0, 0.0, 12);
    assert!(core.tile(format!("/basemap/12/{x}/{y}")).unwrap().is_none());
    match core.tile("/nope/1/2/3".into()) {
        Err(CoreError::Failed { code, .. }) => assert_eq!(code, "tile_path"),
        other => panic!("expected tile_path error, got {other:?}"),
    }
}

#[test]
fn style_has_tiles_base() {
    let (data, package) = setup("style");
    let core = open(&data);
    core.install_local_region(package.display().to_string())
        .unwrap();
    let json = fs::read_to_string(repo().join("styles/topo-summer.json")).unwrap();
    let style = core
        .offline_style(json, "outdoor-tiles://localhost/".into(), false)
        .unwrap();
    assert!(style.contains("outdoor-tiles://localhost/basemap/"));
    let parsed: serde_json::Value = serde_json::from_str(&style).unwrap();
    assert!(parsed["sources"].get("contours").is_none());
}

#[test]
fn style_can_be_dark() {
    let (data, package) = setup("dark-style");
    let core = open(&data);
    core.install_local_region(package.display().to_string())
        .unwrap();
    let json = fs::read_to_string(repo().join("styles/topo-summer.json")).unwrap();
    let template: serde_json::Value = serde_json::from_str(&json).unwrap();
    let background =
        |style: &serde_json::Value| style["layers"][0]["paint"]["background-color"].clone();
    let light: serde_json::Value = serde_json::from_str(
        &core
            .offline_style(json.clone(), "outdoor-tiles://localhost/".into(), false)
            .unwrap(),
    )
    .unwrap();
    let dark: serde_json::Value = serde_json::from_str(
        &core
            .offline_style(json, "outdoor-tiles://localhost/".into(), true)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(background(&light), background(&template));
    assert_eq!(background(&dark), "#000000");
}

#[test]
fn style_uses_contour_tiles_when_installed() {
    let (data, package) = setup("contours");
    let core = open(&data);
    let json = fs::read_to_string(repo().join("styles/topo-summer.json")).unwrap();
    core.install_local_region(package.display().to_string())
        .unwrap();
    let plain: serde_json::Value = serde_json::from_str(
        &core
            .offline_style(json.clone(), "outdoor-tiles://localhost/".into(), false)
            .unwrap(),
    )
    .unwrap();
    assert!(plain["sources"].get("contours").is_none());

    // A second region, with contour lines (fixture `mini-contours`).
    let with_contours = data.parent().unwrap().join("import/mini-contours");
    fs::create_dir_all(&with_contours).unwrap();
    for entry in fs::read_dir(repo().join("fixtures/regions/mini-contours")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), with_contours.join(entry.file_name())).unwrap();
    }
    core.install_local_region(with_contours.display().to_string())
        .unwrap();

    let style: serde_json::Value = serde_json::from_str(
        &core
            .offline_style(json, "outdoor-tiles://localhost/".into(), false)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        style["sources"]["contours"]["tiles"][0],
        "outdoor-tiles://localhost/contours/{z}/{x}/{y}"
    );
}

fn fix(i: i64) -> FixInput {
    FixInput {
        lat: 47.572 + i as f64 * 0.0002,
        lon: 11.543 + i as f64 * 0.0002,
        ele: Some(800.0 + i as f64),
        time_ms: 1_700_000_000_000 + i * 4000,
        h_accuracy_m: Some(5.0),
        speed_mps: Some(1.4),
        course_deg: Some(45.0),
    }
}

#[test]
fn recording_round_trip_over_ffi() {
    let (data, _) = setup("recording");
    let core = open(&data);
    let started = core.start_recording("hike".into()).unwrap();
    assert_eq!(started.phase, "recording");
    assert_eq!(started.activity.as_deref(), Some("hike"));
    for i in 0..20 {
        core.handle_fix(fix(i));
    }
    let status = core.recording_status();
    assert_eq!(status.phase, "recording");
    assert!(status.distance_m > 100.0, "{status:?}");
    assert_eq!(
        core.recording_line().iter().map(Vec::len).sum::<usize>(),
        20
    );
    let summary = core.stop_recording().unwrap().unwrap();
    assert_eq!(summary.activity, "hike");
    let tracks = core.list_tracks().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].id, summary.id);
    let view = core.track_detail(summary.id.clone()).unwrap();
    assert_eq!(view.segments.iter().map(Vec::len).sum::<usize>(), 20);
    assert!(view.elapsed_s > 70.0);
    core.rename_track(summary.id.clone(), "Morning".into())
        .unwrap();
    assert_eq!(
        core.list_tracks().unwrap()[0].name.as_deref(),
        Some("Morning")
    );
    assert!(
        core.export_track_gpx(summary.id.clone())
            .unwrap()
            .contains("<trkpt")
    );
    core.delete_track(summary.id).unwrap();
    assert!(core.list_tracks().unwrap().is_empty());
}

#[test]
fn unknown_activity_is_an_error() {
    let (data, _) = setup("activity");
    let core = open(&data);
    let code = core
        .start_recording("swim".into())
        .unwrap_err()
        .code()
        .to_owned();
    assert_eq!(code, "unknown_activity");
    assert_eq!(core.recording_status().phase, "idle");
}

#[derive(Default)]
struct Counting {
    recording: Mutex<u32>,
    guidance: Mutex<Vec<Option<String>>>,
    body: Mutex<u32>,
}

impl CoreListener for Counting {
    fn on_error(&self, _message: String) {}
    fn on_region_progress(&self, _region: String, _done: u64, _total: u64) {}
    fn on_recording(&self, _status: RecordingInfo) {
        *self.recording.lock().unwrap() += 1;
    }
    fn on_guidance(&self, status: Option<GuidanceInfo>) {
        self.guidance.lock().unwrap().push(status.map(|s| s.phase));
    }
    fn on_sync(&self, _status: outdoor_core::SyncInfo) {}
    fn on_tours_changed(&self, _tracks: Vec<String>) {}
    fn on_routes_changed(&self, _routes: Vec<String>) {}
    fn on_pack_changed(&self) {}
    fn on_messages_changed(&self) {}
    fn on_live(&self, _status: Option<outdoor_core::LiveInfo>, _ended: String) {}
    fn on_live_positions(&self) {}
    fn on_body_changed(&self) {
        *self.body.lock().unwrap() += 1;
    }
}

#[test]
fn listener_gets_recording_and_guidance() {
    let (data, package) = setup("listener");
    let listener = Arc::new(Counting::default());
    let core = CoreApp::open(data.display().to_string(), listener.clone()).unwrap();
    core.install_local_region(package.display().to_string())
        .unwrap();
    let waypoints = [fix(0), fix(10)].map(|f| outdoor_core::LatLon {
        lat: f.lat,
        lon: f.lon,
    });
    let request = waypoints.iter().fold(plan_empty(), |request, at| {
        plan_add_waypoint(
            request,
            *at,
            LegInput {
                profile: "manual".into(),
                options: Vec::new(),
            },
        )
    });
    core.plan_route(request).unwrap();

    core.start_recording("hike".into()).unwrap();
    for i in 0..5 {
        core.handle_fix(fix(i));
    }
    assert!(*listener.recording.lock().unwrap() > 0);
    // A recording does not start the guidance; it is started on its own.
    assert!(core.guidance_status().is_none());
    core.start_guidance().unwrap();
    assert!(core.guidance_status().is_some());
    assert!(
        listener
            .guidance
            .lock()
            .unwrap()
            .iter()
            .any(Option::is_some)
    );

    core.stop_guidance();
    assert_eq!(core.guidance_status(), None);
    assert_eq!(listener.guidance.lock().unwrap().last(), Some(&None));
}

/// A fix at second `t`, `north_m` north of the start.
fn bike_fix(north_m: f64, t: i64) -> FixInput {
    FixInput {
        lat: 47.572 + north_m / 111_195.08,
        lon: 11.543,
        ele: Some(800.0 + north_m / 10.0),
        time_ms: 1_700_000_000_000 + t * 1000,
        h_accuracy_m: Some(5.0),
        speed_mps: None,
        course_deg: None,
    }
}

/// Rides 10 s at 5 m/s, stands 6 min, rides on 20 s.
fn ride_rest_ride(core: &CoreApp) -> RecordingInfo {
    for t in 0..=10 {
        core.handle_fix(bike_fix(t as f64 * 5.0, t));
    }
    for t in 11..=370 {
        core.handle_fix(bike_fix(50.0, t));
    }
    let resting = core.recording_status();
    for k in 1..=20 {
        core.handle_fix(bike_fix(50.0 + k as f64 * 5.0, 370 + k));
    }
    resting
}

#[test]
fn recording_info_has_resting() {
    let (data, _) = setup("resting");
    let core = open(&data);
    core.set_rest_detection(Some(RestSettings {
        dwell_s: 300,
        radius_m: 50.0,
    }));
    assert!(!core.start_recording("bike".into()).unwrap().resting);
    assert!(ride_rest_ride(&core).resting);
    assert!(!core.recording_status().resting);
    let switched = core.switch_recording_activity("hike".into()).unwrap();
    assert_eq!(switched.activity.as_deref(), Some("hike"));
    let code = core
        .switch_recording_activity("swim".into())
        .unwrap_err()
        .code()
        .to_owned();
    assert_eq!(code, "unknown_activity");

    core.set_rest_detection(None);
    core.stop_recording().unwrap();
    core.start_recording("bike".into()).unwrap();
    assert!(!ride_rest_ride(&core).resting, "turned off again");
}

#[test]
fn unusable_rest_settings_turn_detection_off() {
    for (name, dwell_s, radius_m) in [
        ("rest-zero-time", 0, 50.0),
        ("rest-zero-radius", 300, 0.0),
        ("rest-negative", 300, -5.0),
        ("rest-nan", 300, f64::NAN),
    ] {
        let (data, _) = setup(name);
        let core = open(&data);
        core.set_rest_detection(Some(RestSettings { dwell_s, radius_m }));
        core.start_recording("bike".into()).unwrap();
        assert!(!ride_rest_ride(&core).resting, "{name}");
        assert!(!core.recording_status().resting, "{name}");
    }
}

#[test]
fn track_view_has_sections() {
    let (data, _) = setup("sections");
    let core = open(&data);
    core.set_rest_detection(Some(RestSettings {
        dwell_s: 300,
        radius_m: 50.0,
    }));
    core.start_recording("bike".into()).unwrap();
    ride_rest_ride(&core);
    let id = core.stop_recording().unwrap().unwrap().id;
    let view = core.track_detail(id.clone()).unwrap();
    let sections = &view.sections;
    assert_eq!(sections.len(), 3);
    assert_eq!(
        sections.iter().map(|s| s.index).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert_eq!(
        sections.iter().map(|s| s.rest).collect::<Vec<_>>(),
        [false, true, false]
    );
    assert!(sections.iter().all(|s| s.activity == "bike"));
    let (first, rest) = (&sections[0], &sections[1]);
    assert_eq!(first.start_ms, 1_700_000_000_000);
    assert_eq!(first.end_ms, rest.start_ms);
    assert!(rest.end_ms - rest.start_ms > 50_000, "{rest:?}");
    assert_eq!(
        (rest.distance_m, rest.moving_s, rest.ascent_m),
        (0.0, 0.0, None)
    );
    assert!(first.distance_m > 30.0 && first.moving_s > 5.0, "{first:?}");
    assert!(first.ascent_m.is_some());
    let sum: f64 = sections.iter().map(|s| s.distance_m).sum();
    assert!((sum - view.summary.distance_m).abs() < 1e-6);

    let changed = core
        .set_section_activity(id.clone(), 2, "mtb".into())
        .unwrap();
    assert_eq!(changed.sections[2].activity, "mtb");
    assert_eq!(changed.summary.activity, "bike");
    let code = core
        .set_section_activity(id, 1, "hike".into())
        .unwrap_err()
        .code()
        .to_owned();
    assert_eq!(code, "invalid_section");
}

fn code(error: CoreError) -> String {
    error.code().to_owned()
}

#[test]
fn media_round_trip_through_ffi() {
    let (data, _) = setup("media");
    let core = open(&data);
    let dir = PathBuf::from(core.media_dir());
    assert_eq!(dir, data.join("media"));
    fs::write(dir.join("x.jpg"), b"jpeg").unwrap();
    core.start_recording("bike".into()).unwrap();
    for i in 0..3 {
        core.handle_fix(fix(i));
    }
    let photo = core
        .add_recording_media(
            "photo".into(),
            "camera".into(),
            Some("media/x.jpg".into()),
            None,
        )
        .unwrap();
    assert_eq!(photo.section, Some(0));
    assert_eq!(
        (photo.kind.as_str(), photo.source.as_str()),
        ("photo", "camera")
    );
    assert_eq!(photo.file.as_deref(), Some("media/x.jpg"));
    assert_eq!((photo.lat, photo.lon), (Some(fix(2).lat), Some(fix(2).lon)));
    assert!(!photo.transcribed);
    let id = core.stop_recording().unwrap().unwrap().id;

    let note = core
        .add_track_media(
            id.clone(),
            None,
            MediaInput {
                kind: "text".into(),
                source: "typed".into(),
                file: None,
                text: Some("Gipfel".into()),
                time_ms: None,
                lat: None,
                lon: None,
            },
        )
        .unwrap();
    assert_eq!(note.section, None);
    assert_eq!(note.time_ms, Some(fix(0).time_ms));
    let edited = core
        .set_media_text(note.id.clone(), "Hütte".into())
        .unwrap();
    assert_eq!(edited.text.as_deref(), Some("Hütte"));
    assert!(edited.updated_ms >= note.updated_ms);

    let view = core.track_detail(id.clone()).unwrap();
    assert_eq!(view.media.len(), 2);
    assert!(view.media.contains(&photo));
    core.delete_media(photo.id.clone()).unwrap();
    assert!(!dir.join("x.jpg").exists());
    assert_eq!(core.track_detail(id).unwrap().media.len(), 1);
    assert_eq!(
        code(core.set_media_transcript(note.id, "x".into()).unwrap_err()),
        "invalid_media"
    );
}

#[test]
fn unknown_kind_has_code() {
    let (data, _) = setup("media-kind");
    let core = open(&data);
    core.start_recording("bike".into()).unwrap();
    let error = core
        .add_recording_media("video".into(), "camera".into(), None, None)
        .unwrap_err();
    assert_eq!(code(error), "unknown_media_kind");
    let error = core
        .add_recording_media("text".into(), "keyboard".into(), None, Some("x".into()))
        .unwrap_err();
    assert_eq!(code(error), "unknown_media_source");
    let error = core
        .add_recording_media(
            "photo".into(),
            "camera".into(),
            Some("media/fehlt.jpg".into()),
            None,
        )
        .unwrap_err();
    assert_eq!(code(error), "media_file");
}

#[test]
fn bad_media_id_has_code() {
    let (data, _) = setup("media-id");
    let core = open(&data);
    assert_eq!(
        code(core.delete_media("kein-id".into()).unwrap_err()),
        "media_id"
    );
    assert_eq!(
        code(
            core.set_media_text("kein-id".into(), "x".into())
                .unwrap_err()
        ),
        "media_id"
    );
}

#[test]
fn export_tour_through_ffi() {
    let (data, _) = setup("export");
    let core = open(&data);
    fs::write(data.join("media").join("x.jpg"), b"jpeg").unwrap();
    core.start_recording("bike".into()).unwrap();
    for i in 0..3 {
        core.handle_fix(fix(i));
    }
    core.add_recording_media(
        "photo".into(),
        "camera".into(),
        Some("media/x.jpg".into()),
        None,
    )
    .unwrap();
    let id = core.stop_recording().unwrap().unwrap().id;
    let path = data.join("tour.zip");
    core.export_tour(id, path.display().to_string(), 60)
        .unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("tour.json"));
}

#[test]
fn export_bad_id_has_code() {
    let (data, _) = setup("export-id");
    let core = open(&data);
    let path = data.join("tour.zip").display().to_string();
    assert_eq!(
        code(core.export_tour("kein-id".into(), path, 0).unwrap_err()),
        "track_id"
    );
}

#[test]
fn track_detail_carries_speeds() {
    let (data, _) = setup("speeds");
    let core = open(&data);
    core.start_recording("hike".into()).unwrap();
    // The fixes move 6.7 m/s; their reported speed says so too.
    for i in 0..20 {
        core.handle_fix(FixInput {
            speed_mps: Some(7.0),
            ..fix(i)
        });
    }
    let id = core.stop_recording().unwrap().unwrap().id;
    let view = core.track_detail(id).unwrap();
    let avg = view.avg_moving_speed_mps.unwrap();
    let expected = view.summary.distance_m / view.summary.moving_s;
    assert!(
        (avg - expected).abs() <= expected * 0.01,
        "{avg} vs {expected}"
    );
    assert!(view.max_speed_mps.unwrap() >= avg, "{view:?}");

    // A tour without points, only a note, has no speeds.
    core.start_recording("hike".into()).unwrap();
    core.add_recording_media("text".into(), "typed".into(), None, Some("Gipfel".into()))
        .unwrap();
    let id = core.stop_recording().unwrap().unwrap().id;
    let view = core.track_detail(id).unwrap();
    assert_eq!(view.avg_moving_speed_mps, None);
    assert_eq!(view.max_speed_mps, None);
}

fn body_fields(weight: f64) -> outdoor_core::BodyFieldsInfo {
    outdoor_core::BodyFieldsInfo {
        sex: "female".into(),
        birth_year: Some(1990),
        height_cm: Some(168.0),
        bike_kg: 14.0,
        weight_kg: Some(weight),
    }
}

const TODAY_MS: i64 = 1_700_000_000_000;

#[test]
fn body_round_trip() {
    let (data, _) = setup("body-round");
    let core = open(&data);
    let empty = core.body_state().unwrap();
    assert_eq!(empty.fields, None);
    assert!(!empty.complete);

    let saved = core.body_save(body_fields(64.0), TODAY_MS).unwrap();
    assert!(saved.complete);
    assert_eq!(saved.fields, Some(body_fields(64.0)));
    assert_eq!(core.body_state().unwrap(), saved);
}

#[test]
fn body_without_an_account_stays_on_the_device() {
    let (data, _) = setup("body-device");
    let core = open(&data);
    let saved = core.body_save(body_fields(64.0), TODAY_MS).unwrap();
    assert_eq!(saved.sync, "device_only");
    assert_eq!(core.body_state().unwrap().sync, "device_only");
}

#[test]
fn body_error_keeps_its_code_and_hides_the_value() {
    let (data, _) = setup("body-error");
    let core = open(&data);
    let fields = outdoor_core::BodyFieldsInfo {
        height_cm: Some(30.0),
        ..body_fields(64.0)
    };
    let error = core.body_save(fields, TODAY_MS).unwrap_err();
    assert_eq!(error.code(), "body_height");
    assert!(!error.to_string().contains("30"), "{error}");
    assert_eq!(core.body_state().unwrap().fields, None);
}

#[test]
fn body_rejects_an_unknown_sex() {
    let (data, _) = setup("body-sex");
    let core = open(&data);
    let fields = outdoor_core::BodyFieldsInfo {
        sex: "robot".into(),
        ..body_fields(64.0)
    };
    assert_eq!(
        core.body_save(fields, TODAY_MS).unwrap_err().code(),
        "bad_input"
    );
    assert_eq!(core.body_state().unwrap().fields, None);
}

/// A finished bike tour of 30 s at 5 m/s.
fn bike_tour(core: &CoreApp) -> String {
    core.start_recording("bike".into()).unwrap();
    for t in 0..=30 {
        core.handle_fix(bike_fix(t as f64 * 5.0, t));
    }
    core.stop_recording().unwrap().unwrap().id
}

#[test]
fn track_detail_carries_energy() {
    let (data, _) = setup("energy");
    let core = open(&data);
    let id = bike_tour(&core);

    let without = core.track_detail(id.clone()).unwrap().energy;
    assert_eq!(without.status, "no_body");
    assert_eq!(without.net_kcal, None);
    assert_eq!(without.net_kj, None);
    assert_eq!(without.gross_kcal, None);
    assert!(without.sections.iter().all(Option::is_none));
    assert!(without.asks_load);

    core.body_save(body_fields(64.0), TODAY_MS).unwrap();
    let energy = core.track_detail(id).unwrap().energy;
    assert_eq!(energy.status, "value", "{energy:?}");
    assert!(energy.net_kcal.unwrap() > 0.0);
    assert!(energy.asks_load);
    assert_eq!(energy.load_activity.as_deref(), Some("bike"));
}

#[test]
fn extra_load_raises_the_energy() {
    let (data, _) = setup("extra-load");
    let core = open(&data);
    let id = bike_tour(&core);
    core.body_save(body_fields(64.0), TODAY_MS).unwrap();
    let plain = core.track_detail(id.clone()).unwrap().energy;
    assert_eq!(plain.extra_load_g, None);

    let loaded = core.set_track_extra_load(id.clone(), Some(10_000)).unwrap();
    assert_eq!(loaded.extra_load_g, Some(10_000));
    assert!(loaded.net_kj.unwrap() > plain.net_kj.unwrap());
    assert_eq!(
        core.track_detail(id.clone()).unwrap().energy.net_kj,
        loaded.net_kj
    );

    let error = core
        .set_track_extra_load(id.clone(), Some(100_001))
        .unwrap_err();
    assert_eq!(error.code(), "body_extra_load");
    assert_eq!(
        core.track_detail(id.clone()).unwrap().energy.net_kj,
        loaded.net_kj
    );

    let back = core.set_track_extra_load(id, None).unwrap();
    assert_eq!(back.extra_load_g, None);
    assert_eq!(back.net_kj, plain.net_kj);
    assert_eq!(back.net_kcal, plain.net_kcal);
}

#[test]
fn listener_hears_body_changes() {
    let (data, _) = setup("body-listener");
    let listener = Arc::new(Counting::default());
    let core = CoreApp::open(data.display().to_string(), listener.clone()).unwrap();
    core.body_save(body_fields(64.0), TODAY_MS).unwrap();
    assert_eq!(*listener.body.lock().unwrap(), 1);
    core.body_save(body_fields(64.0), TODAY_MS).unwrap();
    assert_eq!(*listener.body.lock().unwrap(), 1);
    core.body_save(body_fields(70.0), TODAY_MS).unwrap();
    assert_eq!(*listener.body.lock().unwrap(), 2);
}
