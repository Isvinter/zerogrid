//! What a review was told from, if nobody kept it: gathered from the year as it is by now.

use std::collections::HashSet;

use uuid::Uuid;

use super::Gathered;
use crate::review::taken::without_photos;
use crate::review::{
    AwayRecording, Ground, Outline, OutlineDay, Review, ReviewInput, ReviewTold, told_of,
};

/// What [`told_anew`] gathered.
pub struct ToldAnew {
    pub told: ReviewTold,
    /// Whether nothing of its days was away. Only then it is to be kept: else what is away
    /// for a moment would be missing for good.
    pub is_whole: bool,
}

/// What a review that was stored without its [`ReviewTold`] is told from by now. `outline` is
/// its list, which is as it was; of the year all may be gone that is not there any more.
///
/// `None` while the values of its tours are being made, as after an update of Base: without
/// them it would tell none, and in a moment they are there. Where only photos are away their
/// days stay with what was recorded on them, and nobody knows the places of these photos.
pub fn told_anew(
    review: &Review,
    outline: &Outline,
    input: &ReviewInput,
    ground: &dyn Ground,
) -> Option<ToldAnew> {
    let printed = without_photos(outline);
    let chapters = printed.chapters.iter().filter(|chapter| chapter.ticked);
    let days = chapters.flat_map(|chapter| &chapter.days);
    let ids = days.filter(|day| day.ticked).flat_map(OutlineDay::ids);
    let ids: HashSet<&Uuid> = ids.collect();
    let recordings = input.away.recordings.iter();
    let recordings: Vec<&AwayRecording> = recordings.filter(|one| ids.contains(&one.id)).collect();
    if recordings.iter().any(|one| one.is_being_valued()) {
        return None;
    }
    let mut photos = input.away.photos.iter();
    let is_whole = recordings.is_empty() && !photos.any(|photo| ids.contains(&photo.id));
    let Gathered {
        input,
        outline,
        named,
    } = Gathered::from(outline, &input.with_photos_away(), ground);
    Some(ToldAnew {
        told: told_of(review, &outline, &input, &named),
        is_whole,
    })
}
