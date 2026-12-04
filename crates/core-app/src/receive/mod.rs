//! The side of Base that receives tours and flights. It does not know about
//! HTTP: the server passes on what it got and sends back the [`Reply`].
//!
//! What a device sends belongs to the account that paired it, whoever is
//! signed in (see `accounts.rs`). So once the device or the upload is read by
//! its id, which every scope may, everything else runs in the scope of its
//! owner (`Shared::inner_as`). The lists of devices and questions follow
//! the scope of the app; what cleans up sees the uploads of every owner.

mod auth;
mod import;
mod uploads;

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use uuid::Uuid;

use crate::app::{Shared, now_ms};
use crate::transfer::wire::{self, PairCode};
use crate::{App, AppError, TransferError};

use auth::AuthState;
pub use auth::{Authorized, SignedHead};
pub(crate) use import::ImportQueue;
pub use import::{ItemKind, Question, QuestionKind};
pub(crate) use uploads::{IdLocks, sync_dir};

/// The setting with the id of this Base.
const BASE_ID: &str = "transfer.base_id";

/// Reads the free space, in bytes, on the disk a path is on.
type FreeSpace = Arc<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;

/// What a [`Receiver`] needs from outside.
pub struct ReceiverOptions {
    pub free_space: FreeSpace,
}

/// Receives tours and flights from paired devices. It shares the state of the [`App`] it
/// was made from, but does not keep its position source running.
///
/// Methods that depend on the time take it as `now_ms`.
pub struct Receiver {
    shared: Arc<Shared>,
    base_id: Uuid,
    options: ReceiverOptions,
    /// Open pairings and sessions. `Shared::inner` may be locked while this
    /// is, never the other way round, and the listener is called with neither.
    /// See `uploads` for the locks of uploads, which come before both.
    auth: Mutex<AuthState>,
    /// Tells the thread of `import` that this receiver is gone.
    closed: Arc<AtomicBool>,
    /// For tests: answers as a Base that knows nothing of flights.
    flights_refused: AtomicBool,
}

/// A pairing code to show.
#[derive(Debug, Clone)]
pub struct Pairing {
    pub code: PairCode,
    pub expires_at_ms: i64,
}

/// A paired device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceInfo {
    pub id: Uuid,
    pub name: String,
    pub paired_at_ms: i64,
    pub last_sent_at_ms: Option<i64>,
}

/// What [`crate::AppListener::on_transfer`] is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TransferEvent {
    /// A device was paired or removed, or has sent something.
    Devices,
    /// The questions to the user changed.
    Questions,
    /// A tour was taken over, or something new of one Base has.
    Received {
        track_id: Uuid,
        name: Option<String>,
        /// Name of the device that sent it.
        device: String,
        added: usize,
        missing: u32,
        is_new: bool,
        /// The account of whoever paired the device, to which the tour
        /// belongs; `None`: no account.
        owner: Option<Uuid>,
    },
    /// A flight was taken in. `flight` is `None` while its recording waits
    /// for the user to say whether it is of a flight Base has already.
    FlightReceived {
        recording: Uuid,
        flight: Option<Uuid>,
        start_ms: i64,
        /// Name of the device that sent it.
        device: String,
        /// The account of whoever paired the device; `None`: no account.
        owner: Option<Uuid>,
    },
    /// Something a device sent, or the answer to a question about it, could
    /// not be carried out.
    Failed {
        device: String,
        code: String,
        /// The account of whoever paired the device; `None`: no account.
        owner: Option<Uuid>,
    },
}

/// The answer to a request; the body is always JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// The signature ([`wire::MAC_HEADER`]); `None` if the answer is not signed.
    pub mac: Option<String>,
}

impl Reply {
    /// An answer to a request that is not known to come from a device that may
    /// send it.
    fn refused(status: u16) -> Reply {
        Reply::unsigned(status, b"{}".to_vec())
    }

    fn refused_with(status: u16, code: &str) -> Reply {
        Reply::unsigned(status, error_body(code))
    }

    fn unsigned(status: u16, body: Vec<u8>) -> Reply {
        Reply {
            status,
            body,
            mac: None,
        }
    }
}

fn error_body(code: &str) -> Vec<u8> {
    serde_json::json!({ "code": code }).to_string().into_bytes()
}

impl App {
    /// The receiving side of this app, which also imports what arrived. Several
    /// of them share this work. The first call gives this Base its id, which
    /// it keeps. Once it is dropped, an import that is running is finished, but
    /// no other is begun.
    pub fn receiver(&self, options: ReceiverOptions) -> Result<Arc<Receiver>, AppError> {
        let receiver = self.receiver_without_imports(options)?;
        receiver.start_imports()?;
        Ok(receiver)
    }

    /// For tests: takes packages and answers in, but imports nothing, as if
    /// Base ended right after it stored them.
    #[doc(hidden)]
    pub fn receiver_without_imports(
        &self,
        options: ReceiverOptions,
    ) -> Result<Arc<Receiver>, AppError> {
        let receiver = Receiver {
            shared: Arc::clone(&self.shared),
            base_id: base_id(&self.shared)?,
            options,
            auth: Mutex::default(),
            closed: Arc::default(),
            flights_refused: AtomicBool::new(false),
        };
        // What cannot be deleted now is no reason not to receive anything.
        let _ = receiver.clean_up(now_ms());
        Ok(Arc::new(receiver))
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        // Waits for nobody: this may be the import thread itself.
        self.shared.imports.close(&self.closed);
    }
}

fn base_id(shared: &Shared) -> Result<Uuid, AppError> {
    let mut inner = shared.inner();
    match inner.storage.setting(BASE_ID)? {
        // Never replaced by a new one: no device would know this Base any more.
        Some(id) => wire::parse_id(&id).ok_or(AppError::Transfer(TransferError::Internal)),
        None => {
            let id = wire::random_id()?;
            inner
                .storage
                .set_setting(BASE_ID, &id.to_string(), now_ms())?;
            Ok(id)
        }
    }
}

impl Receiver {
    /// The paired devices, the first paired first.
    pub fn devices(&self) -> Result<Vec<DeviceInfo>, AppError> {
        let devices = self.shared.inner().storage.list_transfer_devices()?;
        Ok(devices
            .into_iter()
            .map(|device| DeviceInfo {
                id: device.id,
                name: device.name,
                paired_at_ms: device.paired_at,
                last_sent_at_ms: device.last_sent_at,
            })
            .collect())
    }

    /// For tests: from now on answers like a Base that knows nothing of
    /// flights, or again like this one.
    #[doc(hidden)]
    pub fn set_flights_refused(&self, refused: bool) {
        self.flights_refused.store(refused, Ordering::SeqCst);
    }

    fn takes_flights(&self) -> bool {
        !self.flights_refused.load(Ordering::SeqCst)
    }

    /// Acts on a request [`Receiver::authorize`] let through, once its body has
    /// been read.
    pub fn answer(&self, request: Authorized, body: &[u8], now_ms: i64) -> Reply {
        let intact = request.is_body(body);
        // Whoever was removed meanwhile gets no signed answer, whatever it sent.
        match self.may_proceed(&request) {
            Ok(true) => {}
            Ok(false) => return Reply::refused(401),
            Err(_) => return request.error(500, "internal"),
        }
        if !intact {
            return request.error(400, "bad_request");
        }
        match (request.method(), request.target()) {
            ("POST", wire::PAIR_TARGET) => self.pair(&request, body, now_ms),
            _ => self.transfer(&request, body, now_ms),
        }
    }
}
