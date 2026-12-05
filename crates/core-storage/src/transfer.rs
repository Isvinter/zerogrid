//! What sending tours from Trail to Base keeps: on Base the paired devices and
//! the uploads they make, on Trail the paired Base and what was sent to it.
//! Both apps share one schema. Keys never show up in `Debug` output.
//!
//! Paired devices and uploads have an owner. Reading one by its id ignores
//! the scope: receiving must find the device before it knows the owner.
//! What Trail keeps (paired Base, what was sent, declined changes) has none:
//! one account per device.

use std::fmt;

use core_track::{Activity, SegmentReason};
use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::scope::refuse_foreign;
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// A device (Trail) paired with this Base.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceRow {
    pub id: Uuid,
    pub installation_id: Uuid,
    pub name: String,
    pub key: [u8; 32],
    pub paired_at: i64,
    pub last_sent_at: Option<i64>,
    /// The account it belongs to, as read; `None` for no account. On save the
    /// storage writes the owner of the current scope and ignores this field,
    /// so `None` in a row to be saved is harmless.
    pub owner: Option<Uuid>,
}

impl fmt::Debug for DeviceRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceRow")
            .field("id", &self.id)
            .field("installation_id", &self.installation_id)
            .field("name", &self.name)
            .field("key", &"[redacted]")
            .field("paired_at", &self.paired_at)
            .field("last_sent_at", &self.last_sent_at)
            .field("owner", &self.owner)
            .finish()
    }
}

/// An upload to Base. `state_json` is opaque here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadRow {
    pub id: Uuid,
    pub device_id: Uuid,
    pub device_name: String,
    pub kind: String,
    pub item_id: Uuid,
    pub size: u64,
    pub sha256: [u8; 32],
    pub received: u64,
    pub state_json: String,
    pub answer: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    /// The account it belongs to, as read; `None` for no account. On save the
    /// storage writes the owner of the current scope and ignores this field,
    /// so `None` in a row to be saved is harmless.
    pub owner: Option<Uuid>,
}

/// The Base this Trail is paired with.
#[derive(Clone, PartialEq, Eq)]
pub struct PairedBaseRow {
    pub base_id: Uuid,
    pub device_id: Uuid,
    pub key: [u8; 32],
    pub address: String,
    pub paired_at: i64,
}

impl fmt::Debug for PairedBaseRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairedBaseRow")
            .field("base_id", &self.base_id)
            .field("device_id", &self.device_id)
            .field("key", &"[redacted]")
            .field("address", &self.address)
            .field("paired_at", &self.paired_at)
            .finish()
    }
}

/// What Trail knows about one tour it sent, or tried to send, to one Base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentRow {
    pub base_id: Uuid,
    pub tour_id: Uuid,
    pub status: String,
    pub missing: u64,
    pub done_json: Option<String>,
    pub pending_json: Option<String>,
    pub upload_json: Option<String>,
    pub updated_at: i64,
}

fn corrupt(what: &str) -> StorageError {
    StorageError::Corrupt(format!("`{what}` in the transfer tables"))
}

fn key_of(bytes: Vec<u8>, what: &str) -> Result<[u8; 32], StorageError> {
    bytes.try_into().map_err(|_| corrupt(what))
}

fn count_of(value: i64, what: &str) -> Result<u64, StorageError> {
    u64::try_from(value).map_err(|_| corrupt(what))
}

fn db_count(value: u64, what: &str) -> Result<i64, StorageError> {
    i64::try_from(value).map_err(|_| StorageError::Invalid(format!("`{what}` is too large")))
}

type RawDevice = (Uuid, Uuid, String, Vec<u8>, i64, Option<i64>, Option<Uuid>);

const DEVICE_COLUMNS: &str = "id, installation_id, name, key, paired_at, last_sent_at, owner";

fn read_device(row: &Row<'_>) -> rusqlite::Result<RawDevice> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

fn device_of(raw: RawDevice) -> Result<DeviceRow, StorageError> {
    let (id, installation_id, name, key, paired_at, last_sent_at, owner) = raw;
    Ok(DeviceRow {
        id,
        installation_id,
        name,
        key: key_of(key, "key")?,
        paired_at,
        last_sent_at,
        owner,
    })
}

type RawUpload = (
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    i64,
    Vec<u8>,
    i64,
    String,
    Option<String>,
    i64,
    i64,
    Option<Uuid>,
);

const UPLOAD_COLUMNS: &str = "id, device_id, device_name, kind, item_id, size, sha256, received,
    state_json, answer, created_at, updated_at, owner";

fn read_upload(row: &Row<'_>) -> rusqlite::Result<RawUpload> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get(8)?,
        row.get(9)?,
        row.get(10)?,
        row.get(11)?,
        row.get(12)?,
    ))
}

