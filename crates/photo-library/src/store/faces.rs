//! Faces with their prints and small pictures. They belong to a content of an
//! owner, whether folders have it, tours or both.

mod going;
mod same;

use std::cmp::Reverse;
use std::collections::HashSet;
use std::fmt;
use std::path::PathBuf;

use face_prints::Print;
use rusqlite::{Connection, Row, Transaction, params};
use uuid::Uuid;

use super::{Library, owner_key};
use crate::preview::Made;
use crate::{LibraryError, Owner};

use going::is_somewhere;
pub(super) use going::{
    Going, content_went, delete_face, forget_all, has_any, keep_time, verdict_went,
};
use same::Kept;
pub(super) use same::{kept_faces, same_faces};

/// A face as it was found.
#[derive(Clone)]
pub struct NewFace {
    /// Left, top, width and height: fractions 0..=1 of the upright photo.
    pub area: [f32; 4],
    /// In pixels of the photo that was searched.
    pub width_px: u32,
    pub score: f32,
    pub print: Print,
    /// The face with some margin, as a small JPEG.
    pub picture: Vec<u8>,
}

/// A face as it is kept.
#[derive(Clone)]
pub struct FaceRow {
    pub id: Uuid,
    /// The content it is on: SHA-256.
    pub photo: [u8; 32],
    /// As in [`NewFace`].
    pub area: [f32; 4],
    pub width_px: u32,
    pub score: f32,
    pub print: Print,
    /// When the photo was taken, in local time, if a folder has it or had it.
    /// The times of tours are not known here.
    pub taken_ms: Option<i64>,
}

/// A [`FaceRow`] without its print, which is large and slow to read.
#[derive(Clone, PartialEq)]
pub struct FacePlace {
    pub id: Uuid,
    pub photo: [u8; 32],
    pub area: [f32; 4],
    pub width_px: u32,
    pub taken_ms: Option<i64>,
}

/// Without photo, place and time, which are private.
impl fmt::Debug for FacePlace {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("FacePlace")
            .field("id", &self.id)
            .field("width_px", &self.width_px)
            .finish_non_exhaustive()
    }
}

/// Without print, picture and place, which are private.
impl fmt::Debug for NewFace {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("NewFace")
            .field("width_px", &self.width_px)
            .field("score", &self.score)
            .finish_non_exhaustive()
    }
}

/// Without prints, place and time, which are private.
impl fmt::Debug for FaceRow {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("FaceRow")
            .field("id", &self.id)
            .field("width_px", &self.width_px)
            .field("score", &self.score)
            .finish_non_exhaustive()
    }
}

fn is_on(conn: &Connection, owner: &[u8]) -> Result<bool, LibraryError> {
    let sql = "SELECT EXISTS (SELECT 1 FROM faces_on WHERE owner = ?1)";
    Ok(conn.query_row(sql, [owner], |row| row.get(0))?)
}

/// `None`: there is no whole print in it.
fn read_face(row: &Row<'_>) -> rusqlite::Result<Option<FaceRow>> {
    let Some(print) = Print::from_bytes(row.get_ref(8)?.as_blob()?) else {
        return Ok(None);
    };
    Ok(Some(FaceRow {
        id: row.get(0)?,
        photo: row.get(1)?,
        area: [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?],
        width_px: row.get(6)?,
        score: row.get(7)?,
        print,
        taken_ms: row.get(9)?,
    }))
}

/// Where faces are, for [`read_place`].
const PLACE: &str = "SELECT f.id, f.photo, f.x, f.y, f.w, f.h, f.width_px,
         coalesce(p.local_ms, f.taken_ms)
     FROM faces f LEFT JOIN photos p ON p.owner = f.owner AND p.print = f.photo";

fn read_place(row: &Row<'_>) -> rusqlite::Result<FacePlace> {
    Ok(FacePlace {
        id: row.get(0)?,
        photo: row.get(1)?,
        area: [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?],
        width_px: row.get(6)?,
        taken_ms: row.get(7)?,
    })
}

impl Library {
    /// Whether faces are searched for this owner; not until they turned it on.
    pub fn faces_on(&self, owner: Owner) -> Result<bool, LibraryError> {
        is_on(&self.conn(), &owner_key(owner))
    }

    /// Turned off, all that is kept stays; [`Library::forget_persons`] deletes it.
    pub fn set_faces_on(&self, owner: Owner, on: bool) -> Result<(), LibraryError> {
        let sql = match on {
            true => "INSERT OR IGNORE INTO faces_on (owner) VALUES (?1)",
            false => "DELETE FROM faces_on WHERE owner = ?1",
        };
        self.write_people(|tx, _| {
            tx.execute(sql, [owner_key(owner)])?;
            Ok(())
        })
    }

