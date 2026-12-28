//! What the synchronisation of tours reads and writes: changed entries, the
//! server's state taken over, files, the state of each tour and purging an
//! account.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use core_storage::{
    AccountRow, DeviceRow, FlightFields, FlightRow, MediaKind, MediaRecord, MediaSource, NewMedia,
    PhotoLabel, PutSynced, RecordingRow, Scope, SentRow, Storage, StorageError, SyncBacklog,
    SyncFile, SyncKind, SyncMedia, SyncState, SyncTrack, SyncedRoute, TrackState, Unsynced,
    UploadRow,
};
use core_track::{
    Activity, SECTION_RULES_VERSION, SectionValues, Segment, SegmentReason, TourSections,
    TourValues, Track, TrackPoint, TrackStats,
};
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

fn point(i: i64) -> TrackPoint {
    let mut p = TrackPoint::new(47.0 + i as f64 * 1e-4, 11.0);
    p.time_ms = Some(1_000 + i * 1000);
    p
}

/// A finished hike with one section of two points; returns it and the section.
fn tour(db: &mut Storage, now: i64) -> (Uuid, Uuid) {
    let (id, section) = (Uuid::now_v7(), Uuid::now_v7());
    let track = Track {
        name: Some("Tour".into()),
        activity: Some(Activity::Hike),
        segments: vec![Segment {
            points: vec![point(0), point(1)],
            activity: None,
            reason: SegmentReason::Start,
        }],
    };
    let stats = TourValues::empty();
    db.import_track_with_ids(id, &[section], &track, Activity::Hike, &stats, now)
        .unwrap();
    (id, section)
}

fn photo(track: Uuid, segment: Option<Uuid>, file: &'static str) -> NewMedia<'static> {
    NewMedia {
        track_id: track,
        segment_id: segment,
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        time_ms: Some(1_500),
        lat: Some(47.0),
        lon: Some(11.0),
        file: Some(file),
        text: None,
    }
}

fn changed(db: &Storage) -> Vec<(SyncKind, Uuid)> {
    db.sync_changed(100, &HashSet::new()).unwrap()
}

/// Takes every changed entry as synchronised at its `rev`.
fn sync_all(db: &mut Storage) {
    for (kind, id) in changed(db) {
        let rev = db.sync_mark(kind, id).unwrap().unwrap().rev;
        db.set_synced(kind, id, rev).unwrap();
    }
    assert!(changed(db).is_empty());
}

fn rev(db: &Storage, kind: SyncKind, id: Uuid) -> i64 {
    db.sync_mark(kind, id).unwrap().unwrap().rev
}

/// A track as the server hands it over.
fn remote(id: Uuid, sections: &[Uuid], updated_at_ms: i64) -> SyncTrack {
    SyncTrack {
        id,
        name: Some("From the server".into()),
        activity: Activity::Hike,
        ended_at_ms: Some(9_000),
        stats: Some(TrackStats {
            distance_m: 1234.0,
            ..TrackStats::default()
        }),
        created_at_ms: 1_000,
        updated_at_ms,
        deleted: false,
        sections: sections
            .iter()
            .map(|s| (*s, None, SegmentReason::Start))
            .collect(),
        values: Some(json(&values_of(sections.len()))),
        taken_from: None,
        counts: true,
        extra_load_g: None,
    }
}

/// Section values as they travel.
fn json(sections: &TourSections) -> String {
    serde_json::to_string(sections).unwrap()
}

/// Section values of a tour with `n` sections, as computed elsewhere.
fn values_of(n: usize) -> TourSections {
    let section = SectionValues {
        activity: Activity::Hike,
        rest: false,
        start_ms: Some(1_000),
        distance_m: 617.0,
        ascent_m: 20.0,
        descent_m: 5.0,
        dem_ascent_m: Some(18.0),
        dem_descent_m: Some(4.0),
        total_time_s: 600.0,
        moving_time_s: 540.0,
        max_speed_mps: 2.0,
        max_ele_m: Some(800.0),
        energy: None,
        dem_energy: None,
    };
    TourSections {
        v: SECTION_RULES_VERSION,
        sections: vec![section; n],
    }
}

/// A photo as the server hands it over.
fn remote_photo(id: Uuid, track: Uuid, segment: Option<Uuid>, updated_at_ms: i64) -> SyncMedia {
    SyncMedia {
        record: MediaRecord {
            id,
            track_id: track,
            segment_id: segment,
            kind: MediaKind::Photo,
            source: MediaSource::Library,
            time_ms: Some(1_500),
            lat: Some(47.1),
            lon: Some(11.1),
            file: None,
            text: Some("Gipfel".into()),
            transcribed: false,
            created_at_ms: 1_000,
            updated_at_ms,
            rev: 99,
            original_name: Some("IMG_1.jpg".into()),
        },
        deleted: false,
    }
}

fn file(item: Uuid, role: &str, sha: u8) -> SyncFile {
    SyncFile {
        item,
        role: role.into(),
        sha256: [sha; 32],
        size: 1000,
        held: true,
        at_server: true,
        wanted: 0,
        failed: false,
    }
}

#[test]
fn changed_lists_finished_tours_and_their_media() {
    let mut db = db();
    let (later, _) = tour(&mut db, 20);
    let (first, section) = tour(&mut db, 10);
    let picture = db
        .add_media(&photo(first, Some(section), "media/a.jpg"), 11)
        .unwrap();
    let running = db
        .create_track(None, Activity::Hike, TrackState::Recording, 12)
        .unwrap();
    db.add_media(&photo(running, None, "media/b.jpg"), 13)
        .unwrap();
    db.create_track(None, Activity::Flight, TrackState::Finished, 14)
        .unwrap();

    // Tracks first, then media, each by time.
    let expected = [
        (SyncKind::Track, first),
        (SyncKind::Track, later),
        (SyncKind::Media, picture),
    ];
    assert_eq!(changed(&db), expected);
    assert_eq!(db.sync_changed(2, &HashSet::new()).unwrap(), expected[..2]);
    let skip = HashSet::from([first, picture]);
    assert_eq!(
        db.sync_changed(5, &skip).unwrap(),
        [(SyncKind::Track, later)]
    );

    sync_all(&mut db);
    db.rename_track(first, "Renamed", 30).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Track, first)]);
}

#[test]
fn problems_leave_out_only_hopeless_entries() {
    let mut db = db();
    let (id, _) = tour(&mut db, 10);
    let rev = rev(&db, SyncKind::Track, id);
    for (reason, listed) in [
        ("invalid", false),
        ("missing_file", false),
        ("too_large", true),
        ("clock_ahead", true),
        ("unknown_parent", true),
    ] {
        db.set_sync_problem(id, rev, reason).unwrap();
        assert_eq!(!changed(&db).is_empty(), listed, "{reason}");
    }
    // A problem of an older `rev` no longer counts.
    db.set_sync_problem(id, rev, "invalid").unwrap();
    db.rename_track(id, "Fixed", 20).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Track, id)]);
}

