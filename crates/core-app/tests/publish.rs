#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{closed_port, install_mini, install_mini_version, server};

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use core_app::{
    App, AppError, PublishOverview, PublishPhase, PublishProgress, PublishState, ServerProblem,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zerogrid_server::testing::RunningServer;

const MINI_VERSION: &str = "202611130000";
const MINI_SIZE: u64 = 842_866;
const BASEMAP_SIZE: u64 = 297_815;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("core-app-publish-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An app with its own data folder.
fn open_app(name: &str) -> (App, PathBuf) {
    let dir = temp(name);
    (common::open(&dir), dir)
}

fn connect(app: &App, server: &RunningServer, key: &str) {
    app.set_publish_target(&server.url, key).unwrap();
}

fn publish(app: &App, id: &str) -> Result<(), AppError> {
    app.publish_region(id, false, &mut |_| {}, &AtomicBool::new(false))
}

fn overview_of(app: &App) -> PublishOverview {
    app.publish_overview().unwrap()
}

fn state(app: &App, id: &str) -> (PublishState, Option<String>) {
    let overview = overview_of(app);
    assert_eq!(overview.problem, None);
    let region = overview
        .regions
        .iter()
        .find(|region| region.id == id)
        .unwrap_or_else(|| panic!("{id} is not listed"));
    (region.state, region.server_version.clone())
}

fn catalog_versions(server: &RunningServer) -> Vec<(String, String)> {
    let catalog: Value = serde_json::from_slice(&server.library().catalog_json().unwrap()).unwrap();
    catalog["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["id"].as_str().unwrap().to_string(),
                entry["version"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// Something that answers every request with `status` and an HTML page.
fn web_server(status: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            let body = "<html><body>Hello</body></html>";
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    url
}

/// Waits until `done` holds, at most 20 s.
fn wait_for(mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn basemap_sent(server: &RunningServer) -> usize {
    server
        .log_lines()
        .iter()
        .filter(|line| line.contains(" PUT ") && line.contains("/basemap.pmtiles?offset="))
        .filter(|line| line.contains(" 200 "))
        .count()
}

#[test]
fn overview_without_address_is_empty() {
    let (app, _) = open_app("no-address");
    let target = app.publish_target().unwrap();
    assert_eq!(target.address, "");
    assert!(!target.key_set);

    let overview = overview_of(&app);
    assert_eq!(overview.address, "");
    assert!(!overview.key_set);
    assert_eq!(overview.problem, None);
    assert_eq!(overview.free_bytes, None);
    assert!(overview.regions.is_empty());
    assert!(overview.server_only.is_empty());

    let err = publish(&app, "mini").unwrap_err();
    assert_eq!(err.code(), "publish_no_server");
    assert_eq!(
        app.unpublish_region("mini").unwrap_err().code(),
        "publish_no_server"
    );
}

#[test]
fn address_is_normalised() {
    let (app, _) = open_app("normalise");
    for address in [
        "  10.8.0.1:8770 ",
        "http://10.8.0.1:8770",
        "http://10.8.0.1:8770/",
        "http://10.8.0.1:8770//",
    ] {
        let target = app.set_publish_target(address, "").unwrap();
        assert_eq!(target.address, "http://10.8.0.1:8770/", "{address:?}");
        assert!(!target.key_set);
        assert_eq!(app.publish_target().unwrap(), target);
    }

    // An empty key keeps the stored one.
    let target = app.set_publish_target("10.8.0.1:8770", " a-key ").unwrap();
    assert!(target.key_set);
    let target = app.set_publish_target("10.8.0.2:8770", "").unwrap();
    assert!(target.key_set);
    assert_eq!(target.address, "http://10.8.0.2:8770/");

    // An empty address means no server.
    let target = app.set_publish_target("   ", "").unwrap();
    assert_eq!(target.address, "");
}

#[test]
fn unreachable_not_a_server_and_wrong_key_are_told_apart() {
    let (server, key) = server("told-apart");
    let (app, dir) = open_app("told-apart");
    install_mini_version(&app, &dir, MINI_VERSION);

    app.set_publish_target(&closed_port(), &key).unwrap();
    let start = Instant::now();
    assert_eq!(overview_of(&app).problem, Some(ServerProblem::Unreachable));
    assert!(start.elapsed() < Duration::from_secs(6));
    assert_eq!(
        publish(&app, "mini").unwrap_err().code(),
        "publish_unreachable"
    );

    for status in ["404 Not Found", "200 OK"] {
        app.set_publish_target(&web_server(status), &key).unwrap();
        let overview = overview_of(&app);
        assert_eq!(
            overview.problem,
            Some(ServerProblem::NotAServer),
            "{status}"
        );
        assert_eq!(overview.free_bytes, None);
        assert_eq!(
            publish(&app, "mini").unwrap_err().code(),
            "publish_not_a_server"
        );
    }

    app.set_publish_target(&server.url, "not-the-key").unwrap();
    let overview = overview_of(&app);
    assert_eq!(overview.problem, Some(ServerProblem::WrongKey));
    let err = publish(&app, "mini").unwrap_err();
    assert_eq!(err.code(), "publish_wrong_key");
    assert_eq!(
        app.unpublish_region("mini").unwrap_err().code(),
        "publish_wrong_key"
    );

    connect(&app, &server, &key);
    let overview = overview_of(&app);
    assert_eq!(overview.problem, None);
    assert!(overview.free_bytes.is_some_and(|free| free > 0));
    // A server without `data` has no accounts.
    assert!(!overview.accounts);
}

/// The overview tells whether the server has accounts; without an address,
/// or with a server that cannot be reached, it does not.
#[test]
fn overview_tells_whether_the_server_has_accounts() {
    let (app, dir) = open_app("accounts-flag");
    assert!(!overview_of(&app).accounts);
    let server = common::accounts_server("publish-accounts-flag");
    app.set_publish_target(&server.url, "").unwrap();
    let overview = overview_of(&app);
    assert!(overview.accounts, "{overview:?}");
    app.set_publish_target(&closed_port(), "").unwrap();
    assert!(!overview_of(&app).accounts);
    drop(app);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn states_follow_the_versions() {
    let (server, key) = server("states");
    let (app, dir) = open_app("states");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    assert_eq!(state(&app, "mini"), (PublishState::NotPublished, None));

    let mut reports: Vec<PublishProgress> = Vec::new();
    app.publish_region(
        "mini",
        false,
        &mut |progress| reports.push(progress),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(
        reports
            .iter()
            .all(|p| p.region == "mini" && p.total == MINI_SIZE)
    );
    let last = reports.last().unwrap();
    assert_eq!(
        (last.phase, last.done),
        (PublishPhase::Verifying, MINI_SIZE)
    );
    assert_eq!(
        state(&app, "mini"),
        (PublishState::Current, Some(MINI_VERSION.to_string()))
    );

    install_mini_version(&app, &dir, "202611140000");
    assert_eq!(
        state(&app, "mini"),
        (PublishState::ServerOlder, Some(MINI_VERSION.to_string()))
    );
    publish(&app, "mini").unwrap();
    assert_eq!(
        state(&app, "mini"),
        (PublishState::Current, Some("202611140000".to_string()))
    );
    assert_eq!(
        catalog_versions(&server),
        vec![("mini".to_string(), "202611140000".to_string())]
    );

    let (other, other_dir) = open_app("states-other");
    install_mini_version(&other, &other_dir, "202611150000");
    connect(&other, &server, &key);
    publish(&other, "mini").unwrap();
    assert_eq!(
        state(&app, "mini"),
        (PublishState::ServerNewer, Some("202611150000".to_string()))
    );
}

#[test]
fn published_region_installs_on_a_second_app() {
    let (server, key) = server("second-app");
    let (app, dir) = open_app("second-app");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    publish(&app, "mini").unwrap();

    let (phone, phone_dir) = open_app("second-app-phone");
    phone.set_catalog_source(&server.url).unwrap();
    let installed = phone.install_region("mini").unwrap();
    assert_eq!(installed.manifest.version, MINI_VERSION);
    assert_eq!(installed.bytes, MINI_SIZE);
    // The manifest arrives byte for byte.
    assert_eq!(
        std::fs::read(phone_dir.join("regions/mini/manifest.json")).unwrap(),
        std::fs::read(dir.join("regions/mini/manifest.json")).unwrap()
    );
}

#[test]
fn server_newer_needs_replace_flag() {
    let (server, key) = server("newer");
    let (newer, newer_dir) = open_app("newer-a");
    install_mini_version(&newer, &newer_dir, "202611150000");
    connect(&newer, &server, &key);
    publish(&newer, "mini").unwrap();

    let (app, dir) = open_app("newer-b");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    let err = publish(&app, "mini").unwrap_err();
    assert_eq!(err.code(), "publish_server_newer");
    assert_eq!(
        catalog_versions(&server),
        vec![("mini".to_string(), "202611150000".to_string())]
    );

    app.publish_region("mini", true, &mut |_| {}, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(
        state(&app, "mini"),
        (PublishState::Current, Some(MINI_VERSION.to_string()))
    );
}

#[test]
fn cancel_keeps_the_upload_and_next_publish_resumes() {
    let (server, key) = server("cancel");
    let (app, dir) = open_app("cancel");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);

    // The second file stays busy: the upload waits there after the first.
    let library = server.library();
    let guard = library
        .claim_upload_file("mini", MINI_VERSION, "outdoor.pmtiles")
        .unwrap();
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let run = scope.spawn(|| app.publish_region("mini", false, &mut |_| {}, &cancel));
        wait_for(|| basemap_sent(&server) == 1);
        cancel.store(true, Ordering::SeqCst);
        let err = run.join().unwrap().unwrap_err();
        assert_eq!(err.code(), "publish_cancelled");
    });
    drop(guard);
    assert_eq!(state(&app, "mini").0, PublishState::NotPublished);

    let mut first: Option<u64> = None;
    app.publish_region(
        "mini",
        false,
        &mut |progress| {
            first.get_or_insert(progress.done);
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    let first = first.unwrap();
    assert!(
        (BASEMAP_SIZE..MINI_SIZE).contains(&first),
        "resumed at {first}"
    );
    assert_eq!(basemap_sent(&server), 1, "basemap was sent again");
    assert_eq!(state(&app, "mini").0, PublishState::Current);
}

#[test]
fn busy_upload_file_is_waited_for() {
    let (server, key) = server("busy");
    let (app, dir) = open_app("busy");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);

    let library = server.library();
    std::thread::scope(|scope| {
        let guard = library
            .claim_upload_file("mini", MINI_VERSION, "basemap.pmtiles")
            .unwrap();
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            drop(guard);
        });
        publish(&app, "mini").unwrap();
    });
    assert!(
        server
            .log_lines()
            .iter()
            .any(|line| line.contains("/basemap.pmtiles?offset=0 409 "))
    );
    assert_eq!(state(&app, "mini").0, PublishState::Current);
}

#[test]
fn file_changed_on_disk_stops_with_region_changed() {
    let (server, key) = server("changed");
    let (app, dir) = open_app("changed");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join("regions/mini/outdoor.pmtiles"))
        .unwrap();
    file.set_len(1000).unwrap();
    drop(file);

    let err = publish(&app, "mini").unwrap_err();
    assert_eq!(err.code(), "publish_region_changed");
    assert!(catalog_versions(&server).is_empty());
}

#[test]
fn corrupted_file_on_disk_is_rejected_by_the_server() {
    let (server, key) = server("corrupted");
    let (app, dir) = open_app("corrupted");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    publish(&app, "mini").unwrap();

    install_mini_version(&app, &dir, "202611140000");
    let path = dir.join("regions/mini/dem.pmtiles");
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&path, &bytes).unwrap();

    let err = publish(&app, "mini").unwrap_err();
    assert_eq!(err.code(), "publish_rejected");
    match err {
        AppError::PublishRejected(files) => assert_eq!(files, vec!["dem.pmtiles".to_string()]),
        other => panic!("{other:?}"),
    }
    // Sent once more after the first rejection.
    let dem_sent = server
        .log_lines()
        .iter()
        .filter(|line| line.contains("/mini/202611140000/dem.pmtiles?offset=0 200 "))
        .count();
    assert_eq!(dem_sent, 2);
    assert_eq!(
        catalog_versions(&server),
        vec![("mini".to_string(), MINI_VERSION.to_string())]
    );
}

#[test]
fn region_is_locked_while_publishing() {
    let (server, key) = server("locked");
    let (app, dir) = open_app("locked");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);

    let library = server.library();
    let guard = library
        .claim_upload_file("mini", MINI_VERSION, "outdoor.pmtiles")
        .unwrap();
    std::thread::scope(|scope| {
        let run = scope.spawn(|| publish(&app, "mini"));
        wait_for(|| basemap_sent(&server) == 1);
        assert_eq!(app.delete_region("mini").unwrap_err().code(), "region_busy");
        assert_eq!(
            app.set_region_enabled("mini", false).unwrap_err().code(),
            "region_busy"
        );
        drop(guard);
        run.join().unwrap().unwrap();
    });
    assert!(app.map_overview().regions.iter().any(|r| r.id == "mini"));
    // Free again.
    app.set_region_enabled("mini", false).unwrap();
}

#[test]
fn empty_region_cannot_be_published() {
    let (server, key) = server("empty");
    let (app, dir) = open_app("empty");
    let package = dir.join("package-empty");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(package.join("routing.tar"), b"").unwrap();
    let empty_sha: String = Sha256::digest(b"")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest = serde_json::json!({
        "format": 1, "id": "empty", "name": "Empty", "bbox": [11.0, 47.0, 11.1, 47.1],
        "version": "202611130000", "attribution": [],
        "files": [{ "name": "routing.tar", "size": 0, "sha256": empty_sha }], "size": 0,
    });
    std::fs::write(package.join("manifest.json"), manifest.to_string()).unwrap();
    app.install_local_region(&package).unwrap();
    connect(&app, &server, &key);

    let err = publish(&app, "empty").unwrap_err();
    assert_eq!(err.code(), "publish_empty_region");
    assert!(catalog_versions(&server).is_empty());
}

#[test]
fn hidden_region_can_be_published() {
    let (server, key) = server("hidden");
    let (app, dir) = open_app("hidden");
    install_mini_version(&app, &dir, MINI_VERSION);
    app.set_region_enabled("mini", false).unwrap();
    connect(&app, &server, &key);

    publish(&app, "mini").unwrap();
    assert_eq!(state(&app, "mini").0, PublishState::Current);
}

#[test]
fn unpublish_removes_from_catalog_and_keeps_local_region() {
    let (server, key) = server("unpublish");
    let (app, dir) = open_app("unpublish");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    publish(&app, "mini").unwrap();

    app.unpublish_region("mini").unwrap();
    assert!(catalog_versions(&server).is_empty());
    assert_eq!(state(&app, "mini"), (PublishState::NotPublished, None));
    assert!(app.map_overview().regions.iter().any(|r| r.id == "mini"));
    assert!(dir.join("regions/mini/dem.pmtiles").is_file());
    // Not there (any more) is no error.
    app.unpublish_region("mini").unwrap();
}

#[test]
fn unpublished_version_can_be_published_again() {
    let (server, key) = server("again");
    let (app, dir) = open_app("again");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    publish(&app, "mini").unwrap();
    app.unpublish_region("mini").unwrap();

    publish(&app, "mini").unwrap();
    assert_eq!(state(&app, "mini").0, PublishState::Current);
}

#[test]
fn same_version_with_another_manifest_is_blocked() {
    let (server, key) = server("blocked");
    let (app, dir) = open_app("blocked");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    publish(&app, "mini").unwrap();
    app.unpublish_region("mini").unwrap();

    install_mini(&app, &dir, |manifest| {
        manifest["version"] = MINI_VERSION.into();
        manifest["name"] = "Sylvenstein (renamed)".into();
    });
    let err = publish(&app, "mini").unwrap_err();
    assert_eq!(err.code(), "publish_version_blocked");
    assert!(catalog_versions(&server).is_empty());
}

#[test]
fn server_only_regions_are_listed() {
    let (server, key) = server("server-only");
    let (app, dir) = open_app("server-only");
    install_mini_version(&app, &dir, MINI_VERSION);
    connect(&app, &server, &key);
    publish(&app, "mini").unwrap();
    assert!(overview_of(&app).server_only.is_empty());

    app.delete_region("mini").unwrap();
    let overview = overview_of(&app);
    assert!(overview.regions.is_empty());
    assert_eq!(overview.server_only.len(), 1);
    let only = &overview.server_only[0];
    assert_eq!(only.id, "mini");
    assert_eq!(only.name, "Sylvenstein (Test)");
    assert_eq!(only.version, MINI_VERSION);
    assert_eq!(only.size, MINI_SIZE);
}

#[test]
fn key_is_never_returned() {
    let (server, key) = server("key");
    let (app, dir) = open_app("key");
    install_mini_version(&app, &dir, MINI_VERSION);

    let target = app.set_publish_target(&server.url, &key).unwrap();
    assert!(target.key_set);
    let overview = overview_of(&app);
    assert!(overview.key_set);
    for text in [
        format!("{target:?}"),
        serde_json::to_string(&target).unwrap(),
        format!("{:?}", app.publish_target().unwrap()),
        format!("{overview:?}"),
        serde_json::to_string(&overview).unwrap(),
    ] {
        assert!(!text.contains(&key), "{text}");
    }

    // Nor in errors, whatever the server says.
    let wrong = "this-is-a-wrong-key-of-enough-length-0123456789";
    app.set_publish_target(&server.url, wrong).unwrap();
    let err = publish(&app, "mini").unwrap_err();
    assert!(!format!("{err} {err:?}").contains(wrong));
    let overview = app.publish_overview().unwrap();
    assert!(!format!("{overview:?}").contains(wrong));
    // The server never logs it either.
    assert!(server.log_lines().iter().all(|line| !line.contains(wrong)));
}

/// The server says `upload_busy` before it reads the body. With a body
/// larger than what the connection buffers, the client only sees that answer
/// if it waits for the server before sending (`Expect: 100-continue`); else
/// it sees a broken connection and gives up after its retries (7 s).
#[test]
fn busy_large_file_is_waited_for() {
    let (server, key) = server("busy-large");
    let (app, dir) = open_app("busy-large");
    install_large(&app, &dir);
    connect(&app, &server, &key);

    let library = server.library();
    std::thread::scope(|scope| {
        let guard = library
            .claim_upload_file("large", "1", "routing.tar")
            .unwrap();
        scope.spawn(move || {
            std::thread::sleep(Duration::from_secs(8));
            drop(guard);
        });
        publish(&app, "large").unwrap();
    });
    let busy = server
        .log_lines()
        .iter()
        .filter(|line| line.contains("/routing.tar?offset=0 409 "))
        .count();
    assert!(busy >= 4, "{busy}");
    assert_eq!(state(&app, "large").0, PublishState::Current);
}

/// Installs region `large`: one 16 MB file, more than the connection buffers.
fn install_large(app: &App, dir: &Path) {
    let package = dir.join("package-large");
    std::fs::create_dir_all(&package).unwrap();
    let data: Vec<u8> = (0..(16u32 << 20)).map(|i| (i % 251) as u8).collect();
    std::fs::write(package.join("routing.tar"), &data).unwrap();
    let sha: String = Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest = serde_json::json!({
        "format": 1, "id": "large", "name": "Large", "bbox": [11.0, 47.0, 11.1, 47.1],
        "version": "1", "attribution": [],
        "files": [{ "name": "routing.tar", "size": data.len(), "sha256": sha }],
        "size": data.len(),
    });
    std::fs::write(package.join("manifest.json"), manifest.to_string()).unwrap();
    app.install_local_region(&package).unwrap();
}

/// Where a [`hanging_server`] stops answering.
#[derive(Clone, Copy, PartialEq)]
enum Hang {
    Catalog,
    Begin,
    /// Takes the head of the `PUT`, says `100 Continue`, then reads nothing.
    Put,
    Commit,
}

/// A server that answers like a ZeroGrid server until `hang`, and there
/// keeps the connection open without answering. Tells `reached` then.
fn hanging_server(hang: Hang, reached: std::sync::mpsc::Sender<()>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            let head = String::from_utf8_lossy(&head).to_string();
            let request = head.lines().next().unwrap_or("").to_string();
            let length: usize = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse().ok())?
                })
                .unwrap_or(0);
            let here = match hang {
                Hang::Catalog => request.starts_with("GET /catalog.json"),
                Hang::Begin => request.starts_with("POST /api/v1/uploads "),
                Hang::Put => request.starts_with("PUT "),
                Hang::Commit => request.contains("/commit "),
            };
            if here {
                if hang == Hang::Put {
                    let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                }
                let _ = reached.send(());
                held.push(stream);
                continue;
            }
            let body = if request.starts_with("GET /catalog.json") {
                r#"{"format":1,"regions":[]}"#.to_string()
            } else if request.starts_with("POST /api/v1/uploads ") {
                let mut manifest = vec![0u8; length];
                let _ = stream.read_exact(&mut manifest);
                r#"{"id":"large","version":"1","files":[{"name":"routing.tar","received":0}]}"#
                    .to_string()
            } else if request.starts_with("PUT ") {
                let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                let mut rest = vec![0u8; length];
                let _ = stream.read_exact(&mut rest);
                format!(r#"{{"received":{length}}}"#)
            } else {
                r#"{"error":"not_found"}"#.to_string()
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    url
}

#[test]
fn cancel_ends_publishing_soon_in_every_phase() {
    let (app, dir) = open_app("cancel-phases");
    install_large(&app, &dir);
    for hang in [Hang::Catalog, Hang::Begin, Hang::Put, Hang::Commit] {
        let (reached, at) = std::sync::mpsc::channel();
        app.set_publish_target(&hanging_server(hang, reached), "key")
            .unwrap();
        let cancel = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let run = scope.spawn(|| publish_with(&app, "large", &cancel));
            at.recv_timeout(Duration::from_secs(20)).unwrap();
            // Long enough for the body to fill the connection.
            std::thread::sleep(Duration::from_millis(500));
            cancel.store(true, Ordering::SeqCst);
            let cancelled = Instant::now();
            let err = run.join().unwrap().unwrap_err();
            assert_eq!(err.code(), "publish_cancelled");
            let waited = cancelled.elapsed();
            assert!(waited < Duration::from_secs(2), "{waited:?}");
        });
    }
    // The region is free again.
    app.set_region_enabled("large", false).unwrap();
}

