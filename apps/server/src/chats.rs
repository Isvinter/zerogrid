//! Conversations between users. A message is checked, stamped with the
//! server's time and stored, in the same transaction, in the items of every
//! member that is not disabled. After that it never changes: each member can
//! only delete their own copy. The parts of a message follow it the same way;
//! the files of both reach the members by `deliveries`.

use core_sync::chat::{call_line_id, chat_id, message_text_ok, same_message};
use core_sync::content::{
    Attachment, CallOutcome, MESSAGE_FORMAT, MESSAGE_PART_FORMAT, MESSAGE_TEXT_FORMAT, MediaData,
    MessageData,
};
use core_sync::items::{FileRef, Item, KIND_MESSAGE, PushOutcome, ROLE_FILE, reason, same_content};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use uuid::Uuid;

use crate::deliveries::owe;
use crate::files::MAX_FILE_BYTES;
use crate::items::{
    envelope, exists, kept, later_wins, mark_present, next_seq, rejected, store, update_need,
};

type Outcome = rusqlite::Result<(PushOutcome, Vec<Uuid>)>;

fn refused(reason: &str) -> Outcome {
    Ok((rejected(reason), Vec::new()))
}

/// The largest `server_at_ms` of `chat`, `None` if the chat is unknown.
fn last_at(conn: &Connection, chat: Uuid) -> rusqlite::Result<Option<i64>> {
    conn.prepare_cached("SELECT last_at FROM chats WHERE id = ?1")?
        .query_row([chat], |r| r.get(0))
        .optional()
}

/// The members of `chat`, each with whether the account is disabled.
fn members(conn: &Connection, chat: Uuid) -> rusqlite::Result<Vec<(Uuid, bool)>> {
    conn.prepare_cached(
        "SELECT users.id, users.disabled FROM chat_members
         JOIN users ON users.id = chat_members.user_id
         WHERE chat_members.chat_id = ?1",
    )?
    .query_map([chat], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))?
    .collect()
}

/// An account that exists and is not disabled.
fn active(conn: &Connection, user: Uuid) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM users WHERE id = ?1 AND disabled = 0")?
        .exists([user])
}

/// Whether files as large as named can be uploaded.
fn sizes_ok(files: &[FileRef]) -> bool {
    files.iter().all(|file| file.size <= MAX_FILE_BYTES)
}

/// Whether text, attachment and files of a message fit its format.
fn content_ok(format: u32, data: &MessageData, files: &[FileRef]) -> bool {
    if format == MESSAGE_TEXT_FORMAT {
        return data.attachment.is_none() && message_text_ok(&data.text, false);
    }
    let Some(attachment) = data.known_attachment() else {
        return false;
    };
    // Only the server writes the line of a call, see `store_call_line`.
    if matches!(attachment, Attachment::Call { .. }) {
        return false;
    }
    let files_ok = match (attachment.role(), files) {
        (None, []) => true,
        (Some(role), [file]) => file.role == role,
        _ => false,
    };
    files_ok && sizes_ok(files) && attachment.valid() && message_text_ok(&data.text, true)
}

/// Stores `item` (already `kept`) for `user` and all `others`, and notes the
/// files `user` owes them.
fn distribute(
    conn: &Connection,
    user: Uuid,
    others: Vec<Uuid>,
    mut item: Item,
    now_ms: i64,
) -> Outcome {
    let seq = next_seq(conn, user)?;
    store(conn, user, &item, seq)?;
    for &other in &others {
        let other_seq = next_seq(conn, other)?;
        store(conn, other, &item, other_seq)?;
        owe(conn, user, other, &item.files)?;
    }
    let touched: Vec<Uuid> = [user].into_iter().chain(others).collect();
    // Who has a file already that nothing needed keeps it from now on.
    for &member in &touched {
        for file in &item.files {
            update_need(conn, member, &file.sha256, now_ms)?;
        }
    }
    mark_present(conn, user, &mut item)?;
    let outcome = PushOutcome::Accepted {
        seq,
        files: item.files,
    };
    Ok((outcome, touched))
}

