//! The live positions of others in Base: what the page asks for and what it is
//! told. The core fetches them and decides who is seen; Base never sends one.
//! Nothing here logs a place.

use core_app::{App, LivePosition};
use tauri::{AppHandle, State};

use crate::commands::blocking;
use crate::error::CommandResult;

/// Sent without content when what [`live_positions`] answers has changed: the
/// page reads it again.
pub const POSITIONS_EVENT: &str = "live:positions";

/// Those who send their live position to the open account, by name.
#[tauri::command]
pub async fn live_positions(handle: AppHandle) -> CommandResult<Vec<LivePosition>> {
    blocking(handle, |app| app.live_positions()).await
}

/// Whether the server is asked for them. Not on a thread of its own, as it
/// returns at once: two calls keep their order.
#[tauri::command]
pub fn live_watch(app: State<'_, App>, on: bool) {
    app.live_watch(on);
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    /// The page reads these fields, see `LivePosition` in `api.ts`.
    #[test]
    fn a_position_serialises_as_the_page_reads_it() {
        let position = LivePosition {
            user: Uuid::from_u128(1),
            name: "Kim".into(),
            lat: 47.5,
            lon: 11.25,
            accuracy_m: Some(12.0),
            course_deg: None,
            at_ms: 1_700_000_000_000,
            until_ms: None,
        };
        assert_eq!(
            serde_json::to_value(&position).unwrap(),
            serde_json::json!({
                "user": "00000000-0000-0000-0000-000000000001",
                "name": "Kim",
                "lat": 47.5,
                "lon": 11.25,
                "accuracy_m": 12.0,
                "course_deg": null,
                "at_ms": 1_700_000_000_000_i64,
                "until_ms": null,
            })
        );
    }
}
