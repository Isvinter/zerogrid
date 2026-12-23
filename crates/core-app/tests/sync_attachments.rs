//! Attachments of messages through the synchronisation: alex (a Trail `a`
//! and a Base `b`) and kim (a Base `one` and a Trail `two`) at the same real
//! test server, rounds run by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::chat::{
    GPX, add, add_note, add_photo, attachment, chat, import, kim_dir, message, save_route,
};
use common::proxy::{Wire, slow_files, wire};
use common::sync::{Account, MOBILE, World, now_ms, quiet};
use core_app::{
    App, AppError, AppListener, AttachmentFile, AttachmentView, MessageState, PlacePoint,
    RecordingStatus, SyncPhase, SyncStatus,
};
use core_location::{Fix, SourceStatus};
use core_storage::{HandTime, MediaKind, SyncKind};
use core_sync::chat::chat_id;
use core_sync::content::{Attachment, CallOutcome, MediaData};
use core_sync::items::{KIND_MESSAGE_PART, sha_hex};
use core_sync::plan_file::decode_plan;
use core_sync::points::decode_points;
use core_sync::round::{Policy, Report};
use core_sync::store::MAX_FILE_BYTES;
use core_track::Activity;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// A round of `user` over mobile data.
fn mobile_round(app: &App, user: Uuid) -> Report {
    core_app::testing::sync_round(app, user, MOBILE, MAX_FILE_BYTES).unwrap()
}

fn picture(world: &World, bytes: &[u8]) -> PathBuf {
    let path = world.dir.join(format!("{}.jpg", Uuid::now_v7()));
    std::fs::write(&path, bytes).unwrap();
    path
}

fn sha(bytes: &[u8]) -> String {
    sha_hex(&Sha256::digest(bytes).into())
}

fn file_of(view: &AttachmentView) -> AttachmentFile {
    match view {
        AttachmentView::Image { file, .. }
        | AttachmentView::Route { file, .. }
        | AttachmentView::Tour { file, .. } => *file,
        other => panic!("no file: {other:?}"),
    }
}

/// `(parts, parts_here)` of a tour in a message.
fn parts_of(view: &AttachmentView) -> (u32, u32) {
    match view {
        AttachmentView::Tour {
            parts, parts_here, ..
        } => (*parts, *parts_here),
        other => panic!("no tour: {other:?}"),
    }
}

/// The names in the folder of `user`'s message files below `dir`.
fn chat_files(dir: &Path, user: Uuid) -> HashSet<String> {
    let Ok(entries) = std::fs::read_dir(dir.join("chat").join(user.to_string())) else {
        return HashSet::new();
    };
    let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
    names.collect()
}

fn names(files: &[&[u8]]) -> HashSet<String> {
    files.iter().map(|bytes| sha(bytes)).collect()
}

/// A tour with two photos, a voice note and a text note.
fn full_tour(app: &App) -> Uuid {
    let track = import(app);
    add_photo(app, track, b"photo one");
    add_photo(app, track, b"photo two");
    add(app, track, MediaKind::Voice, Some(b"voice"), None);
    add_note(app, track, "Pause");
    track
}

/// The parts of a message in the database of `dir`, with the state of their files.
fn stored_parts(dir: &Path, user: Uuid, message: Uuid) -> Vec<(Uuid, MediaData, bool)> {
    let storage = World::storage(dir, user);
    let parts = storage.message_parts(message).unwrap().into_iter();
    parts
        .map(|part| {
            let file = storage.message_file(part.id, "file").unwrap();
            let data = serde_json::from_str(&part.data_json).unwrap();
            (part.id, data, file.is_none_or(|file| file.held))
        })
        .collect()
}

/// Lets the account `user` in `dir` reach its server by `address`.
fn reach_by(dir: &Path, user: Uuid, address: &str) {
    let mut storage = World::storage(dir, user);
    let mut row = storage.account(user).unwrap().unwrap();
    row.server = address.into();
    storage.save_account(&row).unwrap();
}

/// The uploads of file content since `start`.
fn puts(world: &World, start: usize) -> Vec<String> {
    let lines = world.requests_since(start).into_iter();
    lines.filter(|l| l.contains("PUT /api/v1/files")).collect()
}

#[test]
fn a_picture_arrives() {
    let (world, kim) = chat("att-picture");
    let alex = world.user;
    for (n, policy) in [common::sync::WIFI, MOBILE].into_iter().enumerate() {
        let bytes = format!("picture {n}").into_bytes();
        let path = picture(&world, &bytes);
        let round = |app: &App, user: Uuid, policy: Policy| {
            core_app::testing::sync_round(app, user, policy, MAX_FILE_BYTES).unwrap()
        };
        let id = world
            .b
            .send_picture(kim.user, &path, 640, 480, "  Schau ")
            .unwrap();
        // The app may remove what it prepared at once.
        std::fs::remove_file(&path).unwrap();
        let mine = message(&world.b, kim.user, id);
        assert_eq!(mine.state, MessageState::Pending);
        assert_eq!(mine.text, "Schau");
        let here = AttachmentView::Image {
            width: 640,
            height: 480,
            file: AttachmentFile::Here,
        };
        assert_eq!(mine.attachment, Some(here.clone()));

        round(&world.b, alex, policy);
        round(&kim.one, kim.user, policy);
        assert_eq!(attachment(&kim.one, alex, id), here);
        let arrived = kim.one.message_file(id).unwrap();
        assert_eq!(std::fs::read(arrived).unwrap(), bytes);
        let chats = kim.one.chats().unwrap();
        assert_eq!(chats[0].last_attachment.as_deref(), Some("image"));
        assert_eq!(chats[0].last_text, "Schau");
        // On the Trail as well, also over mobile data.
        round(&kim.two, kim.user, policy);
        assert_eq!(attachment(&kim.two, alex, id), here);
    }
    for _ in 0..2 {
        world.round(&world.b);
        world.round_of(&kim.one, kim.user);
    }
    assert_eq!(world.round(&world.b), quiet());
    assert_eq!(world.round_of(&kim.one, kim.user), quiet());
    assert_eq!(world.b.account_unsynced().unwrap().messages, 0);
}

