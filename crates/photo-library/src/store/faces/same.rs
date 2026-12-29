//! Which face is which when a photo is searched again.

use std::collections::HashSet;

use rusqlite::{Transaction, params};
use uuid::Uuid;

use super::going::UNDECIDED;
use crate::LibraryError;

/// Where areas share this part of what both cover they are of the same face.
const SAME: f64 = 0.7;

/// A face that is already kept for a content.
pub(in crate::store) struct Kept {
    pub id: Uuid,
    pub area: [f32; 4],
    /// Whether the user said something of it.
    pub is_decided: bool,
}

/// The part of what both areas cover that is in both.
fn overlap(a: &[f32; 4], b: &[f32; 4]) -> f64 {
    let [[ax, ay, aw, ah], [bx, by, bw, bh]] = [a, b].map(|area| area.map(f64::from));
    let wide = (ax + aw).min(bx + bw) - ax.max(bx);
    let high = (ay + ah).min(by + bh) - ay.max(by);
    let both = wide.max(0.0) * high.max(0.0);
    let all = aw * ah + bw * bh - both;
    if all > 0.0 { both / all } else { 0.0 }
}

/// For each of `new` the one of `old` that is the same face. Those the user said
/// something of choose first, then those that fit best.
pub(in crate::store) fn same_faces(old: &[Kept], new: &[[f32; 4]]) -> Vec<Option<Uuid>> {
    let mut pairs: Vec<(&Kept, usize, f64)> = old
        .iter()
        .flat_map(|old| {
            let fit = move |(at, area)| (old, at, overlap(&old.area, area));
            new.iter().enumerate().map(fit)
        })
        .filter(|(.., overlap)| *overlap >= SAME)
        .collect();
    pairs.sort_by(|a, b| (b.0.is_decided.cmp(&a.0.is_decided)).then(b.2.total_cmp(&a.2)));
    let mut same = vec![None; new.len()];
    let mut taken = HashSet::new();
    for (old, at, _) in pairs {
        if same[at].is_none() && taken.insert(old.id) {
            same[at] = Some(old.id);
        }
    }
    same
}

/// The faces kept for a content, in the order they were stored.
pub(in crate::store) fn kept_faces(
    tx: &Transaction,
    owner: &[u8],
    photo: &[u8; 32],
) -> Result<Vec<Kept>, LibraryError> {
    let mut stmt = tx.prepare_cached(&format!(
        "SELECT id, x, y, w, h, NOT {UNDECIDED} FROM faces
         WHERE owner = ?1 AND photo = ?2 ORDER BY rowid"
    ))?;
    let rows = stmt.query_map(params![owner, photo], |row| {
        Ok(Kept {
            id: row.get(0)?,
            area: [row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?],
            is_decided: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
