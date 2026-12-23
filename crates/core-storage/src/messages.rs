//! Contacts, messages and read marks of an account.
//!
//! Every account on this device holds its own copy of a message, under the
//! same id: the key of a message is its owner and its id, and every lookup
//! carries the owner of the scope. A conversation is ordered by the time the
//! server accepted a message (`server_at`), never by a device's clock; one
//! the server has not accepted yet stands at the end. "Unread" are live
//! messages of others accepted after the account's read mark.
//!
//! Only an account has messages: under `Scope::Unowned` and `Scope::Nobody`
//! reads are empty and writes fail with `StorageError::NoOwner`.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::message_files::{drop_attachments, write_file};
use crate::transaction::atomic;
use crate::{MessageFile, Storage, StorageError};

/// An account of the server as last listed to the scope's owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactRow {
    pub id: Uuid,
    pub display: String,
    /// False once the server no longer lists it; it keeps its name.
    pub listed: bool,
}

/// A live message of the scope's owner's copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRow {
    pub id: Uuid,
    pub chat: Uuid,
    pub sender: Uuid,
    /// The other member, in a conversation of two.
    pub peer: Option<Uuid>,
    pub sent_at_ms: i64,
    /// When the server accepted it; `None` until then.
    pub server_at_ms: Option<i64>,
    pub text: String,
    /// What it carries, as it is stored.
    pub attachment_json: Option<String>,
    /// Why the server refused it, if it did at its present state.
    pub problem: Option<String>,
    /// Why the server refused a part of it, the first one it did.
    pub part_problem: Option<String>,
}

/// A message the scope's owner writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMessage {
    pub id: Uuid,
    pub chat: Uuid,
    pub peer: Uuid,
    pub sent_at_ms: i64,
    pub text: String,
    pub attachment_json: Option<String>,
}

/// A part of a message the scope's owner writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPart {
    pub id: Uuid,
    /// What a medium of a tour carries, as JSON.
    pub data_json: String,
    pub file: Option<MessageFile>,
}

/// A part of a live message: a photo or note of the tour it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartRow {
    pub id: Uuid,
    pub message: Uuid,
    pub data_json: String,
}

/// A conversation with at least one live message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRow {
    pub chat: Uuid,
    /// The other member.
    pub peer: Uuid,
    /// The last message in the order of the conversation.
    pub last: MessageRow,
    pub unread: u32,
}

/// The columns of a [`MessageRow`], read by [`read_message`].
const MESSAGE_COLUMNS: &str = "id, chat, sender, peer, sent_at, server_at, text,
     attachment_json, CASE WHEN problem_rev = rev THEN problem END,
     (SELECT p.problem FROM message_parts p
      WHERE p.owner = messages.owner AND p.message = messages.id AND p.problem_rev = p.rev
      ORDER BY p.seq LIMIT 1)";

/// The order of a conversation: by the server's time, those it has not
/// accepted at the end, then by the time of writing and the id.
const ORDER: &str = "server_at IS NULL, server_at, sent_at, id";

fn read_message(row: &Row<'_>) -> rusqlite::Result<MessageRow> {
    Ok(MessageRow {
        id: row.get(0)?,
        chat: row.get(1)?,
        sender: row.get(2)?,
        peer: row.get(3)?,
        sent_at_ms: row.get(4)?,
        server_at_ms: row.get(5)?,
        text: row.get(6)?,
        attachment_json: row.get(7)?,
        problem: row.get(8)?,
        part_problem: row.get(9)?,
    })
}

/// SQL condition that the message `m` of `owner` is one of others that
/// `owner` has not read: accepted after the read mark of its conversation,
/// or there is none.
fn unread(owner: Uuid) -> String {
    format!(
        "m.sender IS NOT x'{}' AND NOT EXISTS (SELECT 1 FROM chat_states s
             WHERE s.owner = m.owner AND s.chat = m.chat
             AND (m.server_at IS NULL OR m.server_at <= s.read_until))
         AND NOT COALESCE(CASE WHEN json_valid(m.attachment_json) THEN
             json_extract(m.attachment_json, '$.type') = 'call'
             AND COALESCE(json_extract(m.attachment_json, '$.outcome'), '')
                 NOT IN ('no_answer', 'cancelled', 'busy')
             END, 0)",
        owner.simple()
    )
}

