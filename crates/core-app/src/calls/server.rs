//! What the server of the account can do for calls, and asking it to wake
//! this phone through Apple when one comes.
//!
//! The registration follows that for messages (`wake.rs`): the phone's token
//! is never kept, logged or put into an error, and the server forgets it with
//! the device when that is signed out ([`App::finish_sign_outs`] later, if it
//! was not reached).

use std::time::Duration;

use core_sync::error::SyncError;
use core_sync::sync_client::SyncClient;
use core_sync::wire::CallPushDevice;

use crate::app::{Shared, now_ms};
use crate::messages::owner;
use crate::sync::access_of;
use crate::{App, AppError};

/// The server that last said it connects calls, empty if it does not.
const SERVER_KEY: &str = "call.server";
/// A request of this module takes at most this long.
const CALL_LIMIT: Duration = Duration::from_secs(20);

/// Asks `server` whether it connects calls. One behind `https` counts as one
/// that does not: the connection for calls has no TLS.
pub(super) fn asks(server: &str, token: &str, limit: Duration) -> Result<bool, SyncError> {
    if server.starts_with("https://") {
        return Ok(false);
    }
    let client = SyncClient::new(server, token)?;
    Ok(client.with_call_limit(limit).status()?.calls)
}

impl Shared {
    /// The server of the open account, the access to it, and whether it is
    /// known to connect calls; `None` without an access.
    pub(super) fn call_access(&self) -> Result<Option<(String, String, bool)>, AppError> {
        let inner = self.inner();
        let Some(user) = owner(&inner.storage) else {
            return Ok(None);
        };
        let Ok((server, token)) = access_of(&inner, user)? else {
            return Ok(None);
        };
        let known = inner.storage.setting(SERVER_KEY)?.as_ref() == Some(&server);
        Ok(Some((server, token, known)))
    }

    /// Keeps what `server` said last.
    pub(super) fn note_calls(&self, server: &str, calls: bool) -> Result<(), AppError> {
        let known = if calls { server } else { "" };
        let storage = &mut self.inner().storage;
        if storage.setting(SERVER_KEY)?.as_deref() != Some(known) {
            storage.set_setting(SERVER_KEY, known, now_ms())?;
        }
        Ok(())
    }
}

impl App {
    /// Whether the server of the account connects calls, asked right now.
    /// [`AppError::NotSignedIn`] without an access to it.
    pub fn calls_available(&self) -> Result<bool, AppError> {
        let access = self.shared.call_access()?;
        let (server, token, _) = access.ok_or(AppError::NotSignedIn)?;
        let calls = asks(&server, &token, CALL_LIMIT).map_err(AppError::Sync)?;
        self.shared.note_calls(&server, calls)?;
        if calls {
            // The thread may have been told otherwise a while ago.
            self.shared.calls.change(|state, _| state.try_now());
        }
        Ok(calls)
    }

    /// What was found out last about the server of the account, without
    /// asking; `false` without an access and for a server not asked yet.
    pub fn calls_known(&self) -> Result<bool, AppError> {
        let access = self.shared.call_access()?;
        Ok(access.is_some_and(|(_, _, known)| known))
    }

    /// Has the server wake this device for calls with Apple's `token`, which
    /// is not the one for messages; replaces an earlier registration.
    /// `WrongTopic` if the server wakes another app than `topic` (without
    /// `.voip`).
    pub fn call_push_register(
        &self,
        token: String,
        sandbox: bool,
        topic: String,
    ) -> Result<(), AppError> {
        let client = self.push_client()?.ok_or(AppError::NotSignedIn)?;
        let device = CallPushDevice {
            token,
            sandbox,
            topic,
        };
        client.call_push_register(&device).map_err(AppError::Sync)
    }

    /// Has the server stop waking this device for calls. Nothing is asked,
    /// and nothing is wrong, without an access.
    pub fn call_push_unregister(&self) -> Result<(), AppError> {
        match self.push_client()? {
            Some(client) => client.call_push_unregister().map_err(AppError::Sync),
            None => Ok(()),
        }
    }

    fn push_client(&self) -> Result<Option<SyncClient>, AppError> {
        let Some((server, token, _)) = self.shared.call_access()? else {
            return Ok(None);
        };
        let client = SyncClient::new(&server, &token).map_err(AppError::Sync)?;
        Ok(Some(client.with_call_limit(CALL_LIMIT)))
    }
}
