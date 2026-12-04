//! Who may send something to this Base: pairing codes, sessions and the
//! signatures of requests. Codes and sessions are only in memory, the paired
//! devices in the database.

use std::sync::atomic::Ordering;
use std::sync::{MutexGuard, PoisonError};

use core_storage::{DeviceRow, Scope, StorageError};
use serde::Deserialize;
use uuid::Uuid;

use super::import::tell;
use super::uploads::delete_partials;
use super::{Pairing, Receiver, Reply, TransferEvent, error_body};
use crate::accounts::scope_of;
use crate::transfer::wire::{
    self, Handshake, Hello, HelloReply, PairCode, PairRequest, RequestParts, ResponseParts, Secret,
};
use crate::{AppError, TransferError};

/// How long a pairing code is valid.
const PAIRING_MS: i64 = 10 * 60 * 1000;
/// A confirmed session ends this long after its last request.
const SESSION_MS: i64 = 30 * 60 * 1000;
/// A session without any valid request ends this long after its `hello`.
const UNCONFIRMED_MS: i64 = 60 * 1000;
/// Confirmed sessions of each device.
const MAX_CONFIRMED: usize = 2;
/// Unconfirmed sessions of all devices together.
const MAX_UNCONFIRMED: usize = 8;

const MAX_NAME_CHARS: usize = 64;
const DEFAULT_NAME: &str = "iPhone";

#[derive(Default)]
pub(super) struct AuthState {
    /// The code being shown, as long as no device used it. It stays after it
    /// expired, so that a late device is told why it is refused.
    open: Option<OpenPairing>,
    /// Device and end of the codes that were used: until then the same
    /// installation may repeat its `pair`.
    used: Vec<(Uuid, i64)>,
    /// The oldest first.
    sessions: Vec<Session>,
}

struct OpenPairing {
    device_id: Uuid,
    key: Secret,
    expires_at_ms: i64,
    /// Whose the device becomes: the scope of the app when the code was made.
    scope: Scope,
    /// `Shared::scope_changes` then: once the scope changed, the code is void.
    scope_change: u64,
}

struct Session {
    id: Uuid,
    device_id: Uuid,
    installation_id: Uuid,
    key: Secret,
    /// The counter of the last valid request; 0 before the first one, which
    /// confirms the session.
    counter: u64,
    /// When the session began or, once confirmed, had its last valid request.
    last_ms: i64,
}

impl Session {
    fn confirmed(&self) -> bool {
        self.counter > 0
    }

    fn alive(&self, now_ms: i64) -> bool {
        let limit = if self.confirmed() {
            SESSION_MS
        } else {
            UNCONFIRMED_MS
        };
        now_ms.saturating_sub(self.last_ms) < limit
    }
}

impl AuthState {
    fn session(&mut self, id: Uuid, now_ms: i64) -> Option<&mut Session> {
        self.sessions
            .iter_mut()
            .find(|s| s.id == id && s.alive(now_ms))
    }

    /// Adds an unconfirmed session, if need be in place of the oldest
    /// unconfirmed one, never of a confirmed one.
    fn add_session(&mut self, session: Session, now_ms: i64) {
        self.sessions.retain(|s| s.alive(now_ms));
        while self.sessions.iter().filter(|s| !s.confirmed()).count() >= MAX_UNCONFIRMED {
            let Some(oldest) = self.sessions.iter().position(|s| !s.confirmed()) else {
                break;
            };
            self.sessions.remove(oldest);
        }
        self.sessions.push(session);
    }

    /// Ends the confirmed sessions of a device beyond the limit, those unused
    /// for longest first, but never `keep`, which was just confirmed.
    fn limit_confirmed(&mut self, device_id: Uuid, keep: Uuid) {
        loop {
            let confirmed = || {
                self.sessions
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.device_id == device_id && s.confirmed())
            };
            if confirmed().count() <= MAX_CONFIRMED {
                return;
            }
            let Some((unused, _)) = confirmed()
                .filter(|(_, s)| s.id != keep)
                .min_by_key(|(_, s)| s.last_ms)
            else {
                return;
            };
            self.sessions.remove(unused);
        }
    }

    /// Makes the code being shown invalid, with the sessions begun with it.
    fn void_open(&mut self) {
        if let Some(open) = self.open.take() {
            self.sessions.retain(|s| s.device_id != open.device_id);
        }
    }
}

