//! Looking at tours and routes others sent, and making them one's own: alex
//! sends from the Base `b`, kim takes over on the Base `one` and has the
//! Trail `two` as second device. A real test server, rounds run by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Barrier;

use common::chat::{add, add_note, add_photo, attachment, chat, kim_dir, save_route};
use common::sync::{Account, WIFI, World, quiet};
use core_app::{App, AppError, AttachmentFile, AttachmentView, MediaInput, TakenKind, TakenOver};
use core_stats::{Metric, Query};
use core_storage::{MediaKind, MediaRecord, MediaSource, Storage};
use core_sync::chat::taken_id;
use core_sync::items::{PushOutcome, sha_from_hex, sha_hex};
use core_sync::points::{decode_points, encode_points};
use core_track::{Activity, SegmentReason, TrackPoint};
use uuid::Uuid;

/// A bike tour with a section on foot.
const TWO_SECTIONS: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Runde</name><type>bike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 <trkseg><trkpt lat="47.002" lon="11.5"><time>2026-01-15T08:10:00Z</time></trkpt>
 <trkpt lat="47.003" lon="11.5"><time>2026-01-15T08:11:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

fn tour(app: &App) -> Uuid {
    let track = app.import_gpx(TWO_SECTIONS, None).unwrap()[0].id;
    app.set_section_activity(track, 1, Activity::Hike).unwrap();
    track
}

fn note_in(app: &App, track: Uuid, section: Option<usize>, text: &str) -> Uuid {
    let input = MediaInput {
        kind: MediaKind::Text,
        source: MediaSource::Typed,
        file: None,
        text: Some(text.into()),
        time_ms: Some(1_768_464_060_000),
        lat: Some(47.0),
        lon: Some(11.0),
    };
    let added = app.add_track_media(track, section, input).unwrap();
    added.record.id
}

/// alex sends `track` with its media, and it arrives at kim's Base.
fn sent(world: &World, kim: &Account, track: Uuid) -> Uuid {
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    assert_eq!(sent.left_out, 0);
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    sent.id
}

/// Rounds of both of kim's devices until everything is everywhere; then
/// nothing is left to do: no device sends the other's state back.
fn settle(world: &World, kim: &Account) {
    for _ in 0..3 {
        world.round_of(&kim.one, kim.user);
        world.round_of(&kim.two, kim.user);
    }
    assert_eq!(world.round_of(&kim.one, kim.user), quiet());
    assert_eq!(world.round_of(&kim.two, kim.user), quiet());
}

/// Takes the photos of `track` to a Trail too.
fn with_photos(world: &World, kim: &Account, track: Uuid) {
    kim.two.sync_fetch_track(track, true).unwrap();
    world.round_of(&kim.two, kim.user);
}

fn kim_storage(world: &World, device: &str, kim: &Account) -> Storage {
    World::storage(&kim_dir(world, device), kim.user)
}

fn raw(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("app.sqlite")).unwrap()
}

fn media(app: &App, track: Uuid) -> Vec<MediaRecord> {
    let detail = app.track_detail(track).unwrap();
    detail.media.into_iter().map(|m| m.record).collect()
}

fn texts(app: &App, track: Uuid) -> Vec<String> {
    let mut texts: Vec<String> = media(app, track)
        .into_iter()
        .filter_map(|m| m.text)
        .collect();
    texts.sort();
    texts
}

/// The contents of the photos and voice notes of a tour, sorted.
fn contents(app: &App, track: Uuid) -> Vec<Vec<u8>> {
    let media = media(app, track).into_iter();
    let mut contents: Vec<Vec<u8>> = media
        .filter(|m| m.file.is_some())
        .map(|m| std::fs::read(app.media_path(m.id).unwrap()).unwrap())
        .collect();
    contents.sort();
    contents
}

fn media_files(dir: &Path) -> HashSet<String> {
    let entries = std::fs::read_dir(dir.join("media")).unwrap();
    let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
    names.collect()
}

fn tracks(app: &App) -> Vec<Uuid> {
    let tracks = app.list_tracks().unwrap();
    tracks.into_iter().map(|t| t.id).collect()
}

fn taken(app: &App, peer: Uuid, message: Uuid) -> Option<Uuid> {
    match attachment(app, peer, message) {
        AttachmentView::Tour { taken, .. } | AttachmentView::Route { taken, .. } => taken,
        other => panic!("nothing to take over: {other:?}"),
    }
}

/// Where the points or the plan of `message` lie at kim's Base.
fn chat_file(world: &World, kim: &Account, message: Uuid, role: &str) -> PathBuf {
    let file = kim_storage(world, "one", kim).message_file(message, role);
    kim_dir(world, "one")
        .join("chat")
        .join(kim.user.to_string())
        .join(sha_hex(&file.unwrap().unwrap().sha256))
}

fn code<T: std::fmt::Debug>(result: Result<T, AppError>) -> &'static str {
    result.unwrap_err().code()
}

fn counted_tours(app: &App) -> (u32, u32) {
    let query = Query {
        period: None,
        previous: None,
        bars: Vec::new(),
        metric: Metric::Distance,
    };
    let view = app.tour_statistics(&query).unwrap();
    (view.statistics.sums.tours, view.waiting)
}

