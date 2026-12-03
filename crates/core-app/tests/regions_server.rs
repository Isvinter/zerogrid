#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use common::{closed_port, install_mini, install_mini_version, open_with, server, temp_dir};
use core_app::{App, AppError, RegionState};
use zerogrid_server::testing::RunningServer;

const BASE_VERSION: &str = "202611130000";
const NEWER: &str = "202612010000";

fn fixtures() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/regions")
        .to_string_lossy()
        .into_owned()
}

fn phone(name: &str) -> App {
    open_with(
        &temp_dir(&format!("rs-{name}")),
        std::sync::Arc::new(common::Listener),
    )
}

/// A server holding region `id` in `version`, published from a throwaway app.
fn server_with(name: &str, id: &str, version: &str) -> RunningServer {
    let (server, key) = server(name);
    let dir = temp_dir(&format!("rs-{name}-publisher"));
    let publisher = common::open(&dir);
    install_mini(&publisher, &dir, |manifest| {
        manifest["id"] = id.into();
        manifest["version"] = version.into();
    });
    publisher.set_publish_target(&server.url, &key).unwrap();
    publisher
        .publish_region(id, false, &mut |_| {}, &AtomicBool::new(false))
        .unwrap();
    server
}

#[test]
fn server_only_region_is_available_and_installs_from_the_server() {
    let server = server_with("only", "mini-server", BASE_VERSION);
    let app = phone("only");
    app.set_catalog_source(&fixtures()).unwrap();
    app.set_server_source(&server.url).unwrap();

    let overview = app.regions().unwrap();
    assert_eq!(overview.server_source, server.url);
    assert_eq!(overview.server_error, None);
    assert_eq!(overview.catalog_error, None);
    let ids: Vec<_> = overview.regions.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["mini", "mini-server"]);
    assert!(
        overview
            .regions
            .iter()
            .all(|r| r.state == RegionState::Available)
    );

    let installed = app.install_region("mini-server").unwrap();
    assert_eq!(installed.manifest.id, "mini-server");
    let overview = app.regions().unwrap();
    let region = overview.regions.iter().find(|r| r.id == "mini-server");
    assert_eq!(region.unwrap().state, RegionState::Installed);
}

#[test]
fn newer_on_server_than_on_base_marks_update_and_installs_from_server() {
    let server = server_with("newer", "mini", NEWER);
    let dir = temp_dir("rs-newer-phone");
    let app = common::open(&dir);
    install_mini_version(&app, &dir, BASE_VERSION);
    app.set_catalog_source(&fixtures()).unwrap();
    app.set_server_source(&server.url).unwrap();

    let region = app.regions().unwrap().regions.remove(0);
    assert_eq!(region.state, RegionState::UpdateAvailable);
    assert_eq!(region.version, NEWER);
    assert_eq!(region.installed_version.as_deref(), Some(BASE_VERSION));

    let installed = app.install_region("mini").unwrap();
    assert_eq!(installed.manifest.version, NEWER);
    let region = app.regions().unwrap().regions.remove(0);
    assert_eq!(region.state, RegionState::Installed);
}

#[test]
fn base_down_lists_server_offers_with_catalog_error_set() {
    let server = server_with("base-down", "mini-server", BASE_VERSION);
    let app = phone("base-down");
    app.set_catalog_source(&closed_port()).unwrap();
    app.set_server_source(&server.url).unwrap();

    let overview = app.regions().unwrap();
    assert!(overview.catalog_error.is_some());
    assert_eq!(overview.server_error, None);
    assert_eq!(overview.regions.len(), 1);
    assert_eq!(overview.regions[0].id, "mini-server");
}

#[test]
fn server_down_lists_base_offers_with_server_error_set() {
    let app = phone("server-down");
    app.set_catalog_source(&fixtures()).unwrap();
    let down = closed_port();
    app.set_server_source(&down).unwrap();

    let overview = app.regions().unwrap();
    assert_eq!(overview.catalog_error, None);
    assert!(overview.server_error.is_some());
    assert_eq!(overview.server_source, down);
    assert_eq!(overview.regions.len(), 1);
    assert_eq!(overview.regions[0].id, "mini");
}

/// Answers every request with 404 and keeps the request lines.
fn fake_base() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = lines.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buffer = [0u8; 4096];
            let n = stream.read(&mut buffer).unwrap_or(0);
            let text = String::from_utf8_lossy(&buffer[..n]).into_owned();
            seen.lock()
                .unwrap()
                .push(text.lines().next().unwrap_or("").to_string());
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    (url, lines)
}