    /// Contents not yet searched with this version or a later one, that a folder has
    /// not only as missing or that are in a tour. First those only tours have: their
    /// time is not known here. Then the newest first, those without a time at the end.
    pub fn unsearched(&self, owner: Owner, version: u32) -> Result<Vec<[u8; 32]>, LibraryError> {
        let owner = owner_key(owner);
        let mut conn = self.conn();
        // All queries see the same state.
        let tx = conn.transaction()?;
        let mut stmt =
            tx.prepare("SELECT photo FROM face_reads WHERE owner = ?1 AND version >= ?2")?;
        let searched = stmt.query_map(params![owner, version], |row| row.get(0))?;
        let mut known: HashSet<[u8; 32]> = searched.collect::<Result<_, _>>()?;
        // The `+`: as in `Library::photos`.
        let mut stmt = tx.prepare(
            "SELECT print, local_ms, 0 FROM photos
             WHERE +owner = ?1 AND EXISTS
                 (SELECT 1 FROM files WHERE photo = photos.id AND missing = 0)
             UNION ALL
             SELECT t.print, p.local_ms, p.id IS NULL FROM tour_prints t
                 LEFT JOIN photos p ON p.owner = t.owner AND p.print = t.print
             WHERE t.owner = ?1",
        )?;
        let mut open = Vec::new();
        let mut rows = stmt.query([&owner])?;
        while let Some(row) = rows.next()? {
            let photo: [u8; 32] = row.get(0)?;
            if known.insert(photo) {
                let (taken_ms, only_in_tours): (Option<i64>, bool) = (row.get(1)?, row.get(2)?);
                open.push((!only_in_tours, Reverse(taken_ms), photo));
            }
        }
        open.sort_unstable();
        Ok(open.into_iter().map(|(.., photo)| photo).collect())
    }

    /// Stores the faces found on a content, and that it was searched; returns their
    /// ids in the same order. A face that is already known at this place keeps its id
    /// and what the user said of it. One that is not found any more goes, unless the
    /// user said something of it.
    ///
    /// Nothing is stored, and no id returned, if the search was turned off meanwhile
    /// or neither a folder nor a tour has the content (any more).
    pub fn put_faces(
        &self,
        owner: Owner,
        photo: &[u8; 32],
        version: u32,
        faces: &[NewFace],
    ) -> Result<Vec<Uuid>, LibraryError> {
        let pictures = self.make_pictures(faces)?;
        let owner = owner_key(owner);
        self.write_new_faces(|tx, gone, new| {
            if !is_on(tx, &owner)? || !is_somewhere(tx, &owner, photo)? {
                return Ok(Vec::new());
            }
            let old = kept_faces(tx, &owner, photo)?;
            let found: Vec<_> = faces.iter().zip(&pictures).collect();
            let ids = self.store(tx, &owner, photo, &old, &found, new)?;
            for old in old.iter().filter(|old| !ids.contains(&old.id)) {
                match old.is_decided {
                    true => self.face_pictures.give_up(old.id),
                    false => delete_face(tx, old.id, gone)?,
                }
            }
            tx.prepare_cached(
                "INSERT INTO face_reads (owner, photo, version) VALUES (?1, ?2, ?3)
                 ON CONFLICT (owner, photo) DO UPDATE SET version = excluded.version",
            )?
            .execute(params![owner, photo, version])?;
            Ok(ids)
        })
    }

    /// Keeps a face the user chose on any photo, also one of no folder and no tour.
    /// The content does not count as searched. If a face is already known at this
    /// place, it is that one. Fails with `FacesOff` if the search is off.
    ///
    /// Without a verdict it is forgotten at the next start unless its content is in a
    /// folder or a tour.
    pub fn add_face(
        &self,
        owner: Owner,
        photo: &[u8; 32],
        face: &NewFace,
    ) -> Result<Uuid, LibraryError> {
        let picture = self.face_pictures.make(&face.picture)?;
        let owner = owner_key(owner);
        self.write_new_faces(|tx, _, new| self.keep_face(tx, &owner, photo, face, &picture, new))
    }

    /// As [`Library::add_face`].
    pub(super) fn keep_face(
        &self,
        tx: &Transaction,
        owner: &[u8],
        photo: &[u8; 32],
        face: &NewFace,
        picture: &Option<Made>,
        new: &mut Vec<Uuid>,
    ) -> Result<Uuid, LibraryError> {
        if !is_on(tx, owner)? {
            return Err(LibraryError::FacesOff);
        }
        let old = kept_faces(tx, owner, photo)?;
        let ids = self.store(tx, owner, photo, &old, &[(face, picture)], new)?;
        ids.first().copied().ok_or(LibraryError::NotFound)
    }

