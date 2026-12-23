//! The client of the synchronisation interface: items, and the files that
//! belong to them. Blocking, one request per call; the device token goes
//! only to the address this client was made for, redirects are never
//! followed. Which items to send and which files to fetch is the caller's
//! business.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use ureq::Agent;
use uuid::Uuid;

use crate::call::TurnAccess;
use crate::client::{Payload, agent_config, call, read_answer, refusal, to_json, transport_error};
use crate::error::SyncError;
use crate::items::sha_hex;
use crate::items::{BeginFile, Changes, FileState, Item, PushItems, PushOutcome, PushResult};
use crate::text::normalize_address;
use crate::wire::{
    API, CallPushDevice, Contact, ErrorBody, LiveReport, LiveSeen, PushDevice, Status, code,
};

/// A request that waits for something new may take this much longer than
/// its wait before it counts as lost.
const WAIT_MARGIN_SECS: u64 = 10;
/// Size of the pieces a file is sent in.
pub const UPLOAD_CHUNK: usize = 4 << 20;

/// A whole call of `changes`, `push`, `status` or `commit`.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// A transfer of a file ends when no byte moves for this long.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// How often an upload goes on at the offset the server names.
const MAX_RESYNC: u32 = 3;
/// Time for the other device to finish its piece of the same file.
const RESYNC_PAUSE: Duration = Duration::from_millis(300);
/// Bytes between two looks at `cancel` while a file comes in.
const DOWNLOAD_STEP: usize = 64 << 10;

pub struct SyncClient {
    /// `http://host:port/`, as `normalize_address` writes it.
    address: String,
    token: String,
    /// For the small calls.
    agent: Agent,
    /// For the bytes of files: no total time, but no standstill either.
    file_agent: Agent,
}

// By hand: neither the token nor the address may show up in a log.
impl fmt::Debug for SyncClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SyncClient").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Received {
    received: u64,
}

impl SyncClient {
    pub fn new(address: &str, token: &str) -> Result<SyncClient, SyncError> {
        let address = normalize_address(address).ok_or(SyncError::BadAddress)?;
        Ok(SyncClient {
            address,
            token: token.to_owned(),
            agent: Agent::new_with_config(agent_config(Some(CALL_TIMEOUT), Some(IDLE_TIMEOUT))),
            file_agent: Agent::new_with_config(agent_config(None, Some(IDLE_TIMEOUT))),
        })
    }

    /// With `limit` as the whole time of each small call, such as of one
    /// that somebody waits for.
    #[must_use]
    pub fn with_call_limit(mut self, limit: Duration) -> SyncClient {
        let idle = IDLE_TIMEOUT.min(limit);
        self.agent = Agent::new_with_config(agent_config(Some(limit), Some(idle)));
        self
    }

    pub fn status(&self) -> Result<Status, SyncError> {
        let (status, bytes) = call(
            &self.agent,
            &self.address,
            "GET",
            "api/v1/status",
            None,
            Payload::Empty,
        )?;
        if status != 200 {
            return Err(refusal(status, &bytes));
        }
        let status: Status = serde_json::from_slice(&bytes).map_err(|_| SyncError::NotAServer)?;
        if status.api == API {
            Ok(status)
        } else {
            Err(SyncError::Unsupported)
        }
    }

    /// The other accounts of the server that can be written to, by name.
    pub fn contacts(&self) -> Result<Vec<Contact>, SyncError> {
        self.json("GET", "api/v1/users", Payload::Empty, false)
    }

    /// Reports the position of this device for a live sharing. `LiveEnded`
    /// when the share was ended or replaced, `NoRecipient` when nobody is
    /// left to see it.
    pub fn live_report(&self, report: &LiveReport) -> Result<(), SyncError> {
        let body = to_json(report)?;
        self.no_content("PUT", "api/v1/live", Payload::Json(&body))
    }

    /// Ends the sharing `share`; no error if it is not running.
    pub fn live_end(&self, share: Uuid) -> Result<(), SyncError> {
        self.no_content(
            "DELETE",
            &format!("api/v1/live?share={share}"),
            Payload::Empty,
        )
    }

    /// The positions others share with this account right now.
    pub fn live_seen(&self) -> Result<Vec<LiveSeen>, SyncError> {
        self.json("GET", "api/v1/live", Payload::Empty, true)
    }

