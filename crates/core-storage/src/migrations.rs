//! Schema migrations, tracked in SQLite's `user_version`.
//!
//! Each entry migrates from version `index` to `index + 1` and runs in its own
//! transaction. Released entries must never be changed, only appended to.

use rusqlite::Connection;

use crate::StorageError;

pub(crate) const MIGRATIONS: &[&str] = &[
    // 1: tracks, segments, points, settings
    "
    CREATE TABLE tracks (
        id          BLOB PRIMARY KEY NOT NULL,
        name        TEXT,
        activity    TEXT NOT NULL,
        state       TEXT NOT NULL,
        ended_at    INTEGER,
        stats_json  TEXT,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL,
        deleted_at  INTEGER,
        rev         INTEGER NOT NULL DEFAULT 1,
        synced_rev  INTEGER NOT NULL DEFAULT 0
    ) STRICT;

    CREATE TABLE track_segments (
        id          BLOB PRIMARY KEY NOT NULL,
        track_id    BLOB NOT NULL REFERENCES tracks (id),
        seq         INTEGER NOT NULL,
        created_at  INTEGER NOT NULL,
        UNIQUE (track_id, seq)
    ) STRICT;

    -- Points are immutable and belong to exactly one segment; they carry no
    -- sync metadata of their own (a track is synchronised as a whole).
    CREATE TABLE track_points (
        segment_id    BLOB NOT NULL REFERENCES track_segments (id),
        seq           INTEGER NOT NULL,
        time_ms       INTEGER,
        lat           REAL NOT NULL,
        lon           REAL NOT NULL,
        ele           REAL,
        h_accuracy_m  REAL,
        speed_mps     REAL,
        PRIMARY KEY (segment_id, seq)
    ) STRICT, WITHOUT ROWID;

    CREATE TABLE settings (
        key         TEXT PRIMARY KEY NOT NULL,
        value       TEXT NOT NULL,
        updated_at  INTEGER NOT NULL
    ) STRICT, WITHOUT ROWID;
    ",
    // 2: planned routes
    "
    CREATE TABLE routes (
        id          BLOB PRIMARY KEY NOT NULL,
        name        TEXT NOT NULL,
        profile     TEXT NOT NULL,
        distance_m  REAL NOT NULL,
        ascent_m    REAL,
        -- The complete plan (waypoints, line, elevation profile, times) as JSON.
        plan_json   TEXT NOT NULL,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL,
        deleted_at  INTEGER,
        rev         INTEGER NOT NULL DEFAULT 1,
        synced_rev  INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    ",
    // 3: where a route taken over from the desktop came from
    "ALTER TABLE routes ADD COLUMN source_rev INTEGER;",
    // 4: each section of a track has its own activity and a reason it began
    // (NULL for sections recorded before: the activity of the track, `start`)
    "
    ALTER TABLE track_segments ADD COLUMN activity TEXT;
    ALTER TABLE track_segments ADD COLUMN reason TEXT;
    ",
    // 5: photos and notes of a track; the files live in the app's data folder
    "
    CREATE TABLE track_media (
        id          BLOB PRIMARY KEY NOT NULL,
        track_id    BLOB NOT NULL REFERENCES tracks (id),
        -- NULL: the whole track
        segment_id  BLOB REFERENCES track_segments (id),
        kind        TEXT NOT NULL,
        source      TEXT NOT NULL,
        time_ms     INTEGER,
        lat         REAL,
        lon         REAL,
        -- relative to the app's data folder
        file        TEXT,
        text        TEXT,
        transcribed INTEGER NOT NULL DEFAULT 0,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL,
        deleted_at  INTEGER,
        rev         INTEGER NOT NULL DEFAULT 1,
        synced_rev  INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE INDEX track_media_track ON track_media (track_id);
    ",
    // 6: the file name a medium had before it was imported (NULL if unknown)
    "ALTER TABLE track_media ADD COLUMN original_name TEXT;",
    // 7: sending tours from Trail to Base. Uploads carry no foreign key to their
    // device, so that a question outlives a device that was removed meanwhile.
    // `IF NOT EXISTS` lets tests that wind the version back run it again.
    "
    CREATE TABLE IF NOT EXISTS transfer_devices (
        id              BLOB PRIMARY KEY NOT NULL,
        installation_id BLOB NOT NULL,
        name            TEXT NOT NULL,
        key             BLOB NOT NULL,
        paired_at       INTEGER NOT NULL,
        last_sent_at    INTEGER
    ) STRICT;

    CREATE TABLE IF NOT EXISTS transfer_uploads (
        id          BLOB PRIMARY KEY NOT NULL,
        device_id   BLOB NOT NULL,
        device_name TEXT NOT NULL,
        kind        TEXT NOT NULL,
        item_id     BLOB NOT NULL,
        size        INTEGER NOT NULL,
        sha256      BLOB NOT NULL,
        received    INTEGER NOT NULL,
        state_json  TEXT NOT NULL,
        answer      TEXT,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE IF NOT EXISTS transfer_declined (
        tour_id     BLOB PRIMARY KEY NOT NULL,
        marks_json  TEXT NOT NULL
    ) STRICT;

    CREATE TABLE IF NOT EXISTS transfer_base (
        one         INTEGER PRIMARY KEY NOT NULL CHECK (one = 1),
        base_id     BLOB NOT NULL,
        device_id   BLOB NOT NULL,
        key         BLOB NOT NULL,
        address     TEXT NOT NULL,
        paired_at   INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE IF NOT EXISTS transfer_sent (
        base_id      BLOB NOT NULL,
        tour_id      BLOB NOT NULL,
        status       TEXT NOT NULL,
        missing      INTEGER NOT NULL,
        done_json    TEXT,
        pending_json TEXT,
        upload_json  TEXT,
        updated_at   INTEGER NOT NULL,
        PRIMARY KEY (base_id, tour_id)
    ) STRICT;
    ",
];

pub(crate) fn schema_version(conn: &Connection) -> Result<u32, StorageError> {
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

pub(crate) fn migrate(conn: &mut Connection) -> Result<(), StorageError> {
    let supported = MIGRATIONS.len() as u32;
    let found = schema_version(conn)?;
    if found > supported {
        return Err(StorageError::SchemaTooNew { found, supported });
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as u32 + 1)?;
        tx.commit()?;
    }
    Ok(())
}
