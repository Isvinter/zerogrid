//! Copies the photos a calendar or a review is chosen from, each once.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use uuid::Uuid;

use super::doubles::{Looks, doubles, leave_out};
use super::{Known, Offer};
use crate::picture::copy_all;
use crate::source::Photo;
use crate::work::{Done, Halt, Run};

/// What a calendar or a review is chosen from.
pub(crate) struct Copied<L> {
    /// As the caller made them, of the photos there are.
    pub lists: L,
    /// All photos of the lists.
    pub known: Vec<Known>,
    /// How many of all photos cannot be had.
    pub missing: usize,
}

/// Has the photos worth a closer look listed and copies them. Some may be gone or
/// broken, or show what another one shows; then `list` is asked again, last with
/// those it can be had of, so that no page stays empty if there are photos for it.
/// The error inside: these copies are not as they were made.
pub(crate) fn copy_listed<L: AsRef<[Vec<Uuid>]>>(
    offers: &[Offer],
    mut list: impl FnMut(&[Offer]) -> L,
    copies: &Path,
    done: &mut Done,
    run: &Run,
) -> Result<Result<Copied<L>, Vec<Uuid>>, Halt> {
    let mut left = offers.to_vec();
    let mut looks = Looks::new(copies, run);
    // Not what `done` says: a run that goes on must take the same way.
    let mut tried: HashSet<Uuid> = HashSet::new();
    let mut missing = 0;
    loop {
        let lists = list(&left);
        let ids: HashSet<Uuid> = lists.as_ref().iter().flatten().copied().collect();
        let listed = left.iter().filter(|offer| ids.contains(&offer.id));
        // In the order of their ids, each once.
        let listed: BTreeMap<Uuid, &Offer> = listed.map(|offer| (offer.id, offer)).collect();
        let before = tried.len();
        let new = lists
            .as_ref()
            .iter()
            .flatten()
            .filter(|id| tried.insert(**id));
        let new = new.filter_map(|id| listed.get(id).copied());
        let photos: Vec<Photo> = new.map(photo_of).collect();
        // The user sees one row of photos, however often the lists are made.
        let progress = |stage, n, all| (run.progress)(stage, before + n, before + all);
        let counting = Run {
            progress: &progress,
            ..*run
        };
        copy_all(&photos, copies, done, &counting)?;
        let all_there = photos.iter().all(|p| done.measured.contains_key(&p.id));
        let known = listed.into_values().filter_map(|offer| {
            Some(Known {
                offer: offer.clone(),
                measured: *done.measured.get(&offer.id)?,
                mark: None,
                refused: false,
            })
        });
        let known: Vec<Known> = known.collect();
        let pairs = doubles(&known, &mut looks)?;
        let damaged = looks.damaged();
        if !damaged.is_empty() {
            return Ok(Err(damaged));
        }
        if all_there && pairs.is_empty() {
            return Ok(Ok(Copied {
                lists,
                known,
                missing,
            }));
        }
        leave_out(&pairs, &mut left);
        if all_there {
            continue;
        }
        let before = left.len();
        // Perhaps a whole folder is not connected any more. That is found out
        // here at once, not by trying to copy all it had.
        left.retain(|offer| {
            let can_be_tried = || !tried.contains(&offer.id) && offer.file.is_file();
            done.measured.contains_key(&offer.id) || can_be_tried()
        });
        missing += before - left.len();
    }
}

pub(super) fn photo_of(offer: &Offer) -> Photo {
    Photo {
        id: offer.id,
        file: offer.file.clone(),
        tour: None,
        taken: Some(offer.taken),
        place: None,
    }
}

/// Has these copies made once more. If one was `made_again` already, its photo counts
/// as one that cannot be read, so this comes to an end.
pub(crate) fn forget_damaged(damaged: Vec<Uuid>, made_again: &mut HashSet<Uuid>, done: &mut Done) {
    for id in damaged {
        done.measured.remove(&id);
        // The model may have seen what is left of the photo.
        done.marks.remove(&id);
        if !made_again.insert(id) {
            let told = "its copy cannot be read".to_owned();
            done.unreadable.insert(id, told);
        }
    }
}
