//! What a photo shows, as a model on this computer described it. A label hangs
//! on its photo and goes with it, but is no change of it: it is not
//! synchronised and touches neither `rev` nor `updated_at`.
//!
//! The rows of `track_media` are only ever updated in place, never replaced
//! (`INSERT OR REPLACE` would delete the row first, and the label with it).

use std::collections::HashSet;
use std::fmt;
use std::ops::RangeInclusive;

use rusqlite::{Row, params};
use uuid::Uuid;

use crate::{Scope, Storage, StorageError};

/// What a photo shows.
#[derive(Clone, PartialEq, Eq)]
pub struct PhotoLabel {
    /// Name of the kind, such as `landscape`; the storage takes any.
    pub kind: String,
    /// How many people are clearly to be seen.
    pub people: u32,
    pub words: Vec<String>,
    pub sentence: String,
    /// The model that described it.
    pub model: String,
    /// Version of the request to the model.
    pub version: u32,
    pub made_at_ms: i64,
}

/// Without what it says of a photo, which is private.
impl fmt::Debug for PhotoLabel {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("PhotoLabel")
            .field("kind", &self.kind)
            .field("people", &self.people)
            .field("words", &self.words.len())
            .field("sentence_chars", &self.sentence.chars().count())
            .field("model", &self.model)
            .field("version", &self.version)
            .field("made_at_ms", &self.made_at_ms)
            .finish()
    }
}

/// A photo with its label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelledPhoto {
    pub media: Uuid,
    pub track: Uuid,
    pub time_ms: Option<i64>,
    pub label: PhotoLabel,
}

/// How many photos have a label, of how many.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LabelCount {
    pub labelled: usize,
    pub all: usize,
}

/// What a list of photos says of their tour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourHead {
    pub id: Uuid,
    /// `None` also if it cannot be read.
    pub name: Option<String>,
    /// Of the first point with a time.
    pub started_at_ms: Option<i64>,
    pub created_at_ms: i64,
}

/// The tours as one JSON text, for `unhex(value)` of `json_each`: SQLite limits
/// the number of parameters.
fn json_of(tracks: &[Uuid]) -> String {
    let ids: Vec<String> = tracks.iter().map(|id| id.simple().to_string()).collect();
    serde_json::Value::from(ids).to_string()
}

/// A photo of a tour; `label` is `None` without one that can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourPhoto {
    pub media: Uuid,
    pub track: Uuid,
    pub time_ms: Option<i64>,
    /// As in [`MediaRecord::file`]; whether it is there is not looked at.
    ///
    /// [`MediaRecord::file`]: crate::MediaRecord::file
    pub file: Option<String>,
    pub label: Option<PhotoLabel>,
}

/// A photo of a tour or a flight by its content; without `Debug`, as that is private.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PhotoContent {
    pub media: Uuid,
    /// SHA-256 of the file, whether it is here or not; `None` if no synchronisation
    /// knows it.
    pub sha256: Option<[u8; 32]>,
}

/// SQL condition that the medium `m` is a photo of the tour `t` of this scope,
/// both live. Flights are no tours.
fn is_tour_photo(scope: Scope) -> String {
    format!(
        "m.kind = 'photo' AND m.deleted_at IS NULL AND t.deleted_at IS NULL
         AND t.state = 'finished' AND t.activity <> 'flight' AND {}",
        scope.owns("t.owner")
    )
}

/// The label from column 3 on; `None` if there is none or it cannot be read:
/// the photo is then labelled anew.
fn read_label(row: &Row<'_>) -> Option<PhotoLabel> {
    let words: String = row.get(5).ok()?;
    Some(PhotoLabel {
        kind: row.get(3).ok()?,
        people: row.get(4).ok()?,
        words: serde_json::from_str(&words).ok()?,
        sentence: row.get(6).ok()?,
        model: row.get(7).ok()?,
        version: row.get(8).ok()?,
        made_at_ms: row.get(9).ok()?,
    })
}