#[test]
fn media_of_a_deleted_tour_are_not_listed() {
    let mut db = db();
    let (synced, _) = tour(&mut db, 10);
    let one = db
        .add_media(&photo(synced, None, "media/a.jpg"), 11)
        .unwrap();
    let two = db
        .add_media(&photo(synced, None, "media/b.jpg"), 12)
        .unwrap();
    sync_all(&mut db);
    // Never sent before it was deleted.
    let (fresh, _) = tour(&mut db, 13);
    db.add_media(&photo(fresh, None, "media/c.jpg"), 14)
        .unwrap();

    db.delete_track(synced, 20).unwrap();
    db.delete_track(fresh, 21).unwrap();
    assert_eq!(
        changed(&db),
        [(SyncKind::Track, synced), (SyncKind::Track, fresh)]
    );
    // They are deleted with the tour all the same.
    assert!(db.sync_media(one).unwrap().deleted);
    assert!(db.sync_media(two).unwrap().deleted);
}

#[test]
fn taking_is_no_change() {
    let mut db = db();
    let (id, section) = (Uuid::now_v7(), Uuid::now_v7());
    let put = db.put_synced_track(&remote(id, &[section], 5_000), None);
    assert_eq!(put.unwrap(), PutSynced::Done);
    let mark = db.sync_mark(SyncKind::Track, id).unwrap().unwrap();
    assert_eq!(
        (mark.rev, mark.synced_rev, mark.updated_at_ms),
        (1, 1, 5_000)
    );
    assert!(!mark.deleted);
    assert!(changed(&db).is_empty());

    let mut newer = remote(id, &[section], 6_000);
    newer.name = Some("Renamed elsewhere".into());
    assert_eq!(
        db.put_synced_track(&newer, Some(1)).unwrap(),
        PutSynced::Done
    );
    assert_eq!(db.sync_track(id).unwrap(), newer);

    let media = Uuid::now_v7();
    let taken = remote_photo(media, id, Some(section), 5_500);
    assert_eq!(db.put_synced_media(&taken, None).unwrap(), PutSynced::Done);
    db.replace_synced_points(id, &[vec![point(0), point(1), point(2)]])
        .unwrap();
    db.set_synced_media_file(media, Some("media/m.jpg"))
        .unwrap();
    let mut again = remote_photo(media, id, None, 5_600);
    again.record.text = Some("Hütte".into());
    assert_eq!(
        db.put_synced_media(&again, Some(1)).unwrap(),
        PutSynced::Done
    );

    assert!(changed(&db).is_empty());
    let mark = db.sync_mark(SyncKind::Track, id).unwrap().unwrap();
    assert_eq!(
        (mark.rev, mark.synced_rev, mark.updated_at_ms),
        (1, 1, 6_000)
    );
    let stored = db.sync_media(media).unwrap();
    assert_eq!(stored.record.rev, 1);
    assert_eq!(stored.record.file.as_deref(), Some("media/m.jpg"));
    let expected = MediaRecord {
        rev: 1,
        file: Some("media/m.jpg".into()),
        ..again.record.clone()
    };
    assert_eq!(
        stored,
        SyncMedia {
            record: expected,
            deleted: false
        }
    );
    assert_eq!(db.load_track(id).unwrap().segments[0].points.len(), 3);
}

#[test]
fn put_refuses_a_row_that_moved() {
    let mut db = db();
    let (id, section) = (Uuid::now_v7(), Uuid::now_v7());
    db.put_synced_track(&remote(id, &[section], 5_000), None)
        .unwrap();
    db.rename_track(id, "Mine", 7_000).unwrap();
    let before = db.sync_track(id).unwrap();

    let mut theirs = remote(id, &[], 8_000);
    theirs.name = Some("Theirs".into());
    for seen in [Some(1), None, Some(3)] {
        let put = db.put_synced_track(&theirs, seen).unwrap();
        assert_eq!(put, PutSynced::Changed, "{seen:?}");
        assert_eq!(db.sync_track(id).unwrap(), before);
    }
    // Gone meanwhile: nothing is created.
    let absent = Uuid::now_v7();
    let put = db.put_synced_track(&remote(absent, &[], 8_000), Some(1));
    assert_eq!(put.unwrap(), PutSynced::Changed);
    assert!(db.sync_mark(SyncKind::Track, absent).unwrap().is_none());

    let media = Uuid::now_v7();
    db.put_synced_media(&remote_photo(media, id, None, 5_000), None)
        .unwrap();
    db.set_media_text(media, Some("Mine"), false, 7_000)
        .unwrap();
    let before = db.sync_media(media).unwrap();
    let put = db.put_synced_media(&remote_photo(media, id, None, 9_000), Some(1));
    assert_eq!(put.unwrap(), PutSynced::Changed);
    assert_eq!(db.sync_media(media).unwrap(), before);
}

#[test]
fn put_creates_with_sections_and_no_points() {
    let mut db = db();
    let (id, a, b) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let mut taken = remote(id, &[a, b], 5_000);
    taken.sections[1] = (b, Some(Activity::Bike), SegmentReason::ActivityChange);
    db.put_synced_track(&taken, None).unwrap();

    assert_eq!(db.sync_track(id).unwrap(), taken);
    assert_eq!(db.segment_ids(id).unwrap(), [a, b]);
    let loaded = db.load_track(id).unwrap();
    assert!(loaded.segments.iter().all(|s| s.points.is_empty()));
    let record = db.track(id).unwrap();
    assert_eq!(record.state, TrackState::Finished);
    assert_eq!(record.name.as_deref(), Some("From the server"));
    assert_eq!(record.stats, taken.stats);
    assert_eq!(db.list_tracks().unwrap().len(), 1);
    // Of the owner of the scope only.
    db.set_scope(Scope::Owner(kim()));
    assert!(matches!(db.track(id), Err(StorageError::NotFound(_))));
    let refused = db.put_synced_track(&taken, None);
    assert!(
        matches!(refused, Err(StorageError::OtherOwner)),
        "{refused:?}"
    );
}

#[test]
fn values_travel_with_the_tour() {
    let (mut a, mut b) = (db(), db());
    let (id, section) = tour(&mut a, 2_000);
    let values = TourValues {
        stats: TrackStats {
            distance_m: 11.0,
            ..TrackStats::default()
        },
        sections: values_of(1),
    };
    a.set_tour_values(id, &values, 7, 3_000).unwrap();
    let sent = a.sync_track(id).unwrap();
    assert_eq!(sent.values, Some(json(&values.sections)));

    // B has them before the points are there.
    b.put_synced_track(&sent, None).unwrap();
    assert_eq!(b.segment_ids(id).unwrap(), [section]);
    assert!(b.load_track(id).unwrap().segments[0].points.is_empty());
    assert_eq!(b.track(id).unwrap().sections, Some(values.sections.clone()));
    assert_eq!(b.sync_track(id).unwrap().values, sent.values);
}

#[test]
fn a_tour_from_an_old_client_counts_as_not_computed() {
    let mut db = db();
    let (id, a) = (Uuid::now_v7(), Uuid::now_v7());
    let old = SyncTrack {
        values: None,
        ..remote(id, &[a], 5_000)
    };
    db.put_synced_track(&old, None).unwrap();
    assert_eq!(db.track(id).unwrap().sections, None);
    assert_eq!(db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(), [id]);

    // An update without values takes away the ones it had.
    db.put_synced_track(&remote(id, &[a], 6_000), Some(1))
        .unwrap();
    assert!(db.track(id).unwrap().sections.is_some());
    db.put_synced_track(
        &SyncTrack {
            values: None,
            ..remote(id, &[a], 7_000)
        },
        Some(1),
    )
    .unwrap();
    assert_eq!(db.track(id).unwrap().sections, None);
    assert_eq!(db.sync_track(id).unwrap().values, None);
}

