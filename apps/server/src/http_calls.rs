//! The interface of voice calls: access to the relay, and the WebSocket
//! through which a device calls and is called. What is said there is decided
//! in `call_hub`; nothing of it gets into a log or an error body.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Router};
use core_sync::call::{MAX_MESSAGE, ToDevice, ToServer};
use core_sync::wire::code;
use tokio::time::Instant;

use crate::accounts::Caller;
use crate::call_hub::{CallHub, Seat};
use crate::calls::Member;
use crate::http::App;
use crate::http_accounts::{Answer, Refused, now_ms, ok_json};

/// Messages are small, so the usual 128 KiB for each socket are not needed.
const READ_BUFFER: usize = 4 << 10;
/// How long a socket that is to be closed may take to say so.
const GOODBYE: Duration = Duration::from_millis(500);

/// The routes behind `require_device`.
pub(crate) fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/calls/turn", post(turn))
        .route("/api/v1/calls/socket", get(socket))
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

/// Takes a message; a call to someone who cannot be called ends here.
async fn hear(hub: &CallHub, seat: &Seat, message: ToServer) {
    if let ToServer::Start { call, to } = message
        && let Some(reason) = hub.refusal(seat.who().user, to).await
    {
        return seat.tell(ToDevice::Ended { call, reason });
    }
    seat.say(message);
}
