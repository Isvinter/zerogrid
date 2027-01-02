//! What follows from a change: cuts, strips and colours where other photos are now.

use std::collections::BTreeSet;

use uuid::Uuid;

use super::back::{gives_colour, is_as_proposed};
use super::pages::{on_page, set_anew, with_fields};
use crate::calendar::choice::OnPage;
use crate::review::colours::Coloured;
use crate::review::told::tell;
use crate::review::{Review, ReviewEditError, ReviewPage, ReviewTold};

/// What needs another colour, as its large photo is not that of `old`; nothing the user
/// chose the colour of. `restored` is a page that was put back to what was made, with its
/// colour.
pub(super) fn recoloured(
    new: &Review,
    old: &Review,
    proposed: &Review,
    restored: Option<ReviewPage>,
) -> Vec<Coloured> {
    let chapters = (0..new.chapters.len()).map(Coloured::Chapter);
    let all = [Coloured::Cover].into_iter().chain(chapters);
    let recoloured = all.filter(|of| {
        let photos = of.large_photos(new);
        let is_picked = of.colour(new).is_some_and(|(_, picked)| picked);
        let is_restored = restored.is_some_and(|page| {
            Coloured::of(page) == Some(*of) && gives_colour(new, proposed, page)
        });
        // That with the photos of then has the colour of then, if nobody changed it.
        let colour = |review| of.colour(review).map(|(colour, _)| colour);
        let is_as_made = photos == of.large_photos(proposed) && colour(new) == colour(proposed);
        photos != of.large_photos(old) && !is_picked && !is_restored && !is_as_made
    });
    recoloured.collect()
}

/// Chooses cuts and tells strips anew where the photos are not those of `old`.
/// `has_moved`: a page came or went.
pub(super) fn renew_chapter(
    new: &mut Review,
    old: &Review,
    proposed: &Review,
    told: Option<&ReviewTold>,
    chapter: usize,
    has_moved: bool,
) -> Result<(), ReviewEditError> {
    let sorted = |photos: &OnPage| {
        let mut photos = photos.clone();
        photos.sort_unstable();
        photos
    };
    let mut is_new = Vec::new();
    for page in 0..new.chapters[chapter].pages.len() {
        let at = ReviewPage::Photos(chapter, page);
        let (before, now) = (on_page(old, at), on_page(new, at));
        // One that is as it was made has the cut of then, and also the place: of two that
        // are as good that depends on the order.
        let is_as_made = before != now && is_as_proposed(new, proposed, at) == Some(true);
        let (before, now) = (sorted(&before), sorted(&now));
        let has_others = before.iter().flatten().ne(now.iter().flatten());
        is_new.push(has_others || is_as_made);
        if before != now && !new.chapters[chapter].pages[page].cut_picked && !is_as_made {
            set_anew(new, chapter, page);
        }
    }
    if has_moved || is_new.contains(&true) {
        let told = told.ok_or(ReviewEditError::NotTold)?;
        tell(new, told, chapter, |page| is_new[page]);
    }
    Ok(())
}

/// Forgets the photos that stand nowhere, are kept for no chapter and were not there at
/// first: the user found them, and can find them again.
pub(super) fn forget_unwanted(review: &mut Review, proposed: &Review) {
    let on_pages = with_fields(review);
    let on_pages = on_pages.into_iter().flat_map(|page| on_page(review, page));
    let on_pages: BTreeSet<Uuid> = on_pages.flatten().collect();
    review.photos.retain(|id, photo| {
        on_pages.contains(id) || !photo.months.is_empty() || proposed.photos.contains_key(id)
    });
}
