//! Synced items of a user in the SQLite database, without HTTP.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;

use core_sync::items::{Changes, FileRef, Item, PushOutcome, ServerItem, reason};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::accounts::{Accounts, Caller};
use zerogrid_server::db::Db;
use zerogrid_server::items::{CLOCK_AHEAD_MS, DATA_MAX, Items, ItemsError, PUSH_MAX};

const T: i64 = 1_800_000_000_000;

struct Setup {
    dir: TempDir,
    accounts: Accounts,
    items: Items,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let db: Arc<Db> = Db::open(&dir.path().join("data")).unwrap();
        Setup {
            dir,
            accounts: Accounts::new(db.clone()),
            items: Items::new(db),
        }
    }

    /// A user without password; items need no session.
    fn caller(&self, login: &str) -> Caller {
        self.accounts.add_user(login, login, T).unwrap();
        let user = self
            .accounts
            .users()
            .unwrap()
            .into_iter()
            .find(|row| row.user.login == login)
            .unwrap()
            .user;
        Caller {
            user,
            device: Uuid::now_v7(),
        }
    }

    fn database(&self) -> PathBuf {
        self.dir.path().join("data").join("zerogrid.sqlite")
    }

    fn push(&self, caller: &Caller, items: &[Item]) -> Vec<PushOutcome> {
        self.items.push(caller, items, T).unwrap().outcomes
    }

    fn push_one(&self, caller: &Caller, item: &Item) -> PushOutcome {
        self.push(caller, std::slice::from_ref(item)).remove(0)
    }

    fn changes(&self, caller: &Caller, since: i64) -> Changes {
        self.items.changes(caller, since, 0).unwrap()
    }
}

fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn tour(id: u128, at: i64) -> Item {
    Item {
        kind: "track".into(),
        id: Uuid::from_u128(id),
        parent: None,
        updated_at_ms: at,
        deleted: false,
        format: 1,
        data: json!({"name": "Round", "at": at}),
        files: vec![FileRef {
            role: "points".into(),
            sha256: sha(1),
            size: 10,
            present: false,
        }],
    }
}

fn photo(id: u128, parent: u128, at: i64) -> Item {
    Item {
        kind: "media".into(),
        id: Uuid::from_u128(id),
        parent: Some(Uuid::from_u128(parent)),
        updated_at_ms: at,
        deleted: false,
        format: 1,
        data: json!({"kind": "photo"}),
        files: vec![FileRef {
            role: "file".into(),
            sha256: sha(2),
            size: 20,
            present: false,
        }],
    }
}

fn accepted_seq(outcome: &PushOutcome) -> i64 {
    match outcome {
        PushOutcome::Accepted { seq, .. } => *seq,
        other => panic!("not accepted: {other:?}"),
    }
}

fn rejected(reason: &str) -> PushOutcome {
    PushOutcome::Rejected {
        reason: reason.into(),
    }
}

fn stale_current(outcome: PushOutcome) -> ServerItem {
    match outcome {
        PushOutcome::Stale { current } => current,
        other => panic!("not stale: {other:?}"),
    }
}

#[test]
fn new_item_gets_the_next_number() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let outcomes = setup.push(&alex, &[tour(1, T), tour(2, T)]);
    assert_eq!(accepted_seq(&outcomes[0]), 1);
    assert_eq!(accepted_seq(&outcomes[1]), 2);

    let all = setup.changes(&alex, 0);
    assert_eq!(all.items.len(), 2);
    assert_eq!(all.items[0].item, tour(1, T));
    assert_eq!(all.items[0].seq, 1);
    assert_eq!(all.items[1].item, tour(2, T));
    assert_eq!(all.next, 2);
    assert!(!all.more);

    let rest = setup.changes(&alex, 1);
    assert_eq!(rest.items.len(), 1);
    assert_eq!(rest.items[0].item.id, Uuid::from_u128(2));
    assert_eq!(rest.next, 2);
    assert!(!rest.more);

    let none = setup.changes(&alex, 2);
    assert!(none.items.is_empty());
    assert_eq!(none.next, 2);
    assert!(!none.more);
}

#[test]
fn later_change_wins() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.push_one(&alex, &tour(1, T));
    let mut later = tour(1, T + 1);
    later.data = json!({"name": "Renamed"});
    assert_eq!(accepted_seq(&setup.push_one(&alex, &later)), 2);
    let changes = setup.changes(&alex, 0);
    assert_eq!(changes.items.len(), 1);
    assert_eq!(changes.items[0].item, later);
    assert_eq!(changes.items[0].seq, 2);
}

