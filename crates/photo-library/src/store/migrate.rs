//! The tables of `photos.sqlite`, and how an older file gets the newer ones.

use rusqlite::{Connection, TransactionBehavior};

use crate::LibraryError;

pub(super) const SCHEMA_VERSION: u32 = 2;

/// `owner` is empty without an account, not NULL: two NULLs are never the same
/// for UNIQUE. Paths are bytes, those of files relative to their folder.
const SCHEMA_1: &str = "
    -- `real_path`: without links, to find folders inside each other.
    -- `read_at`: of the last reading to the end at this path.
    CREATE TABLE folders (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL,
        path BLOB NOT NULL, real_path BLOB NOT NULL,
        state TEXT NOT NULL, read_at INTEGER,
        videos INTEGER NOT NULL DEFAULT 0, raw INTEGER NOT NULL DEFAULT 0,
        links INTEGER NOT NULL DEFAULT 0, unreadable INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE TABLE photos (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL, print BLOB NOT NULL,
        local_ms INTEGER, day_only INTEGER NOT NULL, lat REAL, lon REAL,
        UNIQUE (owner, print)
    ) STRICT;
    -- To see whether any owner still has a content.
    CREATE INDEX photos_by_print ON photos (print);
    -- `missing`: 0 is there, at most one of a path; 1 was not found by a reading of
    -- everything; 2 is not at its path any more, but there was no such reading since:
    -- the content may still turn up at another path. Only 1 is ever tidied.
    CREATE TABLE files (
        folder BLOB NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
        path BLOB NOT NULL, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
        photo BLOB NOT NULL REFERENCES photos (id), missing INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (folder, path, photo)
    ) STRICT;
    CREATE INDEX files_by_photo ON files (photo, missing);
    -- What the last reading to the end could not read. With size and time if it is
    -- no whole picture: then it is not read again until these change.
    CREATE TABLE unreadable (
        folder BLOB NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
        path BLOB NOT NULL, size INTEGER, mtime_ns INTEGER,
        PRIMARY KEY (folder, path)
    ) STRICT;
    CREATE TABLE labels (
        photo BLOB PRIMARY KEY NOT NULL REFERENCES photos (id) ON DELETE CASCADE,
        kind TEXT NOT NULL, people INTEGER NOT NULL, words_json TEXT NOT NULL,
        sentence TEXT NOT NULL, model TEXT NOT NULL, version INTEGER NOT NULL,
        made_at INTEGER NOT NULL
    ) STRICT;
    -- The contents of the photos of tours, which are kept elsewhere.
    CREATE TABLE tour_prints (
        media BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL,
        size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, print BLOB NOT NULL
    ) STRICT;
    CREATE INDEX tour_prints_by_print ON tour_prints (print);
";

/// What schema 2 adds: faces, persons, and what the user said of them. `photo` is
/// the content (`photos.print`) and no row of `photos`: faces the user said
/// something of outlive it, and those of tours have none.
const SCHEMA_2: &str = "
    -- For whom faces are searched.
    CREATE TABLE faces_on (owner BLOB PRIMARY KEY NOT NULL) STRICT;
    -- `folded`: the name as it is compared; empty for the one person without a
    -- name, that of all who do not matter.
    CREATE TABLE persons (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL, name TEXT, folded TEXT NOT NULL,
        UNIQUE (owner, folded)
    ) STRICT;
    -- Place and size are parts of the photo. `taken_ms`: when the photo was taken,
    -- once it has no row in `photos` any more that tells it.
    CREATE TABLE faces (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL, photo BLOB NOT NULL,
        x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, h REAL NOT NULL,
        width_px INTEGER NOT NULL, score REAL NOT NULL, print BLOB NOT NULL, taken_ms INTEGER
    ) STRICT;
    CREATE INDEX faces_by_photo ON faces (owner, photo);
    -- The contents that were searched, and with which version.
    CREATE TABLE face_reads (
        owner BLOB NOT NULL, photo BLOB NOT NULL, version INTEGER NOT NULL,
        PRIMARY KEY (owner, photo)
    ) STRICT, WITHOUT ROWID;
    -- `is_them`: 1 is this person, 0 is not.
    CREATE TABLE verdicts (
        face BLOB NOT NULL REFERENCES faces (id) ON DELETE CASCADE,
        person BLOB NOT NULL REFERENCES persons (id) ON DELETE CASCADE,
        is_them INTEGER NOT NULL,
        PRIMARY KEY (face, person)
    ) STRICT, WITHOUT ROWID;
    CREATE UNIQUE INDEX verdicts_one_person ON verdicts (face) WHERE is_them = 1;
    CREATE INDEX verdicts_by_person ON verdicts (person);
";

/// The first makes a new file one of schema 1, each other one adds the next.
pub(super) const STEPS: [&str; SCHEMA_VERSION as usize] = [SCHEMA_1, SCHEMA_2];

fn refuse_newer(found: u32) -> Result<(), LibraryError> {
    if found > SCHEMA_VERSION {
        return Err(LibraryError::SchemaTooNew {
            found,
            supported: SCHEMA_VERSION,
        });
    }
    Ok(())
}

/// Brings the file to the schema of this app: all of it, or nothing.
pub(super) fn prepare(conn: &mut Connection) -> Result<(), LibraryError> {
    // First of all, as switching to WAL would already change the file.
    let found: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    refuse_newer(found)?;
    if found == 0 {
        let used = "SELECT EXISTS (SELECT 1 FROM sqlite_schema)";
        if conn.query_row(used, [], |row| row.get(0))? {
            return Err(LibraryError::Foreign);
        }
    }
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    // What is deleted is overwritten: names and faces are private.
    conn.pragma_update(None, "secure_delete", true)?;
    if found < SCHEMA_VERSION {
        upgrade(conn)?;
    }
    Ok(())
}

/// Adds what is missing, in one transaction.
pub(super) fn upgrade(conn: &mut Connection) -> Result<(), LibraryError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Asked again, now that nobody else can change it.
    let found: u32 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    refuse_newer(found)?;
    // A new file goes the same way, so that both end up the same.
    for step in STEPS.iter().skip(found as usize) {
        tx.execute_batch(step)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}
