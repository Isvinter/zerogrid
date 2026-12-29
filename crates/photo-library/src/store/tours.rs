//! Contents that the photos of tours share with those of the folders. The tours
//! themselves are not known here, only the prints of their photos.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::Path;

use rusqlite::{OptionalExtension, Params, params};
use uuid::Uuid;

use super::faces::{Going, content_went};
use super::{Library, PHOTO, mtime_ns, owner_key, read_photo};
use crate::{Label, LibraryError, Owner, Taken, print_of};

/// A photo of the folders by its content, whether its files are there or not.
#[derive(Clone, PartialEq)]
pub struct Content {
    pub id: Uuid,
    pub print: [u8; 32],
    pub taken: Option<Taken>,
    pub label: Option<Label>,
}

/// The content of a tour photo, and the state of the file it was read from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TourPrint {
    pub(super) size: u64,
    pub(super) mtime_ns: i64,
    pub print: [u8; 32],
}

/// Without the print, which is private.
impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Content")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

/// Without the print, which is private.
impl fmt::Debug for TourPrint {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("TourPrint").finish_non_exhaustive()
    }
}
fn state_of(file: &Path) -> Option<(u64, i64)> {
    let meta = fs::metadata(file).ok().filter(fs::Metadata::is_file)?;
    Some((meta.len(), mtime_ns(&meta)?))
}

impl TourPrint {
    /// Reads the whole file, which takes a while. `None` if that fails, or it
    /// changed meanwhile.
    pub fn read(file: &Path) -> Option<TourPrint> {
        let (size, mtime_ns) = state_of(file)?;
        let read = TourPrint {
            size,
            mtime_ns,
            print: print_of(file).ok()?,
        };
        read.is_of(file).then_some(read)
    }

    /// Whether the file is as it was read.
    pub fn is_of(&self, file: &Path) -> bool {
        state_of(file) == Some((self.size, self.mtime_ns))
    }
}

impl Library {
    /// The photos of tours whose content is known.
    pub fn tour_prints(&self, owner: Owner) -> Result<HashMap<Uuid, TourPrint>, LibraryError> {
        let conn = self.conn();
        let mut stmt =
            conn.prepare("SELECT media, size, mtime_ns, print FROM tour_prints WHERE owner = ?1")?;
        let rows = stmt.query_map([owner_key(owner)], |row| {
            let size: i64 = row.get(1)?;
            let print = TourPrint {
                size: size as u64,
                mtime_ns: row.get(2)?,
                print: row.get(3)?,
            };
            Ok((row.get(0)?, print))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The content of one photo of a tour, as it was last read.
    pub fn tour_print(&self, owner: Owner, media: Uuid) -> Result<Option<TourPrint>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(
            "SELECT size, mtime_ns, print FROM tour_prints WHERE media = ?1 AND owner = ?2",
        )?;
        let print = stmt.query_row(params![media, owner_key(owner)], |row| {
            let size: i64 = row.get(0)?;
            Ok(TourPrint {
                size: size as u64,
                mtime_ns: row.get(1)?,
                print: row.get(2)?,
            })
        });
        Ok(print.optional()?)
    }

    /// If the photo had another content before, that counts as gone, but not as
    /// deleted: faces on it that the user said something of stay.
    pub fn put_tour_print(
        &self,
        owner: Owner,
        media: Uuid,
        print: &TourPrint,
    ) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write_faces(|tx, faces| {
            let sql = "SELECT owner, print FROM tour_prints WHERE media = ?1";
            let before = tx.query_row(sql, [media], |row| Ok((row.get(0)?, row.get(1)?)));
            let before: Option<(Vec<u8>, [u8; 32])> = before.optional()?;
            tx.execute(
                "INSERT OR REPLACE INTO tour_prints (media, owner, size, mtime_ns, print)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![media, owner, print.size as i64, print.mtime_ns, print.print],
            )?;
            match before {
                Some((owner, before)) => content_went(tx, &owner, &before, Going::Undecided, faces),
                None => Ok(()),
            }
        })
    }

    /// Forgets the prints of these photos of the owner's tours, which the user deleted.
    /// All faces go with a content that is in no folder and no tour now, for good also
    /// those the user said something of: never to be called for photos that are only
    /// not to be found.
    pub fn forget_tour_prints(
        &self,
        owner: Owner,
        deleted: &HashSet<Uuid>,
    ) -> Result<(), LibraryError> {
        let mut known = self.tour_prints(owner)?;
        known.retain(|media, _| deleted.contains(media));
        if known.is_empty() {
            return Ok(());
        }
        let owner = owner_key(owner);
        self.write_faces(|tx, faces| {
            let mut stmt = tx.prepare(
                "DELETE FROM tour_prints WHERE media = ?1 AND owner = ?2 RETURNING print",
            )?;
            let mut contents = HashSet::new();
            for media in known.keys() {
                let print = stmt.query_row(params![media, owner], |row| row.get(0));
                let print: Option<[u8; 32]> = print.optional()?;
                contents.extend(print);
            }
            for content in contents {
                content_went(tx, &owner, &content, Going::All, faces)?;
            }
            Ok(())
        })
    }

    /// The photos of tours known to have this content.
    pub fn tours_with(&self, owner: Owner, print: &[u8; 32]) -> Result<Vec<Uuid>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(
            "SELECT media FROM tour_prints WHERE print = ?1 AND owner = ?2 ORDER BY media",
        )?;
        let rows = stmt.query_map(params![print, owner_key(owner)], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A photo of the folders; `None` if it is gone.
    pub fn content(&self, owner: Owner, photo: Uuid) -> Result<Option<Content>, LibraryError> {
        self.one_content(
            "p.id = ?1 AND p.owner = ?2",
            params![photo, owner_key(owner)],
        )
    }

    /// The photo of the folders with this content.
    pub fn content_with(
        &self,
        owner: Owner,
        print: &[u8; 32],
    ) -> Result<Option<Content>, LibraryError> {
        self.one_content(
            "p.print = ?1 AND p.owner = ?2",
            params![print, owner_key(owner)],
        )
    }

    /// The photo of the folders with the content of this photo of a tour, as far as
    /// that is known.
    pub fn twin_of(&self, owner: Owner, media: Uuid) -> Result<Option<Content>, LibraryError> {
        self.one_content(
            "p.print = (SELECT print FROM tour_prints WHERE media = ?1 AND owner = ?2)
             AND p.owner = ?2",
            params![media, owner_key(owner)],
        )
    }

    fn one_content(
        &self,
        which: &str,
        params: impl Params,
    ) -> Result<Option<Content>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(&format!("{PHOTO} WHERE {which}"))?;
        let photo = stmt.query_row(params, read_photo).optional()?;
        Ok(photo.map(|photo| Content {
            id: photo.id,
            print: photo.print,
            taken: photo.taken,
            label: photo.label,
        }))
    }
}
