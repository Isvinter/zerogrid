//! Files of messages on their way to the recipients. A row in `deliveries`
//! says that its sender named the file in an accepted message or part to the
//! recipient, who did not have it. Only a complete file of that sender ever
//! pays the debt, so naming a SHA gives nobody access to another's file.
//!
//! A file is put in place, gets its row and loses its debt under one hold of
//! the database lock: `cleanup` never sees a file before its row. After a
//! crash in between, the debt is still there and the next run starts over.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use core_sync::items::FileRef;
use rusqlite::{Connection, params};
use uuid::Uuid;

use crate::files::{Files, FilesError, RESERVE_BYTES, complete_size, remove, sql_size, sync_dirs};
use crate::items::{named_with_size, needed, renumber_naming, update_need};
use crate::library::{file_len, free_bytes, hash_and_sync};

/// One row of `deliveries`.
struct Owed {
    sender: Uuid,
    hex: String,
    recipient: Uuid,
}

/// Puts the file at the first path in place at the second.
type Place<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;

/// Notes the `files` that `sender` owes `recipient` from now on: those the
/// recipient does not have.
pub(crate) fn owe(
    conn: &Connection,
    sender: Uuid,
    recipient: Uuid,
    files: &[FileRef],
) -> rusqlite::Result<()> {
    let mut insert = conn.prepare_cached(
        "INSERT OR IGNORE INTO deliveries (sender, sha256, recipient)
         SELECT ?1, ?2, ?3 WHERE NOT EXISTS (
             SELECT 1 FROM files WHERE user_id = ?3 AND sha256 = ?2
         )",
    )?;
    for file in files {
        insert.execute(params![sender, file.sha256, recipient])?;
    }
    Ok(())
}

/// Removes the debt; `false` if there was none.
fn settle(conn: &Connection, owed: &Owed) -> rusqlite::Result<bool> {
    let removed = conn.execute(
        "DELETE FROM deliveries WHERE sender = ?1 AND sha256 = ?2 AND recipient = ?3",
        params![owed.sender, owed.hex, owed.recipient],
    )?;
    Ok(removed > 0)
}

/// Whether somebody still waits for this file of `sender`.
pub(crate) fn owes(conn: &Connection, sender: Uuid, hex: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM deliveries WHERE sender = ?1 AND sha256 = ?2")?
        .exists(params![sender, hex])
}

