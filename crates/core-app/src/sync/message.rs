//! Messages, their parts and read marks between the storage and the server:
//! the entry of a changed one (`Store::changed`) and the server's state
//! written into its row (`Store::take`); and what a round of an account does
//! for them before it starts: whether its server delivers messages, and its
//! contacts.
//!
//! A message never changes after it was sent; what goes up again is only
//! its deletion, which is the account's own and never reaches the other
//! member. So the server's state of a live message is taken whenever it
//! comes (it brings the server's time), but never over a deletion here that
//! is not at the server yet. A read mark is an entry like any other: the
//! later change wins, and the storage never lowers it.
//!
//! The photos and notes of a tour in a message are its parts, entries of
//! their own that go up once the message is at the server, and never change
//! either. For the files of both see `message_files.rs`.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use core_storage::{
    PutSynced, Scope, Storage, StorageError, SyncChatState, SyncKind, SyncMark, SyncMessage,
    SyncMessagePart,
};
use core_sync::chat::chat_state_id;
use core_sync::content::{
    CHAT_STATE_FORMAT, ChatStateData, MESSAGE_FORMAT, MESSAGE_PART_FORMAT, MESSAGE_TEXT_FORMAT,
    MediaData, MessageData,
};
use core_sync::items::{Item, KIND_CHAT_STATE, KIND_MESSAGE, KIND_MESSAGE_PART, ROLE_FILE, reason};
use core_sync::store::{LocalItem, Took};
use core_sync::sync_client::SyncClient;
use serde_json::Value;
use uuid::Uuid;

use super::entry::{Context, Draft, Taken, atomically, not_taken, skipped_if_refused, took};
use super::files::file_ref;
use super::message_files::{note_present, take as take_file, take_of_message};
use super::store::AppStore;
use crate::app::Shared;

/// How long the contacts of an account fetched in this program run count as fresh.
const CONTACTS_FRESH: Duration = Duration::from_secs(10 * 60);

fn corrupt(e: serde_json::Error) -> StorageError {
    StorageError::Corrupt(e.to_string())
}

/// The entry of `id` without data, as a deleted one is sent.
fn item(kind: &str, id: Uuid, updated_at_ms: i64, deleted: bool, format: u32) -> Item {
    Item {
        kind: kind.into(),
        id,
        parent: None,
        updated_at_ms,
        deleted,
        format,
        data: Value::Null,
        files: Vec::new(),
    }
}

/// The entry of a changed message as it goes to the server. A live one
/// carries its time of writing as its time, without the server's time; a
/// deleted one only the time of its deletion. With an attachment it has the
/// newer format and names its file. Stored text of an attachment
/// that is no JSON cannot be sent: the message gets a problem at its `rev`
/// and is left out until it changes again ([`StorageError::NotFound`]).
pub(super) fn draft_message(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let message = storage.sync_message(id)?;
    let mut item = item(
        KIND_MESSAGE,
        id,
        message.updated_at_ms,
        message.deleted,
        MESSAGE_TEXT_FORMAT,
    );
    if !message.deleted {
        let attachment = match message.attachment_json.as_deref().map(serde_json::from_str) {
            None => None,
            Some(Ok(value)) => Some(value),
            Some(Err(_)) => {
                storage.set_message_problem(id, mark.rev, reason::INVALID)?;
                return Err(StorageError::NotFound(id));
            }
        };
        item.updated_at_ms = message.sent_at_ms;
        if attachment.is_some() {
            item.format = MESSAGE_FORMAT;
            // Its own; those of its parts go with them.
            let files = storage.message_files_of(id)?.into_iter();
            item.files = files
                .filter(|file| file.item == id)
                .map(|file| file_ref(&file.role, &file.sha256, file.size))
                .collect();
        }
        let data = MessageData {
            chat: message.chat,
            from: message.sender,
            peer: message.peer,
            sent_at_ms: message.sent_at_ms,
            server_at_ms: None,
            text: message.text,
            attachment,
        };
        item.data = serde_json::to_value(data).map_err(corrupt)?;
    }
    Ok(Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    }))
}

