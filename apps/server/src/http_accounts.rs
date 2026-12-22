//! The account interface: redeeming codes, logging in, and what a device
//! token may do. Every account call runs on the blocking threads, as Argon2
//! takes tens of milliseconds. Passwords, codes and tokens never reach a log
//! line or an error body.

use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use core_sync::text::normalize_login;
use core_sync::wire::{ChangePassword, CheckPassword, Login, RedeemDeviceCode, RedeemInvite, code};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use uuid::Uuid;

use crate::accounts::{Accounts, AccountsError, Caller};
use crate::http::{
    App, BodyError, Peer, bearer, blocking, content_length, error, read_body, reply,
};

/// Largest body of an account request.
const MAX_BODY_LEN: usize = 16 << 10;

/// The routes that need no login.
pub(crate) fn open_routes() -> Router<App> {
    Router::new()
        .route("/api/v1/invites/redeem", post(redeem_invite))
        .route("/api/v1/login", post(login))
        .route("/api/v1/device-codes/redeem", post(redeem_device_code))
}

/// The routes behind `require_device`.
pub(crate) fn device_routes() -> Router<App> {
    Router::new()
        .route("/api/v1/me", get(me))
        .route("/api/v1/device-codes", post(device_code))
        .route("/api/v1/devices", get(devices))
        .route("/api/v1/devices/{id}", delete(remove_device))
        .route("/api/v1/password", post(change_password))
        .route("/api/v1/password/check", post(check_password))
        .route("/api/v1/users", get(contacts))
}

