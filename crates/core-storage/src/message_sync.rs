//! What the synchronisation of messages and read marks needs of the storage:
//! the entries as the server sees them, which of them changed, and the
//! server's state taken over without counting as a change.
//!
//! The `rev` the server has of either is its `server_rev`. A message is the
//! copy of the scope's owner: the same id under another account is another
//! row and never "another owner's". Its problem lives in its own row
//! (`problem` at `problem_rev`), not in `sync_problems`, which is keyed by
//! the id alone. A deleted message that was never at the server is never
//! sent, unless the server shows it after all (the answer to its sending was
//! lost, see `note_message_at_server`). A part of a message is sent once its
//! message is at the server, also if that was deleted here since (see
//! `message_files`). The rules of scopes are those of `sync`.

use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::message_files::drop_attachments;
use crate::scope::Scope;
use crate::sync::PutSynced;
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// A message as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncMessage {
    pub id: Uuid,
    pub chat: Uuid,
    pub sender: Uuid,
    pub peer: Option<Uuid>,
    pub sent_at_ms: i64,
    pub server_at_ms: Option<i64>,
    /// Empty once deleted.
    pub text: String,
    pub attachment_json: Option<String>,
    pub updated_at_ms: i64,
    pub deleted: bool,
}

/// A part of a message as the synchronisation sees it. It is never deleted
/// on its own, only with its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncMessagePart {
    pub id: Uuid,
    pub message: Uuid,
    /// What a medium of a tour carries, as JSON.
    pub data_json: String,
    pub updated_at_ms: i64,
}

/// A read mark as the synchronisation sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncChatState {
    pub id: Uuid,
    pub chat: Uuid,
    pub read_until_ms: i64,
    pub updated_at_ms: i64,
}

/// The ids of the changed messages to send, by the time of writing: live
/// ones, and deleted ones the server had, but none the server refused at
/// its present `rev`.
pub(crate) fn changed_messages(scope: Scope) -> String {
    format!(
        "SELECT id FROM messages
         WHERE rev > server_rev AND (deleted_at IS NULL OR server_rev > 0)
         AND (problem_rev IS NULL OR problem_rev <> rev) AND {}
         ORDER BY sent_at, id",
        scope.syncs("owner")
    )
}

/// The ids of the changed parts to send, in their order: those whose message
/// is at the server, but none the server refused at its present `rev`.
pub(crate) fn changed_message_parts(scope: Scope) -> String {
    format!(
        "SELECT p.id FROM message_parts p
         JOIN messages m ON m.owner = p.owner AND m.id = p.message
         WHERE p.rev > p.server_rev AND m.server_rev > 0
         AND (p.problem_rev IS NULL OR p.problem_rev <> p.rev) AND {}
         ORDER BY m.sent_at, m.id, p.seq, p.id",
        scope.syncs("p.owner")
    )
}

/// The ids of the changed read marks to send, by time.
pub(crate) fn changed_chat_states(scope: Scope) -> String {
    format!(
        "SELECT id FROM chat_states WHERE rev > server_rev AND {}
         ORDER BY updated_at, id",
        scope.syncs("owner")
    )
}

/// Counts the live messages of the scope changed since the server last had
/// them, and those its owner sent, deleted ones included, with a part or a
/// file here that is not at the server.
pub(crate) fn unsent_messages(scope: Scope) -> String {
    format!(
        "SELECT COUNT(*) FROM messages m
         WHERE {} AND ((m.deleted_at IS NULL AND m.rev > m.server_rev)
             OR (m.sender = m.owner AND (
                 EXISTS (SELECT 1 FROM message_parts p
                     WHERE p.owner = m.owner AND p.message = m.id AND p.rev > p.server_rev)
                 OR EXISTS (SELECT 1 FROM message_files f
                     WHERE f.owner = m.owner AND f.held <> 0 AND f.at_server = 0
                     AND (f.item = m.id OR f.item IN (SELECT p.id FROM message_parts p
                         WHERE p.owner = m.owner AND p.message = m.id))))))",
        scope.syncs("m.owner")
    )
}

/// Counts the rows of `table` (messages or their parts) of the scope the
/// server refused at their present `rev`.
pub(crate) fn refused(table: &str, scope: Scope) -> String {
    format!(
        "SELECT COUNT(*) FROM {table}
         WHERE problem IS NOT NULL AND problem_rev = rev AND {}",
        scope.syncs("owner")
    )
}

