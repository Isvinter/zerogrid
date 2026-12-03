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

#[test]
fn routes_and_tour_sending_never_ask_the_server() {
    let server = server_with("never", "mini-server", BASE_VERSION);
    let app = phone("never");
    app.set_catalog_source(&closed_port()).unwrap();
    app.set_server_source(&server.url).unwrap();

    app.regions().unwrap();
    assert!(app.remote_routes().is_err());
    assert!(app.import_route(uuid::Uuid::nil()).is_err());
    assert!(app.set_server_source("").is_ok());
    app.set_server_source(&server.url).unwrap();
    app.regions().unwrap();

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