#[test]
fn a_point_and_a_route_arrive() {
    let (world, kim) = chat("att-point-route");
    let alex = world.user;
    let point = PlacePoint {
        lat: 47.5,
        lon: 11.25,
        name: "Hütte".into(),
        address: Some("Am Berg 1".into()),
    };
    let sent = world.b.send_point(kim.user, &point, "").unwrap();
    let route = save_route(&world.b, "Zum See");
    let with_route = world.b.send_route(kim.user, route, "Komm mit").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);

    assert_eq!(message(&kim.one, alex, sent).text, "");
    assert_eq!(
        attachment(&kim.one, alex, sent),
        AttachmentView::Point {
            lat: 47.5,
            lon: 11.25,
            name: "Hütte".into(),
            address: Some("Am Berg 1".into()),
        }
    );
    let AttachmentView::Route {
        name,
        profile,
        distance_m,
        file,
        taken,
        ..
    } = attachment(&kim.one, alex, with_route)
    else {
        panic!("not a route");
    };
    assert_eq!((name.as_str(), profile.as_str()), ("Zum See", "manual"));
    assert!(distance_m > 0.0);
    assert_eq!((file, taken), (AttachmentFile::Here, None));
    // The plan itself, as it is stored at the sender.
    let storage = World::storage(&kim_dir(&world, "one"), kim.user);
    let row = storage.message_file(with_route, "plan").unwrap().unwrap();
    let path = kim_dir(&world, "one")
        .join("chat")
        .join(kim.user.to_string())
        .join(sha_hex(&row.sha256));
    assert_eq!(
        decode_plan(&std::fs::read(path).unwrap()).unwrap(),
        world.b_storage().route_plan(route).unwrap()
    );
    // Only a picture is given out as a file.
    assert_eq!(kim.one.message_file(with_route), None);
    // Nothing of it became kim's own.
    assert!(kim.one.saved_routes().unwrap().is_empty());
}

fn waiting(app: &App, peer: Uuid, id: Uuid) -> u32 {
    message(app, peer, id).files_waiting
}

#[test]
fn own_files_wait_until_the_server_has_them() {
    let (world, kim) = chat("att-waiting");
    let alex = world.user;
    let path = picture(&world, b"a picture");
    let id = world.b.send_picture(kim.user, &path, 640, 480, "").unwrap();
    assert_eq!(waiting(&world.b, kim.user, id), 1);
    world.round(&world.b);
    assert_eq!(waiting(&world.b, kim.user, id), 0);
    world.round_of(&kim.one, kim.user);
    assert_eq!(waiting(&kim.one, alex, id), 0);

    // The points go over mobile data, the photos wait for a better line.
    let track = import(&world.b);
    add_photo(&world.b, track, b"photo one");
    add_photo(&world.b, track, b"photo two");
    let tour = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    assert_eq!(waiting(&world.b, kim.user, tour), 3);
    mobile_round(&world.b, alex);
    assert_eq!(waiting(&world.b, kim.user, tour), 2);
    world.round(&world.b);
    assert_eq!(waiting(&world.b, kim.user, tour), 0);

    // At the receiver, never.
    world.round_of(&kim.one, kim.user);
    assert_eq!(waiting(&kim.one, alex, tour), 0);
    // A message without a file, too.
    let text = world.b.send_message(kim.user, "Hallo").unwrap();
    assert_eq!(waiting(&world.b, kim.user, text), 0);
}

#[test]
fn a_tour_arrives_with_its_parts() {
    let (world, kim) = chat("att-tour");
    let alex = world.user;
    let track = full_tour(&world.b);
    let alone = world.b.send_tour(kim.user, track, false, "").unwrap();
    let whole = world.b.send_tour(kim.user, track, true, "").unwrap();
    assert_eq!((alone.left_out, whole.left_out), (0, 0));
    assert_eq!(parts_of(&attachment(&world.b, kim.user, whole.id)), (4, 4));
    world.round(&world.b);

    let report = mobile_round(&kim.one, kim.user);
    assert_eq!(report.held_back, 3, "{report:?}");
    let view = attachment(&kim.one, alex, whole.id);
    let AttachmentView::Tour {
        name,
        activity,
        started_at_ms,
        stats,
        photos,
        notes,
        parts,
        parts_here,
        file,
        taken,
        ..
    } = view
    else {
        panic!("not a tour");
    };
    assert_eq!(name.as_deref(), Some("Runde"));
    assert_eq!(activity, Activity::Hike);
    assert_eq!(started_at_ms, Some(1_768_464_000_000));
    assert!(stats.unwrap().distance_m > 100.0);
    assert_eq!((photos, notes), (2, 2));
    // Only the text note, as the others wait for their files.
    assert_eq!((parts, parts_here), (4, 1));
    assert_eq!((file, taken), (AttachmentFile::Here, None));
    let without = attachment(&kim.one, alex, alone.id);
    assert_eq!(parts_of(&without), (0, 0));

    world.round_of(&kim.one, kim.user);
    assert_eq!(parts_of(&attachment(&kim.one, alex, whole.id)), (4, 4));

    // New ids, in the sections that were sent.
    let storage = World::storage(&kim_dir(&world, "one"), kim.user);
    let json = storage.sync_message(whole.id).unwrap().attachment_json;
    let sent: Attachment = serde_json::from_str(&json.unwrap()).unwrap();
    let Attachment::Tour { sections, .. } = sent else {
        panic!("not a tour");
    };
    let mine: HashSet<Uuid> = {
        let media = world.b.track_detail(track).unwrap().media;
        media.iter().map(|m| m.record.id).collect()
    };
    let parts = stored_parts(&kim_dir(&world, "one"), kim.user, whole.id);
    assert_eq!(parts.len(), 4);
    for (id, data, _) in &parts {
        assert!(!mine.contains(id));
        assert_eq!(data.section_id, Some(sections[0].id));
    }
    let voice = parts.iter().find(|(_, data, _)| data.kind == "voice");
    let voice = kim.one.message_file(voice.unwrap().0).unwrap();
    assert_eq!(std::fs::read(voice).unwrap(), b"voice");
    let points = storage.message_file(whole.id, "points").unwrap().unwrap();
    let points = kim_dir(&world, "one")
        .join("chat")
        .join(kim.user.to_string())
        .join(sha_hex(&points.sha256));
    let points = decode_points(&std::fs::read(points).unwrap()).unwrap();
    assert_eq!(points.iter().map(Vec::len).sum::<usize>(), 2);
    assert!(kim.one.list_tracks().unwrap().is_empty());
}

#[test]
fn a_tour_without_name_and_media_arrives() {
    let (world, kim) = chat("att-bare");
    let gpx = GPX.replace("<name>Runde</name>", "");
    let track = world.b.import_gpx(&gpx, None).unwrap()[0].id;
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    assert_eq!(sent.left_out, 0);
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let view = attachment(&kim.one, world.user, sent.id);
    assert_eq!(parts_of(&view), (0, 0));
    assert_eq!(file_of(&view), AttachmentFile::Here);
    let AttachmentView::Tour { name, .. } = view else {
        panic!("not a tour");
    };
    assert_eq!(name, None);
}

#[test]
fn a_large_tour_arrives_whole() {
    let (world, kim) = chat("att-large");
    let track = import(&world.b);
    for n in 0..130 {
        add_note(&world.b, track, &format!("Notiz {n}"));
    }
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let view = attachment(&kim.one, world.user, sent.id);
    assert_eq!(parts_of(&view), (130, 130));
    let parts = stored_parts(&kim_dir(&world, "one"), kim.user, sent.id);
    let texts: HashSet<String> = parts
        .iter()
        .map(|(_, d, _)| d.text.clone().unwrap())
        .collect();
    assert_eq!((parts.len(), texts.len()), (130, 130));
}