impl Storage {
    /// The scope's owner's copy of a message as it is sent, deleted ones
    /// included; [`StorageError::NotFound`] if there is none.
    pub fn sync_message(&self, id: Uuid) -> Result<SyncMessage, StorageError> {
        let sql = format!(
            "SELECT chat, sender, peer, sent_at, server_at, text, attachment_json, updated_at,
                 deleted_at IS NOT NULL
             FROM messages WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], |row| {
                Ok(SyncMessage {
                    id,
                    chat: row.get(0)?,
                    sender: row.get(1)?,
                    peer: row.get(2)?,
                    sent_at_ms: row.get(3)?,
                    server_at_ms: row.get(4)?,
                    text: row.get(5)?,
                    attachment_json: row.get(6)?,
                    updated_at_ms: row.get(7)?,
                    deleted: row.get(8)?,
                })
            })
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    /// The server has a message deleted here that counts as never sent (the
    /// answer to its sending was lost): its deletion becomes a change the
    /// server has not got, so it goes up. Only for a deleted copy of the
    /// scope's owner whose `server_rev` is still 0; returns whether it was one.
    pub fn note_message_at_server(&mut self, id: Uuid) -> Result<bool, StorageError> {
        let sql = format!(
            "UPDATE messages SET server_rev = rev - 1
             WHERE id = ?1 AND deleted_at IS NOT NULL AND server_rev = 0 AND rev > 1 AND {}",
            self.scope.syncs("owner")
        );
        Ok(self.conn.execute(&sql, [id])? > 0)
    }

    /// The scope's owner's copy of a part as it is sent, also of a message
    /// deleted here; [`StorageError::NotFound`] if there is none.
    pub fn sync_message_part(&self, id: Uuid) -> Result<SyncMessagePart, StorageError> {
        let sql = format!(
            "SELECT message, data_json, updated_at FROM message_parts WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], |row| {
                Ok(SyncMessagePart {
                    id,
                    message: row.get(0)?,
                    data_json: row.get(1)?,
                    updated_at_ms: row.get(2)?,
                })
            })
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    /// A read mark of the scope's owner as it is sent;
    /// [`StorageError::NotFound`] if there is none.
    pub fn sync_chat_state(&self, id: Uuid) -> Result<SyncChatState, StorageError> {
        let sql = format!(
            "SELECT chat, read_until, updated_at FROM chat_states WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], |row| {
                Ok(SyncChatState {
                    id,
                    chat: row.get(0)?,
                    read_until_ms: row.get(1)?,
                    updated_at_ms: row.get(2)?,
                })
            })
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    /// Takes the server's state of a message into the scope's owner's copy
    /// if its `rev` is still `seen` (`None`: absent); counts as synchronised.
    ///
    /// An unknown one is created at `rev` 1. A known one gets `rev + 1`,
    /// which is also its `server_rev`. A copy deleted here is not revived by
    /// a live state: only its `server_rev` becomes its `rev`, so its deletion
    /// is not sent again. Taking a deletion empties it as
    /// [`Storage::delete_message`] does. The same id under another account is
    /// no reason to refuse. [`PutSynced::Changed`] if it changed since it was seen;
    /// nothing is written then. [`StorageError::NoOwner`] without an account.
    pub fn put_server_message(
        &mut self,
        m: &SyncMessage,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let owner = self.scope.sync_owner()?;
        let deleted_at = m.deleted.then_some(m.updated_at_ms);
        let (text, attachment) = match m.deleted {
            true => ("", None),
            false => (m.text.as_str(), m.attachment_json.as_deref()),
        };
        let tx = atomic(&mut self.conn)?;
        let current: Option<(i64, bool)> = tx
            .query_row(
                "SELECT rev, deleted_at IS NOT NULL FROM messages WHERE owner = ?1 AND id = ?2",
                params![owner, m.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let values = params![
            owner,
            m.id,
            m.chat,
            m.sender,
            m.peer,
            m.sent_at_ms,
            m.server_at_ms,
            text,
            attachment,
            m.updated_at_ms,
            deleted_at
        ];
        match (current, seen) {
            (None, None) => {
                tx.execute(
                    "INSERT INTO messages (owner, id, chat, sender, peer, sent_at, server_at, text,
                         attachment_json, updated_at, deleted_at, rev, server_rev)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 1, 1)",
                    values,
                )?;
            }
            (Some((rev, true)), Some(seen)) if rev == seen && !m.deleted => {
                tx.execute(
                    "UPDATE messages SET server_rev = rev WHERE owner = ?1 AND id = ?2",
                    params![owner, m.id],
                )?;
            }
            (Some((rev, _)), Some(seen)) if rev == seen => {
                tx.execute(
                    "UPDATE messages SET chat = ?3, sender = ?4, peer = ?5, sent_at = ?6,
                         server_at = ?7, text = ?8, attachment_json = ?9, updated_at = ?10,
                         deleted_at = ?11, rev = rev + 1, server_rev = rev + 1
                     WHERE owner = ?1 AND id = ?2",
                    values,
                )?;
            }
            _ => return Ok(PutSynced::Changed),
        }
        if m.deleted {
            drop_attachments(&tx, owner)?;
        }
        tx.commit()?;
        Ok(PutSynced::Done)
    }

