#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod chat;
pub mod phone;
pub mod proxy;
pub mod rides;
pub mod sync;

use std::f64::consts::PI;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use zerogrid_server::Config;
use zerogrid_server::testing::{RunningServer, spawn};

use core_app::{App, AppListener, RecordingStatus};
use core_location::{Fix, SourceStatus};
use core_maps::{ArchiveInfo, TileType, write_archive};
use core_routing::LatLon;

pub struct Listener;

impl AppListener for Listener {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

pub const SIZE: usize = 64;
pub const Z: u8 = 12;
pub const X: u32 = 2179;
pub const Y: u32 = 1431;

/// Position of a pixel (0..SIZE) inside the elevation tile X/Y.
pub fn position(col: f64, row: f64) -> LatLon {
    let n = f64::from(1u32 << Z);
    let lon = (f64::from(X) + col / SIZE as f64) / n * 360.0 - 180.0;
    let lat = (PI * (1.0 - 2.0 * (f64::from(Y) + row / SIZE as f64) / n))
        .sinh()
        .atan()
        .to_degrees();
    LatLon { lat, lon }
}

/// A terrarium tile rising 2 m per pixel towards the east from 1000 m.
pub fn ramp_png() -> Vec<u8> {
    let mut rgb = Vec::with_capacity(SIZE * SIZE * 3);
    for _row in 0..SIZE {
        for col in 0..SIZE {
            let v = 1000.0 + 2.0 * (col as f64 + 0.5) + 32768.0;
            rgb.extend_from_slice(&[
                (v / 256.0) as u8,
                (v % 256.0) as u8,
                (v.fract() * 256.0) as u8,
            ]);
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, SIZE as u32, SIZE as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rgb).unwrap();
    writer.finish().unwrap();
    out
}

pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("core-app-routes-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn open(dir: &Path) -> App {
    open_with(dir, Arc::new(Listener))
}

/// Like [`open`], telling `listener` what happens. The app keeps no
/// request open at the server (`watch_wait` 0); only `sync_watch.rs` does.
pub fn open_with(dir: &Path, listener: Arc<dyn AppListener>) -> App {
    let app = App::open(&dir.join("app.sqlite"), listener).unwrap();
    let timing = core_app::testing::SyncTiming {
        watch_wait: std::time::Duration::ZERO,
        ..core_app::testing::SyncTiming::default()
    };
    core_app::testing::set_sync_timing(&app, timing);
    app
}

/// An app whose only region covers tile X/Y with the elevation ramp.
pub fn app_with_ramp(name: &str) -> App {
    open(&ramp_region(name, false))
}

/// Like [`app_with_ramp`], with a (dummy) routing file in the region, so that
/// a router given by `App::set_router_for_tests` is used there.
pub fn app_with_ramp_routing(name: &str) -> App {
    open(&ramp_region(name, true))
}

/// Like [`app_with_ramp_routing`], with routing data said to be built by
/// Valhalla `version` in the manifest.
#[allow(dead_code)]
pub fn app_with_ramp_valhalla(name: &str, version: &str) -> App {
    open(&ramp_region_with(name, true, Some(version)))
}

/// The app data directory of [`app_with_ramp_routing`], for opening the app
/// with [`open_with`] or opening it again.
pub fn ramp_routing_dir(name: &str) -> PathBuf {
    ramp_region(name, true)
}

fn ramp_region(name: &str, routing: bool) -> PathBuf {
    ramp_region_with(name, routing, None)
}

fn ramp_region_with(name: &str, routing: bool, valhalla: Option<&str>) -> PathBuf {
    let dir = temp_dir(name);
    let region = dir.join("regions/ramp");
    std::fs::create_dir_all(&region).unwrap();
    let (north_west, south_east) = (position(0.0, 0.0), position(SIZE as f64, SIZE as f64));
    let bounds = [
        north_west.lon,
        south_east.lat,
        south_east.lon,
        north_west.lat,
    ];
    let size = write_archive(
        &region.join("dem.pmtiles"),
        vec![(Z, X, Y, ramp_png())],
        &ArchiveInfo {
            tile_type: TileType::Png,
            bounds,
        },
    )
    .unwrap();
    let mut files =
        vec![serde_json::json!({ "name": "dem.pmtiles", "size": size, "sha256": "0".repeat(64) })];
    if routing {
        std::fs::write(region.join("routing.tar"), b"dummy").unwrap();
        files.push(
            serde_json::json!({ "name": "routing.tar", "size": 5, "sha256": "0".repeat(64) }),
        );
    }
    let mut manifest = serde_json::json!({
        "format": 1, "id": "ramp", "name": "Ramp", "bbox": bounds, "version": "1", "attribution": [],
        "files": files, "size": size,
    });
    if let Some(version) = valhalla {
        manifest["routing"] = serde_json::json!({ "valhalla": version, "max_mtb_scale": 2 });
    }
    std::fs::write(region.join("manifest.json"), manifest.to_string()).unwrap();
    dir
}

/// An app whose only region (`flat`) has a basemap and a (dummy) routing file
/// but no elevation data, covering the same ground as [`app_with_ramp`].
pub fn app_with_basemap_only(name: &str) -> App {
    let dir = temp_dir(name);
    let region = dir.join("regions/flat");
    std::fs::create_dir_all(&region).unwrap();
    let (north_west, south_east) = (position(0.0, 0.0), position(SIZE as f64, SIZE as f64));
    let bounds = [
        north_west.lon,
        south_east.lat,
        south_east.lon,
        north_west.lat,
    ];
    let size = write_archive(
        &region.join("basemap.pmtiles"),
        vec![(Z, X, Y, vec![0u8; 8])],
        &ArchiveInfo {
            tile_type: TileType::Mvt,
            bounds,
        },
    )
    .unwrap();
    std::fs::write(region.join("routing.tar"), b"dummy").unwrap();
    let manifest = serde_json::json!({
        "format": 1, "id": "flat", "name": "Flat", "bbox": bounds, "version": "1", "attribution": [],
        "files": [
            { "name": "basemap.pmtiles", "size": size, "sha256": "0".repeat(64) },
            { "name": "routing.tar", "size": 5, "sha256": "0".repeat(64) },
        ],
        "size": size,
    });
    std::fs::write(region.join("manifest.json"), manifest.to_string()).unwrap();
    open(&dir)
}

/// An app with the `mini` region from the fixtures installed. Returns the
/// directory of the app data, too.
pub fn app_with_mini(name: &str) -> (App, PathBuf) {
    let dir = temp_dir(name);
    let package = dir.join("mini-package");
    std::fs::create_dir_all(&package).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/regions/mini");
    for entry in std::fs::read_dir(fixture).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), package.join(entry.file_name())).unwrap();
    }
    let app = open(&dir);
    app.install_local_region(&package).unwrap();
    (app, dir)
}