#[test]
fn earlier_change_is_stale_with_the_current_state() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.push_one(&alex, &tour(1, T));
    let mut earlier = tour(1, T - 1);
    earlier.data = json!({"name": "Old"});
    let current = stale_current(setup.push_one(&alex, &earlier));
    assert_eq!(current.item, tour(1, T));
    assert_eq!(current.seq, 1);
    assert_eq!(setup.changes(&alex, 0).items[0].item, tour(1, T));
}

#[test]
fn same_time_same_content_is_accepted_without_a_new_number() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.push_one(&alex, &tour(1, T));
    let mut again = tour(1, T);
    again.files[0].present = true;
    assert_eq!(accepted_seq(&setup.push_one(&alex, &again)), 1);
    let changes = setup.changes(&alex, 0);
    assert_eq!(changes.next, 1);
    assert_eq!(changes.items.len(), 1);
    // The next new item still gets 2: nothing was used up.
    assert_eq!(accepted_seq(&setup.push_one(&alex, &tour(2, T))), 2);
}

#[test]
fn same_time_other_content_is_stale() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.push_one(&alex, &tour(1, T));
    let mut other = tour(1, T);
    other.data = json!({"name": "Other device"});
    let current = stale_current(setup.push_one(&alex, &other));
    assert_eq!(current.item, tour(1, T));
    assert_eq!(current.seq, 1);
}

#[test]
fn delete_wins_over_earlier_and_loses_to_later_edit() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.push_one(&alex, &tour(1, T));

    let mut delete = tour(1, T + 10);
    delete.deleted = true;
    assert_eq!(accepted_seq(&setup.push_one(&alex, &delete)), 2);
    assert!(setup.changes(&alex, 0).items[0].item.deleted);

    // An edit made before the deletion loses.
    let current = stale_current(setup.push_one(&alex, &tour(1, T + 5)));
    assert!(current.item.deleted);

    // An edit made after it brings the tour back.
    let later = tour(1, T + 20);
    assert_eq!(accepted_seq(&setup.push_one(&alex, &later)), 3);
    let back = &setup.changes(&alex, 0).items[0];
    assert!(!back.item.deleted);
    assert_eq!(back.item, later);

    // A deletion older than that edit loses.
    let mut old_delete = tour(1, T + 15);
    old_delete.deleted = true;
    assert!(
        !stale_current(setup.push_one(&alex, &old_delete))
            .item
            .deleted
    );
}

#[test]
fn deleted_item_keeps_no_data() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.push_one(&alex, &tour(1, T));
    let mut delete = tour(1, T + 1);
    delete.deleted = true;
    match setup.push_one(&alex, &delete) {
        PushOutcome::Accepted { files, .. } => assert!(files.is_empty()),
        other => panic!("not accepted: {other:?}"),
    }
    let stored = setup.changes(&alex, 0).items.remove(0).item;
    assert!(stored.deleted);
    assert_eq!(stored.kind, "track");
    assert_eq!(stored.updated_at_ms, T + 1);
    assert_eq!(stored.data, serde_json::Value::Null);
    assert!(stored.files.is_empty());
    // Sending the same deletion again is no change.
    assert_eq!(accepted_seq(&setup.push_one(&alex, &delete)), 2);
}

#[test]
fn clock_ahead_is_rejected() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let limit = tour(1, T + CLOCK_AHEAD_MS);
    assert_eq!(accepted_seq(&setup.push_one(&alex, &limit)), 1);
    let beyond = tour(2, T + CLOCK_AHEAD_MS + 1);
    assert_eq!(
        setup.push_one(&alex, &beyond),
        rejected(reason::CLOCK_AHEAD)
    );
    assert_eq!(setup.changes(&alex, 0).items.len(), 1);
}

#[test]
fn child_needs_its_parent() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let outcomes = setup.push(&alex, &[photo(11, 1, T), tour(1, T)]);
    assert_eq!(outcomes[0], rejected(reason::UNKNOWN_PARENT));
    assert_eq!(accepted_seq(&outcomes[1]), 1);

    let setup = Setup::new();
    let alex = setup.caller("alex");
    let outcomes = setup.push(&alex, &[tour(1, T), photo(11, 1, T)]);
    assert_eq!(accepted_seq(&outcomes[0]), 1);
    assert_eq!(accepted_seq(&outcomes[1]), 2);
}

