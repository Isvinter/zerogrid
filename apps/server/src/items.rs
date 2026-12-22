//! The items a user synchronises. The server understands only the envelope of
//! `core_sync::items`; `data` is JSON it keeps as it is, except for messages
//! and their parts (`chats`).

use std::collections::BTreeSet;
use std::sync::Arc;

use core_sync::items::{
    Changes, FileRef, Item, KIND_MESSAGE, KIND_MESSAGE_PART, PushOutcome, ServerItem, reason,
    same_content, sha_from_hex,
};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::access::{Access, allowed};
use crate::accounts::Caller;
use crate::chats::{self, CallLine};
use crate::db::Db;
use crate::files::complete_size;

/// Items in a page of `changes` without a limit, and at most.
pub const PAGE_DEFAULT: usize = 200;
pub const PAGE_MAX: usize = 500;
/// Items in one `push`.
pub const PUSH_MAX: usize = 100;
/// Bytes of the JSON text of an item's `data`.
pub const DATA_MAX: usize = 256 << 10;
/// How far a device's clock may be ahead of the server's.
pub const CLOCK_AHEAD_MS: i64 = 24 * 3600 * 1000;

const FILES_MAX: usize = 8;
const KIND_MAX: usize = 32;
const ROLE_MAX: usize = 16;

const COLUMNS: &str = "id, kind, parent, updated_at, deleted, format, data, files, seq";

#[derive(Debug, thiserror::Error)]
pub enum ItemsError {
    #[error("forbidden")]
    Forbidden,
    #[error("too many items in one push")]
    TooMany,
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
}

/// A file as kept in `items.files`; `present` comes from the table `files`.
#[derive(Serialize, Deserialize)]
struct StoredFile {
    role: String,
    sha256: String,
    size: u64,
}

/// What a push did.
#[derive(Debug, Clone, PartialEq)]
pub struct Pushed {
    /// One per item, in the order sent.
    pub outcomes: Vec<PushOutcome>,
    /// The users that got a new entry, the caller included.
    pub touched: BTreeSet<Uuid>,
    /// Recipient and id of each message that is new in the account of
    /// another user: the ones to wake.
    pub messages: Vec<(Uuid, Uuid)>,
}

/// The items of all users in the server's database.
pub struct Items {
    db: Arc<Db>,
}

/// 1 to `max` of `a-z` and `_`.
fn is_name(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Rule 1 without the stored item: the envelope as sent is well-formed.
fn well_formed(item: &Item) -> bool {
    is_name(&item.kind, KIND_MAX)
        && item.files.len() <= FILES_MAX
        && item
            .files
            .iter()
            .all(|f| is_name(&f.role, ROLE_MAX) && sha_from_hex(&f.sha256).is_some())
        && item.data.to_string().len() <= DATA_MAX
}

/// The item as it is kept: a deleted one has no content and no files.
pub(crate) fn kept(item: &Item) -> Item {
    let mut item = item.clone();
    if item.deleted {
        item.data = serde_json::Value::Null;
        item.files.clear();
    }
    for file in &mut item.files {
        file.present = false;
    }
    item
}

fn read_row(r: &Row<'_>) -> rusqlite::Result<ServerItem> {
    let data: String = r.get(6)?;
    let data = serde_json::from_str(&data)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(6, Type::Text, Box::new(e)))?;
    let files: String = r.get(7)?;
    let files: Vec<StoredFile> = serde_json::from_str(&files)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(7, Type::Text, Box::new(e)))?;
    Ok(ServerItem {
        item: Item {
            id: r.get(0)?,
            kind: r.get(1)?,
            parent: r.get(2)?,
            updated_at_ms: r.get(3)?,
            deleted: r.get::<_, i64>(4)? != 0,
            format: r.get(5)?,
            data,
            files: files
                .into_iter()
                .map(|f| FileRef {
                    role: f.role,
                    sha256: f.sha256,
                    size: f.size,
                    present: false,
                })
                .collect(),
        },
        seq: r.get(8)?,
    })
}

/// Sets `present` of each file of `item` from the table `files`. One that a
/// message or part names with another size than it has is never present:
/// nobody could fetch it as it is named.
pub(crate) fn mark_present(conn: &Connection, user: Uuid, item: &mut Item) -> rusqlite::Result<()> {
    let from_others = matches!(item.kind.as_str(), KIND_MESSAGE | KIND_MESSAGE_PART);
    for file in &mut item.files {
        file.present = complete_size(conn, user, &file.sha256)?
            .is_some_and(|size| !from_others || size == file.size);
    }
    Ok(())
}