/// Why a request is not answered with its result.
pub(crate) enum Refused {
    /// A fixed error body.
    Error(StatusCode, &'static str),
    /// The limiter holds the request back for this many seconds.
    Blocked(u64),
    Accounts(AccountsError),
}

impl From<AccountsError> for Refused {
    fn from(e: AccountsError) -> Self {
        Refused::Accounts(e)
    }
}

impl From<std::io::Error> for Refused {
    fn from(e: std::io::Error) -> Self {
        Refused::Accounts(AccountsError::Io(e))
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        match self {
            Refused::Error(status, code) => error(status, code),
            Refused::Blocked(wait) => {
                let mut response = reply(
                    StatusCode::TOO_MANY_REQUESTS,
                    json!({"error": code::TOO_MANY_ATTEMPTS, "retry_after_s": wait}),
                );
                response
                    .headers_mut()
                    .insert(header::RETRY_AFTER, HeaderValue::from(wait));
                response
            }
            Refused::Accounts(e) => accounts_error(e),
        }
    }
}

fn accounts_error(e: AccountsError) -> Response {
    match e {
        AccountsError::InvalidLogin
        | AccountsError::InvalidName
        | AccountsError::LoginTaken
        | AccountsError::UnknownUser => error(StatusCode::BAD_REQUEST, code::BAD_REQUEST),
        AccountsError::WeakPassword => error(StatusCode::BAD_REQUEST, code::WEAK_PASSWORD),
        AccountsError::WrongCredentials => error(StatusCode::UNAUTHORIZED, code::WRONG_CREDENTIALS),
        AccountsError::InvalidCode => error(StatusCode::BAD_REQUEST, code::INVALID_CODE),
        AccountsError::ExpiredCode => error(StatusCode::BAD_REQUEST, code::EXPIRED_CODE),
        AccountsError::Unauthorized => error(StatusCode::UNAUTHORIZED, code::UNAUTHORIZED),
        AccountsError::Disabled => error(StatusCode::FORBIDDEN, code::DISABLED),
        AccountsError::UnknownDevice => error(StatusCode::NOT_FOUND, "not_found"),
        // None of these holds a secret.
        AccountsError::Random
        | AccountsError::Io(_)
        | AccountsError::Db(_)
        | AccountsError::SchemaTooNew { .. } => {
            eprintln!("zerogrid-server: accounts: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "internal")
        }
    }
}

pub(crate) type Answer = Result<Response, Refused>;

/// Lets a request through only with a device token, and hands the handler
/// its `Caller`. The upload key is no device token.
pub(crate) async fn require_device(
    State(app): State<App>,
    mut request: Request,
    next: Next,
) -> Answer {
    let caller = authenticate(&app, request.headers()).await?;
    request.extensions_mut().insert(caller);
    Ok(next.run(request).await)
}

/// The caller of the device token in `headers`, checked now: the device
/// still exists and its account is not disabled.
pub(crate) async fn authenticate(app: &App, headers: &HeaderMap) -> Result<Caller, Refused> {
    let accounts = accounts_of(app)?;
    let token = bearer(headers)
        .and_then(|token| std::str::from_utf8(token).ok())
        .ok_or(Refused::Error(StatusCode::UNAUTHORIZED, code::UNAUTHORIZED))?
        .to_owned();
    Ok(blocking(move || accounts.authenticate(&token, now_ms())).await?)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

pub(crate) fn accounts_of(app: &App) -> Result<Arc<Accounts>, Refused> {
    app.accounts
        .clone()
        .ok_or(Refused::Error(StatusCode::NOT_FOUND, code::ACCOUNTS_OFF))
}

/// The JSON body, at most 16 KiB.
pub(crate) async fn json_body<T: DeserializeOwned>(
    app: &App,
    headers: &HeaderMap,
    body: Body,
) -> Result<T, Refused> {
    json_body_up_to(app, headers, body, MAX_BODY_LEN).await
}

/// The JSON body, at most `limit` bytes.
pub(crate) async fn json_body_up_to<T: DeserializeOwned>(
    app: &App,
    headers: &HeaderMap,
    body: Body,
    limit: usize,
) -> Result<T, Refused> {
    let too_large = Refused::Error(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
    if content_length(headers).is_some_and(|len| len > limit as u64) {
        return Err(too_large);
    }
    let bytes = read_body(body, limit, app.body_idle)
        .await
        .map_err(|e| match e {
            BodyError::TooLarge => too_large,
            BodyError::Idle => Refused::Error(StatusCode::REQUEST_TIMEOUT, "timeout"),
            BodyError::Broken => Refused::Error(StatusCode::BAD_REQUEST, code::BAD_REQUEST),
        })?;
    serde_json::from_slice(&bytes)
        .map_err(|_| Refused::Error(StatusCode::BAD_REQUEST, code::BAD_REQUEST))
}

pub(crate) fn ok_json(value: &impl Serialize) -> Answer {
    Ok((StatusCode::OK, Json(value)).into_response())
}

pub(crate) fn no_content() -> Answer {
    Ok(StatusCode::NO_CONTENT.into_response())
}

fn ip_key(peer: Option<Extension<Peer>>) -> String {
    match peer {
        Some(Extension(Peer(addr))) => format!("ip:{}", addr.ip()),
        None => "ip:unknown".into(),
    }
}

fn user_key(caller: &Caller) -> String {
    format!("user:{}", caller.user.id)
}

/// Wrong passwords and codes count against the limiter; nothing else does.
fn is_guess(e: &AccountsError) -> bool {
    matches!(
        e,
        AccountsError::WrongCredentials | AccountsError::InvalidCode | AccountsError::ExpiredCode
    )
}

/// Tries `attempt` unless one of `keys` is blocked, without looking at the
/// password or code then. A wrong guess counts against every key; success
/// clears `clears`.
async fn limited<T: Send + 'static>(
    app: &App,
    keys: Vec<String>,
    clears: Option<String>,
    attempt: impl FnOnce(&Accounts) -> Result<T, AccountsError> + Send + 'static,
) -> Result<T, Refused> {
    let accounts = accounts_of(app)?;
    let limiter = app.limiter.clone();
    blocking(move || {
        let _turn = limiter.one_at_a_time();
        let now = Instant::now();
        if let Some(wait) = keys
            .iter()
            .filter_map(|key| limiter.blocked(key, now))
            .max()
        {
            return Err(Refused::Blocked(wait));
        }
        match attempt(&accounts) {
            Ok(value) => {
                if let Some(key) = &clears {
                    limiter.succeeded(key);
                }
                Ok(value)
            }
            Err(e) => {
                if is_guess(&e) {
                    let now = Instant::now();
                    for key in &keys {
                        limiter.failed(key, now);
                    }
                }
                Err(Refused::Accounts(e))
            }
        }
    })
    .await
}

async fn redeem_invite(
    State(app): State<App>,
    peer: Option<Extension<Peer>>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    accounts_of(&app)?;
    let request: RedeemInvite = json_body(&app, &headers, body).await?;
    let session = limited(&app, vec![ip_key(peer)], None, move |accounts| {
        accounts.redeem_invite(&request, now_ms())
    })
    .await?;
    ok_json(&session)
}

async fn login(
    State(app): State<App>,
    peer: Option<Extension<Peer>>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    accounts_of(&app)?;
    let request: Login = json_body(&app, &headers, body).await?;
    let name_key = normalize_login(&request.login).map(|login| format!("login:{login}"));
    let keys = name_key.iter().cloned().chain([ip_key(peer)]).collect();
    let session = limited(&app, keys, name_key, move |accounts| {
        accounts.login(&request, now_ms())
    })
    .await?;
    ok_json(&session)
}

async fn redeem_device_code(
    State(app): State<App>,
    peer: Option<Extension<Peer>>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    accounts_of(&app)?;
    let request: RedeemDeviceCode = json_body(&app, &headers, body).await?;
    let session = limited(&app, vec![ip_key(peer)], None, move |accounts| {
        accounts.redeem_device_code(&request, now_ms())
    })
    .await?;
    ok_json(&session)
}

async fn me(State(app): State<App>, Extension(caller): Extension<Caller>) -> Answer {
    let accounts = accounts_of(&app)?;
    ok_json(&blocking(move || accounts.me(&caller)).await?)
}

async fn device_code(State(app): State<App>, Extension(caller): Extension<Caller>) -> Answer {
    let accounts = accounts_of(&app)?;
    ok_json(&blocking(move || accounts.device_code(&caller, now_ms())).await?)
}

async fn devices(State(app): State<App>, Extension(caller): Extension<Caller>) -> Answer {
    let accounts = accounts_of(&app)?;
    ok_json(&blocking(move || accounts.devices(&caller)).await?)
}

async fn contacts(State(app): State<App>, Extension(caller): Extension<Caller>) -> Answer {
    let accounts = accounts_of(&app)?;
    ok_json(&blocking(move || accounts.contacts(&caller)).await?)
}

async fn remove_device(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    path: Result<Path<String>, PathRejection>,
) -> Answer {
    let accounts = accounts_of(&app)?;
    let device = path
        .ok()
        .and_then(|Path(id)| Uuid::parse_str(&id).ok())
        .ok_or(Refused::Error(StatusCode::NOT_FOUND, "not_found"))?;
    blocking(move || accounts.remove_device(&caller, device)).await?;
    // A signed-out device shares nothing and calls nobody any more.
    app.live.device_gone(device);
    if let Some(calls) = &app.calls {
        calls.device_gone(device);
    }
    no_content()
}

async fn change_password(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let request: ChangePassword = json_body(&app, &headers, body).await?;
    let key = user_key(&caller);
    limited(&app, vec![key.clone()], Some(key), move |accounts| {
        accounts.change_password(&caller, &request)
    })
    .await?;
    no_content()
}

async fn check_password(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let request: CheckPassword = json_body(&app, &headers, body).await?;
    let key = user_key(&caller);
    limited(&app, vec![key.clone()], Some(key), move |accounts| {
        accounts.check_password(&caller, &request.password)
    })
    .await?;
    no_content()
}