#[test]
fn the_extra_load_is_taken_like_the_name() {
    let mut db = db();
    let (id, a) = (Uuid::now_v7(), Uuid::now_v7());
    let loaded = SyncTrack {
        extra_load_g: Some(7_500),
        ..remote(id, &[a], 5_000)
    };
    db.put_synced_track(&loaded, None).unwrap();
    assert_eq!(db.track(id).unwrap().extra_load_g, Some(7_500));
    assert_eq!(db.sync_track(id).unwrap().extra_load_g, Some(7_500));

    // A change here is not overwritten by a state taken before it.
    db.set_extra_load(id, Some(2_000), 5_500).unwrap();
    let put = db.put_synced_track(&remote(id, &[a], 6_000), Some(1));
    assert_eq!(put.unwrap(), PutSynced::Changed);
    assert_eq!(db.track(id).unwrap().extra_load_g, Some(2_000));

    // A state without it, as from an older app, has none: taken whole like
    // the name.
    let rev = rev(&db, SyncKind::Track, id);
    let renamed = SyncTrack {
        name: Some("Renamed".into()),
        ..remote(id, &[a], 7_000)
    };
    db.put_synced_track(&renamed, Some(rev)).unwrap();
    let record = db.track(id).unwrap();
    assert_eq!(record.extra_load_g, None);
    assert_eq!(record.name.as_deref(), Some("Renamed"));
}

#[test]
fn receiving_clears_the_checked_mark() {
    let mut db = db();
    let (id, section) = tour(&mut db, 2_000);
    let here = TourValues {
        stats: TrackStats::default(),
        sections: values_of(1),
    };
    db.set_tour_values(id, &here, 7, 3_000).unwrap();
    sync_all(&mut db);
    assert!(
        db.tours_to_check(7, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );

    let mut theirs = remote(id, &[section], 9_000);
    let mut sections = values_of(1);
    sections.sections[0].distance_m = 999.0;
    theirs.values = Some(json(&sections));
    let seen = rev(&db, SyncKind::Track, id);
    assert_eq!(
        db.put_synced_track(&theirs, Some(seen)).unwrap(),
        PutSynced::Done
    );
    assert_eq!(db.track(id).unwrap().sections, Some(sections));
    assert_eq!(db.tours_to_check(7, SECTION_RULES_VERSION).unwrap(), [id]);
    assert!(changed(&db).is_empty());
}

#[test]
fn put_replaces_sections() {
    let mut db = db();
    let (id, a, b, c) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    db.put_synced_track(&remote(id, &[a, b], 5_000), None)
        .unwrap();
    db.replace_synced_points(id, &[vec![point(0), point(1)], vec![point(2)]])
        .unwrap();
    let media = Uuid::now_v7();
    db.put_synced_media(&remote_photo(media, id, Some(b), 5_000), None)
        .unwrap();

    db.put_synced_track(&remote(id, &[c, a], 6_000), Some(1))
        .unwrap();
    assert_eq!(db.segment_ids(id).unwrap(), [c, a]);
    let loaded = db.load_track(id).unwrap();
    assert!(loaded.segments[0].points.is_empty());
    assert_eq!(loaded.segments[1].points, [point(0), point(1)]);
    let stored = db.sync_media(media).unwrap().record;
    assert_eq!((stored.segment_id, stored.rev), (None, 1));
    assert!(changed(&db).is_empty());
    // Sections and points must match.
    let wrong = db.replace_synced_points(id, &[vec![point(0)]]);
    assert!(matches!(wrong, Err(StorageError::Invalid(_))), "{wrong:?}");
}

/// Lives again from the server; returns the ids of its live media.
fn revive(db: &mut Storage, id: Uuid, updated_at_ms: i64) -> HashSet<Uuid> {
    let mut live = remote(id, &[], updated_at_ms);
    live.sections = db.sync_track(id).unwrap().sections;
    let seen = Some(rev(db, SyncKind::Track, id));
    assert_eq!(
        db.put_synced_track(&live, seen).unwrap(),
        PutSynced::Revived
    );
    db.list_media(id).unwrap().iter().map(|m| m.id).collect()
}

#[test]
fn deleted_again_at_the_server_keeps_its_media_tied() {
    let mut db = db();
    let (id, _) = tour(&mut db, 10);
    let one = db.add_media(&photo(id, None, "media/a.jpg"), 11).unwrap();
    let two = db.add_media(&photo(id, None, "media/b.jpg"), 12).unwrap();
    let earlier = db.add_media(&photo(id, None, "media/c.jpg"), 13).unwrap();
    db.delete_media(earlier, 15).unwrap();
    sync_all(&mut db);
    db.delete_track(id, 20).unwrap();

    let mut gone = remote(id, &[], 30);
    gone.sections = db.sync_track(id).unwrap().sections;
    gone.deleted = true;
    let seen = Some(rev(&db, SyncKind::Track, id));
    assert_eq!(db.put_synced_track(&gone, seen).unwrap(), PutSynced::Done);
    assert_eq!(db.deleted_tracks().unwrap(), [(id, 30)]);

    assert_eq!(revive(&mut db, id, 40), HashSet::from([one, two]));
    assert!(db.sync_media(earlier).unwrap().deleted);
    assert!(changed(&db).is_empty());
}

#[test]
fn restamped_deletion_keeps_its_media_tied() {
    let mut db = db();
    let now = 1_000_000_000;
    let ahead = now + 2 * 86_400_000;
    // Recorded while the clock was a day ahead.
    let (id, _) = tour(&mut db, ahead);
    let early = db
        .add_media(&photo(id, None, "media/a.jpg"), ahead)
        .unwrap();
    let earlier = db
        .add_media(&photo(id, None, "media/c.jpg"), ahead)
        .unwrap();
    db.delete_media(earlier, ahead).unwrap();
    sync_all(&mut db);
    // After the clock was corrected.
    let late = db.add_media(&photo(id, None, "media/b.jpg"), now).unwrap();
    db.delete_track(id, now + 5).unwrap();
    let late_mark = db.sync_mark(SyncKind::Media, late).unwrap().unwrap();
    assert_eq!(late_mark.updated_at_ms, now + 5);

    assert_eq!(db.restamp_future(now + 10).unwrap(), 2);
    assert_eq!(db.deleted_tracks().unwrap(), [(id, now + 10)]);
    // Not restamped itself: no change.
    assert_eq!(
        db.sync_mark(SyncKind::Media, late).unwrap(),
        Some(late_mark)
    );

    assert_eq!(revive(&mut db, id, now + 20), HashSet::from([early, late]));
    assert!(db.sync_media(earlier).unwrap().deleted);
    // Restamping did not count as a change of `early`; `late` was never sent.
    assert_eq!(changed(&db), vec![(SyncKind::Media, late)]);
}

#[test]
fn files_of_deleted_entries_are_not_uploaded() {
    let mut db = db();
    let (id, picture) = synced_tour(&mut db);
    let (_, alone) = synced_tour(&mut db);
    let unsent = |item, role| SyncFile {
        at_server: false,
        ..file(item, role, 1)
    };
    for f in [
        unsent(id, "points"),
        unsent(picture, "photo"),
        unsent(alone, "photo"),
    ] {
        db.put_sync_file(&f).unwrap();
    }
    assert_eq!(db.sync_uploads().unwrap().len(), 3);
    assert_eq!(db.sync_backlog().unwrap().uploads, 3);

    db.delete_media(alone, 20).unwrap();
    db.delete_track(id, 21).unwrap();
    assert!(db.sync_uploads().unwrap().is_empty());
    assert_eq!(db.sync_backlog().unwrap().uploads, 0);

    revive(&mut db, id, 30);
    let mut items: Vec<Uuid> = db.sync_uploads().unwrap().iter().map(|f| f.item).collect();
    items.sort();
    let mut expected = vec![id, picture];
    expected.sort();
    assert_eq!(items, expected);
    assert_eq!(db.sync_backlog().unwrap().uploads, 2);
}

#[test]
fn files_of_deleted_entries_are_not_counted_as_downloads() {
    let mut db = db();
    let (id, picture) = synced_tour(&mut db);
    let unfetched = SyncFile {
        held: false,
        wanted: 1,
        ..file(picture, "photo", 1)
    };
    db.put_sync_file(&unfetched).unwrap();
    assert_eq!(db.sync_backlog().unwrap().downloads, 1);

    db.delete_track(id, 21).unwrap();
    assert_eq!(db.sync_backlog().unwrap().downloads, 0);

    revive(&mut db, id, 30);
    assert_eq!(db.sync_backlog().unwrap().downloads, 1);
}

#[test]
fn remote_delete_keeps_media_rows_and_revive_brings_them_back() {
    let mut db = db();
    let (id, section) = tour(&mut db, 10);
    let one = db.add_media(&photo(id, None, "media/a.jpg"), 11).unwrap();
    let two = db
        .add_media(&photo(id, Some(section), "media/b.jpg"), 12)
        .unwrap();
    let earlier = db.add_media(&photo(id, None, "media/c.jpg"), 13).unwrap();
    db.delete_media(earlier, 15).unwrap();
    sync_all(&mut db);

    db.delete_track(id, 20).unwrap();
    let sections = db.sync_track(id).unwrap().sections;
    let mut live = remote(id, &[], 30);
    live.sections = sections.clone();
    let seen = Some(rev(&db, SyncKind::Track, id));
    assert_eq!(
        db.put_synced_track(&live, seen).unwrap(),
        PutSynced::Revived
    );

    let listed: HashSet<Uuid> = db.list_media(id).unwrap().iter().map(|m| m.id).collect();
    assert_eq!(listed, HashSet::from([one, two]));
    assert!(db.sync_media(earlier).unwrap().deleted);
    assert!(changed(&db).is_empty());

    // Deleted at the server: the media rows stay as they are.
    let mut gone = remote(id, &[], 40);
    gone.sections = sections;
    gone.deleted = true;
    let seen = Some(rev(&db, SyncKind::Track, id));
    assert_eq!(db.put_synced_track(&gone, seen).unwrap(), PutSynced::Done);
    assert_eq!(db.deleted_tracks().unwrap(), [(id, 40)]);
    assert!(!db.sync_media(one).unwrap().deleted);
    assert!(!db.sync_media(two).unwrap().deleted);
    assert!(changed(&db).is_empty());
}

#[test]
fn local_edit_is_always_later() {
    let mut db = db();
    let (id, section) = (Uuid::now_v7(), Uuid::now_v7());
    db.put_synced_track(&remote(id, &[section], 10_000), None)
        .unwrap();
    let updated = |db: &Storage, kind, id| db.sync_mark(kind, id).unwrap().unwrap().updated_at_ms;
    db.rename_track(id, "Behind", 5_000).unwrap();
    assert_eq!(updated(&db, SyncKind::Track, id), 10_001);
    db.rename_track(id, "Right", 20_000).unwrap();
    assert_eq!(updated(&db, SyncKind::Track, id), 20_000);

    let media = Uuid::now_v7();
    db.put_synced_media(&remote_photo(media, id, None, 30_000), None)
        .unwrap();
    db.set_media_original_name(media, "IMG_2.jpg").unwrap();
    assert_eq!(updated(&db, SyncKind::Media, media), 30_001);
    db.set_media_text(media, Some("x"), false, 5_000).unwrap();
    assert_eq!(updated(&db, SyncKind::Media, media), 30_002);

    db.touch_synced(SyncKind::Track, id, 5_000).unwrap();
    assert_eq!(updated(&db, SyncKind::Track, id), 20_001);
    // The time of the deletion stays the one given.
    db.delete_track(id, 5_000).unwrap();
    assert_eq!(updated(&db, SyncKind::Track, id), 20_002);
    assert_eq!(updated(&db, SyncKind::Media, media), 30_003);
    assert_eq!(db.deleted_tracks().unwrap(), [(id, 5_000)]);
}

#[test]
fn touch_marks_changed_without_content() {
    let mut db = db();
    let (id, _) = tour(&mut db, 10);
    sync_all(&mut db);
    let before = db.sync_track(id).unwrap();
    db.touch_synced(SyncKind::Track, id, 50).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Track, id)]);
    assert_eq!(rev(&db, SyncKind::Track, id), 2);
    let after = db.sync_track(id).unwrap();
    assert_eq!(
        after,
        SyncTrack {
            updated_at_ms: 50,
            ..before
        }
    );
}