/// The entry of a part of a message as it goes to the server, also of one
/// deleted here since. What cannot be read is left out as a message is.
pub(super) fn draft_message_part(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let part = storage.sync_message_part(id)?;
    let Ok(data) = serde_json::from_str(&part.data_json) else {
        storage.set_message_part_problem(id, mark.rev, reason::INVALID)?;
        return Err(StorageError::NotFound(id));
    };
    let file = storage.message_file(id, ROLE_FILE)?;
    let item = Item {
        parent: Some(part.message),
        data,
        files: file
            .iter()
            .map(|file| file_ref(&file.role, &file.sha256, file.size))
            .collect(),
        ..item(
            KIND_MESSAGE_PART,
            id,
            part.updated_at_ms,
            false,
            MESSAGE_PART_FORMAT,
        )
    };
    Ok(Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    }))
}

/// The entry of a changed read mark as it goes to the server.
pub(super) fn draft_chat_state(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let state = storage.sync_chat_state(id)?;
    let mut item = item(
        KIND_CHAT_STATE,
        id,
        state.updated_at_ms,
        false,
        CHAT_STATE_FORMAT,
    );
    let data = ChatStateData {
        chat: state.chat,
        read_until_ms: state.read_until_ms,
    };
    item.data = serde_json::to_value(data).map_err(corrupt)?;
    Ok(Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    }))
}

/// Whether a message here is deleted and its deletion is not at the server
/// yet: no live state of the server is taken over it, so that the deletion
/// still goes up.
pub(super) fn keeps_deletion(mark: Option<SyncMark>, remote: &Item) -> bool {
    !remote.deleted && mark.is_some_and(changed_message)
}

/// Whether a message here is a change the server's state must not simply
/// replace: only a deletion not sent yet. A live one never changes after it
/// was written, so the server's state of it is the same message with the
/// server's time (also when the answer to its sending was lost).
pub(super) fn changed_message(mark: SyncMark) -> bool {
    mark.deleted && mark.rev > mark.synced_rev
}

/// What a `put_server_*` call came to: refused writing is not taken.
fn taken(
    storage: &mut Storage,
    kind: SyncKind,
    remote: &Item,
    mark: Option<SyncMark>,
    put: Result<PutSynced, StorageError>,
) -> Result<Taken, StorageError> {
    match skipped_if_refused(put)? {
        Some(put) => Ok(Taken::only(took(put))),
        None => not_taken(storage, kind, remote.id, mark),
    }
}

/// The message of the server's state, if this version can read it.
fn message_of(remote: &Item) -> Option<SyncMessage> {
    let data: MessageData = serde_json::from_value(remote.data.clone()).ok()?;
    let attachment_json = match data.attachment {
        Some(value) => Some(serde_json::to_string(&value).ok()?),
        None => None,
    };
    Some(SyncMessage {
        id: remote.id,
        chat: data.chat,
        sender: data.from,
        peer: data.peer,
        sent_at_ms: data.sent_at_ms,
        server_at_ms: data.server_at_ms,
        text: data.text,
        attachment_json,
        updated_at_ms: remote.updated_at_ms,
        deleted: false,
    })
}

/// Takes the server's state of a message whose `rev` here is `seen`,
/// checked by the caller, as is a deletion here not sent yet
/// ([`keeps_deletion`]).
pub(super) fn take_message(
    storage: &mut Storage,
    cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let message = if remote.deleted {
        // Nothing to delete here.
        if mark.is_none() {
            return Ok(Taken::only(Took::Skipped));
        }
        SyncMessage {
            deleted: true,
            text: String::new(),
            updated_at_ms: remote.updated_at_ms,
            ..storage.sync_message(remote.id)?
        }
    } else {
        match message_of(remote) {
            Some(message) => message,
            None => return not_taken(storage, SyncKind::Message, remote.id, mark),
        }
    };
    let put = atomically(storage, |storage| {
        let put = storage.put_server_message(&message, mark.map(|m| m.rev))?;
        if put != PutSynced::Changed && !remote.deleted {
            let json = message.attachment_json.as_deref();
            take_of_message(storage, message.id, json, &remote.files, cx.fetch_all)?;
        }
        Ok(put)
    });
    taken(storage, SyncKind::Message, remote, mark, put)
}

