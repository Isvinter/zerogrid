//! Tauri commands of messages between users. The checks live in the core; the
//! page passes its input on and shows the code of what the core refused.

use std::path::Path;

use core_app::{
    App, AppError, ChatSummary, Contact, MessageView, PlacePoint, RoutePlan, SentTourMessage,
    TakenOver, TourPreview,
};
use tauri::AppHandle;
use uuid::Uuid;

use crate::commands::{DISPLAY_SAMPLES, blocking, blocking_job};
use crate::error::CommandResult;
use crate::media;
use crate::photo_labels::commands::read_tours_in_background;
use crate::pictures::{Work, prepare};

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
    blocking_job(handle, move |app| {
        app.delete_message(id)?;
        media::forget_messages(app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn message_clear(handle: AppHandle, peer: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| {
        app.clear_chat(peer)?;
        media::forget_messages(app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn message_retry(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.retry_message(id)).await
}

#[tauri::command]
pub async fn message_unread(handle: AppHandle) -> CommandResult<u32> {
    blocking(handle, |app| app.unread_messages()).await
}

/// Sends the picture at `path`, made smaller unless the switch says otherwise.
fn send_picture(app: &App, peer: Uuid, path: &Path, text: &str) -> Result<Uuid, AppError> {
    // Goes at the end, also after an error: the core keeps a copy.
    let work = Work::new(app);
    let picture = prepare(path, app.full_pictures()?, work.path())?;
    app.send_picture(peer, &picture.path, picture.width, picture.height, text)
}

/// Sends the photo `media` of a tour like any other picture.
fn send_photo(app: &App, peer: Uuid, media: Uuid, text: &str) -> Result<Uuid, AppError> {
    let path = app.media_path(media).filter(|path| path.is_file());
    send_picture(app, peer, &path.ok_or(AppError::AttachmentNotHere)?, text)
}

#[tauri::command]
pub async fn message_send_picture(
    handle: AppHandle,
    peer: Uuid,
    path: String,
    text: String,
) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| {
        send_picture(app, peer, Path::new(&path), &text)
    })
    .await
}

#[tauri::command]
pub async fn message_send_photo(
    handle: AppHandle,
    peer: Uuid,
    media: Uuid,
    text: String,
) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| send_photo(app, peer, media, &text)).await
}

#[tauri::command]
pub async fn message_send_point(
    handle: AppHandle,
    peer: Uuid,
    point: PlacePoint,
    text: String,
) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| app.send_point(peer, &point, &text)).await
}

#[tauri::command]
pub async fn message_send_route(
    handle: AppHandle,
    peer: Uuid,
    route: Uuid,
    text: String,
) -> CommandResult<Uuid> {
    blocking_job(handle, move |app| app.send_route(peer, route, &text)).await
}

#[tauri::command]
pub async fn message_send_tour(
    handle: AppHandle,
    peer: Uuid,
    track: Uuid,
    with_media: bool,
    text: String,
) -> CommandResult<SentTourMessage> {
    blocking_job(handle, move |app| {
        app.send_tour(peer, track, with_media, &text)
    })
    .await
}

/// Fetches the files of a message that are not here: those that failed or
/// are gone from the disk come only when asked for.
#[tauri::command]
pub async fn message_fetch(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    blocking_job(handle, move |app| app.fetch_message_files(id, true)).await
}

/// The tour in a message, to be looked at.
#[tauri::command]
pub async fn message_tour(handle: AppHandle, id: Uuid) -> CommandResult<TourPreview> {
    blocking(handle, move |app| app.message_tour(id)).await
}

/// The route in a message, to be looked at; the planned one stays.
#[tauri::command]
pub async fn message_route(handle: AppHandle, id: Uuid) -> CommandResult<RoutePlan> {
    blocking(handle, move |app| {
        Ok(app.message_route(id)?.for_display(DISPLAY_SAMPLES))
    })
    .await
}

#[tauri::command]
pub async fn message_take_over(handle: AppHandle, id: Uuid) -> CommandResult<TakenOver> {
    let taken = blocking_job(handle.clone(), move |app| app.take_over(id)).await?;
    read_tours_in_background(&handle);
    Ok(taken)
}

/// Whether this device sends pictures in full size.
#[tauri::command]
pub async fn message_full_pictures(handle: AppHandle) -> CommandResult<bool> {
    blocking(handle, |app| app.full_pictures()).await
}

#[tauri::command]
pub async fn message_set_full_pictures(handle: AppHandle, on: bool) -> CommandResult<()> {
    blocking(handle, move |app| app.set_full_pictures(on)).await
}

#[cfg(test)]
mod tests {
    use core_app::AttachmentView;

    use super::*;
    use crate::media::ffmpeg_available;
    use crate::media::tests::{PEER, app_with_account, fixture};

    #[test]
    fn a_picture_is_sent_and_leaves_nothing_behind() {
        let (app, cache) = app_with_account("send-picture");
        let data = cache.with_file_name("");
        let work = || {
            let folder = std::fs::read_dir(data.join("picture-work"));
            folder.map_or(0, Iterator::count)
        };
        // What is no picture is not sent.
        let text = data.join("text.jpg");
        std::fs::write(&text, b"this is not a picture at all").unwrap();
        let error = send_picture(&app, PEER, &text, "").unwrap_err();
        assert_eq!(error.code(), "not_a_picture");
        // Nor a photo that is not here.
        let error = send_photo(&app, PEER, Uuid::now_v7(), "").unwrap_err();
        assert_eq!(error.code(), "attachment_not_here");
        assert!(app.chat_messages(PEER).unwrap().is_empty());
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        // Begins like a JPEG, so that ffmpeg fails with it.
        std::fs::write(&text, b"\xFF\xD8\xFF\xE0 and then nothing").unwrap();
        assert!(send_picture(&app, PEER, &text, "").is_err());
        assert_eq!(work(), 0);

        let source = fixture("a.jpg");
        for full in [false, true] {
            app.set_full_pictures(full).unwrap();
            let id = send_picture(&app, PEER, &source, " Gipfel ").unwrap();
            let messages = app.chat_messages(PEER).unwrap();
            let sent = messages.iter().find(|m| m.id == id).unwrap();
            assert_eq!(sent.text, "Gipfel");
            assert!(matches!(
                sent.attachment,
                Some(AttachmentView::Image { width, height, .. }) if width > height
            ));
            let same = std::fs::read(app.message_file(id).unwrap()).unwrap()
                == std::fs::read(&source).unwrap();
            assert_eq!(same, full);
            assert_eq!(work(), 0);
        }
    }
}
