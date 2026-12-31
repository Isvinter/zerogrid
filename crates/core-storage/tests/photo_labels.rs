//! What a photo shows: stored beside the photo, never a change of it, and kept
//! whatever the synchronisation does to the photo.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use core_storage::{
    LabelCount, MediaKind, MediaSource, NewMedia, PhotoLabel, PutSynced, Scope, Storage, SyncFile,
    SyncKind, TourHead, TrackState,
};
use core_track::{Activity, Segment, SegmentReason, TourValues, Track, TrackPoint};
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

/// An empty storage that sees the entries of `alex`.
fn db() -> Storage {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    db
}

fn temp_db(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("core-storage-labels-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("test.sqlite")
}

fn track(db: &mut Storage, activity: Activity, now: i64) -> Uuid {
    db.create_track(None, activity, TrackState::Finished, now)
        .unwrap()
}

fn tour(db: &mut Storage, now: i64) -> Uuid {
    track(db, Activity::Hike, now)
}

fn medium(db: &mut Storage, track: Uuid, kind: MediaKind, time_ms: Option<i64>) -> Uuid {
    let media = NewMedia {
        track_id: track,
        segment_id: None,
        kind,
        source: MediaSource::Library,
        time_ms,
        lat: None,
        lon: None,
        file: Some("media/a.jpg"),
        text: None,
    };
    db.add_media(&media, 100).unwrap()
}

fn photo(db: &mut Storage, track: Uuid, time_ms: i64) -> Uuid {
    medium(db, track, MediaKind::Photo, Some(time_ms))
}

fn label(word: &str) -> PhotoLabel {
    PhotoLabel {
        kind: "landscape".into(),
        people: 2,
        words: vec![word.into(), "Himmel".into()],
        sentence: "Ein Berg unter blauem Himmel.".into(),
        model: "seer:1b".into(),
        version: 1,
        made_at_ms: 500,
    }
}

fn labelled(db: &Storage) -> Vec<Uuid> {
    let found = db.photo_labels(None).unwrap();
    found.iter().map(|p| p.media).collect()
}

fn count(db: &Storage) -> (usize, usize) {
    let LabelCount { labelled, all } = db.label_count(None).unwrap();
    (labelled, all)
}

/// Takes every changed entry as synchronised at its `rev`.
fn sync_all(db: &mut Storage) {
    for (kind, id) in db.sync_changed(100, &HashSet::new()).unwrap() {
        let rev = db.sync_mark(kind, id).unwrap().unwrap().rev;
        db.set_synced(kind, id, rev).unwrap();
    }
    assert!(db.sync_changed(100, &HashSet::new()).unwrap().is_empty());
}

#[test]
fn a_label_is_stored_and_replaced() {
    let mut db = db();
    let tour = tour(&mut db, 1);
    let one = photo(&mut db, tour, 10);
    assert_eq!(db.photos_without_label(None).unwrap(), [one]);

    assert!(db.set_photo_label(one, &label("Berg")).unwrap());
    let found = db.photo_labels(None).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].media, found[0].track), (one, tour));
    assert_eq!(found[0].time_ms, Some(10));
    assert_eq!(found[0].label, label("Berg"));
    assert!(db.photos_without_label(None).unwrap().is_empty());

    let newer = PhotoLabel {
        kind: "people".into(),
        people: 0,
        words: vec!["Rast".into()],
        sentence: "Eine Rast.".into(),
        model: "other:2b".into(),
        version: 2,
        made_at_ms: 900,
    };
    assert!(db.set_photo_label(one, &newer).unwrap());
    let found = db.photo_labels(None).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].label, newer);
}

#[test]
fn a_label_changes_nothing_for_the_sync() {
    let mut db = db();
    let tour = tour(&mut db, 1);
    let one = photo(&mut db, tour, 10);
    sync_all(&mut db);
    let before = (db.track(tour).unwrap(), db.media(one).unwrap());

    assert!(db.set_photo_label(one, &label("Berg")).unwrap());
    assert!(db.set_photo_label(one, &label("Tal")).unwrap());
    assert_eq!((db.track(tour).unwrap(), db.media(one).unwrap()), before);
    assert!(db.sync_changed(100, &HashSet::new()).unwrap().is_empty());
}

