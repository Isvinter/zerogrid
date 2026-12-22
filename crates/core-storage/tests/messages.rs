//! Contacts, messages and read marks: one copy of a message per account
//! under the same id, the order and "unread" by the server's time, and the
//! side of the synchronisation. Two accounts share one database file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::path::PathBuf;

use core_storage::{
    ContactRow, NewMessage, PutSynced, Scope, Storage, StorageError, SyncChatState, SyncKind,
    SyncMessage,
};
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

fn chris() -> Uuid {
    Uuid::from_u128(0xc3)
}

/// The conversation of alex and kim.
fn chat() -> Uuid {
    Uuid::from_u128(0xc0)
}

/// The read mark of alex in [`chat`].
fn state_id() -> Uuid {
    Uuid::from_u128(0x5a)
}

/// A storage in a throw-away folder that sees the entries of `alex`, and its file.
fn file_db(name: &str) -> (Storage, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-messages-{}-{name}",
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

/// How many rows of `table` there are, read past the storage.
fn rows(path: &PathBuf, table: &str) -> i64 {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

fn changed(db: &Storage) -> Vec<(SyncKind, Uuid)> {
    db.sync_changed(100, &HashSet::new()).unwrap()
}

fn accept(db: &mut Storage, kind: SyncKind, id: Uuid) {
    let rev = db.sync_mark(kind, id).unwrap().unwrap().rev;
    db.set_synced(kind, id, rev).unwrap();
}

/// A message of the scope's owner to kim in [`chat`].
fn send(db: &mut Storage, id: Uuid, sent_at_ms: i64) {
    db.add_message(&NewMessage {
        id,
        chat: chat(),
        peer: kim(),
        sent_at_ms,
        text: format!("text {id}"),
        attachment_json: None,
    })
    .unwrap();
}

/// The server's state of a message from `sender` to `peer` in [`chat`].
fn server_message(
    id: Uuid,
    sender: Uuid,
    peer: Uuid,
    sent_at_ms: i64,
    server_at_ms: Option<i64>,
) -> SyncMessage {
    SyncMessage {
        id,
        chat: chat(),
        sender,
        peer: Some(peer),
        sent_at_ms,
        server_at_ms,
        text: format!("text {id}"),
        attachment_json: None,
        updated_at_ms: sent_at_ms,
        deleted: false,
    }
}

/// A message from kim to alex that arrives at alex.
fn receive(db: &mut Storage, id: Uuid, sent_at_ms: i64, server_at_ms: i64) {
    let m = server_message(id, kim(), alex(), sent_at_ms, Some(server_at_ms));
    assert_eq!(db.put_server_message(&m, None).unwrap(), PutSynced::Done);
}

fn ids(db: &Storage) -> Vec<Uuid> {
    db.chat_messages(chat())
        .unwrap()
        .iter()
        .map(|m| m.id)
        .collect()
}

#[test]
fn the_same_message_lives_once_per_account() {
    let (mut db, path) = file_db("once-per-account");
    let id = Uuid::from_u128(1);
    send(&mut db, id, 100);
    let copy = server_message(id, alex(), kim(), 100, Some(10));
    let put = db.with_scope(Scope::Owner(kim()), |db| db.put_server_message(&copy, None));
    assert_eq!(put.unwrap(), PutSynced::Done);

    assert_eq!(rows(&path, "messages"), 2);
    let mine = db.chat_messages(chat()).unwrap();
    assert_eq!(mine.len(), 1);
    assert_eq!((mine[0].sender, mine[0].server_at_ms), (alex(), None));
    let theirs = db.with_scope(Scope::Owner(kim()), |db| db.chat_messages(chat()));
    let theirs = theirs.unwrap();
    assert_eq!(theirs.len(), 1);
    assert_eq!(
        (theirs[0].sender, theirs[0].server_at_ms),
        (alex(), Some(10))
    );

    db.delete_message(id, 200).unwrap();
    assert!(db.chat_messages(chat()).unwrap().is_empty());
    let theirs = db.with_scope(Scope::Owner(kim()), |db| db.chat_messages(chat()));
    assert_eq!(theirs.unwrap()[0].text, format!("text {id}"));
    let mark = db.with_scope(Scope::Owner(kim()), |db| {
        db.sync_mark(SyncKind::Message, id)
    });
    assert_eq!(mark.unwrap().unwrap().rev, 1);
    remove(path);
}

#[test]
fn order_follows_the_server_time() {
    let (mut db, path) = file_db("order");
    let (late, early, pending, tie) = (
        Uuid::from_u128(1),
        Uuid::from_u128(2),
        Uuid::from_u128(3),
        Uuid::from_u128(4),
    );
    // Sent first, accepted last.
    receive(&mut db, late, 100, 30);
    receive(&mut db, early, 900, 10);
    // Written long before, not accepted yet: at the end all the same.
    send(&mut db, pending, 50);
    // Accepted at the same time as `early`, written before it.
    receive(&mut db, tie, 800, 10);

    assert_eq!(ids(&db), [tie, early, late, pending]);
    let last = &db.chats().unwrap()[0].last;
    assert_eq!(last.id, pending);
    remove(path);
}

#[test]
fn unread_counts_others_after_the_mark() {
    let (mut db, path) = file_db("unread");
    receive(&mut db, Uuid::from_u128(1), 100, 10);
    receive(&mut db, Uuid::from_u128(2), 200, 20);
    send(&mut db, Uuid::from_u128(3), 300);
    let own = server_message(Uuid::from_u128(3), alex(), kim(), 300, Some(25));
    let rev = db
        .sync_mark(SyncKind::Message, own.id)
        .unwrap()
        .unwrap()
        .rev;
    db.put_server_message(&own, Some(rev)).unwrap();

    assert_eq!(db.unread_messages().unwrap(), 2);
    let chats = db.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(
        (chats[0].chat, chats[0].peer, chats[0].unread),
        (chat(), kim(), 2)
    );
    assert_eq!(chats[0].last.id, Uuid::from_u128(3));

    assert!(db.mark_chat_read(chat(), state_id(), 1_000).unwrap());
    assert_eq!(db.unread_messages().unwrap(), 0);
    let state = db.sync_chat_state(state_id()).unwrap();
    // The largest server time of the conversation, the own message's included.
    assert_eq!(
        (state.chat, state.read_until_ms, state.updated_at_ms),
        (chat(), 25, 1_000)
    );
    let rev = db
        .sync_mark(SyncKind::ChatState, state_id())
        .unwrap()
        .unwrap()
        .rev;
    assert!(!db.mark_chat_read(chat(), state_id(), 2_000).unwrap());
    let mark = db
        .sync_mark(SyncKind::ChatState, state_id())
        .unwrap()
        .unwrap();
    assert_eq!((mark.rev, mark.updated_at_ms), (rev, 1_000));

    // Written early, accepted before the mark: read.
    receive(&mut db, Uuid::from_u128(4), 50, 15);
    assert_eq!(db.unread_messages().unwrap(), 0);
    // Accepted after it.
    receive(&mut db, Uuid::from_u128(5), 60, 30);
    assert_eq!(db.unread_messages().unwrap(), 1);
    assert_eq!(db.chats().unwrap()[0].unread, 1);
    // Raised again, with `rev + 1`.
    assert!(db.mark_chat_read(chat(), state_id(), 3_000).unwrap());
    let mark = db
        .sync_mark(SyncKind::ChatState, state_id())
        .unwrap()
        .unwrap();
    assert_eq!((mark.rev, mark.updated_at_ms), (rev + 1, 3_000));
    assert_eq!(db.sync_chat_state(state_id()).unwrap().read_until_ms, 30);
    remove(path);
}

#[test]
fn a_server_state_never_lowers_the_mark() {
    let (mut db, path) = file_db("never-lower");
    receive(&mut db, Uuid::from_u128(1), 100, 20);
    db.mark_chat_read(chat(), state_id(), 1_000).unwrap();
    accept(&mut db, SyncKind::ChatState, state_id());
    let mark = |db: &Storage| {
        db.sync_mark(SyncKind::ChatState, state_id())
            .unwrap()
            .unwrap()
    };
    let rev = mark(&db).rev;

    // Lower than here: the mark here is kept and goes up again, later than the server's.
    let lower = SyncChatState {
        id: state_id(),
        chat: chat(),
        read_until_ms: 5,
        updated_at_ms: 2_000,
    };
    let put = db.put_server_chat_state(&lower, Some(rev)).unwrap();
    assert_eq!(put, PutSynced::Done);
    let state = db.sync_chat_state(state_id()).unwrap();
    assert_eq!((state.read_until_ms, state.updated_at_ms), (20, 2_001));
    assert_eq!((mark(&db).rev, mark(&db).synced_rev), (rev + 1, rev));
    assert_eq!(changed(&db), [(SyncKind::ChatState, state_id())]);

    // The server takes it and sends it back: nothing changes again.
    accept(&mut db, SyncKind::ChatState, state_id());
    let rev = mark(&db).rev;
    let equal = SyncChatState {
        read_until_ms: 20,
        updated_at_ms: 2_001,
        ..lower
    };
    assert_eq!(
        db.put_server_chat_state(&equal, Some(rev)).unwrap(),
        PutSynced::Done
    );
    assert_eq!(db.sync_chat_state(state_id()).unwrap(), equal);
    assert_eq!(mark(&db).rev, mark(&db).synced_rev);
    assert!(changed(&db).is_empty());

    // A higher one is taken; a state of another device is created.
    let higher = SyncChatState {
        read_until_ms: 40,
        updated_at_ms: 3_000,
        ..lower
    };
    db.put_server_chat_state(&higher, Some(mark(&db).rev))
        .unwrap();
    assert_eq!(db.sync_chat_state(state_id()).unwrap(), higher);
    assert!(changed(&db).is_empty());
    let other = SyncChatState {
        id: Uuid::from_u128(0x5b),
        chat: Uuid::from_u128(0xc1),
        read_until_ms: 7,
        updated_at_ms: 3_000,
    };
    assert_eq!(
        db.put_server_chat_state(&other, Some(1)).unwrap(),
        PutSynced::Changed
    );
    assert_eq!(
        db.put_server_chat_state(&other, None).unwrap(),
        PutSynced::Done
    );
    assert_eq!(db.sync_chat_state(other.id).unwrap(), other);
    assert!(changed(&db).is_empty());
    remove(path);
}

#[test]
fn a_read_mark_ahead_of_the_clock_is_restamped() {
    let (mut db, path) = file_db("mark-restamp");
    receive(&mut db, Uuid::from_u128(1), 100, 10);
    // Marked while the clock of this device was days ahead.
    db.mark_chat_read(chat(), state_id(), 9_000_000).unwrap();
    let rev = db
        .sync_mark(SyncKind::ChatState, state_id())
        .unwrap()
        .unwrap()
        .rev;
    // Changed meanwhile: left as it is.
    db.restamp_chat_state(state_id(), rev - 1, 1_000).unwrap();
    assert_eq!(
        db.sync_chat_state(state_id()).unwrap().updated_at_ms,
        9_000_000
    );

    db.restamp_chat_state(state_id(), rev, 1_000).unwrap();
    let state = db.sync_chat_state(state_id()).unwrap();
    assert_eq!((state.read_until_ms, state.updated_at_ms), (10, 1_000));
    // Still a change to send, at the same `rev`.
    let mark = db
        .sync_mark(SyncKind::ChatState, state_id())
        .unwrap()
        .unwrap();
    assert_eq!(mark.rev, rev);
    assert_eq!(changed(&db), [(SyncKind::ChatState, state_id())]);
    // Only the scope's owner's.
    db.set_scope(Scope::Owner(kim()));
    db.restamp_chat_state(state_id(), rev, 5).unwrap();
    db.set_scope(Scope::Owner(alex()));
    assert_eq!(db.sync_chat_state(state_id()).unwrap().updated_at_ms, 1_000);
    remove(path);
}

#[test]
fn a_read_mark_is_later_than_the_one_before() {
    let (mut db, path) = file_db("mark-later");
    receive(&mut db, Uuid::from_u128(1), 100, 10);
    db.mark_chat_read(chat(), state_id(), 1_000).unwrap();
    // Taken from a device whose clock is ahead of this one's.
    accept(&mut db, SyncKind::ChatState, state_id());
    let rev = db
        .sync_mark(SyncKind::ChatState, state_id())
        .unwrap()
        .unwrap()
        .rev;
    let ahead = SyncChatState {
        id: state_id(),
        chat: chat(),
        read_until_ms: 10,
        updated_at_ms: 9_000,
    };
    db.put_server_chat_state(&ahead, Some(rev)).unwrap();

    receive(&mut db, Uuid::from_u128(2), 200, 20);
    assert!(db.mark_chat_read(chat(), state_id(), 2_000).unwrap());
    let state = db.sync_chat_state(state_id()).unwrap();
    assert_eq!((state.read_until_ms, state.updated_at_ms), (20, 9_001));
    remove(path);
}

#[test]
fn server_time_arrives_for_an_own_message() {
    let (mut db, path) = file_db("server-time");
    let id = Uuid::from_u128(1);
    send(&mut db, id, 100);
    assert_eq!(changed(&db), [(SyncKind::Message, id)]);
    accept(&mut db, SyncKind::Message, id);
    assert!(changed(&db).is_empty());

    let rev = db.sync_mark(SyncKind::Message, id).unwrap().unwrap().rev;
    let stamped = server_message(id, alex(), kim(), 100, Some(70));
    assert_eq!(
        db.put_server_message(&stamped, Some(rev + 1)).unwrap(),
        PutSynced::Changed
    );
    assert_eq!(
        db.put_server_message(&stamped, Some(rev)).unwrap(),
        PutSynced::Done
    );
    assert_eq!(db.chat_messages(chat()).unwrap()[0].server_at_ms, Some(70));
    assert!(changed(&db).is_empty());
    assert_eq!(db.unsynced(None).unwrap().messages, 0);
    remove(path);
}

#[test]
fn deleted_stays_deleted() {
    let (mut db, path) = file_db("deleted-stays");
    let id = Uuid::from_u128(1);
    receive(&mut db, id, 100, 10);
    db.delete_message(id, 1_000).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Message, id)]);
    let mark = db.sync_mark(SyncKind::Message, id).unwrap().unwrap();
    assert!(mark.deleted);
    let gone = db.sync_message(id).unwrap();
    assert!(gone.deleted && gone.text.is_empty());

    // The server still has the live copy, at the rev this device holds.
    let live = server_message(id, kim(), alex(), 100, Some(10));
    assert_eq!(
        db.put_server_message(&live, Some(mark.rev)).unwrap(),
        PutSynced::Done
    );
    assert!(db.chat_messages(chat()).unwrap().is_empty());
    let after = db.sync_mark(SyncKind::Message, id).unwrap().unwrap();
    assert!(after.deleted);
    assert_eq!((after.rev, after.synced_rev), (mark.rev, mark.rev));
    assert!(changed(&db).is_empty());
    remove(path);
}

