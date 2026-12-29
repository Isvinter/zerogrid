//! Downloads one large file, a model that the user wants. The request says nothing
//! of the user or of this program.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// The folder of the models, in the data folder.
pub const MODELS_DIR: &str = "models";
/// A download with no data for this long is given up.
pub const STALL_LIMIT: Duration = Duration::from_secs(60);
/// How often a waiting download looks at the cancel flag.
const CANCEL_POLL: Duration = Duration::from_millis(500);
/// So many pieces wait at most for a disk that is slower than the network.
const WAITING: usize = 32;

#[derive(Debug, PartialEq)]
pub enum Download {
    Done,
    Cancelled,
}

/// The one file it has to be.
#[derive(Clone, Copy)]
pub struct Known {
    pub bytes: u64,
    pub sha256: [u8; 32],
}

pub enum DownloadError {
    /// The server did not give the file to its end; with what was said of it.
    Net(String),
    /// This file cannot be written.
    File(PathBuf, io::Error),
    /// It is not the file it has to be.
    Other,
}

/// What the thread hears that asks the server.
enum Heard {
    /// The answer, with the size if the server tells it.
    Answer(Option<u64>),
    Bytes(Vec<u8>),
}

pub fn part_path(file: &Path) -> PathBuf {
    let mut name = OsString::from(file);
    name.push(".part");
    PathBuf::from(name)
}

/// Whether `url` is an HTTP address of this computer. Parsed, not compared by
/// prefix: `http://127.0.0.1.example.com` is somewhere else.
pub fn is_loopback_url(url: &str) -> bool {
    tauri::Url::parse(url).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"))
    })
}

/// Downloads `url` to `file` through `file.part`: a download that fails or is
/// cancelled leaves nothing, and what was there before stays. If the file is
/// `known`, it gets its name only if it is that one. `progress` gets the fraction
/// 0 to 1 (only if the size is known). The download fails after `stall` without a
/// single byte; the whole has no time limit, as models are large.
pub fn download(
    url: &str,
    file: &Path,
    stall: Duration,
    known: Option<&Known>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<Download, DownloadError> {
    let part = part_path(file);
    let mut result = download_to(url, &part, stall, known, cancel, progress);
    if matches!(result, Ok(Download::Done))
        && let Err(e) = fs::rename(&part, file)
    {
        result = Err(DownloadError::File(file.to_owned(), e));
    }
    if !matches!(result, Ok(Download::Done)) {
        let _ = fs::remove_file(&part);
    }
    result
}

/// What asks for `url`. No server may send it on to an address without encryption, but
/// for those on this computer.
fn agent_for(url: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(!is_loopback_url(url))
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into()
}

/// Asks the server and passes on what it says, until nobody listens.
fn ask(url: &str, tell: &SyncSender<Result<Heard, String>>) -> Result<(), String> {
    let response = agent_for(url).get(url).call().map_err(|e| e.to_string())?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&n| n > 0);
    let mut open = tell.send(Ok(Heard::Answer(total))).is_ok();
    let mut body = response.into_body().into_reader();
    while open {
        let mut buffer = vec![0u8; 64 * 1024];
        match body.read(&mut buffer).map_err(|e| e.to_string())? {
            0 => break,
            n => {
                buffer.truncate(n);
                open = tell.send(Ok(Heard::Bytes(buffer))).is_ok();
            }
        }
    }
    Ok(())
}

