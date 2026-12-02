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
    "
    CREATE TABLE transfer_devices (
        id              BLOB PRIMARY KEY NOT NULL,
        installation_id BLOB NOT NULL,
        name            TEXT NOT NULL,
        key             BLOB NOT NULL,
        paired_at       INTEGER NOT NULL,
        last_sent_at    INTEGER
    ) STRICT;

    CREATE TABLE transfer_uploads (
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

    CREATE TABLE transfer_declined (
        tour_id     BLOB PRIMARY KEY NOT NULL,
        marks_json  TEXT NOT NULL
    ) STRICT;

    CREATE TABLE transfer_base (
        one         INTEGER PRIMARY KEY NOT NULL CHECK (one = 1),
        base_id     BLOB NOT NULL,
        device_id   BLOB NOT NULL,
        key         BLOB NOT NULL,
        address     TEXT NOT NULL,
        paired_at   INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE transfer_sent (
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
    // 8: the flight log. A flight is a track of the activity `flight` plus a row
    // here. Recordings and answered pairs carry no foreign key to a track, so a
    // purged track leaves nothing that blocks it.
    "
    CREATE TABLE flights (
        track_id    BLOB PRIMARY KEY NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
        by_hand     INTEGER NOT NULL,
        confirmed   INTEGER NOT NULL,
        date        TEXT,
        start_ms    INTEGER,
        duration_s  INTEGER,
        pilot       TEXT,
        glider      TEXT,
        launch      TEXT,
        launch_text TEXT,
        takeoff_site TEXT,
        landing_site TEXT,
        active      BLOB,
        data_json   TEXT,
        edited_at   INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE flight_recordings (
        seq         INTEGER PRIMARY KEY AUTOINCREMENT,
        id          BLOB UNIQUE NOT NULL,
        sha256      BLOB NOT NULL,
        track_id    BLOB,
        waiting     INTEGER NOT NULL,
        asked       BLOB,
        deleted     INTEGER NOT NULL,
        file_name   TEXT NOT NULL,
        device      TEXT,
        pilot       TEXT,
        glider      TEXT,
        damaged     INTEGER NOT NULL,
        first_ms    INTEGER NOT NULL,
        last_ms     INTEGER NOT NULL,
        detected_start_ms INTEGER NOT NULL,
        detected_end_ms   INTEGER NOT NULL,
        note        TEXT NOT NULL,
        start_ms    INTEGER,
        end_ms      INTEGER
    ) STRICT;
    CREATE INDEX flight_recordings_track ON flight_recordings (track_id);

    CREATE TABLE flight_apart (
        recording_id BLOB NOT NULL,
        track_id     BLOB NOT NULL,
        PRIMARY KEY (recording_id, track_id)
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

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    /// Every table and index of `sqlite_master` and every row of every table.
    fn snapshot(conn: &Connection) -> Vec<String> {
        let mut out = Vec::new();
        let mut stmt = conn
            .prepare(
                "SELECT type, name, tbl_name, COALESCE(sql, '') FROM sqlite_master
                 WHERE name NOT LIKE 'sqlite_%' ORDER BY name",
            )
            .unwrap();
        let masters: Vec<(String, String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for (kind, name, table, sql) in masters {
            out.push(format!("{kind}|{name}|{table}|{sql}"));
            if kind != "table" {
                continue;
            }
            let mut rows = conn
                .prepare(&format!("SELECT * FROM \"{name}\" ORDER BY 1, 2"))
                .unwrap();
            let columns = rows.column_count();
            let dump: Vec<String> = rows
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
                .unwrap();
            out.extend(dump.into_iter().map(|row| format!("{name}: {row}")));
        }
        out
    }

    #[test]
    fn migration_8_only_adds() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().take(7).enumerate() {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1)
                .unwrap();
        }
        conn.execute_batch(
            "INSERT INTO tracks (id, name, activity, state, created_at, updated_at)
                 VALUES (x'01', 'Ride', 'bike', 'finished', 5, 6);
             INSERT INTO track_segments (id, track_id, seq, created_at, activity, reason)
                 VALUES (x'02', x'01', 0, 5, 'bike', 'start');
             INSERT INTO track_points (segment_id, seq, lat, lon, time_ms)
                 VALUES (x'02', 0, 47.0, 11.0, 100);
             INSERT INTO track_media (id, track_id, kind, source, file, created_at, updated_at)
                 VALUES (x'03', x'01', 'photo', 'camera', 'media/a.jpg', 5, 6);
             INSERT INTO settings (key, value, updated_at) VALUES ('unit', 'metric', 5);",
        )
        .unwrap();
        let before = snapshot(&conn);
        for table in [
            "tracks",
            "track_segments",
            "track_points",
            "track_media",
            "settings",
        ] {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 8);
        let after = snapshot(&conn);
        for row in &before {
            assert!(after.contains(row), "changed or lost: {row}");
        }
        let added: Vec<&String> = after.iter().filter(|r| !before.contains(r)).collect();
        for table in ["flights", "flight_recordings", "flight_apart"] {
            assert!(
                added
                    .iter()
                    .any(|r| r.starts_with(&format!("table|{table}|"))),
                "{table} missing"
            );
        }
        // Only new tables and what SQLite makes for them: no row of an old table.
        assert!(added.iter().all(|r| !r.contains(": ")), "{added:?}");
    }
}