fn publish_with(app: &App, id: &str, cancel: &AtomicBool) -> Result<(), AppError> {
    app.publish_region(id, false, &mut |_| {}, cancel)
}

/// A listener that keeps the head of every request. Answers like a ZeroGrid
/// server if `zerogrid`, else with an HTML page to everything.
fn recording_server(zerogrid: bool) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let heads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = heads.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            let head = String::from_utf8_lossy(&head).to_string();
            let request = head.lines().next().unwrap_or("").to_string();
            kept.lock().unwrap().push(head);
            let (status, body) = if !zerogrid {
                ("200 OK", "<html><body>Hello</body></html>")
            } else if request.starts_with("GET /api/v1/status ") {
                ("200 OK", r#"{"api":1,"free_bytes":1000}"#)
            } else if request.starts_with("GET /catalog.json ") {
                ("200 OK", r#"{"format":1,"regions":[]}"#)
            } else {
                ("404 Not Found", r#"{"error":"not_found"}"#)
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (url, heads)
}

fn has_key(head: &str) -> bool {
    head.lines().any(|line| {
        line.split_once(':')
            .is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("authorization"))
    })
}

/// The status probe and the catalog go without the key; the key check, which
/// only comes after the probe found a ZeroGrid server, carries it.
#[test]
fn key_goes_only_with_requests_that_need_it() {
    let (app, dir) = open_app("key-header");
    install_mini_version(&app, &dir, MINI_VERSION);
    let (url, heads) = recording_server(true);
    app.set_publish_target(&url, "a-key-for-the-header-test-0123456789")
        .unwrap();
    assert_eq!(overview_of(&app).problem, None);
    let heads = heads.lock().unwrap().clone();
    let first_line = |head: &String| head.lines().next().unwrap_or("").to_string();
    let lines: Vec<String> = heads.iter().map(first_line).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("GET /api/v1/status "), "{lines:?}");
    for head in &heads {
        let line = first_line(head);
        let needs = line.starts_with("DELETE /api/v1/uploads/");
        assert_eq!(has_key(head), needs, "{line}");
    }
    assert!(lines.iter().any(|l| l.starts_with("GET /catalog.json ")));
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("DELETE /api/v1/uploads/"))
    );
}

/// An address that is no ZeroGrid server never sees the key: neither from
/// "Verbindung prüfen" nor from publishing.
#[test]
fn key_never_goes_to_something_else() {
    let (app, dir) = open_app("key-elsewhere");
    install_mini_version(&app, &dir, MINI_VERSION);
    let (url, heads) = recording_server(false);
    app.set_publish_target(&url, "a-key-for-the-header-test-0123456789")
        .unwrap();
    assert_eq!(overview_of(&app).problem, Some(ServerProblem::NotAServer));
    assert_eq!(
        publish(&app, "mini").unwrap_err().code(),
        "publish_not_a_server"
    );
    let heads = heads.lock().unwrap().clone();
    assert_eq!(heads.len(), 2, "{heads:?}");
    assert!(heads.iter().all(|head| !has_key(head)));
}
