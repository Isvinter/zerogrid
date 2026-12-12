//! Conversations between users. A message is checked, stamped with the
//! server's time and stored, in the same transaction, in the items of every
//! member that is not disabled. After that it never changes: each member can
//! only delete their own copy.

use core_sync::chat::{chat_id, same_message, text_ok};
use core_sync::content::{MESSAGE_TEXT_FORMAT, MessageData};
use core_sync::items::{Item, PushOutcome, reason};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::items::{envelope, exists, kept, later_wins, next_seq, rejected, store};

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

/// The rules for an item of kind `message`, in this order; with the users
/// that got a new entry.
pub(crate) fn push_message(conn: &Connection, user: Uuid, item: &Item, now_ms: i64) -> Outcome {
    let current = match envelope(conn, user, item, now_ms)? {
        Ok(current) => current,
        Err(refusal) => return Ok((refusal, Vec::new())),
    };
    if item.parent.is_some() || !item.files.is_empty() || item.format != MESSAGE_TEXT_FORMAT {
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
        || data.attachment.is_some()
        || !text_ok(&data.text)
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

    let server_at_ms = match last {
        None => {
            conn.execute(
                "INSERT INTO chats (id, created_at, last_at) VALUES (?1, ?2, ?3)",
                params![data.chat, now_ms, now_ms],
            )?;
            let mut insert =
                conn.prepare_cached("INSERT INTO chat_members (chat_id, user_id) VALUES (?1, ?2)")?;
            insert.execute(params![data.chat, user])?;
            for &other in &others {
                insert.execute(params![data.chat, other])?;
            }
            now_ms
        }
        Some(last) => {
            let at = now_ms.max(last.saturating_add(1));
            conn.execute(
                "UPDATE chats SET last_at = ?2 WHERE id = ?1",
                params![data.chat, at],
            )?;
            at
        }
    };
    let mut stamped = kept(item);
    if let Some(map) = stamped.data.as_object_mut() {
        map.insert("server_at_ms".into(), server_at_ms.into());
    }
    let seq = next_seq(conn, user)?;
    store(conn, user, &stamped, seq)?;
    for &other in &others {
        let other_seq = next_seq(conn, other)?;
        store(conn, other, &stamped, other_seq)?;
    }
    let outcome = PushOutcome::Accepted {
        seq,
        files: Vec::new(),
    };
    Ok((outcome, [user].into_iter().chain(others).collect()))
}