    /// Asks the server to wake this device through Apple when a message
    /// comes; replaces an earlier registration of the device. `WrongTopic`
    /// when the server wakes another app, `NotFound` when it wakes none.
    pub fn push_register(&self, device: &PushDevice) -> Result<(), SyncError> {
        let body = to_json(device)?;
        self.answered_204("PUT", "api/v1/push", Payload::Json(&body))
    }

    /// Stops waking this device; no error if it was not registered.
    pub fn push_unregister(&self) -> Result<(), SyncError> {
        self.answered_204("DELETE", "api/v1/push", Payload::Empty)
    }

    /// A new access to the relay that carries the sound of calls.
    pub fn turn_access(&self) -> Result<TurnAccess, SyncError> {
        self.json("POST", "api/v1/calls/turn", Payload::Empty, false)
    }

    /// Asks the server to wake this device through Apple when a call comes;
    /// otherwise as [`SyncClient::push_register`].
    pub fn call_push_register(&self, device: &CallPushDevice) -> Result<(), SyncError> {
        let body = to_json(device)?;
        self.answered_204("PUT", "api/v1/calls/push", Payload::Json(&body))
    }

    /// Stops waking this device for calls; no error if it was not registered.
    pub fn call_push_unregister(&self) -> Result<(), SyncError> {
        self.answered_204("DELETE", "api/v1/calls/push", Payload::Empty)
    }

    /// One page of the changes after `since`; the caller goes on with `next`
    /// while `more` is set.
    pub fn changes(&self, since: i64) -> Result<Changes, SyncError> {
        self.json(
            "GET",
            &format!("api/v1/sync/changes?since={since}"),
            Payload::Empty,
            true,
        )
    }

    /// Whether the server has something after `since`, asked with one
    /// request the server holds up to `wait_secs` while there is nothing.
    /// Its whole time is limited to `wait_secs` and ten seconds more.
    pub fn wait_changes(&self, since: i64, wait_secs: u32) -> Result<bool, SyncError> {
        let limit = Duration::from_secs(u64::from(wait_secs) + WAIT_MARGIN_SECS);
        let agent = Agent::new_with_config(agent_config(Some(limit), None));
        let path = format!("api/v1/sync/changes?since={since}&wait={wait_secs}&limit=1");
        let changes: Changes = self.json_on(&agent, "GET", &path, Payload::Empty, true)?;
        Ok(!changes.items.is_empty())
    }

    /// At most 100 items and 8 MiB per call. The outcomes come in the order of `items`.
    pub fn push(&self, items: &[Item]) -> Result<Vec<PushOutcome>, SyncError> {
        let body = to_json(&PushItems {
            items: items.to_vec(),
        })?;
        let result: PushResult =
            self.json("POST", "api/v1/sync/items", Payload::Json(&body), true)?;
        if result.results.len() == items.len() {
            Ok(result.results)
        } else {
            Err(SyncError::NotAServer)
        }
    }

