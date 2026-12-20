//! Attachments of messages: the files and parts of a message per account,
//! when they go up, what a deletion leaves until it is sent, and the origin
//! of tours and routes taken over. Two accounts share one database file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::path::PathBuf;

use core_storage::{
    MessageFile, NewMessage, NewPart, Presence, PutSynced, Scope, Storage, StorageError, SyncKind,
    SyncMessage, SyncMessagePart, SyncRoute, SyncTrack,
};
use core_track::{Activity, TourValues, Track};
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

fn chat() -> Uuid {
    Uuid::from_u128(0xc0)
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// A storage in a throw-away folder that sees the entries of `alex`, and its file.
fn file_db(name: &str) -> (Storage, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-message-files-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    db.set_scope(Scope::Owner(alex()));
    (db, path)
}

fn remove(path: PathBuf) {
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// How many parts and file rows there are, read past the storage.
fn rows(path: &PathBuf) -> (i64, i64) {
    let conn = rusqlite::Connection::open(path).unwrap();
    let count = |table: &str| {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    };
    (count("message_parts"), count("message_files"))
}

fn changed(db: &Storage) -> Vec<(SyncKind, Uuid)> {
    db.sync_changed(100, &HashSet::new()).unwrap()
}

fn rev(db: &Storage, kind: SyncKind, id: Uuid) -> i64 {
    db.sync_mark(kind, id).unwrap().unwrap().rev
}

fn accept(db: &mut Storage, kind: SyncKind, id: Uuid) {
    let rev = rev(db, kind, id);
    db.set_synced(kind, id, rev).unwrap();
}

/// A file of this device, not at the server.
fn held(item: Uuid, role: &str, sha: u8) -> MessageFile {
    MessageFile {
        item,
        role: role.into(),
        sha256: [sha; 32],
        size: 100,
        held: true,
        at_server: false,
        wanted: 0,
        failed: false,
        large: false,
    }
}

/// A file of the server to be fetched.
fn awaited(item: Uuid, role: &str, sha: u8) -> MessageFile {
    MessageFile {
        held: false,
        at_server: true,
        wanted: 1,
        ..held(item, role, sha)
    }
}

fn uploaded(db: &mut Storage, item: Uuid, role: &str) {
    let file = db.message_file(item, role).unwrap().unwrap();
    db.put_message_file(&MessageFile {
        at_server: true,
        ..file
    })
    .unwrap();
}

fn new_message(message: Uuid) -> NewMessage {
    NewMessage {
        id: message,
        chat: chat(),
        peer: kim(),
        sent_at_ms: 100,
        text: "Schau".into(),
        attachment_json: Some("{\"type\":\"tour\"}".into()),
    }
}

/// A tour as `message` to kim: points (sha 1) and the photos `parts`, whose
/// sha is the last byte of their id.
fn send_tour(db: &mut Storage, message: Uuid, parts: &[Uuid]) {
    let parts: Vec<NewPart> = parts
        .iter()
        .map(|&part| NewPart {
            id: part,
            data_json: format!("{{\"part\":\"{part}\"}}"),
            file: Some(MessageFile {
                large: true,
                ..held(part, "file", part.as_bytes()[15])
            }),
        })
        .collect();
    db.add_message_with(&new_message(message), &[held(message, "points", 1)], &parts)
        .unwrap();
}

fn server_message(message: Uuid, sender: Uuid, peer: Uuid) -> SyncMessage {
    SyncMessage {
        id: message,
        chat: chat(),
        sender,
        peer: Some(peer),
        sent_at_ms: 100,
        server_at_ms: Some(10),
        text: "Schau".into(),
        attachment_json: Some("{\"type\":\"tour\"}".into()),
        updated_at_ms: 100,
        deleted: false,
    }
}

fn server_part(part: Uuid, message: Uuid) -> SyncMessagePart {
    SyncMessagePart {
        id: part,
        message,
        data_json: "{}".into(),
        updated_at_ms: 100,
    }
}

/// A tour from kim with one photo arrives at the scope's owner.
fn receive_tour(db: &mut Storage, message: Uuid, part: Uuid) {
    db.put_server_message(&server_message(message, kim(), alex()), None)
        .unwrap();
    db.put_message_file(&awaited(message, "points", 1)).unwrap();
    db.put_server_message_part(&server_part(part, message), None)
        .unwrap();
    db.put_message_file(&awaited(part, "file", 2)).unwrap();
}

fn not_found<T: std::fmt::Debug>(result: Result<T, StorageError>, id: Uuid) {
    assert!(
        matches!(result, Err(StorageError::NotFound(found)) if found == id),
        "{result:?}"
    );
}

#[test]
fn a_message_is_stored_with_files_and_parts() {
    let (mut db, path) = file_db("stored");
    // Their order is that of the call, not of the ids.
    send_tour(&mut db, id(1), &[id(12), id(11)]);
    let row = &db.chat_messages(chat()).unwrap()[0];
    assert_eq!(row.attachment_json.as_deref(), Some("{\"type\":\"tour\"}"));
    assert_eq!(row.part_problem, None);
    let parts = db.message_parts(id(1)).unwrap();
    assert_eq!(
        parts.iter().map(|p| p.id).collect::<Vec<_>>(),
        [id(12), id(11)]
    );
    assert_eq!(parts[0].message, id(1));
    assert_eq!(parts[0].data_json, format!("{{\"part\":\"{}\"}}", id(12)));
    let sent = db.sync_message_part(id(12)).unwrap();
    assert_eq!((sent.message, sent.updated_at_ms), (id(1), 100));
    let file = db.message_file(id(12), "file").unwrap().unwrap();
    assert!(file.large && file.held && !file.at_server);
    assert_eq!(db.message_file(id(12), "points").unwrap(), None);
    assert_eq!(db.message_files_by_sha(&[12; 32]).unwrap(), [file]);

    // All or nothing: the part 11 is taken, and a file of something else.
    let part = |part: Uuid, file: Option<MessageFile>| NewPart {
        id: part,
        data_json: "{}".into(),
        file,
    };
    let taken = db.add_message_with(
        &new_message(id(2)),
        &[held(id(2), "points", 1)],
        &[part(id(21), None), part(id(11), None)],
    );
    assert!(taken.unwrap_err().is_refusal());
    let stray = db.add_message_with(&new_message(id(2)), &[held(id(1), "plan", 1)], &[]);
    assert!(matches!(stray, Err(StorageError::Invalid(_))));
    let stray = db.add_message_with(
        &new_message(id(2)),
        &[],
        &[part(id(21), Some(held(id(2), "file", 1)))],
    );
    assert!(matches!(stray, Err(StorageError::Invalid(_))));
    assert_eq!(rows(&path), (2, 3));
    assert_eq!(db.chat_messages(chat()).unwrap().len(), 1);
    not_found(db.put_message_file(&held(id(2), "points", 1)), id(2));
    remove(path);
}

#[test]
fn files_are_kept_per_account() {
    let (mut db, path) = file_db("per-account");
    send_tour(&mut db, id(1), &[id(11)]);
    db.with_scope(Scope::Owner(kim()), |db| {
        db.put_server_message(&server_message(id(1), alex(), kim()), None)?;
        db.put_message_file(&awaited(id(1), "points", 1))?;
        db.put_server_message_part(&server_part(id(11), id(1)), None)?;
        db.put_message_file(&awaited(id(11), "file", 11))
    })
    .unwrap();
    assert_eq!(rows(&path), (2, 4));
    assert!(db.message_file(id(1), "points").unwrap().unwrap().held);
    assert!(db.message_downloads().unwrap().is_empty());
    assert_eq!(db.message_files_by_sha(&[1; 32]).unwrap().len(), 1);

    db.delete_message(id(1), 200).unwrap();
    assert_eq!(rows(&path), (1, 2));
    db.set_scope(Scope::Owner(kim()));
    let file = db.message_file(id(1), "points").unwrap().unwrap();
    assert_eq!(file, awaited(id(1), "points", 1));
    assert_eq!(db.message_parts(id(1)).unwrap().len(), 1);
    assert_eq!(db.message_downloads().unwrap().len(), 2);
    assert!(
        db.chat_messages(chat()).unwrap()[0]
            .attachment_json
            .is_some()
    );

    for scope in [Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert_eq!(db.message_file(id(1), "points").unwrap(), None);
        assert!(db.message_downloads().unwrap().is_empty());
        assert!(db.message_parts(id(1)).unwrap().is_empty());
        assert!(matches!(
            db.put_message_file(&awaited(id(1), "points", 1)),
            Err(StorageError::NoOwner)
        ));
        assert!(matches!(db.release_sent(), Err(StorageError::NoOwner)));
    }
    remove(path);
}

#[test]
fn parts_wait_for_their_message() {
    let (mut db, path) = file_db("parts-wait");
    send_tour(&mut db, id(1), &[id(12), id(11)]);
    assert_eq!(changed(&db), [(SyncKind::Message, id(1))]);
    assert!(db.message_uploads().unwrap().is_empty());
    assert_eq!(db.sync_backlog().unwrap().uploads, 0);

    accept(&mut db, SyncKind::Message, id(1));
    let part = |n| (SyncKind::MessagePart, id(n));
    assert_eq!(changed(&db), [part(12), part(11)]);
    let uploads = |db: &Storage| -> Vec<Uuid> {
        let files = db.message_uploads().unwrap();
        files.iter().map(|f| f.item).collect()
    };
    assert_eq!(uploads(&db), [id(1)]);
    accept(&mut db, SyncKind::MessagePart, id(12));
    assert_eq!(changed(&db), [part(11)]);
    assert_eq!(uploads(&db), [id(1), id(12)]);
    uploaded(&mut db, id(1), "points");
    assert_eq!(uploads(&db), [id(12)]);
    remove(path);
}

#[test]
fn parts_go_up_after_a_deletion_here() {
    let (mut db, path) = file_db("after-deletion");
    send_tour(&mut db, id(1), &[id(11), id(12), id(13)]);
    accept(&mut db, SyncKind::Message, id(1));
    // 11 is done, 12 was sent without its file, 13 waits.
    accept(&mut db, SyncKind::MessagePart, id(11));
    uploaded(&mut db, id(11), "file");
    accept(&mut db, SyncKind::MessagePart, id(12));

    db.delete_message(id(1), 200).unwrap();
    assert_eq!(db.sync_message(id(1)).unwrap().attachment_json, None);
    assert!(db.message_parts(id(1)).unwrap().is_empty());
    assert_eq!(rows(&path), (2, 3));
    assert_eq!(
        changed(&db),
        [(SyncKind::Message, id(1)), (SyncKind::MessagePart, id(13))]
    );
    assert!(db.sync_message_part(id(13)).is_ok());
    let items = |db: &Storage| -> Vec<Uuid> {
        let files = db.message_uploads().unwrap();
        files.iter().map(|f| f.item).collect()
    };
    assert_eq!(items(&db), [id(1), id(12)]);
    assert_eq!(db.unsynced(None).unwrap().messages, 1);

    // Nothing is sent yet, so nothing goes.
    db.release_sent().unwrap();
    assert_eq!(rows(&path), (2, 3));

    // The deletion on the server changes nothing either.
    accept(&mut db, SyncKind::Message, id(1));
    let gone = SyncMessage {
        deleted: true,
        ..db.sync_message(id(1)).unwrap()
    };
    let seen = rev(&db, SyncKind::Message, id(1));
    db.put_server_message(&gone, Some(seen)).unwrap();
    assert_eq!(rows(&path), (2, 3));

    accept(&mut db, SyncKind::MessagePart, id(13));
    uploaded(&mut db, id(1), "points");
    uploaded(&mut db, id(12), "file");
    db.release_sent().unwrap();
    assert_eq!(rows(&path), (1, 1));
    assert_eq!(items(&db), [id(13)]);
    uploaded(&mut db, id(13), "file");
    db.release_sent().unwrap();
    assert_eq!(rows(&path), (0, 0));
    assert!(changed(&db).is_empty());
    assert_eq!(db.unsynced(None).unwrap().messages, 0);
    remove(path);
}

#[test]
fn a_deletion_from_the_server_keeps_what_is_to_be_sent() {
    let (mut db, path) = file_db("server-deletion");
    send_tour(&mut db, id(1), &[id(11)]);
    accept(&mut db, SyncKind::Message, id(1));
    // Deleted on another device of the sender.
    let gone = SyncMessage {
        deleted: true,
        updated_at_ms: 300,
        ..server_message(id(1), alex(), kim())
    };
    let seen = rev(&db, SyncKind::Message, id(1));
    db.put_server_message(&gone, Some(seen)).unwrap();
    assert_eq!(db.sync_message(id(1)).unwrap().attachment_json, None);
    assert_eq!(changed(&db), [(SyncKind::MessagePart, id(11))]);
    assert_eq!(rows(&path), (1, 2));

    // What can never be sent is not waited for.
    db.set_message_part_problem(id(11), 1, "invalid").unwrap();
    let points = db.message_file(id(1), "points").unwrap().unwrap();
    assert_eq!(rows(&path), (0, 1));
    assert_eq!(db.sync_backlog().unwrap().problems, 0);
    db.put_message_file(&MessageFile {
        failed: true,
        ..points
    })
    .unwrap();
    assert_eq!(rows(&path), (0, 0));
    assert_eq!(db.sync_backlog().unwrap().problems, 0);
    assert_eq!(db.unsynced(None).unwrap().messages, 0);
    remove(path);
}

/// Deletes message 1 while it is under way: its push has no answer yet.
fn deleted_while_offered(name: &str) -> (Storage, PathBuf) {
    let (mut db, path) = file_db(name);
    send_tour(&mut db, id(1), &[id(11)]);
    assert!(db.note_message_offered(id(1)).unwrap());
    db.delete_message(id(1), 200).unwrap();
    assert_eq!(rows(&path), (1, 2));
    // Nothing goes up before the server is known to have the message.
    assert!(changed(&db).is_empty());
    assert!(db.message_uploads().unwrap().is_empty());
    assert_eq!(db.unsynced(None).unwrap().messages, 1);
    (db, path)
}

/// The deletion, the part and the points of message 1 are still to be sent.
fn still_owed(db: &mut Storage, path: &PathBuf) {
    // Neither takes what the server's recipient waits for.
    db.settle_offers().unwrap();
    db.release_sent().unwrap();
    assert_eq!(rows(path), (1, 2));
    assert_eq!(
        changed(db),
        [(SyncKind::Message, id(1)), (SyncKind::MessagePart, id(11))]
    );
    assert_eq!(db.message_uploads().unwrap().len(), 1);
    // Also once the deletion is at the server.
    accept(db, SyncKind::Message, id(1));
    db.settle_offers().unwrap();
    assert_eq!(changed(db), [(SyncKind::MessagePart, id(11))]);
}

#[test]
fn deleted_while_offered_then_accepted() {
    let (mut db, path) = deleted_while_offered("offered-accepted");
    // The answer names the `rev` that was sent.
    db.set_synced(SyncKind::Message, id(1), 1).unwrap();
    still_owed(&mut db, &path);
    remove(path);
}

#[test]
fn deleted_while_offered_then_pulled() {
    let (mut db, path) = deleted_while_offered("offered-pulled");
    // The answer was lost; the pull shows the live copy of the server.
    assert!(db.note_message_at_server(id(1)).unwrap());
    still_owed(&mut db, &path);
    remove(path);
}

#[test]
fn deleted_while_offered_but_never_at_the_server() {
    let (mut db, path) = deleted_while_offered("offered-settled");
    // A live one under way is left alone.
    send_tour(&mut db, id(2), &[id(21)]);
    assert!(db.note_message_offered(id(2)).unwrap());
    db.settle_offers().unwrap();
    assert_eq!(rows(&path), (1, 2));
    assert!(db.sync_message_part(id(21)).is_ok());
    assert_eq!(changed(&db), [(SyncKind::Message, id(2))]);
    db.delete_message(id(2), 300).unwrap();
    assert_eq!(rows(&path), (1, 2), "still offered");
    remove(path);
}

#[test]
fn deleted_while_offered_then_refused() {
    let (mut db, path) = deleted_while_offered("offered-refused");
    db.set_message_problem(id(1), 1, "no_recipient").unwrap();
    assert_eq!(rows(&path), (0, 0));
    assert_eq!(db.unsynced(None).unwrap().messages, 0);

    // Refused first, deleted then.
    send_tour(&mut db, id(2), &[id(21)]);
    assert!(db.note_message_offered(id(2)).unwrap());
    db.set_message_problem(id(2), 1, "no_recipient").unwrap();
    assert_eq!(rows(&path), (1, 2));
    db.delete_message(id(2), 300).unwrap();
    assert_eq!(rows(&path), (0, 0));
    remove(path);
}

#[test]
fn clearing_a_chat_keeps_what_is_owed() {
    let (mut db, path) = file_db("clear-owed");
    for n in [1, 2, 3] {
        send_tour(&mut db, id(n), &[id(10 * n + 1)]);
    }
    receive_tour(&mut db, id(4), id(41));
    accept(&mut db, SyncKind::Message, id(1));
    assert!(db.note_message_offered(id(2)).unwrap());
    assert_eq!(db.clear_chat(chat(), 200).unwrap(), 4);
    // Of the accepted and the offered one.
    assert_eq!(rows(&path), (2, 4));
    assert!(db.sync_message_part(id(11)).is_ok());
    assert!(db.sync_message_part(id(21)).is_ok());
    db.settle_offers().unwrap();
    assert_eq!(rows(&path), (1, 2));
    assert!(db.sync_message_part(id(11)).is_ok());
    remove(path);
}

#[test]
fn only_a_live_own_message_is_offered() {
    let (mut db, path) = file_db("offer-own");
    receive_tour(&mut db, id(1), id(11));
    send_tour(&mut db, id(2), &[]);
    db.delete_message(id(2), 200).unwrap();
    for n in [1, 2, 3] {
        assert!(!db.note_message_offered(id(n)).unwrap(), "{n}");
    }
    db.set_scope(Scope::Nobody);
    let noted = db.note_message_offered(id(1));
    assert!(matches!(noted, Err(StorageError::NoOwner)));
    assert!(matches!(db.settle_offers(), Err(StorageError::NoOwner)));
    remove(path);
}

#[test]
fn a_failed_upload_waits_to_be_cleared() {
    let (mut db, path) = file_db("failed-upload");
    send_tour(&mut db, id(1), &[]);
    accept(&mut db, SyncKind::Message, id(1));
    let failed = MessageFile {
        failed: true,
        ..held(id(1), "points", 1)
    };
    db.put_message_file(&failed).unwrap();
    assert!(db.message_uploads().unwrap().is_empty());
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.uploads, backlog.problems), (0, 1));
    assert_eq!(db.unsynced(None).unwrap().messages, 1);
    db.clear_failed_files().unwrap();
    assert_eq!(db.message_uploads().unwrap().len(), 1);
    remove(path);
}

