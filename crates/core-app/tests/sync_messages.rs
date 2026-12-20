//! Messages between users through the synchronisation: alex (a Trail `a`
//! and a Base `b`) and kim (a Base `one` and a Trail `two`) at the same real
//! test server, rounds run by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::open_with;
use common::sync::{Account, PASSWORD, World, now_ms, quiet};
use core_app::testing::SyncTiming;
use core_app::{
    App, AppError, AppListener, ChatSummary, MessageState, RecordingStatus, SignIn, SyncPhase,
    SyncStatus,
};
use core_location::{Fix, SourceStatus};
use core_storage::{SyncKind, Unsynced};
use core_sync::chat::{chat_id, chat_state_id};
use core_sync::content::{GearData, MESSAGE_TEXT_FORMAT, MessageData};
use core_sync::items::{Item, KIND_CHAT_STATE, KIND_GEAR, KIND_MESSAGE, PushOutcome};
use core_sync::sync_client::SyncClient;
use uuid::Uuid;

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Runde</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

/// alex's world with kim as the second account.
fn chat(name: &str) -> (World, Account) {
    let world = World::new(name);
    let kim = world.second_account("kim", "Kim");
    (world, kim)
}

/// Rounds of alex's Base and kim's Base: afterwards both know the other.
fn know_each_other(world: &World, kim: &Account) {
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
}

/// The ids of the messages of the conversation with `peer`, in its order.
fn ids(app: &App, peer: Uuid) -> Vec<Uuid> {
    let messages = app.chat_messages(peer).unwrap();
    messages.iter().map(|m| m.id).collect()
}

fn state_of(app: &App, peer: Uuid, id: Uuid) -> MessageState {
    let messages = app.chat_messages(peer).unwrap();
    messages.into_iter().find(|m| m.id == id).unwrap().state
}

fn unread(app: &App) -> u32 {
    app.unread_messages().unwrap()
}

/// Whether the requests after `start` sent entries to the server.
fn pushed_since(world: &World, start: usize) -> bool {
    let requests = world.requests_since(start);
    requests
        .iter()
        .any(|l| l.contains("POST /api/v1/sync/items"))
}

fn later() {
    std::thread::sleep(Duration::from_millis(5));
}