#[test]
fn a_label_outlives_what_the_sync_writes_to_its_photo() {
    let mut db = db();
    let (from, to) = (tour(&mut db, 1), tour(&mut db, 2));
    let one = photo(&mut db, from, 10);
    sync_all(&mut db);
    assert!(db.set_photo_label(one, &label("Berg")).unwrap());

    // The row of the server, of another tour, over the one here; then
    // deleted there, then back.
    let mut remote = db.sync_media(one).unwrap();
    remote.record.track_id = to;
    remote.record.text = Some("Gipfel".into());
    for (deleted, put) in [
        (false, PutSynced::Done),
        (true, PutSynced::Done),
        (false, PutSynced::Revived),
    ] {
        remote.deleted = deleted;
        let rev = db.sync_mark(SyncKind::Media, one).unwrap().unwrap().rev;
        assert_eq!(db.put_synced_media(&remote, Some(rev)).unwrap(), put);
        assert_eq!(labelled(&db).is_empty(), deleted);
    }
    let found = db.photo_labels(Some(&[to])).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].track, &found[0].label), (to, &label("Berg")));
}

#[test]
fn a_moved_photo_keeps_its_label() {
    let mut db = db();
    let (from, to) = (tour(&mut db, 1), tour(&mut db, 2));
    let one = photo(&mut db, from, 10);
    assert!(db.set_photo_label(one, &label("Berg")).unwrap());
    db.move_media(from, to, 50).unwrap();
    assert!(db.photo_labels(Some(&[from])).unwrap().is_empty());
    assert_eq!(db.photo_labels(Some(&[to])).unwrap()[0].media, one);
}

#[test]
fn another_account_sees_no_labels() {
    let mut db = db();
    let tour = tour(&mut db, 1);
    let (one, open) = (photo(&mut db, tour, 10), photo(&mut db, tour, 20));
    assert!(db.set_photo_label(one, &label("Berg")).unwrap());

    for scope in [Scope::Owner(kim()), Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        for tracks in [None, Some(&[tour][..])] {
            assert!(db.photo_labels(tracks).unwrap().is_empty());
            assert!(db.photos_without_label(tracks).unwrap().is_empty());
            assert_eq!(db.label_count(tracks).unwrap().all, 0);
        }
        for id in [one, open] {
            assert!(!db.set_photo_label(id, &label("Fremd")).unwrap());
        }
    }
    db.set_scope(Scope::Owner(alex()));
    assert_eq!(db.photo_labels(None).unwrap()[0].label, label("Berg"));
    assert_eq!(db.photos_without_label(None).unwrap(), [open]);
}

#[test]
fn a_claimed_tour_brings_its_labels() {
    let mut db = db();
    db.set_scope(Scope::Unowned);
    let tour = tour(&mut db, 1);
    let one = photo(&mut db, tour, 10);
    assert!(db.set_photo_label(one, &label("Berg")).unwrap());
    db.claim_unowned(alex()).unwrap();
    assert!(labelled(&db).is_empty());
    db.set_scope(Scope::Owner(alex()));
    assert_eq!(labelled(&db), [one]);
}

#[test]
fn deleted_photos_and_tours_are_not_found_and_come_back_with_their_label() {
    let mut db = db();
    let tour = tour(&mut db, 1);
    let (one, two) = (photo(&mut db, tour, 10), photo(&mut db, tour, 20));
    for id in [one, two] {
        assert!(db.set_photo_label(id, &label("Berg")).unwrap());
    }
    sync_all(&mut db);
    let (live_tour, live_photo) = (db.sync_track(tour).unwrap(), db.sync_media(one).unwrap());

    db.delete_media(one, 50).unwrap();
    assert_eq!(labelled(&db), [two]);
    assert_eq!(count(&db), (1, 1));
    assert!(!db.set_photo_label(one, &label("Tal")).unwrap());
    let rev = db.sync_mark(SyncKind::Media, one).unwrap().unwrap().rev;
    db.put_synced_media(&live_photo, Some(rev)).unwrap();
    assert_eq!(labelled(&db), [one, two]);

    db.delete_track(tour, 60).unwrap();
    assert!(labelled(&db).is_empty());
    assert!(db.photos_without_label(None).unwrap().is_empty());
    assert_eq!(count(&db), (0, 0));
    assert!(!db.set_photo_label(two, &label("Tal")).unwrap());
    let rev = db.sync_mark(SyncKind::Track, tour).unwrap().unwrap().rev;
    let put = db.put_synced_track(&live_tour, Some(rev)).unwrap();
    assert_eq!(put, PutSynced::Revived);
    assert_eq!(labelled(&db), [one, two]);
    assert_eq!(db.photo_labels(None).unwrap()[0].label, label("Berg"));
}

