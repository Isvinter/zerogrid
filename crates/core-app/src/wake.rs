//! Asking the server to wake this phone through Apple when a message comes.
//!
//! The phone's token and preview key only pass through here to the server of
//! the account: they are never kept, logged or put into an error. Every
//! request takes at most [`CALL_LIMIT`] and none holds `Shared::inner`.

use std::time::Duration;

use core_sync::sync_client::SyncClient;
use core_sync::wire::PushDevice;

use crate::app::now_ms;
use crate::messages::owner;
use crate::sync::access_of;
use crate::{App, AppError};

/// Whether this device wants to be woken, "0" for no.
const WAKE_KEY: &str = "chat.wake";
/// The server that last said it wakes this app, empty if it does not.
const SERVER_KEY: &str = "chat.wake_server";
/// A request of this module takes at most this long.
const CALL_LIMIT: Duration = Duration::from_secs(20);

impl App {
    /// Whether this device wants to be woken when a message comes, whoever is
    /// signed in; on unless turned off.
    pub fn push_wanted(&self) -> Result<bool, AppError> {
        let value = self.shared.inner().storage.setting(WAKE_KEY)?;
        Ok(value.is_none_or(|value| value != "0"))
    }

    pub fn push_set_wanted(&self, on: bool) -> Result<(), AppError> {
        let value = if on { "1" } else { "0" };
        let storage = &mut self.shared.inner().storage;
        Ok(storage.set_setting(WAKE_KEY, value, now_ms())?)
    }

    /// The address of the server of the account if it wakes the app `topic`,
    /// otherwise `None`. [`AppError::NotSignedIn`] without an access to ask
    /// with.
    pub fn push_server(&self, topic: String) -> Result<Option<String>, AppError> {
        let (server, client) = self.wake_client()?.ok_or(AppError::NotSignedIn)?;
        let status = client.status().map_err(AppError::Sync)?;
        let wakes = status.wake && status.wake_topic.as_deref() == Some(topic.as_str());
        let known = if wakes { server.as_str() } else { "" };
        {
            let storage = &mut self.shared.inner().storage;
            if storage.setting(SERVER_KEY)?.as_deref() != Some(known) {
                storage.set_setting(SERVER_KEY, known, now_ms())?;
            }
        }
        Ok(wakes.then_some(server))
    }

    /// What [`App::push_server`] found last, without asking: the address of
    /// the server of the account if it woke this app then. `None` without an
    /// access, and for a server that was not asked yet.
    pub fn push_server_known(&self) -> Result<Option<String>, AppError> {
        let inner = self.shared.inner();
        let Some(user) = owner(&inner.storage) else {
            return Ok(None);
        };
        let Ok((server, _)) = access_of(&inner, user)? else {
            return Ok(None);
        };
        let known = inner.storage.setting(SERVER_KEY)?;
        Ok(known.filter(|known| *known == server))
    }

    /// Has the server wake this device with Apple's `token`; replaces an
    /// earlier registration. `WrongTopic` if the server wakes another app.
    pub fn push_register(
        &self,
        token: String,
        sandbox: bool,
        topic: String,
        preview_key: String,
    ) -> Result<(), AppError> {
        let (_, client) = self.wake_client()?.ok_or(AppError::NotSignedIn)?;
        let device = PushDevice {
            token,
            sandbox,
            topic,
            preview_key,
        };
        client.push_register(&device).map_err(AppError::Sync)
    }

    /// Has the server stop waking this device. Nothing is asked, and nothing
    /// is wrong, without an access.
    pub fn push_unregister(&self) -> Result<(), AppError> {
        match self.wake_client()? {
            Some((_, client)) => client.push_unregister().map_err(AppError::Sync),
            None => Ok(()),
        }
    }

    /// The server of the open account and a client with its access, if there
    /// is one; the lock is free again when this returns.
    fn wake_client(&self) -> Result<Option<(String, SyncClient)>, AppError> {
        let access = {
            let inner = self.shared.inner();
            let Some(user) = owner(&inner.storage) else {
                return Ok(None);
            };
            access_of(&inner, user)?
        };
        let Ok((server, token)) = access else {
            return Ok(None);
        };
        let client = SyncClient::new(&server, &token).map_err(AppError::Sync)?;
        Ok(Some((server, client.with_call_limit(CALL_LIMIT))))
    }
}