pub fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/regions/mini")
}

/// A server on a free port with its own library; returns it and its key.
pub fn server(name: &str) -> (RunningServer, String) {
    let key = zerogrid_server::new_key().unwrap();
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: temp_dir(&format!("{name}-library")),
        upload_key: key.clone(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: None,
        public_url: None,
        apple: None,
        calls: None,
    };
    (spawn(config).unwrap(), key)
}

/// Installs a copy of the mini fixture whose manifest is changed by `edit`.
pub fn install_mini(app: &App, dir: &Path, edit: impl FnOnce(&mut Value)) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let package = dir.join(format!("package-{}", NEXT.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&package).unwrap();
    for entry in std::fs::read_dir(fixture()).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, package.join(path.file_name().unwrap())).unwrap();
    }
    let manifest_path = package.join("manifest.json");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    edit(&mut manifest);
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    app.install_local_region(&package).unwrap();
}

pub fn install_mini_version(app: &App, dir: &Path, version: &str) {
    install_mini(app, dir, |manifest| manifest["version"] = version.into());
}

/// A port nothing listens on.
pub fn closed_port() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{address}/")
}

/// The password of the accounts made by [`join`].
pub const ACCOUNT_PASSWORD: &str = "correct horse";

/// A server with accounts, in a throwaway folder.
pub fn accounts_server(name: &str) -> RunningServer {
    let dir = temp_dir(&format!("{name}-accounts"));
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.join("data")),
        public_url: None,
        apple: None,
        calls: None,
    };
    spawn(config).unwrap()
}

/// Makes `login` a user of `server` and signs it in on `app`, which takes
/// over what has no owner yet.
pub fn join(app: &App, server: &RunningServer, login: &str) -> core_app::AccountInfo {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let accounts = server.accounts().unwrap();
    let code = accounts
        .add_user(login, login, i64::try_from(now).unwrap())
        .unwrap();
    app.set_account_server(&server.url).unwrap();
    let way = core_app::SignIn::Invite {
        code,
        password: ACCOUNT_PASSWORD.into(),
    };
    app.sign_in(way, "Base", true).unwrap()
}
