//! Downloads from the server with the apps' own download code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Read;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use common::{TestServer, V2, fixture};
use core_maps::{DefaultFetcher, Fetched, Fetcher, MapsError, RegionStore};

/// Publishes the real test region; returns its version.
fn publish_fixture(server: &TestServer, version: Option<&str>) -> String {
    let (manifest, files) = fixture(version);
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    server.publish(&manifest, &refs);
    let parsed: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    parsed["version"].as_str().unwrap().to_string()
}

fn status_of(line: &str) -> Option<&str> {
    line.split_whitespace().nth(3)
}

#[test]
fn region_installs_through_core_maps() {
    let server = TestServer::start();
    let version = publish_fixture(&server, None);
    let phone = tempfile::tempdir().unwrap();
    let store = RegionStore::open(phone.path()).unwrap();
    let region = store
        .install(
            &server.url,
            "mini",
            &DefaultFetcher::new(),
            &mut |_| {},
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(region.manifest.version, version);
    assert!(store.is_complete("mini"));
    // The manifest is served byte for byte.
    let (manifest, _) = fixture(None);
    let served = server.get(&format!("/packages/mini/{version}/manifest.json"));
    assert_eq!(served.status, 200);
    assert_eq!(served.body, manifest);
}

#[test]
fn interrupted_download_resumes_with_range() {
    let server = TestServer::start();
    publish_fixture(&server, None);
    let phone = tempfile::tempdir().unwrap();
    let store = RegionStore::open(phone.path()).unwrap();
    let cancel = AtomicBool::new(false);
    let result = store.install(
        &server.url,
        "mini",
        &DefaultFetcher::new(),
        &mut |progress| {
            if progress.done > 0 {
                cancel.store(true, Ordering::SeqCst);
            }
        },
        &cancel,
    );
    assert!(matches!(result, Err(MapsError::Cancelled)), "{result:?}");
    assert!(!server.log().iter().any(|l| status_of(l) == Some("206")));

    store
        .install(
            &server.url,
            "mini",
            &DefaultFetcher::new(),
            &mut |_| {},
            &AtomicBool::new(false),
        )
        .unwrap();
    assert!(store.is_complete("mini"));
    let log = server.log();
    assert!(
        log.iter()
            .any(|l| status_of(l) == Some("206") && l.contains("basemap.pmtiles")),
        "{log:#?}"
    );
}

/// Fetches like the apps, but the first file body stops after its first
/// read until the test lets it go on.
struct PausingFetcher {
    inner: DefaultFetcher,
    paused: Mutex<Option<Sender<()>>>,
    go: Mutex<Option<Receiver<()>>>,
}

struct PausingBody {
    inner: Box<dyn Read>,
    paused: Option<Sender<()>>,
    go: Option<Receiver<()>>,
}

impl Read for PausingBody {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if let (Some(paused), Some(go)) = (self.paused.take(), self.go.take()) {
            paused.send(()).unwrap();
            go.recv().unwrap();
        }
        Ok(n)
    }
}

impl Fetcher for PausingFetcher {
    fn open(&self, location: &str, offset: u64) -> Result<Fetched, MapsError> {
        let fetched = self.inner.open(location, offset)?;
        if !location.ends_with(".pmtiles") {
            return Ok(fetched);
        }
        let body = PausingBody {
            inner: fetched.body,
            paused: self.paused.lock().unwrap().take(),
            go: self.go.lock().unwrap().take(),
        };
        Ok(Fetched {
            offset: fetched.offset,
            body: Box::new(body),
        })
    }
}

