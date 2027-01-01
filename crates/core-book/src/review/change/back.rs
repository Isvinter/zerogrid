//! Puts a page back to what was made.

use super::ReviewEditError;
use super::pages::{field_of, on_page, page_of, stands_at};
use crate::calendar::choice::exchanged;
use crate::review::colours::Coloured;
use crate::review::{MadeAs, Review, ReviewPage};

/// Where a page is in the proposal, as pages come and go; `None` for one it does not have, as
/// one the user added, and for one without photos.
fn made_as(review: &Review, proposed: &Review, page: ReviewPage) -> Option<ReviewPage> {
    let ReviewPage::Photos(chapter, page) = page else {
        let has_photo = !matches!(page, ReviewPage::Map | ReviewPage::Closing);
        // By its name also one that is hidden there is found.
        return (has_photo && proposed.page_id(page).is_some()).then_some(page);
    };
    let made = match review.chapters.get(chapter)?.pages.get(page)?.made_as {
        MadeAs::Unknown => page,
        MadeAs::Page(made) => made,
        MadeAs::Added(_) => return None,
    };
    let mut pages = proposed.chapters.get(chapter)?.pages.iter().enumerate();
    let is_it = |at: usize, page: MadeAs| match page {
        MadeAs::Unknown => at == made,
        page => page == MadeAs::Page(made),
    };
    let there = pages.position(|(at, page)| is_it(at, page.made_as));
    Some(ReviewPage::Photos(chapter, there?))
}

/// Whether a page goes back with the colour of its chapter or the cover. In a chapter that
/// begins without a photo its first page does as well, for it has the photos the colour is
/// from; a month has no other page for it.
pub(super) fn gives_colour(review: &Review, proposed: &Review, page: ReviewPage) -> bool {
    let ReviewPage::Photos(chapter, page) = page else {
        return Coloured::of(page).is_some();
    };
    let without_opener = |of: &Review| {
        let chapter = of.chapters.get(chapter);
        chapter.is_some_and(|chapter| chapter.opener.is_none())
    };
    let pages = &review.chapters[chapter].pages;
    let first = pages
        .iter()
        .position(|page| !matches!(page.made_as, MadeAs::Added(_)));
    without_opener(review) && without_opener(proposed) && first == Some(page)
}

/// Whether nothing of a page is another one than was made, but for the texts; `None` if
/// nobody made it.
pub(super) fn is_as_proposed(review: &Review, proposed: &Review, page: ReviewPage) -> Option<bool> {
    let made = made_as(review, proposed, page)?;
    let photos = on_page(review, page);
    let same_crop = |id| {
        let crop = |of: &Review| of.photos.get(id).and_then(|photo| photo.crop);
        crop(review) == crop(proposed)
    };
    let cut = |of: &Review, page| match page {
        ReviewPage::Photos(chapter, page) => Some(of.chapters[chapter].pages[page].cut),
        _ => None,
    };
    let same_colour = || {
        let of = Coloured::of(page).filter(|_| gives_colour(review, proposed, page));
        let colour = |review| {
            of.and_then(|of| of.colour(review))
                .map(|(colour, _)| colour)
        };
        colour(review) == colour(proposed)
    };
    let same_photos = photos == on_page(proposed, made) && photos.iter().flatten().all(same_crop);
    Some(same_photos && cut(review, page) == cut(proposed, made) && same_colour())
}

/// The photos of the page that stand elsewhere by now change places with those that came
/// for them.
pub(super) fn put_back(
    review: &mut Review,
    proposed: &Review,
    page: ReviewPage,
) -> Result<(), ReviewEditError> {
    use ReviewEditError::{NoProposal, NotHere};
    let has_photo = !matches!(page, ReviewPage::Map | ReviewPage::Closing);
    if !has_photo || !review.pages().contains(&page) {
        return Err(NotHere);
    }
    let made = made_as(review, proposed, page).ok_or(NoProposal)?;
    if is_as_proposed(review, proposed, page) == Some(true) {
        return Ok(());
    }
    let wanted = on_page(proposed, made);
    let first_on = |review: &Review, page| {
        let made = made_as(review, proposed, page);
        made.map_or_else(Vec::new, |made| on_page(proposed, made))
    };
    let moved = exchanged(
        page,
        &on_page(review, page),
        &wanted,
        |photo| stands_at(review, photo),
        |photo, to| first_on(review, to).contains(&Some(photo)),
    );
    for ((to, at), photo) in &moved {
        if photo.is_some() {
            *field_of(review, *to, *at)? = *photo;
        }
    }

    for photo in wanted.iter().flatten() {
        let first = proposed.photos.get(photo).ok_or(NotHere)?;
        let known = review.photos.entry(*photo);
        known.or_insert_with(|| first.clone()).crop = first.crop;
    }
    if let (ReviewPage::Photos(chapter, page), ReviewPage::Photos(_, made)) = (page, made) {
        let first = &proposed.chapters[chapter].pages[made];
        let on = page_of(review, chapter, page)?;
        (on.cut, on.cut_picked, on.photos) = (first.cut, first.cut_picked, wanted);
    } else {
        *field_of(review, page, 0)? = wanted.first().copied().flatten();
    }
    let of = Coloured::of(page).filter(|_| gives_colour(review, proposed, page));
    if let Some((of, (colour, picked))) = of.and_then(|of| Some((of, of.colour(proposed)?))) {
        of.set(review, colour, picked);
    }
    // Nothing is left to go there: then what was there at first, if it is free.
    for ((to, at), _) in moved.into_iter().filter(|(_, photo)| photo.is_none()) {
        let first = first_on(review, to).into_iter().flatten();
        let mut free = first.filter(|photo| stands_at(review, *photo).is_none());
        let free = free.find(|photo| review.photos.contains_key(photo));
        *field_of(review, to, at)? = free;
    }
    Ok(())
}