#[test]
fn a_synced_photo_is_not_uploaded_again() {
    let (world, kim) = chat("att-synced");
    let track = import(&world.b);
    add_photo(&world.b, track, b"known photo");
    world.round(&world.b);
    let start = world.server.log_lines().len();
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    world.round(&world.b);
    assert_eq!(puts(&world, start), Vec::<String>::new());
    world.round_of(&kim.one, kim.user);
    let view = attachment(&kim.one, world.user, sent.id);
    assert_eq!(parts_of(&view), (1, 1));
}

#[test]
fn a_photo_only_at_the_server_is_sent() {
    let (world, kim) = chat("att-elsewhere");
    let track = import(&world.b);
    let photo = add_photo(&world.b, track, b"only at the server");
    world.round(&world.b);
    world.round(&world.a);
    let path = world.a.media_path(photo);
    assert!(path.is_none_or(|path| !path.exists()), "not fetched");
    let sent = world.a.send_tour(kim.user, track, true, "").unwrap();
    assert_eq!(sent.left_out, 0);
    let view = attachment(&world.a, kim.user, sent.id);
    assert_eq!(parts_of(&view), (1, 0));
    mobile_round(&world.a, world.user);
    world.round_of(&kim.one, kim.user);
    assert_eq!(parts_of(&attachment(&kim.one, world.user, sent.id)), (1, 1));
    let parts = stored_parts(&kim_dir(&world, "one"), kim.user, sent.id);
    let file = kim.one.message_file(parts[0].0).unwrap();
    assert_eq!(std::fs::read(file).unwrap(), b"only at the server");
}

#[test]
fn left_out_counts_what_cannot_go() {
    let (world, kim) = chat("att-left-out");
    let track = import(&world.b);
    add_note(&world.b, track, "bleibt");
    let gone = add_photo(&world.b, track, b"gone");
    std::fs::remove_file(world.b.media_path(gone).unwrap()).unwrap();
    let huge = add_photo(&world.b, track, b"huge");
    // Sparse: it takes no space.
    let file = std::fs::File::options()
        .write(true)
        .open(world.b.media_path(huge).unwrap())
        .unwrap();
    file.set_len(MAX_FILE_BYTES + 1).unwrap();
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    assert_eq!(sent.left_out, 2);
    assert_eq!(parts_of(&attachment(&world.b, kim.user, sent.id)), (1, 1));

    let too_large = world.b.media_path(huge).unwrap();
    let error = world.b.send_picture(kim.user, &too_large, 1, 1, "");
    assert!(
        matches!(error, Err(AppError::AttachmentTooLarge)),
        "{error:?}"
    );
}

#[test]
fn deleting_does_not_take_it_from_the_other() {
    let (world, kim) = chat("att-delete");
    let alex = world.user;
    let track = full_tour(&world.b);
    let path = picture(&world, b"picture");
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    let image = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    // The photos wait for Wi-Fi.
    assert!(mobile_round(&world.b, alex).held_back > 0);
    world.b.delete_message(sent.id).unwrap();
    world.b.delete_message(image).unwrap();
    assert_eq!(
        chat_files(&world.b_dir, alex),
        names(&[b"photo one", b"photo two", b"voice"])
    );
    assert_eq!(world.b.account_unsynced().unwrap().messages, 1);
    world.round(&world.b);
    assert_eq!(chat_files(&world.b_dir, alex), HashSet::new());
    assert_eq!(world.b.account_unsynced().unwrap().messages, 0);
    world.round_of(&kim.one, kim.user);
    assert_eq!(parts_of(&attachment(&kim.one, alex, sent.id)), (4, 4));
    assert_eq!(
        file_of(&attachment(&kim.one, alex, image)),
        AttachmentFile::Here
    );
    // The tour itself is untouched.
    let media = world.b.track_detail(track).unwrap().media;
    assert_eq!(media.len(), 4);
    for medium in media.iter().filter(|m| m.record.file.is_some()) {
        assert!(world.b.media_path(medium.record.id).unwrap().is_file());
    }
}

/// A tour whose photo the server has, one with a photo it has not, and a
/// picture, sent by `b` in a round whose first push meets `what`.
fn sent_over(world: &World, kim: &Account, what: Wire) -> (Uuid, Uuid, String) {
    let track = import(&world.b);
    add_photo(&world.b, track, b"synced photo");
    world.round(&world.b);
    add_photo(&world.b, track, b"new photo");
    // Known to the server by the tour itself only after the message.
    let path = picture(world, b"picture");
    let tour = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    let image = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let cut = wire(&world.server.url, move |n| match n {
        0 => what,
        _ => Wire::Whole,
    });
    let direct = world
        .b_storage()
        .account(world.user)
        .unwrap()
        .unwrap()
        .server;
    reach_by(&world.b_dir, world.user, &cut);
    let round =
        core_app::testing::sync_round(&world.b, world.user, common::sync::WIFI, MAX_FILE_BYTES);
    assert!(round.is_err(), "{round:?}");
    world.b.delete_message(tour).unwrap();
    world.b.delete_message(image).unwrap();
    (tour, image, direct)
}

#[test]
fn deleted_after_a_lost_answer_it_still_arrives() {
    let (world, kim) = chat("att-answer-lost");
    let alex = world.user;
    let (tour, image, direct) = sent_over(&world, &kim, Wire::AnswerLost);
    // Nobody knows yet whether the server has them.
    assert_eq!(chat_files(&world.b_dir, alex).len(), 4);
    reach_by(&world.b_dir, alex, &direct);
    world.round(&world.b);
    world.round(&world.b);
    assert_eq!(chat_files(&world.b_dir, alex), HashSet::new());
    assert!(world.b.chat_messages(kim.user).unwrap().is_empty());
    assert!(world.server_item(tour).unwrap().deleted);
    world.round_of(&kim.one, kim.user);
    assert_eq!(parts_of(&attachment(&kim.one, alex, tour)), (2, 2));
    let mut files: Vec<Vec<u8>> = stored_parts(&kim_dir(&world, "one"), kim.user, tour)
        .iter()
        .map(|(id, ..)| std::fs::read(kim.one.message_file(*id).unwrap()).unwrap())
        .collect();
    files.sort();
    assert_eq!(files, [b"new photo".to_vec(), b"synced photo".to_vec()]);
    let file = kim.one.message_file(image).unwrap();
    assert_eq!(std::fs::read(file).unwrap(), b"picture");
}

#[test]
fn deleted_before_the_server_saw_it_nothing_is_left() {
    let (world, kim) = chat("att-request-lost");
    let alex = world.user;
    let (tour, image, direct) = sent_over(&world, &kim, Wire::RequestLost);
    assert_eq!(chat_files(&world.b_dir, alex).len(), 4);
    reach_by(&world.b_dir, alex, &direct);
    world.round(&world.b);
    assert_eq!(chat_files(&world.b_dir, alex), HashSet::new());
    assert_eq!(world.server_item(tour), None);
    assert_eq!(world.server_item(image), None);
    let storage = world.b_storage();
    assert!(storage.message_files_of(tour).unwrap().is_empty());
    assert!(storage.message_files_of(image).unwrap().is_empty());
    assert_eq!(world.b.account_unsynced().unwrap().messages, 0);
    world.round_of(&kim.one, kim.user);
    assert!(kim.one.chat_messages(alex).unwrap().is_empty());
}