/// What an installation may do with the id of a device.
enum Access {
    /// Everything: it is the paired device with this key.
    Paired(Secret),
    /// Only pair, with the code being shown, until it expires; the device
    /// then belongs to `scope`.
    Open {
        key: Secret,
        expires_at_ms: i64,
        scope: Scope,
    },
    /// Nothing: another installation used the code.
    Taken,
    /// Nothing: there is no such device (any more) and no such code.
    Unknown,
}

/// The head of a signed request, its headers just as they came (empty if
/// missing).
#[derive(Debug, Clone)]
pub struct SignedHead {
    pub method: String,
    /// Path and query.
    pub target: String,
    /// [`wire::SESSION_HEADER`]
    pub session: String,
    /// [`wire::COUNTER_HEADER`]
    pub counter: String,
    /// [`wire::DIGEST_HEADER`]
    pub digest: String,
    /// [`wire::MAC_HEADER`]
    pub mac: String,
    pub content_length: u64,
}

/// A request with a valid signature whose body has not been read yet. Only
/// [`Receiver::authorize`] makes one, and each is answered only once.
#[derive(Debug)]
pub struct Authorized {
    session_id: Uuid,
    device_id: Uuid,
    installation_id: Uuid,
    key: Secret,
    method: String,
    target: String,
    counter: u64,
    content_length: u64,
    digest: [u8; 32],
}

impl Authorized {
    pub(super) fn device_id(&self) -> Uuid {
        self.device_id
    }

    pub(super) fn installation_id(&self) -> Uuid {
        self.installation_id
    }

    pub(super) fn method(&self) -> &str {
        &self.method
    }

    pub(super) fn target(&self) -> &str {
        &self.target
    }

    /// Whether `body` is the one the signature is for.
    pub(super) fn is_body(&self, body: &[u8]) -> bool {
        u64::try_from(body.len()) == Ok(self.content_length) && wire::sha256(body) == self.digest
    }

    /// A signed answer to this request.
    pub(super) fn reply(&self, status: u16, body: Vec<u8>) -> Reply {
        let response = ResponseParts {
            counter: self.counter,
            status,
            body: &body,
        };
        let mac = Some(wire::to_hex(&response.sign(&self.key)));
        Reply { status, body, mac }
    }

    /// A signed error.
    pub(super) fn error(&self, status: u16, code: &str) -> Reply {
        self.reply(status, error_body(code))
    }
}

/// Reads the headers and nothing that merely looks like them.
fn parse_head(head: &SignedHead) -> Option<(Uuid, u64, [u8; 32], [u8; 32])> {
    let counter: u64 = head.counter.parse().ok()?;
    if counter == 0 || counter.to_string() != head.counter {
        return None;
    }
    Some((
        wire::parse_id(&head.session)?,
        counter,
        wire::parse_hex(&head.digest)?,
        wire::parse_hex(&head.mac)?,
    ))
}

/// The largest body of a signed request.
fn max_body(method: &str, target: &str) -> u64 {
    let is_chunk = method == "PUT"
        && target
            .strip_prefix(wire::PATH_PREFIX)
            .is_some_and(|path| path.starts_with("uploads/"));
    if is_chunk {
        wire::MAX_CHUNK
    } else {
        wire::MAX_JSON
    }
}

fn is_pair(method: &str, target: &str) -> bool {
    method == "POST" && target == wire::PAIR_TARGET
}

/// The name of a device as it is shown.
fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    match name.trim_end() {
        "" => DEFAULT_NAME.to_owned(),
        name => name.to_owned(),
    }
}

