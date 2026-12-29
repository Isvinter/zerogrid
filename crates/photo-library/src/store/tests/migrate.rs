//! A file of schema 1 becomes one of schema 2 without losing anything.

use rusqlite::types::Value;

use super::super::migrate::{STEPS, upgrade};
use super::people::face;
use super::*;

const TABLES: [&str; 6] = [
    "folders",
    "photos",
    "files",
    "unreadable",
    "labels",
    "tour_prints",
];

/// The tables as they were, filled with every kind of row there is.
const ROWS: &str = "
    INSERT INTO folders VALUES
        (x'00000000000000000000000000000001', x'', x'2f61', x'2f61', 'ready', 1000, 1, 2, 3, 4),
        (x'00000000000000000000000000000002', x'000000000000000000000000000000a1', x'2f62ff', x'2f6d2f62', 'away', NULL, 0, 0, 0, 0);
    INSERT INTO photos VALUES
        (x'00000000000000000000000000000011', x'',
            x'1111111111111111111111111111111111111111111111111111111111111111',
            1700000000000, 0, 47.5, 11.25),
        (x'00000000000000000000000000000012', x'',
            x'1212121212121212121212121212121212121212121212121212121212121212',
            NULL, 0, NULL, NULL),
        (x'00000000000000000000000000000013', x'000000000000000000000000000000a1',
            x'1111111111111111111111111111111111111111111111111111111111111111',
            -5, 1, NULL, NULL);
    INSERT INTO files VALUES
        (x'00000000000000000000000000000001', x'312e6a7067', 4, 99, x'00000000000000000000000000000011', 0),
        (x'00000000000000000000000000000001', x'fc2e6a7067', 5, -1, x'00000000000000000000000000000012', 1),
        (x'00000000000000000000000000000001', x'312e6a7067', 5, 98, x'00000000000000000000000000000012', 2),
        (x'00000000000000000000000000000002', x'32', 6, 97, x'00000000000000000000000000000013', 0);
    INSERT INTO unreadable VALUES (x'00000000000000000000000000000001', x'33', 7, 96), (x'00000000000000000000000000000001', x'34', NULL, NULL);
    INSERT INTO labels VALUES
        (x'00000000000000000000000000000011', 'landscape', 2, '[\"see\",\"berg\"]',
            'Ein See.', 'drawn', 1, 5),
        (x'00000000000000000000000000000013', 'people', 0, '[]', '', 'drawn', 3, 6);
    INSERT INTO tour_prints VALUES
        (x'00000000000000000000000000000021', x'', 8, 95,
            x'1212121212121212121212121212121212121212121212121212121212121212'),
        (x'00000000000000000000000000000022', x'000000000000000000000000000000a1', 9, 94,
            x'1414141414141414141414141414141414141414141414141414141414141414');
";

/// A folder with a file as Base with schema 1 left it.
fn schema_1() -> TempDir {
    let dir = TempDir::new().unwrap();
    let conn = connect(dir.path());
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.execute_batch(include_str!("schema_1.sql")).unwrap();
    conn.pragma_update(None, "user_version", 1).unwrap();
    conn.execute_batch(ROWS).unwrap();
    dir
}

fn connect(dir: &Path) -> Connection {
    Connection::open(dir.join(FILE)).unwrap()
}

fn all(conn: &Connection, sql: &str) -> Vec<Vec<Value>> {
    let mut stmt = conn.prepare(sql).unwrap();
    let columns = stmt.column_count();
    let rows = stmt.query_map([], |row| (0..columns).map(|at| row.get(at)).collect());
    rows.unwrap().collect::<Result<_, _>>().unwrap()
}

/// Every row of the old tables, with its rowid.
fn old_rows(dir: &Path) -> Vec<Vec<Vec<Value>>> {
    let conn = connect(dir);
    let rows = TABLES.map(|table| {
        let rows = all(
            &conn,
            &format!("SELECT rowid, * FROM {table} ORDER BY rowid"),
        );
        assert!(rows.len() >= 2, "{table}");
        rows
    });
    rows.to_vec()
}

fn schema(dir: &Path) -> Vec<Vec<Value>> {
    let sql = "SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY type, name";
    all(&connect(dir), sql)
}

