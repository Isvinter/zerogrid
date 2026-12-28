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
    // 9: owners. NULL is no account: entries of a device that never signed in.
    // What hangs on a track (sections, points, media, flights) belongs to the
    // track's owner. `accounts` are those that signed in on this device.
    "
    ALTER TABLE tracks ADD COLUMN owner BLOB;
    ALTER TABLE routes ADD COLUMN owner BLOB;
    ALTER TABLE flight_recordings ADD COLUMN owner BLOB;
    ALTER TABLE transfer_devices ADD COLUMN owner BLOB;
    ALTER TABLE transfer_uploads ADD COLUMN owner BLOB;
    CREATE INDEX tracks_owner ON tracks (owner);
    CREATE TABLE accounts (
        user_id BLOB PRIMARY KEY NOT NULL, login TEXT NOT NULL, display TEXT NOT NULL,
        server TEXT NOT NULL, device_id BLOB NOT NULL, token TEXT, verifier TEXT,
        cursor INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL, last_login_at INTEGER
    ) STRICT;
    ",
    // 10: synchronisation of tours through a server
    "
    -- The file of a synchronised entry: what the server names for it, and whether
    -- this device and the server hold its bytes. For `points` \"held\" means that
    -- the points in track_points are those of this file.
    CREATE TABLE sync_files (
        item_id BLOB NOT NULL, role TEXT NOT NULL, sha256 BLOB NOT NULL, size INTEGER NOT NULL,
        held INTEGER NOT NULL, at_server INTEGER NOT NULL, wanted INTEGER NOT NULL,
        failed INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (item_id, role)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX sync_files_sha ON sync_files (sha256);
    -- An entry the server refused at this `rev`; counts while the entry still has it.
    CREATE TABLE sync_problems (
        item_id BLOB PRIMARY KEY NOT NULL, rev INTEGER NOT NULL, reason TEXT NOT NULL
    ) STRICT, WITHOUT ROWID;
    ALTER TABLE accounts ADD COLUMN last_sync_at INTEGER;
    ",
    // 11: synchronisation of routes through a server
    "
    -- The `rev` of a route the server has. `synced_rev` of routes means \"taken over from the desktop\".
    ALTER TABLE routes ADD COLUMN server_rev INTEGER NOT NULL DEFAULT 0;
    -- What this device has learnt to synchronise: 1 tours, 2 also routes.
    ALTER TABLE accounts ADD COLUMN sync_level INTEGER NOT NULL DEFAULT 1;
    ",
    // 12: synchronisation of flight recordings and of the flight log through a server
    "
    -- `rev` rises when a recording is deleted or made anew; `server_rev` is the `rev` the server has.
    ALTER TABLE flight_recordings ADD COLUMN rev INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE flight_recordings ADD COLUMN server_rev INTEGER NOT NULL DEFAULT 0;
    -- Time of the deletion or of making it anew; 0: the end of the recording (`last_ms`) counts.
    ALTER TABLE flight_recordings ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
    -- The server's state of a flight whose recordings are not all here yet (JSON of the item's data).
    ALTER TABLE flights ADD COLUMN pending_json TEXT;
    -- Recordings of an account whose server state was taken before their file arrived: the row
    -- of the recording is made with the file. `problem`: why the state cannot be taken here.
    CREATE TABLE sync_awaited (
        item_id BLOB NOT NULL, owner BLOB NOT NULL, file_name TEXT NOT NULL, problem TEXT,
        PRIMARY KEY (item_id, owner)
    ) STRICT, WITHOUT ROWID;
    ",
    // 13: per-section values of a tour, for statistics
    "
    -- JSON of the section values (`core_track::TourSections`), written together with `stats_json`.
    ALTER TABLE tracks ADD COLUMN sections_json TEXT;
    -- Device knowledge, never synchronised: the stamp of the last check of the section values.
    ALTER TABLE tracks ADD COLUMN sections_checked INTEGER;
    ",
    // 14: gear, modules and packing lists
    "
    CREATE TABLE gear (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB, name TEXT NOT NULL, category TEXT NOT NULL,
        weight_g INTEGER, worn INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, deleted_at INTEGER,
        rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE INDEX gear_owner ON gear (owner);
    -- Conditions and gear of a module as JSON (`core_pack::ModuleData`).
    CREATE TABLE pack_modules (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB, name TEXT NOT NULL, data_json TEXT NOT NULL,
        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, deleted_at INTEGER,
        rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE INDEX pack_modules_owner ON pack_modules (owner);
    -- At most one packing list per route; its id is derived from the route's. Filled from milestone 2 on.
    CREATE TABLE pack_lists (
        id BLOB PRIMARY KEY NOT NULL, route_id BLOB NOT NULL UNIQUE, owner BLOB, data_json TEXT NOT NULL,
        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, deleted_at INTEGER,
        rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    ",
    // 15: contacts, messages and read marks, per account
    "
    -- The accounts of the server as last listed to an account; one no longer listed keeps its name.
    CREATE TABLE contacts (
        owner BLOB NOT NULL, user_id BLOB NOT NULL, display TEXT NOT NULL, listed INTEGER NOT NULL,
        PRIMARY KEY (owner, user_id)
    ) STRICT;
    -- Every account holds its own copy of a message under the same id. `server_at`: set by the
    -- server when it accepts it, orders the conversation. `problem`: why the server refused it,
    -- counts while `problem_rev` is `rev`.
    CREATE TABLE messages (
        owner BLOB NOT NULL, id BLOB NOT NULL, chat BLOB NOT NULL, sender BLOB NOT NULL,
        peer BLOB, sent_at INTEGER NOT NULL, server_at INTEGER, text TEXT NOT NULL,
        attachment_json TEXT, updated_at INTEGER NOT NULL, deleted_at INTEGER,
        rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0,
        problem TEXT, problem_rev INTEGER,
        PRIMARY KEY (owner, id)
    ) STRICT;
    CREATE INDEX messages_chat ON messages (owner, chat, server_at);
    -- How far an account has read a conversation, in the server's time.
    CREATE TABLE chat_states (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL, chat BLOB NOT NULL,
        read_until INTEGER NOT NULL, updated_at INTEGER NOT NULL,
        rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0,
        UNIQUE (owner, chat)
    ) STRICT;
    ",
    // 16: parts and files of messages, per account; origin of what was taken over
    "
    -- A photo or note of a tour sent in a message (`message`), in the order of `seq`.
    -- `data_json`: what a medium of a tour carries. `problem`: as for messages.
    CREATE TABLE message_parts (
        owner BLOB NOT NULL, id BLOB NOT NULL, message BLOB NOT NULL, seq INTEGER NOT NULL,
        data_json TEXT NOT NULL, updated_at INTEGER NOT NULL,
        rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0,
        problem TEXT, problem_rev INTEGER,
        PRIMARY KEY (owner, id)
    ) STRICT;
    CREATE INDEX message_parts_message ON message_parts (owner, message);
    -- The files of messages and parts (`item`), as `sync_files` has them for other entries.
    CREATE TABLE message_files (
        owner BLOB NOT NULL, item BLOB NOT NULL, role TEXT NOT NULL,
        sha256 BLOB NOT NULL, size INTEGER NOT NULL,
        held INTEGER NOT NULL, at_server INTEGER NOT NULL, wanted INTEGER NOT NULL,
        failed INTEGER NOT NULL DEFAULT 0, large INTEGER NOT NULL,
        PRIMARY KEY (owner, item, role)
    ) STRICT;
    CREATE INDEX message_files_sha ON message_files (owner, sha256);
    -- The name of the sender of a tour or route taken from a message, and whether the tour
    -- counts in statistics and records.
    ALTER TABLE tracks ADD COLUMN taken_from TEXT;
    ALTER TABLE tracks ADD COLUMN counts INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE routes ADD COLUMN taken_from TEXT;
    -- The message went into a request to the server whose answer is not known: it may be there
    -- although `server_rev` is 0.
    ALTER TABLE messages ADD COLUMN offered INTEGER NOT NULL DEFAULT 0;
    ",
    // 17: body data per account, the key of its encryption, extra load of a tour
    "
    -- The body data of an owner (JSON of `BodyProfile`), one row per owner; without owner the
    -- row of no account, `id` is the user id of the owner, the nil UUID without one.
    -- `server_mark`: what the server last named for the entry. `held_json`: an entry of the
    -- server that could not be read, kept until it can.
    CREATE TABLE body_profiles (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB, json TEXT NOT NULL, updated_at INTEGER NOT NULL,
        rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0,
        server_mark TEXT, held_json TEXT
    ) STRICT;
    CREATE UNIQUE INDEX body_profiles_owner ON body_profiles (ifnull(owner, x''));
    -- The extra load of a tour in grams; NULL for none.
    ALTER TABLE tracks ADD COLUMN extra_load_g INTEGER;
    -- The key of the encrypted body data of an account on this device; `profile_key_fresh`
    -- while it was made or changed here and may replace the entry of the server.
    ALTER TABLE accounts ADD COLUMN profile_key BLOB;
    ALTER TABLE accounts ADD COLUMN profile_key_fresh INTEGER NOT NULL DEFAULT 0;
    ",
    // 18: what a photo shows, as a model on this computer described it
    "
    -- A table of its own, so that a label is no change of its photo for the synchronisation.
    -- `version`: of the request to the model, to find those to be made anew.
    CREATE TABLE photo_labels (
        media_id BLOB PRIMARY KEY NOT NULL REFERENCES track_media (id) ON DELETE CASCADE,
        kind TEXT NOT NULL, people INTEGER NOT NULL, words_json TEXT NOT NULL,
        sentence TEXT NOT NULL, model TEXT NOT NULL, version INTEGER NOT NULL,
        made_at INTEGER NOT NULL
    ) STRICT;
    ",
];

pub(crate) fn schema_version(conn: &Connection) -> Result<u32, StorageError> {
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

pub(crate) fn migrate(conn: &mut Connection) -> Result<(), StorageError> {
    migrate_to(conn, MIGRATIONS.len())
}

/// Migrates up to schema version `target`, which tests of older migrations
/// stop at.
fn migrate_to(conn: &mut Connection, target: usize) -> Result<(), StorageError> {
    let supported = MIGRATIONS.len() as u32;
    let found = schema_version(conn)?;
    if found > supported {
        return Err(StorageError::SchemaTooNew { found, supported });
    }
    let steps = MIGRATIONS.iter().enumerate().take(target);
    for (index, sql) in steps.skip(found as usize) {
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

        migrate_to(&mut conn, 8).unwrap();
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

    #[test]
    fn migration_9_only_adds() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().take(8).enumerate() {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1)
                .unwrap();
        }
        conn.execute_batch(
            "INSERT INTO tracks (id, name, activity, state, created_at, updated_at)
                 VALUES (x'01', 'Flight', 'flight', 'finished', 5, 6);
             INSERT INTO track_media (id, track_id, kind, source, file, created_at, updated_at)
                 VALUES (x'03', x'01', 'photo', 'camera', 'media/a.jpg', 5, 6);
             INSERT INTO routes (id, name, profile, distance_m, plan_json, created_at, updated_at)
                 VALUES (x'04', 'Route', 'hike', 1.5, '{}', 5, 6);
             INSERT INTO flights (track_id, by_hand, confirmed, edited_at)
                 VALUES (x'01', 0, 1, 7);
             INSERT INTO flight_recordings (id, sha256, track_id, waiting, deleted, file_name,
                     damaged, first_ms, last_ms, detected_start_ms, detected_end_ms, note)
                 VALUES (x'05', x'aa', x'01', 0, 0, 'a.igc', 0, 1, 9, 2, 8, '');
             INSERT INTO transfer_devices (id, installation_id, name, key, paired_at)
                 VALUES (x'06', x'07', 'Phone', x'bb', 5);
             INSERT INTO transfer_uploads (id, device_id, device_name, kind, item_id, size,
                     sha256, received, state_json, created_at, updated_at)
                 VALUES (x'08', x'06', 'Phone', 'tour', x'01', 3, x'cc', 3, '{}', 5, 6);
             INSERT INTO settings (key, value, updated_at) VALUES ('unit', 'metric', 5);",
        )
        .unwrap();
        let before = snapshot(&conn);
        let owned = [
            "tracks",
            "routes",
            "flight_recordings",
            "transfer_devices",
            "transfer_uploads",
        ];
        for table in owned.iter().chain(&["flights", "track_media", "settings"]) {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate_to(&mut conn, 9).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 9);
        let after = snapshot(&conn);
        let mut expected = Vec::new();
        for row in &before {
            let table = owned
                .iter()
                .find(|t| row.starts_with(&format!("table|{t}|")));
            if let Some(table) = table {
                // The statement SQLite keeps names the new column, nothing else changed.
                let altered = after
                    .iter()
                    .find(|r| r.starts_with(&format!("table|{table}|")))
                    .unwrap();
                assert_eq!(&altered.replacen(", owner BLOB", "", 1), row, "{table}");
                expected.push(altered.clone());
            } else if owned.iter().any(|t| row.starts_with(&format!("{t}: "))) {
                // An old row keeps its values; it has no owner yet.
                expected.push(format!("{row},Null"));
            } else {
                expected.push(row.clone());
            }
        }
        for row in &expected {
            assert!(after.contains(row), "changed or lost: {row}");
        }
        let mut added: Vec<String> = after
            .iter()
            .filter(|r| !expected.contains(r))
            .map(|r| r.split('|').take(2).collect::<Vec<_>>().join("|"))
            .collect();
        added.sort_unstable();
        assert_eq!(added, ["index|tracks_owner", "table|accounts"]);
    }

    #[test]
    fn migration_10_only_adds() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to(&mut conn, 9).unwrap();
        conn.execute_batch(
            "INSERT INTO tracks (id, name, activity, state, created_at, updated_at, rev,
                     synced_rev, owner)
                 VALUES (x'01', 'Tour', 'hike', 'finished', 5, 6, 3, 2, x'0a');
             INSERT INTO track_media (id, track_id, kind, source, file, created_at, updated_at)
                 VALUES (x'03', x'01', 'photo', 'camera', 'media/a.jpg', 5, 6);
             INSERT INTO accounts (user_id, login, display, server, device_id, token, verifier,
                     cursor, added_at, last_login_at)
                 VALUES (x'0a', 'alex', 'Alex', 'http://192.0.2.1', x'0b', 't', 'v', 7, 5, 6);",
        )
        .unwrap();
        let before = snapshot(&conn);
        for table in ["tracks", "track_media", "accounts"] {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate_to(&mut conn, 10).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 10);
        let after = snapshot(&conn);
        let mut expected = Vec::new();
        for row in &before {
            if row.starts_with("table|accounts|") {
                // The statement SQLite keeps names the new column, nothing else changed.
                let altered = after
                    .iter()
                    .find(|r| r.starts_with("table|accounts|"))
                    .unwrap();
                assert_eq!(&altered.replacen(", last_sync_at INTEGER", "", 1), row);
                expected.push(altered.clone());
            } else if row.starts_with("accounts: ") {
                // An old row keeps its values; it was never synchronised.
                expected.push(format!("{row},Null"));
            } else {
                expected.push(row.clone());
            }
        }
        for row in &expected {
            assert!(after.contains(row), "changed or lost: {row}");
        }
        let mut added: Vec<String> = after
            .iter()
            .filter(|r| !expected.contains(r))
            .map(|r| r.split('|').take(2).collect::<Vec<_>>().join("|"))
            .collect();
        added.sort_unstable();
        assert_eq!(
            added,
            [
                "index|sync_files_sha",
                "table|sync_files",
                "table|sync_problems"
            ]
        );
    }

    #[test]
    fn migration_11_changes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to(&mut conn, 10).unwrap();
        conn.execute_batch(
            "INSERT INTO routes (id, name, profile, distance_m, ascent_m, plan_json, created_at,
                     updated_at, owner)
                 VALUES (x'04', 'Route', 'hike', 1.5, 20.0, '{}', 5, 6, x'0a');
             INSERT INTO routes (id, name, profile, distance_m, plan_json, created_at,
                     updated_at, deleted_at, rev, synced_rev, source_rev, owner)
                 VALUES (x'05', 'Taken', 'bike', 2.5, '{\"v\":1}', 7, 8, NULL, 3, 3, 7, x'0a');
             INSERT INTO accounts (user_id, login, display, server, device_id, token, verifier,
                     cursor, added_at, last_login_at, last_sync_at)
                 VALUES (x'0a', 'alex', 'Alex', 'http://192.0.2.1', x'0b', 't', 'v', 7, 5, 6, 9);",
        )
        .unwrap();
        let before = snapshot(&conn);
        for table in ["routes", "accounts"] {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate_to(&mut conn, 11).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 11);
        let after = snapshot(&conn);
        let added = [
            (
                "routes",
                ", server_rev INTEGER NOT NULL DEFAULT 0",
                "Integer(0)",
            ),
            (
                "accounts",
                ", sync_level INTEGER NOT NULL DEFAULT 1",
                "Integer(1)",
            ),
        ];
        let mut expected = Vec::new();
        for row in &before {
            let table = added
                .iter()
                .find(|(t, _, _)| row.starts_with(&format!("table|{t}|")));
            let old_row = added
                .iter()
                .find(|(t, _, _)| row.starts_with(&format!("{t}: ")));
            if let Some((table, column, _)) = table {
                // The statement SQLite keeps names the new column, nothing else changed.
                let altered = after
                    .iter()
                    .find(|r| r.starts_with(&format!("table|{table}|")))
                    .unwrap();
                assert_eq!(&altered.replacen(column, "", 1), row, "{table}");
                expected.push(altered.clone());
            } else if let Some((_, _, default)) = old_row {
                // An old row keeps every value and gets the default of the new column.
                expected.push(format!("{row},{default}"));
            } else {
                expected.push(row.clone());
            }
        }
        assert_eq!(after.len(), expected.len(), "{after:?}");
        for row in &expected {
            assert!(after.contains(row), "changed or lost: {row}");
        }
        // The route taken over from the desktop keeps rev 3, synced_rev 3, source_rev 7.
        assert!(
            after.iter().any(|r| r.starts_with("routes: Blob([5]),")
                && r.ends_with("Integer(3),Integer(3),Integer(7),Blob([10]),Integer(0)")),
            "{after:?}"
        );
    }

    /// A database at schema 11 with two flights (one deleted), their
    /// recordings, a tour and an account.
    fn schema_11_with_flights() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to(&mut conn, 11).unwrap();
        conn.execute_batch(
            "INSERT INTO tracks (id, name, activity, state, created_at, updated_at, rev, owner)
                 VALUES (x'01', 'Flight', 'flight', 'finished', 5, 6, 3, x'0a');
             INSERT INTO tracks (id, name, activity, state, created_at, updated_at, deleted_at,
                     owner)
                 VALUES (x'02', NULL, 'flight', 'finished', 5, 7, 7, x'0a');
             INSERT INTO tracks (id, name, activity, state, created_at, updated_at, rev,
                     synced_rev, owner)
                 VALUES (x'03', 'Tour', 'hike', 'finished', 5, 6, 2, 2, x'0a');
             INSERT INTO flights (track_id, by_hand, confirmed, pilot, active, data_json,
                     edited_at)
                 VALUES (x'01', 0, 1, 'alex', x'05', '{}', 7);
             INSERT INTO flights (track_id, by_hand, confirmed, date, edited_at)
                 VALUES (x'02', 1, 1, '2026-05-01', 8);
             INSERT INTO flight_recordings (id, sha256, track_id, waiting, deleted, file_name,
                     damaged, first_ms, last_ms, detected_start_ms, detected_end_ms, note, owner)
                 VALUES (x'05', x'aa', x'01', 0, 0, 'a.igc', 0, 1, 9, 2, 8, '', x'0a');
             INSERT INTO flight_recordings (id, sha256, track_id, waiting, deleted, file_name,
                     damaged, first_ms, last_ms, detected_start_ms, detected_end_ms, note,
                     start_ms, end_ms, owner)
                 VALUES (x'06', x'bb', x'02', 0, 1, 'b.igc', 0, 1, 9, 2, 8, '', 3, 7, x'0a');
             INSERT INTO flight_apart (recording_id, track_id) VALUES (x'06', x'01');
             INSERT INTO accounts (user_id, login, display, server, device_id, token, verifier,
                     cursor, added_at, last_login_at, last_sync_at, sync_level)
                 VALUES (x'0a', 'alex', 'Alex', 'http://192.0.2.1', x'0b', 't', 'v', 7, 5, 6, 9, 2);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn migration_12_only_adds() {
        let mut conn = schema_11_with_flights();
        let before = snapshot(&conn);
        for table in ["tracks", "flights", "flight_recordings", "flight_apart"] {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate_to(&mut conn, 12).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 12);
        let after = snapshot(&conn);
        let added = [
            (
                "flight_recordings",
                ", rev INTEGER NOT NULL DEFAULT 1, \
                 server_rev INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL DEFAULT 0",
                "Integer(1),Integer(0),Integer(0)",
            ),
            ("flights", ", pending_json TEXT", "Null"),
        ];
        let mut expected = Vec::new();
        for row in &before {
            let table = added
                .iter()
                .find(|(t, _, _)| row.starts_with(&format!("table|{t}|")));
            let old_row = added
                .iter()
                .find(|(t, _, _)| row.starts_with(&format!("{t}: ")));
            if let Some((table, columns, _)) = table {
                // The statement SQLite keeps names the new columns, nothing else changed.
                let altered = after
                    .iter()
                    .find(|r| r.starts_with(&format!("table|{table}|")))
                    .unwrap();
                assert_eq!(&altered.replacen(columns, "", 1), row, "{table}");
                expected.push(altered.clone());
            } else if let Some((_, _, defaults)) = old_row {
                // An old row keeps every value and gets the defaults of the new columns.
                expected.push(format!("{row},{defaults}"));
            } else {
                expected.push(row.clone());
            }
        }
        // One new table, empty.
        let awaited = after
            .iter()
            .find(|r| r.starts_with("table|sync_awaited|"))
            .unwrap();
        assert!(
            awaited.contains("PRIMARY KEY (item_id, owner)"),
            "{awaited}"
        );
        expected.push(awaited.clone());
        assert!(!after.iter().any(|r| r.starts_with("sync_awaited: ")));
        assert_eq!(after.len(), expected.len(), "{after:?}");
        for row in &expected {
            assert!(after.contains(row), "changed or lost: {row}");
        }
    }

    #[test]
    fn migration_15_adds_the_three_tables() {
        let mut conn = schema_11_with_flights();
        migrate_to(&mut conn, 14).unwrap();
        conn.execute_batch(
            "INSERT INTO gear (id, owner, name, category, created_at, updated_at, rev, server_rev)
                 VALUES (x'07', x'0a', 'Zelt', 'shelter', 5, 6, 2, 1);
             INSERT INTO pack_modules (id, owner, name, data_json, created_at, updated_at)
                 VALUES (x'08', x'0a', 'Regen', '{}', 5, 6);",
        )
        .unwrap();
        let before = snapshot(&conn);
        for table in ["tracks", "flights", "accounts", "gear", "pack_modules"] {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate_to(&mut conn, 15).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 15);
        let after = snapshot(&conn);
        for row in &before {
            assert!(after.contains(row), "changed or lost: {row}");
        }
        let added: Vec<&String> = after.iter().filter(|r| !before.contains(r)).collect();
        let names: Vec<String> = added
            .iter()
            .map(|r| r.split('|').take(2).collect::<Vec<_>>().join("|"))
            .collect();
        assert_eq!(
            names,
            [
                "table|chat_states",
                "table|contacts",
                "table|messages",
                "index|messages_chat",
            ]
        );
        // Empty, and keyed as the storage expects.
        let sql = |name: &str| {
            added
                .iter()
                .find(|r| r.starts_with(&format!("table|{name}|")))
                .unwrap()
                .to_string()
        };
        assert!(sql("contacts").contains("PRIMARY KEY (owner, user_id)"));
        assert!(sql("messages").contains("PRIMARY KEY (owner, id)"));
        assert!(sql("chat_states").contains("UNIQUE (owner, chat)"));
        for name in ["contacts", "messages", "chat_states"] {
            assert!(sql(name).ends_with("STRICT"), "{name}");
        }
    }

    #[test]
    fn migration_16_keeps_everything() {
        let mut conn = schema_11_with_flights();
        migrate_to(&mut conn, 15).unwrap();
        conn.execute_batch(
            "INSERT INTO routes (id, name, profile, distance_m, plan_json, created_at, updated_at,
                     owner)
                 VALUES (x'07', 'Saved', 'hike', 1.5, '{}', 5, 6, x'0a');
             INSERT INTO messages (owner, id, chat, sender, peer, sent_at, server_at, text,
                     updated_at, rev, server_rev)
                 VALUES (x'0a', x'08', x'0c', x'0a', x'0b', 5, 6, 'Hallo', 5, 2, 2);",
        )
        .unwrap();
        let before = snapshot(&conn);
        for table in ["tracks", "routes", "messages"] {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate_to(&mut conn, 16).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 16);
        let after = snapshot(&conn);
        for row in &before {
            // Old tours count and have no origin, old routes have none, and
            // no old message is under way.
            let expected = if row.starts_with("tracks: ") {
                format!("{row},Null,Integer(1)")
            } else if row.starts_with("routes: ") {
                format!("{row},Null")
            } else if row.starts_with("messages: ") {
                format!("{row},Integer(0)")
            } else if ["tracks", "routes", "messages"]
                .iter()
                .any(|table| row.starts_with(&format!("table|{table}|")))
            {
                continue;
            } else {
                row.clone()
            };
            assert!(after.contains(&expected), "changed or lost: {row}");
        }
        let sql = |name: &str| {
            after
                .iter()
                .find(|r| r.starts_with(&format!("table|{name}|")))
                .unwrap()
        };
        assert!(sql("message_parts").contains("PRIMARY KEY (owner, id)"));
        assert!(sql("message_files").contains("PRIMARY KEY (owner, item, role)"));
        for name in ["message_parts", "message_files"] {
            assert!(sql(name).ends_with("STRICT"), "{name}");
            assert!(!after.iter().any(|r| r.starts_with(&format!("{name}: "))));
        }
        for index in ["message_parts_message", "message_files_sha"] {
            let index = format!("index|{index}|");
            assert!(after.iter().any(|r| r.starts_with(&index)), "{index}");
        }
    }

    #[test]
    fn migration_17_only_adds() {
        let mut conn = schema_11_with_flights();
        migrate_to(&mut conn, 16).unwrap();
        let before = snapshot(&conn);
        for table in ["tracks", "accounts"] {
            assert!(before.iter().any(|r| r.starts_with(&format!("{table}: "))));
        }

        migrate_to(&mut conn, 17).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 17);
        let after = snapshot(&conn);
        for row in &before {
            // Old tours have no extra load, old accounts no key.
            let expected = if row.starts_with("tracks: ") {
                format!("{row},Null")
            } else if row.starts_with("accounts: ") {
                format!("{row},Null,Integer(0)")
            } else if ["tracks", "accounts"]
                .iter()
                .any(|table| row.starts_with(&format!("table|{table}|")))
            {
                continue;
            } else {
                row.clone()
            };
            assert!(after.contains(&expected), "changed or lost: {row}");
        }
        let sql = |name: &str| {
            after
                .iter()
                .find(|r| r.starts_with(&format!("table|{name}|")))
                .unwrap()
        };
        assert!(sql("body_profiles").ends_with("STRICT"));
        assert!(sql("tracks").contains("extra_load_g INTEGER"));
        assert!(sql("accounts").contains("profile_key BLOB"));
        assert!(!after.iter().any(|r| r.starts_with("body_profiles: ")));
        assert!(
            after
                .iter()
                .any(|r| r.starts_with("index|body_profiles_owner|"))
        );
    }

    #[test]
    fn migration_18_only_adds() {
        let mut conn = schema_11_with_flights();
        migrate_to(&mut conn, 17).unwrap();
        conn.execute_batch(
            "INSERT INTO tracks (id, name, activity, state, created_at, updated_at)
                 VALUES (x'11', 'Tour', 'hike', 'finished', 5, 6);
             INSERT INTO track_media (id, track_id, kind, source, file, created_at, updated_at)
                 VALUES (x'13', x'11', 'photo', 'camera', 'media/a.jpg', 5, 6);",
        )
        .unwrap();
        let before = snapshot(&conn);

        migrate_to(&mut conn, 18).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 18);
        let after = snapshot(&conn);
        for row in &before {
            assert!(after.contains(row), "changed or lost: {row}");
        }
        let added: Vec<&String> = after.iter().filter(|r| !before.contains(r)).collect();
        assert_eq!(added.len(), 1, "{added:?}");
        assert!(added[0].starts_with("table|photo_labels|"));
        assert!(added[0].ends_with("STRICT"));
    }

    #[test]
    fn existing_flights_count_as_changed() {
        let mut conn = schema_11_with_flights();
        migrate_to(&mut conn, 12).unwrap();
        let flights: Vec<(bool, bool)> = conn
            .prepare(
                "SELECT rev > synced_rev, deleted_at IS NOT NULL FROM tracks
                 WHERE activity = 'flight' ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(flights, [(true, false), (true, true)]);
        // Their recordings too, the deleted one included; the time is the end of each.
        let recordings: Vec<(bool, i64)> = conn
            .prepare(
                "SELECT rev > server_rev, CASE WHEN updated_at = 0 THEN last_ms ELSE updated_at END
                 FROM flight_recordings ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(recordings, [(true, 9), (true, 9)]);
        // The tour that was synchronised stays so.
        let tour: bool = conn
            .query_row(
                "SELECT rev > synced_rev FROM tracks WHERE id = x'03'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!tour);
    }
}