impl Receiver {
    fn auth(&self) -> MutexGuard<'_, AuthState> {
        self.auth.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Looks up what an installation may do. It stays true as long as `auth`
    /// is locked: devices are only stored and removed under that lock.
    fn access(
        &self,
        auth: &AuthState,
        device_id: Uuid,
        installation_id: Uuid,
    ) -> Result<Access, StorageError> {
        let device = self.shared.inner().storage.transfer_device(device_id)?;
        Ok(match (device, &auth.open) {
            (Some(device), _) if device.installation_id == installation_id => {
                Access::Paired(device.key.into())
            }
            (Some(_), _) => Access::Taken,
            (None, Some(open)) if open.device_id == device_id && self.unchanged(open) => {
                Access::Open {
                    key: open.key.clone(),
                    expires_at_ms: open.expires_at_ms,
                    scope: open.scope,
                }
            }
            (None, _) => Access::Unknown,
        })
    }

    /// Whether the scope of the app is still the one `open` was made in.
    fn unchanged(&self, open: &OpenPairing) -> bool {
        self.shared.scope_changes.load(Ordering::SeqCst) == open.scope_change
    }

    // --- pairing and devices ------------------------------------------------

    /// Makes a code for one device, valid for ten minutes. `address` is where
    /// devices reach this Base. A code made earlier becomes invalid unless a
    /// device has used it. The device becomes the signed-in account's, so
    /// with accounts on this Base someone must be signed in
    /// ([`AppError::NotSignedIn`]).
    pub fn start_pairing(&self, address: &str, now_ms: i64) -> Result<Pairing, AppError> {
        if !wire::is_address(address) {
            return Err(TransferError::PairCode.into());
        }
        let (scope, scope_change) = {
            // Both under the lock under which the scope changes.
            let inner = self.shared.inner();
            let scope_change = self.shared.scope_changes.load(Ordering::SeqCst);
            (inner.storage.scope(), scope_change)
        };
        if scope == Scope::Nobody {
            return Err(AppError::NotSignedIn);
        }
        let code = PairCode {
            address: address.to_owned(),
            base_id: self.base_id,
            device_id: wire::random_id()?,
            key: Secret::random()?,
        };
        let expires_at_ms = now_ms.saturating_add(PAIRING_MS);
        let mut auth = self.auth();
        auth.void_open();
        auth.used.retain(|(_, end_ms)| now_ms < *end_ms);
        auth.open = Some(OpenPairing {
            device_id: code.device_id,
            key: code.key.clone(),
            expires_at_ms,
            scope,
            scope_change,
        });
        Ok(Pairing {
            code,
            expires_at_ms,
        })
    }

    /// The code is not shown any more: it becomes invalid unless a device has
    /// used it.
    pub fn close_pairing(&self) {
        self.auth().void_open();
    }

    /// Removes a device with its key, its sessions and its unfinished uploads;
    /// it can send nothing from now on, and cannot use its code again. What it
    /// sent completely stays. Only a device of the signed-in account, like
    /// those [`Receiver::devices`] lists: [`StorageError::NotFound`] for others.
    pub fn remove_device(&self, id: Uuid) -> Result<(), AppError> {
        let partials = {
            let mut auth = self.auth();
            let mut inner = self.shared.inner();
            let device = inner.storage.transfer_device(id)?;
            if device.is_some_and(|device| scope_of(device.owner) != inner.storage.scope()) {
                return Err(StorageError::NotFound(id).into());
            }
            inner.storage.delete_transfer_device(id)?;
            auth.used.retain(|(device_id, _)| *device_id != id);
            auth.sessions.retain(|s| s.device_id != id);
            delete_partials(&mut inner.storage, |row| row.device_id == id)
        };
        let deleted = partials
            .map_err(AppError::from)
            .and_then(|ids| self.shared.delete_files(&ids));
        // The device is gone even if something of its uploads is left, which
        // is deleted when Base cleans up.
        tell(&self.shared, &TransferEvent::Devices);
        deleted
    }

    /// Ends all sessions; the devices stay paired.
    pub fn end_sessions(&self) {
        self.auth().sessions.clear();
    }