#[test]
fn invalid_items() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.push_one(&alex, &tour(1, T));
    let invalid = rejected(reason::INVALID);

    let mut cases = Vec::new();
    for kind in ["", "Track", "tra-ck", &"a".repeat(33)] {
        let mut item = tour(2, T);
        item.kind = kind.into();
        cases.push((format!("kind {kind:?}"), item));
    }
    let mut item = tour(2, T);
    item.files = (0..9)
        .map(|n| FileRef {
            role: "file".into(),
            sha256: sha(n),
            size: 1,
            present: false,
        })
        .collect();
    cases.push(("nine files".into(), item));
    for role in ["", "Points", "po ints", &"r".repeat(17)] {
        let mut item = tour(2, T);
        item.files[0].role = role.into();
        cases.push((format!("role {role:?}"), item));
    }
    for sha256 in [
        "A".repeat(64),
        "a".repeat(63),
        "a".repeat(65),
        "g".repeat(64),
    ] {
        let mut item = tour(2, T);
        item.files[0].sha256 = sha256.clone();
        cases.push((format!("sha {sha256}"), item));
    }
    let mut item = tour(2, T);
    item.data = serde_json::Value::String("x".repeat(DATA_MAX));
    cases.push(("data too large".into(), item));
    let mut item = tour(1, T + 1);
    item.kind = "media".into();
    cases.push(("other kind for a known id".into(), item));

    for (name, item) in &cases {
        assert_eq!(setup.push_one(&alex, item), invalid, "{name}");
    }

    // The limits themselves are fine.
    let mut item = tour(3, T);
    item.kind = "a".repeat(32);
    item.files = (0..8)
        .map(|n| FileRef {
            role: "r".repeat(16),
            sha256: sha(n),
            size: 1,
            present: false,
        })
        .collect();
    // Two quotes around the text make the serialized content exactly DATA_MAX.
    item.data = serde_json::Value::String("x".repeat(DATA_MAX - 2));
    assert_eq!(accepted_seq(&setup.push_one(&alex, &item)), 2);
    assert_eq!(setup.changes(&alex, 0).items.len(), 2);
}

#[test]
fn too_many_items_in_one_push() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let items: Vec<Item> = (0..=PUSH_MAX as u128).map(|n| tour(n + 1, T)).collect();
    assert!(matches!(
        setup.items.push(&alex, &items, T),
        Err(ItemsError::TooMany)
    ));
    assert_eq!(setup.push(&alex, &items[..PUSH_MAX]).len(), PUSH_MAX);
}

#[test]
fn paging() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    for chunk in (0..450u128).collect::<Vec<_>>().chunks(PUSH_MAX) {
        let items: Vec<Item> = chunk.iter().map(|n| tour(n + 1, T)).collect();
        setup.push(&alex, &items);
    }
    let mut since = 0;
    let mut pages = Vec::new();
    loop {
        let page = setup.items.changes(&alex, since, 200).unwrap();
        pages.push((page.items.len(), page.more));
        if let Some(last) = page.items.last() {
            assert_eq!(page.next, last.seq);
        }
        since = page.next;
        if !page.more {
            break;
        }
    }
    assert_eq!(pages, [(200, true), (200, true), (50, false)]);
    assert_eq!(since, 450);

    // 0 is the default page; a limit above the most is cut to it (500 > 450).
    assert_eq!(setup.items.changes(&alex, 0, 0).unwrap().items.len(), 200);
    let all = setup.items.changes(&alex, 0, 10_000).unwrap();
    assert_eq!((all.items.len(), all.more), (450, false));
}

#[test]
fn users_are_apart() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let kim = setup.caller("kim");
    let outcomes = setup.push(&alex, &[tour(1, T), tour(2, T)]);
    assert_eq!(accepted_seq(&outcomes[0]), 1);
    assert!(setup.changes(&kim, 0).items.is_empty());

    // The same id at kim is a separate item with its own number.
    let mut theirs = tour(1, T - 5);
    theirs.data = json!({"name": "Kim's"});
    assert_eq!(accepted_seq(&setup.push_one(&kim, &theirs)), 1);
    let kims = setup.changes(&kim, 0);
    assert_eq!(kims.items.len(), 1);
    assert_eq!(kims.items[0].item, theirs);
    assert_eq!(setup.changes(&alex, 0).items[0].item, tour(1, T));

    // A parent of alex is no parent for kim.
    assert_eq!(
        setup.push_one(&kim, &photo(11, 1, T)),
        PushOutcome::Accepted {
            seq: 2,
            files: photo(11, 1, T).files
        }
    );
    assert_eq!(
        setup.push_one(&kim, &photo(12, 2, T)),
        rejected(reason::UNKNOWN_PARENT)
    );
    assert_eq!(setup.changes(&alex, 0).items.len(), 2);
}