#[test]
fn a_message_arrives() {
    let (world, kim) = chat("msg-arrives");
    let alex = world.user;
    know_each_other(&world, &kim);
    let seen = |app: &App| {
        let contacts = app.contacts().unwrap();
        let seen = contacts.into_iter().map(|c| (c.id, c.name, c.listed));
        seen.collect::<Vec<_>>()
    };
    assert_eq!(seen(&world.b), [(kim.user, "Kim".to_owned(), true)]);
    assert_eq!(seen(&kim.one), [(alex, "Alex".to_owned(), true)]);

    let id = world.b.send_message(kim.user, "  Hallo Kim  ").unwrap();
    let mine = world.b.chat_messages(kim.user).unwrap();
    assert_eq!(mine.len(), 1);
    assert_eq!((mine[0].id, mine[0].text.as_str()), (id, "Hallo Kim"));
    assert!(mine[0].from_me);
    assert_eq!(mine[0].state, MessageState::Pending);
    assert_eq!(world.b.account_unsynced().unwrap().messages, 1);

    let report = world.round(&world.b);
    assert_eq!(report.pushed, 1, "{report:?}");
    // Accepted, but its time at the server comes with the next pull.
    assert_eq!(state_of(&world.b, kim.user, id), MessageState::Pending);
    assert_eq!(world.b.account_unsynced().unwrap(), Unsynced::default());
    world.round_of(&kim.one, kim.user);
    let theirs = kim.one.chat_messages(alex).unwrap();
    assert_eq!(theirs.len(), 1);
    assert_eq!((theirs[0].id, theirs[0].text.as_str()), (id, "Hallo Kim"));
    assert!(!theirs[0].from_me);
    assert_eq!(theirs[0].state, MessageState::Sent);
    assert_eq!(theirs[0].sent_at_ms, mine[0].sent_at_ms);
    assert_eq!(
        kim.one.chats().unwrap(),
        [ChatSummary {
            peer: alex,
            name: "Alex".into(),
            last_text: "Hallo Kim".into(),
            last_attachment: None,
            last_at_ms: mine[0].sent_at_ms,
            last_from_me: false,
            unread: 1,
        }]
    );
    assert_eq!(unread(&kim.one), 1);

    world.round(&world.b);
    assert_eq!(state_of(&world.b, kim.user, id), MessageState::Sent);
    let chats = world.b.chats().unwrap();
    assert_eq!((chats[0].peer, chats[0].unread), (kim.user, 0));
    assert!(chats[0].last_from_me);
    assert_eq!(unread(&world.b), 0);
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn read_marks_travel_between_own_devices() {
    let (world, kim) = chat("msg-read");
    let alex = world.user;
    know_each_other(&world, &kim);
    world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    world.round_of(&kim.two, kim.user);
    assert_eq!((unread(&kim.one), unread(&kim.two)), (1, 1));

    kim.one.mark_chat_read(alex).unwrap();
    assert_eq!(unread(&kim.one), 0);
    let report = world.round_of(&kim.one, kim.user);
    assert_eq!(report.pushed, 1, "{report:?}");
    world.round_of(&kim.two, kim.user);
    assert_eq!(unread(&kim.two), 0);
    assert_eq!(kim.two.chats().unwrap()[0].unread, 0);
    // `one` takes back what it sent once; then there is nothing more to say.
    assert_eq!(world.round_of(&kim.one, kim.user).pushed, 0);
    kim.one.mark_chat_read(alex).unwrap();
    assert_eq!(world.round_of(&kim.one, kim.user), quiet());

    // alex hears nothing of kim's read mark.
    world.round(&world.b);
    world.round(&world.a);
    let items = world.server_items();
    assert!(items.iter().all(|i| i.item.kind != KIND_CHAT_STATE));
}

#[test]
fn written_offline_arrives_unread_at_the_end() {
    let (world, kim) = chat("msg-offline");
    let alex = world.user;
    know_each_other(&world, &kim);
    world.round(&world.a);
    // On alex's Trail, which then has no round for a while.
    let first = world.a.send_message(kim.user, "eins").unwrap();
    later();
    let second = kim.one.send_message(alex, "zwei").unwrap();
    world.round_of(&kim.one, kim.user);
    world.round(&world.b);
    let third = world.b.send_message(kim.user, "drei").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    kim.one.mark_chat_read(alex).unwrap();
    world.round_of(&kim.one, kim.user);
    assert_eq!(unread(&kim.one), 0);
    assert_eq!(ids(&kim.one, alex), [second, third]);

    world.round(&world.a);
    world.round_of(&kim.one, kim.user);
    assert_eq!(ids(&kim.one, alex), [second, third, first]);
    let chats = kim.one.chats().unwrap();
    assert_eq!((chats[0].last_text.as_str(), chats[0].unread), ("eins", 1));
    world.round(&world.b);
    assert_eq!(ids(&world.b, kim.user), [second, third, first]);
    assert_eq!(ids(&world.a, kim.user), [second, third, first]);
}

#[test]
fn a_lost_answer_does_not_double() {
    let (world, kim) = chat("msg-lost");
    let alex = world.user;
    know_each_other(&world, &kim);
    let id = world.b.send_message(kim.user, "Hallo").unwrap();
    let mine = &world.b.chat_messages(kim.user).unwrap()[0];
    // Taken by the server, but the answer never reached `b`.
    let data = MessageData {
        chat: chat_id(alex, kim.user),
        from: alex,
        peer: Some(kim.user),
        sent_at_ms: mine.sent_at_ms,
        server_at_ms: None,
        text: "Hallo".into(),
        attachment: None,
    };
    let item = Item {
        kind: KIND_MESSAGE.into(),
        id,
        parent: None,
        updated_at_ms: mine.sent_at_ms,
        deleted: false,
        format: MESSAGE_TEXT_FORMAT,
        data: serde_json::to_value(data).unwrap(),
        files: Vec::new(),
    };
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));

    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert_eq!(ids(&kim.one, alex), [id]);
    assert_eq!(state_of(&world.b, kim.user, id), MessageState::Sent);
    let backlog = world.b.sync_status().unwrap().backlog;
    assert_eq!((backlog.entries, backlog.problems), (0, 0), "{backlog:?}");
    let start = world.server.log_lines().len();
    assert_eq!(world.round(&world.b), quiet());
    assert!(!pushed_since(&world, start));
    assert_eq!(world.round_of(&kim.one, kim.user), quiet());
    assert_eq!(ids(&kim.one, alex), [id]);
}

