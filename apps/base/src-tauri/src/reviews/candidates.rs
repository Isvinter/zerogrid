//! Which photos there are for a page of a finished review.

use std::collections::{BTreeSet, HashMap};

use core_book::calendar::Sources as From;
use core_book::review::{Review, ReviewEditError, ReviewPage};
use serde::Serialize;
use uuid::Uuid;

use super::gathered::Sources;
use super::{Reviews, failed, pages};
use crate::books::owner_of;
use crate::error::CommandResult;
use crate::library::pick::{OfDays, OfReview};
use crate::page_photos::{Candidate, Offered};

/// What can be put on a page, for the page of Base to choose from.
#[derive(Serialize)]
pub struct Candidates {
    /// Of the photos the book has: those kept for this chapter or standing in it; for the
    /// cover and the page of numbers all. By date; those without one at the end.
    kept: Vec<Candidate<ReviewPage>>,
    /// The other photos of the days of the chapter. By date. None for the cover and the page
    /// of numbers.
    chapter: Vec<Candidate<ReviewPage>>,
    /// The folders the book is from that are not connected; their photos are missing in
    /// `chapter`.
    away: Vec<Uuid>,
    /// A code if nobody can tell which photos are none for it: then there are only those
    /// that stand on a page.
    unread: Option<&'static str>,
}

impl Reviews {
    /// The photos for a page. Searching the library takes a moment, so nobody has to wait
    /// for it meanwhile.
    pub(super) fn candidates(
        &self,
        from: &Sources,
        id: Uuid,
        page: ReviewPage,
    ) -> CommandResult<Candidates> {
        self.candidates_while(from, id, page, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn candidates_while(
        &self,
        from: &Sources,
        id: Uuid,
        page: ReviewPage,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Candidates> {
        let scope = from.scope();
        let review = self.changeable_book(scope, id)?;
        let chapter = match page {
            _ if !review.pages().contains(&page) => None,
            ReviewPage::Cover | ReviewPage::Numbers => Some(None),
            ReviewPage::Opener(chapter) | ReviewPage::Photos(chapter, _) => Some(Some(chapter)),
            ReviewPage::Map | ReviewPage::Closing => None,
        };
        let chapter = chapter.ok_or_else(|| failed(ReviewEditError::NotHere.into()))?;
        let places = places_in(&review);
        let kept = review.photos.iter().filter(|(photo, known)| {
            let stands = |chapter| places.get(photo).is_some_and(|(on, _)| is_in(*on, chapter));
            chapter.is_none_or(|chapter| known.months.contains(&chapter) || stands(chapter))
        });
        let kept: BTreeSet<Uuid> = kept.map(|(photo, _)| *photo).collect();
        let found = self.of_days(from, &review, chapter);
        meanwhile();
        self.is_still_open(from, scope, id)?;
        let (of_days, unread) = match found {
            Ok(of_days) => (of_days, None),
            // What nobody can tell is not offered, unless it is on a page.
            Err(error) => {
                let nothing = OfDays {
                    out: review.photos.keys().copied().collect(),
                    ..OfDays::default()
                };
                (nothing, Some(error.code))
            }
        };
        let offered = Offered {
            id,
            scheme: pages::SCHEME,
            photos: &review.photos,
            places,
            out: of_days.out,
        };
        Ok(Candidates {
            chapter: offered.others(of_days.photos, &kept),
            kept: offered.kept(&kept),
            away: of_days.away,
            unread,
        })
    }

    /// The photos of the days a chapter has in its list, without a day that is not ticked;
    /// and which of these and of those of the book are none for it. The book may be older
    /// than the question, and the words of a photo younger than it.
    fn of_days(
        &self,
        from: &Sources,
        review: &Review,
        chapter: Option<usize>,
    ) -> CommandResult<OfDays> {
        let state = self.state(from.scope(), review.id)?;
        let done = self.store.done(review.id).map_err(failed)?.photos;
        let list = self.store.outline(review.id).map_err(failed)?.outline;
        let of_list = chapter.and_then(|chapter| {
            let number = review.number_of(chapter);
            list.chapters.get(number - 1)
        });
        let days = of_list.into_iter().flat_map(|chapter| &chapter.days);
        let days = days.filter(|day| day.ticked).flat_map(|day| &day.photos);
        let all_days = list.chapters.iter().flat_map(|chapter| &chapter.days);
        let of = From {
            tours: state.asked.tours,
            folders: state.asked.folders,
        };
        let of_review = OfReview {
            known: review.photos.keys().copied().collect(),
            listed: all_days.flat_map(|day| &day.photos).copied().collect(),
            wanted: days.copied().collect(),
            without: list.without.iter().copied().collect(),
            done,
        };
        let of = (owner_of(from.scope())?, &of);
        let photos = from.photos;
        photos.of_days(from.app, of, &of_review, from.zone)
    }
}

/// Where the photos of a book stand.
fn places_in(review: &Review) -> HashMap<Uuid, (ReviewPage, usize)> {
    let mut places = HashMap::new();
    for page in review.pages() {
        for (field, (_, photo)) in review.fields_on(page).into_iter().enumerate() {
            places.extend(photo.map(|photo| (photo, (page, field))));
        }
    }
    places
}

fn is_in(page: ReviewPage, chapter: usize) -> bool {
    matches!(page, ReviewPage::Opener(of) | ReviewPage::Photos(of, _) if of == chapter)
}
