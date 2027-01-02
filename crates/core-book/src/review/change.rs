//! What the user can change in a finished review. How each change is taken back is the
//! business of the store, which keeps the review as it was before.

mod back;
mod pages;
mod renewed;

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use self::back::{is_as_proposed, put_back};
use self::pages::{
    Moved, any_cut, field_of, fill, insert_page, next_cut, number_pages, page_of, put,
};
use self::renewed::{forget_unwanted, recoloured, renew_chapter};
use super::colours::{Coloured, choose_colours_of};
use super::{Review, ReviewPage, ReviewTold};
use crate::calendar::Cut;
use crate::calendar::choice::drop_lightest;
use crate::picture::Crop;

/// The most photos on a page.
const MOST: usize = 4;

/// Chapters, pages and fields count from 0. A photo that is to come in from elsewhere has
/// to be known to the review before. `seen` is what the user saw in that field, `None` if
/// it was empty: if something else is there by now, they meant another one.
///
/// Whoever takes a text from the user looks at its length.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewEdit {
    /// An empty one brings back that of the proposal.
    Title(String),
    /// The line below the title.
    Below(String),
    /// `None` or an empty one: as it was made.
    ChapterTitle {
        chapter: usize,
        title: Option<String>,
    },
    /// `None`: as it was made. A month has no text.
    ChapterText {
        chapter: usize,
        text: Option<String>,
    },
    /// Instead of the place below the photos. It stays, whatever photos come; `None`: that
    /// of the photos.
    Place {
        chapter: usize,
        page: usize,
        place: Option<String>,
    },
    /// Two that are both in the review change places, also with an empty field. Cover, page
    /// of numbers and the beginning of a chapter have the one field 0, also without a
    /// photo.
    Photo {
        page: ReviewPage,
        field: usize,
        with: Uuid,
        seen: Option<Uuid>,
    },
    /// The page has one field less then; the last one stays, but empty.
    LeaveOut {
        chapter: usize,
        page: usize,
        field: usize,
        seen: Option<Uuid>,
    },
    /// `None`: the one that is reckoned. It holds for the photo wherever it is.
    Crop { photo: Uuid, crop: Option<Crop> },
    /// Empty fields are filled from the photos kept for this chapter that stand nowhere;
    /// where there are none, they stay empty. Of too many photos those that matter least
    /// go.
    Count {
        chapter: usize,
        page: usize,
        count: usize,
    },
    /// The next cut for as many photos; the first again after the last.
    NextCut { chapter: usize, page: usize },
    /// The next colour of the photos of the cover, or of the chapter the page is in; the
    /// first again after the last.
    NextColour { page: ReviewPage },
    /// Its photos stand nowhere then. Not the only one of a month, see
    /// [`Review::can_remove`].
    RemovePage { chapter: usize, page: usize },
    /// Behind this page, `None`: as the first. It gets the two best of the photos kept for
    /// the chapter that stand nowhere, or an empty field.
    InsertPage {
        chapter: usize,
        after: Option<usize>,
    },
    /// The page of numbers, the map or the last page.
    Hide { page: ReviewPage, hidden: bool },
    /// Photos, crops and cut as they were made, on the cover and at the beginning of a
    /// chapter also the colour; but no text. Its photos that stand elsewhere by now change
    /// places.
    AsProposed { page: ReviewPage },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReviewEditError {
    #[error("this is not at that place in the review")]
    NotHere,
    #[error("another photo is there by now")]
    Changed,
    #[error("there is no other one to choose")]
    NoOther,
    #[error("this is no part of a photo")]
    Crop,
    #[error("it is not known how this was made")]
    NoProposal,
    /// It would tell something anew, and nobody says what from.
    #[error("it is not known what the review is told from")]
    NotTold,
}