    /// Whether anyone could send something: there is a paired device, of
    /// any account, or a valid code. If the devices cannot be read, nobody can.
    pub fn active(&self, now_ms: i64) -> bool {
        let open = self
            .auth()
            .open
            .as_ref()
            .is_some_and(|open| now_ms < open.expires_at_ms);
        let devices = self.shared.inner().storage.transfer_devices_of_all_owners();
        open || devices.is_ok_and(|devices| !devices.is_empty())
    }

    // --- sessions -----------------------------------------------------------

    /// Answers `POST hello`: begins a session that is worth nothing until its
    /// first valid request. The code is not used up by this.
    pub fn hello(&self, body: &[u8], now_ms: i64) -> Reply {
        self.try_hello(body, now_ms)
            .unwrap_or_else(|_| Reply::refused_with(500, "internal"))
    }

    fn try_hello(&self, body: &[u8], now_ms: i64) -> Result<Reply, AppError> {
        /// What every version of the message has.
        #[derive(Deserialize)]
        struct AnyHello {
            version: u32,
        }

        if u64::try_from(body.len()).map_or(true, |length| length > wire::MAX_HELLO) {
            return Ok(Reply::refused(413));
        }
        match serde_json::from_slice::<AnyHello>(body) {
            Ok(hello) if hello.version == wire::VERSION => {}
            Ok(_) => return Ok(Reply::refused_with(426, "transfer_version")),
            Err(_) => return Ok(Reply::refused_with(400, "bad_request")),
        }
        let Ok(hello) = serde_json::from_slice::<Hello>(body) else {
            return Ok(Reply::refused_with(400, "bad_request"));
        };
        let handshake = Handshake {
            base_id: self.base_id,
            device_id: hello.device_id,
            installation_id: hello.installation_id,
            session_id: wire::random_id()?,
            client_nonce: hello.client_nonce,
            server_nonce: wire::random_bytes()?,
        };

        let mut auth = self.auth();
        let key = match self.access(&auth, hello.device_id, hello.installation_id)? {
            Access::Paired(key) => key,
            Access::Open {
                key, expires_at_ms, ..
            } if now_ms < expires_at_ms => key,
            Access::Open { .. } => return Ok(Reply::refused_with(403, "pair_expired")),
            Access::Taken => return Ok(Reply::refused_with(403, "pair_used")),
            Access::Unknown => return Ok(Reply::refused(401)),
        };
        auth.add_session(
            Session {
                id: handshake.session_id,
                device_id: handshake.device_id,
                installation_id: handshake.installation_id,
                key: handshake.session_key(&key),
                counter: 0,
                last_ms: now_ms,
            },
            now_ms,
        );
        drop(auth);

        let reply = HelloReply {
            base_id: handshake.base_id,
            session_id: handshake.session_id,
            server_nonce: handshake.server_nonce,
            proof: handshake.proof(&key),
        };
        let body = serde_json::to_vec(&reply).map_err(|_| TransferError::Internal)?;
        Ok(Reply::unsigned(200, body))
    }