    /// Uploads what the server lacks of `source` and commits. `progress(done, total)` after every chunk.
    pub fn upload(
        &self,
        sha: &[u8; 32],
        size: u64,
        source: &mut (impl Read + Seek),
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), SyncError> {
        let hex = sha_hex(sha);
        let begin = to_json(&BeginFile {
            sha256: hex.clone(),
            size,
        })?;
        let state: FileState = self.json("POST", "api/v1/files", Payload::Json(&begin), true)?;
        if state.complete {
            return Ok(());
        }
        if state.received > size {
            return Err(SyncError::NotAServer);
        }
        let mut offset = state.received;
        let mut resyncs = 0;
        let mut chunk = Vec::new();
        while offset < size {
            if cancel.load(Ordering::Relaxed) {
                return Err(SyncError::Cancelled);
            }
            let len = (size - offset).min(UPLOAD_CHUNK as u64);
            chunk.clear();
            read_chunk(source, offset, len, &mut chunk)?;
            let (status, bytes) = call(
                &self.file_agent,
                &self.address,
                "PUT",
                &format!("api/v1/files/{hex}?offset={offset}"),
                Some(&self.token),
                Payload::Bytes(&chunk),
            )?;
            match status {
                200 => {
                    let answer: Received =
                        serde_json::from_slice(&bytes).map_err(|_| SyncError::NotAServer)?;
                    if answer.received != offset + len {
                        return Err(SyncError::NotAServer);
                    }
                    offset = answer.received;
                    progress(offset, size);
                }
                409 if is_error(&bytes, code::WRONG_OFFSET) => {
                    // Another piece of this file is on its way, or this one
                    // arrived after all: go on where the server stands.
                    resyncs += 1;
                    let known: Received =
                        serde_json::from_slice(&bytes).map_err(|_| SyncError::NotAServer)?;
                    if resyncs > MAX_RESYNC || known.received > size {
                        return Err(SyncError::Server(409));
                    }
                    offset = known.received;
                    thread::sleep(RESYNC_PAUSE);
                }
                _ => return Err(refusal(status, &bytes)),
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(SyncError::Cancelled);
        }
        let (status, bytes) = call(
            &self.agent,
            &self.address,
            "POST",
            &format!("api/v1/files/{hex}/commit"),
            Some(&self.token),
            Payload::Empty,
        )?;
        match status {
            204 => Ok(()),
            200..=299 => Err(SyncError::NotAServer),
            _ => Err(refusal(status, &bytes)),
        }
    }

    /// Continues `part` (its length is where to go on), checks the SHA-256 of the whole file.
    /// A part that is too long is dropped, as is what the server sent of a
    /// file that is shorter than `size` (`ChecksumMismatch`). The finished, checked file stays at `part`.
    pub fn download(
        &self,
        sha: &[u8; 32],
        size: u64,
        part: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), SyncError> {
        let mut have = match fs::metadata(part) {
            Ok(meta) => meta.len(),
            Err(e) if e.kind() == ErrorKind::NotFound => 0,
            Err(_) => return Err(SyncError::LocalFile),
        };
        if have > size {
            fs::remove_file(part).map_err(|_| SyncError::LocalFile)?;
            have = 0;
        }
        if have < size {
            self.fetch(sha, size, part, have, cancel, progress)?;
        } else if size == 0 {
            // Nothing to fetch, but the empty file must be there to be checked.
            create(part)?;
        }
        verify(sha, part, cancel)
    }

    /// Appends the bytes from `have` on to `part`.
    fn fetch(
        &self,
        sha: &[u8; 32],
        size: u64,
        part: &Path,
        have: u64,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), SyncError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(SyncError::Cancelled);
        }
        let url = format!("{}api/v1/files/{}", self.address, sha_hex(sha));
        let mut request = self
            .file_agent
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token));
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let mut response = request.call().map_err(transport_error)?;
        let status = response.status().as_u16();
        let mut done = have;
        let mut file = match (status, have) {
            (206, 1..) => append_to(part)?,
            // The server sent all of it, whatever was asked for.
            (200, _) => {
                done = 0;
                create(part)?
            }
            // The server's file is not longer than the part: that part is
            // not a beginning of it. Start that file over.
            (416, 1..) => {
                let _ = read_answer(&mut response);
                fs::remove_file(part).map_err(|_| SyncError::LocalFile)?;
                return Err(SyncError::ChecksumMismatch);
            }
            _ => {
                let bytes = read_answer(&mut response)?;
                return Err(refusal(status, &bytes));
            }
        };
        // Such an answer tells where it ends: one that breaks off before is an error.
        let has_end = ["content-length", "transfer-encoding"]
            .iter()
            .any(|name| response.headers().contains_key(*name));
        let mut body = response.into_body().into_reader().take(size - done);
        let mut buffer = vec![0u8; DOWNLOAD_STEP];
        while done < size {
            if cancel.load(Ordering::Relaxed) {
                return Err(SyncError::Cancelled);
            }
            let n = match body.read(&mut buffer) {
                // All of the server's file, but less than the size named:
                // no further try brings more.
                Ok(0) if has_end => {
                    drop(file);
                    fs::remove_file(part).map_err(|_| SyncError::LocalFile)?;
                    return Err(SyncError::ChecksumMismatch);
                }
                Ok(0) => return Err(SyncError::Unreachable),
                Ok(n) => n,
                Err(_) => return Err(SyncError::Unreachable),
            };
            file.write_all(&buffer[..n]).map_err(write_error)?;
            done += n as u64;
            progress(done, size);
        }
        file.flush().map_err(write_error)
    }

    /// A call answered with `204`.
    fn no_content(&self, method: &str, path: &str, payload: Payload<'_>) -> Result<(), SyncError> {
        let (status, bytes) = call(
            &self.agent,
            &self.address,
            method,
            path,
            Some(&self.token),
            payload,
        )?;
        match status {
            204 => Ok(()),
            200..=299 => Err(SyncError::NotAServer),
            404 => Err(missing_route(&bytes)),
            _ => Err(refusal(status, &bytes)),
        }
    }

    /// A call answered with `204`, where a `404` is a refusal like any other.
    fn answered_204(
        &self,
        method: &str,
        path: &str,
        payload: Payload<'_>,
    ) -> Result<(), SyncError> {
        let (status, bytes) = call(
            &self.agent,
            &self.address,
            method,
            path,
            Some(&self.token),
            payload,
        )?;
        match status {
            204 => Ok(()),
            200..=299 => Err(SyncError::NotAServer),
            _ => Err(refusal(status, &bytes)),
        }
    }

    /// A call answered with `200` and a JSON body. `sync_route`: a `404` that
    /// is not `accounts_off` means the server does not know the route. A
    /// server of the previous milestone answers unknown routes with `401`
    /// instead (`SignedOut`): whether a server synchronises is told by
    /// `status().sync`, which a caller asks first.
    fn json<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        payload: Payload<'_>,
        sync_route: bool,
    ) -> Result<T, SyncError> {
        self.json_on(&self.agent, method, path, payload, sync_route)
    }

    /// [`SyncClient::json`] with another agent.
    fn json_on<T: DeserializeOwned>(
        &self,
        agent: &Agent,
        method: &str,
        path: &str,
        payload: Payload<'_>,
        sync_route: bool,
    ) -> Result<T, SyncError> {
        let (status, bytes) = call(
            agent,
            &self.address,
            method,
            path,
            Some(&self.token),
            payload,
        )?;
        if status != 200 {
            return Err(if sync_route && status == 404 {
                missing_route(&bytes)
            } else {
                refusal(status, &bytes)
            });
        }
        serde_json::from_slice(&bytes).map_err(|_| SyncError::NotAServer)
    }
}