#[test]
fn another_account_keeps_its_rows() {
    let (mut db, path) = file_db("other-rows");
    send_tour(&mut db, id(1), &[id(11), id(12)]);
    // The same ids under kim, with everything a wrong condition would hit:
    // sent, deleted, accepted, and one part refused at its `rev`.
    db.with_scope(Scope::Owner(kim()), |db| {
        send_tour(db, id(1), &[id(11), id(12)]);
        accept(db, SyncKind::Message, id(1));
        db.set_message_part_problem(id(11), 1, "invalid").unwrap();
    });
    let dump = || -> Vec<String> {
        let conn = rusqlite::Connection::open(&path).unwrap();
        let mut out = Vec::new();
        for table in ["messages", "message_parts", "message_files"] {
            let sql = format!("SELECT * FROM {table} WHERE owner = ?1 ORDER BY 2, 3");
            let mut stmt = conn.prepare(&sql).unwrap();
            let columns = stmt.column_count();
            let rows = stmt
                .query_map([kim()], |row| {
                    (0..columns)
                        .map(|i| row.get::<_, rusqlite::types::Value>(i))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap();
            out.extend(rows.map(|row| format!("{table} {:?}", row.unwrap())));
        }
        out
    };
    let before = dump();
    assert_eq!(before.len(), 6);

    db.set_message_part_problem(id(11), 1, "no_recipient")
        .unwrap();
    db.retry_message(id(1)).unwrap();
    assert!(db.note_message_offered(id(1)).unwrap());
    db.set_message_problem(id(1), 1, "no_recipient").unwrap();
    db.retry_message(id(1)).unwrap();
    db.delete_message(id(1), 200).unwrap();
    db.settle_offers().unwrap();
    db.release_sent().unwrap();
    assert_eq!(dump(), before);

    // And what kim is still to send stays while alex cleans up.
    db.with_scope(Scope::Owner(kim()), |db| db.delete_message(id(1), 200))
        .unwrap();
    let before = dump();
    assert_eq!(before.len(), 4);
    db.release_sent().unwrap();
    db.settle_offers().unwrap();
    assert_eq!(dump(), before);
    remove(path);
}

#[test]
fn release_leaves_live_messages() {
    let (mut db, path) = file_db("release-live");
    send_tour(&mut db, id(1), &[id(11)]);
    accept(&mut db, SyncKind::Message, id(1));
    accept(&mut db, SyncKind::MessagePart, id(11));
    uploaded(&mut db, id(1), "points");
    uploaded(&mut db, id(11), "file");
    db.release_sent().unwrap();
    assert_eq!(rows(&path), (1, 2));
    remove(path);
}

#[test]
fn an_unsent_message_takes_everything_with_it() {
    let (mut db, path) = file_db("unsent");
    send_tour(&mut db, id(1), &[id(11)]);
    db.delete_message(id(1), 200).unwrap();
    assert_eq!(rows(&path), (0, 0));
    assert!(changed(&db).is_empty());
    assert_eq!(db.unsynced(None).unwrap().messages, 0);

    send_tour(&mut db, id(2), &[id(21)]);
    assert_eq!(db.clear_chat(chat(), 300).unwrap(), 1);
    assert_eq!(rows(&path), (0, 0));
    remove(path);
}

#[test]
fn a_received_message_takes_everything_with_it() {
    let (mut db, path) = file_db("received");
    receive_tour(&mut db, id(1), id(11));
    // Here already, and not at the server as the recipient knows it.
    db.put_message_file(&held(id(11), "file", 2)).unwrap();
    db.delete_message(id(1), 200).unwrap();
    assert_eq!(rows(&path), (0, 0));

    receive_tour(&mut db, id(2), id(21));
    let gone = SyncMessage {
        deleted: true,
        ..server_message(id(2), kim(), alex())
    };
    db.put_server_message(&gone, Some(1)).unwrap();
    assert_eq!(rows(&path), (0, 0));
    // A file that arrives late finds no message.
    not_found(db.put_message_file(&awaited(id(2), "points", 1)), id(2));
    remove(path);
}

#[test]
fn one_file_named_twice_stays() {
    let (mut db, path) = file_db("named-twice");
    receive_tour(&mut db, id(1), id(11));
    receive_tour(&mut db, id(2), id(21));
    assert_eq!(db.message_files_by_sha(&[2; 32]).unwrap().len(), 2);
    db.delete_message(id(1), 200).unwrap();
    assert!(db.message_file_named(&[2; 32]).unwrap());

    // Of another account on this device.
    db.with_scope(Scope::Owner(kim()), |db| {
        db.put_server_message(&server_message(id(2), kim(), alex()), None)?;
        db.put_message_file(&awaited(id(2), "points", 1))
    })
    .unwrap();
    db.delete_message(id(2), 200).unwrap();
    assert!(!db.message_file_named(&[2; 32]).unwrap());
    assert!(db.message_file_named(&[1; 32]).unwrap());
    assert!(db.message_files_by_sha(&[1; 32]).unwrap().is_empty());
    remove(path);
}

#[test]
fn retry_covers_refused_parts() {
    let (mut db, path) = file_db("retry");
    send_tour(&mut db, id(1), &[id(11), id(12)]);
    accept(&mut db, SyncKind::Message, id(1));
    db.set_message_part_problem(id(11), 1, "no_recipient")
        .unwrap();
    assert_eq!(changed(&db), [(SyncKind::MessagePart, id(12))]);
    let row = |db: &Storage| db.chat_messages(chat()).unwrap().remove(0);
    assert_eq!(row(&db).problem, None);
    assert_eq!(row(&db).part_problem.as_deref(), Some("no_recipient"));
    let last = db.chats().unwrap().remove(0).last;
    assert_eq!(last.part_problem.as_deref(), Some("no_recipient"));
    assert_eq!(db.sync_backlog().unwrap().problems, 1);

    db.retry_message(id(1)).unwrap();
    assert_eq!(row(&db).part_problem, None);
    // The accepted message itself is not sent again.
    assert_eq!(
        changed(&db),
        [
            (SyncKind::MessagePart, id(11)),
            (SyncKind::MessagePart, id(12))
        ]
    );
    assert_eq!(rev(&db, SyncKind::MessagePart, id(11)), 2);
    assert_eq!(rev(&db, SyncKind::MessagePart, id(12)), 1);

    db.set_message_part_problem(id(11), 2, "invalid").unwrap();
    accept(&mut db, SyncKind::MessagePart, id(11));
    assert_eq!(row(&db).part_problem, None);
    not_found(db.set_message_part_problem(id(99), 1, "invalid"), id(99));
    not_found(db.retry_message(id(99)), id(99));
    remove(path);
}

#[test]
fn a_part_without_its_message_is_not_stored() {
    let (mut db, path) = file_db("part-alone");
    not_found(
        db.put_server_message_part(&server_part(id(11), id(1)), None),
        id(1),
    );
    receive_tour(&mut db, id(1), id(11));

    // Like the message: only against the `rev` that was seen.
    let newer = SyncMessagePart {
        data_json: "{\"v\":2}".into(),
        ..server_part(id(11), id(1))
    };
    let put = |db: &mut Storage, seen| db.put_server_message_part(&newer, seen).unwrap();
    assert_eq!(put(&mut db, None), PutSynced::Changed);
    assert_eq!(put(&mut db, Some(7)), PutSynced::Changed);
    assert_eq!(put(&mut db, Some(1)), PutSynced::Done);
    assert_eq!(db.sync_message_part(id(11)).unwrap(), newer);
    let mark = db
        .sync_mark(SyncKind::MessagePart, id(11))
        .unwrap()
        .unwrap();
    assert_eq!((mark.rev, mark.synced_rev, mark.deleted), (2, 2, false));
    // One more comes after it.
    db.put_server_message_part(&server_part(id(5), id(1)), None)
        .unwrap();
    let parts = db.message_parts(id(1)).unwrap();
    assert_eq!(
        parts.iter().map(|p| p.id).collect::<Vec<_>>(),
        [id(11), id(5)]
    );

    db.delete_message(id(1), 200).unwrap();
    not_found(
        db.put_server_message_part(&server_part(id(11), id(1)), None),
        id(1),
    );
    assert_eq!(rows(&path), (0, 0));
    remove(path);
}

fn tour(db: &mut Storage) -> Uuid {
    let track = Track {
        name: Some("Tour".into()),
        activity: Some(Activity::Hike),
        segments: Vec::new(),
    };
    db.import_track(&track, Activity::Hike, &TourValues::empty(), 1_000)
        .unwrap()
}

#[test]
fn the_origin_survives_an_older_app() {
    let (mut db, path) = file_db("origin");
    let track = tour(&mut db);
    let record = db.track(track).unwrap();
    assert_eq!((record.taken_from, record.counts), (None, true));
    db.set_track_taken(track, "Kim", false).unwrap();
    assert_eq!(rev(&db, SyncKind::Track, track), 1);
    let here = db.sync_track(track).unwrap();
    assert_eq!(
        (here.taken_from.as_deref(), here.counts),
        (Some("Kim"), false)
    );

    let older = SyncTrack {
        name: Some("Renamed".into()),
        taken_from: None,
        counts: true,
        ..here.clone()
    };
    db.put_synced_track(&older, Some(1)).unwrap();
    for record in [
        db.track(track).unwrap(),
        db.list_tracks().unwrap().remove(0),
        db.readable_tracks().unwrap().remove(0),
    ] {
        assert_eq!(record.name.as_deref(), Some("Renamed"));
        assert_eq!(
            (record.taken_from.as_deref(), record.counts),
            (Some("Kim"), false)
        );
    }
    let other = SyncTrack {
        taken_from: Some("Kim B.".into()),
        counts: true,
        ..here.clone()
    };
    db.put_synced_track(&other, Some(1)).unwrap();
    let record = db.track(track).unwrap();
    assert_eq!(
        (record.taken_from.as_deref(), record.counts),
        (Some("Kim B."), true)
    );
    // One that only the server has.
    let new = SyncTrack { id: id(7), ..here };
    db.put_synced_track(&new, None).unwrap();
    let record = db.track(id(7)).unwrap();
    assert_eq!(
        (record.taken_from.as_deref(), record.counts),
        (Some("Kim"), false)
    );
    not_found(db.set_track_taken(id(99), "Kim", true), id(99));
    remove(path);
}

#[test]
fn a_taken_route_keeps_its_origin() {
    let (mut db, path) = file_db("route-origin");
    let route = id(5);
    assert_eq!(db.route_presence(route).unwrap(), Presence::Absent);
    let import = |db: &mut Storage| {
        db.import_route_with_id(route, "See", "hike", 5.0, None, "{}", Some("Kim"), 100)
    };
    import(&mut db).unwrap();
    assert!(import(&mut db).unwrap_err().is_refusal());
    assert_eq!(db.route_presence(route).unwrap(), Presence::Live);
    assert_eq!(changed(&db), [(SyncKind::Route, route)]);
    assert_eq!(db.route_plan(route).unwrap(), "{}");
    let origin = |db: &Storage| db.list_routes().unwrap()[0].taken_from.clone();
    assert_eq!(origin(&db).as_deref(), Some("Kim"));

    let older = SyncRoute {
        taken_from: None,
        ..db.sync_route(route).unwrap()
    };
    db.put_server_route(&older, Some(1)).unwrap();
    assert_eq!(origin(&db).as_deref(), Some("Kim"));
    let other = SyncRoute {
        taken_from: Some("Kim B.".into()),
        ..older.clone()
    };
    db.put_server_route(&other, Some(2)).unwrap();
    assert_eq!(origin(&db).as_deref(), Some("Kim B."));
    let new = SyncRoute { id: id(6), ..other };
    db.put_server_route(&new, None).unwrap();
    assert_eq!(
        db.sync_route(id(6)).unwrap().taken_from.as_deref(),
        Some("Kim B.")
    );

    db.with_scope(Scope::Owner(kim()), |db| {
        assert_eq!(db.route_presence(route).unwrap(), Presence::Absent);
        assert!(matches!(import(db), Err(StorageError::OtherOwner)));
    });
    db.delete_route(route, 200).unwrap();
    assert_eq!(db.route_presence(route).unwrap(), Presence::Deleted);
    remove(path);
}

#[test]
fn counts_is_a_local_change() {
    let (mut db, path) = file_db("counts");
    let track = tour(&mut db);
    db.set_track_taken(track, "Kim", false).unwrap();
    accept(&mut db, SyncKind::Track, track);
    assert!(changed(&db).is_empty());
    db.set_track_counts(track, true, 2_000).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Track, track)]);
    let record = db.track(track).unwrap();
    assert!(record.counts);
    assert_eq!((record.rev, record.updated_at_ms), (2, 2_000));
    assert_eq!(record.taken_from.as_deref(), Some("Kim"));
    not_found(db.set_track_counts(id(99), true, 2_000), id(99));
    remove(path);
}