#[test]
fn a_deletion_is_later_than_the_message() {
    let (mut db, path) = file_db("deletion-later");
    // Sent by a device whose clock is ahead of this one's.
    let ahead = Uuid::from_u128(1);
    receive(&mut db, ahead, 5_000, 10);
    db.delete_message(ahead, 1_000).unwrap();
    assert_eq!(db.sync_message(ahead).unwrap().updated_at_ms, 5_001);

    let (one, two) = (Uuid::from_u128(2), Uuid::from_u128(3));
    receive(&mut db, one, 100, 20);
    receive(&mut db, two, 9_000, 30);
    assert_eq!(db.clear_chat(chat(), 2_000).unwrap(), 2);
    assert_eq!(db.sync_message(one).unwrap().updated_at_ms, 2_000);
    assert_eq!(db.sync_message(two).unwrap().updated_at_ms, 9_001);
    assert!(db.chats().unwrap().is_empty());
    assert_eq!(db.clear_chat(chat(), 3_000).unwrap(), 0);
    remove(path);
}

#[test]
fn changed_lists_messages_and_states() {
    let (mut db, path) = file_db("changed");
    receive(&mut db, Uuid::from_u128(1), 100, 10);
    let id = Uuid::from_u128(2);
    send(&mut db, id, 200);
    db.mark_chat_read(chat(), state_id(), 300).unwrap();

    assert_eq!(
        changed(&db),
        [(SyncKind::Message, id), (SyncKind::ChatState, state_id())]
    );
    assert_eq!(db.unsynced(None).unwrap().messages, 1);
    assert_eq!(db.sync_backlog().unwrap().entries, 2);

    let rev = db.sync_mark(SyncKind::Message, id).unwrap().unwrap().rev;
    db.set_message_problem(id, rev, "no_recipient").unwrap();
    assert_eq!(changed(&db), [(SyncKind::ChatState, state_id())]);
    let row = &db.chat_messages(chat()).unwrap()[1];
    assert_eq!(row.problem.as_deref(), Some("no_recipient"));
    assert_eq!(db.sync_backlog().unwrap().problems, 1);
    // Still not at the server.
    assert_eq!(db.unsynced(None).unwrap().messages, 1);

    db.retry_message(id).unwrap();
    assert_eq!(
        changed(&db),
        [(SyncKind::Message, id), (SyncKind::ChatState, state_id())]
    );
    assert_eq!(db.chat_messages(chat()).unwrap()[1].problem, None);
    assert_eq!(db.sync_backlog().unwrap().problems, 0);

    // Taken by the server: the problem is forgotten.
    db.set_message_problem(id, rev + 1, "no_recipient").unwrap();
    accept(&mut db, SyncKind::Message, id);
    accept(&mut db, SyncKind::ChatState, state_id());
    assert!(changed(&db).is_empty());
    assert_eq!(db.chat_messages(chat()).unwrap()[1].problem, None);
    assert_eq!(db.unsynced(None).unwrap().messages, 0);

    // A touched message goes up again.
    db.touch_synced(SyncKind::Message, id, 400).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Message, id)]);
    remove(path);
}