#[test]
fn routes_and_tour_sending_never_ask_the_server() {
    let server = server_with("never", "mini-server", BASE_VERSION);
    let (base_url, base_lines) = fake_base();

    // A phone that is paired with the fake Base and records a tour.
    let dir = temp_dir("rs-never-phone");
    {
        let mut storage = core_storage::Storage::open(&dir.join("app.sqlite")).unwrap();
        storage
            .save_paired_base(&core_storage::PairedBaseRow {
                base_id: uuid::Uuid::now_v7(),
                device_id: uuid::Uuid::now_v7(),
                key: [7; 32],
                address: base_url.clone(),
                paired_at: 0,
            })
            .unwrap();
    }
    let app = common::open(&dir);
    app.set_catalog_source(&base_url).unwrap();
    app.set_server_source(&server.url).unwrap();
    app.start_recording(core_track::Activity::Hike).unwrap();
    for i in 0..10 {
        app.handle_fix(core_location::Fix {
            lat: 47.0 + i as f64 * 0.0002,
            lon: 11.0,
            ele: Some(700.0),
            time_ms: 1_700_000_000_000 + i * 4000,
            h_accuracy_m: Some(5.0),
            speed_mps: None,
            course_deg: None,
        });
    }
    let track = app.stop_recording().unwrap().unwrap();

    // The server is asked for its catalog, and nothing else follows.
    app.regions().unwrap();
    let _ = app.remote_routes();
    let _ = app.import_route(uuid::Uuid::nil());
    let _ = app.pair_with_base("zerogrid://pair?k=abc", "Phone");
    let _ = app.send_tours(
        &[core_app::TourToSend {
            track_id: track.id,
            utc_offset_min: 0,
        }],
        false,
        &core_app::SendControl::new(),
        &mut |_| {},
    );

    // Trail did go to the (fake) Base with routes and tour sending ...
    let asked = base_lines.lock().unwrap().clone();
    assert!(
        asked.iter().any(|line| line.contains("routes.json")),
        "{asked:?}"
    );
    assert!(
        asked.iter().any(|line| line.contains("transfer")),
        "{asked:?}"
    );
    // ... and the server saw the catalog only.
    let lines = server.log_lines();
    assert!(
        lines.iter().any(|line| line.contains("catalog.json")),
        "{lines:?}"
    );
    for line in &lines {
        for word in ["routes", "pair", "transfer"] {
            assert!(!line.contains(word), "{line}");
        }
    }
}

#[test]
fn base_app_without_server_source_behaves_as_before() {
    let app = phone("plain");
    assert_eq!(app.server_source().unwrap(), "");
    app.set_catalog_source(&fixtures()).unwrap();
    let overview = app.regions().unwrap();
    assert_eq!(overview.server_source, "");
    assert_eq!(overview.server_error, None);
    assert_eq!(overview.regions.len(), 1);

    // The same address in both places counts as Base only.
    app.set_server_source(&fixtures()).unwrap();
    let overview = app.regions().unwrap();
    assert_eq!(overview.server_error, None);
    assert_eq!(overview.regions.len(), 1);

    app.set_server_source("").unwrap();
    assert_eq!(app.server_source().unwrap(), "");
    assert!(matches!(
        app.install_region("nope"),
        Err(AppError::Maps(core_maps::MapsError::UnknownRegion(_)))
    ));
}

#[test]
fn install_says_unreachable_when_a_source_is_down_and_unknown_when_all_are_up() {
    let app = phone("install-errors");
    app.set_catalog_source(&closed_port()).unwrap();
    app.set_server_source(&closed_port()).unwrap();
    let error = app.install_region("mini").unwrap_err();
    assert!(
        !matches!(
            error,
            AppError::Maps(core_maps::MapsError::UnknownRegion(_))
        ),
        "{error:?}"
    );

    let server = server_with("install-errors", "mini-server", BASE_VERSION);
    app.set_catalog_source(&fixtures()).unwrap();
    app.set_server_source(&server.url).unwrap();
    assert!(matches!(
        app.install_region("nope"),
        Err(AppError::Maps(core_maps::MapsError::UnknownRegion(_)))
    ));

    // One source down: the id may be there, so the reason is the read error.
    app.set_server_source(&closed_port()).unwrap();
    let error = app.install_region("nope").unwrap_err();
    assert!(
        !matches!(
            error,
            AppError::Maps(core_maps::MapsError::UnknownRegion(_))
        ),
        "{error:?}"
    );
}