#[test]
fn restamp_future_only_touches_unsynced() {
    let mut db = db();
    let now = 1_000_000_000;
    let ahead = now + 2 * 86_400_000;
    let (future, _) = tour(&mut db, ahead);
    let (synced, _) = tour(&mut db, ahead);
    db.set_synced(SyncKind::Track, synced, 1).unwrap();
    let (soon, _) = tour(&mut db, now + 3_600_000);
    let (deleted, _) = tour(&mut db, ahead);
    db.delete_track(deleted, ahead).unwrap();
    let picture = db
        .add_media(&photo(future, None, "media/a.jpg"), ahead)
        .unwrap();

    assert_eq!(db.restamp_future(now).unwrap(), 3);
    let mark = |db: &Storage, kind, id| db.sync_mark(kind, id).unwrap().unwrap();
    let restamped = mark(&db, SyncKind::Track, future);
    assert_eq!((restamped.updated_at_ms, restamped.rev), (now, 2));
    let restamped = mark(&db, SyncKind::Media, picture);
    assert_eq!((restamped.updated_at_ms, restamped.rev), (now, 2));
    let restamped = mark(&db, SyncKind::Track, deleted);
    assert_eq!((restamped.updated_at_ms, restamped.rev), (now, 3));
    assert_eq!(db.deleted_tracks().unwrap(), [(deleted, now)]);

    let untouched = mark(&db, SyncKind::Track, synced);
    assert_eq!((untouched.updated_at_ms, untouched.rev), (ahead, 1));
    let untouched = mark(&db, SyncKind::Track, soon);
    assert_eq!(
        (untouched.updated_at_ms, untouched.rev),
        (now + 3_600_000, 1)
    );
    assert_eq!(db.restamp_future(now).unwrap(), 0);
}