/// The rules for an item of kind `message`, in this order; with the users
/// that got a new entry.
pub(crate) fn push_message(conn: &Connection, user: Uuid, item: &Item, now_ms: i64) -> Outcome {
    let current = match envelope(conn, user, item, now_ms)? {
        Ok(current) => current,
        Err(refusal) => return Ok((refusal, Vec::new())),
    };
    let format_ok = match item.format {
        MESSAGE_TEXT_FORMAT => item.files.is_empty(),
        MESSAGE_FORMAT => true,
        _ => false,
    };
    if item.parent.is_some() || !format_ok {
        return refused(reason::INVALID);
    }
    if item.deleted {
        // Only the own copy; a message deleted before it was sent stays here too.
        return later_wins(conn, user, item, current, now_ms);
    }
    if let Some(current) = current {
        if current.item.deleted || !same_message(item, &current.item) {
            return Ok((PushOutcome::Stale { current }, Vec::new()));
        }
        let outcome = PushOutcome::Accepted {
            seq: current.seq,
            files: current.item.files,
        };
        return Ok((outcome, Vec::new()));
    }

    let Ok(data) = serde_json::from_value::<MessageData>(item.data.clone()) else {
        return refused(reason::INVALID);
    };
    if data.from != user
        || !content_ok(item.format, &data, &item.files)
        || data.sent_at_ms != item.updated_at_ms
    {
        return refused(reason::INVALID);
    }
    let last = last_at(conn, data.chat)?;
    let others: Vec<Uuid> = match last {
        None => {
            let Some(peer) = data
                .peer
                .filter(|&peer| peer != user && data.chat == chat_id(user, peer))
            else {
                return refused(reason::INVALID);
            };
            if !active(conn, peer)? {
                return refused(reason::NO_RECIPIENT);
            }
            vec![peer]
        }
        Some(_) => {
            let members = members(conn, data.chat)?;
            if !members.iter().any(|&(member, _)| member == user) {
                return refused(reason::INVALID);
            }
            let others: Vec<Uuid> = members
                .into_iter()
                .filter(|&(member, disabled)| member != user && !disabled)
                .map(|(member, _)| member)
                .collect();
            // Nobody left who could read it: refused like a first message,
            // so the sender can send it again once the account is back.
            if others.is_empty() {
                return refused(reason::NO_RECIPIENT);
            }
            others
        }
    };
    for &other in &others {
        if exists(conn, other, item.id)? {
            return refused(reason::INVALID);
        }
    }
    let has_parts = matches!(data.known_attachment(), Some(Attachment::Tour { .. }));
    if has_parts && message_with_parts(conn, item.id)?.is_some() {
        // The id of a message between others.
        return refused(reason::INVALID);
    }

    let delivered = deliver(conn, user, others, data.chat, last, kept(item), now_ms)?;
    // After it: the conversation the row names exists only then.
    if has_parts {
        conn.execute(
            "INSERT INTO chat_messages (id, chat_id, sender) VALUES (?1, ?2, ?3)",
            params![item.id, data.chat, user],
        )?;
    }
    Ok(delivered)
}

/// Gives the message `item` of `user` to `others` its server time and stores
/// it for all of them. `last` is [`last_at`] of `chat`: `None` opens the
/// conversation.
fn deliver(
    conn: &Connection,
    user: Uuid,
    others: Vec<Uuid>,
    chat: Uuid,
    last: Option<i64>,
    mut item: Item,
    now_ms: i64,
) -> Outcome {
    let server_at_ms = match last {
        None => {
            conn.execute(
                "INSERT INTO chats (id, created_at, last_at) VALUES (?1, ?2, ?3)",
                params![chat, now_ms, now_ms],
            )?;
            let mut insert =
                conn.prepare_cached("INSERT INTO chat_members (chat_id, user_id) VALUES (?1, ?2)")?;
            insert.execute(params![chat, user])?;
            for &other in &others {
                insert.execute(params![chat, other])?;
            }
            now_ms
        }
        Some(last) => {
            let at = now_ms.max(last.saturating_add(1));
            conn.execute(
                "UPDATE chats SET last_at = ?2 WHERE id = ?1",
                params![chat, at],
            )?;
            at
        }
    };
    if let Some(map) = item.data.as_object_mut() {
        map.insert("server_at_ms".into(), server_at_ms.into());
    }
    distribute(conn, user, others, item, now_ms)
}

/// A voice call that is over, as its line says it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CallLine {
    pub call: Uuid,
    pub caller: Uuid,
    pub callee: Uuid,
    pub outcome: CallOutcome,
    pub duration_s: Option<u32>,
    pub began_at_ms: i64,
}

// Written by hand so that `{:?}` never prints who called whom.
impl std::fmt::Debug for CallLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallLine")
            .field("call", &self.call)
            .field("caller", &"<redacted>")
            .field("callee", &"<redacted>")
            .field("outcome", &self.outcome)
            .field("duration_s", &self.duration_s)
            .field("began_at_ms", &self.began_at_ms)
            .finish()
    }
}