/// The stored item `id` of `user`, its files marked.
pub(crate) fn stored(
    conn: &Connection,
    user: Uuid,
    id: Uuid,
) -> rusqlite::Result<Option<ServerItem>> {
    let found = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM items WHERE user_id = ?1 AND id = ?2"),
            params![user, id],
            read_row,
        )
        .optional()?;
    let Some(mut found) = found else {
        return Ok(None);
    };
    mark_present(conn, user, &mut found.item)?;
    Ok(Some(found))
}

pub(crate) fn exists(conn: &Connection, user: Uuid, id: Uuid) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM items WHERE user_id = ?1 AND id = ?2")?
        .exists(params![user, id])
}

pub(crate) fn next_seq(conn: &Connection, user: Uuid) -> rusqlite::Result<i64> {
    conn.query_row(
        "INSERT INTO sync_seq (user_id, last) VALUES (?1, 1)
         ON CONFLICT (user_id) DO UPDATE SET last = last + 1
         RETURNING last",
        [user],
        |r| r.get(0),
    )
}

/// The SHAs of the files of the children of `parent`.
fn child_files(conn: &Connection, user: Uuid, parent: Uuid) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached(
        "SELECT item_files.sha256 FROM item_files
         JOIN items ON items.user_id = item_files.user_id AND items.id = item_files.item_id
         WHERE item_files.user_id = ?1 AND items.parent = ?2",
    )?
    .query_map(params![user, parent], |r| r.get(0))?
    .collect()
}

/// Gives each of the items `ids` the next number, in this order.
fn renumber(conn: &Connection, user: Uuid, ids: Vec<Uuid>) -> rusqlite::Result<()> {
    for id in ids {
        let seq = next_seq(conn, user)?;
        conn.execute(
            "UPDATE items SET seq = ?3 WHERE user_id = ?1 AND id = ?2",
            params![user, id, seq],
        )?;
    }
    Ok(())
}