/// A `404` on a route every server with sync has: the server does not know
/// it. Not the way to recognise an older server; see `json`.
fn missing_route(bytes: &[u8]) -> SyncError {
    match serde_json::from_slice::<ErrorBody>(bytes) {
        Ok(body) if body.error == code::ACCOUNTS_OFF => SyncError::AccountsOff,
        Ok(_) => SyncError::NoSync,
        Err(_) => SyncError::NotAServer,
    }
}

fn is_error(bytes: &[u8], wanted: &str) -> bool {
    serde_json::from_slice::<ErrorBody>(bytes).is_ok_and(|body| body.error == wanted)
}

/// `len` bytes of `source` from `offset` on, appended to `chunk`.
fn read_chunk(
    source: &mut (impl Read + Seek),
    offset: u64,
    len: u64,
    chunk: &mut Vec<u8>,
) -> Result<(), SyncError> {
    source
        .seek(SeekFrom::Start(offset))
        .map_err(|_| SyncError::LocalFile)?;
    source
        .take(len)
        .read_to_end(chunk)
        .map_err(|_| SyncError::LocalFile)?;
    if chunk.len() as u64 == len {
        Ok(())
    } else {
        Err(SyncError::LocalFile)
    }
}

fn append_to(part: &Path) -> Result<File, SyncError> {
    OpenOptions::new()
        .append(true)
        .open(part)
        .map_err(write_error)
}

fn create(part: &Path) -> Result<File, SyncError> {
    File::create(part).map_err(write_error)
}

/// What a failed write of a fetched file means: a full disk stops the round.
fn write_error(error: std::io::Error) -> SyncError {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => SyncError::DeviceFull,
        _ => SyncError::LocalFile,
    }
}

/// The SHA-256 of all of `part` is `sha`; if not, `part` is deleted.
fn verify(sha: &[u8; 32], part: &Path, cancel: &AtomicBool) -> Result<(), SyncError> {
    let mut file = File::open(part).map_err(|_| SyncError::LocalFile)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; DOWNLOAD_STEP];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(SyncError::Cancelled);
        }
        let n = file.read(&mut buffer).map_err(|_| SyncError::LocalFile)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let found: [u8; 32] = hash.finalize().into();
    if &found == sha {
        return Ok(());
    }
    drop(file);
    let _ = fs::remove_file(part);
    Err(SyncError::ChecksumMismatch)
}