#[test]
fn unknown_kind_is_kept() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let mut route = tour(1, T);
    route.kind = "route".into();
    route.format = 7;
    route.data = json!({"plan": [1, 2, 3]});
    assert_eq!(accepted_seq(&setup.push_one(&alex, &route)), 1);
    assert_eq!(setup.changes(&alex, 0).items[0].item, route);
}

/// `unneeded_since` of a file of `user`, `None` if the row or the value is missing.
fn unneeded_since(db: &Connection, user: Uuid, sha256: &str) -> Option<i64> {
    db.query_row(
        "SELECT unneeded_since FROM files WHERE user_id = ?1 AND sha256 = ?2",
        params![user, sha256],
        |r| r.get(0),
    )
    .optional()
    .unwrap()
    .flatten()
}

#[test]
fn files_of_a_deleted_tour_lose_their_item() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let db = Connection::open(setup.database()).unwrap();
    db.execute(
        "INSERT INTO files (user_id, sha256, size, complete_at) VALUES (?1, ?2, 20, ?3)",
        params![alex.user.id, sha(2), T - 100],
    )
    .unwrap();

    let outcomes = setup.push(&alex, &[tour(1, T), photo(11, 1, T)]);
    match &outcomes[1] {
        PushOutcome::Accepted { files, .. } => assert!(files[0].present),
        other => panic!("not accepted: {other:?}"),
    }
    let changes = setup.changes(&alex, 0);
    assert!(!changes.items[0].item.files[0].present);
    assert!(changes.items[1].item.files[0].present);
    assert_eq!(unneeded_since(&db, alex.user.id, &sha(2)), None);

    // The tour goes: its photo still lives, but its file has no living item.
    let mut delete = tour(1, T + 1);
    delete.deleted = true;
    setup.items.push(&alex, &[delete], T + 5).unwrap();
    assert_eq!(unneeded_since(&db, alex.user.id, &sha(2)), Some(T + 5));

    // Another change of the photo keeps the first time.
    let mut edited = photo(11, 1, T + 2);
    edited.data = json!({"kind": "photo", "text": "View"});
    setup.items.push(&alex, &[edited], T + 9).unwrap();
    assert_eq!(unneeded_since(&db, alex.user.id, &sha(2)), Some(T + 5));

    // The tour comes back, and so does the need for the file.
    setup.items.push(&alex, &[tour(1, T + 3)], T + 10).unwrap();
    assert_eq!(unneeded_since(&db, alex.user.id, &sha(2)), None);

    // The photo itself goes.
    let mut gone = photo(11, 1, T + 4);
    gone.deleted = true;
    setup.items.push(&alex, &[gone], T + 20).unwrap();
    assert_eq!(unneeded_since(&db, alex.user.id, &sha(2)), Some(T + 20));
}

#[test]
fn a_revived_tour_brings_its_children_again() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let kim = setup.caller("kim");
    setup.push(&alex, &[tour(1, T), photo(2, 1, T), photo(3, 1, T)]);
    setup.push(&kim, &[tour(1, T), photo(2, 1, T)]);
    let mut delete = tour(1, T + 10);
    delete.deleted = true;
    let deleted_at = accepted_seq(&setup.push_one(&alex, &delete));

    // An edit after the deletion brings the tour back, and its photos with it.
    let back = accepted_seq(&setup.push_one(&alex, &tour(1, T + 20)));
    let changes = setup.changes(&alex, deleted_at);
    let seqs: Vec<(Uuid, i64)> = changes.items.iter().map(|i| (i.item.id, i.seq)).collect();
    assert_eq!(
        seqs,
        vec![
            (Uuid::from_u128(1), back),
            (Uuid::from_u128(2), back + 1),
            (Uuid::from_u128(3), back + 2),
        ]
    );
    assert_eq!(changes.items[1].item, photo(2, 1, T));

    // A later edit of a live tour does not renumber them.
    let again = accepted_seq(&setup.push_one(&alex, &tour(1, T + 30)));
    let changes = setup.changes(&alex, back + 2);
    assert_eq!(changes.items.len(), 1);
    assert_eq!(changes.items[0].seq, again);

    // Nothing of another user moves.
    let theirs = setup.changes(&kim, 0);
    let seqs: Vec<i64> = theirs.items.iter().map(|i| i.seq).collect();
    assert_eq!(seqs, vec![1, 2]);
}
