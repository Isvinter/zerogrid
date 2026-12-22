//! A server on 127.0.0.1 with a fresh library in a temp directory, and small
//! HTTP helpers for the tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use zerogrid_server::Config;
use zerogrid_server::library::Library;
use zerogrid_server::testing::{self, RunningServer};

pub const V1: &str = "202612010000";
pub const V2: &str = "202612020000";

pub struct TestServer {
    /// `http://127.0.0.1:<port>/`
    pub url: String,
    pub key: String,
    pub dir: TempDir,
    config: Config,
    server: Option<RunningServer>,
}

/// A response: status, headers (lower-case names) and body.
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "status {}: not JSON ({e}): {}",
                self.status,
                String::from_utf8_lossy(&self.body)
            )
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

impl TestServer {
    pub fn start() -> TestServer {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.path().join("library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: None,
            public_url: None,
            apple: None,
            calls: None,
        };
        let server = testing::spawn(config.clone()).unwrap();
        TestServer {
            url: server.url.clone(),
            key: config.upload_key.clone(),
            dir,
            config,
            server: Some(server),
        }
    }

    /// Stops the server and starts a new one on the same library.
    pub fn restart(&mut self) {
        if let Some(server) = self.server.take() {
            server.stop();
        }
        let server = testing::spawn(self.config.clone()).unwrap();
        self.url = server.url.clone();
        self.server = Some(server);
    }

    fn running(&self) -> &RunningServer {
        self.server.as_ref().unwrap()
    }

    pub fn library(&self) -> Arc<Library> {
        self.running().library()
    }

    /// The request log lines written so far.
    pub fn log(&self) -> Vec<String> {
        self.running().log_lines()
    }

    /// `host:port` of the server.
    pub fn addr(&self) -> String {
        self.url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string()
    }

    /// Sends a request with `key` as bearer token (none if `None`).
    pub fn request(&self, method: &str, path: &str, key: Option<&str>, body: &[u8]) -> Reply {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let url = format!("{}{}", self.url, path.trim_start_matches('/'));
        let auth = key.map(|key| format!("Bearer {key}"));
        let response = match method {
            "GET" | "DELETE" => {
                let mut req = if method == "GET" {
                    agent.get(&url)
                } else {
                    agent.delete(&url)
                };
                if let Some(auth) = &auth {
                    req = req.header("Authorization", auth);
                }
                req.call()
            }
            _ => {
                let mut req = if method == "POST" {
                    agent.post(&url)
                } else {
                    agent.put(&url)
                };
                if let Some(auth) = &auth {
                    req = req.header("Authorization", auth);
                }
                req.send(body)
            }
        }
        .unwrap();
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .map(|(n, v)| {
                (
                    n.as_str().to_string(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect();
        let body = response.into_body().read_to_vec().unwrap();
        Reply {
            status,
            headers,
            body,
        }
    }

    pub fn get(&self, path: &str) -> Reply {
        self.request("GET", path, None, b"")
    }

    /// A request with the right key.
    pub fn api(&self, method: &str, path: &str, body: &[u8]) -> Reply {
        self.request(method, path, Some(&self.key), body)
    }

    pub fn begin(&self, manifest: &[u8]) -> Reply {
        self.api("POST", "/api/v1/uploads", manifest)
    }

    pub fn put(&self, version: &str, name: &str, offset: u64, data: &[u8]) -> Reply {
        let path = format!("/api/v1/uploads/mini/{version}/{name}?offset={offset}");
        self.api("PUT", &path, data)
    }

    pub fn commit(&self, version: &str) -> Reply {
        self.api(
            "POST",
            &format!("/api/v1/uploads/mini/{version}/commit"),
            b"",
        )
    }

    /// Bytes received per file, as `POST /api/v1/uploads` reports them.
    pub fn received(&self, manifest: &[u8]) -> Vec<(String, u64)> {
        let reply = self.begin(manifest);
        assert_eq!(
            reply.status,
            200,
            "{}",
            String::from_utf8_lossy(&reply.body)
        );
        reply.json()["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f["name"].as_str().unwrap().to_string(),
                    f["received"].as_u64().unwrap(),
                )
            })
            .collect()
    }

    /// Uploads and commits a package of id `mini`.
    pub fn publish(&self, manifest: &[u8], files: &[(&str, &[u8])]) {
        let reply = self.begin(manifest);
        assert_eq!(
            reply.status,
            200,
            "{}",
            String::from_utf8_lossy(&reply.body)
        );
        let version = reply.json()["version"].as_str().unwrap().to_string();
        for (name, data) in files {
            let reply = self.put(&version, name, 0, data);
            assert_eq!(
                reply.status,
                200,
                "{}",
                String::from_utf8_lossy(&reply.body)
            );
        }
        let reply = self.commit(&version);
        assert_eq!(
            reply.status,
            200,
            "{}",
            String::from_utf8_lossy(&reply.body)
        );
        assert_eq!(reply.json(), json!({"published": true}));
    }

    /// Sends `request` as it is over a fresh connection and reads the reply
    /// until the server closes it. The request should say `Connection: close`.
    pub fn raw(&self, request: &[u8]) -> Reply {
        let mut stream = TcpStream::connect(self.addr()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        stream.write_all(request).unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        parse_reply(&bytes)
    }
}

/// Parses a raw HTTP/1.1 response with a `Content-Length` (or no) body.
pub fn parse_reply(bytes: &[u8]) -> Reply {
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no complete reply: {}", String::from_utf8_lossy(bytes)));
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    Reply {
        status,
        headers,
        body: bytes[end + 4..].to_vec(),
    }
}

/// Waits until `check` holds, for at most ten seconds.
pub fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A valid manifest of id `mini` with real checksums for `files`.
pub fn manifest(version: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let list: Vec<Value> = files
        .iter()
        .map(|(name, data)| json!({"name": name, "size": data.len(), "sha256": sha256_hex(data)}))
        .collect();
    let size: usize = files.iter().map(|(_, data)| data.len()).sum();
    let manifest = json!({
        "format": 1, "id": "mini", "name": "Region mini",
        "bbox": [11.54, 47.57, 11.56, 47.58], "version": version,
        "attribution": ["© OpenStreetMap-Mitwirkende (ODbL)"],
        "template": "outdoor", "files": list, "size": size,
    });
    serde_json::to_vec_pretty(&manifest).unwrap()
}

/// Two small files of made-up content.
pub fn small_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "basemap.pmtiles",
            (0..4000u32).map(|i| (i % 251) as u8).collect(),
        ),
        ("dem.pmtiles", b"elevation".to_vec()),
    ]
}

pub fn as_refs<'a>(files: &'a [(&'static str, Vec<u8>)]) -> Vec<(&'static str, &'a [u8])> {
    files
        .iter()
        .map(|(name, data)| (*name, data.as_slice()))
        .collect()
}

/// The real test region `fixtures/regions/mini`, read (never changed):
/// its manifest with `version` set, and its files.
pub fn fixture(version: Option<&str>) -> (Vec<u8>, Vec<(String, Vec<u8>)>) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/regions/mini");
    let mut manifest = std::fs::read(dir.join("manifest.json")).unwrap();
    let parsed: Value = serde_json::from_slice(&manifest).unwrap();
    if let Some(version) = version {
        let mut changed = parsed.clone();
        changed["version"] = json!(version);
        manifest = serde_json::to_vec_pretty(&changed).unwrap();
    }
    let files = parsed["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let name = f["name"].as_str().unwrap().to_string();
            let data = std::fs::read(dir.join(&name)).unwrap();
            (name, data)
        })
        .collect();
    (manifest, files)
}