/// Without the texts, which are private.
impl fmt::Debug for ReviewEdit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            ReviewEdit::Title(_) => "Title",
            ReviewEdit::Below(_) => "Below",
            ReviewEdit::ChapterTitle { .. } => "ChapterTitle",
            ReviewEdit::ChapterText { .. } => "ChapterText",
            ReviewEdit::Place { .. } => "Place",
            ReviewEdit::Photo { .. } => "Photo",
            ReviewEdit::LeaveOut { .. } => "LeaveOut",
            ReviewEdit::Crop { .. } => "Crop",
            ReviewEdit::Count { .. } => "Count",
            ReviewEdit::NextCut { .. } => "NextCut",
            ReviewEdit::NextColour { .. } => "NextColour",
            ReviewEdit::RemovePage { .. } => "RemovePage",
            ReviewEdit::InsertPage { .. } => "InsertPage",
            ReviewEdit::Hide { .. } => "Hide",
            ReviewEdit::AsProposed { .. } => "AsProposed",
        })
    }
}

impl ReviewEdit {
    /// The photo it puts somewhere, and where.
    pub fn brings(&self) -> Option<(Uuid, ReviewPage, usize)> {
        match *self {
            ReviewEdit::Photo {
                page, field, with, ..
            } => Some((with, page, field)),
            _ => None,
        }
    }

    /// The same with the photo it puts somewhere under the id the review knows it by.
    pub(super) fn bringing(mut self, known: Uuid) -> ReviewEdit {
        if let ReviewEdit::Photo { with, .. } = &mut self {
            *with = known;
        }
        self
    }
}

/// What can be done with a page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageActions {
    /// Whether there is another cut for as many photos.
    pub other_cut: bool,
    /// And another colour for its chapter or the cover.
    pub other_colour: bool,
    /// Whether it is as it was made; `None` if nobody knows that.
    pub as_proposed: Option<bool>,
    /// Whether it can go.
    pub remove: bool,
}

/// `proposed` is the review as it was made, if that is known.
pub fn page_actions(review: &Review, proposed: Option<&Review>, page: ReviewPage) -> PageActions {
    if !review.pages().contains(&page) {
        return PageActions::default();
    }
    let cut = match page {
        ReviewPage::Photos(chapter, page) => Some(review.chapters[chapter].pages[page].cut),
        _ => None,
    };
    PageActions {
        other_cut: cut.is_some_and(|cut| Cut::of(cut.count()).len() > 1),
        other_colour: Coloured::of(page).is_some_and(|of| of.next(review).is_some()),
        as_proposed: proposed.and_then(|proposed| is_as_proposed(review, proposed, page)),
        remove: review.can_remove(page),
    }
}

/// Changes a review; if that fails, nothing of it. `proposed` is the review as it was made.
/// Without `told` it is [`ReviewEditError::NotTold`] if a page gets other photos, or a
/// chapter other pages: all else tells nothing anew.
///
/// Where the photos of a page change, its cut is chosen again, unless the user chose it; a
/// cut of theirs goes only when the number of photos changes, and until then each photo
/// stands in the very field it was put in. The same holds for the colour of the cover and of
/// a chapter and their large photo. What stands below the photos is told anew for the whole
/// chapter, as each tour counts on one page only.
pub fn apply_review(
    review: &mut Review,
    proposed: &Review,
    told: Option<&ReviewTold>,
    edit: ReviewEdit,
) -> Result<(), ReviewEditError> {
    let mut old = review.clone();
    number_pages(&mut old);
    let mut new = old.clone();
    let restored = match edit {
        ReviewEdit::AsProposed { page } => Some(page),
        _ => None,
    };
    let moved = change(&mut new, proposed, edit)?;
    if new == old {
        return Ok(());
    }
    let recoloured = recoloured(&new, &old, proposed, restored);
    // So that each of its pages is at the same place as now.
    moved.repeat(&mut old);
    for chapter in 0..new.chapters.len() {
        let has_moved = moved.chapter() == Some(chapter);
        renew_chapter(&mut new, &old, proposed, told, chapter, has_moved)?;
    }
    // After the cuts, for a photo in a large field counts more.
    choose_colours_of(&mut new, &recoloured);
    forget_unwanted(&mut new, proposed);
    *review = new;
    Ok(())
}