#[test]
fn unsynced_counts_missing_files() {
    let (mut db, path) = file_db("unsynced");
    let unsynced = |db: &Storage| db.unsynced(None).unwrap().messages;
    send_tour(&mut db, id(1), &[id(11)]);
    assert_eq!(unsynced(&db), 1);
    accept(&mut db, SyncKind::Message, id(1));
    uploaded(&mut db, id(1), "points");
    assert_eq!(unsynced(&db), 1, "the part");
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.entries, backlog.uploads), (1, 0));
    accept(&mut db, SyncKind::MessagePart, id(11));
    assert_eq!(unsynced(&db), 1, "the file of the part");
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.entries, backlog.uploads), (0, 1));
    uploaded(&mut db, id(11), "file");
    assert_eq!(unsynced(&db), 0);

    // What others sent is theirs to bring to the server.
    receive_tour(&mut db, id(2), id(21));
    db.put_message_file(&MessageFile {
        at_server: false,
        ..awaited(id(21), "file", 2)
    })
    .unwrap();
    assert_eq!(unsynced(&db), 0);
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.downloads, backlog.elsewhere), (1, 1));

    let points = MessageFile {
        failed: true,
        ..awaited(id(2), "points", 1)
    };
    db.put_message_file(&points).unwrap();
    assert!(db.message_downloads().unwrap().is_empty());
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.downloads, backlog.problems), (0, 1));
    db.clear_failed_files().unwrap();
    assert_eq!(db.message_downloads().unwrap().len(), 1);
    assert_eq!(db.sync_backlog().unwrap().problems, 0);
    remove(path);
}

