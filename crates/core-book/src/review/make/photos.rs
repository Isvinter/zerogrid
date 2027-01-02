//! The photos of a review: copied, judged and spread over its pages.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use super::super::extent::days;
use super::super::spread::{none_for_a_book, review_weights};
use super::super::words::{is_unsuitable, seem_same, usable};
use super::super::{PlannedPages, ReviewInput, ReviewPhoto, shortlist_review, spread};
use super::{ReviewDone, ReviewRun, Source};
use crate::BookError;
use crate::calendar::{
    CalendarPhoto, Copied, Known, Offer, copy_listed, forget_damaged, judge_known, named_photos,
};
use crate::kept_out::{KeptOut, unchecked};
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
        let unfit = photos.iter().copied().filter(|photo| is_unsuitable(photo));
        let unfit: Vec<&ReviewPhoto> = unfit.collect();
        photos.retain(|photo| usable(photo));
        let all = photos.len();
        photos.retain(|photo| !unfit.iter().any(|unfit| seem_same(photo, unfit)));
        let others = photos.len();
        let taken_out = self.taken_out().filter(|photo| is_unsuitable(photo));
        let taken_out: Vec<_> = taken_out.collect();
        photos.retain(|photo| !taken_out.iter().any(|unfit| seem_same(photo, unfit)));
        let mut out = KeptOut {
            unsuitable: unfit.len(),
            refused: 0,
            alike: all - others,
            alike_to_taken_out: others - photos.len(),
        };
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
        let unreadable = judge_known(judge, &mut known, &asked, &copies, done, run)?;
        if !unreadable.is_empty() {
            return Ok(Err(unreadable));
        }
        let input = left.photos.iter().map(|photo| (photo.offer.id, photo));
        for photo in none_for_a_book(&known, &input.collect()) {
            out.count(done.marks.get(&photo).copied());
        }
        // As if they were not there, so they make no pages either.
        let alike = self.alike_to_taken_out(&known, &left, done);
        out.alike_to_taken_out += alike.len();
        known.retain(|known| !alike.contains(&known.offer.id));
        left.photos.retain(|photo| !alike.contains(&photo.offer.id));
        remarks.extend(out.sentences());
        if judge.is_none() && known.iter().any(|known| known.mark.is_none()) {
            let told = "Kein Modell hat die Fotos bewertet: Schärfe und Licht haben entschieden.";
            remarks.push(told.to_owned());
        }
        go_on(run.stop)?;

        let plan = spread(&known, &lists, &left, self.outline, self.named, self.order);
        let weights = review_weights(&known, &lists, &left, self.outline, self.named, self.order);
        remarks.extend(nobody_checked(&plan, &left, done));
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

    /// The photos the user took out of the days that have pages.
    fn taken_out(&self) -> impl Iterator<Item = &ReviewPhoto> {
        let days = self.outline.chapters.iter().flat_map(|chapter| {
            let days = days(chapter);
            days.map(|day| (Some(chapter.id), day.date))
        });
        days.flat_map(|(chapter, date)| self.input.out.of_day(chapter, date))
    }

    /// Those of the `known` photos that are only kept out of the book by what a model said of
    /// one that the user took out.
    fn alike_to_taken_out(
        &self,
        known: &[Known],
        input: &ReviewInput,
        done: &Done,
    ) -> HashSet<Uuid> {
        let unfit = self.taken_out().filter_map(|photo| {
            let id = photo.offer.id;
            Some(Known {
                offer: photo.offer.clone(),
                measured: *done.measured.get(&id).filter(|_| done.is_out(id))?,
                mark: None,
                refused: true,
            })
        });
        let mut all: Vec<Known> = unfit.collect();
        if all.is_empty() {
            return HashSet::new();
        }
        let unfit: HashSet<Uuid> = all.iter().map(|known| known.offer.id).collect();
        all.extend_from_slice(known);
        let input = input.photos.iter().chain(self.taken_out());
        let input = input.map(|photo| (photo.offer.id, photo)).collect();
        let out_anyway = none_for_a_book(known, &input);
        let mut out = none_for_a_book(&all, &input);
        out.retain(|id| !unfit.contains(id) && !out_anyway.contains(id));
        out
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
        let spare = plan.chapters.iter().flat_map(|chapter| &chapter.spare);
        let named: HashSet<Uuid> = printed(plan).chain(spare).copied().collect();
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

/// Tells of the printed photos that no model saw and no words tell of.
fn nobody_checked(plan: &PlannedPages, input: &ReviewInput, done: &Done) -> Option<String> {
    let printed: HashSet<Uuid> = printed(plan).copied().collect();
    let photos = input.photos.iter().filter(|photo| {
        let says_nothing = photo.words.is_empty() && photo.offer.shows.is_none();
        says_nothing && printed.contains(&photo.offer.id) && !done.is_checked(photo.offer.id)
    });
    unchecked(photos.count()).map(|told| format!("{told}."))
}

/// All photos on the pages, also the large ones.
fn printed(plan: &PlannedPages) -> impl Iterator<Item = &Uuid> {
    let chapters = plan.chapters.iter().flat_map(|chapter| {
        let pages = chapter.pages.iter().flat_map(|page| &page.photos);
        pages.chain(&chapter.opener)
    });
    chapters.chain(&plan.cover).chain(&plan.numbers)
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