#[test]
fn a_deleted_unsent_message_is_never_sent() {
    let (mut db, path) = file_db("deleted-unsent");
    let id = Uuid::from_u128(1);
    send(&mut db, id, 100);
    db.delete_message(id, 200).unwrap();

    assert!(changed(&db).is_empty());
    assert_eq!(db.unsynced(None).unwrap().messages, 0);
    assert_eq!(db.sync_backlog().unwrap().entries, 0);
    remove(path);
}

#[test]
fn contacts_keep_those_who_left() {
    let (mut db, path) = file_db("contacts");
    let both = [(kim(), "Kim".to_string()), (chris(), "Chris".to_string())];
    assert!(db.set_contacts(&both).unwrap());
    assert!(!db.set_contacts(&both).unwrap());
    let contact = |id: Uuid, display: &str, listed: bool| ContactRow {
        id,
        display: display.into(),
        listed,
    };
    assert_eq!(
        db.contacts().unwrap(),
        [contact(chris(), "Chris", true), contact(kim(), "Kim", true)]
    );

    assert!(db.set_contacts(&[(kim(), "Kim B.".into())]).unwrap());
    assert_eq!(
        db.contacts().unwrap(),
        [
            contact(chris(), "Chris", false),
            contact(kim(), "Kim B.", true)
        ]
    );
    assert!(!db.set_contacts(&[(kim(), "Kim B.".into())]).unwrap());
    // Back again.
    assert!(db.set_contacts(&both).unwrap());
    assert!(db.contacts().unwrap().iter().all(|c| c.listed));

    // Per account.
    let kims = db.with_scope(Scope::Owner(kim()), |db| db.contacts());
    assert!(kims.unwrap().is_empty());
    remove(path);
}