fn upload_of(raw: RawUpload) -> Result<UploadRow, StorageError> {
    let (id, device_id, device_name, kind, item_id, size, sha256, received) =
        (raw.0, raw.1, raw.2, raw.3, raw.4, raw.5, raw.6, raw.7);
    Ok(UploadRow {
        id,
        device_id,
        device_name,
        kind,
        item_id,
        size: count_of(size, "size")?,
        sha256: key_of(sha256, "sha256")?,
        received: count_of(received, "received")?,
        state_json: raw.8,
        answer: raw.9,
        created_at: raw.10,
        updated_at: raw.11,
        owner: raw.12,
    })
}

type RawSent = (
    Uuid,
    Uuid,
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);

const SENT_COLUMNS: &str =
    "base_id, tour_id, status, missing, done_json, pending_json, upload_json, updated_at";

fn read_sent(row: &Row<'_>) -> rusqlite::Result<RawSent> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
    ))
}

fn sent_of(raw: RawSent) -> Result<SentRow, StorageError> {
    Ok(SentRow {
        base_id: raw.0,
        tour_id: raw.1,
        status: raw.2,
        missing: count_of(raw.3, "missing")?,
        done_json: raw.4,
        pending_json: raw.5,
        upload_json: raw.6,
        updated_at: raw.7,
    })
}

/// A section of a track: id, activity, reason and number of points.
pub type SectionCount = (Uuid, Activity, SegmentReason, u64);

impl Storage {
    // --- devices paired with this Base -------------------------------------

