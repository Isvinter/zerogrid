//! One upload, from `POST uploads` to the server listing the region, with
//! resuming, retries and cancel.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use core_maps::{MapsError, RegionFile, RegionManifest, RegionStore};
use serde_json::Value;

use super::server::{ANSWER_TIMEOUT, Answer, COMMIT_TIMEOUT, Failed, POLL, Payload, Server};
use super::{PublishPhase, PublishProgress};
use crate::AppError;
use crate::regions::PROGRESS_INTERVAL;

const MANIFEST: &str = "manifest.json";
/// Pauses before the attempts that follow a broken one.
const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];
/// Pause when another request still writes a file of the upload.
const BUSY_PAUSE: Duration = Duration::from_secs(2);
/// After this long busy in a row, give up: the server ends an idle `PUT`
/// after 60 s.
const BUSY_LIMIT: Duration = Duration::from_secs(64);

/// The installed region as it is on the disk.
pub(super) struct Local {
    dir: PathBuf,
    /// Sent byte for byte: the server keeps it as it is.
    manifest_json: Vec<u8>,
    pub(super) manifest: RegionManifest,
}

impl Local {
    pub(super) fn read(store: &RegionStore, id: &str) -> Result<Local, AppError> {
        let not_installed = || AppError::from(MapsError::NotInstalled(id.to_string()));
        let installed = store
            .installed()
            .into_iter()
            .find(|region| region.manifest.id == id)
            .ok_or_else(not_installed)?;
        let (path, _) = store.package_file(id, MANIFEST).ok_or_else(not_installed)?;
        let changed = || AppError::PublishRegionChanged(MANIFEST.to_string());
        let manifest_json = std::fs::read(&path).map_err(|_| changed())?;
        let text = std::str::from_utf8(&manifest_json).map_err(|_| changed())?;
        let manifest = RegionManifest::parse(text, MANIFEST).map_err(|_| changed())?;
        if manifest != installed.manifest {
            return Err(changed());
        }
        let dir = path.parent().map(Path::to_path_buf).ok_or_else(changed)?;
        Ok(Local {
            dir,
            manifest_json,
            manifest,
        })
    }
}

/// Passes progress on, at most every [`PROGRESS_INTERVAL`].
pub(super) struct Reporter<'a> {
    region: String,
    total: u64,
    last: Option<Instant>,
    sink: &'a mut dyn FnMut(PublishProgress),
}

impl<'a> Reporter<'a> {
    pub(super) fn new(region: &str, total: u64, sink: &'a mut dyn FnMut(PublishProgress)) -> Self {
        Reporter {
            region: region.to_string(),
            total,
            last: None,
            sink,
        }
    }

    fn report(&mut self, phase: PublishPhase, done: u64) {
        if self.last.is_some_and(|at| at.elapsed() < PROGRESS_INTERVAL) {
            return;
        }
        self.last = Some(Instant::now());
        (self.sink)(PublishProgress {
            region: self.region.clone(),
            phase,
            done: done.min(self.total),
            total: self.total,
        });
    }
}

/// When to try again and when to give up. Only counts; knows nothing of
/// the server.
#[derive(Debug, Default)]
struct Retries {
    /// Broken attempts since the server last got further.
    failures: usize,
    /// What the server had at the start of the last attempt.
    last_begin: Option<u64>,
    /// The retries are used up, but the attempt that broke last sent bytes:
    /// the next start of an attempt tells whether the server got further.
    probation: bool,
    /// Since when every `PUT` is answered with "busy".
    busy_since: Option<Instant>,
}

impl Retries {
    /// The server took a whole file (again).
    fn progress(&mut self) {
        self.failures = 0;
        self.probation = false;
    }

    /// A `PUT` was answered with something else than "busy".
    fn not_busy(&mut self) {
        self.busy_since = None;
    }

    /// An attempt starts and the server has `bytes`. `false`: give up, it
    /// got no further despite the last chance.
    fn begun(&mut self, bytes: u64) -> bool {
        let further = self.last_begin.is_some_and(|before| bytes > before);
        self.last_begin = Some(bytes);
        if further {
            self.progress();
        }
        let go_on = further || !self.probation;
        self.probation = false;
        go_on
    }

    /// An attempt broke; `sent` if it sent bytes the server may have
    /// taken. The pause before the next attempt, or `None` to give up.
    fn broken(&mut self, sent: bool) -> Option<Duration> {
        self.failures += 1;
        if let Some(delay) = RETRY_DELAYS.get(self.failures - 1) {
            return Some(*delay);
        }
        let last = RETRY_DELAYS[RETRY_DELAYS.len() - 1];
        if sent {
            self.probation = true;
            return Some(last);
        }
        None
    }

