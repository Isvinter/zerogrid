//! Tauri commands of gear and packing modules. The checks live in
//! `core-pack`; the page only passes its input on and shows the code of what
//! the core refused.

use core_app::{PackListView, PackOverview};
use core_pack::{GearInput, ModuleInput, PackSport, TourLength};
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

#[tauri::command]
pub async fn pack_list(handle: AppHandle, route: Uuid) -> CommandResult<PackListView> {
    blocking(handle, move |app| app.pack_list(route)).await
}

#[tauri::command]
pub async fn pack_set_length(
    handle: AppHandle,
    route: Uuid,
    length: TourLength,
) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.set_pack_length(route, length)).await
}

#[tauri::command]
pub async fn pack_set_sport(
    handle: AppHandle,
    route: Uuid,
    sport: PackSport,
    on: bool,
) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.set_pack_sport(route, sport, on)).await
}

#[tauri::command]
pub async fn pack_set_module(
    handle: AppHandle,
    route: Uuid,
    module: Uuid,
    on: bool,
) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.set_pack_module(route, module, on)).await
}

#[tauri::command]
pub async fn pack_set_checked(
    handle: AppHandle,
    route: Uuid,
    gear: Uuid,
    checked: bool,
) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| {
        app.set_pack_checked(route, gear, checked)
    })
    .await
}

#[tauri::command]
pub async fn pack_reset_checks(handle: AppHandle, route: Uuid) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.reset_pack_checks(route)).await
}

#[tauri::command]
pub async fn pack_remove_item(
    handle: AppHandle,
    route: Uuid,
    gear: Uuid,
) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.remove_pack_item(route, gear)).await
}

#[tauri::command]
pub async fn pack_restore_item(
    handle: AppHandle,
    route: Uuid,
    gear: Uuid,
) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.restore_pack_item(route, gear)).await
}

#[tauri::command]
pub async fn pack_add_item(
    handle: AppHandle,
    route: Uuid,
    gear: Uuid,
    count: u32,
) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.add_pack_item(route, gear, count)).await
}

#[tauri::command]
pub async fn pack_delete_list(handle: AppHandle, route: Uuid) -> CommandResult<PackListView> {
    blocking_job(handle, move |app| app.delete_pack_list(route)).await
}