#[test]
fn a_route_becomes_my_own() {
    let (world, kim) = chat("take-route");
    let alex = world.user;
    let route = save_route(&world.b, "Zum See");
    let message = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert_eq!(taken(&kim.one, alex, message), None);

    let over = kim.one.take_over(message).unwrap();
    assert_eq!(
        over,
        TakenOver {
            item: taken_id(kim.user, message, message, 0),
            kind: TakenKind::Route,
            added: 0,
            missing: 0,
            existed: false,
        }
    );
    assert!(core_app::testing::take_sync_asked(&kim.one));
    assert_ne!(over.item, route);
    assert_eq!(taken(&kim.one, alex, message), Some(over.item));
    let mine = kim.one.saved_routes().unwrap();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].name, "Zum See");
    assert_eq!(mine[0].taken_from.as_deref(), Some("Alex"));
    let theirs = world.b.saved_routes().unwrap();
    assert_eq!(
        (mine[0].distance_m, &mine[0].profile),
        (theirs[0].distance_m, &theirs[0].profile)
    );
    let plan = |storage: Storage, id: Uuid| storage.route_plan(id).unwrap();
    assert_eq!(
        plan(kim_storage(&world, "one", &kim), over.item),
        plan(world.b_storage(), route)
    );

    // From now on each has their own.
    kim.one.rename_route(over.item, "Mein Weg").unwrap();
    assert!(kim.one.take_over(message).unwrap().existed);
    world.b.delete_route(route).unwrap();
    world.b.delete_message(message).unwrap();
    world.round(&world.b);
    settle(&world, &kim);
    for app in [&kim.one, &kim.two] {
        let routes = app.saved_routes().unwrap();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].name, "Mein Weg");
        assert_eq!(routes[0].taken_from.as_deref(), Some("Alex"));
    }
    world.round(&world.b);
    assert!(world.b.saved_routes().unwrap().is_empty());
}

#[test]
fn a_tour_becomes_my_own() {
    let (world, kim) = chat("take-tour");
    let alex = world.user;
    let track = tour(&world.b);
    add_photo(&world.b, track, b"photo one");
    add(
        &world.b,
        track,
        MediaKind::Voice,
        Some(b"voice"),
        Some("Gesprochen"),
    );
    note_in(&world.b, track, Some(1), "Zu Fuß");
    note_in(&world.b, track, None, "Schön war's");
    let message = sent(&world, &kim, track);

    let over = kim.one.take_over(message).unwrap();
    assert_eq!(over.item, taken_id(kim.user, message, message, 0));
    assert_eq!(
        (over.kind, over.added, over.missing, over.existed),
        (TakenKind::Tour, 4, 0, false)
    );
    assert_eq!(taken(&kim.one, alex, message), Some(over.item));

    let theirs = world.b.track_detail(track).unwrap();
    let mine = kim.one.track_detail(over.item).unwrap();
    assert_eq!(mine.record.name.as_deref(), Some("Runde"));
    assert_eq!(mine.record.activity, Activity::Bike);
    assert_eq!(mine.record.taken_from.as_deref(), Some("Alex"));
    assert!(!mine.record.counts);
    assert_eq!(mine.line, theirs.line);
    // Computed as at the sender; only a terrain model may add to them.
    assert_eq!(mine.record.stats, theirs.record.stats);
    let sections = |d: &core_app::TrackDetail| {
        let sections = d.sections.iter();
        sections
            .map(|s| (s.activity, s.reason))
            .collect::<Vec<(Activity, SegmentReason)>>()
    };
    assert_eq!(sections(&mine), sections(&theirs));
    assert_eq!(mine.sections[1].activity, Activity::Hike);

    // Each medium in its section, and its file of its own.
    let placed = |d: &core_app::TrackDetail| {
        let media = d.media.iter();
        let mut placed: Vec<_> = media
            .map(|m| {
                let r = &m.record;
                (r.text.clone(), r.kind.as_str(), m.section, r.time_ms, r.lat)
            })
            .collect();
        placed.sort_by(|a, b| a.partial_cmp(b).unwrap());
        placed
    };
    assert_eq!(placed(&mine), placed(&theirs));
    assert_eq!(
        contents(&kim.one, over.item),
        [b"photo one".to_vec(), b"voice".to_vec()]
    );

    // No id of the sender or of the message is used again.
    let storage = kim_storage(&world, "one", &kim);
    let own: HashSet<Uuid> = storage
        .segment_ids(over.item)
        .unwrap()
        .into_iter()
        .chain(mine.media.iter().map(|m| m.record.id))
        .chain([over.item])
        .collect();
    let parts = storage.message_parts(message).unwrap();
    let others: HashSet<Uuid> = world
        .b_storage()
        .segment_ids(track)
        .unwrap()
        .into_iter()
        .chain(theirs.media.iter().map(|m| m.record.id))
        .chain(parts.iter().map(|p| p.id))
        .chain([track, message])
        .collect();
    assert_eq!((own.len(), others.len()), (7, 12));
    assert!(own.is_disjoint(&others));

    // Deleting the message takes nothing away.
    kim.one.delete_message(message).unwrap();
    assert_eq!(contents(&kim.one, over.item).len(), 2);

    settle(&world, &kim);
    with_photos(&world, &kim, over.item);
    let second = kim.two.track_detail(over.item).unwrap();
    assert_eq!(second.record.taken_from.as_deref(), Some("Alex"));
    assert!(!second.record.counts);
    assert_eq!(second.line, mine.line);
    assert_eq!(placed(&second), placed(&mine));
    assert_eq!(contents(&kim.two, over.item).len(), 2);
    assert_eq!(world.b.track_detail(track).unwrap().media.len(), 4);
}

/// alex's tour with a small and a large photo in a message, of which only the
/// small one is at kim's Base.
fn half_arrived(world: &World, kim: &Account) -> (Uuid, Vec<u8>) {
    let track = tour(&world.b);
    let large = vec![7u8; 10_000];
    add_photo(&world.b, track, b"small");
    add_photo(&world.b, track, &large);
    let sent = world.b.send_tour(kim.user, track, true, "").unwrap();
    world.round_with(&world.b, WIFI, 5_000);
    world.round_of(&kim.one, kim.user);
    (sent.id, large)
}

