//! The colours of a review, out of its photos.

use uuid::Uuid;

use super::{Review, ReviewPage};
use crate::calendar::colour::{ANTHRACITE, apart, best_together, colours_from};

/// What has a colour of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Coloured {
    Cover,
    Chapter(usize),
}

impl Coloured {
    /// Whose colour a page has; `None` for one that looks the same in every review.
    pub(super) fn of(page: ReviewPage) -> Option<Coloured> {
        match page {
            ReviewPage::Cover => Some(Coloured::Cover),
            ReviewPage::Opener(chapter) | ReviewPage::Photos(chapter, _) => {
                Some(Coloured::Chapter(chapter))
            }
            ReviewPage::Numbers | ReviewPage::Map | ReviewPage::Closing => None,
        }
    }

    /// The colour, and whether the user chose it. `None` for a chapter there is not.
    pub(super) fn colour(self, review: &Review) -> Option<([u8; 3], bool)> {
        match self {
            Coloured::Cover => Some((review.cover.colour, review.cover.picked)),
            Coloured::Chapter(chapter) => {
                let chapter = review.chapters.get(chapter)?;
                Some((chapter.colour, chapter.picked))
            }
        }
    }

    pub(super) fn set(self, review: &mut Review, colour: [u8; 3], picked: bool) {
        match self {
            Coloured::Cover => (review.cover.colour, review.cover.picked) = (colour, picked),
            Coloured::Chapter(chapter) => {
                if let Some(chapter) = review.chapters.get_mut(chapter) {
                    (chapter.colour, chapter.picked) = (colour, picked);
                }
            }
        }
    }

    /// The photos it goes with, whatever their order: where others come, it is chosen anew.
    pub(super) fn large_photos(self, review: &Review) -> Vec<Uuid> {
        let Coloured::Chapter(chapter) = self else {
            return Vec::from_iter(review.cover.photo);
        };
        let Some(chapter) = review.chapters.get(chapter) else {
            return Vec::new();
        };
        if let Some(opener) = chapter.opener {
            return vec![opener];
        }
        let first = chapter.first_with_photo().map(|page| &chapter.pages[page]);
        let photos = first.into_iter().flat_map(|page| &page.photos);
        let mut photos: Vec<Uuid> = photos.copied().flatten().collect();
        photos.sort_unstable();
        photos
    }

    /// The next colour of its photos, the first again after the last; `None` if there is no
    /// other one.
    pub(super) fn next(self, review: &Review) -> Option<[u8; 3]> {
        let (now, _) = self.colour(review)?;
        let all = self.choices(review);
        let at = all.iter().position(|one| *one == now);
        let next = all[at.map_or(0, |at| (at + 1) % all.len())];
        (next != now).then_some(next)
    }

    fn choices(self, review: &Review) -> Vec<[u8; 3]> {
        let Coloured::Chapter(at) = self else {
            return choices(review, [ReviewPage::Cover]);
        };
        // The photo at the beginning says more than those behind it.
        let first = review.chapters.get(at);
        let first = first.and_then(|chapter| chapter.first_with_photo());
        let first = first.map(|page| ReviewPage::Photos(at, page));
        choices(review, [ReviewPage::Opener(at)].into_iter().chain(first))
    }
}

/// Gives the cover and every chapter a colour, dark enough for white writing, so that
/// each differs from the one before.
pub fn choose_review_colours(review: &mut Review) {
    choose(review, |_| true);
}

/// The same for some only: the others keep theirs, and those chosen go with them.
pub(super) fn choose_colours_of(review: &mut Review, some: &[Coloured]) {
    if !some.is_empty() {
        choose(review, |of| some.contains(&of));
    }
}

fn choose(review: &mut Review, is_new: impl Fn(Coloured) -> bool) {
    let all = (0..review.chapters.len()).map(Coloured::Chapter);
    let all: Vec<Coloured> = [Coloured::Cover].into_iter().chain(all).collect();
    let choices = all.iter().map(|of| match of.colour(review) {
        Some((colour, _)) if !is_new(*of) => vec![colour],
        _ => of.choices(review),
    });
    let choices: Vec<Vec<[u8; 3]>> = choices.collect();
    let chosen = all.into_iter().zip(best_together(&choices));
    for (of, colour) in chosen.filter(|(of, _)| is_new(*of)) {
        of.set(review, colour, false);
    }
}

/// The colours of the photos on some pages, one photo after the other, and last
/// anthracite.
fn choices(review: &Review, pages: impl IntoIterator<Item = ReviewPage>) -> Vec<[u8; 3]> {
    let fields = pages.into_iter().flat_map(|page| review.fields_on(page));
    let photos: Vec<Uuid> = fields.filter_map(|(_, photo)| photo).collect();
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for photo in photos.iter().filter_map(|id| review.photos.get(id)) {
        for colour in colours_from(photo.tones.iter().copied()) {
            if colour != ANTHRACITE && colours.iter().all(|other| apart(colour, *other)) {
                colours.push(colour);
            }
        }
    }
    colours.push(ANTHRACITE);
    colours
}

#[cfg(test)]
mod tests;