#[test]
fn what_was_deleted_is_told_apart_from_what_is_not_here() {
    let mut db = db();
    let (tour, flight) = (tour(&mut db, 1), track(&mut db, Activity::Flight, 2));
    let (one, two) = (photo(&mut db, tour, 10), photo(&mut db, tour, 20));
    let flown = photo(&mut db, flight, 30);
    let note = medium(&mut db, tour, MediaKind::Text, None);
    sync_all(&mut db);
    let live = db.sync_track(tour).unwrap();
    assert!(db.deleted_photos().unwrap().is_empty());
    for id in [one, note, flown] {
        db.delete_media(id, 50).unwrap();
    }
    assert_eq!(db.deleted_photos().unwrap(), [one, flown].into());
    db.delete_track(tour, 60).unwrap();
    assert_eq!(db.deleted_photos().unwrap(), [one, two, flown].into());
    db.set_scope(Scope::Owner(kim()));
    assert!(db.deleted_photos().unwrap().is_empty());
    db.set_scope(Scope::Owner(alex()));
    // Only what went with the tour comes back with it.
    let rev = db.sync_mark(SyncKind::Track, tour).unwrap().unwrap().rev;
    db.put_synced_track(&live, Some(rev)).unwrap();
    assert_eq!(db.deleted_photos().unwrap(), [one, flown].into());
    // Without a trace nothing is said.
    db.purge_track(tour).unwrap();
    assert_eq!(db.deleted_photos().unwrap(), [flown].into());
}

