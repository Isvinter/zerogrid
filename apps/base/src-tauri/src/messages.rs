//! Tauri commands of messages between users. The checks live in the core; the
//! page passes its input on and shows the code of what the core refused.

use core_app::{ChatSummary, Contact, MessageView};
use tauri::AppHandle;
use uuid::Uuid;

use crate::commands::{blocking, blocking_job};
use crate::error::CommandResult;

#[tauri::command]
pub async fn message_contacts(handle: AppHandle) -> CommandResult<Vec<Contact>> {
    blocking(handle, |app| app.contacts()).await
}

#[tauri::command]
pub async fn message_chats(handle: AppHandle) -> CommandResult<Vec<ChatSummary>> {
    blocking(handle, |app| app.chats()).await
}

#[tauri::command]
pub async fn message_list(handle: AppHandle, peer: Uuid) -> CommandResult<Vec<MessageView>> {
    blocking(handle, move |app| app.chat_messages(peer)).await
}

#[tauri::command]
pub async fn message_send(handle: AppHandle, peer: Uuid, text: String) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| app.send_message(peer, &text)).await
}

#[tauri::command]
pub async fn message_mark_read(handle: AppHandle, peer: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.mark_chat_read(peer)).await
}

#[tauri::command]
pub async fn message_delete(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.delete_message(id)).await
}

#[tauri::command]
pub async fn message_clear(handle: AppHandle, peer: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.clear_chat(peer)).await
}

#[tauri::command]
pub async fn message_retry(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.retry_message(id)).await
}

#[tauri::command]
pub async fn message_unread(handle: AppHandle) -> CommandResult<u32> {
    blocking(handle, |app| app.unread_messages()).await
}