#[test]
fn both_write_first() {
    let (world, kim) = chat("msg-both");
    let alex = world.user;
    know_each_other(&world, &kim);
    let from_alex = world.b.send_message(kim.user, "von Alex").unwrap();
    let from_kim = kim.one.send_message(alex, "von Kim").unwrap();
    for _ in 0..2 {
        world.round(&world.b);
        world.round_of(&kim.one, kim.user);
    }
    let order = ids(&world.b, kim.user);
    assert_eq!(order.len(), 2);
    assert!(order.contains(&from_alex) && order.contains(&from_kim));
    assert_eq!(ids(&kim.one, alex), order);
    assert_eq!(world.b.chats().unwrap().len(), 1);
    assert_eq!(kim.one.chats().unwrap().len(), 1);
    for (app, peer) in [(&world.b, kim.user), (&kim.one, alex)] {
        let messages = app.chat_messages(peer).unwrap();
        assert!(messages.iter().all(|m| m.state == MessageState::Sent));
    }
}

#[test]
fn delete_is_local_to_the_account() {
    let (world, kim) = chat("msg-delete");
    let alex = world.user;
    know_each_other(&world, &kim);
    let first = world.b.send_message(kim.user, "eins").unwrap();
    let second = world.b.send_message(kim.user, "zwei").unwrap();
    let all = |world: &World, kim: &Account| {
        world.round(&world.b);
        world.round(&world.a);
        world.round_of(&kim.one, kim.user);
        world.round_of(&kim.two, kim.user);
    };
    all(&world, &kim);
    assert_eq!(ids(&kim.two, alex), [first, second]);

    kim.one.delete_message(first).unwrap();
    assert_eq!(ids(&kim.one, alex), [second]);
    for _ in 0..2 {
        all(&world, &kim);
        assert_eq!(ids(&kim.one, alex), [second]);
        assert_eq!(ids(&kim.two, alex), [second]);
        assert_eq!(ids(&world.b, kim.user), [first, second]);
        assert_eq!(ids(&world.a, kim.user), [first, second]);
    }

    world.b.clear_chat(kim.user).unwrap();
    assert!(world.b.chats().unwrap().is_empty());
    for _ in 0..2 {
        all(&world, &kim);
        assert!(ids(&world.b, kim.user).is_empty());
        assert!(ids(&world.a, kim.user).is_empty());
        assert!(world.a.chats().unwrap().is_empty());
        assert_eq!(ids(&kim.one, alex), [second]);
        assert_eq!(ids(&kim.two, alex), [second]);
    }
    assert!(world.server_item(first).unwrap().deleted);
    assert!(world.server_item(second).unwrap().deleted);
}

#[test]
fn a_local_deletion_wins_over_the_server_state_coming_again() {
    let (world, kim) = chat("msg-deletion-wins");
    let alex = world.user;
    know_each_other(&world, &kim);
    let id = world.b.send_message(kim.user, "Hallo").unwrap();
    // Accepted, its time at the server not here yet.
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    world.b.delete_message(id).unwrap();
    // The next pull brings the server's state of it before the deletion goes up.
    world.round(&world.b);
    assert!(ids(&world.b, kim.user).is_empty());
    assert!(world.server_item(id).unwrap().deleted);
    // It takes back its deletion once.
    assert_eq!(world.round(&world.b).pushed, 0);
    assert_eq!(world.round(&world.b), quiet());

    // The same for a received one, when the whole stream comes again.
    kim.one.delete_message(id).unwrap();
    let mut storage = World::storage(&world.dir.join("kim/one"), kim.user);
    let mut row = storage.account(kim.user).unwrap().unwrap();
    row.cursor = 0;
    storage.save_account(&row).unwrap();
    world.round_of(&kim.one, kim.user);
    assert!(ids(&kim.one, alex).is_empty());
    world.round_of(&kim.two, kim.user);
    assert!(ids(&kim.two, alex).is_empty());
}

