//! The photos of a review: copied, judged and spread over its pages.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use super::super::extent::days;
use super::super::spread::review_weights;
use super::super::words::{is_unsuitable, usable};
use super::super::{PlannedPages, ReviewInput, ReviewPhoto, shortlist_review, spread};
use super::{ReviewDone, ReviewRun, Source};
use crate::BookError;
use crate::calendar::{
    CalendarPhoto, Copied, Known, Offer, copy_listed, forget_damaged, judge_known, named_photos,
};
use crate::model::Judge;
use crate::store::PHOTOS;
use crate::work::{Done, Halt, Run, go_on};

pub(super) struct Chosen {
    pub plan: PlannedPages,
    /// All that it names, also those to choose from.
    pub photos: BTreeMap<Uuid, CalendarPhoto>,
    pub remarks: Vec<String>,
}

impl Source<'_> {
    pub fn photos(
        &self,
        judge: Option<&dyn Judge>,
        done: &mut ReviewDone,
        run: &ReviewRun,
    ) -> Result<Chosen, Halt> {
        let ReviewDone {
            photos,
            texts,
            facts,
        } = done;
        let keep = |photos: &Done| {
            (run.keep)(&ReviewDone {
                photos: photos.clone(),
                texts: texts.clone(),
                facts: facts.clone(),
            })
        };
        let run = Run {
            progress: run.progress,
            keep: &keep,
            stop: run.stop,
            on_gone: run.on_gone,
        };
        // As for a calendar: a damaged copy is made once more, then its photo counts as
        // one that cannot be read.
        let mut made_again = HashSet::new();
        loop {
            let damaged = match self.photos_once(judge, photos, &run)? {
                Ok(chosen) => return Ok(chosen),
                Err(damaged) => damaged,
            };
            forget_damaged(damaged, &mut made_again, photos);
            (run.keep)(photos)?;
        }
    }

    /// The error inside: these copies are not as they were made.
    fn photos_once(
        &self,
        judge: Option<&dyn Judge>,
        done: &mut Done,
        run: &Run,
    ) -> Result<Result<Chosen, Vec<Uuid>>, Halt> {
        let copies = self.dir.join(PHOTOS);
        // Only what could be on a page is missed if it is gone.
        let chapters = self.outline.chapters.iter();
        let wanted = chapters.flat_map(days).flat_map(|day| &day.photos);
        let wanted: HashSet<Uuid> = wanted.copied().collect();
        let photos = self.input.photos.iter();
        let mut photos: Vec<&ReviewPhoto> = photos
            .filter(|photo| wanted.contains(&photo.offer.id))
            .collect();
        let mut unsuitable = photos.iter().filter(|photo| is_unsuitable(photo)).count();
        photos.retain(|photo| usable(photo));
        let offers: Vec<Offer> = photos.iter().map(|photo| photo.offer.clone()).collect();
        // Those left, as the lists see them; at the end those that can be had.
        let mut left = ReviewInput {
            photos: Vec::new(),
            ..self.input.clone()
        };
        let list = |offers: &[Offer]| {
            let offers: HashMap<Uuid, &Offer> = offers.iter().map(|o| (o.id, o)).collect();
            let photos = photos.iter().filter_map(|photo| {
                Some(ReviewPhoto {
                    // Of two copies the better one learns whom the other shows.
                    offer: (*offers.get(&photo.offer.id)?).clone(),
                    ..(*photo).clone()
                })
            });
            left.photos = photos.collect();
            shortlist_review(&left, self.outline, self.order)
        };
        let copied = match copy_listed(&offers, list, &copies, done, run)? {
            Ok(copied) => copied,
            Err(damaged) => return Ok(Err(damaged)),
        };
        let Copied {
            lists,
            mut known,
            missing,
        } = copied;
        let mut remarks: Vec<String> = photos_missing(missing).into_iter().collect();
        let asked = in_turns(&lists);
        remarks.extend(judge_known(judge, &mut known, &asked, &copies, done, run)?);
        unsuitable += known.iter().filter(|known| known.is_unsuitable()).count();
        remarks.extend(photos_unsuitable(unsuitable));
        if judge.is_none() && known.iter().any(|known| known.mark.is_none()) {
            let told = "Kein Modell hat die Fotos bewertet: Schärfe und Licht haben entschieden.";
            remarks.push(told.to_owned());
        }
        go_on(run.stop)?;

        let plan = spread(&known, &lists, &left, self.outline, self.named, self.order);
        let weights = review_weights(&known, &lists, &left, self.outline, self.named, self.order);
        let (photos, damaged) = self.known_photos(&plan, &known, &lists, &weights)?;
        Ok(match damaged.is_empty() {
            true => Ok(Chosen {
                plan,
                photos,
                remarks,
            }),
            false => Err(damaged),
        })
    }

    /// The photos a plan names, each with the printed chapters it was listed for; and
    /// those whose copies are not as they were made.
    fn known_photos(
        &self,
        plan: &PlannedPages,
        known: &[Known],
        lists: &[Vec<Uuid>],
        weights: &HashMap<Uuid, f32>,
    ) -> Result<(BTreeMap<Uuid, CalendarPhoto>, Vec<Uuid>), BookError> {
        let planned = plan.chapters.iter().flat_map(|chapter| {
            let pages = chapter.pages.iter().flat_map(|page| &page.photos);
            pages.chain(&chapter.opener).chain(&chapter.spare)
        });
        let named: HashSet<Uuid> = planned
            .chain(&plan.cover)
            .chain(&plan.numbers)
            .copied()
            .collect();
        let printed = self.printed(plan);
        let chapters_of = |id: &Uuid| -> Vec<usize> {
            let printed = printed.iter().enumerate();
            let of = printed.filter(|(_, chapter)| lists[**chapter].contains(id));
            of.map(|(at, _)| at).collect()
        };
        let named = known.iter().filter(|known| named.contains(&known.offer.id));
        let named: Vec<(&Known, Vec<usize>)> = named
            .map(|known| (known, chapters_of(&known.offer.id)))
            .collect();
        named_photos(&named, weights, &self.dir.join(PHOTOS))
    }
}

