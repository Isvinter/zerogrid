//! Registering a device to be woken through Apple, and the preview a woken
//! device fetches with its preview key. That key opens only the preview:
//! it is no device token, and every refusal of a preview looks the same.

use axum::body::Body;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Extension, Router};
use core_sync::wire::{PushDevice, code};
use sha2::{Digest, Sha256};

use crate::accounts::Caller;
use crate::db::DbError;
use crate::http::{App, bearer, blocking, error};
use crate::http_accounts::{Answer, Refused, json_body, no_content, now_ms, ok_json};
use crate::wake::apns::Target;
use crate::wake::store::{Purpose, Registered};

/// Lengths of Apple's device token in hex characters.
pub(crate) const TOKEN_HEX: std::ops::RangeInclusive<usize> = 32..=200;
const PREVIEW_KEY_HEX: usize = 64;
const WAKE_HEX: usize = 32;

/// The routes behind `require_device`.
pub(crate) fn device_routes() -> Router<App> {
    Router::new().route("/api/v1/push", put(register).delete(unregister))
}

/// The routes that check their key themselves.
pub(crate) fn open_routes() -> Router<App> {
    Router::new().route("/api/v1/push/preview/{wake}", get(preview))
}

/// `text` in lower case if it is `lengths` hex characters: the device token
/// ends up in the address of a request to Apple.
pub(crate) fn hex_text(text: &str, lengths: std::ops::RangeInclusive<usize>) -> Option<String> {
    (lengths.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

fn sha256(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

/// Logged; the answer has no details.
pub(crate) fn internal(e: &DbError) -> Refused {
    eprintln!("zerogrid-server: wake: {e}");
    Refused::Error(StatusCode::INTERNAL_SERVER_ERROR, "internal")
}

async fn register(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let Some(wakes) = app.wakes.clone() else {
        return Err(Refused::Error(StatusCode::NOT_FOUND, code::NOT_FOUND));
    };
    let device: PushDevice = json_body(&app, &headers, body).await?;
    let topic_ok = device.topic == wakes.topic();
    let target = hex_text(&device.token, TOKEN_HEX).map(|token| Target {
        token,
        sandbox: device.sandbox,
    });
    let key = hex_text(&device.preview_key, PREVIEW_KEY_HEX..=PREVIEW_KEY_HEX);
    let store = wakes.store();
    let device_id = caller.device;
    // The order of the checks: app, then topic, then the form of the values.
    let registered = blocking(move || {
        if !store.is_trail(device_id)? {
            return Ok(Err(Refused::Error(StatusCode::FORBIDDEN, code::FORBIDDEN)));
        }
        if !topic_ok {
            return Ok(Err(Refused::Error(StatusCode::CONFLICT, code::WRONG_TOPIC)));
        }
        let (Some(target), Some(key)) = (target, key) else {
            return Ok(Err(Refused::Error(
                StatusCode::BAD_REQUEST,
                code::BAD_REQUEST,
            )));
        };
        store
            .register(device_id, &target, &sha256(&key), now_ms())
            .map(Ok)
    })
    .await
    .map_err(|e| internal(&e))??;
    match registered {
        Registered::Done => no_content(),
        Registered::KeyTaken => Err(Refused::Error(StatusCode::BAD_REQUEST, code::BAD_REQUEST)),
    }
}

/// 204 also when the device was not registered, and without `[apple]`.
async fn unregister(State(app): State<App>, Extension(caller): Extension<Caller>) -> Answer {
    forget(app, caller, Purpose::Messages).await
}

/// Forgets the registration of the caller's device for `purpose`.
pub(crate) async fn forget(app: App, caller: Caller, purpose: Purpose) -> Answer {
    let Some(store) = app.wake_store.clone() else {
        return Err(Refused::Error(StatusCode::NOT_FOUND, code::ACCOUNTS_OFF));
    };
    blocking(move || store.unregister(caller.device, purpose))
        .await
        .map_err(|e| internal(&e))?;
    no_content()
}

/// The preview of a wake-up, or `404 not_found` for whatever reason not.
async fn preview(
    State(app): State<App>,
    wake: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
) -> Response {
    let not_found = || error(StatusCode::NOT_FOUND, code::NOT_FOUND);
    let Some(store) = app.wakes.as_ref().map(|wakes| wakes.store()) else {
        return not_found();
    };
    let wake = wake
        .ok()
        .and_then(|Path(wake)| hex_text(&wake, WAKE_HEX..=WAKE_HEX))
        .and_then(|wake| bytes_of(&wake));
    let key = bearer(&headers)
        .and_then(|key| std::str::from_utf8(key).ok())
        .and_then(|key| hex_text(key, PREVIEW_KEY_HEX..=PREVIEW_KEY_HEX));
    let (Some(wake), Some(key)) = (wake, key) else {
        return not_found();
    };
    let hash = sha256(&key);
    match blocking(move || store.preview(&hash, &wake, now_ms())).await {
        Ok(Some(preview)) => ok_json(&preview).unwrap_or_else(IntoResponse::into_response),
        Ok(None) => not_found(),
        Err(e) => internal(&e).into_response(),
    }
}

/// The 16 bytes of 32 lower-case hex characters.
fn bytes_of(hex: &str) -> Option<[u8; 16]> {
    let mut bytes = [0u8; 16];
    for (slot, pair) in bytes.iter_mut().zip(hex.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).ok()?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_checked_and_lowered() {
        assert_eq!(hex_text("AbC1", 4..=4), Some("abc1".into()));
        for bad in ["abc", "abcde", "ab/1", "abg1", "ab c", "äb"] {
            assert_eq!(hex_text(bad, 4..=4), None, "{bad}");
        }
    }

    #[test]
    fn a_wake_reads_as_its_bytes() {
        let bytes = bytes_of("000102030405060708090a0b0c0d0eff").unwrap();
        assert_eq!(bytes[1], 1);
        assert_eq!(bytes[15], 255);
    }
}