    /// Before a lock is held: the disk may be slow.
    pub(super) fn make_pictures<'a>(
        &self,
        faces: impl IntoIterator<Item = &'a NewFace>,
    ) -> Result<Vec<Option<Made>>, LibraryError> {
        let faces = faces.into_iter();
        faces
            .map(|face| self.face_pictures.make(&face.picture))
            .collect()
    }

    /// Each of `faces` in place of the same one of `old`, or as one of `new`.
    fn store(
        &self,
        tx: &Transaction,
        owner: &[u8],
        photo: &[u8; 32],
        old: &[Kept],
        faces: &[(&NewFace, &Option<Made>)],
        new: &mut Vec<Uuid>,
    ) -> Result<Vec<Uuid>, LibraryError> {
        let areas: Vec<[f32; 4]> = faces.iter().map(|(face, _)| face.area).collect();
        let mut stmt = tx.prepare_cached(
            "INSERT INTO faces (id, owner, photo, x, y, w, h, width_px, score, print)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT (id) DO UPDATE SET x = excluded.x, y = excluded.y, w = excluded.w,
                 h = excluded.h, width_px = excluded.width_px, score = excluded.score,
                 print = excluded.print",
        )?;
        let mut ids = Vec::new();
        for ((face, picture), same) in faces.iter().zip(same_faces(old, &areas)) {
            let id = same.unwrap_or_else(|| {
                new.push(Uuid::now_v7());
                new[new.len() - 1]
            });
            let [x, y, w, h] = face.area;
            stmt.execute(params![
                id,
                owner,
                photo,
                x,
                y,
                w,
                h,
                face.width_px,
                face.score,
                face.print.to_bytes()
            ])?;
            match picture {
                Some(picture) => self.face_pictures.put(id, picture)?,
                None => self.face_pictures.give_up(id),
            }
            ids.push(id);
        }
        Ok(ids)
    }

    /// All faces that are kept, also those of photos that are gone. One whose print
    /// is damaged is left out.
    pub fn faces(&self, owner: Owner) -> Result<Vec<FaceRow>, LibraryError> {
        let conn = self.conn();
        // The `+`: as in `Library::photos`.
        let mut stmt = conn.prepare(
            "SELECT f.id, f.photo, f.x, f.y, f.w, f.h, f.width_px, f.score, f.print,
                 coalesce(p.local_ms, f.taken_ms)
             FROM faces f LEFT JOIN photos p ON p.owner = f.owner AND p.print = f.photo
             WHERE +f.owner = ?1",
        )?;
        let faces = stmt.query_map([owner_key(owner)], read_face)?;
        Ok(faces
            .filter_map(Result::transpose)
            .collect::<Result<_, _>>()?)
    }

    /// As [`Library::faces`], without the prints.
    pub fn face_places(&self, owner: Owner) -> Result<Vec<FacePlace>, LibraryError> {
        let conn = self.conn();
        // The `+`: as in `Library::photos`.
        let mut stmt = conn.prepare(&format!("{PLACE} WHERE +f.owner = ?1"))?;
        let faces = stmt.query_map([owner_key(owner)], read_place)?;
        Ok(faces.collect::<Result<_, _>>()?)
    }

    /// Those of [`Library::face_places`] on one content.
    pub fn faces_with(
        &self,
        owner: Owner,
        photo: &[u8; 32],
    ) -> Result<Vec<FacePlace>, LibraryError> {
        let conn = self.conn();
        let which = "f.owner = ?1 AND f.photo = ?2";
        let mut stmt = conn.prepare_cached(&format!("{PLACE} WHERE {which}"))?;
        let faces = stmt.query_map(params![owner_key(owner), photo], read_place)?;
        Ok(faces.collect::<Result<_, _>>()?)
    }

    /// Whether there are persons or faces of this owner, or the search is on.
    pub fn has_people(&self, owner: Owner) -> Result<bool, LibraryError> {
        let sql = "SELECT EXISTS (SELECT 1 FROM faces_on WHERE owner = ?1)
                       OR EXISTS (SELECT 1 FROM persons WHERE owner = ?1)
                       OR EXISTS (SELECT 1 FROM faces WHERE owner = ?1)";
        let conn = self.conn();
        Ok(conn.query_row(sql, [owner_key(owner)], |row| row.get(0))?)
    }

    /// The file with the small picture of a face; `None` if there is none.
    pub fn face_picture(&self, owner: Owner, face: Uuid) -> Result<Option<PathBuf>, LibraryError> {
        let known = {
            let conn = self.conn();
            let mut stmt =
                conn.prepare_cached("SELECT 1 FROM faces WHERE id = ?1 AND owner = ?2")?;
            stmt.exists(params![face, owner_key(owner)])?
        };
        Ok(known.then(|| self.face_pictures.find(face)).flatten())
    }

    /// Deletes all persons and faces of the owner, with what they said and the
    /// pictures, and turns the search off. What they were is overwritten.
    pub fn forget_persons(&self, owner: Owner) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write_people(|tx, gone| forget_all(tx, &owner, gone))?;
        self.cut_log();
        Ok(())
    }
}
