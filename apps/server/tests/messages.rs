//! Messages between users: checked, stamped and copied to the other member.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;

use core_sync::chat::{call_line_id, chat_id};
use core_sync::content::CallOutcome;
use core_sync::items::{FileRef, Item, KIND_CHAT_STATE, KIND_MESSAGE, PushOutcome, reason};
use core_sync::wire::UserInfo;
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::accounts::{Accounts, Caller};
use zerogrid_server::chats::CallLine;
use zerogrid_server::db::Db;
use zerogrid_server::items::{Items, Pushed};

const T: i64 = 1_800_000_000_000;
const HOUR_MS: i64 = 3600 * 1000;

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

    fn push_at(&self, caller: &Caller, item: &Item, now_ms: i64) -> (PushOutcome, Pushed) {
        let mut pushed = self
            .items
            .push(caller, std::slice::from_ref(item), now_ms)
            .unwrap();
        (pushed.outcomes.remove(0), pushed)
    }

    fn push(&self, caller: &Caller, item: &Item) -> PushOutcome {
        self.push_at(caller, item, T).0
    }

    /// Everything of `caller`, in order.
    fn all(&self, caller: &Caller) -> Vec<Item> {
        self.items
            .changes(caller, 0, 0)
            .unwrap()
            .items
            .into_iter()
            .map(|i| i.item)
            .collect()
    }

    fn seqs(&self, caller: &Caller) -> Vec<i64> {
        self.items
            .changes(caller, 0, 0)
            .unwrap()
            .items
            .into_iter()
            .map(|i| i.seq)
            .collect()
    }

    fn count(&self, table: &str) -> i64 {
        let db = Connection::open(self.dir.path().join("data").join("zerogrid.sqlite")).unwrap();
        db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}

/// A message of `from` to `to` sent at `at`, as a device sends it.
fn message(id: u128, from: &Caller, to: &Caller, text: &str, at: i64) -> Item {
    let (from, to) = (from.user.id, to.user.id);
    Item {
        kind: KIND_MESSAGE.into(),
        id: Uuid::from_u128(id),
        parent: None,
        updated_at_ms: at,
        deleted: false,
        format: 1,
        data: json!({
            "chat": chat_id(from, to),
            "from": from,
            "peer": to,
            "sent_at_ms": at,
            "text": text,
            "attachment": null,
        }),
        files: Vec::new(),
    }
}

fn deletion(item: &Item, at: i64) -> Item {
    let mut item = item.clone();
    item.deleted = true;
    item.updated_at_ms = at;
    item
}

fn accepted_seq(outcome: &PushOutcome) -> i64 {
    match outcome {
        PushOutcome::Accepted { seq, files } => {
            assert!(files.is_empty());
            *seq
        }
        other => panic!("not accepted: {other:?}"),
    }
}

fn stale_current(outcome: PushOutcome) -> Item {
    match outcome {
        PushOutcome::Stale { current } => current.item,
        other => panic!("not stale: {other:?}"),
    }
}

fn rejected(reason: &str) -> PushOutcome {
    PushOutcome::Rejected {
        reason: reason.into(),
    }
}

fn server_at(item: &Item) -> Option<i64> {
    item.data["server_at_ms"].as_i64()
}

fn ids(callers: &[&Caller]) -> BTreeSet<Uuid> {
    callers.iter().map(|c| c.user.id).collect()
}

#[test]
fn a_message_reaches_the_other_member() {
    let setup = Setup::new();
    let (alex, kim, sam) = (
        setup.caller("alex"),
        setup.caller("kim"),
        setup.caller("sam"),
    );
    let sent = message(1, &alex, &kim, "Hallo Kim", T);

    let (outcome, pushed) = setup.push_at(&alex, &sent, T);

    assert_eq!(accepted_seq(&outcome), 1);
    assert_eq!(pushed.touched, ids(&[&alex, &kim]));
    let at_kim = setup.all(&kim);
    assert_eq!(at_kim.len(), 1);
    assert_eq!(at_kim[0].id, sent.id);
    assert_eq!(at_kim[0].data["text"], "Hallo Kim");
    assert_eq!(at_kim[0].data["from"], json!(alex.user.id));
    assert_eq!(server_at(&at_kim[0]), Some(T));
    let at_alex = setup.all(&alex);
    assert_eq!(at_alex.len(), 1);
    assert_eq!(server_at(&at_alex[0]), Some(T));
    assert_eq!(at_alex[0], at_kim[0]);
    assert!(setup.all(&sam).is_empty());
}