#[test]
fn running_download_survives_a_new_version() {
    let server = TestServer::start();
    let v1 = publish_fixture(&server, None);
    let (paused_tx, paused_rx) = channel();
    let (go_tx, go_rx) = channel();
    let fetcher = PausingFetcher {
        inner: DefaultFetcher::new(),
        paused: Mutex::new(Some(paused_tx)),
        go: Mutex::new(Some(go_rx)),
    };
    let phone = tempfile::tempdir().unwrap();
    let store = RegionStore::open(phone.path()).unwrap();
    let url = server.url.clone();
    let download = std::thread::spawn(move || {
        let result = store.install(&url, "mini", &fetcher, &mut |_| {}, &AtomicBool::new(false));
        (result.map(|region| region.manifest.version), store)
    });

    paused_rx.recv().unwrap();
    publish_fixture(&server, Some(V2));
    go_tx.send(()).unwrap();

    let (installed, store) = download.join().unwrap();
    assert_eq!(installed.unwrap(), v1);
    assert!(store.is_complete("mini"));
    let catalog = server.get("/catalog.json").json();
    assert_eq!(catalog["regions"][0]["version"], V2);
    assert_eq!(catalog["regions"].as_array().unwrap().len(), 1);
}

#[test]
fn range_past_the_end_is_416() {
    let server = TestServer::start();
    let version = publish_fixture(&server, None);
    let (_, files) = fixture(None);
    let (name, data) = &files[0];
    let len = data.len();
    let path = format!("packages/mini/{version}/{name}");
    let ranged = |range: &str| {
        server.raw(
            format!(
                "GET /{path} HTTP/1.1\r\nHost: x\r\nRange: {range}\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
    };

    for start in [len, len + 1, len + 1000] {
        let past = ranged(&format!("bytes={start}-"));
        assert_eq!(past.status, 416, "{start}");
        assert_eq!(
            past.header("content-range"),
            Some(&*format!("bytes */{len}"))
        );
        assert_eq!(past.json()["error"], "range_not_satisfiable");
    }
    let last = ranged(&format!("bytes={}-", len - 1));
    assert_eq!(last.status, 206);
    assert_eq!(
        last.header("content-range"),
        Some(&*format!("bytes {}-{}/{len}", len - 1, len - 1))
    );
    assert_eq!(last.body, data[len - 1..]);

    let tail = ranged("bytes=100-");
    assert_eq!(tail.status, 206);
    assert_eq!(
        tail.header("content-range"),
        Some(&*format!("bytes 100-{}/{len}", len - 1))
    );
    assert_eq!(
        tail.header("content-length"),
        Some(&*(len - 100).to_string())
    );
    assert_eq!(tail.body, data[100..]);

    // Other range forms are answered with the whole file.
    for other in ["bytes=0-10", "bytes=-5", "bytes=1-,5-", "items=3-"] {
        let whole = ranged(other);
        assert_eq!(whole.status, 200, "{other}");
        assert_eq!(whole.body, *data, "{other}");
    }

    let plain = server.get(&path);
    assert_eq!(plain.status, 200);
    assert_eq!(plain.header("accept-ranges"), Some("bytes"));
    assert_eq!(plain.header("content-length"), Some(&*len.to_string()));
    assert_eq!(plain.body, *data);
}

#[test]
fn unlisted_file_and_traversal_are_404() {
    let server = TestServer::start();
    let v1 = publish_fixture(&server, None);
    // Version 2 retires version 1, which then holds a `.retired` file.
    publish_fixture(&server, Some(V2));
    assert!(
        server
            .dir
            .path()
            .join(format!("library/packages/mini/{v1}/.retired"))
            .is_file()
    );
    let paths = [
        format!("/packages/mini/{v1}/.retired"),
        format!("/packages/mini/{v1}/..%2f..%2fcatalog.json"),
        format!("/packages/mini/%2e%2e/{v1}"),
        "/packages/../catalog.json".to_string(),
        "/packages/%2e%2e/%2e%2e/catalog.json".to_string(),
        "/packages/mini/..%2fmini/manifest.json".to_string(),
        "/packages/mini/nope/manifest.json".to_string(),
        "/packages/mini".to_string(),
        "/library/catalog.json".to_string(),
    ];
    for path in &paths {
        let reply = server
            .raw(format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes());
        assert_eq!(reply.status, 404, "{path}");
        assert!(reply.json()["error"].is_string(), "{path}");
    }
    // The retired version itself is still served.
    let manifest = server.get(&format!("/packages/mini/{v1}/manifest.json"));
    assert_eq!(manifest.status, 200);
}