#[test]
fn a_purged_tour_takes_its_labels_along() {
    let path = temp_db("purge");
    let mut db = Storage::open(&path).unwrap();
    let (gone, stays) = (tour(&mut db, 1), tour(&mut db, 2));
    let (one, two) = (photo(&mut db, gone, 10), photo(&mut db, stays, 20));
    for id in [one, two] {
        assert!(db.set_photo_label(id, &label("Berg")).unwrap());
    }
    db.purge_track(gone).unwrap();

    let conn = rusqlite::Connection::open(&path).unwrap();
    let left: Vec<Uuid> = conn
        .prepare("SELECT media_id FROM photo_labels")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(left, [two]);
    drop((conn, db));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn flights_are_left_out() {
    let mut db = db();
    let flight = track(&mut db, Activity::Flight, 1);
    let one = photo(&mut db, flight, 10);
    assert!(!db.set_photo_label(one, &label("Berg")).unwrap());
    for tracks in [None, Some(&[flight][..])] {
        assert!(db.photo_labels(tracks).unwrap().is_empty());
        assert!(db.photos_without_label(tracks).unwrap().is_empty());
        assert_eq!(db.label_count(tracks).unwrap().all, 0);
    }
}

#[test]
fn notes_are_no_photos() {
    let mut db = db();
    let tour = tour(&mut db, 1);
    for kind in [MediaKind::Voice, MediaKind::Text] {
        let note = medium(&mut db, tour, kind, Some(5));
        assert!(!db.set_photo_label(note, &label("Berg")).unwrap());
    }
    assert!(db.photos_without_label(None).unwrap().is_empty());
    assert_eq!(count(&db), (0, 0));
}

#[test]
fn newest_tour_first_and_by_time_within() {
    let mut db = db();
    let (old, new) = (tour(&mut db, 1), tour(&mut db, 2));
    let untimed = medium(&mut db, new, MediaKind::Photo, None);
    let late = photo(&mut db, new, 30);
    let early = photo(&mut db, new, 20);
    let first = photo(&mut db, old, 10);
    let order = [early, late, untimed, first];
    assert_eq!(db.photos_without_label(None).unwrap(), order);
    for id in [first, untimed, late, early] {
        assert!(db.set_photo_label(id, &label("Berg")).unwrap());
    }
    assert_eq!(labelled(&db), order);
}

#[test]
fn only_the_named_tours() {
    let mut db = db();
    let (a, b) = (tour(&mut db, 1), tour(&mut db, 2));
    let (one, two) = (photo(&mut db, a, 10), photo(&mut db, a, 20));
    photo(&mut db, b, 30);
    assert!(db.set_photo_label(one, &label("Berg")).unwrap());

    // More tours than a statement has parameters.
    let mut many: Vec<Uuid> = (0..40_000).map(Uuid::from_u128).collect();
    many.extend([a, a]);
    for tracks in [&[a][..], &many] {
        assert_eq!(db.photo_labels(Some(tracks)).unwrap().len(), 1);
        assert_eq!(db.photos_without_label(Some(tracks)).unwrap(), [two]);
        let LabelCount { labelled, all } = db.label_count(Some(tracks)).unwrap();
        assert_eq!((labelled, all), (1, 2));
    }
    // No tour is not every tour.
    assert!(db.photo_labels(Some(&[])).unwrap().is_empty());
    assert!(db.photos_without_label(Some(&[])).unwrap().is_empty());
    assert_eq!(db.label_count(Some(&[])).unwrap().all, 0);
    assert_eq!(count(&db), (1, 3));
}

#[test]
fn an_unreadable_label_counts_as_none() {
    let path = temp_db("unreadable");
    let mut db = Storage::open(&path).unwrap();
    let tour = tour(&mut db, 1);
    let (bad, good) = (photo(&mut db, tour, 10), photo(&mut db, tour, 20));
    for id in [bad, good] {
        assert!(db.set_photo_label(id, &label("Berg")).unwrap());
    }
    let conn = rusqlite::Connection::open(&path).unwrap();
    for change in [
        "words_json = '[\"Be'",
        "words_json = '{}'",
        "words_json = CAST(x'ff' AS TEXT)",
        "words_json = '[]', people = -1",
    ] {
        conn.execute(
            &format!("UPDATE photo_labels SET {change} WHERE media_id = ?1"),
            [bad],
        )
        .unwrap();
        assert_eq!(labelled(&db), [good], "{change}");
        assert_eq!(db.photos_without_label(None).unwrap(), [bad], "{change}");
        assert_eq!(count(&db), (1, 2), "{change}");
    }
    // Made anew, it is one again.
    assert!(db.set_photo_label(bad, &label("Tal")).unwrap());
    assert_eq!(count(&db), (2, 2));
    drop((conn, db));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn photos_of_schema_17_have_no_label_yet() {
    let path = temp_db("migration-18");
    let (tour, one) = {
        let mut db = Storage::open(&path).unwrap();
        let tour = tour(&mut db, 1);
        (tour, photo(&mut db, tour, 10))
    };
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("DROP TABLE photo_labels").unwrap();
    conn.pragma_update(None, "user_version", 17).unwrap();
    drop(conn);

    let mut db = Storage::open(&path).unwrap();
    assert_eq!(db.schema_version().unwrap(), 18);
    assert_eq!(db.list_media(tour).unwrap().len(), 1);
    assert_eq!(db.photos_without_label(None).unwrap(), [one]);
    assert!(db.set_photo_label(one, &label("Berg")).unwrap());
    assert_eq!(labelled(&db), [one]);
    drop(db);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn what_is_printed_has_no_words() {
    let told = format!("{:?}", label("Gipfel"));
    for private in ["Gipfel", "Himmel", "Berg"] {
        assert!(!told.contains(private), "{told}");
    }
    assert!(told.contains("landscape"), "{told}");
}

#[test]
fn the_heads_of_tours_name_and_begin_them() {
    let mut db = db();
    let point = |time_ms| TrackPoint {
        lat: 47.0,
        lon: 11.0,
        ele: None,
        time_ms,
        h_accuracy_m: None,
        speed_mps: None,
    };
    let segment = |times: &[Option<i64>]| Segment {
        points: times.iter().copied().map(point).collect(),
        activity: None,
        reason: SegmentReason::default(),
    };
    let mut add = |name: &str, activity, segments| {
        let track = Track {
            name: Some(name.into()),
            activity: Some(activity),
            segments,
        };
        db.import_track(&track, activity, &TourValues::empty(), 99)
            .unwrap()
    };
    let late = [segment(&[None, None]), segment(&[None, Some(70), Some(80)])];
    let one = add("Seeweg", Activity::Hike, late.to_vec());
    let untimed = add("Ohne Zeit", Activity::Hike, vec![segment(&[None])]);
    let no_points = add("Ohne Punkte", Activity::Hike, vec![segment(&[])]);
    let no_segments = add("Ohne Abschnitte", Activity::Hike, vec![]);
    let flight = add("Flug", Activity::Flight, vec![segment(&[Some(5)])]);
    let gone = add("Weg", Activity::Hike, vec![segment(&[Some(6)])]);
    let other = add("Andere", Activity::Hike, vec![segment(&[Some(7)])]);
    db.delete_track(gone, 100).unwrap();

    let asked = [one, one, untimed, no_points, no_segments, flight, gone];
    let mut heads = db.tour_heads(&asked).unwrap();
    heads.sort_by_key(|head| asked.iter().position(|id| *id == head.id));
    let head = |id, name: &str, started_at_ms| TourHead {
        id,
        name: Some(name.into()),
        started_at_ms,
        created_at_ms: 99,
    };
    assert_eq!(
        heads,
        [
            head(one, "Seeweg", Some(70)),
            head(untimed, "Ohne Zeit", None),
            head(no_points, "Ohne Punkte", None),
            head(no_segments, "Ohne Abschnitte", None),
        ]
    );
    assert!(db.tour_heads(&[]).unwrap().is_empty());
    db.set_scope(Scope::Owner(kim()));
    assert!(db.tour_heads(&[one, other]).unwrap().is_empty());
}

#[test]
fn photos_around_a_time_are_those_of_tours_and_flights() {
    let mut db = db();
    let hike = tour(&mut db, 1);
    let flight = track(&mut db, Activity::Flight, 2);
    let photos = [(hike, 100), (flight, 200), (flight, 201), (flight, 99)];
    let [on_hike, on_flight, late, early] = photos.map(|(track, at)| photo(&mut db, track, at));
    let untimed = medium(&mut db, flight, MediaKind::Photo, None);
    medium(&mut db, flight, MediaKind::Text, Some(150));
    let around = |db: &Storage, track| {
        let found = db.photos_around(track, 100..=200).unwrap();
        found
            .iter()
            .map(|photo| photo.media)
            .collect::<HashSet<_>>()
    };
    // The track itself has all of its photos in it.
    assert_eq!(around(&db, hike), HashSet::from([on_hike, on_flight]));
    let of_flight = HashSet::from([on_hike, on_flight, late, early, untimed]);
    assert_eq!(around(&db, flight), of_flight);

    // The hash of the file, if it is known, and not that of something else.
    let row = |item, role: &str, sha| SyncFile {
        item,
        role: role.into(),
        sha256: [sha; 32],
        size: 1,
        held: false,
        at_server: true,
        wanted: 0,
        failed: false,
    };
    db.put_sync_file(&row(on_flight, "file", 7)).unwrap();
    db.put_sync_file(&row(on_hike, "other", 8)).unwrap();
    let found = db.photos_around(hike, 100..=200).unwrap();
    let known: HashMap<Uuid, _> = found.iter().map(|p| (p.media, p.sha256)).collect();
    assert_eq!((known[&on_flight], known[&on_hike]), (Some([7; 32]), None));

    // Nothing of somebody else, and nothing that was deleted.
    db.set_scope(Scope::Owner(kim()));
    assert!(around(&db, hike).is_empty());
    db.set_scope(Scope::Owner(alex()));
    db.delete_media(on_hike, 300).unwrap();
    assert_eq!(around(&db, hike), HashSet::from([on_flight]));
    db.delete_track(flight, 300).unwrap();
    assert!(around(&db, hike).is_empty());
}

#[test]
fn a_tour_begins_at_its_first_point() {
    let mut db = db();
    let segment = |lats: &[f64]| Segment {
        points: lats.iter().map(|lat| TrackPoint::new(*lat, 11.0)).collect(),
        activity: None,
        reason: SegmentReason::default(),
    };
    let mut add = |activity, segments| {
        let track = Track {
            name: None,
            activity: Some(activity),
            segments,
        };
        db.import_track(&track, activity, &TourValues::empty(), 99)
            .unwrap()
    };
    let one = add(
        Activity::Hike,
        vec![segment(&[]), segment(&[48.5, 48.1]), segment(&[47.0])],
    );
    let other = add(Activity::Bike, vec![segment(&[49.0])]);
    add(Activity::Hike, vec![segment(&[])]);
    add(Activity::Hike, vec![]);
    add(Activity::Flight, vec![segment(&[46.0])]);
    let gone = add(Activity::Hike, vec![segment(&[45.0])]);
    db.delete_track(gone, 100).unwrap();

    let mut begins = db.tour_begins().unwrap();
    begins.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    assert_eq!(begins, [(one, [48.5, 11.0]), (other, [49.0, 11.0])]);
    db.set_scope(Scope::Owner(kim()));
    assert!(db.tour_begins().unwrap().is_empty());
}
