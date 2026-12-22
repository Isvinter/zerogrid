//! The server's one database `<data>/zerogrid.sqlite`, migrated step by step.
//!
//! Each entry of `MIGRATIONS` migrates from version `index` to `index + 1`,
//! tracked in SQLite's `user_version`, each in its own transaction. Released
//! entries must never be changed, only appended to.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior};

pub(crate) const MIGRATIONS: &[&str] = &[
    // 1: users, invites, device codes and devices (milestone 1)
    "
CREATE TABLE users (
    id BLOB PRIMARY KEY,
    login TEXT NOT NULL UNIQUE,
    display TEXT NOT NULL,
    password_hash TEXT,
    disabled INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
) STRICT;
CREATE TABLE invites (
    code_hash BLOB PRIMARY KEY,
    user_id BLOB NOT NULL REFERENCES users(id),
    created_at INTEGER NOT NULL,
    used_at INTEGER
) STRICT;
CREATE TABLE device_codes (
    code_hash BLOB PRIMARY KEY,
    user_id BLOB NOT NULL REFERENCES users(id),
    created_at INTEGER NOT NULL,
    used_at INTEGER
) STRICT;
CREATE TABLE devices (
    id BLOB PRIMARY KEY,
    user_id BLOB NOT NULL REFERENCES users(id),
    name TEXT NOT NULL,
    app TEXT NOT NULL,
    token_hash BLOB NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    last_seen INTEGER NOT NULL
) STRICT;
CREATE INDEX devices_by_user ON devices(user_id);
",
    // 2: synced items and their files. `data` is the JSON text of the content
    // (`null` once deleted), `files` the JSON array of role, sha256 and size.
    // `sync_seq` holds the last number given out per user. `item_files` says
    // which item needs which file. `files` are the complete files of a user:
    // `unneeded_since` is set while no living item needs the file. `incoming`
    // are uploads that have begun.
    "
CREATE TABLE items (
    user_id BLOB NOT NULL REFERENCES users(id),
    id BLOB NOT NULL,
    kind TEXT NOT NULL,
    parent BLOB,
    updated_at INTEGER NOT NULL,
    deleted INTEGER NOT NULL,
    format INTEGER NOT NULL,
    data TEXT NOT NULL,
    files TEXT NOT NULL,
    seq INTEGER NOT NULL,
    PRIMARY KEY (user_id, id)
) STRICT;
CREATE UNIQUE INDEX items_by_seq ON items(user_id, seq);
CREATE INDEX items_by_parent ON items(user_id, parent);
CREATE TABLE sync_seq (
    user_id BLOB PRIMARY KEY REFERENCES users(id),
    last INTEGER NOT NULL
) STRICT;
CREATE TABLE item_files (
    user_id BLOB NOT NULL,
    item_id BLOB NOT NULL,
    sha256 TEXT NOT NULL,
    PRIMARY KEY (user_id, item_id, sha256),
    FOREIGN KEY (user_id, item_id) REFERENCES items(user_id, id)
) STRICT;
CREATE INDEX item_files_by_sha ON item_files(user_id, sha256);
CREATE TABLE files (
    user_id BLOB NOT NULL REFERENCES users(id),
    sha256 TEXT NOT NULL,
    size INTEGER NOT NULL,
    complete_at INTEGER NOT NULL,
    unneeded_since INTEGER,
    PRIMARY KEY (user_id, sha256)
) STRICT;
CREATE TABLE incoming (
    user_id BLOB NOT NULL REFERENCES users(id),
    sha256 TEXT NOT NULL,
    size INTEGER NOT NULL,
    started_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, sha256)
) STRICT;
",
    // 3: conversations between users. `last_at` is the largest `server_at_ms`
    // given to a message of the chat.
    "