#[test]
fn taking_over_twice_adds_what_was_missing() {
    let (world, kim) = chat("take-twice");
    let (message, large) = half_arrived(&world, &kim);
    let first = kim.one.take_over(message).unwrap();
    assert_eq!(
        (first.added, first.missing, first.existed),
        (1, 1, false),
        "{first:?}"
    );
    kim.one.rename_track(first.item, "Mit Alex").unwrap();
    let small = media(&kim.one, first.item)[0].id;
    kim.one.delete_media(small).unwrap();
    core_app::testing::take_sync_asked(&kim.one);

    // Nothing new yet: nothing changes.
    let again = kim.one.take_over(message).unwrap();
    assert_eq!(
        (again.item, again.added, again.missing, again.existed),
        (first.item, 0, 1, true)
    );
    assert!(!core_app::testing::take_sync_asked(&kim.one));

    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let second = kim.one.take_over(message).unwrap();
    assert_eq!(
        (second.item, second.added, second.missing, second.existed),
        (first.item, 1, 0, true)
    );
    assert_eq!(tracks(&kim.one), [first.item]);
    let record = kim.one.track_detail(first.item).unwrap().record;
    assert_eq!(record.name.as_deref(), Some("Mit Alex"));
    assert_eq!(contents(&kim.one, first.item), [large]);
    let third = kim.one.take_over(message).unwrap();
    assert_eq!((third.added, third.missing), (0, 0));
    // The file of the deleted photo went, and nothing is left on its way in.
    assert_eq!(media_files(&kim_dir(&world, "one")).len(), 1);
    let chat = kim_dir(&world, "one")
        .join("chat")
        .join(kim.user.to_string());
    for entry in std::fs::read_dir(chat).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        assert!(sha_from_hex(&name).is_some(), "{name}");
    }
}

/// `(missing, can_add)` of a tour in a message.
fn lack_of(app: &App, peer: Uuid, message: Uuid) -> (u32, u32) {
    match attachment(app, peer, message) {
        AttachmentView::Tour {
            missing, can_add, ..
        } => (missing, can_add),
        other => panic!("no tour: {other:?}"),
    }
}

#[test]
fn the_tour_says_what_it_lacks() {
    let (world, kim) = chat("take-lacks");
    let alex = world.user;
    let (message, _) = half_arrived(&world, &kim);
    let over = kim.one.take_over(message).unwrap();
    assert_eq!((over.added, over.missing), (1, 1));
    assert_eq!(lack_of(&kim.one, alex, message), (1, 0));

    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert_eq!(lack_of(&kim.one, alex, message), (1, 1));

    let more = kim.one.take_over(message).unwrap();
    assert_eq!((more.added, more.missing), (1, 0));
    assert_eq!(lack_of(&kim.one, alex, message), (0, 0));
}

#[test]
fn nothing_is_missing_before_taking_over() {
    let (world, kim) = chat("take-lacks-before");
    let (message, _) = half_arrived(&world, &kim);
    assert_eq!(lack_of(&kim.one, world.user, message), (0, 0));
    // Not even with parts that have not arrived at all.
    raw(&kim_dir(&world, "one"))
        .execute("DELETE FROM message_parts", [])
        .unwrap();
    assert_eq!(lack_of(&kim.one, world.user, message), (0, 0));
}

#[test]
fn parts_still_to_come_count_as_missing_in_the_view() {
    let (world, kim) = chat("take-lacks-to-come");
    let track = tour(&world.b);
    add_note(&world.b, track, "Eins");
    let message = sent(&world, &kim, track);
    raw(&kim_dir(&world, "one"))
        .execute("DELETE FROM message_parts", [])
        .unwrap();
    kim.one.take_over(message).unwrap();
    assert_eq!(lack_of(&kim.one, world.user, message), (1, 0));
}

#[test]
fn a_photo_deleted_from_the_copy_is_not_missing() {
    let (world, kim) = chat("take-lacks-deleted");
    let track = tour(&world.b);
    add_photo(&world.b, track, b"one");
    add_photo(&world.b, track, b"two");
    let message = sent(&world, &kim, track);
    let over = kim.one.take_over(message).unwrap();
    assert_eq!(lack_of(&kim.one, world.user, message), (0, 0));
    kim.one
        .delete_media(media(&kim.one, over.item)[0].id)
        .unwrap();
    assert_eq!(lack_of(&kim.one, world.user, message), (0, 0));
    // As what taking over again would do.
    let again = kim.one.take_over(message).unwrap();
    assert_eq!((again.added, again.missing), (0, 0));
}

/// Parts that `take_over` refuses are missing for good: nothing to add.
#[test]
fn unusable_parts_can_not_be_added() {
    let (world, kim) = chat("take-lacks-unusable");
    let alex = world.user;
    let track = tour(&world.b);
    add_note(&world.b, track, "Leer");
    add_photo(&world.b, track, b"photo");
    add_photo(&world.b, track, b"other");
    let message = sent(&world, &kim, track);
    let conn = raw(&kim_dir(&world, "one"));
    let plain = "SELECT id FROM message_parts WHERE json_extract(data_json, '$.text') IS NULL";
    conn.execute(
        "UPDATE message_parts SET data_json = json_set(data_json, '$.text', ' ')
         WHERE json_extract(data_json, '$.text') = 'Leer'",
        [],
    )
    .unwrap();
    // A photo of a kind and source that do not fit.
    let sql = format!(
        "UPDATE message_parts SET data_json = json_set(data_json, '$.source', 'typed')
         WHERE id = ({plain} ORDER BY id LIMIT 1)"
    );
    assert_eq!(conn.execute(&sql, []).unwrap(), 1);
    // A photo that has no file row.
    let sql = format!("DELETE FROM message_files WHERE item = ({plain} ORDER BY id DESC LIMIT 1)");
    assert_eq!(conn.execute(&sql, []).unwrap(), 1);
    assert_eq!(lack_of(&kim.one, alex, message), (0, 0));
    let over = kim.one.take_over(message).unwrap();
    assert_eq!((over.added, over.missing), (0, 3));
    assert_eq!(lack_of(&kim.one, alex, message), (3, 0));
}