#[test]
fn a_refused_message_can_be_retried_or_deleted() {
    let (world, kim) = chat("msg-refused");
    let alex = world.user;
    know_each_other(&world, &kim);
    let accounts = world.server.accounts().unwrap();
    accounts.set_disabled("kim", true).unwrap();

    let refused = world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    let failed = MessageState::Failed {
        reason: "no_recipient".into(),
    };
    assert_eq!(state_of(&world.b, kim.user, refused), failed);
    assert_eq!(world.b.sync_status().unwrap().backlog.problems, 1);
    let start = world.server.log_lines().len();
    assert_eq!(world.round(&world.b).pushed, 0);
    assert!(!pushed_since(&world, start));
    assert_eq!(state_of(&world.b, kim.user, refused), failed);

    // Deleted instead: nothing goes to the server.
    let dropped = world.b.send_message(kim.user, "Noch eins").unwrap();
    world.round(&world.b);
    assert_eq!(state_of(&world.b, kim.user, dropped), failed);
    world.b.delete_message(dropped).unwrap();
    assert_eq!(ids(&world.b, kim.user), [refused]);
    let start = world.server.log_lines().len();
    world.round(&world.b);
    assert!(!pushed_since(&world, start));
    assert_eq!(world.server_item(dropped), None);

    accounts.set_disabled("kim", false).unwrap();
    world.b.retry_message(refused).unwrap();
    assert_eq!(state_of(&world.b, kim.user, refused), MessageState::Pending);
    assert_eq!(world.round(&world.b).pushed, 1);
    world.round_of(&kim.one, kim.user);
    assert_eq!(ids(&kim.one, alex), [refused]);
    world.round(&world.b);
    assert_eq!(state_of(&world.b, kim.user, refused), MessageState::Sent);
    assert_eq!(world.b.sync_status().unwrap().backlog.problems, 0);
}

#[test]
fn a_message_to_a_disabled_member_of_a_conversation_is_refused() {
    let (world, kim) = chat("msg-refused-known");
    let alex = world.user;
    know_each_other(&world, &kim);
    let first = world.b.send_message(kim.user, "eins").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert_eq!(ids(&kim.one, alex), [first]);
    let accounts = world.server.accounts().unwrap();
    accounts.set_disabled("kim", true).unwrap();

    let second = world.b.send_message(kim.user, "zwei").unwrap();
    world.round(&world.b);
    let failed = MessageState::Failed {
        reason: "no_recipient".into(),
    };
    assert_eq!(state_of(&world.b, kim.user, second), failed);
    assert_eq!(world.server_item(second), None);

    accounts.set_disabled("kim", false).unwrap();
    world.b.retry_message(second).unwrap();
    assert_eq!(world.round(&world.b).pushed, 1);
    world.round_of(&kim.one, kim.user);
    assert_eq!(ids(&kim.one, alex), [first, second]);
    world.round(&world.b);
    assert_eq!(state_of(&world.b, kim.user, second), MessageState::Sent);
}

/// kim's read mark in the conversation with alex, as `one` holds it: its
/// time, and whether it waits to be sent.
fn kims_mark(world: &World, kim: &Account) -> (i64, bool) {
    let storage = World::storage(&world.dir.join("kim/one"), kim.user);
    let chat = chat_id(world.user, kim.user);
    let id = chat_state_id(kim.user, chat);
    let mark = storage.sync_mark(SyncKind::ChatState, id).unwrap().unwrap();
    (mark.updated_at_ms, mark.rev > mark.synced_rev)
}