    /// A file is busy at `now`. The pause, or `None` to give up.
    fn busy(&mut self, now: Instant) -> Option<Duration> {
        let since = *self.busy_since.get_or_insert(now);
        (now.saturating_duration_since(since) < BUSY_LIMIT).then_some(BUSY_PAUSE)
    }
}

/// Why an attempt ended without publishing; the next attempt begins with a
/// new `POST uploads`, which tells where the server stands.
enum Again {
    /// No answer, or one that a new attempt may get past. `no_space` if
    /// the server said its disk is full.
    Broken { no_space: bool },
    /// Another request still writes a file of the upload.
    Busy,
    /// The server checked these files and deleted them.
    Rejected(Vec<String>),
}

const BROKEN: Again = Again::Broken { no_space: false };

enum Begun {
    /// Bytes the server has of each file.
    Files(HashMap<String, u64>),
    /// The server lists this version (again).
    Published,
    Again(Again),
}

enum Put {
    Done,
    /// The server has this many bytes of the file.
    WrongOffset(u64),
    Again(Again),
}

pub(super) struct Upload<'a, 'b> {
    server: &'a Server,
    region: &'a Local,
    report: Reporter<'b>,
    cancel: &'a AtomicBool,
    retries: Retries,
    /// The server rejected files before.
    rejected: bool,
    /// This attempt sent bytes the server may have taken.
    sent: bool,
    /// The last broken attempt ended with the server's disk full.
    no_space: bool,
}

impl<'a, 'b> Upload<'a, 'b> {
    pub(super) fn new(
        server: &'a Server,
        region: &'a Local,
        report: Reporter<'b>,
        cancel: &'a AtomicBool,
    ) -> Self {
        Upload {
            server,
            region,
            report,
            cancel,
            retries: Retries::default(),
            rejected: false,
            sent: false,
            no_space: false,
        }
    }

    pub(super) fn run(mut self) -> Result<(), AppError> {
        loop {
            self.check_cancel()?;
            let Some(again) = self.attempt()? else {
                return Ok(());
            };
            match again {
                Again::Busy => match self.retries.busy(Instant::now()) {
                    Some(pause) => self.pause(pause)?,
                    None => return Err(AppError::PublishUnreachable),
                },
                // Sent once more; the server still says no.
                Again::Rejected(files) if self.rejected => {
                    return Err(AppError::PublishRejected(files));
                }
                Again::Rejected(_) => self.rejected = true,
                Again::Broken { no_space } => {
                    self.no_space = no_space;
                    match self.retries.broken(self.sent) {
                        Some(pause) => self.pause(pause)?,
                        None => return Err(self.give_up()),
                    }
                }
            }
        }
    }

    /// Begins or resumes the upload, sends what the server is missing and
    /// commits. `None` once the server lists the version.
    fn attempt(&mut self) -> Result<Option<Again>, AppError> {
        self.sent = false;
        let received = match self.begin()? {
            Begun::Files(received) => received,
            Begun::Published => return Ok(None),
            Begun::Again(again) => return Ok(Some(again)),
        };
        let files = &self.region.manifest.files;
        let has = |file: &RegionFile| received.get(&file.name).map_or(0, |&n| n.min(file.size));
        let mut done: u64 = files.iter().map(has).sum();
        if !self.retries.begun(done) {
            return Err(self.give_up());
        }
        self.report.report(PublishPhase::Uploading, done);
        for file in files {
            let mut offset = has(file);
            // Bytes of the other files the server has.
            let others = done - offset;
            self.check_len(file)?;
            if offset == file.size {
                continue;
            }
            let mut corrected = false;
            loop {
                match self.put(file, offset, others)? {
                    Put::Done => break,
                    Put::WrongOffset(received) if !corrected && received <= file.size => {
                        corrected = true;
                        offset = received;
                    }
                    Put::WrongOffset(_) => return Ok(Some(BROKEN)),
                    Put::Again(again) => return Ok(Some(again)),
                }
            }
            done = others + file.size;
        }
        self.commit()
    }

