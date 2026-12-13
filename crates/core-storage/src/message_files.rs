//! The files of messages and of their parts: what the server names for them,
//! whether their bytes are here and whether they are at the server.
//!
//! Like messages, the rows are per account: two accounts on this device hold
//! the same message, each with its own rows, so `sync_files` (keyed by the
//! id alone) is never used for them. This module only stores what it is told
//! about files; it never touches one. Whether a file on the disk is still
//! needed by any account says [`Storage::message_file_named`].
//!
//! A deleted message takes its parts and file rows with it. Only the sender
//! of one the server accepted, or may have accepted (`offered`, see
//! [`Storage::note_message_offered`]), keeps what is still to be sent, as the
//! recipient is owed it, until [`Storage::release_sent`] finds it sent or
//! [`Storage::settle_offers`] finds that the server never had the message.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use crate::scope::Scope;
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// A file of a message or of a part of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageFile {
    /// The message or the part.
    pub item: Uuid,
    pub role: String,
    pub sha256: [u8; 32],
    pub size: u64,
    pub held: bool,
    pub at_server: bool,
    /// 0 no, 1 when the network allows, 2 also over mobile data.
    pub wanted: u8,
    pub failed: bool,
    /// Follows the rules for large files over mobile data.
    pub large: bool,
}

const COLUMNS: &str = "item, role, sha256, size, held, at_server, wanted, failed, large";

type RawFile = (Uuid, String, Vec<u8>, i64, bool, bool, i64, bool, bool);

fn read_file(row: &Row<'_>) -> rusqlite::Result<RawFile> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get(8)?,
    ))
}

fn file_of(raw: RawFile) -> Result<MessageFile, StorageError> {
    let corrupt = |what: &str| StorageError::Corrupt(format!("`{what}` of a file of a message"));
    let (item, role, sha256, size, held, at_server, wanted, failed, large) = raw;
    Ok(MessageFile {
        item,
        role,
        sha256: sha256.try_into().map_err(|_| corrupt("sha256"))?,
        size: u64::try_from(size).map_err(|_| corrupt("size"))?,
        held,
        at_server,
        wanted: u8::try_from(wanted).map_err(|_| corrupt("wanted"))?,
        failed,
        large,
    })
}

/// Stores a file of `owner`, replacing the one of the same item and role.
pub(crate) fn write_file(
    conn: &Connection,
    owner: Uuid,
    file: &MessageFile,
) -> Result<(), StorageError> {
    let size = i64::try_from(file.size)
        .map_err(|_| StorageError::Invalid(format!("file size {}", file.size)))?;
    conn.execute(
        &format!(
            "INSERT OR REPLACE INTO message_files (owner, {COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
        ),
        params![
            owner,
            file.item,
            file.role,
            file.sha256.as_slice(),
            size,
            file.held,
            file.at_server,
            file.wanted,
            file.failed,
            file.large
        ],
    )?;
    Ok(())
}

/// SQL condition of files held here, not at the server, that did not fail,
/// of a message or a part the server has.
const UPLOADS: &str = "held <> 0 AND at_server = 0 AND failed = 0 AND (
    EXISTS (SELECT 1 FROM messages m WHERE m.owner = message_files.owner
        AND m.id = message_files.item AND m.server_rev > 0)
    OR EXISTS (SELECT 1 FROM message_parts p WHERE p.owner = message_files.owner
        AND p.id = message_files.item AND p.server_rev > 0))";

/// SQL condition of files wanted here that the server holds and that did not fail.
const DOWNLOADS: &str = "wanted > 0 AND at_server <> 0 AND held = 0 AND failed = 0";

/// How many files of messages of a scope are still to be handled, see
/// `SyncBacklog`.
pub(crate) struct FileCounts {
    pub(crate) uploads: String,
    pub(crate) downloads: String,
    pub(crate) elsewhere: String,
    pub(crate) failed: String,
}

