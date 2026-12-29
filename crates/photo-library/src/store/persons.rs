//! The persons the user named, and what they said of faces.

use std::collections::HashMap;
use std::fmt;

use rusqlite::{OptionalExtension, Row, Transaction, params};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use super::{Library, count, faces, owner_key};
use crate::{LibraryError, Owner};

const MAX_NAME_CHARS: usize = 60;

#[derive(Clone, PartialEq, Eq)]
pub struct Person {
    pub id: Uuid,
    /// `None`: all those who do not matter.
    pub name: Option<String>,
}

/// Without the name, which is private.
impl fmt::Debug for Person {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Person")
            .field("id", &self.id)
            .field("has_name", &self.name.is_some())
            .finish()
    }
}

/// What the user said of a face: at most one `Is`, and any number of `IsNot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verdict {
    Is(Uuid),
    IsNot(Uuid),
}

impl Verdict {
    pub(super) fn person(self) -> Uuid {
        let (Verdict::Is(person) | Verdict::IsNot(person)) = self;
        person
    }
}

/// From the person and `is_them`.
pub(super) fn read_verdict(row: &Row<'_>) -> rusqlite::Result<Verdict> {
    let person = row.get("person")?;
    Ok(match row.get("is_them")? {
        true => Verdict::Is(person),
        false => Verdict::IsNot(person),
    })
}

/// A name as it is shown, and as it is compared.
pub(super) struct Name {
    shown: String,
    /// Never empty: that is the person without a name.
    folded: String,
}

/// Characters that turn the direction of the text around, also that after the name.
fn is_turning(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Characters nobody sees; two names must not differ only by them. Some are needed
/// all the same: they join signs, such as emoji.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}'
        | '\u{2060}'..='\u{2065}' | '\u{feff}')
}

impl Name {
    pub fn of(typed: &str) -> Result<Name, LibraryError> {
        let nfc: String = typed.chars().filter(|c| !is_turning(*c)).nfc().collect();
        let shown = nfc.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = shown.chars().filter(|c| !is_invisible(*c));
        let folded: String = lower.flat_map(char::to_lowercase).nfc().collect();
        // Leaving out what is invisible may leave a space at an end, or two together.
        let folded = folded.split_whitespace().collect::<Vec<_>>().join(" ");
        let is_good = !folded.is_empty()
            && shown.chars().count() <= MAX_NAME_CHARS
            && !shown.chars().any(char::is_control);
        is_good
            .then_some(Name { shown, folded })
            .ok_or(LibraryError::BadName)
    }

    /// The person of this name, and whether there was none and they were made.
    pub fn found_or_made(
        &self,
        tx: &Transaction,
        owner: &[u8],
    ) -> Result<(Uuid, bool), LibraryError> {
        found_or_made(tx, owner, &self.folded, Some(&self.shown))
    }
}

fn found(tx: &Transaction, owner: &[u8], folded: &str) -> Result<Option<Uuid>, LibraryError> {
    let sql = "SELECT id FROM persons WHERE owner = ?1 AND folded = ?2";
    let id = tx.query_row(sql, params![owner, folded], |row| row.get(0));
    Ok(id.optional()?)
}

/// The person that is compared as `folded`, made with this name if there is none,
/// and whether that was so.
fn found_or_made(
    tx: &Transaction,
    owner: &[u8],
    folded: &str,
    name: Option<&str>,
) -> Result<(Uuid, bool), LibraryError> {
    if let Some(id) = found(tx, owner, folded)? {
        return Ok((id, false));
    }
    let id = Uuid::now_v7();
    tx.execute(
        "INSERT INTO persons (id, owner, name, folded) VALUES (?1, ?2, ?3, ?4)",
        params![id, owner, name, folded],
    )?;
    Ok((id, true))
}

/// As [`Name::found_or_made`], for those who do not matter.
pub(super) fn ignored(tx: &Transaction, owner: &[u8]) -> Result<(Uuid, bool), LibraryError> {
    found_or_made(tx, owner, "", None)
}

/// Whether the owner has it. `table`: `persons` or `faces`.
pub(super) fn is_theirs(
    tx: &Transaction,
    owner: &[u8],
    table: &str,
    id: Uuid,
) -> Result<bool, LibraryError> {
    let sql = format!("SELECT 1 FROM {table} WHERE id = ?1 AND owner = ?2");
    Ok(tx.prepare_cached(&sql)?.exists(params![id, owner])?)
}

/// Fails with `NotFound` unless the owner has it.
fn check(tx: &Transaction, owner: &[u8], table: &str, id: Uuid) -> Result<(), LibraryError> {
    let is_theirs = is_theirs(tx, owner, table, id)?;
    is_theirs.then_some(()).ok_or(LibraryError::NotFound)
}

/// Makes `from` the same person as `into`. Where the user said that a face is one of
/// both but not the other, the `Is` stays.
pub(super) fn merge(tx: &Transaction, from: Uuid, into: Uuid) -> Result<(), LibraryError> {
    tx.execute(
        "DELETE FROM verdicts WHERE person = ?2 AND is_them = 0 AND face IN
             (SELECT face FROM verdicts WHERE person = ?1 AND is_them = 1)",
        [from, into],
    )?;
    // What `into` has already stays, and that of `from` goes with it.
    tx.execute(
        "UPDATE OR IGNORE verdicts SET person = ?2 WHERE person = ?1",
        [from, into],
    )?;
    tx.execute("DELETE FROM persons WHERE id = ?1", [from])?;
    Ok(())
}