fn download_to(
    url: &str,
    part: &Path,
    stall: Duration,
    known: Option<&Known>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<Download, DownloadError> {
    let of_file = |e| DownloadError::File(part.to_owned(), e);
    if let Some(dir) = part.parent() {
        fs::create_dir_all(dir).map_err(of_file)?;
    }
    // ureq has no timeout per read, so a thread does all that may block, and this
    // one waits for it in short steps: it can give up on a stalled connection and
    // answer a cancel at any time. A thread stuck in a read ends with its socket.
    let (sender, receiver) = mpsc::sync_channel(WAITING);
    let address = url.to_owned();
    std::thread::spawn(move || {
        if let Err(e) = ask(&address, &sender) {
            let _ = sender.send(Err(e));
        }
    });
    let mut file = None;
    let mut total = None;
    let (mut done, mut sum) = (0u64, Sha256::new());
    let mut last_byte = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Download::Cancelled);
        }
        // Until the server answers, the request has limits of its own.
        let wait = match file {
            Some(_) => stall.saturating_sub(last_byte.elapsed()),
            None => CANCEL_POLL,
        };
        match receiver.recv_timeout(wait.min(CANCEL_POLL)) {
            Ok(Ok(Heard::Answer(size))) => {
                last_byte = Instant::now();
                if known.is_some_and(|known| size.is_some_and(|size| size != known.bytes)) {
                    return Err(DownloadError::Other);
                }
                total = size.or(known.map(|known| known.bytes));
                file = Some(File::create(part).map_err(of_file)?);
            }
            Ok(Ok(Heard::Bytes(bytes))) => {
                last_byte = Instant::now();
                done += bytes.len() as u64;
                if known.is_some_and(|known| done > known.bytes) {
                    return Err(DownloadError::Other);
                }
                if let Some(file) = &mut file {
                    file.write_all(&bytes).map_err(of_file)?;
                }
                if known.is_some() {
                    sum.update(&bytes);
                }
                if let Some(total) = total {
                    progress((done as f64 / total as f64).min(1.0));
                }
            }
            Ok(Err(e)) => return Err(DownloadError::Net(e)),
            Err(RecvTimeoutError::Timeout) => {
                if file.is_some() && last_byte.elapsed() >= stall {
                    let seconds = stall.as_secs().max(1);
                    return Err(DownloadError::Net(format!("no data for {seconds} s")));
                }
            }
            // The thread ended: the body is complete.
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(file) = &mut file {
        file.flush().map_err(of_file)?;
    }
    if file.is_none() || total.is_some_and(|t| t != done) {
        let text = format!("the download ended after {done} bytes");
        return Err(DownloadError::Net(text));
    }
    if let Some(known) = known {
        if sum.finalize()[..] != known.sha256[..] {
            return Err(DownloadError::Other);
        }
        // On the disk before it gets its name, so that no power cut leaves half of it.
        if let Some(file) = &file {
            file.sync_all().map_err(of_file)?;
        }
    }
    Ok(Download::Done)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::TcpListener;

    use super::*;

    const STALL: Duration = Duration::from_secs(1);

    pub fn known(body: &[u8]) -> Known {
        Known {
            bytes: body.len() as u64,
            sha256: Sha256::digest(body).into(),
        }
    }

    /// Answers one request with this body, but says that it has `told` bytes, or
    /// nothing of that, and holds the connection open for as long as the sender lives
    /// if there is one. Returns the address, and what was asked.
    pub fn serve(
        body: &[u8],
        told: impl Into<Option<usize>>,
        hold: Option<mpsc::Receiver<()>>,
    ) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.bin", listener.local_addr().unwrap());
        let (tell, asked) = mpsc::channel();
        let body = body.to_owned();
        let length = told
            .into()
            .map(|told| format!("Content-Length: {told}\r\n"));
        let length = length.unwrap_or_default();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let read = stream.read(&mut request).unwrap_or(0);
            let _ = tell.send(String::from_utf8_lossy(&request[..read]).into_owned());
            let head = format!("HTTP/1.1 200 OK\r\n{length}Connection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
            if let Some(hold) = hold {
                let _ = hold.recv();
            }
        });
        (url, asked)
    }

    /// The end of a download that was not cancelled, as a word.
    fn end_of(url: &str, file: &Path, known: &Known) -> &'static str {
        let cancel = AtomicBool::new(false);
        match download(url, file, STALL, Some(known), &cancel, &mut |_| {}) {
            Ok(Download::Done) => "done",
            Ok(Download::Cancelled) => "cancelled",
            Err(DownloadError::Net(_)) => "net",
            Err(DownloadError::File(..)) => "file",
            Err(DownloadError::Other) => "other",
        }
    }

    #[test]
    fn only_the_known_file_gets_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("models/m.onnx");
        let body = vec![7u8; 300_000];
        let mut other = body.clone();
        other[299_999] = 8;
        for (sent, told, wanted) in [
            (&other[..], Some(body.len()), "other"),
            // Too long, too short, or something else, such as a page.
            (&[7; 300_001], Some(300_001), "other"),
            (&body[..200], Some(200), "other"),
            // The connection went.
            (&body[..200], Some(body.len()), "net"),
            // The same, but the server does not say how much there is.
            (&other[..], None, "other"),
            (&[7; 300_001], None, "other"),
            (&body[..200], None, "net"),
        ] {
            assert_eq!(
                end_of(&serve(sent, told, None).0, &file, &known(&body)),
                wanted
            );
            assert_eq!(fs::read_dir(dir.path().join("models")).unwrap().count(), 0);
        }
        let (url, _) = serve(&body, body.len(), None);
        assert_eq!(end_of(&url, &file, &known(&body)), "done");
        assert_eq!(fs::read(&file).unwrap(), body);
        assert!(!part_path(&file).exists());
    }

    #[test]
    fn a_failed_download_leaves_the_file_from_before() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("m.onnx");
        fs::write(&file, "before").unwrap();
        let (url, _) = serve(b"short", 5000, None);
        assert_eq!(end_of(&url, &file, &known(&[1; 5000])), "net");
        assert_eq!(fs::read(&file).unwrap(), b"before");
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_trouble_with_the_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("models"), "a file").unwrap();
        let file = dir.path().join("models/m.onnx");
        // Nobody is asked for it either.
        assert_eq!(end_of("http://127.0.0.1:1/", &file, &known(b"")), "file");
    }

    #[test]
    fn the_request_says_nothing_of_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let (url, asked) = serve(b"model", 5, None);
        assert_eq!(
            end_of(&url, &dir.path().join("m"), &known(b"model")),
            "done"
        );
        let asked = asked.recv().unwrap().to_lowercase();
        assert!(asked.starts_with("get /model.bin"), "{asked}");
        let names = ["zerogrid", "outdoor", "zeibig", "referer", "cookie"];
        assert!(names.iter().all(|name| !asked.contains(name)), "{asked}");
    }

    #[test]
    fn a_download_from_elsewhere_is_never_passed_on_without_encryption() {
        // Where another server could send the one who asks.
        let (url, asked) = serve(b"model", 5, None);
        let refused = agent_for("https://example.org/m").get(&url).call();
        assert!(matches!(refused, Err(ureq::Error::RequireHttpsOnly(_))));
        assert!(asked.try_recv().is_err());
        // Tests have a server on this computer.
        assert!(agent_for(&url).get(&url).call().is_ok());
    }

    #[test]
    fn a_server_that_does_not_answer_can_be_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        // It takes the connection and says nothing.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", listener.local_addr().unwrap());
        let (cancel, began) = (AtomicBool::new(false), Instant::now());
        let file = dir.path().join("m");
        let ended = std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(Duration::from_millis(200));
                cancel.store(true, Ordering::Relaxed);
            });
            download(&url, &file, STALL, None, &cancel, &mut |_| {})
        });
        assert!(matches!(ended, Ok(Download::Cancelled)));
        assert!(began.elapsed() < Duration::from_secs(2));
    }
}