    /// Stores a device of the scope, replacing the one with the same id.
    /// [`StorageError::OtherOwner`] if that one is another owner's.
    pub fn save_transfer_device(&mut self, device: &DeviceRow) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        refuse_foreign(&tx, self.scope, "transfer_devices", device.id)?;
        tx.execute(
            &format!(
                "INSERT OR REPLACE INTO transfer_devices ({DEVICE_COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"
            ),
            params![
                device.id,
                device.installation_id,
                device.name,
                device.key.as_slice(),
                device.paired_at,
                device.last_sent_at,
                owner
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The device with this id, whoever owns it.
    pub fn transfer_device(&self, id: Uuid) -> Result<Option<DeviceRow>, StorageError> {
        let raw = self
            .conn
            .query_row(
                &format!("SELECT {DEVICE_COLUMNS} FROM transfer_devices WHERE id = ?1"),
                [id],
                read_device,
            )
            .optional()?;
        raw.map(device_of).transpose()
    }

    /// All devices, the first paired first.
    pub fn list_transfer_devices(&self) -> Result<Vec<DeviceRow>, StorageError> {
        self.devices_where(&self.scope.owns("owner"))
    }

    /// The devices of every owner, whatever the scope, the first paired
    /// first. For housekeeping only, such as deleting files no upload needs:
    /// never for what is shown or sent.
    pub fn transfer_devices_of_all_owners(&self) -> Result<Vec<DeviceRow>, StorageError> {
        self.devices_where("1")
    }

    fn devices_where(&self, condition: &str) -> Result<Vec<DeviceRow>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {DEVICE_COLUMNS} FROM transfer_devices WHERE {condition}
             ORDER BY paired_at, id"
        ))?;
        let rows = stmt.query_map([], read_device)?;
        rows.map(|raw| device_of(raw?)).collect()
    }

    pub fn set_transfer_device_last_sent(
        &mut self,
        id: Uuid,
        at_ms: i64,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            &format!(
                "UPDATE transfer_devices SET last_sent_at = ?2 WHERE id = ?1 AND {}",
                self.scope.owns("owner")
            ),
            params![id, at_ms],
        )?;
        Ok(())
    }

    /// Removes a device; its uploads stay.
    pub fn delete_transfer_device(&mut self, id: Uuid) -> Result<(), StorageError> {
        self.conn.execute(
            &format!(
                "DELETE FROM transfer_devices WHERE id = ?1 AND {}",
                self.scope.owns("owner")
            ),
            [id],
        )?;
        Ok(())
    }

    // --- uploads to this Base ----------------------------------------------

    /// Stores an upload of the scope, replacing the one with the same id.
    /// [`StorageError::OtherOwner`] if that one is another owner's.
    pub fn save_transfer_upload(&mut self, upload: &UploadRow) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        refuse_foreign(&tx, self.scope, "transfer_uploads", upload.id)?;
        tx.execute(
            &format!(
                "INSERT OR REPLACE INTO transfer_uploads ({UPLOAD_COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"
            ),
            params![
                upload.id,
                upload.device_id,
                upload.device_name,
                upload.kind,
                upload.item_id,
                db_count(upload.size, "size")?,
                upload.sha256.as_slice(),
                db_count(upload.received, "received")?,
                upload.state_json,
                upload.answer,
                upload.created_at,
                upload.updated_at,
                owner
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Like [`Storage::save_transfer_upload`], but returns only once this and
    /// everything stored before lasts through a power failure.
    pub fn save_transfer_upload_lasting(&mut self, upload: &UploadRow) -> Result<(), StorageError> {
        self.lasting(|storage| storage.save_transfer_upload(upload))
    }

    /// Does `work`. What it commits, and everything stored before, lasts
    /// through a power failure once this returns. Not inside a transaction;
    /// `work` may use one.
    pub fn lasting<T, E: From<StorageError>>(
        &mut self,
        work: impl FnOnce(&mut Storage) -> Result<T, E>,
    ) -> Result<T, E> {
        // A commit then syncs the whole write-ahead log, see `Storage::open`.
        self.conn
            .pragma_update(None, "synchronous", "FULL")
            .map_err(StorageError::from)?;
        let done = work(self);
        // Otherwise the next commits only take longer.
        let _ = self.conn.pragma_update(None, "synchronous", "NORMAL");
        done
    }

    /// The upload with this id, whoever owns it.
    pub fn transfer_upload(&self, id: Uuid) -> Result<Option<UploadRow>, StorageError> {
        let raw = self
            .conn
            .query_row(
                &format!("SELECT {UPLOAD_COLUMNS} FROM transfer_uploads WHERE id = ?1"),
                [id],
                read_upload,
            )
            .optional()?;
        raw.map(upload_of).transpose()
    }

    /// All uploads, the oldest first.
    pub fn list_transfer_uploads(&self) -> Result<Vec<UploadRow>, StorageError> {
        self.uploads_where(&self.scope.owns("owner"))
    }

    /// The uploads of every owner, whatever the scope, the oldest first. For
    /// housekeeping only, such as deleting files no upload needs or
    /// continuing imports: never for what is shown.
    pub fn transfer_uploads_of_all_owners(&self) -> Result<Vec<UploadRow>, StorageError> {
        self.uploads_where("1")
    }

    fn uploads_where(&self, condition: &str) -> Result<Vec<UploadRow>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {UPLOAD_COLUMNS} FROM transfer_uploads WHERE {condition}
             ORDER BY created_at, id"
        ))?;
        let rows = stmt.query_map([], read_upload)?;
        rows.map(|raw| upload_of(raw?)).collect()
    }

    pub fn delete_transfer_upload(&mut self, id: Uuid) -> Result<(), StorageError> {
        self.conn.execute(
            &format!(
                "DELETE FROM transfer_uploads WHERE id = ?1 AND {}",
                self.scope.owns("owner")
            ),
            [id],
        )?;
        Ok(())
    }

    // --- changes of a track Base's user declined ---------------------------

    /// Remembers the marks of the tour whose changed track was declined.
    pub fn save_transfer_declined(
        &mut self,
        tour_id: Uuid,
        marks_json: &str,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO transfer_declined (tour_id, marks_json) VALUES (?1, ?2)",
            params![tour_id, marks_json],
        )?;
        Ok(())
    }

    pub fn transfer_declined(&self, tour_id: Uuid) -> Result<Option<String>, StorageError> {
        Ok(self
            .conn
            .query_row(
                "SELECT marks_json FROM transfer_declined WHERE tour_id = ?1",
                [tour_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn delete_transfer_declined(&mut self, tour_id: Uuid) -> Result<(), StorageError> {
        self.conn.execute(
            "DELETE FROM transfer_declined WHERE tour_id = ?1",
            [tour_id],
        )?;
        Ok(())
    }

    // --- the Base this Trail is paired with --------------------------------

    /// Stores the paired Base, replacing an earlier one.
    pub fn save_paired_base(&mut self, base: &PairedBaseRow) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO transfer_base (one, base_id, device_id, key, address, paired_at)
             VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![
                base.base_id,
                base.device_id,
                base.key.as_slice(),
                base.address,
                base.paired_at
            ],
        )?;
        Ok(())
    }

    pub fn paired_base(&self) -> Result<Option<PairedBaseRow>, StorageError> {
        let raw = self
            .conn
            .query_row(
                "SELECT base_id, device_id, key, address, paired_at FROM transfer_base",
                [],
                |row| {
                    Ok((
                        row.get::<_, Uuid>(0)?,
                        row.get::<_, Uuid>(1)?,
                        row.get::<_, Vec<u8>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()?;
        raw.map(|(base_id, device_id, key, address, paired_at)| {
            Ok(PairedBaseRow {
                base_id,
                device_id,
                key: key_of(key, "key")?,
                address,
                paired_at,
            })
        })
        .transpose()
    }

    pub fn delete_paired_base(&mut self) -> Result<(), StorageError> {
        self.conn.execute("DELETE FROM transfer_base", [])?;
        Ok(())
    }

    // --- what was sent to a Base --------------------------------------------

    /// Stores the status of a tour for a Base, replacing the earlier one.
    pub fn save_transfer_sent(&mut self, sent: &SentRow) -> Result<(), StorageError> {
        self.conn.execute(
            &format!(
                "INSERT OR REPLACE INTO transfer_sent ({SENT_COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
            ),
            params![
                sent.base_id,
                sent.tour_id,
                sent.status,
                db_count(sent.missing, "missing")?,
                sent.done_json,
                sent.pending_json,
                sent.upload_json,
                sent.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn transfer_sent(
        &self,
        base_id: Uuid,
        tour_id: Uuid,
    ) -> Result<Option<SentRow>, StorageError> {
        let raw = self
            .conn
            .query_row(
                &format!(
                    "SELECT {SENT_COLUMNS} FROM transfer_sent WHERE base_id = ?1 AND tour_id = ?2"
                ),
                [base_id, tour_id],
                read_sent,
            )
            .optional()?;
        raw.map(sent_of).transpose()
    }

    /// The status of every tour for one Base.
    pub fn list_transfer_sent(&self, base_id: Uuid) -> Result<Vec<SentRow>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {SENT_COLUMNS} FROM transfer_sent WHERE base_id = ?1 ORDER BY tour_id"
        ))?;
        let rows = stmt.query_map([base_id], read_sent)?;
        rows.map(|raw| sent_of(raw?)).collect()
    }

    /// Forgets a tour for every Base, e.g. when it is deleted.
    pub fn delete_transfer_sent_for(&mut self, tour_id: Uuid) -> Result<(), StorageError> {
        self.conn
            .execute("DELETE FROM transfer_sent WHERE tour_id = ?1", [tour_id])?;
        Ok(())
    }

    // --- marks of a tour ----------------------------------------------------

    /// The tour's activity and, in order, its sections as `(id, activity,
    /// reason, number of points)`. The points are counted, not loaded. A
    /// section's activity is its own, else the tour's, else
    /// [`Activity::Other`] (see `Track::segment_activity`); a reason that is
    /// not known reads as `start`, as when loading the track.
    pub fn track_marks(
        &self,
        id: Uuid,
    ) -> Result<(Option<Activity>, Vec<SectionCount>), StorageError> {
        let stored: String = self
            .conn
            .query_row(
                &format!(
                    "SELECT activity FROM tracks WHERE id = ?1 AND deleted_at IS NULL AND {}",
                    self.scope.owns("owner")
                ),
                [id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StorageError::NotFound(id))?;
        let activity = stored.parse::<Activity>().ok();
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.activity, s.reason,
                    (SELECT COUNT(*) FROM track_points p WHERE p.segment_id = s.id)
             FROM track_segments s WHERE s.track_id = ?1 ORDER BY s.seq",
        )?;
        let rows = stmt.query_map([id], |row| {
            Ok((
                row.get::<_, Uuid>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        let mut sections = Vec::new();
        for row in rows {
            let (segment, own, reason, points) = row?;
            sections.push((
                segment,
                own.and_then(|a| a.parse().ok())
                    .or(activity)
                    .unwrap_or(Activity::Other),
                reason.and_then(|r| r.parse().ok()).unwrap_or_default(),
                count_of(points, "points")?,
            ));
        }
        Ok((activity, sections))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lasting_save_stores_and_leaves_the_mode() {
        let mut storage = Storage::open_in_memory().unwrap();
        let upload = UploadRow {
            id: Uuid::from_u128(1),
            device_id: Uuid::from_u128(2),
            device_name: "T".into(),
            kind: "tour".into(),
            item_id: Uuid::from_u128(3),
            size: 4,
            sha256: [5; 32],
            received: 4,
            state_json: "{}".into(),
            answer: Some("recreate".into()),
            created_at: 6,
            updated_at: 7,
            owner: None,
        };
        storage.save_transfer_upload_lasting(&upload).unwrap();
        assert_eq!(storage.transfer_upload(upload.id).unwrap(), Some(upload));
        let mode = |storage: &Storage| {
            let mode = storage
                .conn
                .query_row("PRAGMA synchronous", [], |row| row.get::<_, i64>(0));
            mode.unwrap()
        };
        // NORMAL
        assert_eq!(mode(&storage), 1);
        // FULL, also within a transaction
        let within = storage.lasting(|storage| {
            let within = storage.transaction(|storage| Ok::<_, StorageError>(mode(storage)));
            within.map_err(|aborted| aborted.error)
        });
        assert_eq!(within.unwrap(), 2);
        let failed: Result<(), _> =
            storage.lasting(|_| Err(StorageError::Invalid("expected".into())));
        assert!(failed.is_err());
        assert_eq!(mode(&storage), 1);
    }
}
