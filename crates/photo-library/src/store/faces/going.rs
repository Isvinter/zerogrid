//! Faces that go: with their photo, with what was said of them, or all.

use std::collections::HashSet;

use rusqlite::{Transaction, params};
use uuid::Uuid;

use super::Library;
use crate::LibraryError;

/// SQL condition for faces the user said nothing of.
pub(super) const UNDECIDED: &str = "NOT EXISTS (SELECT 1 FROM verdicts WHERE face = faces.id)";

/// SQL condition for faces whose content is in no folder, not even as missing, and
/// in no tour of the owner.
const NOWHERE: &str = "NOT EXISTS
         (SELECT 1 FROM photos WHERE owner = faces.owner AND print = faces.photo)
     AND NOT EXISTS
         (SELECT 1 FROM tour_prints WHERE print = faces.photo AND owner = faces.owner)";

/// Which faces go with a content.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::store) enum Going {
    /// Those the user said nothing of.
    Undecided,
    All,
}

/// Whether anything is kept of faces of this owner, or was looked for.
pub(in crate::store) fn has_any(tx: &Transaction, owner: &[u8]) -> Result<bool, LibraryError> {
    let sql = "SELECT EXISTS (SELECT 1 FROM faces WHERE owner = ?1)
                   OR EXISTS (SELECT 1 FROM face_reads WHERE owner = ?1)";
    Ok(tx.query_row(sql, [owner], |row| row.get(0))?)
}

/// Notes when a photo was taken in its faces, as its row in `photos` goes.
pub(in crate::store) fn keep_time(
    tx: &Transaction,
    owner: &[u8],
    photo: &[u8; 32],
    taken_ms: Option<i64>,
) -> Result<(), LibraryError> {
    let mut stmt = tx.prepare_cached(
        "UPDATE faces SET taken_ms = coalesce(?3, taken_ms) WHERE owner = ?1 AND photo = ?2",
    )?;
    stmt.execute(params![owner, photo, taken_ms])?;
    Ok(())
}

/// To be called when a folder or a tour lost a content: if nothing of the owner has
/// it any more its faces go, and it counts as not searched.
pub(in crate::store) fn content_went(
    tx: &Transaction,
    owner: &[u8],
    photo: &[u8; 32],
    which: Going,
    gone: &mut Vec<Uuid>,
) -> Result<(), LibraryError> {
    if is_somewhere(tx, owner, photo)? {
        return Ok(());
    }
    let mut read = tx.prepare_cached("DELETE FROM face_reads WHERE owner = ?1 AND photo = ?2")?;
    read.execute(params![owner, photo])?;
    let mut faces = tx.prepare_cached(&format!(
        "DELETE FROM faces WHERE owner = ?1 AND photo = ?2 AND (?3 OR {UNDECIDED}) RETURNING id"
    ))?;
    let ids = faces.query_map(params![owner, photo, which == Going::All], |row| row.get(0))?;
    for id in ids {
        gone.push(id?);
    }
    Ok(())
}

/// Forgets a face the user says nothing of any more, if its content is gone.
pub(in crate::store) fn verdict_went(
    tx: &Transaction,
    face: Uuid,
    gone: &mut Vec<Uuid>,
) -> Result<(), LibraryError> {
    let sql = format!("DELETE FROM faces WHERE id = ?1 AND {UNDECIDED} AND {NOWHERE}");
    if tx.prepare_cached(&sql)?.execute([face])? > 0 {
        gone.push(face);
    }
    Ok(())
}

pub(in crate::store) fn delete_face(
    tx: &Transaction,
    face: Uuid,
    gone: &mut Vec<Uuid>,
) -> Result<(), LibraryError> {
    let mut stmt = tx.prepare_cached("DELETE FROM faces WHERE id = ?1")?;
    stmt.execute([face])?;
    gone.push(face);
    Ok(())
}

/// Everything of faces and persons, and the search is off.
pub(in crate::store) fn forget_all(
    tx: &Transaction,
    owner: &[u8],
    gone: &mut Vec<Uuid>,
) -> Result<(), LibraryError> {
    // The persons first, so that no verdict is looked for with each face.
    for table in ["persons", "face_reads", "faces_on"] {
        tx.execute(&format!("DELETE FROM {table} WHERE owner = ?1"), [owner])?;
    }
    let mut stmt = tx.prepare("DELETE FROM faces WHERE owner = ?1 RETURNING id")?;
    for id in stmt.query_map([owner], |row| row.get(0))? {
        gone.push(id?);
    }
    Ok(())
}

/// Whether a folder, though maybe only as missing, or a tour of the owner has it.
pub(super) fn is_somewhere(
    tx: &Transaction,
    owner: &[u8],
    photo: &[u8; 32],
) -> Result<bool, LibraryError> {
    let mut stmt = tx.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM photos WHERE owner = ?1 AND print = ?2)
             OR EXISTS (SELECT 1 FROM tour_prints WHERE print = ?2 AND owner = ?1)",
    )?;
    Ok(stmt.query_row(params![owner, photo], |row| row.get(0))?)
}

impl Library {
    /// Puts right what an end in the middle or a backup of only the database left.
    /// Faces that were chosen without a verdict on them go, and pictures without a face.
    /// Where a face lost its picture its content counts as not searched: the search
    /// makes the picture again, or gives it up.
    pub(in crate::store) fn sweep_faces(&self) -> Result<(), LibraryError> {
        // The inner part needs only an index and finds next to nothing.
        let sql = format!(
            "DELETE FROM faces WHERE rowid IN (SELECT rowid FROM faces WHERE {NOWHERE})
                 AND {UNDECIDED} RETURNING id"
        );
        self.write_faces(|tx, gone| {
            for id in tx.prepare(&sql)?.query_map([], |row| row.get(0))? {
                gone.push(id?);
            }
            Ok(())
        })?;
        // Without a list nothing is known to be lost.
        let Ok(pictures) = self.face_pictures.faces() else {
            return Ok(());
        };
        let faces: HashSet<Uuid> = {
            let conn = self.conn();
            let mut stmt = conn.prepare("SELECT id FROM faces")?;
            let faces = stmt.query_map([], |row| row.get(0))?;
            faces.collect::<Result<_, _>>()?
        };
        for left in pictures.difference(&faces) {
            self.face_pictures.remove(*left);
        }
        self.write(|tx| {
            let mut again = tx.prepare(
                "DELETE FROM face_reads WHERE (owner, photo) =
                     (SELECT owner, photo FROM faces WHERE id = ?1)",
            )?;
            for lost in faces.difference(&pictures) {
                again.execute([lost])?;
            }
            Ok(())
        })
    }
}