#[test]
fn set_synced_keeps_a_newer_change() {
    let mut db = db();
    let (id, _) = tour(&mut db, 10);
    db.rename_track(id, "Two", 20).unwrap();
    db.rename_track(id, "Three", 30).unwrap();
    db.set_sync_problem(id, 3, "invalid").unwrap();
    assert!(changed(&db).is_empty());

    db.set_synced(SyncKind::Track, id, 2).unwrap();
    let mark = db.sync_mark(SyncKind::Track, id).unwrap().unwrap();
    assert_eq!((mark.rev, mark.synced_rev), (3, 2));
    // The problem went with it.
    assert_eq!(changed(&db), [(SyncKind::Track, id)]);
    db.set_synced(SyncKind::Track, id, 5).unwrap();
    let mark = db.sync_mark(SyncKind::Track, id).unwrap().unwrap();
    assert_eq!((mark.rev, mark.synced_rev), (3, 3));
    assert!(changed(&db).is_empty());
}

/// A synchronised tour with one photo; returns the tour and the photo.
fn synced_tour(db: &mut Storage) -> (Uuid, Uuid) {
    let (id, _) = tour(db, 10);
    let media = db.add_media(&photo(id, None, "media/a.jpg"), 11).unwrap();
    sync_all(db);
    (id, media)
}

#[test]
fn states() {
    type Setup = fn(&mut Storage, Uuid, Uuid);
    let cases: [(&str, Setup, SyncState); 17] = [
        ("all synced", |_, _, _| {}, SyncState::Synced),
        (
            "tour changed",
            |db, t, _| db.rename_track(t, "x", 50).unwrap(),
            SyncState::Waiting,
        ),
        (
            "photo changed",
            |db, _, m| db.set_media_text(m, Some("x"), false, 50).unwrap(),
            SyncState::Waiting,
        ),
        (
            "file held, not at the server",
            |db, _, m| {
                let f = SyncFile {
                    at_server: false,
                    ..file(m, "photo", 1)
                };
                db.put_sync_file(&f).unwrap();
            },
            SyncState::Waiting,
        ),
        (
            "file held and at the server",
            |db, _, m| db.put_sync_file(&file(m, "photo", 1)).unwrap(),
            SyncState::Synced,
        ),
        (
            "points held and at the server",
            |db, t, _| db.put_sync_file(&file(t, "points", 1)).unwrap(),
            SyncState::Synced,
        ),
        (
            "file wanted, at the server, not here",
            |db, _, m| {
                let f = SyncFile {
                    held: false,
                    wanted: 1,
                    ..file(m, "photo", 1)
                };
                db.put_sync_file(&f).unwrap();
            },
            SyncState::Incomplete,
        ),
        (
            "file not wanted, at the server, not here",
            |db, _, m| {
                let f = SyncFile {
                    held: false,
                    wanted: 0,
                    ..file(m, "photo", 1)
                };
                db.put_sync_file(&f).unwrap();
            },
            SyncState::Synced,
        ),
        (
            "file neither here nor at the server",
            |db, _, m| {
                let f = SyncFile {
                    held: false,
                    at_server: false,
                    ..file(m, "photo", 1)
                };
                db.put_sync_file(&f).unwrap();
            },
            SyncState::Incomplete,
        ),
        (
            "points neither here nor at the server",
            |db, t, _| {
                let f = SyncFile {
                    held: false,
                    at_server: false,
                    ..file(t, "points", 1)
                };
                db.put_sync_file(&f).unwrap();
            },
            SyncState::Incomplete,
        ),
        (
            "file failed",
            |db, _, m| {
                let f = SyncFile {
                    held: false,
                    wanted: 2,
                    failed: true,
                    ..file(m, "photo", 1)
                };
                db.put_sync_file(&f).unwrap();
            },
            SyncState::Error,
        ),
        (
            "problem of the tour at its rev",
            |db, t, _| db.set_sync_problem(t, 1, "too_large").unwrap(),
            SyncState::Error,
        ),
        (
            "problem of the photo at its rev",
            |db, _, m| db.set_sync_problem(m, 1, "invalid").unwrap(),
            SyncState::Error,
        ),
        (
            "problem of an older rev",
            |db, t, _| {
                db.set_sync_problem(t, 1, "invalid").unwrap();
                db.rename_track(t, "x", 50).unwrap();
            },
            SyncState::Waiting,
        ),
        (
            "problem while changed",
            |db, t, m| {
                db.set_media_text(m, Some("x"), false, 50).unwrap();
                db.set_sync_problem(t, 1, "clock_ahead").unwrap();
            },
            SyncState::Error,
        ),
        (
            "changed while incomplete",
            |db, t, m| {
                let f = SyncFile {
                    held: false,
                    wanted: 1,
                    ..file(m, "photo", 1)
                };
                db.put_sync_file(&f).unwrap();
                db.rename_track(t, "x", 50).unwrap();
            },
            SyncState::Waiting,
        ),
        (
            "missing file of a deleted photo",
            |db, _, m| {
                let f = SyncFile {
                    held: false,
                    at_server: false,
                    ..file(m, "photo", 1)
                };
                db.put_sync_file(&f).unwrap();
                db.delete_media(m, 50).unwrap();
                db.set_synced(SyncKind::Media, m, 2).unwrap();
            },
            SyncState::Synced,
        ),
    ];
    for (name, setup, expected) in cases {
        let mut db = db();
        let (id, media) = synced_tour(&mut db);
        setup(&mut db, id, media);
        let states = db.sync_states().unwrap();
        assert_eq!(states.get(&id), Some(&expected), "{name}");
        assert_eq!(states.len(), 1, "{name}");
    }
}

#[test]
fn states_name_only_synchronised_tours() {
    let mut db = db();
    let (id, _) = synced_tour(&mut db);
    let (gone, _) = tour(&mut db, 12);
    db.delete_track(gone, 13).unwrap();
    db.create_track(None, Activity::Flight, TrackState::Finished, 14)
        .unwrap();
    db.create_track(None, Activity::Hike, TrackState::Recording, 15)
        .unwrap();
    let states = db.sync_states().unwrap();
    assert_eq!(
        states.into_iter().collect::<Vec<_>>(),
        [(id, SyncState::Synced)]
    );
    for scope in [Scope::Owner(kim()), Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert!(db.sync_states().unwrap().is_empty(), "{scope:?}");
    }
}