#[test]
fn without_an_account_there_is_nothing() {
    let (mut db, path) = file_db("no-account");
    receive(&mut db, Uuid::from_u128(1), 100, 10);
    db.set_contacts(&[(kim(), "Kim".into())]).unwrap();
    db.mark_chat_read(chat(), state_id(), 1_000).unwrap();

    for scope in [Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert!(db.contacts().unwrap().is_empty(), "{scope:?}");
        assert!(db.chats().unwrap().is_empty(), "{scope:?}");
        assert!(db.chat_messages(chat()).unwrap().is_empty(), "{scope:?}");
        assert_eq!(db.unread_messages().unwrap(), 0, "{scope:?}");
        assert!(changed(&db).is_empty(), "{scope:?}");
        assert_eq!(db.unsynced(None).unwrap().messages, 0, "{scope:?}");
        let new = NewMessage {
            id: Uuid::from_u128(9),
            chat: chat(),
            peer: kim(),
            sent_at_ms: 100,
            text: "Hallo".into(),
            attachment_json: None,
        };
        assert!(matches!(db.add_message(&new), Err(StorageError::NoOwner)));
        assert!(matches!(
            db.set_contacts(&[(kim(), "Kim".into())]),
            Err(StorageError::NoOwner)
        ));
        assert!(matches!(
            db.mark_chat_read(chat(), state_id(), 2_000),
            Err(StorageError::NoOwner)
        ));
        let m = server_message(Uuid::from_u128(8), kim(), alex(), 100, Some(20));
        assert!(matches!(
            db.put_server_message(&m, None),
            Err(StorageError::NoOwner)
        ));
    }
    assert_eq!(rows(&path, "messages"), 1);
    remove(path);
}

