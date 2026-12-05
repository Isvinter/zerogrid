//! Publishing installed regions to a ZeroGrid server (`apps/server`): its
//! address and key, what it has, uploads and removal.
//!
//! The key lives in the settings and in the headers of requests, nowhere
//! else: no returned value, error or log line holds it.
//!
//! [`server`] makes the requests, [`upload`] runs an upload until the
//! server lists the region.

mod server;
mod upload;

use std::sync::atomic::AtomicBool;

use core_maps::{MapsError, is_plain_name};
use serde::Serialize;

use crate::AppError;
use crate::app::{App, now_ms};
use server::{Failed, Server};
use upload::{Local, Reporter, Upload};

/// Settings key holding the address of the server; accounts of Base take
/// scheme and host from it (see `accounts.rs`).
pub(crate) const SERVER_SETTING: &str = "publish.server";
/// Settings key holding the upload key of the server.
const KEY_SETTING: &str = "publish.key";

/// For requests that nobody cancels: they end by their timeouts.
static NEVER: AtomicBool = AtomicBool::new(false);

/// Where Base publishes to. The key itself never leaves the core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishTarget {
    /// Normalised (`http://host:port/`); empty if none is set.
    pub address: String,
    pub key_set: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishState {
    NotPublished,
    /// The server lists the installed version.
    Current,
    ServerOlder,
    ServerNewer,
}

/// An installed region and what the server has of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishedRegion {
    pub id: String,
    pub state: PublishState,
    /// The version the server lists, if any.
    pub server_version: Option<String>,
}

/// A region the server lists that is not installed here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerOnlyRegion {
    pub id: String,
    pub name: String,
    pub version: String,
    pub size: u64,
}

/// Why nothing (or not everything) can be done with the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerProblem {
    /// No connection, or no answer.
    Unreachable,
    /// Something answers, but not as a ZeroGrid server.
    NotAServer,
    /// The server does not take the key (or none is set).
    WrongKey,
}