CREATE TABLE chats (
    id BLOB PRIMARY KEY,
    created_at INTEGER NOT NULL,
    last_at INTEGER NOT NULL
) STRICT;
CREATE TABLE chat_members (
    chat_id BLOB NOT NULL REFERENCES chats(id),
    user_id BLOB NOT NULL REFERENCES users(id),
    PRIMARY KEY (chat_id, user_id)
) STRICT;
CREATE INDEX chat_members_by_user ON chat_members(user_id);
",
    // 4: attachments of messages. `chat_messages` are the messages with a
    // tour: their parts find the chat also once the sender deleted the
    // message. `deliveries` are the files a sender named in a message to a
    // recipient who does not have them yet.
    "
CREATE TABLE chat_messages (
    id BLOB PRIMARY KEY,
    chat_id BLOB NOT NULL REFERENCES chats(id),
    sender BLOB NOT NULL REFERENCES users(id)
) STRICT;
CREATE TABLE deliveries (
    sender BLOB NOT NULL REFERENCES users(id),
    sha256 TEXT NOT NULL,
    recipient BLOB NOT NULL REFERENCES users(id),
    PRIMARY KEY (sender, sha256, recipient)
) STRICT;
",
    // 5: waking phones through Apple. `push_devices` are the devices that
    // want to be woken, with the hash of the key they fetch a preview with;
    // `wakes` say which random number stands for which message of an account.
    "
CREATE TABLE push_devices (
    device_id BLOB PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE,
    apns_token TEXT NOT NULL,
    sandbox INTEGER NOT NULL,
    preview_hash BLOB NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    UNIQUE (apns_token, sandbox)
) STRICT;
CREATE TABLE wakes (
    id BLOB PRIMARY KEY,
    user_id BLOB NOT NULL REFERENCES users(id),
    item_id BLOB NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX wakes_by_age ON wakes(created_at);
",
    // 6: waking phones for a call. Apple gives a device a token of its own
    // for that.
    "
CREATE TABLE voip_devices (
    device_id BLOB PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE,
    apns_token TEXT NOT NULL,
    sandbox INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (apns_token, sandbox)
) STRICT;
",
];

/// The schema version this program writes.
const SUPPORTED: i64 = MIGRATIONS.len() as i64;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("database schema {found} is newer than this program knows ({supported})")]
    TooNew { found: i64, supported: i64 },
}

