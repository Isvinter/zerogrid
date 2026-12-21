//! Throwaway signal relay for the call spike.
//!
//!   LISTEN=192.168.2.45:8771 TURN_URL=turn:192.168.2.45:3478?transport=udp \
//!   TURN_SECRET_FILE=~/anrufe-versuch/turn-secret ./anruf-signal
//!
//! `GET /ws?name=<name>`: a WebSocket. Every text frame is JSON with `to`; the relay adds `from`
//! and passes it on, or answers `{"type":"offline","to":…}` when nobody of that name is connected.
//! `GET /turn`: short-lived TURN credentials (coturn `use-auth-secret`).
//! `GET /ping`: "ok", to measure how fast the server is reached.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use hmac::{Hmac, Mac};
use tokio::sync::mpsc;

#[derive(Clone)]
struct App {
    peers: Arc<Mutex<HashMap<String, (u64, mpsc::UnboundedSender<String>)>>>,
    next: Arc<Mutex<u64>>,
    turn_url: String,
    secret: String,
}

#[tokio::main]
async fn main() {
    let listen = std::env::var("LISTEN").unwrap_or_else(|_| "0.0.0.0:8771".into());
    let turn_url = std::env::var("TURN_URL").expect("TURN_URL fehlt");
    let file = std::env::var("TURN_SECRET_FILE").expect("TURN_SECRET_FILE fehlt");
    let secret = std::fs::read_to_string(&file).expect("TURN_SECRET_FILE nicht lesbar").trim().to_string();
    let app = App {
        peers: Arc::default(),
        next: Arc::default(),
        turn_url,
        secret,
    };
    let router = Router::new()
        .route("/ws", get(ws))
        .route("/turn", get(turn))
        .route("/ping", get(|| async { "ok" }))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(&listen).await.expect("bind");
    eprintln!("anruf-signal lauscht auf {listen}");
    axum::serve(listener, router).await.expect("serve");
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn stamp() -> String {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
    format!("{}.{:03}", (ms / 1000) % 100_000, ms % 1000)
}

async fn turn(State(app): State<App>) -> impl IntoResponse {
    // coturn's use-auth-secret: username = expiry (+ any suffix), password = base64(HMAC-SHA1).
    let username = format!("{}:versuch", now_s() + 2 * 3600);
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(app.secret.as_bytes()).unwrap();
    mac.update(username.as_bytes());
    let credential = base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes());
    Json(serde_json::json!({ "urls": [app.turn_url], "username": username, "credential": credential }))
}

async fn ws(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
    upgrade: WebSocketUpgrade,
) -> impl IntoResponse {
    let name = q.get("name").cloned().unwrap_or_default();
    upgrade.on_upgrade(move |socket| serve(app, name, socket))
}

async fn serve(app: App, name: String, socket: WebSocket) {
    if name.is_empty() {
        return;
    }
    let id = {
        let mut next = app.next.lock().unwrap();
        *next += 1;
        *next
    };
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    app.peers.lock().unwrap().insert(name.clone(), (id, tx.clone()));
    eprintln!("{} + {name}", stamp());
    let (mut sink, mut stream) = socket.split();

    let writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(Duration::from_secs(10));
        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Some(text) => if sink.send(Message::Text(text.into())).await.is_err() { break },
                    None => break,
                },
                _ = ping.tick() => if sink.send(Message::Ping(Vec::new().into())).await.is_err() { break },
            }
        }
    });

    while let Some(Ok(msg)) = stream.next().await {
        let Message::Text(text) = msg else { continue };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let to = value.get("to").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        value["from"] = serde_json::Value::String(name.clone());
        let target = app.peers.lock().unwrap().get(&to).map(|(_, tx)| tx.clone());
        let delivered = target.is_some_and(|t| t.send(value.to_string()).is_ok());
        eprintln!("{} {name} -> {to}: {kind}{}", stamp(), if delivered { "" } else { " (offline)" });
        if !delivered {
            let _ = tx.send(serde_json::json!({ "type": "offline", "to": to }).to_string());
        }
    }

    writer.abort();
    let mut peers = app.peers.lock().unwrap();
    if peers.get(&name).is_some_and(|(i, _)| *i == id) {
        peers.remove(&name);
    }
    eprintln!("{} - {name}", stamp());
}
