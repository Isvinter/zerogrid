//! Which photos a model is asked about: it takes seconds for each.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

use uuid::Uuid;

use super::{Known, Wanted};
use crate::calendar::plan::{is_copy_of, is_view};
use crate::calendar::shortlist::Class;
use crate::select::{score, sharpness};

/// The most photos a model judges for a calendar.
const JUDGED: usize = 150;
/// So many views of each month come along. They stand behind the people in its
/// list; without a mark none could ever win a sheet.
const VIEWS: usize = 2;

/// The photos to be judged. The months take turns, so that each gets its share,
/// also if the model goes in between: first with their views, then with those
/// that show persons, always the best measured.
pub(super) fn to_judge(known: &[Known], lists: &[Vec<Uuid>; 12], wanted: &Wanted) -> Vec<Uuid> {
    let by_id: BTreeMap<Uuid, &Known> = known.iter().map(|k| (k.offer.id, k)).collect();
    // A copy never stands beside its original.
    let is_copy = |photo: &Known| known.iter().any(|other| is_copy_of(photo, other));
    let mut months = lists.each_ref().map(|list| {
        let photos = list.iter().filter_map(|id| by_id.get(id).copied());
        in_order(photos.filter(|photo| !is_copy(photo)).collect(), wanted).into_iter()
    });

    let mut asked = Vec::new();
    // A month that borrows has photos of others in its list.
    let mut taken = HashSet::new();
    while asked.len() < JUDGED {
        let before = asked.len();
        for month in &mut months {
            asked.extend(month.by_ref().find(|id| taken.insert(*id)));
        }
        if asked.len() == before {
            break;
        }
    }
    asked.truncate(JUDGED);
    asked
}

/// The photos of a month in the order in which they are worth a mark.
fn in_order(mut photos: Vec<&Known>, wanted: &Wanted) -> Vec<Uuid> {
    let sharpnesses: Vec<f32> = photos.iter().map(|k| sharpness(&k.measured)).collect();
    let good = |photo: &Known| score(&photo.measured, &sharpnesses);
    photos.sort_by(|a, b| {
        let by_score = good(b).total_cmp(&good(a));
        by_score.then(a.offer.id.cmp(&b.offer.id))
    });
    let class = |photo: &Known| Class::of(&photo.offer, wanted);
    let views = photos
        .iter()
        .filter(|k| class(k) == Class::Rest && is_view(k));
    let views: Vec<Uuid> = views.take(VIEWS).map(|view| view.offer.id).collect();
    // Stable, so within a class the best stays first.
    photos.sort_by_key(|k| (Reverse(views.contains(&k.offer.id)), class(k)));
    photos.into_iter().map(|photo| photo.offer.id).collect()
}

#[cfg(test)]
mod tests;