#[test]
fn removing_an_account_removes_its_messages_only() {
    let (mut db, path) = file_db("remove-account");
    let fill = |db: &mut Storage, peer: Uuid| {
        db.set_contacts(&[(peer, "Peer".into())]).unwrap();
        let id = Uuid::from_u128(1);
        let m = server_message(id, peer, alex(), 100, Some(10));
        db.put_server_message(&m, None).unwrap();
        db.mark_chat_read(chat(), state_id(), 1_000)
    };
    fill(&mut db, kim()).unwrap();
    let kims = db.with_scope(Scope::Owner(kim()), |db| {
        let state = Uuid::from_u128(0x5b);
        db.set_contacts(&[(alex(), "Alex".into())])?;
        db.put_server_message(
            &server_message(Uuid::from_u128(1), alex(), kim(), 100, Some(10)),
            None,
        )?;
        db.mark_chat_read(chat(), state, 1_000)
    });
    assert!(kims.unwrap());

    db.purge_owner(alex()).unwrap();
    assert!(db.contacts().unwrap().is_empty());
    assert!(db.chats().unwrap().is_empty());
    assert!(
        db.sync_mark(SyncKind::ChatState, state_id())
            .unwrap()
            .is_none()
    );
    assert_eq!(
        (
            rows(&path, "contacts"),
            rows(&path, "messages"),
            rows(&path, "chat_states")
        ),
        (1, 1, 1)
    );
    db.set_scope(Scope::Owner(kim()));
    assert_eq!(db.contacts().unwrap().len(), 1);
    assert_eq!(db.chat_messages(chat()).unwrap().len(), 1);
    remove(path);
}

