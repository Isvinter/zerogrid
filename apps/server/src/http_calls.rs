//! The interface of voice calls: access to the relay, and the WebSocket
//! through which a device calls and is called, and registering a device to be
//! woken for a call. What is said on the WebSocket is decided in `call_hub`;
//! nothing of it gets into a log or an error body.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use core_sync::call::{MAX_MESSAGE, ToServer};
use core_sync::wire::{CallPushDevice, code};
use tokio::time::Instant;

use crate::accounts::Caller;
use crate::call_hub::{CallHub, Seat};
use crate::calls::Member;
use crate::http::{App, blocking};
use crate::http_accounts::{Answer, Refused, json_body, no_content, now_ms, ok_json};
use crate::http_wake::{self, TOKEN_HEX, hex_text, internal};
use crate::wake::apns::Target;
use crate::wake::store::Purpose;

/// Messages are small, so the usual 128 KiB for each socket are not needed.
const READ_BUFFER: usize = 4 << 10;
/// How long a socket that is to be closed may take to say so.
const GOODBYE: Duration = Duration::from_millis(500);

/// The routes behind `require_device`.
pub(crate) fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/calls/turn", post(turn))
        .route("/api/v1/calls/socket", get(socket))
        .route("/api/v1/calls/push", put(register).delete(unregister))
}

/// The calls, or `404` without `[calls]`.
fn hub_of(app: &App) -> Result<Arc<CallHub>, Refused> {
    app.calls
        .clone()
        .ok_or(Refused::Error(StatusCode::NOT_FOUND, code::NOT_FOUND))
}

async fn turn(State(app): State<App>) -> Answer {
    ok_json(&hub_of(&app)?.turn.access(now_ms() / 1000))
}

/// Registers a phone to be woken when a call comes: the same checks in the
/// same order as for messages.
async fn register(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    hub_of(&app)?;
    let Some(wakes) = app.wakes.clone() else {
        return Err(Refused::Error(StatusCode::NOT_FOUND, code::NOT_FOUND));
    };
    let device: CallPushDevice = json_body(&app, &headers, body).await?;
    let topic_ok = device.topic == wakes.topic();
    let target = hex_text(&device.token, TOKEN_HEX).map(|token| Target {
        token,
        sandbox: device.sandbox,
    });
    let store = wakes.store();
    let refused = blocking(move || {
        if !store.is_trail(caller.device)? {
            return Ok(Some((StatusCode::FORBIDDEN, code::FORBIDDEN)));
        }
        if !topic_ok {
            return Ok(Some((StatusCode::CONFLICT, code::WRONG_TOPIC)));
        }
        let Some(target) = target else {
            return Ok(Some((StatusCode::BAD_REQUEST, code::BAD_REQUEST)));
        };
        store.register_for_calls(caller.device, &target, now_ms())?;
        Ok(None)
    })
    .await
    .map_err(|e| internal(&e))?;
    match refused {
        None => no_content(),
        Some((status, code)) => Err(Refused::Error(status, code)),
    }
}

/// 204 also when the device was not registered, and without calls.
async fn unregister(State(app): State<App>, Extension(caller): Extension<Caller>) -> Answer {
    http_wake::forget(app, caller, Purpose::Calls).await
}

async fn socket(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Answer {
    let hub = hub_of(&app)?;
    let upgrade =
        upgrade.map_err(|_| Refused::Error(StatusCode::BAD_REQUEST, code::BAD_REQUEST))?;
    let place = hub.place().ok_or(Refused::Error(
        StatusCode::SERVICE_UNAVAILABLE,
        code::TOO_MANY_CONNECTIONS,
    ))?;
    let who = Member {
        user: caller.user.id,
        name: caller.user.display,
        device: caller.device,
    };
    Ok(upgrade
        .read_buffer_size(READ_BUFFER)
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        // Without an upgrade this is dropped, and the place with it.
        .on_upgrade(move |socket| async move {
            let _place = place;
            serve(socket, &hub, who).await;
        }))
}

/// Serves the socket until one side ends it.
async fn serve(mut socket: WebSocket, hub: &Arc<CallHub>, who: Member) {
    if let Some(mut seat) = hub.join(who) {
        let closed = seat.closed();
        tokio::select! {
            biased;
            () = closed.cancelled() => {}
            () = talk(&mut socket, hub, &mut seat) => {}
        }
    }
    let _ = tokio::time::timeout(GOODBYE, socket.send(Message::Close(None))).await;
}

/// Passes messages on in both directions. Returns when the device leaves, is
/// silent for too long, does not read or says what is no message.
async fn talk(socket: &mut WebSocket, hub: &CallHub, seat: &mut Seat) {
    // The device may have been removed since its token was checked: its row
    // is deleted before `device_gone` runs, so looking again closes the gap.
    hub.check(vec![seat.who().device], Vec::new()).await;
    let mut heard = Instant::now();
    loop {
        let silent = heard + hub.limits().silence;
        tokio::select! {
            () = tokio::time::sleep_until(silent) => return,
            message = seat.next() => {
                let Some(text) = message else { return };
                let sent = tokio::time::timeout_at(silent, socket.send(Message::text(text)));
                if !matches!(sent.await, Ok(Ok(()))) {
                    return;
                }
            }
            message = socket.recv() => {
                let text = match message {
                    Some(Ok(Message::Text(text))) => text,
                    // No sign of life of the app itself.
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Binary(_) | Message::Close(_)) | Err(_)) | None => return,
                };
                let Ok(message) = serde_json::from_str::<ToServer>(&text) else {
                    return;
                };
                heard = Instant::now();
                hear(hub, seat, message).await;
            }
        }
    }
}

/// Takes a message, for a call together with whether it may come about.
async fn hear(hub: &CallHub, seat: &Seat, message: ToServer) {
    let refused = match message {
        ToServer::Start { to, .. } => hub.refusal(to).await,
        _ => None,
    };
    seat.say(message, refused);
}