/// The statements that count the files of messages of the scope.
pub(crate) fn file_counts(scope: Scope) -> FileCounts {
    let count = |condition: &str| {
        format!(
            "SELECT COUNT(*) FROM message_files WHERE {condition} AND {}",
            scope.syncs("owner")
        )
    };
    FileCounts {
        uploads: count(UPLOADS),
        downloads: count(DOWNLOADS),
        elsewhere: count("held = 0 AND at_server = 0"),
        failed: count("failed <> 0"),
    }
}

/// Removes the parts and file rows of the deleted messages of `owner`, but
/// not what the recipient is still owed: of a message `owner` sent and the
/// server accepted or may have accepted, the files here that are not at the server, and the parts
/// not sent yet or with such a file. A part not sent yet keeps its file row
/// wherever the file is, as it goes up naming it. What the server refused and
/// what failed cannot be sent any more and goes too. Returns whether a file
/// row went: its file may be named by nothing any more.
pub(crate) fn drop_attachments(conn: &Connection, owner: Uuid) -> Result<bool, StorageError> {
    let deleted = "SELECT id FROM messages WHERE owner = ?1 AND deleted_at IS NOT NULL";
    let owed = format!("{deleted} AND sender = ?1 AND (server_rev > 0 OR offered <> 0)");
    // The files first: a part stays as long as one of its files does.
    let files = conn.execute(
        &format!(
            "DELETE FROM message_files WHERE owner = ?1
             AND (item IN ({deleted}) OR item IN
                 (SELECT id FROM message_parts WHERE owner = ?1 AND message IN ({deleted})))
             AND NOT (held <> 0 AND at_server = 0 AND failed = 0
                 AND (item IN ({owed}) OR item IN
                     (SELECT id FROM message_parts WHERE owner = ?1 AND message IN ({owed})
                      AND (server_rev > 0 OR problem_rev IS NOT rev))))
             AND item NOT IN
                 (SELECT id FROM message_parts WHERE owner = ?1 AND message IN ({owed})
                  AND rev > server_rev AND problem_rev IS NOT rev)"
        ),
        [owner],
    )?;
    conn.execute(
        &format!(
            "DELETE FROM message_parts WHERE owner = ?1 AND message IN ({deleted})
             AND NOT (message IN ({owed}) AND (
                 (rev > server_rev AND problem_rev IS NOT rev)
                 OR id IN (SELECT item FROM message_files WHERE owner = ?1)))"
        ),
        [owner],
    )?;
    Ok(files > 0)
}

impl Storage {
    /// The file of `role` of a message or part of the scope's owner.
    pub fn message_file(
        &self,
        item: Uuid,
        role: &str,
    ) -> Result<Option<MessageFile>, StorageError> {
        let files = self.message_files_where("item = ?1 AND role = ?2", params![item, role])?;
        Ok(files.into_iter().next())
    }