#[test]
fn a_read_mark_ahead_of_the_clock_goes_up_restamped() {
    let (world, kim) = chat("msg-mark-ahead");
    let alex = world.user;
    know_each_other(&world, &kim);
    world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    kim.one.mark_chat_read(alex).unwrap();
    // Marked while the clock of `one` was two days ahead.
    let ahead = now_ms() + 2 * 86_400_000;
    let conn = rusqlite::Connection::open(world.dir.join("kim/one/app.sqlite")).unwrap();
    conn.execute("UPDATE chat_states SET updated_at = ?1", [ahead])
        .unwrap();

    let report = world.round_of(&kim.one, kim.user);
    assert_eq!((report.rejected_clock, report.pushed), (1, 0), "{report:?}");
    let (at, waits) = kims_mark(&world, &kim);
    assert!(at < ahead - 86_400_000 && waits, "{at}");
    let report = world.round_of(&kim.one, kim.user);
    assert_eq!((report.rejected_clock, report.pushed), (0, 1), "{report:?}");
    world.round_of(&kim.two, kim.user);
    assert_eq!(unread(&kim.two), 0);
}

#[test]
fn a_refused_read_mark_waits_for_its_next_change() {
    let (world, kim) = chat("msg-mark-refused");
    let alex = world.user;
    know_each_other(&world, &kim);
    // The server holds another kind of entry under the id of kim's read mark.
    let row = World::storage(&world.dir.join("kim/one"), kim.user)
        .account(kim.user)
        .unwrap()
        .unwrap();
    let kims = SyncClient::new(&row.server, row.token.as_deref().unwrap()).unwrap();
    let gear = GearData {
        name: "Jacke".into(),
        category: "clothing".into(),
        weight_g: None,
        worn: false,
        created_at_ms: now_ms(),
    };
    let item = Item {
        kind: KIND_GEAR.into(),
        id: chat_state_id(kim.user, chat_id(alex, kim.user)),
        parent: None,
        updated_at_ms: now_ms(),
        deleted: false,
        format: 1,
        data: serde_json::to_value(gear).unwrap(),
        files: Vec::new(),
    };
    let outcomes = kims.push(&[item]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
    world.b.send_message(kim.user, "eins").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    kim.one.mark_chat_read(alex).unwrap();

    let start = world.server.log_lines().len();
    world.round_of(&kim.one, kim.user);
    assert!(pushed_since(&world, start));
    assert!(!kims_mark(&world, &kim).1);
    let start = world.server.log_lines().len();
    world.round_of(&kim.one, kim.user);
    assert!(!pushed_since(&world, start));
    assert_eq!(unread(&kim.one), 0);

    // A new mark goes up again.
    world.b.send_message(kim.user, "zwei").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    kim.one.mark_chat_read(alex).unwrap();
    assert!(kims_mark(&world, &kim).1);
    let start = world.server.log_lines().len();
    world.round_of(&kim.one, kim.user);
    assert!(pushed_since(&world, start));
}

#[test]
fn sending_checks_text_and_contact() {
    let (world, kim) = chat("msg-checks");
    know_each_other(&world, &kim);
    for text in ["", "  \n ", &"ä".repeat(4001)] {
        let sent = world.b.send_message(kim.user, text);
        assert!(matches!(sent, Err(AppError::MessageText)), "{sent:?}");
    }
    let sent = world.b.send_message(Uuid::now_v7(), "Hallo");
    assert!(matches!(sent, Err(AppError::NoSuchContact)), "{sent:?}");
    // kim no longer listed, as after a later look at the server.
    world.b_storage().set_contacts(&[]).unwrap();
    let contacts = world.b.contacts().unwrap();
    assert_eq!((contacts[0].id, contacts[0].listed), (kim.user, false));
    let sent = world.b.send_message(kim.user, "Hallo");
    assert!(matches!(sent, Err(AppError::NoSuchContact)), "{sent:?}");

    assert!(world.b.chats().unwrap().is_empty());
    assert!(world.b.chat_messages(kim.user).unwrap().is_empty());
    assert_eq!(world.b.account_unsynced().unwrap().messages, 0);
    // The longest text is no problem of the text.
    let sent = world.b.send_message(kim.user, &"ä".repeat(4000));
    assert!(matches!(sent, Err(AppError::NoSuchContact)), "{sent:?}");
}

#[test]
fn an_unknown_sender_brings_the_contacts() {
    let (world, kim) = chat("msg-unknown");
    let alex = world.user;
    know_each_other(&world, &kim);
    // lou comes after alex looked at the contacts.
    let lou = world.second_account("lou", "Lou");
    world.round_of(&lou.one, lou.user);
    lou.one.send_message(alex, "Hallo, ich bin Lou").unwrap();
    world.round_of(&lou.one, lou.user);

    world.round(&world.b);
    let chats = world.b.chats().unwrap();
    assert_eq!((chats[0].peer, chats[0].name.as_str()), (lou.user, ""));
    world.round(&world.b);
    let chats = world.b.chats().unwrap();
    assert_eq!((chats[0].peer, chats[0].name.as_str()), (lou.user, "Lou"));
    let listed = world
        .b
        .contacts()
        .unwrap()
        .iter()
        .filter(|c| c.listed)
        .count();
    assert_eq!(listed, 2);
}

#[test]
fn two_accounts_on_one_device() {
    let world = World::new("msg-one-device");
    let alex = world.user;
    let code = world
        .server
        .accounts()
        .unwrap()
        .add_user("kim", "Kim", now_ms())
        .unwrap();
    world.b.lock().unwrap();
    let way = SignIn::Invite {
        code,
        password: PASSWORD.into(),
    };
    let kim = world.b.sign_in(way, "Base", true).unwrap().user_id;
    world.round_of(&world.b, kim);
    world.round(&world.b);

    // kim is open.
    let hello = world.b.send_message(alex, "Hallo Alex").unwrap();
    world.round_of(&world.b, kim);
    world.round(&world.b);
    world.b.lock().unwrap();
    world.b.unlock(alex, PASSWORD).unwrap();
    assert_eq!(ids(&world.b, kim), [hello]);
    assert_eq!(unread(&world.b), 1);
    assert!(!world.b.chat_messages(kim).unwrap()[0].from_me);
    let answer = world.b.send_message(kim, "Hallo Kim").unwrap();
    world.b.mark_chat_read(kim).unwrap();
    world.round(&world.b);
    world.round_of(&world.b, kim);
    world.round(&world.b);
    assert_eq!(ids(&world.b, kim), [hello, answer]);
    assert_eq!(unread(&world.b), 0);

    world.b.lock().unwrap();
    world.b.unlock(kim, PASSWORD).unwrap();
    assert_eq!(ids(&world.b, alex), [hello, answer]);
    // alex's read mark is not kim's.
    assert_eq!(unread(&world.b), 1);
    let messages = world.b.chat_messages(alex).unwrap();
    assert_eq!(
        messages.iter().map(|m| m.from_me).collect::<Vec<_>>(),
        [true, false]
    );
}

#[test]
fn what_existed_before_level_five() {
    let (world, kim) = chat("msg-level-five");
    let alex = world.user;
    world.b.import_gpx(GPX, None).unwrap();
    know_each_other(&world, &kim);
    world.round(&world.b);
    let hello = kim.one.send_message(alex, "Hallo").unwrap();
    world.round_of(&kim.one, kim.user);

    // `b`, as a version without messages, read past it.
    let last = world.server_items().iter().map(|i| i.seq).max().unwrap();
    as_level_four(&world.b_dir, alex, last);
    let report = world.round(&world.b);
    assert_eq!(report.pushed, 0, "{report:?}");
    assert_eq!(ids(&world.b, kim.user), [hello]);
    assert_eq!(unread(&world.b), 1);
    let account = world.b_storage().account(alex).unwrap().unwrap();
    assert_eq!(account.sync_level, 7);
    assert_eq!(world.b.list_tracks().unwrap().len(), 1);
    assert_eq!(world.round(&world.b), quiet());
}

/// The account `user` in the database of `dir` as a version that did not
/// synchronise messages left it: level 4, its cursor at `cursor`.
fn as_level_four(dir: &Path, user: Uuid, cursor: i64) {
    let mut storage = World::storage(dir, user);
    let mut row = storage.account(user).unwrap().unwrap();
    row.sync_level = 4;
    row.cursor = cursor;
    storage.save_account(&row).unwrap();
}

// --- the listener -----------------------------------------------------------

#[derive(Default)]
struct Heard {
    statuses: Mutex<Vec<SyncStatus>>,
    messages: Mutex<Vec<Vec<Uuid>>>,
}

impl Heard {
    fn told(&self) -> usize {
        self.statuses.lock().unwrap().len()
    }

    fn messages(&self) -> Vec<Vec<Uuid>> {
        self.messages.lock().unwrap().clone()
    }
}

impl AppListener for Heard {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}

    fn on_sync(&self, status: &SyncStatus) {
        self.statuses.lock().unwrap().push(status.clone());
    }

    fn on_sync_messages(&self, chats: &[Uuid]) {
        self.messages.lock().unwrap().push(chats.to_vec());
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "waited in vain for: {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn idle(app: &App) -> bool {
    let status = app.sync_status().unwrap();
    status.phase == SyncPhase::Idle && status.problem.is_none()
}

/// A round of the runner of `app`, asked for now; waits for its end.
fn next_round(app: &App, heard: &Heard) {
    let told = heard.told();
    app.sync_now();
    wait_until("the next round", || heard.told() > told && idle(app));
}

#[test]
fn the_listener_hears_of_messages() {
    let (world, kim) = chat("msg-listener");
    let alex = world.user;
    // Known to `three` from its first round; refuses messages later on.
    let lena = world.second_account("lena", "Lena");
    let heard = Arc::new(Heard::default());
    let dir = world.dir.join("kim/three");
    std::fs::create_dir_all(&dir).unwrap();
    let three = open_with(&dir, heard.clone());
    core_app::testing::set_sync_timing(
        &three,
        SyncTiming {
            after_change: Duration::from_millis(50),
            progress_every: Duration::ZERO,
            watch_wait: Duration::ZERO,
            ..SyncTiming::default()
        },
    );
    three.set_account_server(&world.server.url).unwrap();
    let way = SignIn::Password {
        login: "kim".into(),
        password: PASSWORD.into(),
    };
    three.sign_in(way, "Base 3", true).unwrap();
    // The first round brings the contacts: told without a conversation.
    wait_until("the contacts", || !heard.messages().is_empty());
    wait_until("the first round", || idle(&three));
    assert_eq!(heard.messages(), [Vec::<Uuid>::new()]);

    world.round(&world.b);
    world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    next_round(&three, &heard);
    wait_until("told of the message", || heard.messages().len() == 2);
    assert_eq!(heard.messages()[1], [chat_id(alex, kim.user)]);
    // A round that takes nothing tells nothing.
    next_round(&three, &heard);
    next_round(&three, &heard);
    assert_eq!(heard.messages().len(), 2);

    // A message the server refuses is told as well: its state changed.
    world
        .server
        .accounts()
        .unwrap()
        .set_disabled("lena", true)
        .unwrap();
    let refused = three.send_message(lena.user, "Hallo Lena").unwrap();
    next_round(&three, &heard);
    wait_until("told of the refusal", || heard.messages().len() == 3);
    assert_eq!(heard.messages()[2], [chat_id(kim.user, lena.user)]);
    assert!(matches!(
        three
            .chat_messages(lena.user)
            .unwrap()
            .iter()
            .find(|m| m.id == refused)
            .map(|m| &m.state),
        Some(MessageState::Failed { .. })
    ));
}

#[test]
fn a_round_that_fails_after_the_pull_still_tells_of_its_messages() {
    let (world, kim) = chat("msg-failed-round");
    let alex = world.user;
    know_each_other(&world, &kim);
    // A tour of kim with a file: the new device downloads it after the pull.
    kim.one.import_gpx(GPX, None).unwrap();
    world.round_of(&kim.one, kim.user);
    world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);

    let heard = Arc::new(Heard::default());
    let dir = world.dir.join("kim/three");
    std::fs::create_dir_all(&dir).unwrap();
    // Where the downloads go is a file: the round fails after it took the message.
    std::fs::write(dir.join("sync"), b"in the way").unwrap();
    let three = open_with(&dir, heard.clone());
    three.set_account_server(&world.server.url).unwrap();
    let way = SignIn::Password {
        login: "kim".into(),
        password: PASSWORD.into(),
    };
    three.sign_in(way, "Base 3", true).unwrap();

    wait_until("the failed round", || {
        three.sync_status().unwrap().phase == SyncPhase::Retrying
    });
    assert_eq!(ids(&three, alex).len(), 1);
    let chat = chat_id(alex, kim.user);
    wait_until("told of the message", || {
        heard.messages().iter().any(|chats| chats.contains(&chat))
    });
}