#[test]
fn the_second_device_says_the_same() {
    let (world, kim) = chat("take-lacks-second");
    let alex = world.user;
    let (message, _) = half_arrived(&world, &kim);
    kim.one.take_over(message).unwrap();
    settle(&world, &kim);
    assert_eq!(lack_of(&kim.one, alex, message), (1, 0));
    assert_eq!(lack_of(&kim.two, alex, message), (1, 0));
    // The file comes: both see that more can be added; only the first takes.
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    kim.two.fetch_message_files(message, true).unwrap();
    settle(&world, &kim);
    assert_eq!(lack_of(&kim.one, alex, message), (1, 1));
    assert_eq!(lack_of(&kim.two, alex, message), (1, 1));
    kim.one.take_over(message).unwrap();
    settle(&world, &kim);
    assert_eq!(lack_of(&kim.one, alex, message), (0, 0));
    assert_eq!(lack_of(&kim.two, alex, message), (0, 0));
}

#[test]
fn parts_still_to_come_are_missing() {
    let (world, kim) = chat("take-parts");
    let track = tour(&world.b);
    add_note(&world.b, track, "Eins");
    let message = sent(&world, &kim, track);
    let conn = raw(&kim_dir(&world, "one"));
    conn.execute("DELETE FROM message_parts", []).unwrap();
    let over = kim.one.take_over(message).unwrap();
    assert_eq!((over.added, over.missing), (0, 1));
}

#[test]
fn what_another_device_deleted_stays_away() {
    let (world, kim) = chat("take-deleted-there");
    let track = tour(&world.b);
    add_note(&world.b, track, "Eins");
    add_note(&world.b, track, "Zwei");
    add_note(&world.b, track, "Drei");
    let message = sent(&world, &kim, track);
    world.round_of(&kim.two, kim.user);
    let over = kim.one.take_over(message).unwrap();
    let delete = |text: &str| {
        let media = media(&kim.one, over.item).into_iter();
        let found = media.filter(|m| m.text.as_deref() == Some(text));
        for medium in found {
            kim.one.delete_media(medium.id).unwrap();
        }
    };
    // Deleted before the other device ever saw it.
    delete("Eins");
    settle(&world, &kim);
    assert_eq!(texts(&kim.two, over.item), ["Drei", "Zwei"]);
    // And one it had.
    delete("Zwei");
    settle(&world, &kim);
    assert_eq!(texts(&kim.two, over.item), ["Drei"]);

    kim.two.fetch_message_files(message, true).unwrap();
    world.round_of(&kim.two, kim.user);
    let there = kim.two.take_over(message).unwrap();
    assert_eq!(
        (there.item, there.added, there.missing, there.existed),
        (over.item, 0, 0, true)
    );
    settle(&world, &kim);
    for app in [&kim.one, &kim.two] {
        assert_eq!(texts(app, over.item), ["Drei"]);
    }
}

#[test]
fn a_deleted_copy_can_be_taken_again() {
    let (world, kim) = chat("take-again");
    let alex = world.user;
    let track = tour(&world.b);
    add_photo(&world.b, track, b"photo");
    let message = sent(&world, &kim, track);
    let route = save_route(&world.b, "Zum See");
    let with_route = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    for n in 0..3 {
        let over = kim.one.take_over(message).unwrap();
        assert_eq!(over.item, taken_id(kim.user, message, message, n));
        assert_eq!((over.added, over.existed), (1, false));
        assert_eq!(taken(&kim.one, alex, message), Some(over.item));
        assert_eq!(contents(&kim.one, over.item), [b"photo".to_vec()]);
        let mine = kim.one.take_over(with_route).unwrap();
        assert_eq!(mine.item, taken_id(kim.user, with_route, with_route, n));
        assert_eq!(taken(&kim.one, alex, with_route), Some(mine.item));
        settle(&world, &kim);
        assert_eq!(tracks(&kim.two), [over.item]);
        // Deleted on either device.
        let app = if n == 0 { &kim.one } else { &kim.two };
        app.delete_track(over.item).unwrap();
        app.delete_route(mine.item).unwrap();
        settle(&world, &kim);
        assert_eq!(taken(&kim.one, alex, message), None);
        assert_eq!(taken(&kim.one, alex, with_route), None);
        assert!(tracks(&kim.one).is_empty());
    }
}

/// A sender can work out the id of the copy. The server keeps each id for one
/// entry only: a copy under the id of a message would never get there.
#[test]
fn a_copy_never_has_the_id_of_a_message() {
    let (world, kim) = chat("take-used-id");
    let alex = world.user;
    let track = tour(&world.b);
    add_note(&world.b, track, "Pause");
    let message = sent(&world, &kim, track);
    let route = save_route(&world.b, "Zum See");
    let with_route = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    let text = world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    let resend = |of: Uuid, id: Uuid| {
        let mut item = world.server_item(of).unwrap();
        item.id = id;
        if let Some(data) = item.data.as_object_mut() {
            data.remove("server_at_ms");
        }
        let outcomes = world.client().push(&[item]).unwrap();
        assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
    };
    // Those of the tour: a message, a part, and a message kim deletes.
    let tour_id = |n| taken_id(kim.user, message, message, n);
    let items = world.server_items();
    let part = items.iter().find(|i| i.item.parent == Some(message));
    resend(text, tour_id(0));
    resend(part.unwrap().item.id, tour_id(1));
    resend(text, tour_id(2));
    resend(text, taken_id(kim.user, with_route, with_route, 0));
    settle(&world, &kim);
    kim.one.delete_message(tour_id(2)).unwrap();
    assert_eq!(taken(&kim.one, alex, message), None);

    let over = kim.one.take_over(message).unwrap();
    assert_eq!(over.item, tour_id(3));
    let mine = kim.one.take_over(with_route).unwrap();
    assert_eq!(mine.item, taken_id(kim.user, with_route, with_route, 1));
    settle(&world, &kim);
    for app in [&kim.one, &kim.two] {
        assert_eq!(tracks(app), [over.item]);
        assert_eq!(taken(app, alex, message), Some(over.item));
        assert_eq!(taken(app, alex, with_route), Some(mine.item));
    }
    assert!(kim.one.take_over(message).unwrap().existed);
}

