#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// Directory holding the region fixtures (`catalog.json` and `mini/`).
pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/regions")
}

/// A fresh, empty directory for one test.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("core-maps-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Copies the fixture catalog into a fresh directory so that tests can alter it.
pub fn catalog_copy(name: &str) -> PathBuf {
    let dir = temp_dir(name);
    std::fs::copy(fixtures().join("catalog.json"), dir.join("catalog.json")).unwrap();
    std::fs::create_dir_all(dir.join("mini")).unwrap();
    for entry in std::fs::read_dir(fixtures().join("mini")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join("mini").join(entry.file_name())).unwrap();
    }
    dir
}

/// One request seen by [`FileServer`]: path and the start of the requested range.
pub type Request = (String, Option<u64>);

/// Minimal HTTP server for tests: serves files below a directory and honours
/// `Range: bytes=<start>-` requests.
pub struct FileServer {
    pub url: String,
    pub requests: std::sync::Arc<std::sync::Mutex<Vec<Request>>>,
}

impl FileServer {
    pub fn start(root: PathBuf) -> Self {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let mut start = None;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        start = value.trim().trim_end_matches('-').parse::<u64>().ok();
                    }
                }
                log.lock().unwrap().push((path.clone(), start));
                let response = match std::fs::read(root.join(path.trim_start_matches('/'))) {
                    Ok(body) => {
                        let from = (start.unwrap_or(0) as usize).min(body.len());
                        let status = if start.is_some() {
                            "206 Partial Content"
                        } else {
                            "200 OK"
                        };
                        let mut head = format!(
                            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
                            body.len() - from
                        );
                        if start.is_some() {
                            head += &format!(
                                "Content-Range: bytes {from}-{}/{}\r\n",
                                body.len() - 1,
                                body.len()
                            );
                        }
                        let mut bytes = (head + "\r\n").into_bytes();
                        bytes.extend_from_slice(&body[from..]);
                        bytes
                    }
                    Err(_) => {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    }
                };
                // The client may hang up early when a download is cancelled.
                let _ = stream.write_all(&response);
            }
        });
        FileServer { url, requests }
    }
}

/// What [`ScriptedFetcher`] answers for one source address.
pub enum Answer {
    /// A catalog listing `(id, version)` pairs.
    Catalog(Vec<(&'static str, &'static str)>),
    /// A failed download.
    Failure,
}

/// Fetcher for tests: answers the catalog of each source address as scripted,
/// optionally after a delay, and counts the requests per address.
#[derive(Default)]
pub struct ScriptedFetcher {
    answers: std::collections::HashMap<String, (Answer, std::time::Duration)>,
    calls: std::sync::Mutex<Vec<String>>,
}

impl ScriptedFetcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, source: &str, answer: Answer, delay: std::time::Duration) -> Self {
        self.answers.insert(source.to_string(), (answer, delay));
        self
    }

    /// How often the catalog of `source` was requested.
    pub fn calls_to(&self, source: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|s| *s == source)
            .count()
    }
}

impl core_maps::Fetcher for ScriptedFetcher {
    fn open(
        &self,
        location: &str,
        _offset: u64,
    ) -> Result<core_maps::Fetched, core_maps::MapsError> {
        let source = location.strip_suffix("/catalog.json").unwrap_or(location);
        self.calls.lock().unwrap().push(source.to_string());
        let fail = || core_maps::MapsError::Download {
            location: location.to_string(),
            reason: "scripted failure".into(),
        };
        let (answer, delay) = self.answers.get(source).ok_or_else(fail)?;
        std::thread::sleep(*delay);
        match answer {
            Answer::Failure => Err(fail()),
            Answer::Catalog(regions) => {
                let regions: Vec<String> = regions
                    .iter()
                    .map(|(id, version)| {
                        format!(
                            r#"{{"id":"{id}","name":"{id}","bbox":[11.0,47.0,12.0,48.0],"version":"{version}","size":1,"path":"{id}"}}"#
                        )
                    })
                    .collect();
                let json = format!(r#"{{"format":1,"regions":[{}]}}"#, regions.join(","));
                Ok(core_maps::Fetched {
                    offset: 0,
                    body: Box::new(std::io::Cursor::new(json.into_bytes())),
                })
            }
        }
    }
}