/// Takes the server's state of a part of a message whose `rev` here is
/// `seen`, checked by the caller. Of a message deleted here nothing is taken;
/// but an own part on its way counts as sent then, as the server has it.
pub(super) fn take_message_part(
    storage: &mut Storage,
    cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let data = serde_json::from_value::<MediaData>(remote.data.clone());
    let (Some(message), Ok(_), false) = (remote.parent, data, remote.deleted) else {
        return not_taken(storage, SyncKind::MessagePart, remote.id, mark);
    };
    let part = SyncMessagePart {
        id: remote.id,
        message,
        data_json: serde_json::to_string(&remote.data).map_err(corrupt)?,
        updated_at_ms: remote.updated_at_ms,
    };
    let put = atomically(storage, |storage| {
        let put = storage.put_server_message_part(&part, mark.map(|m| m.rev))?;
        if put != PutSynced::Changed {
            let files = &remote.files;
            take_file(storage, part.id, ROLE_FILE, files, cx.fetch_all, true)?;
        }
        Ok(put)
    });
    if matches!(put, Err(StorageError::NotFound(_))) && mark.is_some() {
        note_present(storage, part.id, &remote.files)?;
    }
    taken(storage, SyncKind::MessagePart, remote, mark, put)
}

/// Takes the server's state of a read mark whose `rev` here is `seen`,
/// checked by the caller: only one of the scope's owner, under the id
/// derived from the owner and the conversation.
pub(super) fn take_chat_state(
    storage: &mut Storage,
    _cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let Scope::Owner(user) = storage.scope() else {
        return Err(StorageError::NoOwner);
    };
    let data = serde_json::from_value::<ChatStateData>(remote.data.clone()).ok();
    let Some(data) =
        data.filter(|data| !remote.deleted && remote.id == chat_state_id(user, data.chat))
    else {
        return not_taken(storage, SyncKind::ChatState, remote.id, mark);
    };
    let state = SyncChatState {
        id: remote.id,
        chat: data.chat,
        read_until_ms: data.read_until_ms,
        updated_at_ms: remote.updated_at_ms,
    };
    let put = storage.put_server_chat_state(&state, mark.map(|m| m.rev));
    taken(storage, SyncKind::ChatState, remote, mark, put)
}

/// What the rounds learnt of each account in this program run. A leaf
/// lock: nothing else is taken while it is held, and it is never held
/// across a request.
#[derive(Default)]
pub(crate) struct ChatMemo {
    accounts: Mutex<HashMap<Uuid, Learnt>>,
}

#[derive(Default)]
struct Learnt {
    /// Its server said it delivers messages.
    delivers: bool,
    /// Its server said it takes messages with attachments.
    attachments: bool,
    /// What a crash left of the files of its messages was removed.
    swept: bool,
    /// When its contacts were last fetched.
    contacts_at: Option<Instant>,
    /// A round took a message of someone not among its contacts since.
    unknown_sender: bool,
}

impl ChatMemo {
    fn with<T>(&self, user: Uuid, work: impl FnOnce(&mut Learnt) -> T) -> T {
        let mut accounts = self.accounts.lock().unwrap_or_else(PoisonError::into_inner);
        work(accounts.entry(user).or_default())
    }

    /// Whether the server of `user` delivers messages. `ask` asks it (called
    /// without the lock), until it said so once in this program run.
    pub(super) fn server_delivers(&self, user: Uuid, ask: impl FnOnce() -> bool) -> bool {
        if self.with(user, |learnt| learnt.delivers) {
            return true;
        }
        let delivers = ask();
        if delivers {
            self.with(user, |learnt| learnt.delivers = true);
        }
        delivers
    }

    /// Like [`ChatMemo::server_delivers`], for messages with attachments.
    fn server_takes_attachments(&self, user: Uuid, ask: impl FnOnce() -> bool) -> bool {
        if self.with(user, |learnt| learnt.attachments) {
            return true;
        }
        let takes = ask();
        if takes {
            self.with(user, |learnt| learnt.attachments = true);
        }
        takes
    }

    /// Whether the files of the messages of `user` were looked through in
    /// this program run.
    fn swept(&self, user: Uuid) -> bool {
        self.with(user, |learnt| learnt.swept)
    }

    fn set_swept(&self, user: Uuid) {
        self.with(user, |learnt| learnt.swept = true);
    }