/// Does the change but for what is chosen and told anew after it.
fn change(
    review: &mut Review,
    proposed: &Review,
    edit: ReviewEdit,
) -> Result<Moved, ReviewEditError> {
    use ReviewEditError::{Changed, NoOther, NotHere};
    // Without a letter it is none.
    let written = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
    match edit {
        ReviewEdit::Title(text) => {
            let text = written(Some(text));
            review.cover.title = text.unwrap_or_else(|| proposed.cover.title.clone());
        }
        ReviewEdit::Below(text) => review.cover.below = text,
        ReviewEdit::ChapterTitle { chapter, title } => {
            let chapter = review.chapters.get_mut(chapter).ok_or(NotHere)?;
            chapter.own_title = written(title);
        }
        ReviewEdit::ChapterText { chapter, text } => {
            let chapter = review.chapters.get_mut(chapter);
            let chapter = chapter.filter(|chapter| !chapter.month).ok_or(NotHere)?;
            chapter.own_text = text;
        }
        ReviewEdit::Place {
            chapter,
            page,
            place,
        } => page_of(review, chapter, page)?.own_place = place,
        ReviewEdit::Photo {
            page,
            field,
            with,
            seen,
        } => {
            if !review.photos.contains_key(&with) || !review.pages().contains(&page) {
                return Err(NotHere);
            }
            if *field_of(review, page, field)? != seen {
                return Err(Changed);
            }
            put(review, page, field, with)?;
        }
        ReviewEdit::LeaveOut {
            chapter,
            page,
            field,
            seen,
        } => {
            let on = page_of(review, chapter, page)?;
            if on.photos.get(field) != Some(&seen) {
                return Err(Changed);
            }
            match on.photos.len() {
                1 => on.photos[0] = None,
                _ => drop(on.photos.remove(field)),
            }
            any_cut(on);
        }
        ReviewEdit::Crop { photo, crop } => {
            let is_part = |crop: &Crop| [crop.x, crop.y].iter().all(|v| (0.0..=1.0).contains(v));
            if !crop.as_ref().is_none_or(is_part) {
                return Err(ReviewEditError::Crop);
            }
            review.place_of(photo).ok_or(Changed)?;
            review.photos.get_mut(&photo).ok_or(Changed)?.crop = crop;
        }
        ReviewEdit::Count {
            chapter,
            page,
            count,
        } => {
            page_of(review, chapter, page)?;
            if !(1..=MOST).contains(&count) {
                return Err(NotHere);
            }
            let on = &mut review.chapters[chapter].pages[page];
            drop_lightest(&review.photos, &mut on.photos, count);
            on.photos.resize(count, None);
            any_cut(on);
            fill(review, chapter, page)?;
        }
        ReviewEdit::NextCut { chapter, page } => {
            page_of(review, chapter, page)?;
            if !next_cut(review, chapter, page) {
                return Err(NoOther);
            }
            review.chapters[chapter].pages[page].cut_picked = true;
        }
        ReviewEdit::NextColour { page } => {
            let of = Coloured::of(page).filter(|_| review.pages().contains(&page));
            let of = of.ok_or(NotHere)?;
            let next = of.next(review).ok_or(NoOther)?;
            of.set(review, next, true);
        }
        ReviewEdit::RemovePage { chapter, page } => {
            if !review.can_remove(ReviewPage::Photos(chapter, page)) {
                return Err(NotHere);
            }
            review.chapters[chapter].pages.remove(page);
            return Ok(Moved::Out(chapter, page));
        }
        ReviewEdit::InsertPage { chapter, after } => {
            let at = after.map_or(0, |after| after + 1);
            insert_page(review, chapter, at)?;
            return Ok(Moved::In(chapter, at));
        }
        ReviewEdit::Hide { page, hidden } => {
            if !review.optional_pages().contains(&page) {
                return Err(NotHere);
            }
            match hidden {
                true => review.hidden.insert(page),
                false => review.hidden.remove(&page),
            };
        }
        ReviewEdit::AsProposed { page } => put_back(review, proposed, page)?,
    }
    Ok(Moved::None)
}

#[cfg(test)]
pub(super) mod tests;
