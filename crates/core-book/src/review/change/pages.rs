//! The pages of photos and the fields of all pages, and what is chosen anew for them.

use uuid::Uuid;

use super::ReviewEditError;
use crate::calendar::Cut;
use crate::calendar::choice::{OnPage, best_cut, best_spare, cut_after, in_fields, shots};
use crate::calendar::frame::{arrange_in, arrange_in_order};
use crate::review::book::photo_fields;
use crate::review::{MadeAs, PhotoPage, Review, ReviewPage};

/// How many photos a new page gets, if there are as many.
const ON_NEW_PAGE: usize = 2;

/// Which page came or went, so that those behind it are at another place.
#[derive(Clone, Copy)]
pub(super) enum Moved {
    None,
    In(usize, usize),
    Out(usize, usize),
}

impl Moved {
    pub(super) fn chapter(self) -> Option<usize> {
        match self {
            Moved::None => None,
            Moved::In(chapter, _) | Moved::Out(chapter, _) => Some(chapter),
        }
    }

    /// The same once more with the review as it was before.
    pub(super) fn repeat(self, old: &mut Review) {
        match self {
            Moved::None => {}
            Moved::In(chapter, at) => {
                let pages = &mut old.chapters[chapter].pages;
                pages.insert(at, new_page(pages));
            }
            Moved::Out(chapter, at) => drop(old.chapters[chapter].pages.remove(at)),
        }
    }
}

/// From now on a page is known wherever it goes.
pub(super) fn number_pages(review: &mut Review) {
    for chapter in &mut review.chapters {
        for (at, page) in chapter.pages.iter_mut().enumerate() {
            if page.made_as == MadeAs::Unknown {
                page.made_as = MadeAs::Page(at);
            }
        }
    }
}

/// One without a photo, as the user adds it to these. Its number is not that of another one,
/// also not of one that is gone as long as a later one is there.
fn new_page(pages: &[PhotoPage]) -> PhotoPage {
    let added = pages.iter().filter_map(|page| match page.made_as {
        MadeAs::Added(added) => Some(added),
        MadeAs::Unknown | MadeAs::Page(_) => None,
    });
    PhotoPage {
        cut: Cut::One,
        photos: vec![None],
        date: String::new(),
        place: String::new(),
        values: String::new(),
        cut_picked: false,
        own_place: None,
        made_as: MadeAs::Added(added.max().map_or(0, |highest| highest + 1)),
    }
}

/// Adds a page with the best photos that are free, or with an empty field.
pub(super) fn insert_page(
    review: &mut Review,
    chapter: usize,
    at: usize,
) -> Result<(), ReviewEditError> {
    let pages = review.chapters.get_mut(chapter).map(|c| &mut c.pages);
    let pages = pages.filter(|pages| at <= pages.len());
    let pages = pages.ok_or(ReviewEditError::NotHere)?;
    pages.insert(at, new_page(pages));
    let on = &mut review.chapters[chapter].pages[at];
    on.photos.resize(ON_NEW_PAGE, None);
    any_cut(on);
    fill(review, chapter, at)?;
    let on = &mut review.chapters[chapter].pages[at];
    on.photos.retain(Option::is_some);
    on.photos.resize(on.photos.len().max(1), None);
    any_cut(on);
    Ok(())
}

/// A page of photos with an entry for each of its fields.
pub(super) fn page_of(
    review: &mut Review,
    chapter: usize,
    page: usize,
) -> Result<&mut PhotoPage, ReviewEditError> {
    let chapter = review.chapters.get_mut(chapter);
    let page = chapter.and_then(|chapter| chapter.pages.get_mut(page));
    let page = page.ok_or(ReviewEditError::NotHere)?;
    page.photos.resize(page.cut.count(), None);
    Ok(page)
}

/// Gives a page with more or less photos than before a cut for as many, until the right one
/// is chosen.
pub(super) fn any_cut(page: &mut PhotoPage) {
    if let [first, ..] = Cut::of(page.photos.len())
        && page.cut.count() != page.photos.len()
    {
        (page.cut, page.cut_picked) = (*first, false);
    }
}

/// All pages that can have a photo, also hidden ones and those nobody sees as they would
/// say nothing.
pub(super) fn with_fields(review: &Review) -> Vec<ReviewPage> {
    let mut pages = vec![ReviewPage::Cover, ReviewPage::Numbers];
    for (at, chapter) in review.chapters.iter().enumerate() {
        pages.push(ReviewPage::Opener(at));
        let photos = 0..chapter.pages.len();
        pages.extend(photos.map(|page| ReviewPage::Photos(at, page)));
    }
    pages
}