    /// Whether the contacts of `user` are to be fetched before a round at
    /// `now`: never in this program run, more than ten minutes ago, the
    /// account has none, or a round took a message of an unknown sender.
    pub(super) fn contacts_due(&self, user: Uuid, has_none: bool, now: Instant) -> bool {
        self.with(user, |learnt| {
            has_none
                || learnt.unknown_sender
                || learnt
                    .contacts_at
                    .is_none_or(|at| now.saturating_duration_since(at) > CONTACTS_FRESH)
        })
    }

    pub(super) fn contacts_fetched(&self, user: Uuid, at: Instant) {
        self.with(user, |learnt| {
            learnt.contacts_at = Some(at);
            learnt.unknown_sender = false;
        });
    }

    pub(super) fn unknown_sender(&self, user: Uuid) {
        self.with(user, |learnt| learnt.unknown_sender = true);
    }
}

/// Before a round of `user` with `client`: removes what a crash left of the
/// files of messages (once in a program run), tells `store` whether messages
/// go to this server, and whether those with attachments do (`delivers` and
/// `attachments`, if given, instead of asking it), and fetches the contacts
/// of the account if they are due. Nothing here stops the round. Returns
/// whether the contacts changed.
pub(super) fn before_round(
    shared: &Shared,
    user: Uuid,
    client: &SyncClient,
    store: &mut AppStore,
    delivers: Option<bool>,
    attachments: Option<bool>,
) -> bool {
    if !shared.chats.swept(user) && store.sweep_message_files() {
        shared.chats.set_swept(user);
    }
    // Asked at most once, and only for what it has not said yet.
    let status = OnceCell::new();
    let status = || status.get_or_init(|| client.status().ok()).as_ref();
    let delivers = delivers.unwrap_or_else(|| {
        let ask = || status().is_some_and(|status| status.messages);
        shared.chats.server_delivers(user, ask)
    });
    let attachments = delivers
        && attachments.unwrap_or_else(|| {
            let ask = || status().is_some_and(|status| status.attachments);
            shared.chats.server_takes_attachments(user, ask)
        });
    store.set_messages(delivers, attachments);
    if !delivers {
        return false;
    }
    let has_none = store.has_no_contacts().unwrap_or(false);
    let now = Instant::now();
    if !shared.chats.contacts_due(user, has_none, now) {
        return false;
    }
    let Ok(listed) = client.contacts() else {
        return false;
    };
    match store.set_contacts(&listed) {
        Ok(changed) => {
            shared.chats.contacts_fetched(user, now);
            changed
        }
        Err(_) => false,
    }
}

/// After a round of `user`, also one that failed: a message of an unknown
/// sender brings the contacts with the next round, one of a live position a
/// look at those of others.
pub(super) fn after_round(shared: &Shared, user: Uuid, store: &mut AppStore) {
    store.tell_live_message();
    if store.take_unknown_sender() {
        shared.chats.unknown_sender(user);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_asked_until_it_delivers() {
        let memo = ChatMemo::default();
        let (alex, kim) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let mut asked = 0;
        let mut ask = |answer: bool| {
            memo.server_delivers(alex, || {
                asked += 1;
                answer
            })
        };
        // A server without messages is asked again at every round.
        assert!(!ask(false));
        assert!(!ask(false));
        assert!(ask(true));
        // Once it said so, never again in this program run.
        assert!(ask(false));
        assert_eq!(asked, 3);
        // Each account for itself.
        assert!(!memo.server_delivers(kim, || false));
    }

    #[test]
    fn contacts_are_due_when_old_missing_or_a_sender_is_unknown() {
        let memo = ChatMemo::default();
        let alex = Uuid::from_u128(1);
        let start = Instant::now();
        assert!(memo.contacts_due(alex, false, start));
        memo.contacts_fetched(alex, start);
        assert!(!memo.contacts_due(alex, false, start + Duration::from_secs(60)));
        assert!(memo.contacts_due(alex, true, start));
        assert!(memo.contacts_due(alex, false, start + CONTACTS_FRESH + Duration::from_secs(1)));
        memo.unknown_sender(alex);
        assert!(memo.contacts_due(alex, false, start));
        memo.contacts_fetched(alex, start);
        assert!(!memo.contacts_due(alex, false, start));
    }
}