    fn begin(&mut self) -> Result<Begun, AppError> {
        let manifest = Payload::Bytes(self.region.manifest_json.clone());
        let answer = self.server.send(
            "POST",
            "api/v1/uploads",
            manifest,
            ANSWER_TIMEOUT,
            self.cancel,
            &mut |_| {},
        );
        let answer = match answer {
            Ok(answer) => answer,
            Err(Failed::Cancelled) => return Err(AppError::PublishCancelled),
            Err(Failed::NoAnswer) => return Ok(Begun::Again(BROKEN)),
        };
        match (answer.status, answer.code()) {
            (200, _) => {
                let files = answer
                    .json
                    .get("files")
                    .and_then(Value::as_array)
                    .ok_or(AppError::PublishNotAServer)?;
                let mut received = HashMap::new();
                for file in files {
                    let name = file.get("name").and_then(Value::as_str);
                    let bytes = file.get("received").and_then(Value::as_u64);
                    let (Some(name), Some(bytes)) = (name, bytes) else {
                        return Err(AppError::PublishNotAServer);
                    };
                    received.insert(name.to_string(), bytes);
                }
                Ok(Begun::Files(received))
            }
            (409, Some("already_published")) => {
                already_published(&answer).map(|()| Begun::Published)
            }
            (507, _) => Err(AppError::PublishNoSpace {
                needed_bytes: answer.number("needed_bytes").unwrap_or(0),
                free_bytes: answer.number("free_bytes").unwrap_or(0),
            }),
            (401, _) => Err(AppError::PublishWrongKey),
            (400, Some("invalid_manifest")) | (413, _) => {
                Err(AppError::PublishRejected(vec![MANIFEST.to_string()]))
            }
            (500..=599, _) => Ok(Begun::Again(BROKEN)),
            _ => Err(AppError::PublishNotAServer),
        }
    }

    /// The file must still be what the manifest says, at least in length.
    fn check_len(&self, file: &RegionFile) -> Result<(), AppError> {
        let len = std::fs::metadata(self.region.dir.join(&file.name)).map(|meta| meta.len());
        if len.ok() != Some(file.size) {
            return Err(AppError::PublishRegionChanged(file.name.clone()));
        }
        Ok(())
    }

    /// Sends `file` from `offset` on; the server has `others` bytes of the
    /// other files.
    fn put(&mut self, file: &RegionFile, offset: u64, others: u64) -> Result<Put, AppError> {
        let changed = || AppError::PublishRegionChanged(file.name.clone());
        let mut opened = File::open(self.region.dir.join(&file.name)).map_err(|_| changed())?;
        opened
            .seek(SeekFrom::Start(offset))
            .map_err(|_| changed())?;
        let len = file.size - offset;
        let manifest = &self.region.manifest;
        let path = format!(
            "api/v1/uploads/{}/{}/{}?offset={offset}",
            manifest.id, manifest.version, file.name
        );
        let (report, sent_any) = (&mut self.report, &mut self.sent);
        let answer = self.server.send(
            "PUT",
            &path,
            Payload::File { file: opened, len },
            ANSWER_TIMEOUT,
            self.cancel,
            &mut |sent| {
                *sent_any = true;
                report.report(PublishPhase::Uploading, others + offset + sent);
            },
        );
        let answer = match answer {
            Ok(answer) => answer,
            Err(Failed::Cancelled) => return Err(AppError::PublishCancelled),
            Err(Failed::NoAnswer) => return Ok(Put::Again(BROKEN)),
        };
        if answer.code() != Some("upload_busy") {
            self.retries.not_busy();
        }
        Ok(match (answer.status, answer.code()) {
            (200, _) if answer.number("received") == Some(file.size) => {
                self.retries.progress();
                Put::Done
            }
            (409, Some("wrong_offset")) => match answer.number("received") {
                Some(received) => Put::WrongOffset(received),
                None => Put::Again(BROKEN),
            },
            (409, Some("upload_busy")) => Put::Again(Again::Busy),
            (401, _) => return Err(AppError::PublishWrongKey),
            (507, _) => Put::Again(Again::Broken { no_space: true }),
            // Fewer bytes arrived than were sent, the upload is gone, or the
            // server stopped the request: the next attempt finds out.
            (200 | 400 | 404 | 408 | 413 | 500..=599, _) => Put::Again(BROKEN),
            _ => return Err(AppError::PublishNotAServer),
        })
    }