/// What each field of a page has. Unlike in [`Review::fields_on`] there is one beside a text
/// also without a photo, as it can get one. None for a page there is not.
pub(super) fn on_page(review: &Review, page: ReviewPage) -> OnPage {
    match page {
        ReviewPage::Cover => vec![review.cover.photo],
        ReviewPage::Numbers => vec![review.numbers.photo],
        ReviewPage::Opener(chapter) => {
            let chapter = review.chapters.get(chapter);
            Vec::from_iter(chapter.map(|chapter| chapter.opener))
        }
        ReviewPage::Photos(..) => {
            let fields = review.fields_on(page).into_iter();
            fields.map(|(_, photo)| photo).collect()
        }
        ReviewPage::Map | ReviewPage::Closing => Vec::new(),
    }
}

/// What a field has, to be changed.
pub(super) fn field_of(
    review: &mut Review,
    page: ReviewPage,
    field: usize,
) -> Result<&mut Option<Uuid>, ReviewEditError> {
    let beside = |photo| (field == 0).then_some(photo);
    let of_page = match page {
        ReviewPage::Cover => beside(&mut review.cover.photo),
        ReviewPage::Numbers => beside(&mut review.numbers.photo),
        ReviewPage::Opener(chapter) => {
            let chapter = review.chapters.get_mut(chapter);
            beside(&mut chapter.ok_or(ReviewEditError::NotHere)?.opener)
        }
        ReviewPage::Photos(chapter, page) => page_of(review, chapter, page)?.photos.get_mut(field),
        ReviewPage::Map | ReviewPage::Closing => return Err(ReviewEditError::NotHere),
    };
    // The page had more photos before.
    of_page.ok_or(ReviewEditError::Changed)
}

/// The page and the field a photo stands in, also on a hidden page.
pub(super) fn stands_at(review: &Review, photo: Uuid) -> Option<(ReviewPage, usize)> {
    with_fields(review).into_iter().find_map(|page| {
        let on = on_page(review, page);
        let field = on.iter().position(|on| *on == Some(photo))?;
        Some((page, field))
    })
}

/// Puts a photo into a field, and what was there where that was, if it was anywhere.
pub(super) fn put(
    review: &mut Review,
    page: ReviewPage,
    field: usize,
    with: Uuid,
) -> Result<(), ReviewEditError> {
    let from = stands_at(review, with);
    let gone = field_of(review, page, field)?.replace(with);
    if let Some((page, field)) = from {
        // Last, for it may be the same field.
        *field_of(review, page, field)? = gone;
    }
    Ok(())
}

/// Puts the best photos of the chapter that are free into the empty fields of a page, as
/// long as there are some.
pub(super) fn fill(
    review: &mut Review,
    chapter: usize,
    page: usize,
) -> Result<(), ReviewEditError> {
    let at = ReviewPage::Photos(chapter, page);
    for field in 0..review.chapters[chapter].pages[page].photos.len() {
        if review.chapters[chapter].pages[page].photos[field].is_none() {
            let pages = review.pages().into_iter();
            let standing = pages.flat_map(|page| on_page(review, page)).flatten();
            let standing: Vec<Uuid> = standing.collect();
            if let Some(best) = best_spare(&review.photos, &standing, chapter) {
                put(review, at, field, best)?;
            }
        }
    }
    Ok(())
}

/// The photos of a page in the order of the fields of `cut`, and what that costs. Those of
/// the same size stand in the order of time, as when the review was made.
fn arranged(review: &Review, chapter: usize, page: usize, cut: Cut) -> (OnPage, f32) {
    let on = &review.chapters[chapter].pages[page].photos;
    let mut shots = shots(&review.photos, on);
    shots.sort_by_key(|shot| {
        let taken = review.photos.get(&shot.id).and_then(|photo| photo.taken);
        (taken.is_none(), taken)
    });
    let fields = photo_fields(cut);
    let (_, cost) = arrange_in(&shots, &fields);
    let order = arrange_in_order(&shots, &fields);
    (in_fields(&shots, &order, cut), cost)
}

/// Gives a page the cut that suits its photos, of which it has as many as it is to have
/// fields.
pub(super) fn set_anew(review: &mut Review, chapter: usize, page: usize) {
    let pages = &review.chapters[chapter].pages;
    let beside = [page.checked_sub(1), Some(page + 1)].into_iter().flatten();
    let beside: Vec<Cut> = beside.filter_map(|at| Some(pages.get(at)?.cut)).collect();
    let now = &pages[page];
    let best = best_cut(now.cut, now.photos.len(), &beside, |cut| {
        arranged(review, chapter, page, cut)
    });
    if let Some(best) = best {
        let on = &mut review.chapters[chapter].pages[page];
        (on.cut, on.photos) = best;
    }
}

/// Gives a page the next cut for as many photos; `false`: there is no other one.
pub(super) fn next_cut(review: &mut Review, chapter: usize, page: usize) -> bool {
    let now = review.chapters[chapter].pages[page].cut;
    let next = cut_after(now);
    let photos = arranged(review, chapter, page, next).0;
    let on = &mut review.chapters[chapter].pages[page];
    (on.cut, on.photos) = (next, photos);
    next != now
}