#[test]
fn a_repeated_send_distributes_once() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = message(1, &alex, &kim, "Hallo", T);
    let seq = accepted_seq(&setup.push(&alex, &sent));

    let (outcome, pushed) = setup.push_at(&alex, &sent, T + 5000);

    assert_eq!(accepted_seq(&outcome), seq);
    assert!(pushed.touched.is_empty());
    let at_kim = setup.all(&kim);
    assert_eq!(at_kim.len(), 1);
    assert_eq!(server_at(&at_kim[0]), Some(T));
    assert_eq!(server_at(&setup.all(&alex)[0]), Some(T));
}

#[test]
fn both_start_the_conversation() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));

    accepted_seq(&setup.push(&alex, &message(1, &alex, &kim, "Hallo Kim", T)));
    accepted_seq(&setup.push(&kim, &message(2, &kim, &alex, "Hallo Alex", T)));

    assert_eq!(setup.count("chats"), 1);
    assert_eq!(setup.count("chat_members"), 2);
    for caller in [&alex, &kim] {
        let found: BTreeSet<Uuid> = setup.all(caller).iter().map(|i| i.id).collect();
        assert_eq!(found, [1, 2].map(Uuid::from_u128).into());
    }
}

#[test]
fn server_time_never_runs_backwards() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    setup.push_at(&alex, &message(1, &alex, &kim, "eins", T), T);

    let (outcome, _) = setup.push_at(&kim, &message(2, &kim, &alex, "zwei", T), T - 1000);

    accepted_seq(&outcome);
    for caller in [&alex, &kim] {
        let second = setup
            .all(caller)
            .into_iter()
            .find(|i| i.id == Uuid::from_u128(2))
            .unwrap();
        assert_eq!(server_at(&second), Some(T + 1));
    }
}

#[test]
fn a_late_message_gets_the_time_of_arrival() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));

    accepted_seq(&setup.push(&alex, &message(1, &alex, &kim, "spät", T - HOUR_MS)));

    let at_kim = &setup.all(&kim)[0];
    assert_eq!(server_at(at_kim), Some(T));
    assert_eq!(at_kim.data["sent_at_ms"], json!(T - HOUR_MS));
    assert_eq!(at_kim.updated_at_ms, T - HOUR_MS);
}

#[test]
fn what_is_refused() {
    let setup = Setup::new();
    let (alex, kim, sam, gone) = (
        setup.caller("alex"),
        setup.caller("kim"),
        setup.caller("sam"),
        setup.caller("gone"),
    );
    setup.accounts.set_disabled("gone", true).unwrap();
    let nobody = Caller {
        user: UserInfo {
            id: Uuid::from_u128(77),
            login: "nobody".into(),
            display: "Nobody".into(),
        },
        device: Uuid::now_v7(),
    };
    let base = || message(1, &alex, &kim, "Hallo", T);
    let with_data = |change: &dyn Fn(&mut Value)| {
        let mut item = base();
        change(&mut item.data);
        item
    };
    let invalid: Vec<(&str, Item)> = vec![
        ("from", with_data(&|d| d["from"] = json!(kim.user.id))),
        (
            "chat",
            with_data(&|d| d["chat"] = json!(chat_id(alex.user.id, sam.user.id))),
        ),
        ("no peer", with_data(&|d| d["peer"] = Value::Null)),
        (
            "peer is me",
            with_data(&|d| {
                d["peer"] = json!(alex.user.id);
                d["chat"] = json!(chat_id(alex.user.id, alex.user.id));
            }),
        ),
        ("empty text", with_data(&|d| d["text"] = json!("  "))),
        (
            "long text",
            with_data(&|d| d["text"] = json!("a".repeat(4001))),
        ),
        (
            "attachment",
            with_data(&|d| d["attachment"] = json!({"kind": "photo"})),
        ),
        ("sent_at", with_data(&|d| d["sent_at_ms"] = json!(T - 1))),
        ("no text", with_data(&|d| d["text"] = Value::Null)),
        ("file", {
            let mut item = base();
            item.files.push(FileRef {
                role: "file".into(),
                sha256: "ab".repeat(32),
                size: 10,
                present: false,
            });
            item
        }),
        ("parent", {
            let mut item = base();
            item.parent = Some(Uuid::from_u128(1000));
            item
        }),
        ("format", {
            let mut item = base();
            item.format = 2;
            item
        }),
    ];
    for (what, item) in &invalid {
        assert_eq!(setup.push(&alex, item), rejected(reason::INVALID), "{what}");
    }
    for (what, to) in [("disabled", &gone), ("unknown", &nobody)] {
        let item = message(1, &alex, to, "Hallo", T);
        assert_eq!(
            setup.push(&alex, &item),
            rejected(reason::NO_RECIPIENT),
            "{what}"
        );
    }
    for table in ["items", "chats", "chat_members"] {
        assert_eq!(setup.count(table), 0, "{table}");
    }

    // A known conversation takes only its members.
    accepted_seq(&setup.push(&alex, &base()));
    let mut intruder = base();
    intruder.id = Uuid::from_u128(2);
    intruder.data["from"] = json!(sam.user.id);
    intruder.data["peer"] = json!(alex.user.id);
    assert_eq!(setup.push(&sam, &intruder), rejected(reason::INVALID));
    assert!(setup.all(&sam).is_empty());
    assert_eq!(setup.count("items"), 2);
    assert_eq!(setup.count("chats"), 1);
    assert_eq!(setup.count("chat_members"), 2);
}

