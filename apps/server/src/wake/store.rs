//! What the server keeps for waking: the devices that want it and the random
//! numbers that stand for messages. Each call holds the database only for
//! its own statements, never while Apple is asked.

use std::sync::Arc;

use core_sync::content::{Attachment, MessageData};
use core_sync::items::KIND_MESSAGE;
use core_sync::wire::{WAKE_TEXT_MAX, WakePreview};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use super::apns::Target;
use crate::db::{Db, DbError};

/// How long a wake-up can be exchanged for its preview.
pub(crate) const WAKE_VALID_MS: i64 = 7 * 24 * 3600 * 1000;

/// What became of a registration.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Registered {
    Done,
    /// Another device registered the same preview key.
    KeyTaken,
}

/// What a device registered to be woken for, each with a token of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Messages,
    Calls,
}

impl Purpose {
    fn table(self) -> &'static str {
        match self {
            Purpose::Messages => "push_devices",
            Purpose::Calls => "voip_devices",
        }
    }
}

/// The devices of `user` registered for `purpose`; none if the account is
/// disabled.
fn targets(
    conn: &Connection,
    user: Uuid,
    purpose: Purpose,
) -> rusqlite::Result<Vec<(Uuid, Target)>> {
    conn.prepare(&format!(
        "SELECT registered.device_id, registered.apns_token, registered.sandbox
         FROM {} AS registered
         JOIN devices ON devices.id = registered.device_id
         JOIN users ON users.id = devices.user_id
         WHERE devices.user_id = ?1 AND users.disabled = 0",
        purpose.table()
    ))?
    .query_map([user], |r| {
        Ok((
            r.get(0)?,
            Target {
                token: r.get(1)?,
                sandbox: r.get(2)?,
            },
        ))
    })?
    .collect()
}

pub(crate) struct WakeStore {
    db: Arc<Db>,
}

impl WakeStore {
    pub(crate) fn new(db: Arc<Db>) -> WakeStore {
        WakeStore { db }
    }

    /// Whether `device` is one of Trail, the only app that is woken.
    pub(crate) fn is_trail(&self, device: Uuid) -> Result<bool, DbError> {
        let app: Option<String> = self
            .db
            .lock()
            .query_row("SELECT app FROM devices WHERE id = ?1", [device], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(app.as_deref() == Some("trail"))
    }

    /// Registers `device` for messages with Apple's `token` (lower-case hex)
    /// and the hash of its preview key. Replaces the device's own registration and takes
    /// the token from any other device. The registration that gives up the
    /// token gives up its key too: the same phone signed in anew keeps both.
    pub(crate) fn register(
        &self,
        device: Uuid,
        target: &Target,
        preview_hash: &[u8; 32],
        now_ms: i64,
    ) -> Result<Registered, DbError> {
        let mut conn = self.db.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM push_devices WHERE device_id = ?1 OR apns_token = ?2",
            params![device, target.token],
        )?;
        let key_taken = tx
            .prepare("SELECT 1 FROM push_devices WHERE preview_hash = ?1")?
            .exists(params![preview_hash.as_slice()])?;
        if key_taken {
            // Undoes the deletion: a refusal changes nothing.
            tx.rollback()?;
            return Ok(Registered::KeyTaken);
        }
        tx.execute(
            "INSERT INTO push_devices (device_id, apns_token, sandbox, preview_hash, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                device,
                target.token,
                target.sandbox,
                preview_hash.as_slice(),
                now_ms
            ],
        )?;
        tx.commit()?;
        Ok(Registered::Done)
    }

    /// Registers `device` for calls with Apple's token for them (lower-case
    /// hex). Replaces the device's own registration and takes the token from
    /// any other device.
    pub(crate) fn register_for_calls(
        &self,
        device: Uuid,
        target: &Target,
        now_ms: i64,
    ) -> Result<(), DbError> {
        let mut conn = self.db.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM voip_devices WHERE device_id = ?1 OR apns_token = ?2",
            params![device, target.token],
        )?;
        tx.execute(
            "INSERT INTO voip_devices (device_id, apns_token, sandbox, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![device, target.token, target.sandbox, now_ms],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Forgets the registration of `device` for `purpose`, if it has one.
    pub(crate) fn unregister(&self, device: Uuid, purpose: Purpose) -> Result<(), DbError> {
        self.db.lock().execute(
            &format!("DELETE FROM {} WHERE device_id = ?1", purpose.table()),
            [device],
        )?;
        Ok(())
    }

    /// The devices of `user` to wake for a call; none if the account is
    /// disabled.
    pub(crate) fn call_targets(&self, user: Uuid) -> Result<Vec<(Uuid, Target)>, DbError> {
        Ok(targets(&self.db.lock(), user, Purpose::Calls)?)
    }

    /// Notes `wake` for the message `item` of `user` and returns the devices
    /// to wake; nothing is noted when there are none or the account is
    /// disabled.
    pub(crate) fn new_wake(
        &self,
        user: Uuid,
        item: Uuid,
        wake: &[u8; 16],
        now_ms: i64,
    ) -> Result<Vec<(Uuid, Target)>, DbError> {
        let mut conn = self.db.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let targets = targets(&tx, user, Purpose::Messages)?;
        if !targets.is_empty() {
            tx.execute(
                "INSERT INTO wakes (id, user_id, item_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![wake.as_slice(), user, item, now_ms],
            )?;
        }
        tx.commit()?;
        Ok(targets)
    }

    /// Whether `device` is still registered for `purpose` as `target` and
    /// its account is not disabled: the device may have been removed, signed
    /// out or registered anew since the wake-up was queued.
    pub(crate) fn still_registered(
        &self,
        device: Uuid,
        target: &Target,
        purpose: Purpose,
    ) -> Result<bool, DbError> {
        let found = self
            .db
            .lock()
            .prepare(&format!(
                "SELECT 1 FROM {} AS registered
                 JOIN devices ON devices.id = registered.device_id
                 JOIN users ON users.id = devices.user_id
                 WHERE registered.device_id = ?1 AND registered.apns_token = ?2
                     AND registered.sandbox = ?3 AND users.disabled = 0",
                purpose.table()
            ))?
            .exists(params![device, target.token, target.sandbox])?;
        Ok(found)
    }

    /// Forgets the registration of `device` for `purpose` if it is still
    /// that of `target`: one made anew meanwhile stays.
    pub(crate) fn forget(
        &self,
        device: Uuid,
        target: &Target,
        purpose: Purpose,
    ) -> Result<(), DbError> {
        self.db.lock().execute(
            &format!(
                "DELETE FROM {}
                 WHERE device_id = ?1 AND apns_token = ?2 AND sandbox = ?3",
                purpose.table()
            ),
            params![device, target.token, target.sandbox],
        )?;
        Ok(())
    }

    /// The preview of `wake` for the device with the key of `preview_hash`:
    /// only while its account is not disabled, the wake-up is younger than
    /// seven days and belongs to that account, and the account still has the
    /// message. `None` in every other case, whatever the reason.
    pub(crate) fn preview(
        &self,
        preview_hash: &[u8; 32],
        wake: &[u8; 16],
        now_ms: i64,
    ) -> Result<Option<WakePreview>, DbError> {
        let conn = self.db.lock();
        let found: Option<String> = conn
            .query_row(
                "SELECT items.data FROM push_devices
                 JOIN devices ON devices.id = push_devices.device_id
                 JOIN users ON users.id = devices.user_id
                 JOIN wakes ON wakes.user_id = devices.user_id
                 JOIN items ON items.user_id = wakes.user_id AND items.id = wakes.item_id
                 WHERE push_devices.preview_hash = ?1 AND users.disabled = 0
                     AND wakes.id = ?2 AND wakes.created_at > ?3
                     AND items.kind = ?4 AND items.deleted = 0",
                params![
                    preview_hash.as_slice(),
                    wake.as_slice(),
                    now_ms.saturating_sub(WAKE_VALID_MS),
                    KIND_MESSAGE
                ],
                |r| r.get(0),
            )
            .optional()?;
        let Some(message) = found.and_then(|data| serde_json::from_str::<MessageData>(&data).ok())
        else {
            return Ok(None);
        };
        let name: Option<String> = conn
            .query_row(
                "SELECT display FROM users WHERE id = ?1",
                [message.from],
                |r| r.get(0),
            )
            .optional()?;
        let Some(name) = name else {
            return Ok(None);
        };
        Ok(Some(WakePreview {
            from: message.from,
            name,
            chat: message.chat,
            text: message.text.chars().take(WAKE_TEXT_MAX).collect(),
            attachment: message.attachment.as_ref().map(attachment_word),
        }))
    }

    /// Deletes the wake-ups that can no longer be exchanged.
    pub(crate) fn cleanup(&self, now_ms: i64) -> Result<usize, DbError> {
        let removed = self.db.lock().execute(
            "DELETE FROM wakes WHERE created_at <= ?1",
            [now_ms.saturating_sub(WAKE_VALID_MS)],
        )?;
        Ok(removed)
    }
}