/// One connection, shared by accounts and items.
pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    /// Creates `<data>` and the database, and migrates it to the newest schema.
    pub fn open(data: &Path) -> Result<Arc<Db>, DbError> {
        std::fs::create_dir_all(data)?;
        let mut conn = Connection::open(data.join("zerogrid.sqlite"))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut conn)?;
        Ok(Arc::new(Db {
            conn: Mutex::new(conn),
        }))
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Reads the version inside each step's write transaction, so two programs
/// opening the same database at once never run a step twice.
fn migrate(conn: &mut Connection) -> Result<(), DbError> {
    for (index, sql) in MIGRATIONS.iter().enumerate() {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let found: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if found > SUPPORTED {
            return Err(DbError::TooNew {
                found,
                supported: SUPPORTED,
            });
        }
        let from = index as i64;
        if found == from {
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", from + 1)?;
        }
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row of `table`, as text, in a fixed order.
    fn rows(conn: &Connection, table: &str) -> Vec<String> {
        let mut statement = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1"))
            .unwrap();
        let columns = statement.column_count();
        statement
            .query_map([], |r| {
                let mut cells = Vec::new();
                for i in 0..columns {
                    let value: rusqlite::types::Value = r.get(i)?;
                    cells.push(format!("{value:?}"));
                }
                Ok(cells.join(","))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    const OLD_TABLES: [&str; 4] = ["users", "invites", "device_codes", "devices"];
    const NEW_TABLES: [&str; 12] = [
        "items",
        "sync_seq",
        "item_files",
        "files",
        "incoming",
        "chats",
        "chat_members",
        "chat_messages",
        "deliveries",
        "push_devices",
        "wakes",
        "voip_devices",
    ];

    #[test]
    fn milestone_1_database_survives() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let before: Vec<Vec<String>> = {
            let conn = Connection::open(data.join("zerogrid.sqlite")).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute_batch(
                "INSERT INTO users (id, login, display, password_hash, created_at)
                     VALUES (x'01', 'alex', 'Alex', '$argon2id$x', 5);
                 INSERT INTO invites (code_hash, user_id, created_at, used_at)
                     VALUES (x'02', x'01', 5, 6);
                 INSERT INTO device_codes (code_hash, user_id, created_at)
                     VALUES (x'03', x'01', 7);
                 INSERT INTO devices (id, user_id, name, app, token_hash, created_at, last_seen)
                     VALUES (x'04', x'01', 'Laptop', 'base', x'05', 6, 8);",
            )
            .unwrap();
            OLD_TABLES.iter().map(|t| rows(&conn, t)).collect()
        };
        for table in &before {
            assert_eq!(table.len(), 1);
        }

        let db = Db::open(&data).unwrap();
        let conn = db.lock();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 6);
        let after: Vec<Vec<String>> = OLD_TABLES.iter().map(|t| rows(&conn, t)).collect();
        assert_eq!(after, before);
        for table in NEW_TABLES {
            assert!(rows(&conn, table).is_empty(), "{table}");
        }
    }

    #[test]
    fn a_database_from_before_calls_survives() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let tables: Vec<&str> = OLD_TABLES
            .into_iter()
            .chain(NEW_TABLES)
            .filter(|table| *table != "voip_devices")
            .collect();
        let before: Vec<Vec<String>> = {
            let conn = Connection::open(data.join("zerogrid.sqlite")).unwrap();
            for sql in &MIGRATIONS[..5] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 5).unwrap();
            conn.execute_batch(
                "INSERT INTO users VALUES (x'01', 'alex', 'Alex', '$argon2id$x', 0, 5);
                 INSERT INTO invites VALUES (x'02', x'01', 5, 6);
                 INSERT INTO device_codes VALUES (x'03', x'01', 7, NULL);
                 INSERT INTO devices VALUES (x'04', x'01', 'iPhone', 'trail', x'05', 6, 8);
                 INSERT INTO items VALUES (x'01', x'06', 'tour', NULL, 9, 0, 1, '{}', '[]', 1);
                 INSERT INTO sync_seq VALUES (x'01', 1);
                 INSERT INTO item_files VALUES (x'01', x'06', 'aa');
                 INSERT INTO files VALUES (x'01', 'aa', 3, 9, NULL);
                 INSERT INTO incoming VALUES (x'01', 'bb', 4, 9);
                 INSERT INTO chats VALUES (x'07', 9, 10);
                 INSERT INTO chat_members VALUES (x'07', x'01');
                 INSERT INTO chat_messages VALUES (x'08', x'07', x'01');
                 INSERT INTO deliveries VALUES (x'01', 'aa', x'01');
                 INSERT INTO push_devices VALUES (x'04', 'cc', 1, x'09', 11);
                 INSERT INTO wakes VALUES (x'0a', x'01', x'06', 12);",
            )
            .unwrap();
            tables.iter().map(|t| rows(&conn, t)).collect()
        };
        for (name, table) in tables.iter().zip(&before) {
            assert_eq!(table.len(), 1, "{name}");
        }

        let db = Db::open(&data).unwrap();
        let conn = db.lock();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 6);
        let after: Vec<Vec<String>> = tables.iter().map(|t| rows(&conn, t)).collect();
        assert_eq!(after, before);
        assert!(rows(&conn, "voip_devices").is_empty());
    }

    #[test]
    fn newer_database_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        drop(Db::open(&data).unwrap());
        {
            let conn = Connection::open(data.join("zerogrid.sqlite")).unwrap();
            conn.pragma_update(None, "user_version", 7).unwrap();
        }
        match Db::open(&data) {
            Err(DbError::TooNew {
                found: 7,
                supported: 6,
            }) => {}
            Err(other) => panic!("wrong error: {other}"),
            Ok(_) => panic!("opened a newer database"),
        }
    }
}