/// Removes the debts whose recipient has the file by now, or no living item
/// that names it, whether the sender ever uploaded it or not.
pub(crate) fn settle_unneeded(conn: &Connection) -> rusqlite::Result<()> {
    let all: Vec<Owed> = conn
        .prepare("SELECT sender, sha256, recipient FROM deliveries")?
        .query_map([], |r| {
            Ok(Owed {
                sender: r.get(0)?,
                hex: r.get(1)?,
                recipient: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    for owed in all {
        if complete_size(conn, owed.recipient, &owed.hex)?.is_some()
            || !needed(conn, owed.recipient, &owed.hex)?
        {
            settle(conn, &owed)?;
        }
    }
    Ok(())
}

impl Files {
    /// Gives the recipients the files `sender` owes them and has complete.
    /// Returns the accounts whose items got new numbers. A file that cannot
    /// be delivered is logged and stays owed; the others go on.
    pub fn deliver(&self, sender: Uuid, now_ms: i64) -> Result<BTreeSet<Uuid>, FilesError> {
        self.deliver_by(sender, now_ms, &|from, to| fs::hard_link(from, to))
    }

    /// `deliver` for everyone who owes a file, as after a crash. A sender
    /// whose files fail is logged; the others go on.
    pub fn deliver_all(&self, now_ms: i64) -> Result<BTreeSet<Uuid>, FilesError> {
        let senders: Vec<Uuid> = self
            .db
            .lock()
            .prepare("SELECT DISTINCT sender FROM deliveries")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut touched = BTreeSet::new();
        for sender in senders {
            match self.deliver(sender, now_ms) {
                Ok(recipients) => touched.extend(recipients),
                Err(e) => eprintln!("zerogrid-server: deliveries of one sender failed: {e}"),
            }
        }
        Ok(touched)
    }

    fn deliver_by(
        &self,
        sender: Uuid,
        now_ms: i64,
        link: Place<'_>,
    ) -> Result<BTreeSet<Uuid>, FilesError> {
        let ready: Vec<Owed> = self
            .db
            .lock()
            .prepare_cached(
                "SELECT deliveries.sha256, deliveries.recipient FROM deliveries
                 JOIN files ON files.user_id = deliveries.sender
                     AND files.sha256 = deliveries.sha256
                 WHERE deliveries.sender = ?1",
            )?
            .query_map([sender], |r| {
                Ok(Owed {
                    sender,
                    hex: r.get(0)?,
                    recipient: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut touched = BTreeSet::new();
        for owed in ready {
            let delivered = match self.hand_over(&owed, now_ms, link) {
                // No links on this disk, or no more for this file.
                Err(FilesError::Io(e)) if e.kind() != io::ErrorKind::NotFound => {
                    self.hand_over_copy(&owed, now_ms)
                }
                other => other,
            };
            match delivered {
                Ok(true) => {
                    touched.insert(owed.recipient);
                }
                Ok(false) => {}
                Err(e) => eprintln!("zerogrid-server: delivery of a file failed: {e}"),
            }
        }
        Ok(touched)
    }

    /// Settles one debt, all under the database lock. `true` if the recipient
    /// got the file.
    fn hand_over(&self, owed: &Owed, now_ms: i64, place: Place<'_>) -> Result<bool, FilesError> {
        let Owed {
            sender,
            hex,
            recipient,
        } = owed;
        let mut conn = self.db.lock();
        // Looked up again: the lock was free since the list was made.
        let Some(size) = complete_size(&conn, *sender, hex)? else {
            return Ok(false);
        };
        // Under another size than it has, the recipient could never fetch it.
        if complete_size(&conn, *recipient, hex)?.is_some()
            || !named_with_size(&conn, *recipient, hex, size)?
        {
            settle(&conn, owed)?;
            return Ok(false);
        }
        let target = self.file_path(*recipient, hex);
        let Some(dir) = target.parent() else {
            return Err(io::Error::other("a file without a folder").into());
        };
        let new_dir = !dir.is_dir();
        fs::create_dir_all(dir)?;
        // Without a row it is a leftover of a crash.
        remove(&target)?;

        let tx = conn.transaction()?;
        if !settle(&tx, owed)? {
            return Ok(false);
        }
        place(&self.file_path(*sender, hex), &target)?;
        sync_dirs(dir, new_dir)?;
        tx.execute(
            "INSERT INTO files (user_id, sha256, size, complete_at, unneeded_since)
             VALUES (?1, ?2, ?3, ?4, NULL)",
            params![recipient, hex, sql_size(size), now_ms],
        )?;
        update_need(&tx, *recipient, hex, now_ms)?;
        let renumbered = renumber_naming(&tx, *recipient, hex)?;
        tx.commit()?;
        Ok(renumbered)
    }

    /// `hand_over` with a copy, made and checked without the database lock.
    fn hand_over_copy(&self, owed: &Owed, now_ms: i64) -> Result<bool, FilesError> {
        let from = self.file_path(owed.sender, &owed.hex);
        let copy = self.copy_path(owed.recipient, &owed.hex);
        // Until the copy is in place or gone: `cleanup` takes others for leftovers.
        let _copying = self.copying();
        if free_bytes(&self.data)? < file_len(&from)?.saturating_add(RESERVE_BYTES) {
            return Err(FilesError::NoSpace);
        }
        if let Some(dir) = copy.parent() {
            fs::create_dir_all(dir)?;
        }
        let checked = fs::copy(&from, &copy).and_then(|_| hash_and_sync(&copy));
        let delivered = match checked {
            Ok(hex) if hex == owed.hex => {
                self.hand_over(owed, now_ms, &|_, to| fs::rename(&copy, to))
            }
            Ok(_) => Err(FilesError::Checksum),
            Err(e) => Err(e.into()),
        };
        // Already gone if it is in place; what cannot be removed `cleanup` tries again.
        let _ = remove(&copy);
        delivered
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;
    use crate::db::Db;

    const SENDER: Uuid = Uuid::from_u128(1);
    const RECIPIENT: Uuid = Uuid::from_u128(2);

    fn no_links(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// A sender with the complete file `content`, owed to a recipient whose
    /// item names it. Returns the SHA of `named`, the name it is kept under.
    fn owing(data: &Path, named: &[u8], content: &[u8]) -> (Files, String) {
        let db = Db::open(data).unwrap();
        let files = Files::new(db.clone(), data);
        let plain = data.join("plain");
        fs::write(&plain, named).unwrap();
        let hex = hash_and_sync(&plain).unwrap();
        let conn = db.lock();
        for (user, login) in [(SENDER, "a"), (RECIPIENT, "b")] {
            conn.execute(
                "INSERT INTO users (id, login, display, created_at) VALUES (?1, ?2, ?2, 0)",
                params![user, login],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO items (user_id, id, kind, updated_at, deleted, format, data, files, seq)
             VALUES (?1, ?1, 'message', 0, 0, 2, 'null',
                 json_array(json_object('role', 'file', 'sha256', ?2, 'size', ?3)), 1)",
            params![RECIPIENT, hex, sql_size(content.len() as u64)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO item_files (user_id, item_id, sha256) VALUES (?1, ?1, ?2)",
            params![RECIPIENT, hex],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO files (user_id, sha256, size, complete_at) VALUES (?1, ?2, ?3, 0)",
            params![SENDER, hex, sql_size(content.len() as u64)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO deliveries (sender, sha256, recipient) VALUES (?1, ?2, ?3)",
            params![SENDER, hex, RECIPIENT],
        )
        .unwrap();
        drop(conn);
        let path = files.file_path(SENDER, &hex);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        (files, hex)
    }

    #[test]
    fn copies_where_linking_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (files, hex) = owing(dir.path(), b"picture", b"picture");

        let touched = files.deliver_by(SENDER, 5, &no_links).unwrap();

        assert_eq!(touched, [RECIPIENT].into());
        let target = files.file_path(RECIPIENT, &hex);
        assert_eq!(fs::read(&target).unwrap(), b"picture");
        let inode = |path: &Path| fs::metadata(path).unwrap().ino();
        assert_ne!(inode(&target), inode(&files.file_path(SENDER, &hex)));
        assert!(!files.copy_path(RECIPIENT, &hex).exists());
        files.cleanup(5).unwrap();
        assert!(target.is_file());
        assert!(files.deliver(SENDER, 6).unwrap().is_empty());
    }

    #[test]
    fn a_damaged_copy_is_not_delivered() {
        let dir = tempfile::tempdir().unwrap();
        let (files, hex) = owing(dir.path(), b"picture", b"damaged");

        let touched = files.deliver_by(SENDER, 5, &no_links).unwrap();

        assert!(touched.is_empty());
        assert!(!files.file_path(RECIPIENT, &hex).exists());
        assert!(!files.copy_path(RECIPIENT, &hex).exists());
        let owed: i64 = files
            .db
            .lock()
            .query_row("SELECT COUNT(*) FROM deliveries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(owed, 1);
    }

    #[test]
    fn one_failing_sender_does_not_hold_up_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let (files, hex) = owing(dir.path(), b"picture", b"picture");
        // Names that cannot be read, of a sender before and one after the good one.
        let conn = files.db.lock();
        for broken in [Uuid::from_u128(0), Uuid::from_u128(3)] {
            conn.execute(
                "INSERT INTO users (id, login, display, created_at)
                 VALUES (?1, hex(?1), 'c', 0)",
                [broken],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO files (user_id, sha256, size, complete_at)
                 VALUES (?1, CAST(x'ff' AS TEXT), 1, 0)",
                [broken],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO deliveries (sender, sha256, recipient)
                 VALUES (?1, CAST(x'ff' AS TEXT), ?2)",
                params![broken, RECIPIENT],
            )
            .unwrap();
        }
        drop(conn);

        assert_eq!(files.deliver_all(5).unwrap(), [RECIPIENT].into());

        assert!(files.file_path(RECIPIENT, &hex).is_file());
    }

    #[test]
    fn cleanup_goes_on_after_a_debt_that_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let (files, hex) = owing(dir.path(), b"picture", b"picture");
        let conn = files.db.lock();
        conn.execute("UPDATE files SET unneeded_since = 0", [])
            .unwrap();
        conn.execute(
            "INSERT INTO deliveries (sender, sha256, recipient)
             VALUES (?1, CAST(x'ff' AS TEXT), ?1)",
            [RECIPIENT],
        )
        .unwrap();
        // Nobody waits for this one.
        let unused = "0".repeat(64);
        conn.execute(
            "INSERT INTO files (user_id, sha256, size, complete_at, unneeded_since)
             VALUES (?1, ?2, 1, 0, 0)",
            params![SENDER, unused],
        )
        .unwrap();
        drop(conn);

        files.cleanup(crate::files::KEEP_UNUSED_MS).unwrap();

        let conn = files.db.lock();
        assert!(complete_size(&conn, SENDER, &unused).unwrap().is_none());
        // Still owed.
        assert!(complete_size(&conn, SENDER, &hex).unwrap().is_some());
    }

    #[test]
    fn cleanup_removes_the_copy_of_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let (files, hex) = owing(dir.path(), b"picture", b"picture");
        let copy = files.copy_path(RECIPIENT, &hex);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::write(&copy, b"pic").unwrap();

        files.cleanup(5).unwrap();

        assert!(!copy.exists());
    }
}