impl Storage {
    /// Stores what a photo shows, in place of what was stored before.
    /// `false`: the photo is gone, not of this scope or none of a tour;
    /// nothing is stored.
    pub fn set_photo_label(
        &mut self,
        media: Uuid,
        label: &PhotoLabel,
    ) -> Result<bool, StorageError> {
        let words = serde_json::to_string(&label.words)
            .map_err(|e| StorageError::Corrupt(e.to_string()))?;
        // One statement: the photo cannot go between the check and the write.
        let stored = self.conn.execute(
            &format!(
                "INSERT INTO photo_labels (media_id, kind, people, words_json, sentence, model,
                     version, made_at)
                 SELECT m.id, ?2, ?3, ?4, ?5, ?6, ?7, ?8
                 FROM track_media m JOIN tracks t ON t.id = m.track_id
                 WHERE m.id = ?1 AND {}
                 ON CONFLICT (media_id) DO UPDATE SET kind = excluded.kind,
                     people = excluded.people, words_json = excluded.words_json,
                     sentence = excluded.sentence, model = excluded.model,
                     version = excluded.version, made_at = excluded.made_at",
                is_tour_photo(self.scope)
            ),
            params![
                media,
                label.kind,
                label.people,
                words,
                label.sentence,
                label.model,
                label.version,
                label.made_at_ms
            ],
        )?;
        Ok(stored > 0)
    }

    /// The labelled photos of these tours, or of all with `None`; the newest
    /// tour first, as [`Storage::list_tracks`], and within it as
    /// [`Storage::list_media`]. Without deleted photos and tours and without
    /// flights.
    pub fn photo_labels(
        &self,
        tracks: Option<&[Uuid]>,
    ) -> Result<Vec<LabelledPhoto>, StorageError> {
        let photos = self.tour_photos(tracks)?.into_iter();
        Ok(photos
            .filter_map(|photo| {
                Some(LabelledPhoto {
                    media: photo.media,
                    track: photo.track,
                    time_ms: photo.time_ms,
                    label: photo.label?,
                })
            })
            .collect())
    }

    /// The other photos of these tours, in the same order; whether their
    /// files are there is not looked at.
    pub fn photos_without_label(&self, tracks: Option<&[Uuid]>) -> Result<Vec<Uuid>, StorageError> {
        let photos = self.tour_photos(tracks)?.into_iter();
        Ok(photos
            .filter(|photo| photo.label.is_none())
            .map(|photo| photo.media)
            .collect())
    }

    /// How many photos [`Storage::photo_labels`] finds, and how many there are.
    pub fn label_count(&self, tracks: Option<&[Uuid]>) -> Result<LabelCount, StorageError> {
        let photos = self.tour_photos(tracks)?;
        Ok(LabelCount {
            labelled: photos.iter().filter(|photo| photo.label.is_some()).count(),
            all: photos.len(),
        })
    }

    /// Name and beginning of these tours, in no order; without flights and those
    /// that are deleted. Reads no more points than it needs, so where a track goes
    /// back in time the beginning is not that of [`Storage::track`], the earliest.
    pub fn tour_heads(&self, tracks: &[Uuid]) -> Result<Vec<TourHead>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.id, t.name, t.created_at,
                 (SELECT (SELECT p.time_ms FROM track_points p
                          WHERE p.segment_id = s.id AND p.time_ms IS NOT NULL
                          ORDER BY p.seq LIMIT 1) AS first
                  FROM track_segments s
                  WHERE s.track_id = t.id AND first IS NOT NULL
                  ORDER BY s.seq LIMIT 1)
             FROM tracks t
             WHERE t.id IN (SELECT unhex(value) FROM json_each(?1))
                 AND t.deleted_at IS NULL AND t.state = 'finished' AND t.activity <> 'flight'
                 AND {}",
            self.scope.owns("t.owner")
        ))?;
        let rows = stmt.query_map([json_of(tracks)], |row| {
            Ok(TourHead {
                id: row.get(0)?,
                name: row.get(1).ok().flatten(),
                created_at_ms: row.get(2)?,
                started_at_ms: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Where each tour begins, latitude and longitude, in no order; without flights and
    /// those that are deleted or have no points here. Reads one point of each.
    pub fn tour_begins(&self) -> Result<Vec<(Uuid, [f64; 2])>, StorageError> {
        // Not in another order: else it would go through all points.
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.id, p.lat, p.lon
             FROM tracks t CROSS JOIN track_points p
                 ON p.segment_id = (SELECT s.id FROM track_segments s
                                    WHERE s.track_id = t.id AND EXISTS
                                        (SELECT 1 FROM track_points q WHERE q.segment_id = s.id)
                                    ORDER BY s.seq LIMIT 1)
                 AND p.seq = (SELECT MIN(q.seq) FROM track_points q
                              WHERE q.segment_id = p.segment_id)
             WHERE t.deleted_at IS NULL AND t.state = 'finished' AND t.activity <> 'flight'
                 AND {}",
            self.scope.owns("t.owner")
        ))?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, [row.get(1)?, row.get(2)?])))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The photos that were deleted, alone or with their tour, those of flights too. One
    /// that is neither here nor among the living was never here, or is not any more, as
    /// after an older backup was restored: that says nothing of it.
    pub fn deleted_photos(&self) -> Result<HashSet<Uuid>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT m.id FROM tracks t JOIN track_media m ON m.track_id = t.id
             WHERE m.kind = 'photo' AND (m.deleted_at IS NOT NULL OR t.deleted_at IS NOT NULL)
                 AND {}",
            self.scope.owns("t.owner")
        ))?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The photos that were taken in this time on tours and flights, and all of
    /// `track`. Without deleted ones.
    pub fn photos_around(
        &self,
        track: Uuid,
        time_ms: RangeInclusive<i64>,
    ) -> Result<Vec<PhotoContent>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT m.id, f.sha256 FROM tracks t JOIN track_media m ON m.track_id = t.id
                 LEFT JOIN sync_files f ON f.item_id = m.id AND f.role = 'file'
             WHERE (t.id = ?1 OR m.time_ms BETWEEN ?2 AND ?3) AND m.kind = 'photo'
                 AND m.deleted_at IS NULL AND t.deleted_at IS NULL AND {}",
            self.scope.owns("t.owner")
        ))?;
        let around = params![track, time_ms.start(), time_ms.end()];
        let rows = stmt.query_map(around, |row| {
            Ok(PhotoContent {
                media: row.get(0)?,
                sha256: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Counts on with every row that is written, whatever it is of: what was read
    /// before still holds while this number is the same.
    pub fn changes(&self) -> u64 {
        self.conn.total_changes()
    }

    /// The photos of these tours with a label and without, in the order of
    /// [`Storage::photo_labels`].
    pub fn tour_photos(&self, tracks: Option<&[Uuid]>) -> Result<Vec<TourPhoto>, StorageError> {
        let named = tracks.map(json_of);
        let of_named = match named {
            Some(_) => "t.id IN (SELECT unhex(value) FROM json_each(?1))",
            None => "?1 IS NULL",
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT m.id, m.track_id, m.time_ms, l.kind, l.people, l.words_json, l.sentence,
                 l.model, l.version, l.made_at, m.file
             FROM tracks t JOIN track_media m ON m.track_id = t.id
                 LEFT JOIN photo_labels l ON l.media_id = m.id
             WHERE {of_named} AND {}
             ORDER BY t.created_at DESC, t.id DESC,
                 m.time_ms IS NULL, m.time_ms, m.created_at, m.id",
            is_tour_photo(self.scope)
        ))?;
        let rows = stmt.query_map([named], |row| {
            Ok(TourPhoto {
                media: row.get(0)?,
                track: row.get(1)?,
                time_ms: row.get(2)?,
                file: row.get(10)?,
                label: read_label(row),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