#[test]
fn live_messages_of_others_only() {
    let (mut db, path) = file_db("live-messages");
    let live = r#"{"type":"live","share":"00000000-0000-0000-0000-000000000001"}"#;
    let receive = |db: &mut Storage, id: u128, sender, sent_at, server_at, json: Option<&str>| {
        let message = SyncMessage {
            attachment_json: json.map(str::to_owned),
            ..server_message(Uuid::from_u128(id), sender, alex(), sent_at, server_at)
        };
        db.put_server_message(&message, None).unwrap();
    };
    // Accepted too early; its sender's clock is ahead.
    receive(&mut db, 1, kim(), 9_000, Some(99), Some(live));
    // In the order of the server, though written the other way round.
    receive(&mut db, 2, kim(), 50, Some(101), Some(live));
    receive(&mut db, 3, chris(), 40, Some(100), Some(live));
    // Text, something else that only names it, and what is no JSON.
    receive(&mut db, 4, kim(), 200, Some(200), None);
    let point = r#"{"type":"point","lat":1.0,"lon":2.0,"name":"live"}"#;
    receive(&mut db, 5, kim(), 200, Some(200), Some(point));
    receive(&mut db, 6, kim(), 200, Some(200), Some("live"));
    // Deleted here, and an own one.
    receive(&mut db, 7, kim(), 200, Some(200), Some(live));
    db.delete_message(Uuid::from_u128(7), 300).unwrap();
    db.add_message(&NewMessage {
        id: Uuid::from_u128(8),
        chat: chat(),
        peer: kim(),
        sent_at_ms: 200,
        text: String::new(),
        attachment_json: Some(live.into()),
    })
    .unwrap();

    let found = |db: &Storage| -> Vec<u128> {
        let rows = db.live_messages(100).unwrap().into_iter();
        rows.map(|row| row.id.as_u128()).collect()
    };
    assert_eq!(found(&db), [3, 2]);
    for scope in [Scope::Owner(kim()), Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert!(found(&db).is_empty(), "{scope:?}");
    }
    remove(path);
}