fn version(dir: &Path) -> u32 {
    let sql = "PRAGMA user_version";
    connect(dir).query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn a_file_of_schema_1_keeps_every_row() {
    let dir = schema_1();
    let (before, old_schema) = (old_rows(dir.path()), schema(dir.path()));
    // Nothing of schema 1 was forgotten here.
    let tables = old_schema
        .iter()
        .filter(|row| row[0] == Value::Text("table".into()));
    assert_eq!(tables.count(), TABLES.len());

    let library = Library::open(dir.path()).unwrap();
    assert_eq!(version(dir.path()), 2);
    assert_eq!(old_rows(dir.path()), before);
    let new_schema = schema(dir.path());
    assert!(old_schema.iter().all(|row| new_schema.contains(row)));
    // The labels are found as before, and faces have their place.
    let photos = library.photos(None).unwrap();
    assert_eq!(photos.len(), 1);
    assert_eq!(photos[0].label, Some(label_of_schema_1()));
    assert!(!library.faces_on(None).unwrap());
    assert_eq!(
        library.unsearched(None, 1).unwrap(),
        [[0x11; 32], [0x12; 32]]
    );
    library.set_faces_on(None, true).unwrap();
    let found = library.put_faces(None, &[0x11; 32], 1, &[face(0.1)]);
    assert_eq!(found.unwrap().len(), 1);
    drop(library);

    // Opened again nothing changes.
    let library = Library::open(dir.path()).unwrap();
    assert_eq!(library.faces(None).unwrap().len(), 1);
    assert_eq!(old_rows(dir.path()), before);
    assert_eq!(schema(dir.path()), new_schema);
}

fn label_of_schema_1() -> Label {
    label("Ein See.")
}

#[test]
fn a_new_file_is_like_one_that_was_changed() {
    let (old, new) = (schema_1(), TempDir::new().unwrap());
    for dir in [&old, &new] {
        drop(Library::open(dir.path()).unwrap());
    }
    assert_eq!(schema(old.path()), schema(new.path()));
    assert_eq!(version(old.path()), version(new.path()));
    let check = |dir: &TempDir, pragma: &str| all(&connect(dir.path()), pragma);
    assert_eq!(
        check(&old, "PRAGMA integrity_check")[0][0],
        Value::Text("ok".into())
    );
    assert!(check(&old, "PRAGMA foreign_key_check").is_empty());
}

#[test]
fn a_change_that_fails_leaves_schema_1_whole() {
    let dir = schema_1();
    // The last thing that schema 2 makes is already there.
    connect(dir.path())
        .execute_batch("CREATE INDEX verdicts_by_person ON labels (model)")
        .unwrap();
    let (before, old_schema) = (old_rows(dir.path()), schema(dir.path()));
    let failed = Library::open(dir.path()).err();
    assert!(matches!(
        failed,
        Some(LibraryError::Database { code: Some(_) })
    ));
    assert_eq!(version(dir.path()), 1);
    assert_eq!(schema(dir.path()), old_schema);
    assert_eq!(old_rows(dir.path()), before);
    // Without it, it goes on as if nothing had been.
    connect(dir.path())
        .execute_batch("DROP INDEX verdicts_by_person")
        .unwrap();
    Library::open(dir.path()).unwrap();
    assert_eq!((version(dir.path()), old_rows(dir.path())), (2, before));
}

#[test]
fn a_crash_in_the_middle_leaves_schema_1_whole() {
    let dir = schema_1();
    let (before, old_schema) = (old_rows(dir.path()), schema(dir.path()));
    let mut conn = connect(dir.path());
    // Even with everything already written to the log.
    conn.pragma_update(None, "cache_size", 1).unwrap();
    let tx = conn.transaction().unwrap();
    tx.execute_batch(STEPS[1]).unwrap();
    tx.pragma_update(None, "user_version", 2).unwrap();
    let crashed = TempDir::new().unwrap();
    let mut logged = 0;
    for name in [FILE.to_owned(), format!("{FILE}-wal")] {
        logged = fs::copy(dir.path().join(&name), crashed.path().join(&name)).unwrap();
    }
    assert!(logged > 0);
    assert_eq!(version(crashed.path()), 1);
    assert_eq!(schema(crashed.path()), old_schema);
    assert_eq!(old_rows(crashed.path()), before);
    Library::open(crashed.path()).unwrap();
    assert_eq!(
        (version(crashed.path()), old_rows(crashed.path())),
        (2, before)
    );
}

#[test]
fn a_file_that_became_newer_meanwhile_is_not_taken_back() {
    // As if another Base had changed it after this one looked at it.
    let dir = schema_1();
    connect(dir.path())
        .pragma_update(None, "user_version", 3)
        .unwrap();
    let old_schema = schema(dir.path());
    let refused = LibraryError::SchemaTooNew {
        found: 3,
        supported: 2,
    };
    assert_eq!(upgrade(&mut connect(dir.path())), Err(refused));
    assert_eq!((version(dir.path()), schema(dir.path())), (3, old_schema));
}
