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

/// The recordings of the days of a review that are away, as `input` has them: told anew
/// without their values, it would tell none of them. `outline` is its list.
pub fn recordings_away(outline: &Outline, input: &ReviewInput) -> Vec<Uuid> {
    let away = away_of(&printed(outline), input);
    away.into_iter().map(|one| one.id).collect()
}

/// What a review that was stored without its [`ReviewTold`] is told from by now. `outline` is
/// its list, which is as it was; of the year all may be gone that is not there any more.
///
/// Where photos are away their days stay with what was recorded on them. Nobody knows the
/// places of these photos then, nor for sure those of a day with a recording that is away: a
/// page with one of them gets none.
pub fn told_anew(
    review: &Review,
    outline: &Outline,
    input: &ReviewInput,
    ground: &dyn Ground,
) -> ToldAnew {
    let ids = printed(outline);
    let recordings = away_of(&ids, input);
    let photos = input.away.photos.iter().map(|photo| photo.id);
    let mut photos: HashSet<Uuid> = photos.filter(|id| ids.contains(id)).collect();
    let Gathered {
        input,
        outline,
        named,
    } = Gathered::from(outline, &input.with_photos_away(), ground);
    let mut told = told_of(review, &outline, &input, &named);
    let is_whole = recordings.is_empty() && photos.is_empty();
    // What was taken on a recording that is away is as if nobody had recorded it: a photo from
    // the air would be of the peak below.
    photos.extend(recordings.iter().flat_map(|one| &one.photos));
    for day in told.chapters.iter_mut().flat_map(|of| &mut of.days) {
        let mut recorded = recordings.iter();
        // Nobody knows either whether others of that day are from there.
        let is_recorded =
            recorded.any(|one| (one.start.date()..=one.end.date()).contains(&day.date));
        for photo in &mut day.photos {
            photo.is_away = is_recorded || photos.contains(&photo.id);
        }
        day.is_in_part = day.photos.iter().any(|photo| photo.is_away);
    }
    ToldAnew { told, is_whole }
}

/// All that is on the days of a list that are in the book, photos and recordings.
fn printed(outline: &Outline) -> HashSet<Uuid> {
    let printed = without_photos(outline);
    let chapters = printed.chapters.iter().filter(|chapter| chapter.ticked);
    let days = chapters.flat_map(|chapter| &chapter.days);
    let ids = days.filter(|day| day.ticked).flat_map(OutlineDay::ids);
    ids.copied().collect()
}

fn away_of<'a>(ids: &HashSet<Uuid>, input: &'a ReviewInput) -> Vec<&'a AwayRecording> {
    let recordings = input.away.recordings.iter();
    recordings.filter(|one| ids.contains(&one.id)).collect()
}