    fn commit(&mut self) -> Result<Option<Again>, AppError> {
        self.report.last = None;
        self.report
            .report(PublishPhase::Verifying, self.report.total);
        // Whatever happens now, the next attempt tells whether it was published.
        self.sent = true;
        let manifest = &self.region.manifest;
        let path = format!("api/v1/uploads/{}/{}/commit", manifest.id, manifest.version);
        let answer = self.server.send(
            "POST",
            &path,
            Payload::None,
            COMMIT_TIMEOUT,
            self.cancel,
            &mut |_| {},
        );
        let answer = match answer {
            Ok(answer) => answer,
            Err(Failed::Cancelled) => return Err(AppError::PublishCancelled),
            Err(Failed::NoAnswer) => return Ok(Some(BROKEN)),
        };
        match (answer.status, answer.code()) {
            (200, _) => Ok(None),
            (422, Some("files_rejected")) => {
                let files = answer
                    .json
                    .get("files")
                    .and_then(Value::as_array)
                    .map(|files| {
                        files
                            .iter()
                            .filter_map(|name| Some(name.as_str()?.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(Some(Again::Rejected(files)))
            }
            (409, Some("already_published")) => already_published(&answer).map(|()| None),
            (401, _) => Err(AppError::PublishWrongKey),
            (507, _) => Ok(Some(Again::Broken { no_space: true })),
            (404 | 500..=599, _) => Ok(Some(BROKEN)),
            _ => Err(AppError::PublishNotAServer),
        }
    }

    /// The error when the retries are used up.
    fn give_up(&self) -> AppError {
        if !self.no_space {
            return AppError::PublishUnreachable;
        }
        // The server took the manifest, but could not store the files.
        let free = self
            .server
            .status(self.cancel)
            .ok()
            .and_then(|status| status.free_bytes);
        if self.cancel.load(Ordering::SeqCst) {
            return AppError::PublishCancelled;
        }
        AppError::PublishNoSpace {
            needed_bytes: self
                .report
                .total
                .saturating_sub(self.retries.last_begin.unwrap_or(0)),
            free_bytes: free.unwrap_or(0),
        }
    }

    fn check_cancel(&self) -> Result<(), AppError> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(AppError::PublishCancelled);
        }
        Ok(())
    }

    fn pause(&self, time: Duration) -> Result<(), AppError> {
        let end = Instant::now() + time;
        loop {
            self.check_cancel()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(POLL));
        }
    }
}

/// The server has this version: listed (again) if it is the same package,
/// else blocked until the server deleted the other one.
fn already_published(answer: &Answer) -> Result<(), AppError> {
    match answer.json.get("same_manifest").and_then(Value::as_bool) {
        Some(true) => Ok(()),
        _ => Err(AppError::PublishVersionBlocked),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn early_failures_do_not_count_after_progress() {
        let mut retries = Retries::default();
        // The server cannot be reached at first.
        for _ in 0..3 {
            assert!(retries.broken(false).is_some());
        }
        assert!(retries.begun(0));
        // An hour of uploading, then one break in the middle of a file.
        assert!(retries.broken(true).is_some());
        assert!(retries.begun(5_000_000_000));
        assert!(retries.broken(true).is_some());
    }

    #[test]
    fn three_breaks_without_progress_end_it() {
        let mut retries = Retries::default();
        assert!(retries.begun(100));
        for _ in 0..3 {
            assert!(retries.broken(false).is_some());
            assert!(retries.begun(100));
        }
        assert_eq!(retries.broken(false), None);
    }

    #[test]
    fn breaks_that_sent_bytes_get_one_check_more() {
        let mut retries = Retries::default();
        assert!(retries.begun(100));
        for _ in 0..3 {
            assert!(retries.broken(true).is_some());
            assert!(retries.begun(100));
        }
        // Used up, but bytes went out: the next start decides.
        assert!(retries.broken(true).is_some());
        assert!(!retries.begun(100));

        let mut retries = Retries::default();
        assert!(retries.begun(100));
        for _ in 0..4 {
            assert!(retries.broken(true).is_some());
        }
        assert!(retries.begun(200));
        assert!(retries.broken(true).is_some());
    }

    #[test]
    fn busy_again_after_progress_waits_again() {
        let mut retries = Retries::default();
        let start = Instant::now();
        assert_eq!(retries.busy(start), Some(BUSY_PAUSE));
        assert_eq!(
            retries.busy(start + Duration::from_secs(30)),
            Some(BUSY_PAUSE)
        );
        retries.not_busy();
        retries.progress();
        let later = start + Duration::from_secs(3600);
        assert_eq!(retries.busy(later), Some(BUSY_PAUSE));
        assert_eq!(retries.busy(later + BUSY_LIMIT), None);
    }

    #[test]
    fn resending_rejected_files_counts_as_progress() {
        let mut retries = Retries::default();
        assert!(retries.begun(1000));
        for _ in 0..3 {
            assert!(retries.broken(false).is_some());
            assert!(retries.begun(1000));
        }
        // Rejected: the server deleted a file and has less than before.
        assert!(retries.begun(600));
        // The file goes out again and breaks halfway; the server got further.
        assert!(retries.broken(true).is_some());
        assert!(retries.begun(800));
        assert!(retries.broken(false).is_some());
        // A whole file arrived.
        retries.progress();
        assert!(retries.broken(false).is_some());
    }
}