    /// Checks the head of a signed request, before its body is read. Whoever
    /// gets the `Err` sends it as the answer and reads no body.
    ///
    /// A request without a valid signature changes nothing. Neither does one
    /// with an old counter, so that repeating a recorded request cannot keep a
    /// session alive.
    pub fn authorize(&self, head: &SignedHead, now_ms: i64) -> Result<Authorized, Reply> {
        let (session_id, counter, digest, tag) = parse_head(head).ok_or(Reply::refused(401))?;
        let request = match self.auth().session(session_id, now_ms) {
            Some(session) => Authorized {
                session_id,
                device_id: session.device_id,
                installation_id: session.installation_id,
                key: session.key.clone(),
                method: head.method.clone(),
                target: head.target.clone(),
                counter,
                content_length: head.content_length,
                digest,
            },
            None => return Err(Reply::refused(401)),
        };
        let parts = RequestParts {
            method: &request.method,
            target: &request.target,
            counter,
            content_length: request.content_length,
            digest: &digest,
        };
        if !parts.verify(&request.key, &tag) {
            return Err(Reply::refused(401));
        }

        // The session may have ended while the lock was free.
        let mut auth = self.auth();
        let session = auth
            .session(session_id, now_ms)
            .ok_or(Reply::refused(401))?;
        if counter <= session.counter {
            return Err(Reply::refused(409));
        }
        session.counter = counter;
        session.last_ms = session.last_ms.max(now_ms);
        auth.limit_confirmed(request.device_id, session_id);
        let allowed = self.allowed(&auth, &request);
        drop(auth);

        match allowed {
            Ok(true) => {}
            Ok(false) => return Err(Reply::refused(401)),
            Err(_) => return Err(request.error(500, "internal")),
        }
        if request.content_length > max_body(&request.method, &request.target) {
            return Err(Reply::refused(413));
        }
        Ok(request)
    }

    /// Whether the sender of a request with a valid signature may (still) make
    /// it: anything if it is paired, else only pair. It may also ask to pair
    /// with a code that was used or expired, to be told so.
    fn allowed(&self, auth: &AuthState, request: &Authorized) -> Result<bool, StorageError> {
        if !auth.sessions.iter().any(|s| s.id == request.session_id) {
            return Ok(false);
        }
        Ok(
            match self.access(auth, request.device_id, request.installation_id)? {
                Access::Paired(_) => true,
                Access::Open { .. } | Access::Taken => is_pair(&request.method, &request.target),
                Access::Unknown => false,
            },
        )
    }

    /// Like `allowed`, for a request whose body has been read.
    pub(super) fn may_proceed(&self, request: &Authorized) -> Result<bool, StorageError> {
        self.allowed(&self.auth(), request)
    }

    /// Answers `POST pair`, the only thing that uses up a code.
    pub(super) fn pair(&self, request: &Authorized, body: &[u8], now_ms: i64) -> Reply {
        let Ok(PairRequest { name }) = serde_json::from_slice(body) else {
            return request.error(400, "bad_request");
        };
        let done = || request.reply(200, b"{}".to_vec());
        let expired = || request.error(403, "pair_expired");
        {
            let mut auth = self.auth();
            if !auth.sessions.iter().any(|s| s.id == request.session_id) {
                return Reply::refused(401);
            }
            match self.access(&auth, request.device_id, request.installation_id) {
                Ok(Access::Open {
                    key,
                    expires_at_ms,
                    scope,
                }) if now_ms < expires_at_ms => {
                    let device = DeviceRow {
                        id: request.device_id,
                        installation_id: request.installation_id,
                        name: clean_name(&name),
                        key: *key.as_bytes(),
                        paired_at: now_ms,
                        last_sent_at: None,
                        owner: None,
                    };
                    let mut inner = self.shared.inner_as(None);
                    // The scope may have changed since the code was checked.
                    let open = auth.open.as_ref();
                    if !open.is_some_and(|open| self.unchanged(open)) {
                        return Reply::refused(401);
                    }
                    inner.act_as(scope);
                    let stored = inner.storage.save_transfer_device(&device);
                    drop(inner);
                    if stored.is_err() {
                        return request.error(500, "internal");
                    }
                    auth.open = None;
                    auth.used.push((request.device_id, expires_at_ms));
                }
                Ok(Access::Open { .. }) => return expired(),
                // The answer to an earlier `pair` was lost.
                Ok(Access::Paired(_)) => {
                    let repeatable = auth
                        .used
                        .iter()
                        .any(|(id, end_ms)| *id == request.device_id && now_ms < *end_ms);
                    return if repeatable { done() } else { expired() };
                }
                Ok(Access::Taken) => return request.error(403, "pair_used"),
                Ok(Access::Unknown) => return Reply::refused(401),
                Err(_) => return request.error(500, "internal"),
            }
        }
        tell(&self.shared, &TransferEvent::Devices);
        done()
    }
}