pub(super) fn decide(
    tx: &Transaction,
    owner: &[u8],
    face: Uuid,
    verdict: Verdict,
) -> Result<(), LibraryError> {
    let (person, is_them) = match verdict {
        Verdict::Is(person) => (person, true),
        Verdict::IsNot(person) => (person, false),
    };
    check(tx, owner, "faces", face)?;
    check(tx, owner, "persons", person)?;
    if is_them {
        tx.prepare_cached("DELETE FROM verdicts WHERE face = ?1 AND is_them = 1")?
            .execute([face])?;
    }
    tx.prepare_cached(
        "INSERT INTO verdicts (face, person, is_them) VALUES (?1, ?2, ?3)
         ON CONFLICT (face, person) DO UPDATE SET is_them = excluded.is_them",
    )?
    .execute(params![face, person, is_them])?;
    Ok(())
}

impl Library {
    /// In the order they were made, the one without a name among them.
    pub fn persons(&self, owner: Owner) -> Result<Vec<Person>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, name FROM persons WHERE owner = ?1 ORDER BY id")?;
        let persons = stmt.query_map([owner_key(owner)], |row| {
            Ok(Person {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
        Ok(persons.collect::<Result<_, _>>()?)
    }

    /// How many have a name.
    pub fn person_count(&self, owner: Owner) -> Result<usize, LibraryError> {
        let sql = "SELECT count(*) FROM persons WHERE owner = ?1 AND name IS NOT NULL";
        let conn = self.conn();
        Ok(conn.query_row(sql, [owner_key(owner)], |row| count(row, 0))?)
    }

    /// The person of this name, made if there is none. Upper and lower case and
    /// spaces make no difference. `BadName` unless it has 1 to 60 characters.
    pub fn person_named(&self, owner: Owner, name: &str) -> Result<Uuid, LibraryError> {
        let name = Name::of(name)?;
        let owner = owner_key(owner);
        self.write_people(|tx, _| Ok(name.found_or_made(tx, &owner)?.0))
    }

    /// The person that all are who do not matter, made if there is none.
    pub fn person_ignored(&self, owner: Owner) -> Result<Uuid, LibraryError> {
        let owner = owner_key(owner);
        self.write_people(|tx, _| Ok(ignored(tx, &owner)?.0))
    }

    /// Gives a person this name as it is typed. If another one has it, both become
    /// that one, whose id is returned. The person without a name gets none.
    pub fn rename_person(
        &self,
        owner: Owner,
        person: Uuid,
        name: &str,
    ) -> Result<Uuid, LibraryError> {
        let name = Name::of(name)?;
        let owner = owner_key(owner);
        self.write_people(|tx, _| {
            check(tx, &owner, "persons", person)?;
            if found(tx, &owner, "")? == Some(person) {
                return Err(LibraryError::NotFound);
            }
            let other = found(tx, &owner, &name.folded)?.filter(|other| *other != person);
            if let Some(other) = other {
                merge(tx, person, other)?;
            }
            let named = other.unwrap_or(person);
            tx.execute(
                "UPDATE persons SET name = ?2, folded = ?3 WHERE id = ?1",
                params![named, name.shown, name.folded],
            )?;
            Ok(named)
        })
    }

    /// Forgets the person and what was said of them; faces and photos stay. Faces
    /// whose photo is gone go too, if nothing is said of them any more.
    pub fn remove_person(&self, owner: Owner, person: Uuid) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write_people(|tx, gone| {
            check(tx, &owner, "persons", person)?;
            let mut stmt = tx.prepare("SELECT face FROM verdicts WHERE person = ?1")?;
            let faces = stmt.query_map([person], |row| row.get(0))?;
            let faces: Vec<Uuid> = faces.collect::<Result<_, _>>()?;
            tx.execute("DELETE FROM persons WHERE id = ?1", [person])?;
            for face in faces {
                faces::verdict_went(tx, face, gone)?;
            }
            Ok(())
        })
    }

    /// What the user said, by face; an `Is` comes first.
    pub fn verdicts(&self, owner: Owner) -> Result<HashMap<Uuid, Vec<Verdict>>, LibraryError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT v.face, v.person, v.is_them
             FROM persons p JOIN verdicts v ON v.person = p.id
             WHERE p.owner = ?1 ORDER BY v.is_them DESC, v.person",
        )?;
        let mut verdicts: HashMap<Uuid, Vec<Verdict>> = HashMap::new();
        let mut rows = stmt.query([owner_key(owner)])?;
        while let Some(row) = rows.next()? {
            let said = verdicts.entry(row.get(0)?).or_default();
            said.push(read_verdict(row)?);
        }
        Ok(verdicts)
    }

    /// Stores what the user said of faces: all of it, or nothing if a face or a
    /// person is gone (`NotFound`). A new `Is` takes the place of an earlier one, and
    /// what is said of a face and a person that of before.
    pub fn decide(&self, owner: Owner, verdicts: &[(Uuid, Verdict)]) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write_people(|tx, _| {
            verdicts
                .iter()
                .try_for_each(|(face, verdict)| decide(tx, &owner, *face, *verdict))
        })
    }

    /// Takes back all that was said of a face. If its photo is gone, so is the face.
    pub fn undecide(&self, owner: Owner, face: Uuid) -> Result<(), LibraryError> {
        let owner = owner_key(owner);
        self.write_people(|tx, gone| {
            check(tx, &owner, "faces", face)?;
            tx.execute("DELETE FROM verdicts WHERE face = ?1", [face])?;
            faces::verdict_went(tx, face, gone)
        })
    }
}
