//! Which photos a model is asked about: it takes seconds for each.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use uuid::Uuid;

use super::copying::photo_of;
use super::{Known, Wanted};
use crate::calendar::plan::is_view;
use crate::calendar::shortlist::Class;
use crate::model::{Judge, judge_all};
use crate::picture::Measured;
use crate::select::{score, sharpness};
use crate::source::Photo;
use crate::work::{Done, Halt, Run};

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
    let mut months = lists.each_ref().map(|list| {
        let photos = list.iter().filter_map(|id| by_id.get(id).copied());
        in_order(photos.collect(), wanted).into_iter()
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

/// Has the photos `asked` judged and gives `known` their marks. Returns those whose copies
/// cannot be read.
pub(crate) fn judge_known(
    judge: Option<&dyn Judge>,
    known: &mut [Known],
    asked: &[Uuid],
    copies: &Path,
    done: &mut Done,
    run: &Run,
) -> Result<Vec<Uuid>, Halt> {
    let unreadable = judge_photos(judge, known, asked, copies, done, run)?;
    give_marks(known, asked, done);
    Ok(unreadable)
}

/// Has the photos `asked` judged, each as if it were alone on its day: of a burst all are
/// judged, for a face can be better on another one than the sharpest. Returns those whose
/// copies cannot be read.
pub(super) fn judge_photos(
    judge: Option<&dyn Judge>,
    known: &[Known],
    asked: &[Uuid],
    copies: &Path,
    done: &mut Done,
    run: &Run,
) -> Result<Vec<Uuid>, Halt> {
    let by_id: HashMap<Uuid, &Known> = known.iter().map(|k| (k.offer.id, k)).collect();
    let alone = |id: &Uuid| {
        let known = by_id.get(id)?;
        Some(vec![(photo_of(&known.offer), known.measured)])
    };
    let days: Vec<Vec<(Photo, Measured)>> = asked.iter().filter_map(alone).collect();
    judge_all(judge, &days, copies, done, run)
}

/// Gives `known` the marks of the photos `asked`. A run for another order may have left
/// other marks, which would make this one another. But whoever found a photo unsuitable or
/// would not say what it is, it is kept out.
pub(super) fn give_marks(known: &mut [Known], asked: &[Uuid], done: &Done) {
    let asked: HashSet<&Uuid> = asked.iter().collect();
    for known in known {
        let said = done.marks.get(&known.offer.id).copied();
        (known.mark, known.refused) = (said.flatten(), said == Some(None));
        if !asked.contains(&known.offer.id) && !known.is_out() {
            known.mark = None;
        }
    }
}

#[cfg(test)]
mod tests;