#[test]
fn an_id_taken_at_the_recipient_is_refused() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let route = Item {
        kind: "route".into(),
        id: Uuid::from_u128(1),
        parent: None,
        updated_at_ms: T,
        deleted: false,
        format: 1,
        data: json!({"plan": []}),
        files: Vec::new(),
    };
    accepted_seq(&setup.push(&kim, &route));

    let outcome = setup.push(&alex, &message(1, &alex, &kim, "Hallo", T));

    assert_eq!(outcome, rejected(reason::INVALID));
    assert!(setup.all(&alex).is_empty());
    assert_eq!(setup.all(&kim), vec![route]);
    assert_eq!(setup.count("chats"), 0);
}

#[test]
fn deleting_is_only_mine() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = message(1, &alex, &kim, "Hallo", T);
    accepted_seq(&setup.push(&alex, &sent));
    let at_alex = setup.all(&alex);
    let alex_seqs = setup.seqs(&alex);
    assert_eq!(setup.all(&kim), at_alex);

    let (outcome, pushed) = setup.push_at(&kim, &deletion(&sent, T + 10), T + 10);

    accepted_seq(&outcome);
    assert_eq!(pushed.touched, ids(&[&kim]));
    let at_kim = setup.all(&kim);
    assert!(at_kim[0].deleted);
    assert_eq!(at_kim[0].data, Value::Null);
    assert_eq!(setup.all(&alex), at_alex);
    assert_eq!(setup.seqs(&alex), alex_seqs);

    accepted_seq(&setup.push(&alex, &deletion(&sent, T + 20)));
    assert!(setup.all(&alex)[0].deleted);
    assert_eq!(setup.all(&kim), at_kim);

    let again = stale_current(setup.push(&alex, &sent));
    assert!(again.deleted);
}

#[test]
fn a_never_sent_deleted_message_stays_mine() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let gone = deletion(&message(1, &alex, &kim, "Hallo", T), T);

    let (outcome, pushed) = setup.push_at(&alex, &gone, T);

    accepted_seq(&outcome);
    assert_eq!(pushed.touched, ids(&[&alex]));
    assert!(setup.all(&kim).is_empty());
    assert_eq!(setup.count("chats"), 0);
}

#[test]
fn a_message_cannot_be_edited() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    accepted_seq(&setup.push(&alex, &message(1, &alex, &kim, "Hallo", T)));
    let at_kim = setup.all(&kim);

    let edited = message(1, &alex, &kim, "Tschüss", T + 10);
    let current = stale_current(setup.push(&alex, &edited));

    assert_eq!(current.data["text"], "Hallo");
    assert_eq!(setup.all(&kim), at_kim);
}

#[test]
fn a_disabled_member_gets_nothing() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    accepted_seq(&setup.push(&alex, &message(1, &alex, &kim, "eins", T)));
    setup.accounts.set_disabled("kim", true).unwrap();
    let second = message(2, &alex, &kim, "zwei", T + 1);

    // Nobody left to read it: refused, and nothing is stored for anyone.
    let (outcome, pushed) = setup.push_at(&alex, &second, T + 1);

    assert_eq!(outcome, rejected(reason::NO_RECIPIENT));
    assert!(pushed.touched.is_empty());
    assert_eq!(setup.all(&kim).len(), 1);
    assert_eq!(setup.all(&alex).len(), 1);
    assert_eq!(setup.count("items"), 2);

    // Enabled again, the same message goes through to both.
    setup.accounts.set_disabled("kim", false).unwrap();
    let (outcome, pushed) = setup.push_at(&alex, &second, T + 2);

    accepted_seq(&outcome);
    assert_eq!(pushed.touched, ids(&[&alex, &kim]));
    assert_eq!(setup.all(&kim).len(), 2);
    assert_eq!(setup.all(&alex).len(), 2);
    assert_eq!(setup.all(&kim)[1].data["text"], "zwei");
}