#[test]
fn a_message_leaves_at_once() {
    let (world, kim) = chat("msg-at-once");
    let alex = world.user;
    know_each_other(&world, &kim);
    let heard = Arc::new(Heard::default());
    let dir = world.dir.join("kim/three");
    std::fs::create_dir_all(&dir).unwrap();
    let three = open_with(&dir, heard.clone());
    // Other changes wait long here; a message must not.
    core_app::testing::set_sync_timing(
        &three,
        SyncTiming {
            after_change: Duration::from_secs(60),
            retry_first: Duration::from_secs(60),
            watch_wait: Duration::ZERO,
            ..SyncTiming::default()
        },
    );
    three.set_account_server(&world.server.url).unwrap();
    let way = SignIn::Password {
        login: "kim".into(),
        password: PASSWORD.into(),
    };
    three.sign_in(way, "Base 3", true).unwrap();
    wait_until("the first round", || {
        heard.told() > 0 && idle(&three) && !three.contacts().unwrap().is_empty()
    });

    let start = Instant::now();
    let id = three.send_message(alex, "Gleich").unwrap();
    wait_until("the message at the server", || {
        world.server_item(id).is_some()
    });
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );

    // A refused one, retried, leaves at once as well.
    let accounts = world.server.accounts().unwrap();
    accounts.set_disabled("alex", true).unwrap();
    let refused = three.send_message(alex, "Später").unwrap();
    wait_until("the refusal", || {
        matches!(state_of(&three, alex, refused), MessageState::Failed { .. })
    });
    accounts.set_disabled("alex", false).unwrap();
    let start = Instant::now();
    three.retry_message(refused).unwrap();
    wait_until("the retried message at the server", || {
        world.server_item(refused).is_some()
    });
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_deletion_after_a_lost_answer_reaches_the_other_devices() {
    let (world, kim) = chat("msg-lost-deleted");
    let alex = world.user;
    know_each_other(&world, &kim);
    let id = world.b.send_message(kim.user, "Hallo").unwrap();
    let mine = &world.b.chat_messages(kim.user).unwrap()[0];
    // Taken by the server, but the answer never reached `b`.
    let data = MessageData {
        chat: chat_id(alex, kim.user),
        from: alex,
        peer: Some(kim.user),
        sent_at_ms: mine.sent_at_ms,
        server_at_ms: None,
        text: "Hallo".into(),
        attachment: None,
    };
    let item = Item {
        kind: KIND_MESSAGE.into(),
        id,
        parent: None,
        updated_at_ms: mine.sent_at_ms,
        deleted: false,
        format: MESSAGE_TEXT_FORMAT,
        data: serde_json::to_value(data).unwrap(),
        files: Vec::new(),
    };
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
    world.round(&world.a);
    assert_eq!(ids(&world.a, kim.user), [id]);
    later();

    // Deleted here before `b` heard that the server has it.
    world.b.delete_message(id).unwrap();
    world.round(&world.b);
    assert!(ids(&world.b, kim.user).is_empty());
    assert!(world.server_item(id).unwrap().deleted);
    // It takes back its deletion once.
    assert_eq!(world.round(&world.b).pushed, 0);
    assert_eq!(world.round(&world.b), quiet());
    world.round(&world.a);
    assert!(ids(&world.a, kim.user).is_empty());
    world.round_of(&kim.one, kim.user);
    assert_eq!(ids(&kim.one, alex), [id]);
}