/// The other device hears of everything at once: a copy deleted, which it
/// never had, and the one made after.
#[test]
fn a_second_copy_is_found_by_a_device_that_never_saw_the_first() {
    let (world, kim) = chat("take-unseen");
    let alex = world.user;
    let track = tour(&world.b);
    add_note(&world.b, track, "Pause");
    let message = sent(&world, &kim, track);
    let route = save_route(&world.b, "Zum See");
    let with_route = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let take = |app: &App| [message, with_route].map(|id| app.take_over(id).unwrap());
    // Twice deleted, so that more than one attempt is unknown there.
    for _ in 0..2 {
        let [tour, route] = take(&kim.one);
        world.round_of(&kim.one, kim.user);
        kim.one.delete_track(tour.item).unwrap();
        kim.one.delete_route(route.item).unwrap();
        world.round_of(&kim.one, kim.user);
    }
    let [tour, route] = take(&kim.one).map(|over| over.item);
    assert_eq!(tour, taken_id(kim.user, message, message, 2));
    world.round_of(&kim.one, kim.user);

    world.round_of(&kim.two, kim.user);
    assert_eq!(taken(&kim.two, alex, message), Some(tour));
    assert_eq!(taken(&kim.two, alex, with_route), Some(route));
    let there = take(&kim.two);
    assert_eq!(there.map(|over| over.item), [tour, route]);
    assert!(there.iter().all(|over| over.existed && over.added == 0));
    settle(&world, &kim);
    for app in [&kim.one, &kim.two] {
        assert_eq!(tracks(app), [tour]);
        let routes = app.saved_routes().unwrap();
        assert_eq!(routes.iter().map(|r| r.id).collect::<Vec<_>>(), [route]);
        assert_eq!(texts(app, tour), ["Pause"]);
    }
    // Deleted there, the next one comes after it, not under an unknown one.
    kim.two.delete_route(route).unwrap();
    assert_eq!(taken(&kim.two, alex, with_route), None);
    kim.two.fetch_message_files(with_route, true).unwrap();
    world.round_of(&kim.two, kim.user);
    let next = kim.two.take_over(with_route).unwrap();
    assert_eq!(next.item, taken_id(kim.user, with_route, with_route, 3));
}

/// A tour that cannot be read does not stop the rounds when a medium of it
/// this device never had was deleted.
#[test]
fn a_damaged_tour_does_not_stop_the_rounds() {
    let (world, kim) = chat("take-damaged-row");
    let track = tour(&world.b);
    let message = sent(&world, &kim, track);
    let over = kim.one.take_over(message).unwrap().item;
    let own = tour(&kim.one);
    settle(&world, &kim);
    let conn = raw(&kim_dir(&world, "two"));
    for damage in ["stats_json = '{'", "activity = 'swim'"] {
        conn.execute(&format!("UPDATE tracks SET {damage}"), [])
            .unwrap();
        let notes = [over, own].map(|track| {
            let note = add_note(&kim.one, track, "Weg damit");
            kim.one.delete_media(note).unwrap();
            note
        });
        world.round_of(&kim.one, kim.user);
        world.round_of(&kim.two, kim.user);
        let storage = kim_storage(&world, "two", &kim);
        let known = notes.map(|note| storage.media_known(note).unwrap());
        // Only of the one taken over is the deletion kept.
        assert_eq!(known, [true, false], "{damage}");
    }
}

/// The profile follows the plan, not what the message says of it; without a
/// name the route is called "Route".
#[test]
fn a_route_is_stored_as_saving_does() {
    let (world, kim) = chat("take-route-label");
    let route = save_route(&world.b, "Zum See");
    let message = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let conn = raw(&kim_dir(&world, "one"));
    for (name, stored) in [("Zum See", "Zum See"), (" ", "Route"), ("", "Route")] {
        conn.execute(
            "UPDATE messages SET attachment_json = json_set(attachment_json,
                 '$.profile', 'rocket', '$.name', ?1)
             WHERE attachment_json IS NOT NULL",
            [name],
        )
        .unwrap();
        let over = kim.one.take_over(message).unwrap();
        let mine = kim.one.saved_routes().unwrap();
        assert_eq!((mine.len(), mine[0].id), (1, over.item));
        assert_eq!(
            (mine[0].name.as_str(), mine[0].profile.as_str()),
            (stored, "manual")
        );
        kim.one.delete_route(over.item).unwrap();
    }
}