#[test]
fn other_kinds_are_untouched() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    accepted_seq(&setup.push(&alex, &message(1, &alex, &kim, "Hallo", T)));
    let chat = chat_id(alex.user.id, kim.user.id);
    let track = Item {
        kind: "track".into(),
        id: Uuid::from_u128(2),
        parent: None,
        updated_at_ms: T,
        deleted: false,
        format: 1,
        data: json!({"name": "Runde", "chat": chat, "from": alex.user.id}),
        files: Vec::new(),
    };
    let state = Item {
        kind: KIND_CHAT_STATE.into(),
        id: Uuid::from_u128(3),
        parent: None,
        updated_at_ms: T,
        deleted: false,
        format: 1,
        data: json!({"chat": chat, "read_until_ms": T}),
        files: Vec::new(),
    };

    for item in [&track, &state] {
        let (outcome, pushed) = setup.push_at(&alex, item, T);
        accepted_seq(&outcome);
        assert_eq!(pushed.touched, ids(&[&alex]));
        assert_eq!(setup.all(&alex).last(), Some(item));
    }
    assert_eq!(setup.all(&kim).len(), 1);
}

/// How the call `id` of `caller` to `callee` ended.
fn call_line(id: u128, caller: &Caller, callee: &Caller) -> CallLine {
    CallLine {
        call: Uuid::from_u128(id),
        caller: caller.user.id,
        callee: callee.user.id,
        outcome: CallOutcome::Answered,
        duration_s: Some(272),
        began_at_ms: T - 300_000,
    }
}

#[test]
fn a_call_has_one_line() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    accepted_seq(&setup.push(&alex, &message(1, &alex, &kim, "vorher", T)));
    let line = call_line(7, &alex, &kim);

    let touched = setup.items.add_call_line(&line, T).unwrap();

    assert_eq!(touched, Some(vec![alex.user.id, kim.user.id]));
    assert_eq!(setup.items.add_call_line(&line, T + 5).unwrap(), None);
    let (at_alex, at_kim) = (setup.all(&alex), setup.all(&kim));
    assert_eq!((at_alex.len(), at_kim.len()), (2, 2));
    let entry = &at_kim[1];
    assert_eq!(&at_alex[1], entry);
    assert_eq!(entry.id, call_line_id(line.call));
    assert_eq!((entry.kind.as_str(), entry.format), (KIND_MESSAGE, 2));
    assert_eq!(entry.updated_at_ms, line.began_at_ms);
    assert_eq!(
        entry.data,
        json!({
            "chat": chat_id(alex.user.id, kim.user.id),
            "from": alex.user.id,
            "peer": kim.user.id,
            "sent_at_ms": line.began_at_ms,
            // After the message before it, though the clock did not move.
            "server_at_ms": T + 1,
            "text": "",
            "attachment": {
                "type": "call", "call": line.call, "outcome": "answered", "duration_s": 272,
            },
        })
    );
    // Deleted by one of them, it does not come back.
    setup.push(&kim, &deletion(entry, T + 10));
    assert_eq!(setup.items.add_call_line(&line, T + 20).unwrap(), None);
    assert!(setup.all(&kim)[1].deleted);
}

#[test]
fn a_first_call_opens_the_chat() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));

    let touched = setup.items.add_call_line(&call_line(7, &alex, &kim), T);

    assert!(touched.unwrap().is_some());
    assert_eq!(setup.count("chats"), 1);
    assert_eq!(setup.count("chat_members"), 2);
    assert_eq!(server_at(&setup.all(&kim)[0]), Some(T));
    // The conversation goes on like any other.
    accepted_seq(&setup.push(&kim, &message(1, &kim, &alex, "zurück", T)));
    assert_eq!(server_at(&setup.all(&alex)[1]), Some(T + 1));
}

#[test]
fn a_disabled_callee_gets_no_line() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let line = call_line(7, &alex, &kim);
    let gone = CallLine {
        callee: Uuid::from_u128(99),
        ..line
    };
    assert_eq!(setup.items.add_call_line(&gone, T).unwrap(), None);
    for login in ["kim", "alex"] {
        setup.accounts.set_disabled(login, true).unwrap();
        assert_eq!(setup.items.add_call_line(&line, T).unwrap(), None);
        setup.accounts.set_disabled(login, false).unwrap();
    }
    assert_eq!(setup.count("items"), 0);
    assert_eq!(setup.count("chats"), 0);
}

#[test]
fn a_device_cannot_write_a_call_line() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let mut forged = message(1, &alex, &kim, "", T);
    forged.format = 2;
    forged.data["attachment"] =
        json!({"type": "call", "call": Uuid::nil(), "outcome": "no_answer", "duration_s": null});

    assert_eq!(setup.push(&alex, &forged), rejected(reason::INVALID));
    assert_eq!(setup.count("items"), 0);
}