#[test]
fn deleted_while_it_is_sent_the_message_is_left_out() {
    let (world, kim) = chat("att-deleted-midway");
    let alex = world.user;
    // One batch that needs two requests: the notes fill the first.
    let track = import(&world.b);
    let long = "x".repeat(240 << 10);
    for _ in 0..40 {
        add_note(&world.b, track, &long);
    }
    let path = picture(&world, b"picture");
    let id = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let (dir, user) = (world.b_dir.clone(), alex);
    let cut = wire(&world.server.url, move |n| {
        if n == 0 {
            let mut storage = World::storage(&dir, user);
            storage.delete_message(id, now_ms()).unwrap();
        }
        Wire::Whole
    });
    let direct = world.b_storage().account(alex).unwrap().unwrap().server;
    reach_by(&world.b_dir, alex, &cut);
    world.round(&world.b);
    reach_by(&world.b_dir, alex, &direct);
    let server = rusqlite::Connection::open(world.dir.join("server/data/zerogrid.sqlite")).unwrap();
    let there: i64 = server
        .query_row(
            "SELECT COUNT(*) FROM items WHERE user_id = ?1",
            [alex],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(there, 41, "the tour and its notes only");
    assert!(world.b.chat_messages(kim.user).unwrap().is_empty());
    assert!(world.b_storage().message_files_of(id).unwrap().is_empty());
}

#[test]
fn the_second_device_shows_the_same() {
    let (world, kim) = chat("att-second");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let image = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let track = full_tour(&world.b);
    let tour = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    let route = save_route(&world.b, "Zum See");
    let route = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    let file = |app: &App, peer: Uuid, id: Uuid| file_of(&attachment(app, peer, id));

    world.round_of(&kim.two, kim.user);
    assert_eq!(file(&kim.two, alex, image), AttachmentFile::Here);
    assert_eq!(file(&kim.two, alex, tour), AttachmentFile::NotFetched);
    assert_eq!(file(&kim.two, alex, route), AttachmentFile::NotFetched);
    assert_eq!(parts_of(&attachment(&kim.two, alex, tour)), (4, 4));
    core_app::testing::take_sync_asked(&kim.two);
    for id in [tour, route] {
        kim.two.fetch_message_files(id, false).unwrap();
        assert_eq!(file(&kim.two, alex, id), AttachmentFile::Loading);
    }
    assert!(core_app::testing::take_sync_asked(&kim.two));
    world.round_of(&kim.two, kim.user);
    for id in [tour, route] {
        assert_eq!(file(&kim.two, alex, id), AttachmentFile::Here);
    }

    // The sender's other device has them too.
    world.round(&world.a);
    assert_eq!(file(&world.a, kim.user, image), AttachmentFile::Here);
    assert!(message(&world.a, kim.user, tour).from_me);
    // Its points came with the tour itself, the plan with the route.
    assert_eq!(file(&world.a, kim.user, tour), AttachmentFile::Here);
}

#[test]
fn asked_for_parts_go_over_mobile_data() {
    let (world, kim) = chat("att-force");
    let track = full_tour(&world.b);
    let tour = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    world.round(&world.b);
    let here = |app: &App| parts_of(&attachment(app, world.user, tour)).1;
    mobile_round(&kim.two, kim.user);
    assert_eq!(here(&kim.two), 1);
    kim.two.fetch_message_files(tour, true).unwrap();
    mobile_round(&kim.two, kim.user);
    assert_eq!(here(&kim.two), 4);
}

#[test]
fn two_accounts_on_one_device_keep_their_files() {
    let (world, kim) = chat("att-two-accounts");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let id = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    world.round(&world.b);
    // kim signs in on alex's Base.
    world.b.lock().unwrap();
    let way = core_app::SignIn::Password {
        login: "kim".into(),
        password: common::sync::PASSWORD.into(),
    };
    world.b.sign_in(way, "Base", false).unwrap();
    world.round_of(&world.b, kim.user);
    let one = names(&[b"picture"]);
    assert_eq!(chat_files(&world.b_dir, kim.user), one);
    assert_eq!(
        file_of(&attachment(&world.b, alex, id)),
        AttachmentFile::Here
    );
    world.b.delete_message(id).unwrap();
    assert_eq!(world.b.message_file(id), None);
    assert_eq!(chat_files(&world.b_dir, kim.user), HashSet::new());
    assert_eq!(chat_files(&world.b_dir, alex), one);

    // Removing kim's account leaves alex's files, too.
    world.b.remove_account_from_device().unwrap();
    assert!(!world.b_dir.join("chat").join(kim.user.to_string()).exists());
    assert_eq!(chat_files(&world.b_dir, alex), one);
}

#[test]
fn one_picture_sent_twice() {
    let (world, kim) = chat("att-twice");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let first = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let second = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    assert_eq!(chat_files(&world.b_dir, alex), names(&[b"picture"]));
    // A linked photo takes its place over itself and leaves nothing beside it.
    let track = import(&world.b);
    add_photo(&world.b, track, b"linked");
    for _ in 0..2 {
        world.b.send_tour(kim.user, track, true, "").unwrap();
    }
    assert_eq!(chat_files(&world.b_dir, alex).len(), 3);
    world.b.delete_message(first).unwrap();
    assert!(world.b.message_file(second).is_some());
    let third = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    kim.one.delete_message(second).unwrap();
    let left = kim.one.message_file(third).unwrap();
    assert_eq!(std::fs::read(left).unwrap(), b"picture");

    // Sent again later, it is here already.
    let fourth = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    world.round(&world.b);
    assert_eq!(world.round_of(&kim.one, kim.user).downloaded, 0);
    assert!(kim.one.message_file(fourth).is_some());
    kim.one.delete_message(third).unwrap();
    kim.one.delete_message(fourth).unwrap();
    assert_eq!(
        chat_files(&kim_dir(&world, "one"), kim.user).len(),
        2,
        "those of the tours"
    );
    kim.one.clear_chat(alex).unwrap();
    assert_eq!(
        chat_files(&kim_dir(&world, "one"), kim.user),
        HashSet::new()
    );
}

#[test]
fn a_photo_of_the_own_tour_that_is_sent_back() {
    // The same content as a photo of a tour and as a picture in a message.
    let (world, kim) = chat("att-both-ways");
    let track = import(&kim.one);
    let photo = add_photo(&kim.one, track, b"same bytes");
    world.round_of(&kim.one, kim.user);
    let path = picture(&world, b"same bytes");
    let id = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    world.round(&world.b);
    // A new device of kim fetches both at once.
    let dir = world.dir.join("kim/three");
    std::fs::create_dir_all(&dir).unwrap();
    let three = common::open(&dir);
    core_app::testing::set_sync_manual(&three, true);
    three.set_account_server(&world.server.url).unwrap();
    let way = core_app::SignIn::Password {
        login: "kim".into(),
        password: common::sync::PASSWORD.into(),
    };
    three.sign_in(way, "Base 3", true).unwrap();
    world.round_of(&three, kim.user);
    let (of_tour, of_message) = (
        three.media_path(photo).unwrap(),
        three.message_file(id).unwrap(),
    );
    for path in [&of_tour, &of_message] {
        assert_eq!(std::fs::read(path).unwrap(), b"same bytes");
    }
    three.delete_message(id).unwrap();
    assert!(!of_message.exists());
    assert!(of_tour.is_file());
    assert_eq!(message(&world.b, kim.user, id).id, id);
}

#[test]
fn a_file_gone_from_the_disk_is_fetched_again() {
    let (world, kim) = chat("att-gone");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let image = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let track = full_tour(&world.b);
    let tour = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let before = chat_files(&kim_dir(&world, "one"), kim.user);
    assert_eq!(before.len(), 5);
    let state = |id| file_of(&attachment(&kim.one, alex, id));
    assert_eq!(state(image), AttachmentFile::Here);

    let folder = kim_dir(&world, "one")
        .join("chat")
        .join(kim.user.to_string());
    std::fs::remove_dir_all(&folder).unwrap();
    for id in [image, tour] {
        assert_eq!(state(id), AttachmentFile::NotFetched);
    }
    // The text note has no file.
    assert_eq!(parts_of(&attachment(&kim.one, alex, tour)), (4, 1));
    assert_eq!(kim.one.message_file(image), None);

    for id in [image, tour] {
        kim.one.fetch_message_files(id, false).unwrap();
        assert_eq!(state(id), AttachmentFile::Loading);
    }
    world.round_of(&kim.one, kim.user);
    for id in [image, tour] {
        assert_eq!(state(id), AttachmentFile::Here);
    }
    assert_eq!(parts_of(&attachment(&kim.one, alex, tour)), (4, 4));
    assert_eq!(chat_files(&kim_dir(&world, "one"), kim.user), before);
    let picture = kim.one.message_file(image).unwrap();
    assert_eq!(std::fs::read(picture).unwrap(), b"picture");

    // An own one that never reached the server is gone for good.
    let path = world.dir.join("lost.jpg");
    std::fs::write(&path, b"lost").unwrap();
    let lost = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    std::fs::remove_file(world.b.message_file(lost).unwrap()).unwrap();
    let lost = file_of(&attachment(&world.b, kim.user, lost));
    assert_eq!(lost, AttachmentFile::Failed);
}

#[derive(Default)]
struct Heard(Mutex<Vec<Vec<Uuid>>>, Mutex<Vec<SyncStatus>>);

impl Heard {
    fn of(&self, chat: Uuid) -> bool {
        self.0.lock().unwrap().concat().contains(&chat)
    }
}

impl AppListener for Heard {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}

    fn on_sync(&self, status: &SyncStatus) {
        self.1.lock().unwrap().push(status.clone());
    }

    fn on_sync_messages(&self, chats: &[Uuid]) {
        self.0.lock().unwrap().push(chats.to_vec());
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        let waited = start.elapsed();
        assert!(waited < Duration::from_secs(10), "in vain for: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_listener_hears_of_a_file_alone() {
    let (world, kim) = chat("att-listener");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let id = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    world.round(&world.b);
    let heard = Arc::new(Heard::default());
    let dir = world.dir.join("kim/three");
    std::fs::create_dir_all(&dir).unwrap();
    let three = common::open_with(&dir, heard.clone());
    three.set_account_server(&world.server.url).unwrap();
    let way = core_app::SignIn::Password {
        login: "kim".into(),
        password: common::sync::PASSWORD.into(),
    };
    three.sign_in(way, "Base 3", true).unwrap();
    let idle = || {
        let status = three.sync_status().unwrap();
        status.phase == SyncPhase::Idle && status.problem.is_none()
    };
    wait_until("the picture", || three.message_file(id).is_some() && idle());
    let chat = chat_id(alex, kim.user);
    let told = || heard.0.lock().unwrap().clone();
    wait_until("told of the message", || told().concat().contains(&chat));

    // Now only the file comes: no entry is new to this device.
    std::fs::remove_file(three.message_file(id).unwrap()).unwrap();
    let before = told().len();
    three.fetch_message_files(id, false).unwrap();
    wait_until("told of the file", || told().len() > before);
    assert_eq!(told()[before..], [vec![chat]]);
    assert!(three.message_file(id).is_some());
}

/// Another Base of `login` that runs by itself and watches the server, each
/// file taking `each`; its first round is over.
fn running_base(world: &World, login: &str, each: Duration) -> (App, Arc<Heard>) {
    let heard = Arc::new(Heard::default());
    let dir = world.dir.join(format!("{login}-running"));
    std::fs::create_dir_all(&dir).unwrap();
    let app = common::open_with(&dir, heard.clone());
    let timing = core_app::testing::SyncTiming {
        regular: Duration::from_secs(600),
        after_change: Duration::from_millis(50),
        ..Default::default()
    };
    core_app::testing::set_sync_timing(&app, timing);
    let address = slow_files(&world.server.url, each);
    app.set_account_server(&address).unwrap();
    let way = core_app::SignIn::Password {
        login: login.into(),
        password: common::sync::PASSWORD.into(),
    };
    app.sign_in(way, "Running", true).unwrap();
    wait_until("the first round", || {
        !app.contacts().unwrap().is_empty() && app.sync_status().unwrap().phase == SyncPhase::Idle
    });
    heard.1.lock().unwrap().clear();
    (app, heard)
}

fn photo_tour(app: &App, photos: usize) -> Uuid {
    let track = import(app);
    for n in 0..photos {
        add_photo(app, track, format!("photo {n}").as_bytes());
    }
    track
}

/// Nothing of a transfer that made way for a round showed as a failure.
fn assert_no_failure(heard: &Heard) {
    let statuses = heard.1.lock().unwrap();
    assert!(!statuses.is_empty());
    for status in statuses.iter() {
        assert_eq!(status.problem, None, "{status:?}");
        assert_ne!(status.phase, SyncPhase::Retrying, "{status:?}");
    }
}

#[test]
fn messages_go_on_while_files_come_in() {
    let (world, kim) = chat("att-busy-in");
    let alex = world.user;
    let (app, heard) = running_base(&world, "kim", Duration::from_millis(700));
    let track = photo_tour(&world.b, 8);
    let tour = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    world.round(&world.b);

    let here = || match app.chat_messages(alex).unwrap().first() {
        Some(message) => parts_of(message.attachment.as_ref().unwrap()).1,
        None => 0,
    };
    wait_until("told of the tour", || heard.of(chat_id(alex, kim.user)));
    assert!(here() < 8);

    // Both ways.
    let mine = app.send_message(alex, "Schon da").unwrap();
    wait_until("kim's text at the server", || {
        world.server_item(mine).is_some()
    });
    assert!(here() < 8);
    let other = world.b.send_message(kim.user, "Noch was").unwrap();
    world.round(&world.b);
    wait_until("alex's text", || {
        app.chat_messages(alex)
            .unwrap()
            .iter()
            .any(|m| m.id == other)
    });
    assert!(here() < 8);

    wait_until("all photos", || {
        parts_of(&attachment(&app, alex, tour)) == (8, 8)
    });
    assert_no_failure(&heard);
}

#[test]
fn messages_go_on_while_files_go_out() {
    let (world, kim) = chat("att-busy-out");
    let alex = world.user;
    let (app, heard) = running_base(&world, "alex", Duration::from_millis(700));
    let track = photo_tour(&app, 8);
    let tour = app.send_tour(kim.user, track, true, "").unwrap().id;
    let there = || {
        world.round_of(&kim.one, kim.user);
        let messages = kim.one.chat_messages(alex).unwrap();
        let tour = messages.iter().find(|m| m.id == tour);
        tour.map_or(0, |m| parts_of(m.attachment.as_ref().unwrap()).1)
    };
    wait_until("told of the tour", || heard.of(chat_id(alex, kim.user)));
    // As sent once the server's time of it came back, with the next pull.
    wait_until("the tour sent", || {
        message(&app, kim.user, tour).state == MessageState::Sent
    });
    assert!(there() < 8);

    let mine = app.send_message(kim.user, "Kommt gleich").unwrap();
    wait_until("alex's text at the server", || {
        world.server_item(mine).is_some()
    });
    assert!(there() < 8);
    let other = kim.one.send_message(alex, "Ja").unwrap();
    world.round_of(&kim.one, kim.user);
    wait_until("kim's text", || {
        app.chat_messages(kim.user)
            .unwrap()
            .iter()
            .any(|m| m.id == other)
    });
    assert!(there() < 8);

    wait_until("all photos", || there() == 8);
    assert_no_failure(&heard);
}

#[test]
fn many_small_files_do_not_mean_many_rounds() {
    let (world, kim) = chat("att-small");
    let (app, heard) = running_base(&world, "alex", Duration::ZERO);
    let start = world.server.log_lines().len();
    let track = photo_tour(&app, 60);
    app.send_tour(kim.user, track, true, "").unwrap();
    wait_until("all photos", || {
        world.round_of(&kim.one, kim.user);
        let messages = kim.one.chat_messages(world.user).unwrap();
        messages
            .first()
            .is_some_and(|m| parts_of(m.attachment.as_ref().unwrap()) == (60, 60))
    });
    // Each file that arrives wakes the watcher of this device as well.
    let puts = puts(&world, start).len();
    assert!(puts >= 60, "{puts}");
    let statuses = heard.1.lock().unwrap();
    let rounds = statuses.iter().filter(|s| s.phase == SyncPhase::Idle);
    let rounds = rounds.count();
    assert!(rounds < 15, "{rounds} rounds");
}

#[test]
fn an_old_server_gets_text_only() {
    let (world, kim) = chat("att-old-server");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let image = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let text = world.b.send_message(kim.user, "Hallo").unwrap();
    core_app::testing::sync_round_without_attachments(&world.b, alex).unwrap();
    assert_eq!(world.server_item(image), None);
    assert!(world.server_item(text).is_some());
    assert_eq!(
        message(&world.b, kim.user, image).state,
        MessageState::Pending
    );
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert_eq!(
        file_of(&attachment(&kim.one, alex, image)),
        AttachmentFile::Here
    );
}

#[test]
fn level_six_fetches_what_was_skipped() {
    let (world, kim) = chat("att-level");
    let path = picture(&world, b"picture");
    let id = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    world.round(&world.b);
    // An older version read past it.
    let server = rusqlite::Connection::open(world.dir.join("server/data/zerogrid.sqlite")).unwrap();
    let last: i64 = server
        .query_row(
            "SELECT last FROM sync_seq WHERE user_id = ?1",
            [kim.user],
            |row| row.get(0),
        )
        .unwrap();
    let app = rusqlite::Connection::open(kim_dir(&world, "one").join("app.sqlite")).unwrap();
    app.execute(
        "UPDATE accounts SET sync_level = 5, cursor = ?2 WHERE user_id = ?1",
        rusqlite::params![kim.user, last],
    )
    .unwrap();
    world.round_of(&kim.one, kim.user);
    assert_eq!(
        file_of(&attachment(&kim.one, world.user, id)),
        AttachmentFile::Here
    );
}

#[test]
fn a_refused_part_can_be_retried() {
    let (world, kim) = chat("att-refused-part");
    let alex = world.user;
    let track = import(&world.b);
    add_photo(&world.b, track, b"photo");
    add_note(&world.b, track, "Notiz");
    world.round(&world.b);
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    // kim is locked between the message and its parts.
    let accounts = world.server.accounts().unwrap();
    let data = world.dir.join("server/data/zerogrid.sqlite");
    let cut = wire(&world.server.url, move |n| {
        if n == 1 {
            let conn = rusqlite::Connection::open(&data).unwrap();
            conn.execute("UPDATE users SET disabled = 1 WHERE login = 'kim'", [])
                .unwrap();
        }
        Wire::Whole
    });
    let direct = world.b_storage().account(alex).unwrap().unwrap().server;
    reach_by(&world.b_dir, alex, &cut);
    world.round(&world.b);
    reach_by(&world.b_dir, alex, &direct);
    world.round(&world.b);
    let failed = MessageState::Failed {
        reason: "no_recipient".into(),
    };
    assert_eq!(message(&world.b, kim.user, sent.id).state, failed);

    accounts.set_disabled("kim", false).unwrap();
    world.b.retry_message(sent.id).unwrap();
    assert_eq!(
        message(&world.b, kim.user, sent.id).state,
        MessageState::Sent
    );
    assert_eq!(world.round(&world.b).pushed, 2);
    world.round_of(&kim.one, kim.user);
    assert_eq!(parts_of(&attachment(&kim.one, alex, sent.id)), (2, 2));
}

#[test]
fn a_refused_part_of_a_deleted_message_leaves_nothing() {
    let (world, kim) = chat("att-refused-deleted");
    let alex = world.user;
    let track = full_tour(&world.b);
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    let data = world.dir.join("server/data/zerogrid.sqlite");
    // The message arrives, its parts never reach the server.
    let cut = wire(&world.server.url, move |n| match n {
        1 => Wire::RequestLost,
        _ => Wire::Whole,
    });
    let direct = world.b_storage().account(alex).unwrap().unwrap().server;
    reach_by(&world.b_dir, alex, &cut);
    let lost = core_app::testing::sync_round(&world.b, alex, common::sync::WIFI, MAX_FILE_BYTES);
    assert!(lost.is_err());
    reach_by(&world.b_dir, alex, &direct);
    world.b.delete_message(sent.id).unwrap();
    let conn = rusqlite::Connection::open(&data).unwrap();
    conn.execute("UPDATE users SET disabled = 1 WHERE login = 'kim'", [])
        .unwrap();
    world.round(&world.b);
    assert_eq!(chat_files(&world.b_dir, alex), HashSet::new());
    assert_eq!(world.b.account_unsynced().unwrap().messages, 0);
}

#[test]
fn a_damaged_or_missing_own_file_fails_alone() {
    let (world, kim) = chat("att-damaged");
    let alex = world.user;
    let send = |bytes: &[u8]| {
        let path = picture(&world, bytes);
        world.b.send_picture(kim.user, &path, 4, 3, "").unwrap()
    };
    let (damaged, missing, good) = (send(b"damaged"), send(b"missing"), send(b"good"));
    let damaged_path = world.b.message_file(damaged).unwrap();
    std::fs::write(&damaged_path, b"DAMAGED").unwrap();
    std::fs::remove_file(world.b.message_file(missing).unwrap()).unwrap();
    let report = world.round(&world.b);
    assert_eq!(report.failed_files, 2, "{report:?}");
    for id in [damaged, missing] {
        assert_eq!(
            file_of(&attachment(&world.b, kim.user, id)),
            AttachmentFile::Failed
        );
    }
    world.round_of(&kim.one, kim.user);
    let file = |id| file_of(&attachment(&kim.one, alex, id));
    assert_eq!(file(good), AttachmentFile::Here);
    assert_eq!(file(damaged), AttachmentFile::Waiting);
    // Not tried again in every round.
    world.round(&world.b);
    assert_eq!(world.round(&world.b), quiet());
    // Deleted, it is not waited for.
    world.b.delete_message(damaged).unwrap();
    assert!(!damaged_path.exists());

    // Sent again, the content is whole again.
    let again = send(b"damaged");
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert_eq!(file(again), AttachmentFile::Here);
}

/// What a server of before would leave on kim's Base: the file of `id` is
/// still to be fetched and `size` bytes large, as its message says.
fn named_with_size(world: &World, kim: &Account, id: Uuid, size: u64) {
    let dir = kim_dir(world, "one");
    std::fs::remove_file(kim.one.message_file(id).unwrap()).unwrap();
    let mut storage = World::storage(&dir, kim.user);
    let row = storage.message_file(id, "file").unwrap().unwrap();
    let row = core_storage::MessageFile {
        size,
        held: false,
        ..row
    };
    storage.put_message_file(&row).unwrap();
}

#[test]
fn a_file_named_with_a_wrong_size_fails_alone() {
    let (world, kim) = chat("att-wrong-size");
    let alex = world.user;
    for (n, size) in [5000, 5].into_iter().enumerate() {
        let send = |bytes: String| {
            let path = picture(&world, bytes.as_bytes());
            world.b.send_picture(kim.user, &path, 4, 3, "").unwrap()
        };
        let wrong = send(format!("wrong size {n}"));
        let good = send(format!("good {n}"));
        world.round(&world.b);
        world.round_of(&kim.one, kim.user);
        named_with_size(&world, &kim, wrong, size);
        named_with_size(&world, &kim, good, 6);

        let report = world.round_of(&kim.one, kim.user);
        assert_eq!((report.failed_files, report.downloaded), (1, 1));
        let file = |id| file_of(&attachment(&kim.one, alex, id));
        assert_eq!(file(wrong), AttachmentFile::Failed);
        assert_eq!(file(good), AttachmentFile::Here);
        assert_eq!(world.round_of(&kim.one, kim.user), quiet());
    }
}

#[test]
fn a_lost_connection_fails_no_file() {
    let (world, kim) = chat("att-offline");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let id = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let direct = world.b_storage().account(alex).unwrap().unwrap().server;
    reach_by(&world.b_dir, alex, &common::closed_port());
    let round = core_app::testing::sync_round(&world.b, alex, common::sync::WIFI, MAX_FILE_BYTES);
    assert!(round.is_err());
    assert_eq!(
        file_of(&attachment(&world.b, kim.user, id)),
        AttachmentFile::Here
    );
    reach_by(&world.b_dir, alex, &direct);
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert!(kim.one.message_file(id).is_some());
}

#[test]
fn leftovers_go_at_the_first_round() {
    let (world, kim) = chat("att-leftovers");
    let alex = world.user;
    let path = picture(&world, b"picture");
    let id = world.b.send_picture(kim.user, &path, 4, 3, "").unwrap();
    let dir = world.b_dir.join("chat").join(alex.to_string());
    // What a crash leaves: a file nothing names, and one on its way in from
    // long ago. One on its way in now may be old itself, as a linked photo is.
    std::fs::write(dir.join(sha(b"unnamed")), b"unnamed").unwrap();
    let old = format!(
        "{}.new",
        Uuid::from_u128(0x018f_0000_0000_7000_8000_0000_0000_0001)
    );
    let now = format!("{}.new", Uuid::now_v7());
    for name in [&old, &now] {
        let file = std::fs::File::create(dir.join(name)).unwrap();
        file.set_modified(std::time::UNIX_EPOCH).unwrap();
    }
    // The rounds in this run are behind it: only a new run looks.
    world.round(&world.b);
    assert!(dir.join(&old).exists());
    let again = common::open(&world.b_dir);
    core_app::testing::set_sync_manual(&again, true);
    core_app::testing::open_account(&again, alex).unwrap();
    world.round(&again);
    let left = chat_files(&world.b_dir, alex);
    assert_eq!(left, HashSet::from([sha(b"picture"), now]));
    assert!(
        again
            .chat_messages(kim.user)
            .unwrap()
            .iter()
            .any(|m| m.id == id)
    );
}

#[test]
fn the_origin_travels_between_own_devices() {
    let (world, _kim) = chat("att-origin");
    let track = import(&world.b);
    let route = save_route(&world.b, "Zum See");
    let mut storage = world.b_storage();
    storage.set_track_taken(track, "Kim", false).unwrap();
    drop(storage);
    let conn = rusqlite::Connection::open(world.b_dir.join("app.sqlite")).unwrap();
    conn.execute("UPDATE routes SET taken_from = 'Kim'", [])
        .unwrap();
    world.round(&world.b);
    world.round(&world.a);
    let storage = world.a_storage();
    let there = storage.sync_track(track).unwrap();
    assert_eq!(
        (there.taken_from.as_deref(), there.counts),
        (Some("Kim"), false)
    );
    let there = storage.sync_route(route).unwrap();
    assert_eq!(there.taken_from.as_deref(), Some("Kim"));
    // Changing only whether it counts travels too.
    let mut storage = world.a_storage();
    storage.set_track_counts(track, true, now_ms()).unwrap();
    world.round(&world.a);
    world.round(&world.b);
    let here = world.b_storage().sync_track(track).unwrap();
    assert_eq!(
        (here.taken_from.as_deref(), here.counts),
        (Some("Kim"), true)
    );
}

#[test]
fn errors_store_nothing() {
    let (world, kim) = chat("att-errors");
    let path = picture(&world, b"picture");
    let b = &world.b;
    let route = save_route(b, "Zum See");
    let track = import(b);
    let of_kim = import(&kim.one);
    let flight = b
        .add_flight(HandTime {
            date: "2026-11-08".into(),
            start_ms: None,
            duration_s: None,
        })
        .unwrap();
    let long = "ä".repeat(4001);
    let point = PlacePoint {
        lat: 47.0,
        lon: 11.0,
        name: "Hier".into(),
        address: None,
    };
    let code = |result: Result<Uuid, AppError>| result.unwrap_err().code();
    let stranger = Uuid::now_v7();
    assert_eq!(
        code(b.send_picture(stranger, &path, 4, 3, "")),
        "no_such_contact"
    );
    assert_eq!(code(b.send_point(stranger, &point, "")), "no_such_contact");
    assert_eq!(code(b.send_route(stranger, route, "")), "no_such_contact");
    let tour =
        |track: Uuid, peer: Uuid, text: &str| b.send_tour(peer, track, true, text).map(|s| s.id);
    assert_eq!(code(tour(track, stranger, "")), "no_such_contact");
    assert_eq!(
        code(b.send_picture(kim.user, &path, 4, 3, &long)),
        "message_text"
    );
    assert_eq!(code(b.send_point(kim.user, &point, &long)), "message_text");
    assert_eq!(code(b.send_route(kim.user, route, &long)), "message_text");
    assert_eq!(code(tour(track, kim.user, &long)), "message_text");
    assert_eq!(code(tour(flight, kim.user, "")), "flight_activity");
    // Entries of another account.
    assert_eq!(code(tour(of_kim, kim.user, "")), "storage");
    assert_eq!(code(b.send_route(kim.user, Uuid::now_v7(), "")), "storage");
    let nowhere = PlacePoint {
        lat: f64::NAN,
        ..point.clone()
    };
    assert_eq!(code(b.send_point(kim.user, &nowhere, "")), "storage");
    let absent = world.dir.join("absent.jpg");
    assert_eq!(
        code(b.send_picture(kim.user, &absent, 4, 3, "")),
        "media_file"
    );
    // The last check fails after the file was placed.
    assert_eq!(code(b.send_picture(kim.user, &path, 0, 3, "")), "storage");
    let conn = rusqlite::Connection::open(world.b_dir.join("app.sqlite")).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER no_more BEFORE INSERT ON messages BEGIN SELECT RAISE(ABORT, 'no'); END;",
    )
    .unwrap();
    assert_eq!(code(b.send_picture(kim.user, &path, 4, 3, "")), "storage");
    add_photo(b, track, b"photo");
    assert_eq!(code(tour(track, kim.user, "")), "storage");
    assert!(b.chat_messages(kim.user).unwrap().is_empty());
    assert_eq!(chat_files(&world.b_dir, world.user), HashSet::new());

    b.lock().unwrap();
    assert_eq!(
        code(b.send_point(kim.user, &point, "")),
        "account_not_signed_in"
    );
}

#[test]
fn points_not_here_yet_cannot_be_sent() {
    let (world, kim) = chat("att-no-points");
    let track = import(&world.b);
    world.round(&world.b);
    // The points are at the server, not on the Trail.
    let items = world.server_items();
    let points = items.iter().find(|i| i.item.id == track).unwrap();
    let stored = world.stored(&points.item.files[0]);
    let kept = std::fs::read(&stored).unwrap();
    std::fs::write(&stored, vec![0; kept.len()]).unwrap();
    world.round(&world.a);
    let error = world.a.send_tour(kim.user, track, true, "");
    assert!(
        matches!(error, Err(AppError::AttachmentNotHere)),
        "{error:?}"
    );
    assert!(world.a.chat_messages(kim.user).unwrap().is_empty());
    assert_eq!(chat_files(&world.a_dir(), world.user), HashSet::new());
}

#[test]
fn an_unknown_attachment_is_shown_as_such() {
    let (world, kim) = chat("att-unknown");
    let alex = world.user;
    let id = world.b.send_message(kim.user, "Hier bin ich").unwrap();
    world.round(&world.b);
    // As a newer server would deliver it.
    let server = rusqlite::Connection::open(world.dir.join("server/data/zerogrid.sqlite")).unwrap();
    server
        .execute(
            "UPDATE items SET format = 2,
                 data = json_set(data, '$.attachment', json('{\"type\":\"live\",\"until_ms\":9}'))
             WHERE id = ?1",
            [id],
        )
        .unwrap();
    world.round_of(&kim.one, kim.user);
    let view = message(&kim.one, alex, id);
    assert_eq!(view.attachment, Some(AttachmentView::Unknown));
    let chats = kim.one.chats().unwrap();
    assert_eq!(chats[0].last_attachment.as_deref(), Some("unknown"));
}

#[test]
fn parts_stay_off_the_tours() {
    let (world, kim) = chat("att-own-kind");
    let track = import(&world.b);
    add_note(&world.b, track, "Notiz");
    world.b.send_tour(kim.user, track, true, "").unwrap();
    world.round(&world.b);
    let items = world.server_items();
    let parts: Vec<_> = items
        .iter()
        .filter(|i| i.item.kind == KIND_MESSAGE_PART)
        .collect();
    assert_eq!(parts.len(), 1);
    let mark = world
        .b_storage()
        .sync_mark(SyncKind::MessagePart, parts[0].item.id)
        .unwrap()
        .unwrap();
    assert_eq!(mark.rev, mark.synced_rev);
    world.round(&world.a);
    assert_eq!(world.a.track_detail(track).unwrap().media.len(), 1);
}

/// The switch is one of the device: it stays without an account.
#[test]
fn pictures_are_made_smaller_unless_switched_off() {
    let (world, _kim) = chat("full-pictures");
    assert!(!world.b.full_pictures().unwrap());
    world.b.set_full_pictures(true).unwrap();
    assert!(world.b.full_pictures().unwrap());
    assert!(!world.a.full_pictures().unwrap());
    world.b.lock().unwrap();
    assert!(world.b.full_pictures().unwrap());
    world.b.set_full_pictures(false).unwrap();
    assert!(!world.b.full_pictures().unwrap());
}

#[test]
fn a_call_line_is_shown() {
    let (world, kim) = chat("att-call");
    let alex = world.user;
    let id = world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    // As the server writes it when a call ends.
    let server = rusqlite::Connection::open(world.dir.join("server/data/zerogrid.sqlite")).unwrap();
    let cases = [
        ("answered", Some(272), CallOutcome::Answered, "call"),
        ("cancelled", None, CallOutcome::Cancelled, "call_missed"),
    ];
    for (n, (word, duration_s, outcome, preview)) in cases.into_iter().enumerate() {
        let attachment = serde_json::json!({
            "type": "call", "call": Uuid::from_u128(1), "outcome": word, "duration_s": duration_s,
        });
        // A new number each time, so that the next round fetches it.
        server
            .execute(
                "UPDATE items SET format = 2, seq = seq + 1000 * ?3,
                     data = json_set(data, '$.text', '', '$.attachment', json(?2))
                 WHERE id = ?1",
                rusqlite::params![id, attachment.to_string(), n as i64 + 1],
            )
            .unwrap();
        // The device keeps what it has of a message: the other one starts over.
        let app = if n == 0 { &kim.one } else { &kim.two };
        world.round_of(app, kim.user);
        let view = message(app, alex, id);
        assert_eq!(
            view.attachment,
            Some(AttachmentView::Call {
                outcome,
                duration_s
            })
        );
        let chats = app.chats().unwrap();
        assert_eq!(chats[0].last_attachment.as_deref(), Some(preview));
    }
}