/// Everything the "Server" part of the region list needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishOverview {
    /// Empty if no server is set; then everything else is empty too.
    pub address: String,
    pub key_set: bool,
    pub problem: Option<ServerProblem>,
    /// Free space the server reports.
    pub free_bytes: Option<u64>,
    /// The server has accounts, so this device can sign in there.
    pub accounts: bool,
    /// All installed regions, if the catalog of the server could be read.
    pub regions: Vec<PublishedRegion>,
    pub server_only: Vec<ServerOnlyRegion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishPhase {
    Uploading,
    /// The server checks the files.
    Verifying,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishProgress {
    pub region: String,
    pub phase: PublishPhase,
    /// Bytes the server has (or is being sent).
    pub done: u64,
    pub total: u64,
}

impl From<ServerProblem> for AppError {
    fn from(problem: ServerProblem) -> Self {
        match problem {
            ServerProblem::Unreachable => AppError::PublishUnreachable,
            ServerProblem::NotAServer => AppError::PublishNotAServer,
            ServerProblem::WrongKey => AppError::PublishWrongKey,
        }
    }
}

impl App {
    pub fn publish_target(&self) -> Result<PublishTarget, AppError> {
        let (address, key) = self.publish_settings()?;
        Ok(PublishTarget {
            address,
            key_set: !key.is_empty(),
        })
    }

    /// Stores both; an empty key keeps the stored one. Returns the normalised address.
    pub fn set_publish_target(&self, address: &str, key: &str) -> Result<PublishTarget, AppError> {
        let address = normalise_address(address);
        let key = key.trim();
        {
            let now = now_ms();
            let storage = &mut self.shared.inner().storage;
            storage.set_setting(SERVER_SETTING, &address, now)?;
            if !key.is_empty() {
                storage.set_setting(KEY_SETTING, key, now)?;
            }
        }
        self.publish_target()
    }

    /// What the server has of the installed regions. Asks the server, which
    /// takes at most about 5 s when it cannot be reached; never fails
    /// because of the server: that is told in `problem`.
    pub fn publish_overview(&self) -> Result<PublishOverview, AppError> {
        let (address, key) = self.publish_settings()?;
        let mut overview = PublishOverview {
            address: address.clone(),
            key_set: !key.is_empty(),
            problem: None,
            free_bytes: None,
            accounts: false,
            regions: Vec::new(),
            server_only: Vec::new(),
        };
        if address.is_empty() {
            return Ok(overview);
        }
        let server = Server::new(address, key);
        match server.status(&NEVER) {
            Ok(status) => {
                overview.free_bytes = status.free_bytes;
                overview.accounts = status.accounts;
            }
            Err(problem) => {
                overview.problem = Some(problem);
                return Ok(overview);
            }
        }
        overview.problem = server.check_key(&NEVER).err();
        // The catalog needs no key: the states are told with a wrong one too.
        let catalog = match server.catalog(&NEVER) {
            Ok(catalog) => catalog,
            Err(problem) => {
                overview.problem = Some(problem);
                return Ok(overview);
            }
        };
        let installed = self.shared.maps.store().installed();
        overview.regions = installed
            .iter()
            .map(|region| {
                let local = &region.manifest;
                let entry = catalog.regions.iter().find(|entry| entry.id == local.id);
                // Versions are build times, compared as text like everywhere.
                let state = match entry {
                    None => PublishState::NotPublished,
                    Some(entry) if entry.version == local.version => PublishState::Current,
                    Some(entry) if entry.version < local.version => PublishState::ServerOlder,
                    Some(_) => PublishState::ServerNewer,
                };
                PublishedRegion {
                    id: local.id.clone(),
                    state,
                    server_version: entry.map(|entry| entry.version.clone()),
                }
            })
            .collect();
        overview.server_only = catalog
            .regions
            .into_iter()
            .filter(|entry| !installed.iter().any(|r| r.manifest.id == entry.id))
            .map(|entry| ServerOnlyRegion {
                id: entry.id,
                name: entry.name,
                version: entry.version,
                size: entry.size,
            })
            .collect();
        Ok(overview)
    }

    /// Uploads installed region `id` and publishes it. Blocks until done;
    /// `progress` is called at most every 150 ms. Setting `cancel` stops with
    /// `publish_cancelled`; what the server has so far stays there, and the
    /// next call continues from it. While this runs, the region cannot be
    /// installed, deleted, shown or hidden.
    pub fn publish_region(
        &self,
        id: &str,
        replace_newer: bool,
        progress: &mut dyn FnMut(PublishProgress),
        cancel: &AtomicBool,
    ) -> Result<(), AppError> {
        let server = self.publish_server()?;
        let store = self.shared.maps.store();
        let _lock = store.lock_region(id)?;
        let region = Local::read(store, id)?;
        let manifest = &region.manifest;
        if manifest.files.is_empty() || manifest.size == 0 {
            return Err(AppError::PublishEmptyRegion);
        }
        let catalog = server.catalog(cancel);
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(AppError::PublishCancelled);
        }
        let newer = catalog?
            .regions
            .iter()
            .any(|entry| entry.id == id && entry.version > manifest.version);
        if newer && !replace_newer {
            return Err(AppError::PublishServerNewer);
        }
        let report = Reporter::new(
            id,
            manifest.files.iter().map(|file| file.size).sum(),
            progress,
        );
        Upload::new(&server, &region, report, cancel).run()
    }

    /// Takes region `id` out of the catalog of the server; the region in
    /// Base stays as it is. A region the server does not list is no error.
    pub fn unpublish_region(&self, id: &str) -> Result<(), AppError> {
        let server = self.publish_server()?;
        if !is_plain_name(id) {
            return Err(MapsError::UnknownRegion(id.to_string()).into());
        }
        let answer = server
            .remove_package(id, &NEVER)
            .map_err(|_: Failed| AppError::PublishUnreachable)?;
        match (answer.status, answer.code()) {
            (204, _) | (404, Some("unknown_package")) => Ok(()),
            (401, _) => Err(AppError::PublishWrongKey),
            (500..=599, _) => Err(AppError::PublishUnreachable),
            _ => Err(AppError::PublishNotAServer),
        }
    }

    /// Address and key; both empty if not set.
    fn publish_settings(&self) -> Result<(String, String), AppError> {
        let inner = self.shared.inner();
        let address = inner.storage.setting(SERVER_SETTING)?.unwrap_or_default();
        let key = inner.storage.setting(KEY_SETTING)?.unwrap_or_default();
        Ok((address, key))
    }

    fn publish_server(&self) -> Result<Server, AppError> {
        let (address, key) = self.publish_settings()?;
        if address.is_empty() {
            return Err(AppError::PublishNoServer);
        }
        Ok(Server::new(address, key))
    }
}

/// `host:port` becomes `http://host:port/`; no white space, exactly one `/`
/// at the end. Blank means no server.
fn normalise_address(address: &str) -> String {
    let address: String = address.chars().filter(|c| !c.is_whitespace()).collect();
    let address = address.trim_end_matches('/');
    if address.is_empty() {
        return String::new();
    }
    if address.contains("://") {
        format!("{address}/")
    } else {
        format!("http://{address}/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_normalised() {
        for (given, expected) in [
            ("", ""),
            ("  ", ""),
            ("10.8.0.1:8770", "http://10.8.0.1:8770/"),
            (" 10.8.0.1 :8770\n", "http://10.8.0.1:8770/"),
            (
                "https://maps.example/zerogrid//",
                "https://maps.example/zerogrid/",
            ),
        ] {
            assert_eq!(normalise_address(given), expected, "{given:?}");
        }
    }
}
