//! Access to catalog and region files, over HTTP(S) or from a local directory.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread;
use std::time::Duration;

use crate::MapsError;

/// An opened download.
pub struct Fetched {
    /// Position in the file at which `body` starts. Equals the requested
    /// offset unless the source cannot resume; then it is 0.
    pub offset: u64,
    pub body: Box<dyn Read>,
}

/// Opens files of a catalog. Implemented for HTTP and local directories by
/// [`DefaultFetcher`]; tests and other platforms may bring their own.
pub trait Fetcher: Send + Sync {
    /// Opens `location` for reading, if possible starting at `offset`.
    fn open(&self, location: &str, offset: u64) -> Result<Fetched, MapsError>;
}

/// Fetches `http://` and `https://` locations over the network and everything
/// else (plain paths and `file://` URLs) from the local file system.
pub struct DefaultFetcher {
    agent: ureq::Agent,
    idle: Duration,
}

/// How long a running download may deliver nothing before it counts as lost.
/// A connection that died without a word (Wi-Fi switched off and on) would
/// otherwise block the read until the system gives it up, which takes minutes.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

impl DefaultFetcher {
    pub fn new() -> Self {
        Self::with_connect_timeout(Duration::from_secs(20))
    }

    /// Like [`DefaultFetcher::new`], but gives up connecting after `timeout`.
    pub fn with_connect_timeout(timeout: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(timeout))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into();
        DefaultFetcher {
            agent,
            idle: IDLE_TIMEOUT,
        }
    }

    /// Sets how long a download may deliver nothing before it fails.
    #[doc(hidden)]
    pub fn with_idle_timeout(mut self, idle: Duration) -> Self {
        self.idle = idle;
        self
    }

    fn open_http(&self, location: &str, offset: u64) -> Result<Fetched, MapsError> {
        let fail = |reason: String| MapsError::Download {
            location: location.to_string(),
            reason,
        };
        let mut request = self.agent.get(location);
        if offset > 0 {
            request = request.header("Range", format!("bytes={offset}-"));
        }
        let response = request.call().map_err(|e| fail(e.to_string()))?;
        let offset = match response.status().as_u16() {
            206 => offset,
            200 => 0,
            status => return Err(fail(format!("the server answered with status {status}"))),
        };
        let body = IdleReader::start(response.into_body().into_reader(), self.idle)
            .map_err(|e| fail(e.to_string()))?;
        Ok(Fetched {
            offset,
            body: Box::new(body),
        })
    }

    fn open_file(&self, location: &str, offset: u64) -> Result<Fetched, MapsError> {
        let fail = |e: std::io::Error| MapsError::Download {
            location: location.to_string(),
            reason: e.to_string(),
        };
        let path = Path::new(location.strip_prefix("file://").unwrap_or(location));
        let mut file = File::open(path).map_err(fail)?;
        let offset = if offset <= file.metadata().map_err(fail)?.len() {
            offset
        } else {
            0
        };
        file.seek(SeekFrom::Start(offset)).map_err(fail)?;
        Ok(Fetched {
            offset,
            body: Box::new(file),
        })
    }
}

/// Reads a network body on a thread of its own, so that waiting for the next
/// bytes can be given up: a blocking read on a dead connection cannot.
struct IdleReader {
    chunks: Receiver<io::Result<Vec<u8>>>,
    idle: Duration,
    /// Bytes received and not yet handed out, from `at` on.
    chunk: Vec<u8>,
    at: usize,
    ended: bool,
}

impl IdleReader {
    const CHUNK_LEN: usize = 64 * 1024;

    fn start(mut body: impl Read + Send + 'static, idle: Duration) -> io::Result<Self> {
        // One chunk in flight keeps the thread from reading far ahead.
        let (sender, chunks) = sync_channel(1);
        thread::Builder::new()
            .name("download-body".into())
            .spawn(move || {
                loop {
                    let mut chunk = vec![0u8; Self::CHUNK_LEN];
                    let read = body.read(&mut chunk).map(|n| {
                        chunk.truncate(n);
                        chunk
                    });
                    // An empty chunk says the body ended. A failed send means the
                    // reader is gone; a thread stuck in `read` on a dead
                    // connection ends when the system gives the connection up.
                    let last = !matches!(&read, Ok(chunk) if !chunk.is_empty());
                    if sender.send(read).is_err() || last {
                        return;
                    }
                }
            })?;
        Ok(IdleReader {
            chunks,
            idle,
            chunk: Vec::new(),
            at: 0,
            ended: false,
        })
    }
}

impl Read for IdleReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at == self.chunk.len() {
            if self.ended {
                return Ok(0);
            }
            match self.chunks.recv_timeout(self.idle) {
                Ok(Ok(chunk)) => {
                    self.ended = chunk.is_empty();
                    self.chunk = chunk;
                    self.at = 0;
                }
                Ok(Err(e)) => {
                    self.ended = true;
                    return Err(e);
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.ended = true;
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("no data for {} s", self.idle.as_secs()),
                    ));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.ended = true;
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
        }
        let n = out.len().min(self.chunk.len() - self.at);
        out[..n].copy_from_slice(&self.chunk[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

impl Default for DefaultFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetcher for DefaultFetcher {
    fn open(&self, location: &str, offset: u64) -> Result<Fetched, MapsError> {
        if location.starts_with("http://") || location.starts_with("https://") {
            self.open_http(location, offset)
        } else {
            self.open_file(location, offset)
        }
    }
}