#[test]
fn two_devices_take_over_one_tour() {
    let (world, kim) = chat("take-two-devices");
    let track = tour(&world.b);
    add_photo(&world.b, track, b"photo one");
    add_photo(&world.b, track, b"photo two");
    add_note(&world.b, track, "Pause");
    let message = sent(&world, &kim, track);
    let route = save_route(&world.b, "Zum See");
    let with_route = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    world.round_of(&kim.two, kim.user);
    for message in [message, with_route] {
        kim.two.fetch_message_files(message, true).unwrap();
    }
    world.round_of(&kim.two, kim.user);

    // The Trail first, so that the Base sends the later state.
    let there = kim.two.take_over(message).unwrap();
    let here = kim.one.take_over(message).unwrap();
    assert_eq!(there, here);
    assert_eq!((here.added, here.missing), (3, 0));
    let routes = [&kim.two, &kim.one].map(|app| app.take_over(with_route).unwrap());
    assert_eq!(routes[0], routes[1]);

    settle(&world, &kim);
    for app in [&kim.one, &kim.two] {
        assert_eq!(tracks(app), [here.item]);
        assert_eq!(media(app, here.item).len(), 3);
        assert_eq!(
            contents(app, here.item),
            [b"photo one".to_vec(), b"photo two".to_vec()]
        );
        let detail = app.track_detail(here.item).unwrap();
        assert!(detail.points_here && !detail.record.counts);
        assert_eq!(detail.line, world.b.track_detail(track).unwrap().line);
        assert_eq!(app.saved_routes().unwrap().len(), 1);
    }
    // Each photo has one file on each device, no second one for the sync.
    for device in ["one", "two"] {
        assert_eq!(media_files(&kim_dir(&world, device)).len(), 2, "{device}");
    }
}

#[test]
fn taking_over_at_the_same_time_makes_one_tour() {
    let (world, kim) = chat("take-parallel");
    let track = tour(&world.b);
    for n in 0..5u8 {
        add_photo(&world.b, track, &[n; 100]);
    }
    let message = sent(&world, &kim, track);
    let barrier = Barrier::new(4);
    let taken: Vec<TakenOver> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    kim.one.take_over(message).unwrap()
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(taken.iter().filter(|t| !t.existed).count(), 1, "{taken:?}");
    assert_eq!(taken.iter().map(|t| t.added).sum::<u32>(), 5);
    assert!(taken.iter().all(|t| t.missing == 0));
    assert_eq!(tracks(&kim.one), [taken[0].item]);
    assert_eq!(contents(&kim.one, taken[0].item).len(), 5);
    assert_eq!(media_files(&kim_dir(&world, "one")).len(), 5);
}

#[test]
fn taking_over_while_the_copy_is_deleted() {
    let (world, kim) = chat("take-and-delete");
    let track = tour(&world.b);
    add_photo(&world.b, track, b"photo one");
    add_photo(&world.b, track, b"photo two");
    let message = sent(&world, &kim, track);
    let one = &kim.one;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..40 {
                one.take_over(message).unwrap();
            }
        });
        scope.spawn(|| {
            for _ in 0..40 {
                for track in tracks(one) {
                    one.delete_track(track).unwrap();
                }
                std::thread::yield_now();
            }
        });
    });
    // Whatever came first each time: one whole tour, and no file too many.
    let over = one.take_over(message).unwrap();
    assert_eq!(over.missing, 0);
    assert_eq!(tracks(one), [over.item]);
    assert_eq!(contents(one, over.item).len(), 2);
    assert_eq!(media_files(&kim_dir(&world, "one")).len(), 2);
}

#[test]
fn a_taken_tour_counts_only_when_told() {
    let (world, kim) = chat("take-counts");
    let track = tour(&world.b);
    let message = sent(&world, &kim, track);
    let over = kim.one.take_over(message).unwrap();
    settle(&world, &kim);
    for app in [&kim.one, &kim.two] {
        assert_eq!(counted_tours(app), (0, 0));
        assert_eq!(app.statistics_extent().unwrap().first_tour_ms, None);
    }
    // Nor does it wait for values.
    let conn = raw(&kim_dir(&world, "one"));
    conn.execute("UPDATE tracks SET sections_json = NULL", [])
        .unwrap();
    assert_eq!(counted_tours(&kim.one), (0, 0));
    kim.one.refresh_tour_values().unwrap();

    kim.one.set_track_counts(over.item, true).unwrap();
    assert!(core_app::testing::take_sync_asked(&kim.one));
    settle(&world, &kim);
    for app in [&kim.one, &kim.two] {
        assert_eq!(counted_tours(app), (1, 0));
        assert_eq!(
            app.statistics_extent().unwrap().first_tour_ms,
            Some(1_768_464_000_000)
        );
    }
    kim.two.set_track_counts(over.item, false).unwrap();
    settle(&world, &kim);
    assert_eq!(counted_tours(&kim.one), (0, 0));

    // One's own tours always count; nothing would tell the other devices.
    assert_eq!(
        code(world.b.set_track_counts(track, false)),
        "not_a_takeover"
    );
    assert_eq!(counted_tours(&world.b), (1, 0));
}