    /// Like [`Storage::put_server_message`], for a part of a message, which
    /// comes after the parts already here. Its message must live here, else
    /// [`StorageError::NotFound`] with the id of the message; nothing is
    /// written then. A known part stays with the message it belongs to.
    pub fn put_server_message_part(
        &mut self,
        part: &SyncMessagePart,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let live: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM messages
                 WHERE owner = ?1 AND id = ?2 AND deleted_at IS NULL)",
            params![owner, part.message],
            |row| row.get(0),
        )?;
        if !live {
            return Err(StorageError::NotFound(part.message));
        }
        let current: Option<i64> = tx
            .query_row(
                "SELECT rev FROM message_parts WHERE owner = ?1 AND id = ?2",
                params![owner, part.id],
                |row| row.get(0),
            )
            .optional()?;
        match (current, seen) {
            (None, None) => {
                tx.execute(
                    "INSERT INTO message_parts (owner, id, message, seq, data_json, updated_at,
                         rev, server_rev)
                     SELECT ?1, ?2, ?3, COALESCE(MAX(seq), -1) + 1, ?4, ?5, 1, 1
                     FROM message_parts WHERE owner = ?1 AND message = ?3",
                    params![
                        owner,
                        part.id,
                        part.message,
                        part.data_json,
                        part.updated_at_ms
                    ],
                )?;
            }
            (Some(rev), Some(seen)) if rev == seen => {
                tx.execute(
                    "UPDATE message_parts SET data_json = ?3, updated_at = ?4,
                         rev = rev + 1, server_rev = rev + 1
                     WHERE owner = ?1 AND id = ?2",
                    params![owner, part.id, part.data_json, part.updated_at_ms],
                )?;
            }
            _ => return Ok(PutSynced::Changed),
        }
        tx.commit()?;
        Ok(PutSynced::Done)
    }

    /// Like [`Storage::put_server_message`], for a read mark of the scope's
    /// owner, which is never lowered: against a lower `read_until` of the
    /// server the one here is kept and becomes a local change, later than
    /// the server's, so that it goes up again.
    pub fn put_server_chat_state(
        &mut self,
        state: &SyncChatState,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let current: Option<(i64, i64)> = tx
            .query_row(
                "SELECT rev, read_until FROM chat_states WHERE id = ?1 AND owner = ?2",
                params![state.id, owner],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let values = params![
            state.id,
            owner,
            state.chat,
            state.read_until_ms,
            state.updated_at_ms
        ];
        match (current, seen) {
            (None, None) => {
                tx.execute(
                    "INSERT INTO chat_states (id, owner, chat, read_until, updated_at, rev,
                         server_rev)
                     VALUES (?1, ?2, ?3, ?4, ?5, 1, 1)",
                    values,
                )?;
            }
            (Some((rev, read_until)), Some(seen))
                if rev == seen && state.read_until_ms < read_until =>
            {
                tx.execute(
                    "UPDATE chat_states SET chat = ?3, updated_at = MAX(updated_at, ?5) + 1,
                         rev = rev + 1, server_rev = rev
                     WHERE id = ?1 AND owner = ?2",
                    values,
                )?;
            }
            (Some((rev, _)), Some(seen)) if rev == seen => {
                tx.execute(
                    "UPDATE chat_states SET chat = ?3, read_until = ?4,
                         updated_at = ?5, rev = rev + 1, server_rev = rev + 1
                     WHERE id = ?1 AND owner = ?2",
                    values,
                )?;
            }
            _ => return Ok(PutSynced::Changed),
        }
        tx.commit()?;
        Ok(PutSynced::Done)
    }

    /// The server refused a read mark of the scope's owner at `rev` as
    /// ahead of its clock: its time becomes `now_ms`, and it stays a change
    /// at the same `rev`, sent again with the next round. Nothing happens if
    /// its `rev` is no longer `rev` or there is none.
    /// [`StorageError::NoOwner`] without an account.
    pub fn restamp_chat_state(
        &mut self,
        id: Uuid,
        rev: i64,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let owner = self.scope.sync_owner()?;
        self.conn.execute(
            "UPDATE chat_states SET updated_at = ?4 WHERE id = ?1 AND owner = ?2 AND rev = ?3",
            params![id, owner, rev, now_ms],
        )?;
        Ok(())
    }

    /// A live message the scope's owner sent is about to go into a request to
    /// the server. From here on the server may have it although no answer
    /// says so: deleted now, it keeps what its recipient is owed (see
    /// `message_files`). Returns whether there is such a message; if not (it
    /// was deleted meanwhile), it must not be sent as a live one.
    pub fn note_message_offered(&mut self, id: Uuid) -> Result<bool, StorageError> {
        let owner = self.scope.sync_owner()?;
        let noted = self.conn.execute(
            "UPDATE messages SET offered = 1
             WHERE owner = ?1 AND id = ?2 AND sender = ?1 AND deleted_at IS NULL",
            params![owner, id],
        )?;
        Ok(noted > 0)
    }

    /// Drops what is kept of messages deleted here while they were offered to
    /// the server, where it turned out not to have them. Only after a complete
    /// pull and before anything is offered again: a message the server has
    /// came with that pull, and [`Storage::note_message_at_server`] raised
    /// its `server_rev` above 0. Returns whether a file row went.
    pub fn settle_offers(&mut self) -> Result<bool, StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        tx.execute(
            "UPDATE messages SET offered = 0
             WHERE owner = ?1 AND sender = ?1 AND deleted_at IS NOT NULL
             AND offered <> 0 AND server_rev = 0",
            [owner],
        )?;
        let dropped = drop_attachments(&tx, owner)?;
        tx.commit()?;
        Ok(dropped)
    }

    /// Remembers that the server refused the scope's owner's copy of a
    /// message at `rev`, and why; it is not sent again until its `rev` rises.
    /// It no longer counts as offered: deleted meanwhile, it loses its parts
    /// and files, unless the server had accepted it before.
    /// [`StorageError::NotFound`] if there is no such message.
    pub fn set_message_problem(
        &mut self,
        id: Uuid,
        rev: i64,
        reason: &str,
    ) -> Result<(), StorageError> {
        self.refuse(
            "UPDATE messages SET problem = ?3, problem_rev = ?4, offered = 0
             WHERE owner = ?1 AND id = ?2",
            id,
            rev,
            reason,
        )
    }

    /// Like [`Storage::set_message_problem`], for a part of a message; one
    /// of a deleted message goes, as it can no longer be sent.
    pub fn set_message_part_problem(
        &mut self,
        id: Uuid,
        rev: i64,
        reason: &str,
    ) -> Result<(), StorageError> {
        self.refuse(
            "UPDATE message_parts SET problem = ?3, problem_rev = ?4
             WHERE owner = ?1 AND id = ?2",
            id,
            rev,
            reason,
        )
    }

    /// Runs `sql`, which writes a problem, and drops what nobody is owed any
    /// more because of it.
    fn refuse(&mut self, sql: &str, id: Uuid, rev: i64, reason: &str) -> Result<(), StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        if tx.execute(sql, params![owner, id, reason, rev])? == 0 {
            return Err(StorageError::NotFound(id));
        }
        drop_attachments(&tx, owner)?;
        tx.commit()?;
        Ok(())
    }
}