/// The photos of all lists, the best of each first: if the model goes, no chapter is
/// left without marks.
fn in_turns(lists: &[Vec<Uuid>]) -> Vec<Uuid> {
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    let mut seen = HashSet::new();
    let photos = (0..longest).flat_map(|at| lists.iter().filter_map(move |list| list.get(at)));
    photos.copied().filter(|id| seen.insert(*id)).collect()
}

fn photos_unsuitable(count: usize) -> Option<String> {
    let photos = match count {
        0 => return None,
        1 => "1 Foto ist ungeeignet und bleibt".to_owned(),
        n => format!("{n} Fotos sind ungeeignet und bleiben"),
    };
    Some(format!(
        "{photos} draußen (Bildschirmfotos, Buchseiten, Intimes)."
    ))
}

fn photos_missing(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => {
            Some("1 Foto fehlt oder lässt sich nicht lesen. Es ist nicht im Rückblick.".to_owned())
        }
        n => Some(format!(
            "{n} Fotos fehlen oder lassen sich nicht lesen. Sie sind nicht im Rückblick."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chapters_take_turns() {
        let list = |ids: &[u128]| ids.iter().map(|id| Uuid::from_u128(*id)).collect();
        let lists: [Vec<Uuid>; 4] = [list(&[1, 2, 3]), list(&[]), list(&[4]), list(&[5, 2])];
        let turns: Vec<u128> = in_turns(&lists).iter().map(Uuid::as_u128).collect();
        assert_eq!(turns, [1, 4, 5, 2, 3]);
        assert!(in_turns(&[]).is_empty());
    }
}