#[test]
fn backlog_counts() {
    let mut db = db();
    assert_eq!(db.sync_backlog().unwrap(), SyncBacklog::default());
    // A synchronised tour: one file to fetch, one another device must upload.
    let (synced, media) = synced_tour(&mut db);
    let fetch = SyncFile {
        held: false,
        wanted: 1,
        ..file(synced, "points", 2)
    };
    db.put_sync_file(&fetch).unwrap();
    let elsewhere = SyncFile {
        held: false,
        at_server: false,
        ..file(media, "photo", 3)
    };
    db.put_sync_file(&elsewhere).unwrap();
    // A failed file.
    let (failing, _) = synced_tour(&mut db);
    let failed = SyncFile {
        held: false,
        wanted: 1,
        failed: true,
        ..file(failing, "points", 4)
    };
    db.put_sync_file(&failed).unwrap();
    // Two entries to send, one file to upload.
    let (fresh, _) = tour(&mut db, 10);
    let picture = db
        .add_media(&photo(fresh, None, "media/a.jpg"), 11)
        .unwrap();
    let upload = SyncFile {
        at_server: false,
        ..file(picture, "photo", 1)
    };
    db.put_sync_file(&upload).unwrap();
    // A refused entry.
    let (refused, _) = tour(&mut db, 12);
    db.set_sync_problem(refused, 1, "invalid").unwrap();

    let expected = SyncBacklog {
        entries: 2,
        uploads: 1,
        downloads: 1,
        elsewhere: 1,
        problems: 2,
    };
    assert_eq!(db.sync_backlog().unwrap(), expected);
    assert_eq!(db.sync_uploads().unwrap(), [upload]);
    assert_eq!(db.sync_downloads().unwrap(), [fetch]);
    db.clear_failed_files().unwrap();
    let retried = SyncFile {
        failed: false,
        ..failed
    };
    assert_eq!(db.sync_file(failing, "points").unwrap(), Some(retried));
    assert_eq!(db.sync_backlog().unwrap().downloads, 2);

    db.set_scope(Scope::Owner(kim()));
    assert_eq!(db.sync_backlog().unwrap(), SyncBacklog::default());
}

#[test]
fn files_are_found_by_item_and_sha() {
    let mut db = db();
    let (id, media) = synced_tour(&mut db);
    let points = file(id, "points", 1);
    let picture = file(media, "photo", 1);
    db.put_sync_file(&points).unwrap();
    db.put_sync_file(&picture).unwrap();
    assert_eq!(db.sync_file(id, "points").unwrap(), Some(points.clone()));
    assert_eq!(db.sync_file(id, "photo").unwrap(), None);
    let mut both = db.sync_files_by_sha(&[1; 32]).unwrap();
    both.sort_by_key(|f| f.item);
    let mut expected = vec![points.clone(), picture.clone()];
    expected.sort_by_key(|f| f.item);
    assert_eq!(both, expected);

    let replaced = SyncFile {
        sha256: [2; 32],
        size: 5,
        ..points
    };
    db.put_sync_file(&replaced).unwrap();
    assert_eq!(db.sync_file(id, "points").unwrap(), Some(replaced));
    db.delete_sync_file(media, "photo").unwrap();
    assert_eq!(db.sync_file(media, "photo").unwrap(), None);
    // Of an entry that is not there.
    let unknown = db.put_sync_file(&file(Uuid::now_v7(), "points", 1));
    assert!(
        matches!(unknown, Err(StorageError::NotFound(_))),
        "{unknown:?}"
    );
}

#[test]
fn want_track_files_raises_only() {
    let mut db = db();
    let (id, low) = synced_tour(&mut db);
    let high = db.add_media(&photo(id, None, "media/b.jpg"), 12).unwrap();
    let gone = db.add_media(&photo(id, None, "media/c.jpg"), 13).unwrap();
    db.delete_media(gone, 14).unwrap();
    let (other, other_media) = synced_tour(&mut db);
    let not_wanted = |item| SyncFile {
        held: false,
        ..file(item, "photo", 1)
    };
    for item in [low, gone, other_media] {
        db.put_sync_file(&not_wanted(item)).unwrap();
    }
    db.put_sync_file(&SyncFile {
        wanted: 2,
        ..not_wanted(high)
    })
    .unwrap();
    db.put_sync_file(&SyncFile {
        held: false,
        ..file(id, "points", 2)
    })
    .unwrap();
    db.put_sync_file(&SyncFile {
        held: false,
        ..file(other, "points", 2)
    })
    .unwrap();
    let wanted = |db: &Storage, item, role| db.sync_file(item, role).unwrap().unwrap().wanted;

    assert_eq!(db.want_track_files(id, 1).unwrap(), 1);
    assert_eq!(wanted(&db, low, "photo"), 1);
    assert_eq!(wanted(&db, high, "photo"), 2);
    assert_eq!(wanted(&db, gone, "photo"), 0);
    assert_eq!(wanted(&db, id, "points"), 0);
    assert_eq!(wanted(&db, other_media, "photo"), 0);
    assert_eq!(db.want_track_files(id, 1).unwrap(), 0);
    assert_eq!(db.want_track_files(id, 2).unwrap(), 1);
    assert_eq!(wanted(&db, low, "photo"), 2);
    assert_eq!(db.want_track_files(id, 0).unwrap(), 0);
    assert_eq!(wanted(&db, high, "photo"), 2);

    db.set_scope(Scope::Owner(kim()));
    assert_eq!(db.want_track_files(other, 2).unwrap(), 0);
    db.set_scope(Scope::Owner(alex()));
    assert_eq!(wanted(&db, other_media, "photo"), 0);
}

#[test]
fn unsynced_counts_unsent_routes_and_flights() {
    let mut db = db();
    // Sent completely.
    synced_tour(&mut db);
    let (_, changed_media) = synced_tour(&mut db);
    let (unsent_points, _) = synced_tour(&mut db);
    // Sent, but its photo changed since.
    db.set_media_text(changed_media, Some("x"), false, 20)
        .unwrap();
    // Sent, but its points never reached the server.
    let points = SyncFile {
        at_server: false,
        ..file(unsent_points, "points", 1)
    };
    db.put_sync_file(&points).unwrap();
    // Never sent, with a photo that was never sent either; deleted.
    let (fresh, _) = tour(&mut db, 10);
    db.add_media(&photo(fresh, None, "media/a.jpg"), 11)
        .unwrap();
    let (gone, _) = tour(&mut db, 30);
    db.delete_track(gone, 31).unwrap();

    db.save_route("One", "hike", 1.0, None, "{}", 40).unwrap();
    let taken = SyncedRoute {
        name: "Taken",
        profile: "hike",
        distance_m: 2.0,
        ascent_m: None,
        plan_json: "{}",
        source_rev: 1,
    };
    db.put_synced_route(Uuid::now_v7(), &taken, 41).unwrap();
    let deleted_route = db.save_route("Gone", "hike", 1.0, None, "{}", 42).unwrap();
    db.delete_route(deleted_route, 43).unwrap();
    // Flights count while not at the server: one of these is.
    for _ in 0..2 {
        db.create_track(None, Activity::Flight, TrackState::Finished, 50)
            .unwrap();
    }
    let sent = db
        .create_track(None, Activity::Flight, TrackState::Finished, 50)
        .unwrap();
    db.set_synced(SyncKind::Track, sent, 1).unwrap();

    let expected = Unsynced {
        tours: 2,
        media: 2,
        routes: 2,
        flights: 2,
        ..Unsynced::default()
    };
    assert_eq!(db.unsynced(None).unwrap(), expected);
    for scope in [Scope::Owner(kim()), Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert_eq!(db.unsynced(None).unwrap(), Unsynced::default(), "{scope:?}");
    }
}

#[test]
fn accounts_keep_cursor_and_time_of_sync() {
    let mut db = db();
    db.save_account(&account(alex())).unwrap();
    db.set_account_cursor(alex(), 42).unwrap();
    db.set_account_synced_at(alex(), 1_234).unwrap();
    let row = db.account(alex()).unwrap().unwrap();
    assert_eq!((row.cursor, row.last_sync_at), (42, Some(1_234)));
    // Saving the row again keeps it.
    db.save_account(&row).unwrap();
    assert_eq!(db.account(alex()).unwrap(), Some(row));
    let missing = db.set_account_cursor(kim(), 1);
    assert!(
        matches!(missing, Err(StorageError::NotFound(_))),
        "{missing:?}"
    );
}

