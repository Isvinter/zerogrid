//! Several changes as one: all of them are stored, or none.

use std::ops::Deref;

use rusqlite::{Connection, Savepoint, Transaction};

use crate::{Storage, StorageError};

/// A [`Storage::transaction`] that was not committed.
#[derive(Debug)]
pub struct Aborted<E> {
    pub error: E,
    /// Whether it is certain that nothing was stored. If committing itself
    /// failed, it may not be, not even after the database is opened again.
    pub rolled_back: bool,
}

/// Ends a transaction that was begun and is not committed, also on a panic.
struct Open<'a>(&'a mut Storage);

impl Open<'_> {
    fn is_open(&self) -> bool {
        !self.0.conn.is_autocommit()
    }

    /// Returns whether no transaction is open (any more). SQLite ends it by
    /// itself on some errors.
    fn roll_back(&self) -> bool {
        if self.is_open() {
            let _ = self.0.conn.execute_batch("ROLLBACK");
        }
        !self.is_open()
    }
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.roll_back();
    }
}

impl Storage {
    /// Stores everything `work` does, or nothing if it fails or panics. `work`
    /// must pass on every error it gets: after some of them SQLite has ended
    /// the transaction. Cannot be used inside itself, which is an error and
    /// leaves the outer one as it is.
    pub fn transaction<T, E: From<StorageError>>(
        &mut self,
        work: impl FnOnce(&mut Storage) -> Result<T, E>,
    ) -> Result<T, Aborted<E>> {
        let aborted = |error: rusqlite::Error, rolled_back| Aborted {
            error: StorageError::from(error).into(),
            rolled_back,
        };
        // Immediate: waits for other connections now, not in the middle, where
        // it would fail at once.
        self.conn
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| aborted(e, true))?;
        let open = Open(self);
        let value = match work(&mut *open.0) {
            Ok(value) => value,
            Err(error) => {
                let rolled_back = open.roll_back();
                return Err(Aborted { error, rolled_back });
            }
        };
        match open.0.conn.execute_batch("COMMIT") {
            Ok(()) => Ok(value),
            // Still open, it was not committed. Otherwise SQLite ended it, and
            // its log may or may not have all of it.
            Err(e) => Err(aborted(e, open.is_open() && open.roll_back())),
        }
    }
}

/// A transaction of one method: part of the one around it, if there is one.
/// Undone unless committed.
pub(crate) enum Atomic<'a> {
    Alone(Transaction<'a>),
    Inside(Savepoint<'a>),
}

pub(crate) fn atomic(conn: &mut Connection) -> rusqlite::Result<Atomic<'_>> {
    if conn.is_autocommit() {
        conn.transaction().map(Atomic::Alone)
    } else {
        conn.savepoint().map(Atomic::Inside)
    }
}

impl Atomic<'_> {
    pub(crate) fn commit(self) -> rusqlite::Result<()> {
        match self {
            Atomic::Alone(transaction) => transaction.commit(),
            Atomic::Inside(savepoint) => savepoint.commit(),
        }
    }
}

impl Deref for Atomic<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        match self {
            Atomic::Alone(transaction) => transaction,
            Atomic::Inside(savepoint) => savepoint,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use core_track::{
        Activity, SECTION_RULES_VERSION, Segment, TourSections, TourValues, Track, TrackStats,
    };
    use uuid::Uuid;

    use super::*;
    use crate::{MediaKind, MediaSource, NewMedia, Presence};

    /// Values of a track without statistics and without sections.
    fn no_values() -> TourValues {
        TourValues {
            stats: TrackStats::default(),
            sections: TourSections {
                v: SECTION_RULES_VERSION,
                sections: Vec::new(),
            },
        }
    }

    fn segments(n: usize) -> (Vec<Uuid>, Track) {
        let track = Track {
            segments: vec![Segment::default(); n],
            ..Track::default()
        };
        ((0..n).map(|_| Uuid::now_v7()).collect(), track)
    }

    /// Uses every method that has a transaction of its own. Returns the track
    /// that is left and the deleted one; a third one was purged.
    fn use_all(storage: &mut Storage) -> Result<[Uuid; 3], StorageError> {
        let tracks = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let stats = no_values();
        for id in tracks {
            let (ids, track) = segments(2);
            storage.import_track_with_ids(id, &ids, &track, Activity::Hike, &stats, 1)?;
        }
        let [live, deleted, purged] = tracks;
        let (ids, track) = segments(1);
        storage.replace_segments(live, &ids, &track, &stats, 2)?;
        storage.set_segment_activity(live, 0, Activity::Bike, 3)?;
        storage.append_points(ids[0], &[])?;
        storage.add_media(&note(live), 4)?;
        storage.delete_track(deleted, 5)?;
        storage.purge_track(purged)?;
        Ok(tracks)
    }

