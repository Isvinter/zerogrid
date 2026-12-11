//! Tauri commands of gear and packing modules. The checks live in
//! `core-pack`; the page only passes its input on and shows the code of what
//! the core refused.

use core_app::PackOverview;
use core_pack::{GearInput, ModuleInput};
use tauri::AppHandle;
use uuid::Uuid;

use crate::commands::{blocking, blocking_job};
use crate::error::CommandResult;

#[tauri::command]
pub async fn pack_overview(handle: AppHandle) -> CommandResult<PackOverview> {
    blocking(handle, |app| app.pack_overview()).await
}

#[tauri::command]
pub async fn add_gear(handle: AppHandle, input: GearInput) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| app.add_gear(input)).await
}

#[tauri::command]
pub async fn update_gear(handle: AppHandle, id: Uuid, input: GearInput) -> CommandResult<()> {
    blocking_job(handle, move |app| app.update_gear(id, input)).await
}

#[tauri::command]
pub async fn delete_gear(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.delete_gear(id)).await
}

#[tauri::command]
pub async fn add_module(handle: AppHandle, input: ModuleInput) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| app.add_module(input)).await
}

#[tauri::command]
pub async fn update_module(handle: AppHandle, id: Uuid, input: ModuleInput) -> CommandResult<()> {
    blocking_job(handle, move |app| app.update_module(id, input)).await
}

#[tauri::command]
pub async fn delete_module(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.delete_module(id)).await
}
