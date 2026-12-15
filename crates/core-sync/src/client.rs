//! The client of the account interface. One request per call, no state apart
//! from the address. The device token is a parameter of each call and goes
//! only to the address this client was made for; redirects are never followed.

use std::fmt;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use ureq::config::Config;
use ureq::http::Response;
use ureq::{Agent, Body};
use uuid::Uuid;

use crate::error::SyncError;
use crate::text::normalize_address;
use crate::wire::{
    API, ChangePassword, CheckPassword, DeviceCode, DeviceInfo, ErrorBody, Login, Me,
    RedeemDeviceCode, RedeemInvite, Session, Status, code,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const MAX_ANSWER: u64 = 1 << 20;

pub struct AccountClient {
    /// `http://host:port/`, as `normalize_address` writes it.
    address: String,
    agent: Agent,
}

// By hand: the address may be all that identifies a private server.
impl fmt::Debug for AccountClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountClient").finish_non_exhaustive()
    }
}

fn config() -> Config {
    agent_config(Some(REQUEST_TIMEOUT), None)
}

/// `global` is the time of a whole call, `idle` the time without a byte
/// moving in either direction; `None` is no limit.
pub(crate) fn agent_config(global: Option<Duration>, idle: Option<Duration>) -> Config {
    Agent::config_builder()
        // A redirect is an answer like any other; it must not take the token elsewhere.
        .max_redirects(0)
        // The JSON body of a refusal is read like any other.
        .http_status_as_error(false)
        // Not even one from the environment.
        .proxy(None)
        .timeout_resolve(Some(CONNECT_TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(global)
        .timeout_per_read(idle)
        .timeout_per_write(idle)
        .max_idle_connections(0)
        .build()
}

/// What a call hands over: nothing, or a JSON body.
pub(crate) enum Payload<'a> {
    Empty,
    Json(&'a [u8]),
    /// Raw bytes of a file.
    Bytes(&'a [u8]),
}

impl AccountClient {
    pub fn new(address: &str) -> Result<AccountClient, SyncError> {
        let address = normalize_address(address).ok_or(SyncError::BadAddress)?;
        Ok(AccountClient {
            address,
            agent: Agent::new_with_config(config()),
        })
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn status(&self) -> Result<Status, SyncError> {
        let status: Status = self.json("GET", "api/v1/status", None, Payload::Empty)?;
        if status.api == API {
            Ok(status)
        } else {
            Err(SyncError::Unsupported)
        }
    }

    pub fn redeem_invite(&self, request: &RedeemInvite) -> Result<Session, SyncError> {
        self.post_json("api/v1/invites/redeem", None, request)
    }

    pub fn login(&self, request: &Login) -> Result<Session, SyncError> {
        self.post_json("api/v1/login", None, request)
    }

    pub fn redeem_device_code(&self, request: &RedeemDeviceCode) -> Result<Session, SyncError> {
        self.post_json("api/v1/device-codes/redeem", None, request)
    }

    pub fn me(&self, token: &str) -> Result<Me, SyncError> {
        self.json("GET", "api/v1/me", Some(token), Payload::Empty)
    }

    pub fn device_code(&self, token: &str) -> Result<DeviceCode, SyncError> {
        self.json("POST", "api/v1/device-codes", Some(token), Payload::Empty)
    }

    pub fn devices(&self, token: &str) -> Result<Vec<DeviceInfo>, SyncError> {
        self.json("GET", "api/v1/devices", Some(token), Payload::Empty)
    }

    pub fn remove_device(&self, token: &str, device: Uuid) -> Result<(), SyncError> {
        self.no_content(
            "DELETE",
            &format!("api/v1/devices/{device}"),
            Some(token),
            Payload::Empty,
        )
    }

    pub fn check_password(&self, token: &str, password: &str) -> Result<(), SyncError> {
        let body = to_json(&CheckPassword {
            password: password.to_owned(),
        })?;
        self.no_content(
            "POST",
            "api/v1/password/check",
            Some(token),
            Payload::Json(&body),
        )
    }

    pub fn change_password(&self, token: &str, request: &ChangePassword) -> Result<(), SyncError> {
        let body = to_json(request)?;
        self.no_content("POST", "api/v1/password", Some(token), Payload::Json(&body))
    }

    fn post_json<T: DeserializeOwned>(
        &self,
        path: &str,
        token: Option<&str>,
        request: &impl Serialize,
    ) -> Result<T, SyncError> {
        let body = to_json(request)?;
        self.json("POST", path, token, Payload::Json(&body))
    }

    /// A call answered with `200` and a JSON body.
    fn json<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        payload: Payload<'_>,
    ) -> Result<T, SyncError> {
        let (status, bytes) = self.send(method, path, token, payload)?;
        if status != 200 {
            return Err(refusal(status, &bytes));
        }
        serde_json::from_slice(&bytes).map_err(|_| SyncError::NotAServer)
    }

    /// A call answered with `204`.
    fn no_content(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        payload: Payload<'_>,
    ) -> Result<(), SyncError> {
        let (status, bytes) = self.send(method, path, token, payload)?;
        match status {
            204 => Ok(()),
            200..=299 => Err(SyncError::NotAServer),
            _ => Err(refusal(status, &bytes)),
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        payload: Payload<'_>,
    ) -> Result<(u16, Vec<u8>), SyncError> {
        call(&self.agent, &self.address, method, path, token, payload)
    }
}

/// The status and the body of the answer, whatever the status is. A
/// `Retry-After` header is carried into the body of a `429` that lacks
/// the field.
pub(crate) fn call(
    agent: &Agent,
    address: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    payload: Payload<'_>,
) -> Result<(u16, Vec<u8>), SyncError> {
    let url = format!("{address}{path}");
    let authorization = token.map(|token| format!("Bearer {token}"));
    let result = match (method, payload) {
        ("GET" | "DELETE", _) => {
            let mut request = if method == "GET" {
                agent.get(&url)
            } else {
                agent.delete(&url)
            };
            if let Some(value) = &authorization {
                request = request.header("Authorization", value);
            }
            request.call()
        }
        (_, Payload::Json(body)) => {
            let mut request = if method == "PUT" {
                agent.put(&url)
            } else {
                agent.post(&url)
            };
            if let Some(value) = &authorization {
                request = request.header("Authorization", value);
            }
            request
                .header("Content-Type", "application/json")
                .send(body)
        }
        (_, Payload::Bytes(body)) => {
            let mut request = if method == "PUT" {
                agent.put(&url)
            } else {
                agent.post(&url)
            };
            if let Some(value) = &authorization {
                request = request.header("Authorization", value);
            }
            request
                .header("Content-Type", "application/octet-stream")
                .send(body)
        }
        (_, Payload::Empty) => {
            let mut request = agent.post(&url);
            if let Some(value) = &authorization {
                request = request.header("Authorization", value);
            }
            request.send_empty()
        }
    };
    let mut response = result.map_err(transport_error)?;
    let status = response.status().as_u16();
    let retry_after = retry_after(&response);
    let bytes = read_answer(&mut response)?;
    if status == 429 {
        return Ok((status, with_retry_after(bytes, retry_after)));
    }
    Ok((status, bytes))
}

/// The small body of an answer, capped.
pub(crate) fn read_answer(response: &mut Response<Body>) -> Result<Vec<u8>, SyncError> {
    response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_to_vec()
        .map_err(transport_error)
}

pub(crate) fn to_json(value: &impl Serialize) -> Result<Vec<u8>, SyncError> {
    // Plain structs of strings cannot fail to serialise.
    serde_json::to_vec(value).map_err(|_| SyncError::BadAddress)
}

fn retry_after(response: &Response<Body>) -> Option<u64> {
    response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok())
}

/// The `429` body with `retry_after_s` filled from the header if it is missing.
fn with_retry_after(bytes: Vec<u8>, header: Option<u64>) -> Vec<u8> {
    let Ok(mut body) = serde_json::from_slice::<ErrorBody>(&bytes) else {
        return bytes;
    };
    if body.retry_after_s.is_none() {
        body.retry_after_s = header;
    }
    serde_json::to_vec(&body).unwrap_or(bytes)
}

/// No connection and no answer in time are `Unreachable`; an answer that
/// cannot be one of a ZeroGrid server is `NotAServer`.
pub(crate) fn transport_error(error: ureq::Error) -> SyncError {
    use ureq::Error::{BadUri, BodyExceedsLimit, Http, Protocol, RedirectFailed, TooManyRedirects};
    match error {
        BodyExceedsLimit(_) | Protocol(_) | Http(_) | RedirectFailed | TooManyRedirects => {
            SyncError::NotAServer
        }
        BadUri(_) => SyncError::BadAddress,
        _ => SyncError::Unreachable,
    }
}

/// The error of a refusal, by status and the `error` of its body.
pub(crate) fn refusal(status: u16, bytes: &[u8]) -> SyncError {
    let Ok(body) = serde_json::from_slice::<ErrorBody>(bytes) else {
        // A redirect, a router page, anything but our error body.
        return SyncError::NotAServer;
    };
    match (status, body.error.as_str()) {
        (404, code::ACCOUNTS_OFF) => SyncError::AccountsOff,
        (404, "not_found") => SyncError::NotFound,
        (401, code::UNAUTHORIZED) => SyncError::SignedOut,
        (401, code::WRONG_CREDENTIALS) => SyncError::WrongCredentials,
        (400, code::INVALID_CODE) => SyncError::InvalidCode,
        (400, code::EXPIRED_CODE) => SyncError::ExpiredCode,
        (400, code::WEAK_PASSWORD) => SyncError::WeakPassword,
        (403, code::DISABLED) => SyncError::Disabled,
        (409, code::LIVE_ENDED) => SyncError::LiveEnded,
        (409, code::NO_RECIPIENT) => SyncError::NoRecipient,
        (409, code::WRONG_TOPIC) => SyncError::WrongTopic,
        (413, code::TOO_LARGE) => SyncError::TooLarge,
        (422, code::CHECKSUM) => SyncError::ChecksumMismatch,
        (507, code::NO_SPACE) => SyncError::ServerFull,
        (429, code::TOO_MANY_ATTEMPTS) => SyncError::TooManyAttempts {
            retry_after_s: body.retry_after_s.unwrap_or(1).max(1),
        },
        _ => SyncError::Server(status),
    }
}