#[test]
fn nothing_is_synchronised_without_an_account() {
    let mut db = Storage::open_in_memory().unwrap();
    let (id, _) = tour(&mut db, 10);
    let media = db.add_media(&photo(id, None, "media/a.jpg"), 11).unwrap();
    for scope in [Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert!(changed(&db).is_empty(), "{scope:?}");
        assert!(db.sync_mark(SyncKind::Track, id).unwrap().is_none());
        assert!(db.sync_mark(SyncKind::Media, media).unwrap().is_none());
        assert!(matches!(db.sync_track(id), Err(StorageError::NotFound(_))));
        let put = db.put_synced_track(&remote(Uuid::now_v7(), &[], 1), None);
        assert!(matches!(put, Err(StorageError::NoOwner)), "{put:?}");
        let put = db.put_synced_media(&remote_photo(Uuid::now_v7(), id, None, 1), None);
        assert!(matches!(put, Err(StorageError::NoOwner)), "{put:?}");
        assert_eq!(db.sync_backlog().unwrap(), SyncBacklog::default());
    }
}

// --- purge -----------------------------------------------------------------

fn temp_db(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("core-storage-sync-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("test.sqlite")
}

fn account(user: Uuid) -> AccountRow {
    AccountRow {
        user_id: user,
        login: "alex".into(),
        display: "Alex".into(),
        server: "http://192.0.2.1:8080".into(),
        device_id: Uuid::from_u128(0xd1),
        token: None,
        verifier: None,
        cursor: 0,
        added_at: 1,
        last_login_at: None,
        last_sync_at: None,
        sync_level: 1,
    }
}

fn recording(id: Uuid, flight: Uuid) -> RecordingRow {
    RecordingRow {
        id,
        sha256: [3; 32],
        flight: Some(flight),
        waiting: false,
        asked: None,
        deleted: false,
        file_name: "a.igc".into(),
        device: None,
        pilot: None,
        glider: None,
        damaged: 0,
        first_ms: 1_000,
        last_ms: 9_000,
        detected_start_ms: 2_000,
        detected_end_ms: 8_000,
        note: String::new(),
        corrected: None,
        seq: 0,
    }
}

/// Stores one of everything under `scope`; returns the ids it used and the
/// file of its photo.
fn fill(db: &mut Storage, scope: Scope, file_name: &'static str) -> (Vec<Uuid>, Uuid) {
    db.with_scope(scope, |db| {
        let (track, section) = tour(db, 10);
        let media = db
            .add_media(&photo(track, Some(section), file_name), 11)
            .unwrap();
        let label = PhotoLabel {
            kind: "landscape".into(),
            people: 0,
            words: vec!["Berg".into()],
            sentence: "Ein Berg.".into(),
            model: "seer:1b".into(),
            version: 1,
            made_at_ms: 20,
        };
        assert!(db.set_photo_label(media, &label).unwrap());
        let route = db.save_route("Route", "hike", 1.0, None, "{}", 12).unwrap();
        let flight = db
            .create_track(None, Activity::Flight, TrackState::Finished, 13)
            .unwrap();
        db.put_flight(&FlightRow {
            track_id: flight,
            by_hand: false,
            confirmed: false,
            hand: None,
            fields: FlightFields::default(),
            active: None,
            data_json: None,
            edited_at: 14,
        })
        .unwrap();
        let recorded = Uuid::now_v7();
        db.add_recording(&recording(recorded, flight)).unwrap();
        db.set_apart(recorded, track, 1).unwrap();
        let device = Uuid::now_v7();
        db.save_transfer_device(&DeviceRow {
            id: device,
            installation_id: Uuid::now_v7(),
            name: "Phone".into(),
            key: [7; 32],
            paired_at: 1_000,
            last_sent_at: None,
            owner: None,
        })
        .unwrap();
        let upload = Uuid::now_v7();
        db.save_transfer_upload(&UploadRow {
            id: upload,
            device_id: device,
            device_name: "Phone".into(),
            kind: "tour".into(),
            item_id: track,
            size: 10,
            sha256: [9; 32],
            received: 4,
            state_json: "{}".into(),
            answer: None,
            created_at: 10,
            updated_at: 20,
            owner: None,
        })
        .unwrap();
        db.save_transfer_sent(&SentRow {
            base_id: Uuid::from_u128(0xba5e),
            tour_id: track,
            status: "sent".into(),
            missing: 0,
            done_json: None,
            pending_json: None,
            upload_json: None,
            updated_at: 20,
        })
        .unwrap();
        db.save_transfer_declined(track, "{}").unwrap();
        if let Scope::Owner(_) = scope {
            db.put_sync_file(&file(track, "points", 1)).unwrap();
            db.put_sync_file(&file(media, "photo", 2)).unwrap();
            db.set_sync_problem(media, 1, "clock_ahead").unwrap();
        }
        let ids = vec![
            track, section, media, route, flight, recorded, device, upload,
        ];
        (ids, recorded)
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Every row of every table, blobs as hex.
fn dump(conn: &rusqlite::Connection) -> BTreeMap<String, Vec<String>> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    let tables: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut out = BTreeMap::new();
    for table in tables {
        let mut rows = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
        let columns = rows.column_count();
        let mut dumped: Vec<String> = rows
            .query_map([], |r| {
                let mut cells = Vec::new();
                for i in 0..columns {
                    let value: rusqlite::types::Value = r.get(i)?;
                    cells.push(match value {
                        rusqlite::types::Value::Blob(b) => hex(&b),
                        other => format!("{other:?}"),
                    });
                }
                Ok(cells.join(","))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        dumped.sort();
        out.insert(table, dumped);
    }
    out
}

#[test]
fn purge_owner_removes_one_owner() {
    let path = temp_db("purge");
    let mut db = Storage::open(&path).unwrap();
    let (unowned, _) = fill(&mut db, Scope::Unowned, "media/none.jpg");
    let (mut of_alex, alex_recording) = fill(&mut db, Scope::Owner(alex()), "media/alex.jpg");
    let (of_kim, _) = fill(&mut db, Scope::Owner(kim()), "media/kim.jpg");
    db.save_account(&account(alex())).unwrap();
    db.save_account(&account(kim())).unwrap();
    // A pair of a recording of alex and a track of kim hangs on alex's recording.
    let kim_track = of_kim[0];
    db.with_scope(Scope::Owner(kim()), |db| {
        db.set_apart(alex_recording, kim_track, 1).unwrap();
    });
    of_alex.push(alex());

    let conn = rusqlite::Connection::open(&path).unwrap();
    let before = dump(&conn);
    let of = |ids: &[Uuid], row: &String| ids.iter().any(|id| row.contains(&hex(id.as_bytes())));
    // Every table that holds something of alex is covered.
    let holding: Vec<&str> = before
        .iter()
        .filter(|(_, rows)| rows.iter().any(|r| of(&of_alex, r)))
        .map(|(t, _)| t.as_str())
        .collect();
    assert_eq!(
        holding,
        [
            "accounts",
            "flight_apart",
            "flight_recordings",
            "flights",
            "photo_labels",
            "routes",
            "sync_files",
            "sync_problems",
            "track_media",
            "track_points",
            "track_segments",
            "tracks",
            "transfer_declined",
            "transfer_devices",
            "transfer_sent",
            "transfer_uploads",
        ]
    );

    db.set_scope(Scope::Owner(kim()));
    let (files, recordings) = db.purge_owner(alex()).unwrap();
    assert_eq!(files, ["media/alex.jpg"]);
    assert_eq!(recordings, [alex_recording]);
    assert_eq!(db.scope(), Scope::Owner(kim()));

    let after = dump(&conn);
    for (table, rows) in &before {
        let kept: Vec<String> = rows.iter().filter(|r| !of(&of_alex, r)).cloned().collect();
        assert_eq!(after[table], kept, "{table}");
        assert!(after[table].iter().all(|r| !of(&of_alex, r)), "{table}");
    }
    let pair = format!(
        "{},{}",
        hex(alex_recording.as_bytes()),
        hex(kim_track.as_bytes())
    );
    assert!(before["flight_apart"].contains(&pair));
    assert!(!after["flight_apart"].contains(&pair));
    // The others' entries are still there, row by row.
    for ids in [&unowned, &of_kim] {
        for id in ids.iter() {
            let hex = hex(id.as_bytes());
            let count = |dump: &BTreeMap<String, Vec<String>>| {
                dump.values()
                    .flatten()
                    .filter(|r| r.contains(&hex) && !of(&of_alex, r))
                    .count()
            };
            assert_eq!(count(&after), count(&before));
            assert!(count(&after) > 0);
        }
    }
    drop(conn);
    drop(db);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn deletions_never_sent_count_as_synchronised() {
    let mut db = db();
    // Deleted before the first round: the tour with its media, and a photo on its own.
    let (gone, _) = tour(&mut db, 10);
    let with_it = db.add_media(&photo(gone, None, "media/a.jpg"), 11).unwrap();
    let (kept, _) = tour(&mut db, 12);
    let alone = db.add_media(&photo(kept, None, "media/b.jpg"), 13).unwrap();
    let live = db.add_media(&photo(kept, None, "media/c.jpg"), 14).unwrap();
    db.delete_track(gone, 20).unwrap();
    db.delete_media(alone, 21).unwrap();
    // Deleted after it was sent: that deletion still goes up.
    let (sent, _) = tour(&mut db, 15);
    db.set_synced(SyncKind::Track, sent, 1).unwrap();
    db.delete_track(sent, 22).unwrap();
    let marks = |db: &Storage| {
        [
            (SyncKind::Track, gone),
            (SyncKind::Media, with_it),
            (SyncKind::Media, alone),
        ]
        .map(|(kind, id)| db.sync_mark(kind, id).unwrap().unwrap())
    };
    let before = marks(&db);

    db.mark_unsent_deletions_synced().unwrap();
    for (mark, then) in marks(&db).iter().zip(before) {
        assert_eq!(mark.synced_rev, mark.rev);
        // No change: neither `rev` nor time.
        assert_eq!(
            (mark.rev, mark.updated_at_ms),
            (then.rev, then.updated_at_ms)
        );
    }
    let mut left = changed(&db);
    left.sort_by_key(|(_, id)| *id);
    let mut expected = vec![
        (SyncKind::Track, kept),
        (SyncKind::Track, sent),
        (SyncKind::Media, live),
    ];
    expected.sort_by_key(|(_, id)| *id);
    assert_eq!(left, expected);

    // Without an owner nothing is written.
    db.set_scope(Scope::Unowned);
    assert!(matches!(
        db.mark_unsent_deletions_synced(),
        Err(StorageError::NoOwner)
    ));
}

#[test]
fn revival_keeps_an_unsent_change_of_a_medium() {
    let mut db = db();
    let (id, _) = tour(&mut db, 10);
    let plain = db.add_media(&photo(id, None, "media/a.jpg"), 11).unwrap();
    let edited = db.add_media(&photo(id, None, "media/b.jpg"), 12).unwrap();
    sync_all(&mut db);
    db.set_media_text(edited, Some("Edited, never sent"), false, 15)
        .unwrap();
    let added = db.add_media(&photo(id, None, "media/c.jpg"), 16).unwrap();
    db.delete_track(id, 20).unwrap();
    // A deletion raises the `rev` of each medium by exactly one.
    let plain_mark = db.sync_mark(SyncKind::Media, plain).unwrap().unwrap();
    assert_eq!(plain_mark.rev, plain_mark.synced_rev + 1);

    revive(&mut db, id, 30);
    let mut left = changed(&db);
    left.sort_by_key(|(_, id)| *id);
    let mut expected = vec![(SyncKind::Media, edited), (SyncKind::Media, added)];
    expected.sort_by_key(|(_, id)| *id);
    assert_eq!(left, expected);
}

#[test]
fn want_track_files_tries_failed_ones_again() {
    let mut db = db();
    let (id, picture) = synced_tour(&mut db);
    let failed = |item, role| SyncFile {
        held: false,
        wanted: 1,
        failed: true,
        ..file(item, role, 3)
    };
    db.put_sync_file(&failed(picture, "photo")).unwrap();
    db.put_sync_file(&failed(id, "points")).unwrap();
    assert_eq!(db.sync_downloads().unwrap(), vec![]);

    assert_eq!(db.want_track_files(id, 1).unwrap(), 2);
    assert!(!db.sync_file(picture, "photo").unwrap().unwrap().failed);
    assert!(!db.sync_file(id, "points").unwrap().unwrap().failed);
    assert_eq!(db.sync_downloads().unwrap().len(), 2);
    assert_eq!(db.want_track_files(id, 1).unwrap(), 0);
}

#[test]
fn purging_a_track_forgets_its_files_and_problems() {
    let mut db = db();
    let (id, picture) = synced_tour(&mut db);
    let (other, other_picture) = synced_tour(&mut db);
    for (item, role) in [
        (id, "points"),
        (picture, "photo"),
        (other, "points"),
        (other_picture, "photo"),
    ] {
        db.put_sync_file(&file(item, role, 4)).unwrap();
        db.set_sync_problem(item, 1, "invalid").unwrap();
    }
    assert_eq!(db.sync_backlog().unwrap().problems, 4);
    db.delete_track(id, 30).unwrap();
    db.purge_track(id).unwrap();
    assert_eq!(db.sync_files_by_sha(&[4; 32]).unwrap().len(), 2);
    assert!(db.sync_file(other, "points").unwrap().is_some());
    assert!(db.sync_file(other_picture, "photo").unwrap().is_some());

    // Created anew under its id, at `rev` 1: nothing old holds it back.
    let track = db.load_track(other).unwrap();
    let sections = db.segment_ids(other).unwrap();
    db.import_track_with_ids(
        id,
        &sections_like(&sections),
        &track,
        Activity::Hike,
        &TourValues::empty(),
        40,
    )
    .unwrap();
    assert_eq!(db.sync_file(id, "points").unwrap(), None);
    assert!(changed(&db).contains(&(SyncKind::Track, id)));
    assert_eq!(db.sync_backlog().unwrap().problems, 2);
}

/// New ids, as many as `sections`.
fn sections_like(sections: &[Uuid]) -> Vec<Uuid> {
    sections.iter().map(|_| Uuid::now_v7()).collect()
}
