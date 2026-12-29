//! What the user says of several faces at once, and taking that back.

use std::collections::HashSet;

use rusqlite::{Transaction, params};
use uuid::Uuid;

use super::faces::verdict_went;
use super::persons::{Name, decide, ignored, is_theirs, read_verdict};
use super::{Library, NewFace, Verdict, owner_key};
use crate::{LibraryError, Owner};

/// Who faces are.
#[derive(Clone, Copy)]
pub enum Whom<'a> {
    /// The person of this name, made if there is none.
    Named(&'a str),
    /// Those who do not matter.
    Ignored,
    Known(Uuid),
}

/// What the user says in one go, of faces they saw.
#[derive(Clone, Copy)]
pub struct Answer<'a> {
    pub whom: Whom<'a>,
    /// These are that person.
    pub faces: &'a [Uuid],
    /// These are not, unless they are among `faces`.
    pub others: &'a [Uuid],
    /// Somebody else `faces` are not.
    pub instead_of: Option<Uuid>,
}

/// What was said of the faces before an [`Answer`], or before a person was added.
pub struct Before {
    /// The person, if they were made then.
    made: Option<Uuid>,
    said: Vec<(Uuid, Vec<Verdict>)>,
}

/// Those of `faces` that the owner still has.
fn still_there(tx: &Transaction, owner: &[u8], faces: &[Uuid]) -> Result<Vec<Uuid>, LibraryError> {
    let mut there = Vec::with_capacity(faces.len());
    for face in faces {
        if is_theirs(tx, owner, "faces", *face)? {
            there.push(*face);
        }
    }
    Ok(there)
}

fn said_of(tx: &Transaction, face: Uuid) -> Result<Vec<Verdict>, LibraryError> {
    let mut stmt = tx.prepare_cached("SELECT person, is_them FROM verdicts WHERE face = ?1")?;
    let said = stmt.query_map([face], read_verdict)?;
    Ok(said.collect::<Result<_, _>>()?)
}

impl Library {
    /// Stores an answer: all of it, or nothing. Faces that are gone meanwhile are left
    /// out. `NotFound` if none of `faces` is left, then nobody is made; for a person
    /// that is known one of `others` is enough. Returns the person, and what
    /// [`Library::take_back`] needs.
    pub fn answer(&self, owner: Owner, answer: &Answer) -> Result<(Uuid, Before), LibraryError> {
        let name = match answer.whom {
            Whom::Named(name) => Some(Name::of(name)?),
            Whom::Ignored | Whom::Known(_) => None,
        };
        let owner = owner_key(owner);
        self.write_people(|tx, _| {
            let faces = still_there(tx, &owner, answer.faces)?;
            let chosen: HashSet<&Uuid> = answer.faces.iter().collect();
            let mut others = still_there(tx, &owner, answer.others)?;
            others.retain(|face| !chosen.contains(face));
            let is_no = matches!(answer.whom, Whom::Known(_)) && !others.is_empty();
            if faces.is_empty() && !is_no {
                return Err(LibraryError::NotFound);
            }
            let mut said = Vec::with_capacity(faces.len() + others.len());
            for face in faces.iter().chain(&others) {
                said.push((*face, said_of(tx, *face)?));
            }
            let (person, is_new) = match (&name, answer.whom) {
                (Some(name), _) => name.found_or_made(tx, &owner)?,
                // `decide` looks whether they are there.
                (None, Whom::Known(person)) => (person, false),
                (None, _) => ignored(tx, &owner)?,
            };
            let mut not_them = None;
            if let Some(other) = answer.instead_of.filter(|other| *other != person)
                && is_theirs(tx, &owner, "persons", other)?
            {
                not_them = Some(other);
            }
            for face in faces {
                decide(tx, &owner, face, Verdict::Is(person))?;
                if let Some(other) = not_them {
                    decide(tx, &owner, face, Verdict::IsNot(other))?;
                }
            }
            for face in others {
                decide(tx, &owner, face, Verdict::IsNot(person))?;
            }
            let made = is_new.then_some(person);
            Ok((person, Before { made, said }))
        })
    }

    /// Puts back what was said of the faces before, in place of all that is said of
    /// them now. What went since stays away; a person who was made then goes if nothing
    /// is said of them any more, and so does a face whose photo Base does not have.
    pub fn take_back(&self, owner: Owner, before: &Before) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write_people(|tx, gone| {
            for (face, said) in &before.said {
                if !is_theirs(tx, &owner, "faces", *face)? {
                    continue;
                }
                tx.prepare_cached("DELETE FROM verdicts WHERE face = ?1")?
                    .execute([face])?;
                for verdict in said {
                    if is_theirs(tx, &owner, "persons", verdict.person())? {
                        decide(tx, &owner, *face, *verdict)?;
                    }
                }
                verdict_went(tx, *face, gone)?;
            }
            tx.execute(
                "DELETE FROM persons WHERE id = ?1 AND owner = ?2
                     AND NOT EXISTS (SELECT 1 FROM verdicts WHERE person = ?1)",
                params![before.made, owner],
            )?;
            Ok(())
        })
    }

    /// Keeps faces the user chose on any photos, as [`Library::add_face`], and that
    /// they are the person of this name, made if there is none: all of them, or
    /// nothing. `NotFound` without any. Returns the person, and what
    /// [`Library::take_back`] needs.
    pub fn add_person(
        &self,
        owner: Owner,
        name: &str,
        faces: &[([u8; 32], NewFace)],
    ) -> Result<(Uuid, Before), LibraryError> {
        let name = Name::of(name)?;
        if faces.is_empty() {
            return Err(LibraryError::NotFound);
        }
        let pictures = self.make_pictures(faces.iter().map(|(_, face)| face))?;
        let owner = owner_key(owner);
        self.write_new_faces(|tx, _, new| {
            let (person, is_new) = name.found_or_made(tx, &owner)?;
            let mut said: Vec<(Uuid, Vec<Verdict>)> = Vec::with_capacity(faces.len());
            for ((photo, face), picture) in faces.iter().zip(&pictures) {
                let face = self.keep_face(tx, &owner, photo, face, picture, new)?;
                // Chosen twice, only the first time tells how it was before.
                if said.iter().all(|(known, _)| *known != face) {
                    said.push((face, said_of(tx, face)?));
                }
                decide(tx, &owner, face, Verdict::Is(person))?;
            }
            let made = is_new.then_some(person);
            Ok((person, Before { made, said }))
        })
    }
}
