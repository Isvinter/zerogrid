//! What belongs to no account becomes that of the account that signs in.

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use rusqlite::{Transaction, params};
use uuid::Uuid;

use super::{Library, bytes, owner_key, path_of};
use crate::LibraryError;

/// Pairs of photos with the same content: `p` of no account, `u` of the account.
const SAME: &str = "photos p JOIN photos u ON u.print = p.print AND u.owner = ?1 AND p.owner = x''";

/// Makes the photos of no account those of the account, one per content. Where
/// both have a label, that of the account stays.
fn claim_photos(tx: &Transaction, owner: &[u8]) -> Result<(), LibraryError> {
    let steps = [
        format!(
            "INSERT OR IGNORE INTO labels
                 (photo, kind, people, words_json, sentence, model, version, made_at)
             SELECT u.id, l.kind, l.people, l.words_json, l.sentence, l.model, l.version, l.made_at
             FROM {SAME} JOIN labels l ON l.photo = p.id"
        ),
        // Only a day from a file name can differ between them.
        format!(
            "UPDATE photos SET local_ms = same.local_ms, day_only = same.day_only
             FROM (SELECT u.id, p.local_ms, p.day_only FROM {SAME}) AS same
             WHERE photos.id = same.id AND photos.local_ms IS NULL"
        ),
        format!(
            "UPDATE files SET photo = same.new
             FROM (SELECT p.id AS old, u.id AS new FROM {SAME}) AS same
             WHERE files.photo = same.old"
        ),
        format!("DELETE FROM photos WHERE id IN (SELECT p.id FROM {SAME})"),
        "UPDATE photos SET owner = ?1 WHERE owner = x''".into(),
    ];
    for sql in steps {
        tx.execute(&sql, [owner])?;
    }
    Ok(())
}

/// Makes a folder a part of the one it lies in, or that is the same. Where both
/// know the same content at a path, one that saw it there counts most, one that
/// missed it least. With other content the outer one is believed, and what the
/// inner one saw waits as replaced for the next reading.
fn fold(tx: &Transaction, inner: Uuid, outer: Uuid, below: &[u8]) -> Result<(), LibraryError> {
    let mut prefix = below.to_vec();
    if !prefix.is_empty() {
        prefix.push(b'/');
    }
    tx.execute(
        "UPDATE files SET missing = 2 WHERE folder = ?1 AND missing = 0 AND EXISTS
             (SELECT 1 FROM files o
              WHERE o.folder = ?2 AND o.path = CAST(?3 || files.path AS BLOB)
                  AND o.photo <> files.photo AND o.missing = 0)",
        params![inner, outer, prefix],
    )?;
    tx.execute(
        "INSERT INTO files (folder, path, size, mtime_ns, photo, missing)
         SELECT ?2, CAST(?3 || path AS BLOB), size, mtime_ns, photo, missing
         FROM files WHERE folder = ?1
         ON CONFLICT (folder, path, photo) DO UPDATE SET size = excluded.size,
             mtime_ns = excluded.mtime_ns, missing = excluded.missing
         WHERE excluded.missing = 0 AND files.missing <> 0
             OR excluded.missing = 2 AND files.missing = 1",
        params![inner, outer, prefix],
    )?;
    // What must not be tidied before the next reading stays so.
    tx.execute(
        "UPDATE folders SET state = iif(i.state = 'ready', folders.state, i.state),
             read_at = iif(i.read_at IS NULL, NULL, folders.read_at)
         FROM (SELECT state, read_at FROM folders WHERE id = ?1) AS i
         WHERE folders.id = ?2",
        [inner, outer],
    )?;
    tx.execute("DELETE FROM folders WHERE id = ?1", [inner])?;
    Ok(())
}

/// Whether a reading of the folder above would not look here.
fn is_hidden(below: &Path) -> bool {
    below.iter().any(|name| name.as_bytes().starts_with(b"."))
}

/// Folders of no account and of the account may lie in each other. Of two that
/// are the same, that of the account stays: those of no account come first.
/// A hidden one stays on its own.
fn fold_nested(tx: &Transaction, owner: &[u8]) -> Result<(), LibraryError> {
    let mut stmt = tx.prepare(
        "SELECT id, real_path FROM folders WHERE owner IN (x'', ?1) ORDER BY length(owner), id",
    )?;
    let rows = stmt.query_map([owner], |row| {
        Ok((row.get(0)?, path_of(&row.get::<_, Vec<u8>>(1)?)))
    })?;
    let mut folders: Vec<(Uuid, PathBuf)> = rows.collect::<Result<_, _>>()?;
    let mut at = 0;
    while let Some((inner, path)) = folders.get(at) {
        let others = folders.iter().filter(|(id, _)| id != inner);
        let around = others
            .filter_map(|(id, outer)| Some((*id, path.strip_prefix(outer).ok()?)))
            .find(|(_, below)| !is_hidden(below));
        match around {
            Some((outer, below)) => {
                fold(tx, *inner, outer, bytes(below))?;
                folders.remove(at);
            }
            None => at += 1,
        }
    }
    Ok(())
}

impl Library {
    /// Gives the account all that belongs to no account. Doing it again changes
    /// nothing. A folder that lies in one of the other side becomes a part of it,
    /// unless it is hidden there.
    pub fn claim(&self, user: Uuid) -> Result<(), LibraryError> {
        let owner = owner_key(Some(user));
        self.write(|tx| {
            claim_photos(tx, &owner)?;
            fold_nested(tx, &owner)?;
            for table in ["folders", "tour_prints"] {
                let sql = format!("UPDATE {table} SET owner = ?1 WHERE owner = x''");
                tx.execute(&sql, [&owner])?;
            }
            Ok(())
        })
    }
}