    /// Stores a file of a live message of the scope's owner or of a part of
    /// one, replacing the one of the same role; of a deleted one only where
    /// its row is still kept, and one that failed is then no longer kept.
    /// [`StorageError::NotFound`] if there is no such item.
    pub fn put_message_file(&mut self, file: &MessageFile) -> Result<(), StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let known: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM message_files
                     WHERE owner = ?1 AND item = ?2 AND role = ?3)
                 OR EXISTS (SELECT 1 FROM messages
                     WHERE owner = ?1 AND deleted_at IS NULL AND (id = ?2 OR id IN
                         (SELECT message FROM message_parts WHERE owner = ?1 AND id = ?2)))",
            params![owner, file.item, file.role],
            |row| row.get(0),
        )?;
        if !known {
            return Err(StorageError::NotFound(file.item));
        }
        write_file(&tx, owner, file)?;
        if file.failed {
            drop_attachments(&tx, owner)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The files of the scope's owner's messages with this content.
    pub fn message_files_by_sha(
        &self,
        sha256: &[u8; 32],
    ) -> Result<Vec<MessageFile>, StorageError> {
        self.message_files_where("sha256 = ?1", params![sha256.as_slice()])
    }

    /// The files of a message of the scope's owner and of its parts, also
    /// what is still kept of a deleted one.
    pub fn message_files_of(&self, message: Uuid) -> Result<Vec<MessageFile>, StorageError> {
        self.message_files_where(&self.files_of(), params![message])
    }

    /// The contents of all files the messages of the scope's owner and their
    /// parts name.
    pub fn message_file_shas(&self) -> Result<HashSet<[u8; 32]>, StorageError> {
        let files = self.message_files_where("1", [])?;
        Ok(files.into_iter().map(|file| file.sha256).collect())
    }

    /// Files this device holds and the server lacks that did not fail, of
    /// messages and parts the server has; also of those deleted here that are still owed.
    pub fn message_uploads(&self) -> Result<Vec<MessageFile>, StorageError> {
        self.message_files_where(UPLOADS, [])
    }

    /// Files wanted here that the server holds and that did not fail.
    pub fn message_downloads(&self) -> Result<Vec<MessageFile>, StorageError> {
        self.message_files_where(DOWNLOADS, [])
    }

    /// Condition for the files of the message `?1` and of its parts. The
    /// inner query does not look at the outer row, so it runs once and the
    /// files are found by the primary key, not by a look at every one.
    fn files_of(&self) -> String {
        format!(
            "item IN (SELECT ?1 UNION ALL
                 SELECT id FROM message_parts WHERE message = ?1 AND {})",
            self.scope.syncs("owner")
        )
    }

    fn message_files_where(
        &self,
        condition: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<MessageFile>, StorageError> {
        let mut stmt = self.conn.prepare(&self.select_files(condition))?;
        let rows = stmt.query_map(params, read_file)?;
        rows.map(|raw| file_of(raw?)).collect()
    }

    fn select_files(&self, condition: &str) -> String {
        format!(
            "SELECT {COLUMNS} FROM message_files WHERE {condition} AND {}
             ORDER BY item, role",
            self.scope.syncs("owner")
        )
    }

    /// Whether a message or part of any account names a file with this
    /// content, whatever the scope: the accounts share the files on the
    /// disk. For housekeeping only, never for what is shown or sent.
    pub fn message_file_named(&self, sha256: &[u8; 32]) -> Result<bool, StorageError> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM message_files WHERE sha256 = ?1 LIMIT 1",
                params![sha256.as_slice()],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Removes what a deletion of the scope's owner left of messages it sent
    /// (see the module) and what has been sent since, or can no longer be.
    /// Returns whether a file row went.
    pub fn release_sent(&mut self) -> Result<bool, StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let dropped = drop_attachments(&tx, owner)?;
        tx.commit()?;
        Ok(dropped)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_a_message_are_found_without_a_scan() {
        let path = std::env::temp_dir().join(format!("{}.sqlite", Uuid::now_v7()));
        let mut db = Storage::open(&path).unwrap();
        db.set_scope(Scope::Owner(Uuid::from_u128(1)));
        let sql = format!("EXPLAIN QUERY PLAN {}", db.select_files(&db.files_of()));
        let mut stmt = db.conn.prepare(&sql).unwrap();
        let steps = stmt.query_map(params![Uuid::from_u128(2)], |row| row.get("detail"));
        let steps: Vec<String> = steps.unwrap().map(Result::unwrap).collect();
        drop(stmt);
        drop(db);
        let _ = std::fs::remove_file(&path);
        let plan = steps.join("\n");
        let searches = |of: &str| {
            steps
                .iter()
                .any(|s| s.starts_with("SEARCH") && s.contains(of))
        };
        assert!(searches("message_files USING"), "{plan}");
        assert!(searches("message_parts USING"), "{plan}");
        assert!(searches("(owner=? AND item=?)"), "{plan}");
        assert!(searches("(owner=? AND message=?)"), "{plan}");
        assert!(!plan.contains("SCAN message"), "{plan}");
        assert!(!plan.contains("CORRELATED"), "{plan}");
    }
}