/// The line of a call that ended with `outcome`, from `sender` to `peer`.
fn call_line(id: u128, sender: Uuid, peer: Uuid, outcome: &str) -> SyncMessage {
    let json = format!(r#"{{"type":"call","outcome":"{outcome}","duration_s":null}}"#);
    SyncMessage {
        attachment_json: Some(json),
        text: String::new(),
        ..server_message(Uuid::from_u128(id), sender, peer, 100, Some(id as i64))
    }
}

const OUTCOMES: [&str; 6] = [
    "answered",
    "no_answer",
    "declined",
    "busy",
    "cancelled",
    "failed",
];

#[test]
fn only_missed_calls_are_unread() {
    let (mut db, path) = file_db("missed-calls");
    for (id, outcome) in (1u128..).zip(OUTCOMES) {
        let line = call_line(id, kim(), alex(), outcome);
        db.put_server_message(&line, None).unwrap();
    }
    assert_eq!(db.unread_messages().unwrap(), 3);
    assert_eq!(db.chats().unwrap()[0].unread, 3);
    // What is no JSON counts as before.
    let broken = SyncMessage {
        attachment_json: Some("call".into()),
        ..server_message(Uuid::from_u128(9), kim(), alex(), 100, Some(9))
    };
    db.put_server_message(&broken, None).unwrap();
    assert_eq!(db.unread_messages().unwrap(), 4);
    remove(path);
}

#[test]
fn own_call_lines_are_read() {
    let (mut db, path) = file_db("own-calls");
    for (id, outcome) in (1u128..).zip(OUTCOMES) {
        let line = call_line(id, alex(), kim(), outcome);
        db.put_server_message(&line, None).unwrap();
    }
    assert_eq!(db.chats().unwrap().len(), 1);
    assert_eq!(db.unread_messages().unwrap(), 0);
    remove(path);
}
