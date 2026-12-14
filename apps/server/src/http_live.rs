//! The live position: a device reports it, others of the account's choosing
//! read it. It lives in `live`, in memory only; nothing here puts a place
//! into a log or an error body.

use std::time::Instant;

use axum::body::Body;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Extension, Router};
use core_sync::wire::{LiveReport, code};
use serde::Deserialize;
use uuid::Uuid;

use crate::accounts::Caller;
use crate::http::{App, blocking};
use crate::http_accounts::{Answer, Refused, accounts_of, json_body, no_content, ok_json};
use crate::live::{self, LiveError};

/// The routes behind `require_device`.
pub(crate) fn routes() -> Router<App> {
    Router::new().route("/api/v1/live", get(seen).put(report).delete(end))
}

fn refused(e: LiveError) -> Refused {
    match e {
        LiveError::Invalid => Refused::Error(StatusCode::BAD_REQUEST, code::BAD_REQUEST),
        LiveError::NoRecipient => Refused::Error(StatusCode::CONFLICT, code::NO_RECIPIENT),
        LiveError::Ended => Refused::Error(StatusCode::CONFLICT, code::LIVE_ENDED),
    }
}

/// Takes a report; recipients that do not exist or are disabled are left out.
async fn report(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let accounts = accounts_of(&app)?;
    let still = accounts.clone();
    let mut report: LiveReport = json_body(&app, &headers, body).await?;
    live::check(&report).map_err(refused)?;
    let now = Instant::now();
    let recipients = std::mem::take(&mut report.recipients);
    report.recipients = blocking(move || accounts.active_among(&recipients)).await?;
    let device = caller.device;
    app.live.put(&caller, report, now).map_err(refused)?;
    // The device may have been removed while the body came in: its row is
    // deleted before `device_gone` runs, so looking again closes the gap.
    if !blocking(move || still.device_exists(device)).await? {
        app.live.device_gone(device);
        return Err(Refused::Error(StatusCode::UNAUTHORIZED, code::UNAUTHORIZED));
    }
    no_content()
}

#[derive(Deserialize)]
struct Share {
    share: Uuid,
}

/// Ends a sharing; 204 also when it is not running.
async fn end(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    share: Result<Query<Share>, QueryRejection>,
) -> Answer {
    let Ok(Query(Share { share })) = share else {
        return Err(Refused::Error(StatusCode::BAD_REQUEST, code::BAD_REQUEST));
    };
    app.live.end(caller.user.id, share);
    no_content()
}

/// What others share with the caller; senders that are disabled are left out.
async fn seen(State(app): State<App>, Extension(caller): Extension<Caller>) -> Answer {
    let accounts = accounts_of(&app)?;
    let mut seen = app.live.seen_by(caller.user.id, Instant::now());
    let senders: Vec<Uuid> = seen.iter().map(|s| s.user).collect();
    let active = blocking(move || accounts.active_among(&senders)).await?;
    seen.retain(|s| active.contains(&s.user));
    ok_json(&seen)
}
