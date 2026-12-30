//! Tauri commands of the flight log in the tours section. The core may wait for
//! files being read or written, so all calls to it run on the blocking thread pool.

use std::path::Path;

use core_app::{FlightChange, FlightImport, FlightMode, StartValue, ToursOverview};
use core_storage::HandTime;
use tauri::AppHandle;
use uuid::Uuid;

use crate::commands::{blocking, blocking_job, blocking_job_of};
use crate::error::CommandResult;

#[tauri::command]
pub async fn tours_overview(handle: AppHandle) -> CommandResult<ToursOverview> {
    blocking(handle, |app| app.tours_overview()).await
}

#[tauri::command]
pub async fn flight_add(handle: AppHandle, hand: HandTime) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| app.add_flight(hand)).await
}

#[tauri::command]
pub async fn flight_change(handle: AppHandle, id: Uuid, change: FlightChange) -> CommandResult<()> {
    blocking_job(handle, move |app| app.change_flight(id, change)).await
}

#[tauri::command]
pub async fn flight_set_start_value(handle: AppHandle, value: StartValue) -> CommandResult<()> {
    blocking_job(handle, move |app| app.set_start_value(value)).await
}

/// Imports the IGC file at `path`.
#[tauri::command]
pub async fn flight_import(
    handle: AppHandle,
    path: String,
    mode: FlightMode,
    account: Option<Uuid>,
) -> CommandResult<FlightImport> {
    blocking_job_of(handle, account, move |app| {
        app.import_flight(Path::new(&path), mode)
    })
    .await
}

/// Writes the original file of the chosen recording to `path`, never into the
/// folder of the originals.
#[tauri::command]
pub async fn flight_export_igc(handle: AppHandle, id: Uuid, path: String) -> CommandResult<()> {
    blocking(handle, move |app| app.export_igc_to(id, Path::new(&path))).await
}

/// Returns the flight the recording is in now.
#[tauri::command]
pub async fn flight_answer(
    handle: AppHandle,
    recording: Uuid,
    flight: Uuid,
    same: bool,
) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| {
        app.answer_flight_question(recording, flight, same)
    })
    .await
}

#[tauri::command]
pub async fn flight_choose(handle: AppHandle, flight: Uuid, recording: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.choose_recording(flight, recording)).await
}

/// Returns the new flight.
#[tauri::command]
pub async fn flight_detach(
    handle: AppHandle,
    flight: Uuid,
    recording: Uuid,
) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| app.detach_recording(flight, recording)).await
}

/// Takeoff and landing; `None` goes back to the detected ones.
#[tauri::command]
pub async fn flight_set_times(
    handle: AppHandle,
    flight: Uuid,
    recording: Uuid,
    times: Option<(i64, i64)>,
) -> CommandResult<()> {
    blocking_job(handle, move |app| {
        app.set_recording_times(flight, recording, times)
    })
    .await
}

#[tauri::command]
pub async fn flight_confirm(handle: AppHandle, flight: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.confirm_flight(flight)).await
}
