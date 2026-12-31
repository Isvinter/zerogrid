//! The colours of a review, out of its photos.

use uuid::Uuid;

use super::{Review, ReviewPage};
use crate::calendar::colour::{ANTHRACITE, apart, best_together, colours_from};

/// Gives the cover and every chapter a colour, dark enough for white writing, so that
/// each differs from the one before.
pub fn choose_review_colours(review: &mut Review) {
    let mut choices = vec![choices(review, [ReviewPage::Cover])];
    choices.extend((0..review.chapters.len()).map(|chapter| {
        // The photo at the beginning says more than those behind it.
        let mut pages =
            (0..review.chapters[chapter].pages.len()).map(|page| ReviewPage::Photos(chapter, page));
        let first = pages.find(|page| {
            let fields = review.fields_on(*page);
            fields.iter().any(|(_, photo)| photo.is_some())
        });
        let pages = [ReviewPage::Opener(chapter)].into_iter().chain(first);
        self::choices(review, pages)
    }));
    let mut colours = best_together(&choices).into_iter();
    review.cover.colour = colours.next().unwrap_or(ANTHRACITE);
    for (chapter, colour) in review.chapters.iter_mut().zip(colours) {
        chapter.colour = colour;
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
