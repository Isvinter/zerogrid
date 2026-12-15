//! Messages between the users of a server: contacts, conversations and their
//! messages of the open account, as `core-storage` keeps them and the
//! synchronisation carries them (see `sync/message.rs`).
//!
//! A conversation is named by the other member, `peer`; its id is derived
//! from both (`core_sync::chat::chat_id`). Every read and write goes through
//! the scope of the storage: signed out there is nothing to read, and
//! writing fails. The order and "unread" follow the server's time; the time
//! shown is the time of writing.

use std::collections::{HashMap, HashSet};

use core_storage::{MessageRow, NewMessage, Scope, Storage};
use core_sync::chat::{chat_id, chat_state_id, text_ok};
use serde::Serialize;
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, now_ms};
use crate::attachments::{AttachmentView, Carried, preview_of, running_lives};
use crate::sync::message_files::{on_disk, remove_unnamed};

/// Someone of the server the account can write to, or could once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Contact {
    pub id: Uuid,
    pub name: String,
    /// The server lists them still; only then can a message go to them.
    pub listed: bool,
}

/// A conversation as the list of conversations shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatSummary {
    /// The other member.
    pub peer: Uuid,
    /// Their name among the contacts; empty if they are none of them.
    pub name: String,
    /// Empty if the last message has an attachment and no text.
    pub last_text: String,
    /// The type of what the last message carries: `image`, `point`, `route`,
    /// `tour`, `live` (`live_end` for the message that one is over), or
    /// `unknown` for one of a newer version.
    pub last_attachment: Option<String>,
    /// When the last message was written.
    pub last_at_ms: i64,
    pub last_from_me: bool,
    pub unread: u32,
}

/// Where a message stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MessageState {
    /// The server has it: one of others, or one's own with the server's time.
    Sent,
    /// One's own, not accepted by the server yet.
    Pending,
    /// One's own, refused by the server, or a part of it was; what was
    /// refused is not sent again unless retried.
    Failed { reason: String },
}

/// A message of a conversation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MessageView {
    pub id: Uuid,
    pub from_me: bool,
    /// Empty only with an attachment.
    pub text: String,
    pub attachment: Option<AttachmentView>,
    /// When it was written, as the time shown.
    pub sent_at_ms: i64,
    pub state: MessageState,
    /// Of an own message: how many of its files (its own and those of its
    /// parts) the server does not have yet; otherwise 0.
    pub files_waiting: u32,
}

/// The account open in `storage`, if any.
pub(crate) fn owner(storage: &Storage) -> Option<Uuid> {
    match storage.scope() {
        Scope::Owner(user) => Some(user),
        Scope::Unowned | Scope::Nobody => None,
    }
}

fn owner_or_error(storage: &Storage) -> Result<Uuid, AppError> {
    owner(storage).ok_or(AppError::NotSignedIn)
}

/// The account open in `storage`, if it can write to `peer`:
/// [`AppError::NoSuchContact`] unless the server lists them.
pub(crate) fn recipient(storage: &Storage, peer: Uuid) -> Result<Uuid, AppError> {
    let me = owner_or_error(storage)?;
    let contacts = storage.contacts()?;
    match contacts.iter().any(|row| row.id == peer && row.listed) {
        true => Ok(me),
        false => Err(AppError::NoSuchContact),
    }
}

/// Why the server refused an own message or a part of it, if it did.
fn refusal(row: &MessageRow) -> Option<&String> {
    let message = row.problem.as_ref().filter(|_| row.server_at_ms.is_none());
    message.or(row.part_problem.as_ref())
}

fn state_of(me: Uuid, row: &MessageRow) -> MessageState {
    if row.sender != me {
        return MessageState::Sent;
    }
    match (refusal(row), row.server_at_ms) {
        (Some(reason), _) => MessageState::Failed {
            reason: reason.clone(),
        },
        (None, Some(_)) => MessageState::Sent,
        (None, None) => MessageState::Pending,
    }
}

impl App {
    /// The contacts of the open account, by name.
    pub fn contacts(&self) -> Result<Vec<Contact>, AppError> {
        let rows = self.shared.inner().storage.contacts()?;
        Ok(rows
            .into_iter()
            .map(|row| Contact {
                id: row.id,
                name: row.display,
                listed: row.listed,
            })
            .collect())
    }

    /// The conversations of the open account, the one with the latest
    /// message first.
    pub fn chats(&self) -> Result<Vec<ChatSummary>, AppError> {
        let inner = self.shared.inner();
        let Some(me) = owner(&inner.storage) else {
            return Ok(Vec::new());
        };
        let chats = inner.storage.chats()?;
        let names: HashMap<Uuid, String> = inner
            .storage
            .contacts()?
            .into_iter()
            .map(|row| (row.id, row.display))
            .collect();
        drop(inner);
        Ok(chats
            .into_iter()
            .map(|chat| ChatSummary {
                peer: chat.peer,
                name: names.get(&chat.peer).cloned().unwrap_or_default(),
                last_attachment: chat.last.attachment_json.as_deref().map(preview_of),
                last_text: chat.last.text,
                last_at_ms: chat.last.sent_at_ms,
                last_from_me: chat.last.sender == me,
                unread: chat.unread,
            })
            .collect())
    }