impl Storage {
    /// Makes the list of the server the contacts of the scope's owner: those
    /// listed get their name, one missing stays with `listed = false` and its
    /// name. `true` if anything changed.
    pub fn set_contacts(&mut self, listed: &[(Uuid, String)]) -> Result<bool, StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let old: HashMap<Uuid, (String, bool)> = {
            let mut stmt =
                tx.prepare("SELECT user_id, display, listed FROM contacts WHERE owner = ?1")?;
            let rows =
                stmt.query_map([owner], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut changed = false;
        for (id, display) in listed {
            if old.get(id) != Some(&(display.clone(), true)) {
                tx.execute(
                    "INSERT OR REPLACE INTO contacts (owner, user_id, display, listed)
                     VALUES (?1, ?2, ?3, 1)",
                    params![owner, id, display],
                )?;
                changed = true;
            }
        }
        for (id, (_, was_listed)) in &old {
            if *was_listed && !listed.iter().any(|(listed, _)| listed == id) {
                tx.execute(
                    "UPDATE contacts SET listed = 0 WHERE owner = ?1 AND user_id = ?2",
                    params![owner, id],
                )?;
                changed = true;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// The contacts of the scope's owner, by name.
    pub fn contacts(&self) -> Result<Vec<ContactRow>, StorageError> {
        let sql = format!(
            "SELECT user_id, display, listed FROM contacts WHERE {}
             ORDER BY display, user_id",
            self.scope.syncs("owner")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            Ok(ContactRow {
                id: row.get(0)?,
                display: row.get(1)?,
                listed: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Stores a message the scope's owner writes, its sender, at `rev` 1,
    /// never at the server; its time is the time of writing.
    pub fn add_message(&mut self, row: &NewMessage) -> Result<(), StorageError> {
        self.add_message_with(row, &[], &[])
    }

    /// Like [`Storage::add_message`], with the files of the message itself
    /// and its parts in their order, all or nothing. [`StorageError::Invalid`]
    /// if a file names another item than the message or its part.
    pub fn add_message_with(
        &mut self,
        row: &NewMessage,
        files: &[MessageFile],
        parts: &[NewPart],
    ) -> Result<(), StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        tx.execute(
            "INSERT INTO messages (owner, id, chat, sender, peer, sent_at, text, attachment_json,
                 updated_at, rev, server_rev)
             VALUES (?1, ?2, ?3, ?1, ?4, ?5, ?6, ?7, ?5, 1, 0)",
            params![
                owner,
                row.id,
                row.chat,
                row.peer,
                row.sent_at_ms,
                row.text,
                row.attachment_json
            ],
        )?;
        let add_file = |item: Uuid, file: &MessageFile| match file.item == item {
            true => write_file(&tx, owner, file),
            false => Err(StorageError::Invalid(format!(
                "a file of {} given for {item}",
                file.item
            ))),
        };
        for file in files {
            add_file(row.id, file)?;
        }
        for (seq, part) in parts.iter().enumerate() {
            tx.execute(
                "INSERT INTO message_parts (owner, id, message, seq, data_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    owner,
                    part.id,
                    row.id,
                    seq as i64,
                    part.data_json,
                    row.sent_at_ms
                ],
            )?;
            if let Some(file) = &part.file {
                add_file(part.id, file)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The parts of a live message of the scope's owner, in their order;
    /// none of a deleted one, also while some are still to be sent.
    pub fn message_parts(&self, message: Uuid) -> Result<Vec<PartRow>, StorageError> {
        let sql = format!(
            "SELECT p.id, p.message, p.data_json FROM message_parts p
             JOIN messages m ON m.owner = p.owner AND m.id = p.message
             WHERE p.message = ?1 AND m.deleted_at IS NULL AND {}
             ORDER BY p.seq, p.id",
            self.scope.syncs("p.owner")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([message], |row| {
            Ok(PartRow {
                id: row.get(0)?,
                message: row.get(1)?,
                data_json: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The live messages of a conversation, in its order.
    pub fn chat_messages(&self, chat: Uuid) -> Result<Vec<MessageRow>, StorageError> {
        let sql = format!(
            "SELECT {MESSAGE_COLUMNS} FROM messages
             WHERE chat = ?1 AND deleted_at IS NULL AND {}
             ORDER BY {ORDER}",
            self.scope.syncs("owner")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([chat], read_message)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The messages of others that say a live position begins or ends, not
    /// deleted ones, in the order of a conversation: those the server
    /// accepted at `since_ms` or later, so a sender's clock does not matter.
    pub fn live_messages(&self, since_ms: i64) -> Result<Vec<MessageRow>, StorageError> {
        let Ok(owner) = self.scope.sync_owner() else {
            return Ok(Vec::new());
        };
        let sql = format!(
            "SELECT {MESSAGE_COLUMNS} FROM messages
             WHERE owner = ?1 AND sender <> ?1 AND deleted_at IS NULL
             AND server_at >= ?2
             AND CASE WHEN json_valid(attachment_json)
                 THEN json_extract(attachment_json, '$.type') = 'live' END
             ORDER BY {ORDER}"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![owner, since_ms], read_message)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The conversations with at least one live message, the one with the
    /// latest last message first. The other member is read from the messages;
    /// a conversation where none names one is left out.
    pub fn chats(&self) -> Result<Vec<ChatRow>, StorageError> {
        let Ok(owner) = self.scope.sync_owner() else {
            return Ok(Vec::new());
        };
        let sql = format!(
            "SELECT {MESSAGE_COLUMNS} FROM messages
             WHERE owner = ?1 AND deleted_at IS NULL
             ORDER BY {ORDER}"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([owner], read_message)?;
        // In the order of the conversations, so the last one read is the last.
        let mut chats: Vec<(Option<Uuid>, MessageRow)> = Vec::new();
        let mut at: HashMap<Uuid, usize> = HashMap::new();
        for row in rows {
            let row = row?;
            let other = match row.sender == owner {
                true => row.peer,
                false => Some(row.sender),
            };
            match at.get(&row.chat) {
                Some(&i) => {
                    let (peer, last) = &mut chats[i];
                    *peer = peer.or(other);
                    *last = row;
                }
                None => {
                    at.insert(row.chat, chats.len());
                    chats.push((other, row));
                }
            }
        }
        let unread: HashMap<Uuid, u32> = {
            let mut stmt = self.conn.prepare(&format!(
                "SELECT m.chat, COUNT(*) FROM messages m
                 WHERE m.owner = ?1 AND m.deleted_at IS NULL AND {}
                 GROUP BY m.chat",
                unread(owner)
            ))?;
            let rows = stmt.query_map([owner], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut out: Vec<ChatRow> = chats
            .into_iter()
            .filter_map(|(peer, last)| {
                Some(ChatRow {
                    chat: last.chat,
                    peer: peer?,
                    unread: unread.get(&last.chat).copied().unwrap_or(0),
                    last,
                })
            })
            .collect();
        let key = |c: &ChatRow| {
            let m = &c.last;
            (m.server_at_ms.is_none(), m.server_at_ms, m.sent_at_ms, m.id)
        };
        out.sort_by_key(|c| std::cmp::Reverse(key(c)));
        Ok(out)
    }

    /// How many live messages of others the scope's owner has not read, in
    /// all conversations.
    pub fn unread_messages(&self) -> Result<u32, StorageError> {
        let Ok(owner) = self.scope.sync_owner() else {
            return Ok(0);
        };
        let sql = format!(
            "SELECT COUNT(*) FROM messages m WHERE m.owner = ?1 AND m.deleted_at IS NULL AND {}",
            unread(owner)
        );
        Ok(self.conn.query_row(&sql, [owner], |row| row.get(0))?)
    }

    /// Raises the read mark of a conversation to the latest server time of
    /// its live messages, never lowers it. The row is made with `state_id`
    /// if there is none (`core-app` passes the id derived from owner and
    /// conversation). A change raises `rev` and sets the time to `now_ms`,
    /// but always after the one before; `true` if there was one.
    pub fn mark_chat_read(
        &mut self,
        chat: Uuid,
        state_id: Uuid,
        now_ms: i64,
    ) -> Result<bool, StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let latest: Option<i64> = tx.query_row(
            "SELECT MAX(server_at) FROM messages
             WHERE owner = ?1 AND chat = ?2 AND deleted_at IS NULL",
            params![owner, chat],
            |row| row.get(0),
        )?;
        let Some(latest) = latest else {
            return Ok(false);
        };
        let current: Option<i64> = tx
            .query_row(
                "SELECT read_until FROM chat_states WHERE owner = ?1 AND chat = ?2",
                params![owner, chat],
                |row| row.get(0),
            )
            .optional()?;
        match current {
            Some(read_until) if read_until >= latest => return Ok(false),
            Some(_) => tx.execute(
                "UPDATE chat_states SET read_until = ?3, updated_at = MAX(?4, updated_at + 1),
                     rev = rev + 1
                 WHERE owner = ?1 AND chat = ?2",
                params![owner, chat, latest, now_ms],
            )?,
            None => tx.execute(
                "INSERT INTO chat_states (id, owner, chat, read_until, updated_at, rev, server_rev)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1, 0)",
                params![state_id, owner, chat, latest, now_ms],
            )?,
        };
        tx.commit()?;
        Ok(true)
    }

    /// Deletes the scope's owner's copy of a message, a local change: its
    /// text and attachment are emptied, and its time becomes `now_ms`, but
    /// always after the one before, so the deletion is later than the message
    /// also where this device's clock is behind the sender's. Its parts and
    /// file rows go with it, except what its recipient is still owed (see
    /// `message_files`). Deleting a deleted one changes nothing;
    /// [`StorageError::NotFound`] if there is none.
    pub fn delete_message(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let deleted = tx.execute(&format!("{DELETE} AND id = ?3"), params![owner, now_ms, id])?;
        let exists = deleted > 0
            || tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE owner = ?1 AND id = ?2)",
                params![owner, id],
                |row| row.get(0),
            )?;
        if !exists {
            return Err(StorageError::NotFound(id));
        }
        drop_attachments(&tx, owner)?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes the scope's owner's copies of all live messages of a
    /// conversation, as [`Storage::delete_message`] does; returns how many.
    pub fn clear_chat(&mut self, chat: Uuid, now_ms: i64) -> Result<u32, StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let deleted = tx.execute(
            &format!("{DELETE} AND chat = ?3"),
            params![owner, now_ms, chat],
        )?;
        drop_attachments(&tx, owner)?;
        tx.commit()?;
        u32::try_from(deleted).map_err(|_| StorageError::Corrupt("count of messages".into()))
    }

    /// Sends a message again that the server refused, and the parts of it
    /// that it refused: `rev + 1`, so their problem no longer counts. Where
    /// only parts were refused, the message itself is not sent again.
    /// [`StorageError::NotFound`] if there is none.
    pub fn retry_message(&mut self, id: Uuid) -> Result<(), StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let parts = tx.execute(
            "UPDATE message_parts SET rev = rev + 1
             WHERE owner = ?1 AND message = ?2 AND problem_rev = rev",
            params![owner, id],
        )?;
        let changed = tx.execute(
            "UPDATE messages SET rev = rev + 1
             WHERE owner = ?1 AND id = ?2 AND (?3 = 0 OR problem_rev = rev)",
            params![owner, id, parts as i64],
        )?;
        if parts + changed == 0 {
            return Err(StorageError::NotFound(id));
        }
        tx.commit()?;
        Ok(())
    }
}

/// Deletes live messages of owner `?1` at time `?2`; the caller adds the
/// condition that picks them, with `?3`.
const DELETE: &str = "UPDATE messages SET deleted_at = MAX(?2, updated_at + 1),
         updated_at = MAX(?2, updated_at + 1), text = '', attachment_json = NULL,
         rev = rev + 1
     WHERE owner = ?1 AND deleted_at IS NULL";