    fn note(track_id: Uuid) -> NewMedia<'static> {
        NewMedia {
            track_id,
            segment_id: None,
            kind: MediaKind::Text,
            source: MediaSource::Typed,
            time_ms: None,
            lat: None,
            lon: None,
            file: None,
            text: Some("x"),
        }
    }

    fn assert_used(storage: &Storage, [live, deleted, purged]: [Uuid; 3]) {
        assert!(storage.conn.is_autocommit());
        assert_eq!(storage.segment_ids(live).unwrap().len(), 1);
        let (_, sections) = storage.track_marks(live).unwrap();
        assert_eq!(sections[0].1, Activity::Bike);
        assert_eq!(storage.list_media(live).unwrap().len(), 1);
        let presence = |id| storage.track_presence(id).unwrap();
        assert_eq!(presence(deleted), Presence::Deleted);
        assert_eq!(presence(purged), Presence::Absent);
    }

    fn assert_empty(storage: &Storage) {
        assert!(storage.conn.is_autocommit(), "a transaction stayed open");
        let count = |table: &str| {
            let sql = format!("SELECT COUNT(*) FROM {table}");
            let count = storage.conn.query_row(&sql, [], |row| row.get::<_, i64>(0));
            count.unwrap()
        };
        assert_eq!(count("tracks") + count("track_segments"), 0);
        assert_eq!(count("track_media"), 0);
    }

    #[test]
    fn methods_work_inside_and_outside() {
        let mut storage = Storage::open_in_memory().unwrap();
        let outside = use_all(&mut storage).unwrap();
        assert_used(&storage, outside);
        let inside = storage.transaction(|storage| {
            let used = use_all(storage)?;
            assert!(!storage.conn.is_autocommit());
            Ok::<_, StorageError>(used)
        });
        assert_used(&storage, inside.unwrap());
        assert_used(&storage, outside);
    }

    #[test]
    fn a_failed_method_undoes_itself_alone() {
        let mut storage = Storage::open_in_memory().unwrap();
        let fail = |storage: &mut Storage| {
            // The second section has the id of the first.
            let (ids, track) = segments(2);
            let (id, stats) = (Uuid::now_v7(), no_values());
            let ids = [ids[0], ids[0]];
            let failed = storage.import_track_with_ids(id, &ids, &track, Activity::Hike, &stats, 1);
            assert!(failed.unwrap_err().is_refusal());
            assert_eq!(storage.track_presence(id).unwrap(), Presence::Absent);
        };
        fail(&mut storage);
        assert_empty(&storage);
        let used = storage.transaction(|storage| {
            let used = use_all(storage)?;
            fail(storage);
            Ok::<_, StorageError>(used)
        });
        assert_used(&storage, used.unwrap());
    }

    #[test]
    fn errors_and_panics_undo_everything() {
        let mut storage = Storage::open_in_memory().unwrap();
        let failed = storage.transaction(|storage| {
            use_all(storage)?;
            Err::<(), _>(StorageError::Invalid("expected".into()))
        });
        assert!(failed.unwrap_err().rolled_back);
        assert_empty(&storage);

        let panicked = catch_unwind(AssertUnwindSafe(|| {
            storage.transaction(|storage| -> Result<(), StorageError> {
                use_all(storage)?;
                panic!("expected in this test")
            })
        }));
        assert!(panicked.is_err());
        assert_empty(&storage);

        // SQLite ends the transaction by itself on some errors.
        let failed = storage.transaction(|storage| {
            use_all(storage)?;
            storage.conn.execute_batch("ROLLBACK")?;
            Err::<(), _>(StorageError::Invalid("expected".into()))
        });
        assert!(failed.unwrap_err().rolled_back);
        assert_empty(&storage);
        let used = storage.transaction(use_all).unwrap();
        assert_used(&storage, used);
    }

    #[test]
    fn failed_commit_leaves_no_transaction() {
        let mut storage = Storage::open_in_memory().unwrap();
        // Refused only by COMMIT, which leaves the transaction open.
        let failed = storage.transaction(|storage| {
            use_all(storage)?;
            let sql = "PRAGMA defer_foreign_keys = ON;
                 UPDATE track_segments SET track_id = x'00'
                 WHERE id = (SELECT MIN(id) FROM track_segments)";
            storage.conn.execute_batch(sql).unwrap();
            Ok::<_, StorageError>(())
        });
        let failed = failed.unwrap_err();
        assert!(failed.rolled_back && failed.error.is_refusal());
        assert_empty(&storage);

        // It was ended before: who knows how.
        let failed = storage.transaction(|storage| {
            use_all(storage)?;
            storage.conn.execute_batch("ROLLBACK")?;
            Ok::<_, StorageError>(())
        });
        assert!(!failed.unwrap_err().rolled_back);
        assert_empty(&storage);
        let used = storage.transaction(use_all).unwrap();
        assert_used(&storage, used);
    }

    #[test]
    fn a_second_transaction_inside_is_refused() {
        let mut storage = Storage::open_in_memory().unwrap();
        let used = storage.transaction(|storage| {
            let used = use_all(storage)?;
            let inner = storage.transaction(|_| Ok::<_, StorageError>(()));
            assert!(inner.is_err());
            assert!(!storage.conn.is_autocommit());
            Ok::<_, StorageError>(used)
        });
        assert_used(&storage, used.unwrap());
    }
}