/// Writes the line of a call: a message of the caller to the one called, with
/// the users that got it. `None` if the line was there before, or one of the
/// two is disabled or gone. The caller of this holds the transaction.
pub(crate) fn store_call_line(
    conn: &Connection,
    line: &CallLine,
    now_ms: i64,
) -> rusqlite::Result<Option<Vec<Uuid>>> {
    let id = call_line_id(line.call);
    for user in [line.caller, line.callee] {
        if !active(conn, user)? || exists(conn, user, id)? {
            return Ok(None);
        }
    }
    let chat = chat_id(line.caller, line.callee);
    let attachment = Attachment::Call {
        call: line.call,
        outcome: line.outcome,
        duration_s: line.duration_s,
    };
    let data = MessageData {
        chat,
        from: line.caller,
        peer: Some(line.callee),
        sent_at_ms: line.began_at_ms,
        server_at_ms: None,
        text: String::new(),
        attachment: Some(to_value(&attachment)?),
    };
    let item = Item {
        kind: KIND_MESSAGE.into(),
        id,
        parent: None,
        updated_at_ms: line.began_at_ms,
        deleted: false,
        format: MESSAGE_FORMAT,
        data: to_value(&data)?,
        files: Vec::new(),
    };
    let last = last_at(conn, chat)?;
    let (_, touched) = deliver(
        conn,
        line.caller,
        vec![line.callee],
        chat,
        last,
        item,
        now_ms,
    )?;
    Ok(Some(touched))
}

fn to_value(value: &impl Serialize) -> rusqlite::Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

/// Chat and sender of a message that can have parts, also once deleted.
fn message_with_parts(conn: &Connection, id: Uuid) -> rusqlite::Result<Option<(Uuid, Uuid)>> {
    conn.prepare_cached("SELECT chat_id, sender FROM chat_messages WHERE id = ?1")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// Whether `user` has the item `id` and did not delete it.
fn keeps(conn: &Connection, user: Uuid, id: Uuid) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM items WHERE user_id = ?1 AND id = ?2 AND deleted = 0")?
        .exists(params![user, id])
}

/// Whether `item` has the content of a part: a photo, a voice note or a text.
fn part_ok(item: &Item) -> bool {
    let files_ok = match item.files.as_slice() {
        [] => true,
        [file] => file.role == ROLE_FILE,
        _ => false,
    };
    files_ok
        && sizes_ok(&item.files)
        && serde_json::from_value::<MediaData>(item.data.clone())
            .is_ok_and(|data| matches!(data.kind.as_str(), "photo" | "voice" | "text"))
}

/// The rules for an item of kind `message_part`, in this order; with the
/// users that got a new entry.
pub(crate) fn push_message_part(
    conn: &Connection,
    user: Uuid,
    item: &Item,
    now_ms: i64,
) -> Outcome {
    let current = match envelope(conn, user, item, now_ms)? {
        Ok(current) => current,
        Err(refusal) => return Ok((refusal, Vec::new())),
    };
    if item.format != MESSAGE_PART_FORMAT || item.deleted {
        return refused(reason::INVALID);
    }
    if let Some(current) = current {
        if !same_content(item, &current.item) {
            return Ok((PushOutcome::Stale { current }, Vec::new()));
        }
        let outcome = PushOutcome::Accepted {
            seq: current.seq,
            files: current.item.files,
        };
        return Ok((outcome, Vec::new()));
    }
    if !part_ok(item) {
        return refused(reason::INVALID);
    }
    let Some(parent) = item.parent else {
        return refused(reason::UNKNOWN_PARENT);
    };
    let chat = match message_with_parts(conn, parent)? {
        Some((chat, sender)) if sender == user => chat,
        _ => return refused(reason::UNKNOWN_PARENT),
    };
    let mut others = members(conn, chat)?;
    others.retain(|&(member, disabled)| member != user && !disabled);
    if others.is_empty() {
        return refused(reason::NO_RECIPIENT);
    }
    let mut recipients = Vec::new();
    for (other, _) in others {
        // Who deleted the message wants nothing more of it.
        if !keeps(conn, other, parent)? {
            continue;
        }
        if exists(conn, other, item.id)? {
            return refused(reason::INVALID);
        }
        recipients.push(other);
    }
    distribute(conn, user, recipients, kept(item), now_ms)
}