#[test]
fn removing_an_account_removes_its_files_only() {
    let (mut db, path) = file_db("remove-account");
    send_tour(&mut db, id(1), &[id(11)]);
    db.with_scope(Scope::Owner(kim()), |db| {
        db.put_server_message(&server_message(id(1), alex(), kim()), None)?;
        db.put_message_file(&awaited(id(1), "points", 1))?;
        db.put_server_message_part(&server_part(id(11), id(1)), None)
    })
    .unwrap();
    assert_eq!(rows(&path), (2, 3));
    db.purge_owner(alex()).unwrap();
    assert_eq!(rows(&path), (1, 1));
    assert!(!db.message_file_named(&[11; 32]).unwrap());
    db.set_scope(Scope::Owner(kim()));
    assert_eq!(db.message_parts(id(1)).unwrap().len(), 1);
    assert!(db.message_file(id(1), "points").unwrap().is_some());
    remove(path);
}

#[test]
fn a_part_not_sent_yet_keeps_naming_its_file() {
    let (mut db, path) = file_db("unsent-part-file");
    // A photo the server has already, and one only it has.
    let synced = MessageFile {
        at_server: true,
        ..held(id(11), "file", 11)
    };
    let part = |id, file| NewPart {
        id,
        data_json: "{}".into(),
        file: Some(file),
    };
    let parts = [
        part(id(11), synced),
        part(id(12), awaited(id(12), "file", 12)),
    ];
    db.add_message_with(&new_message(id(1)), &[], &parts)
        .unwrap();
    accept(&mut db, SyncKind::Message, id(1));
    db.delete_message(id(1), 200).unwrap();
    assert!(!db.release_sent().unwrap());
    // Sent without it, the recipient would get a photo without a picture.
    for part in [id(11), id(12)] {
        assert!(db.message_file(part, "file").unwrap().is_some());
    }
    accept(&mut db, SyncKind::MessagePart, id(11));
    accept(&mut db, SyncKind::MessagePart, id(12));
    assert!(db.release_sent().unwrap());
    assert_eq!(rows(&path), (0, 0));
    assert!(!db.release_sent().unwrap());
    remove(path);
}

#[test]
fn the_files_of_a_message_and_of_its_parts() {
    let (mut db, path) = file_db("files-of");
    send_tour(&mut db, id(1), &[id(11), id(12)]);
    send_tour(&mut db, id(2), &[id(21)]);
    let files = db.message_files_of(id(1)).unwrap();
    let items: Vec<Uuid> = files.iter().map(|f| f.item).collect();
    assert_eq!(items, [id(1), id(11), id(12)]);
    let named = |db: &Storage| db.message_file_shas().unwrap();
    let all = [1, 11, 12, 21].map(|sha| [sha; 32]);
    assert_eq!(named(&db), HashSet::from(all));
    db.set_scope(Scope::Owner(kim()));
    assert!(db.message_files_of(id(1)).unwrap().is_empty());
    assert!(named(&db).is_empty());
    remove(path);
}