/// Gives each child of `parent` the next number, in their order.
fn renumber_children(conn: &Connection, user: Uuid, parent: Uuid) -> rusqlite::Result<()> {
    let children: Vec<Uuid> = conn
        .prepare_cached("SELECT id FROM items WHERE user_id = ?1 AND parent = ?2 ORDER BY seq")?
        .query_map(params![user, parent], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    renumber(conn, user, children)
}

/// Gives each item that names the file the next number, in their order, so
/// that the user's devices learn it is here. `false` if no item names it.
pub(crate) fn renumber_naming(
    conn: &Connection,
    user: Uuid,
    sha256: &str,
) -> rusqlite::Result<bool> {
    let naming: Vec<Uuid> = conn
        .prepare_cached(
            "SELECT items.id FROM item_files
             JOIN items ON items.user_id = item_files.user_id AND items.id = item_files.item_id
             WHERE item_files.user_id = ?1 AND item_files.sha256 = ?2
             ORDER BY items.seq",
        )?
        .query_map(params![user, sha256], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let found = !naming.is_empty();
    renumber(conn, user, naming)?;
    Ok(found)
}

/// Writes `item` (already `kept`) with the number `seq`, and which files it needs.
pub(crate) fn store(conn: &Connection, user: Uuid, item: &Item, seq: i64) -> rusqlite::Result<()> {
    let files: Vec<StoredFile> = item
        .files
        .iter()
        .map(|f| StoredFile {
            role: f.role.clone(),
            sha256: f.sha256.clone(),
            size: f.size,
        })
        .collect();
    let files = serde_json::to_string(&files)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    conn.execute(
        "INSERT INTO items (user_id, id, kind, parent, updated_at, deleted, format, data, files, seq)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (user_id, id) DO UPDATE SET
             kind = excluded.kind, parent = excluded.parent, updated_at = excluded.updated_at,
             deleted = excluded.deleted, format = excluded.format, data = excluded.data,
             files = excluded.files, seq = excluded.seq",
        params![
            user,
            item.id,
            item.kind,
            item.parent,
            item.updated_at_ms,
            item.deleted,
            item.format,
            item.data.to_string(),
            files,
            seq
        ],
    )?;
    conn.execute(
        "DELETE FROM item_files WHERE user_id = ?1 AND item_id = ?2",
        params![user, item.id],
    )?;
    let mut insert = conn.prepare_cached(
        "INSERT OR IGNORE INTO item_files (user_id, item_id, sha256) VALUES (?1, ?2, ?3)",
    )?;
    for file in &item.files {
        insert.execute(params![user, item.id, file.sha256])?;
    }
    Ok(())
}

/// Whether the file has a living item: one names it that is not deleted and
/// whose parent, if any, is not deleted.
pub(crate) fn needed(conn: &Connection, user: Uuid, sha256: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT 1 FROM item_files
         JOIN items AS item ON item.user_id = item_files.user_id
             AND item.id = item_files.item_id
         LEFT JOIN items AS parent ON parent.user_id = item.user_id
             AND parent.id = item.parent
         WHERE item_files.user_id = ?1 AND item_files.sha256 = ?2
             AND item.deleted = 0 AND COALESCE(parent.deleted, 0) = 0",
    )?
    .exists(params![user, sha256])
}

/// Whether a living item, as for [`needed`], names the file with its real `size`.
pub(crate) fn named_with_size(
    conn: &Connection,
    user: Uuid,
    sha256: &str,
    size: u64,
) -> rusqlite::Result<bool> {
    let naming: Vec<String> = conn
        .prepare_cached(
            "SELECT item.files FROM item_files
             JOIN items AS item ON item.user_id = item_files.user_id
                 AND item.id = item_files.item_id
             LEFT JOIN items AS parent ON parent.user_id = item.user_id
                 AND parent.id = item.parent
             WHERE item_files.user_id = ?1 AND item_files.sha256 = ?2
                 AND item.deleted = 0 AND COALESCE(parent.deleted, 0) = 0",
        )?
        .query_map(params![user, sha256], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(naming.iter().any(|files| {
        serde_json::from_str::<Vec<StoredFile>>(files)
            .is_ok_and(|files| files.iter().any(|f| f.sha256 == sha256 && f.size == size))
    }))
}

/// Sets `unneeded_since` to `now_ms` when it
/// was empty and no living item is left, clears it otherwise.
pub(crate) fn update_need(
    conn: &Connection,
    user: Uuid,
    sha256: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    let needed = needed(conn, user, sha256)?;
    conn.prepare_cached(
        "UPDATE files
         SET unneeded_since = CASE WHEN ?4 THEN NULL ELSE COALESCE(unneeded_since, ?3) END
         WHERE user_id = ?1 AND sha256 = ?2",
    )?
    .execute(params![user, sha256, now_ms, needed])?;
    Ok(())
}

pub(crate) fn rejected(reason: &str) -> PushOutcome {
    PushOutcome::Rejected {
        reason: reason.into(),
    }
}

/// Rule 1 and the clock: the stored item `id` of `user`, or why `item` is
/// refused.
pub(crate) fn envelope(
    conn: &Connection,
    user: Uuid,
    item: &Item,
    now_ms: i64,
) -> rusqlite::Result<Result<Option<ServerItem>, PushOutcome>> {
    let current = stored(conn, user, item.id)?;
    let other_kind = current.as_ref().is_some_and(|c| c.item.kind != item.kind);
    if !well_formed(item) || other_kind {
        return Ok(Err(rejected(reason::INVALID)));
    }
    if item.updated_at_ms > now_ms.saturating_add(CLOCK_AHEAD_MS) {
        return Ok(Err(rejected(reason::CLOCK_AHEAD)));
    }
    Ok(Ok(current))
}

/// The later change wins over `current`; with the users that got a new entry.
pub(crate) fn later_wins(
    conn: &Connection,
    user: Uuid,
    item: &Item,
    current: Option<ServerItem>,
    now_ms: i64,
) -> rusqlite::Result<(PushOutcome, Vec<Uuid>)> {
    let mut item = kept(item);
    match current {
        Some(current) if item.updated_at_ms < current.item.updated_at_ms => {
            Ok((PushOutcome::Stale { current }, Vec::new()))
        }
        Some(current) if item.updated_at_ms == current.item.updated_at_ms => {
            if same_content(&item, &current.item) {
                let outcome = PushOutcome::Accepted {
                    seq: current.seq,
                    files: current.item.files,
                };
                Ok((outcome, Vec::new()))
            } else {
                Ok((PushOutcome::Stale { current }, Vec::new()))
            }
        }
        old => {
            let seq = next_seq(conn, user)?;
            store(conn, user, &item, seq)?;
            let mut affected: BTreeSet<String> =
                item.files.iter().map(|f| f.sha256.clone()).collect();
            let revived = old.as_ref().is_some_and(|old| old.item.deleted) && !item.deleted;
            if let Some(old) = old {
                affected.extend(old.item.files.into_iter().map(|f| f.sha256));
            }
            if revived {
                // A device that skipped them while the item was deleted, or
                // that thinks their files are here, sees them again.
                renumber_children(conn, user, item.id)?;
            }
            affected.extend(child_files(conn, user, item.id)?);
            for sha256 in &affected {
                update_need(conn, user, sha256, now_ms)?;
            }
            mark_present(conn, user, &mut item)?;
            let outcome = PushOutcome::Accepted {
                seq,
                files: item.files,
            };
            Ok((outcome, vec![user]))
        }
    }
}

/// The rules of the spec for one item, in this order; with the users that
/// got a new entry.
fn push_one(
    conn: &Connection,
    user: Uuid,
    item: &Item,
    now_ms: i64,
) -> rusqlite::Result<(PushOutcome, Vec<Uuid>)> {
    if item.kind == KIND_MESSAGE {
        return chats::push_message(conn, user, item, now_ms);
    }
    if item.kind == KIND_MESSAGE_PART {
        return chats::push_message_part(conn, user, item, now_ms);
    }
    let current = match envelope(conn, user, item, now_ms)? {
        Ok(current) => current,
        Err(refused) => return Ok((refused, Vec::new())),
    };
    if let Some(parent) = item.parent
        && !exists(conn, user, parent)?
    {
        return Ok((rejected(reason::UNKNOWN_PARENT), Vec::new()));
    }
    later_wins(conn, user, item, current, now_ms)
}

impl Items {
    pub fn new(db: Arc<Db>) -> Items {
        Items { db }
    }

    /// The items of the caller with a number above `since`, in order. `limit`
    /// 0 is `PAGE_DEFAULT`; above `PAGE_MAX` it is `PAGE_MAX`.
    pub fn changes(
        &self,
        caller: &Caller,
        since: i64,
        limit: usize,
    ) -> Result<Changes, ItemsError> {
        let user = caller.user.id;
        if !allowed(caller, user, Access::Read) {
            return Err(ItemsError::Forbidden);
        }
        let limit = match limit {
            0 => PAGE_DEFAULT,
            n => n.min(PAGE_MAX),
        };
        let conn = self.db.lock();
        let mut items = conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM items WHERE user_id = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3"
            ))?
            .query_map(
                params![
                    user,
                    since,
                    i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1)
                ],
                read_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let more = items.len() > limit;
        items.truncate(limit);
        for item in &mut items {
            mark_present(&conn, user, &mut item.item)?;
        }
        let next = items.last().map_or(since, |i| i.seq);
        Ok(Changes { items, next, more })
    }

    /// Writes the line of a call in one transaction, see
    /// [`chats::store_call_line`].
    pub fn add_call_line(
        &self,
        line: &CallLine,
        now_ms: i64,
    ) -> Result<Option<Vec<Uuid>>, ItemsError> {
        let mut conn = self.db.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let touched = chats::store_call_line(&tx, line, now_ms)?;
        tx.commit()?;
        Ok(touched)
    }

    /// Takes the caller's changes, one outcome per item in the order sent,
    /// all in one transaction; messages reach the other members in it.
    pub fn push(&self, caller: &Caller, items: &[Item], now_ms: i64) -> Result<Pushed, ItemsError> {
        let user = caller.user.id;
        if !allowed(caller, user, Access::Write) {
            return Err(ItemsError::Forbidden);
        }
        if items.len() > PUSH_MAX {
            return Err(ItemsError::TooMany);
        }
        let mut conn = self.db.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut pushed = Pushed {
            outcomes: Vec::with_capacity(items.len()),
            touched: BTreeSet::new(),
            messages: Vec::new(),
        };
        for item in items {
            let (outcome, touched) = push_one(&tx, user, item, now_ms)?;
            if item.kind == KIND_MESSAGE {
                // A message touches others only when it reaches them new: a
                // deletion or a repeat touches the caller at most.
                let others = touched.iter().filter(|&&other| other != user);
                pushed
                    .messages
                    .extend(others.map(|&recipient| (recipient, item.id)));
            }
            pushed.outcomes.push(outcome);
            pushed.touched.extend(touched);
        }
        tx.commit()?;
        Ok(pushed)
    }
}