#[test]
fn looking_changes_nothing() {
    let (world, kim) = chat("look");
    let track = tour(&world.b);
    let photo = add_photo(&world.b, track, b"photo");
    add_note(&world.b, track, "Pause");
    let message = sent(&world, &kim, track);
    let route = save_route(&world.b, "Zum See");
    // As routes were stored before they had legs: computed anew.
    let old = world.b_storage().route_plan(route).unwrap();
    let plan: serde_json::Value = serde_json::from_str(&old).unwrap();
    let older = serde_json::json!({
        "route": {
            "profile": "manual",
            "waypoints": plan["request"]["waypoints"],
        },
    });
    let old_route = save_route(&world.b, "Alter Weg");
    raw(&world.b_dir)
        .execute(
            "UPDATE routes SET plan_json = ?2 WHERE id = ?1",
            rusqlite::params![old_route, older.to_string()],
        )
        .unwrap();
    let with_route = world.b.send_route(kim.user, route, "").unwrap();
    let with_old = world.b.send_route(kim.user, old_route, "").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);

    save_route(&kim.one, "Eigener Weg");
    let state = || {
        (
            kim.one.planned_route(),
            kim.one.loaded_route(),
            kim.one.saved_routes().unwrap(),
            kim.one.list_tracks().unwrap(),
            kim_storage(&world, "one", &kim).sync_backlog().unwrap(),
            media_files(&kim_dir(&world, "one")),
        )
    };
    core_app::testing::take_sync_asked(&kim.one);
    let before = state();
    assert!(before.0.is_some());

    let preview = kim.one.message_tour(message).unwrap();
    let theirs = world.b.track_detail(track).unwrap();
    assert_eq!(preview.name.as_deref(), Some("Runde"));
    assert_eq!(preview.activity, Activity::Bike);
    assert_eq!(preview.line, theirs.line);
    assert_eq!(Some(&preview.stats), theirs.record.stats.as_ref());
    assert_eq!(preview.media.len(), 2);
    let shown = preview
        .media
        .iter()
        .find(|m| m.kind == MediaKind::Photo)
        .unwrap();
    assert_ne!(shown.id, photo);
    assert_eq!(shown.file, AttachmentFile::Here);
    assert_eq!((shown.lat, shown.lon), (Some(47.0), Some(11.0)));
    let file = kim.one.message_file(shown.id).unwrap();
    assert_eq!(std::fs::read(file).unwrap(), b"photo");
    let note = preview.media.iter().find(|m| m.kind == MediaKind::Text);
    let note = note.unwrap();
    assert_eq!(note.text.as_deref(), Some("Pause"));
    assert_eq!(note.file, AttachmentFile::Here);

    let shown = kim.one.message_route(with_route).unwrap();
    assert_eq!(shown, serde_json::from_str(&old).unwrap());
    let shown = kim.one.message_route(with_old).unwrap();
    assert_eq!(
        serde_json::to_value(&shown.request).unwrap(),
        plan["request"]
    );
    assert_eq!(shown.legs.len(), 1);

    assert_eq!(state(), before);
    assert!(!core_app::testing::take_sync_asked(&kim.one));
    // The sender can look at what they sent too.
    assert_eq!(world.b.message_tour(message).unwrap().line, theirs.line);
}

#[test]
fn what_is_not_here_is_said() {
    let (world, kim) = chat("take-not-here");
    let track = tour(&world.b);
    let message = sent(&world, &kim, track);
    let route = save_route(&world.b, "Zum See");
    let with_route = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    // The Trail fetches points and plans only when asked.
    world.round_of(&kim.two, kim.user);
    let app = &kim.two;
    assert_eq!(code(app.message_tour(message)), "attachment_not_here");
    assert_eq!(code(app.take_over(message)), "attachment_not_here");
    assert_eq!(code(app.message_route(with_route)), "attachment_not_here");
    assert_eq!(code(app.take_over(with_route)), "attachment_not_here");
    assert!(app.list_tracks().unwrap().is_empty());

    // Once it is here, later parts need no points any more.
    let over = kim.one.take_over(message).unwrap();
    std::fs::remove_file(chat_file(&world, &kim, message, "points")).unwrap();
    assert_eq!(code(kim.one.message_tour(message)), "attachment_not_here");
    let again = kim.one.take_over(message).unwrap();
    assert_eq!((again.item, again.existed), (over.item, true));
}

#[test]
fn damaged_files_are_an_error() {
    let (world, kim) = chat("take-damaged");
    let one = &kim.one;
    let track = tour(&world.b);
    let message = sent(&world, &kim, track);
    let route = save_route(&world.b, "Zum See");
    let with_route = world.b.send_route(kim.user, route, "").unwrap();
    world.round(&world.b);
    world.round_of(one, kim.user);
    let refused = |what: &str| {
        assert_eq!(
            code(one.message_tour(message)),
            "attachment_damaged",
            "{what}"
        );
        assert_eq!(code(one.take_over(message)), "attachment_damaged", "{what}");
    };
    let path = chat_file(&world, &kim, message, "points");
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, b"no points").unwrap();
    refused("no points file");
    // Values no tour has.
    let sections = decode_points(&good).unwrap();
    let with = |change: &dyn Fn(&mut TrackPoint)| {
        let mut sections = sections.clone();
        change(&mut sections[0][1]);
        let slices: Vec<&[TrackPoint]> = sections.iter().map(Vec::as_slice).collect();
        std::fs::write(&path, encode_points(&slices)).unwrap();
    };
    with(&|p| p.lat = f64::NAN);
    refused("no latitude");
    with(&|p| p.lon = 4e9);
    refused("a longitude off the earth");
    with(&|p| p.ele = Some(f64::INFINITY));
    refused("an endless elevation");
    with(&|p| p.time_ms = Some(i64::MIN));
    refused("a time before all times");
    with(&|p| p.speed_mps = Some(f32::NAN));
    refused("no speed");
    // Another number of sections than the message names, or one named twice.
    let slices: Vec<&[TrackPoint]> = sections[..1].iter().map(Vec::as_slice).collect();
    std::fs::write(&path, encode_points(&slices)).unwrap();
    refused("one section");
    std::fs::write(&path, &good).unwrap();
    let conn = raw(&kim_dir(&world, "one"));
    let json: String = conn
        .query_row(
            "SELECT attachment_json FROM messages WHERE id = ?1",
            [message],
            |row| row.get(0),
        )
        .unwrap();
    let set = |json: &str| {
        conn.execute(
            "UPDATE messages SET attachment_json = ?2 WHERE id = ?1",
            rusqlite::params![message, json],
        )
        .unwrap();
    };
    let changed = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        change(&mut value);
        set(&value.to_string());
    };
    changed(&|v| v["sections"][1]["id"] = v["sections"][0]["id"].clone());
    refused("a section named twice");
    changed(&|v| v["sections"][1]["activity"] = "flight".into());
    refused("a flight in a section");
    changed(&|v| v["activity"] = "flight".into());
    refused("a flight");
    set(&json);

    let plan = chat_file(&world, &kim, with_route, "plan");
    let refused = |what: &str| {
        let shown = one.message_route(with_route);
        assert_eq!(code(shown), "attachment_damaged", "{what}");
        let over = one.take_over(with_route);
        assert_eq!(code(over), "attachment_damaged", "{what}");
    };
    let text = world.b_storage().route_plan(route).unwrap();
    std::fs::write(&plan, b"no plan").unwrap();
    refused("no plan file");
    let mut off: serde_json::Value = serde_json::from_str(&text).unwrap();
    off["request"]["waypoints"][0]["lat"] = 200.0.into();
    let off = core_sync::plan_file::encode_plan(&off.to_string());
    std::fs::write(&plan, off).unwrap();
    refused("a waypoint off the earth");

    assert!(one.list_tracks().unwrap().is_empty());
    assert!(one.saved_routes().unwrap().is_empty());
    assert_eq!(one.take_over(message).unwrap().missing, 0);
}