    /// The messages of the conversation with `peer`, in its order.
    pub fn chat_messages(&self, peer: Uuid) -> Result<Vec<MessageView>, AppError> {
        let (me, rows) = {
            let inner = self.shared.inner();
            let Some(me) = owner(&inner.storage) else {
                return Ok(Vec::new());
            };
            let rows = inner.storage.chat_messages(chat_id(me, peer))?;
            let rows = rows.into_iter().map(|row| {
                let carried = Carried::read(&inner.storage, &row)?;
                Ok((row, carried))
            });
            (me, rows.collect::<Result<Vec<_>, AppError>>()?)
        };
        // After the rows: a file has its place before a row names it. One
        // look at the folder, not one for every file.
        let on_disk = match rows.iter().any(|(_, carried)| carried.is_some()) {
            true => on_disk(&self.shared.data_dir, me),
            false => HashSet::new(),
        };
        let running = running_lives(&rows, now_ms());
        let views = rows.into_iter().map(|(row, carried)| MessageView {
            id: row.id,
            from_me: row.sender == me,
            state: state_of(me, &row),
            files_waiting: carried.as_ref().map_or(0, Carried::files_waiting),
            attachment: carried.map(|carried| carried.view(&on_disk, running.contains(&row.id))),
            text: row.text,
            sent_at_ms: row.sent_at_ms,
        });
        Ok(views.collect())
    }

    /// Writes `text`, without spaces at both ends, to `peer`; a round to
    /// send it is asked for at once. [`AppError::MessageText`] unless it has 1 to 4000
    /// characters, [`AppError::NoSuchContact`] unless `peer` is a contact
    /// the server lists; then nothing is stored. Returns its id.
    pub fn send_message(&self, peer: Uuid, text: &str) -> Result<Uuid, AppError> {
        let text = text.trim();
        if !text_ok(text) {
            return Err(AppError::MessageText);
        }
        let id = {
            let mut inner = self.shared.inner();
            let me = recipient(&inner.storage, peer)?;
            let id = Uuid::now_v7();
            inner.storage.add_message(&NewMessage {
                id,
                chat: chat_id(me, peer),
                peer,
                sent_at_ms: now_ms(),
                text: text.to_owned(),
                attachment_json: None,
            })?;
            id
        };
        self.shared.message_waiting();
        Ok(id)
    }

    /// The conversation with `peer` is read up to its latest message the
    /// server has; also on the other devices of the account.
    pub fn mark_chat_read(&self, peer: Uuid) -> Result<(), AppError> {
        let changed = {
            let mut inner = self.shared.inner();
            let me = owner_or_error(&inner.storage)?;
            let chat = chat_id(me, peer);
            inner
                .storage
                .mark_chat_read(chat, chat_state_id(me, chat), now_ms())?
        };
        if changed {
            self.shared.changed_locally();
        }
        Ok(())
    }

    /// Deletes a message for the open account, on all its devices; the
    /// other member keeps theirs.
    pub fn delete_message(&self, id: Uuid) -> Result<(), AppError> {
        let changed = {
            let mut inner = self.shared.inner();
            let me = owner_or_error(&inner.storage)?;
            let message = inner.storage.sync_message(id)?;
            let deleted = message.deleted;
            if !deleted {
                inner.storage.delete_message(id, now_ms())?;
            }
            if message.attachment_json.is_some() {
                remove_unnamed(&inner.storage, &self.shared.data_dir, me);
            }
            !deleted
        };
        if changed {
            self.shared.changed_locally();
        }
        Ok(())
    }

    /// Deletes every message of the conversation with `peer` for the open
    /// account, as [`App::delete_message`] does.
    pub fn clear_chat(&self, peer: Uuid) -> Result<(), AppError> {
        let deleted = {
            let mut inner = self.shared.inner();
            let me = owner_or_error(&inner.storage)?;
            let deleted = inner.storage.clear_chat(chat_id(me, peer), now_ms())?;
            remove_unnamed(&inner.storage, &self.shared.data_dir, me);
            deleted
        };
        if deleted > 0 {
            self.shared.changed_locally();
        }
        Ok(())
    }

    /// Sends one's own message, or the parts of it, again that the server
    /// refused; any other stays as it is.
    pub fn retry_message(&self, id: Uuid) -> Result<(), AppError> {
        let retried = {
            let mut inner = self.shared.inner();
            let me = owner_or_error(&inner.storage)?;
            let message = inner.storage.sync_message(id)?;
            let failed = !message.deleted && message.sender == me && {
                let rows = inner.storage.chat_messages(message.chat)?;
                rows.iter()
                    .any(|row| row.id == id && refusal(row).is_some())
            };
            if failed {
                inner.storage.retry_message(id)?;
            }
            failed
        };
        if retried {
            self.shared.message_waiting();
        }
        Ok(())
    }

    /// How many messages of others the open account has not read.
    pub fn unread_messages(&self) -> Result<u32, AppError> {
        Ok(self.shared.inner().storage.unread_messages()?)
    }
}