/// The kind of an attachment as the list of chats calls it: no name, no place.
fn attachment_word(attachment: &serde_json::Value) -> String {
    match serde_json::from_value::<Attachment>(attachment.clone()) {
        Ok(Attachment::Live { begins: false, .. }) => "live_end".into(),
        Ok(Attachment::Call { outcome, .. }) if outcome.missed() => "call_missed".into(),
        Ok(known) => known.kind().into(),
        Err(_) => "unknown".into(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use serde_json::json;

    use super::*;

    #[test]
    fn attachments_are_told_by_their_kind_only() {
        let share = Uuid::nil();
        let cases = [
            (
                json!({"type": "image", "width": 1, "height": 1, "ext": "jpg"}),
                "image",
            ),
            (
                json!({"type": "point", "lat": 1.0, "lon": 2.0, "name": "x", "address": null}),
                "point",
            ),
            (
                json!({"type": "live", "share": share, "begins": true, "until_ms": null}),
                "live",
            ),
            (
                json!({"type": "live", "share": share, "begins": false, "until_ms": null}),
                "live_end",
            ),
            (
                json!({"type": "call", "call": share, "outcome": "answered", "duration_s": 5}),
                "call",
            ),
            (
                json!({"type": "call", "call": share, "outcome": "busy", "duration_s": null}),
                "call_missed",
            ),
            (json!({"type": "hologram"}), "unknown"),
        ];
        for (attachment, word) in cases {
            assert_eq!(attachment_word(&attachment), word, "{attachment}");
        }
    }

    #[test]
    fn old_wakes_are_cleaned_up() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let user = Uuid::now_v7();
        db.lock()
            .execute(
                "INSERT INTO users (id, login, display, created_at) VALUES (?1, 'kim', 'Kim', 0)",
                [user],
            )
            .unwrap();
        let store = WakeStore::new(db.clone());
        let now = 100 * WAKE_VALID_MS;
        for (id, age) in [(1u8, WAKE_VALID_MS + 1), (2, WAKE_VALID_MS - 1)] {
            db.lock()
                .execute(
                    "INSERT INTO wakes (id, user_id, item_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![[id; 16].as_slice(), user, Uuid::nil(), now - age],
                )
                .unwrap();
        }

        assert_eq!(store.cleanup(now).unwrap(), 1);
        let left: Vec<u8> = db
            .lock()
            .query_row("SELECT id FROM wakes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, vec![2u8; 16]);
    }
}