#[test]
fn odd_parts_do_no_harm() {
    let (world, kim) = chat("take-odd");
    let track = tour(&world.b);
    let long = "ä".repeat(50_000);
    for text in ["Ort", "Abschnitt", "Leer", &long] {
        add_note(&world.b, track, text);
    }
    add_photo(&world.b, track, b"photo");
    let message = sent(&world, &kim, track);
    let conn = raw(&kim_dir(&world, "one"));
    let change = |text: &str, set: &str| {
        let sql = format!(
            "UPDATE message_parts SET data_json = json_set(data_json, {set})
             WHERE json_extract(data_json, '$.text') IS ?1"
        );
        let text = (!text.is_empty()).then_some(text);
        assert_eq!(conn.execute(&sql, [text]).unwrap(), 1);
    };
    change("Ort", "'$.lat', 1e9, '$.time_ms', -9000000000000000000");
    let nowhere = format!("'$.section_id', '{}'", Uuid::now_v7());
    change("Abschnitt", &nowhere);
    change("Leer", "'$.text', ' '");
    change("", "'$.ext', '../../x'");

    let shown = kim.one.message_tour(message).unwrap();
    let odd = shown
        .media
        .iter()
        .find(|m| m.text.as_deref() == Some("Ort"));
    let odd = odd.unwrap();
    assert_eq!((odd.lat, odd.lon, odd.time_ms), (None, None, None));

    let over = kim.one.take_over(message).unwrap();
    // The empty note is nothing to keep.
    assert_eq!((over.added, over.missing), (4, 1));
    // Nothing can be added: the blank note never will be.
    assert_eq!(lack_of(&kim.one, world.user, message), (1, 0));
    let detail = kim.one.track_detail(over.item).unwrap();
    let of = |text: &str| {
        let mut media = detail.media.iter();
        media
            .find(|m| m.record.text.as_deref() == Some(text))
            .unwrap()
    };
    assert_eq!(
        (of("Ort").record.lat, of("Ort").record.time_ms),
        (None, None)
    );
    assert_eq!(of("Ort").section, Some(0));
    assert_eq!(of("Abschnitt").section, None);
    assert_eq!(of(&long).section, Some(0));
    assert_eq!(contents(&kim.one, over.item), [b"photo".to_vec()]);
    // And it goes to the other device.
    settle(&world, &kim);
    assert_eq!(media(&kim.two, over.item).len(), 4);
}

#[test]
fn an_error_leaves_nothing_behind() {
    let (world, kim) = chat("take-error");
    let track = tour(&world.b);
    add_photo(&world.b, track, b"photo one");
    add_photo(&world.b, track, b"photo two");
    let message = sent(&world, &kim, track);
    let conn = raw(&kim_dir(&world, "one"));
    // The second medium fails.
    conn.execute_batch(
        "CREATE TRIGGER no_more BEFORE INSERT ON track_media
         WHEN (SELECT COUNT(*) FROM track_media) > 0
         BEGIN SELECT RAISE(ABORT, 'no'); END;",
    )
    .unwrap();
    core_app::testing::take_sync_asked(&kim.one);
    assert_eq!(code(kim.one.take_over(message)), "storage");
    assert!(kim.one.list_tracks().unwrap().is_empty());
    assert!(media_files(&kim_dir(&world, "one")).is_empty());
    assert!(!core_app::testing::take_sync_asked(&kim.one));
    conn.execute_batch("DROP TRIGGER no_more").unwrap();
    assert_eq!(kim.one.take_over(message).unwrap().added, 2);
}

#[test]
fn my_own_message_is_no_takeover() {
    let (world, kim) = chat("take-own");
    let track = tour(&world.b);
    let message = sent(&world, &kim, track);
    assert_eq!(code(world.b.take_over(message)), "not_a_takeover");
    // Nor on the other device of the sender.
    world.round(&world.a);
    assert_eq!(code(world.a.take_over(message)), "not_a_takeover");
    assert_eq!(taken(&world.b, kim.user, message), None);
    // Nothing to take over in it.
    let text = world.b.send_message(kim.user, "Hallo").unwrap();
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    assert_eq!(code(kim.one.take_over(text)), "not_a_takeover");
    assert_eq!(code(kim.one.message_tour(text)), "storage");
    assert_eq!(code(kim.one.message_route(message)), "storage");

    // A message deleted here, unknown, or signed out.
    kim.one.delete_message(text).unwrap();
    assert_eq!(code(kim.one.take_over(text)), "storage");
    assert_eq!(code(kim.one.take_over(Uuid::now_v7())), "storage");
    kim.one.lock().unwrap();
    assert_eq!(code(kim.one.take_over(message)), "account_not_signed_in");
    assert_eq!(code(kim.one.message_tour(message)), "account_not_signed_in");
}
