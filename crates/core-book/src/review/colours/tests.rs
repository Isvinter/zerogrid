use super::*;
use crate::calendar::colour::inks;
use crate::review::ReviewKind;
use crate::review::book::tests::sample;
use crate::review::tables::{BLUE, DARK, GREY, GROUND};

const RED: [u8; 3] = [200, 40, 30];
const GREEN: [u8; 3] = [40, 160, 60];
const SKY: [u8; 3] = [60, 110, 200];

fn luminance(colour: [u8; 3]) -> f64 {
    let [r, g, b] = colour.map(|part| {
        let part = f64::from(part) / 255.0;
        match part <= 0.04045 {
            true => part / 12.92,
            false => ((part + 0.055) / 1.055).powf(2.4),
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The sample with these tones in the photo that opens each chapter, or in the first of
/// its first page.
fn toned(cover: &[[u8; 3]], chapters: [&[[u8; 3]]; 4]) -> Review {
    let mut review = sample(ReviewKind::Mixed);
    let mut tone = |photo: Option<Uuid>, tones: &[[u8; 3]]| {
        if let Some(photo) = photo {
            review.photos.get_mut(&photo).unwrap().tones = tones.to_vec();
        }
    };
    tone(review.cover.photo, cover);
    for (chapter, tones) in review.chapters.iter().zip(chapters) {
        let first = || chapter.pages.first().and_then(|page| page.photos[0]);
        tone(chapter.opener.or_else(first), tones);
    }
    choose_review_colours(&mut review);
    review
}

fn colours(review: &Review) -> Vec<[u8; 3]> {
    let chapters = review.chapters.iter().map(|chapter| chapter.colour);
    [review.cover.colour].into_iter().chain(chapters).collect()
}

#[test]
fn a_chapter_has_the_colour_of_its_large_photo() {
    let of = |tone: [u8; 3]| colours_from([tone])[0];
    let review = toned(&[RED], [&[SKY], &[GREEN], &[], &[RED]]);
    let expected = [of(RED), of(SKY), of(GREEN), ANTHRACITE, of(RED)];
    assert_eq!(colours(&review), expected);
    // It differs from the one before.
    let review = toned(&[RED], [&[SKY, RED], &[SKY, GREEN], &[], &[]]);
    assert_eq!(colours(&review)[..3], [of(RED), of(SKY), of(GREEN)]);
}

#[test]
fn the_photo_at_the_beginning_counts_more_than_those_behind_it() {
    let mut review = sample(ReviewKind::Outdoor);
    review.chapters.truncate(1);
    let set = |review: &mut Review, id: Option<Uuid>, tone| {
        review.photos.get_mut(&id.unwrap()).unwrap().tones = vec![tone];
    };
    let (opener, next) = (
        review.chapters[0].opener,
        review.chapters[0].pages[0].photos[0],
    );
    // A weak tint against a strong colour.
    let tint = [200, 210, 222];
    set(&mut review, opener, tint);
    set(&mut review, next, RED);
    choose_review_colours(&mut review);
    assert_eq!(review.chapters[0].colour, colours_from([tint])[0]);
    review
        .photos
        .get_mut(&opener.unwrap())
        .unwrap()
        .tones
        .clear();
    choose_review_colours(&mut review);
    assert_eq!(review.chapters[0].colour, colours_from([RED])[0]);
}

#[test]
fn a_chapter_without_a_photo_on_its_first_page_has_the_colour_of_the_next() {
    let mut review = sample(ReviewKind::Outdoor);
    let at = review
        .chapters
        .iter()
        .position(|c| c.pages.len() > 1)
        .unwrap();
    review.chapters.swap(0, at);
    review.chapters.truncate(1);
    let chapter = &mut review.chapters[0];
    chapter.opener = None;
    chapter.pages[0]
        .photos
        .iter_mut()
        .for_each(|photo| *photo = None);
    let photo = chapter.pages[1].photos.iter().flatten().next().copied();
    review.photos.get_mut(&photo.unwrap()).unwrap().tones = vec![RED];
    choose_review_colours(&mut review);
    assert_eq!(review.chapters[0].colour, colours_from([RED])[0]);
}

#[test]
fn all_writing_stands_out_whatever_the_photos_show() {
    let mut seed = 7_u32;
    let mut roll = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    let mut least = f64::MAX;
    for _ in 0..200 {
        let tones: [[u8; 3]; 5] = std::array::from_fn(|_| std::array::from_fn(|_| roll()));
        let [cover, chapters @ ..] = &tones;
        let chapters = std::array::from_fn(|at| std::slice::from_ref(&chapters[at]));
        for colour in colours(&toned(&[*cover], chapters)) {
            let inks = inks(colour);
            for ink in [inks.white, inks.soft] {
                least = least.min(contrast(ink, colour));
            }
        }
    }
    assert!(least >= 4.5, "{least}");
    for ink in [BLUE, DARK, GREY] {
        let contrast = contrast(ink, GROUND);
        assert!(contrast >= 4.5, "{ink:?}: {contrast}");
    }
}

#[test]
fn many_chapters_have_their_colours_too() {
    let mut review = sample(ReviewKind::Mixed);
    let chapters = review.chapters.clone();
    review.chapters = chapters.iter().cycle().take(40).cloned().collect();
    for photo in review.photos.values_mut() {
        photo.tones = vec![RED, GREEN];
    }
    choose_review_colours(&mut review);
    let colours = colours(&review);
    let near = colours.windows(2).filter(|two| !apart(two[0], two[1]));
    assert_eq!(near.count(), 0);
}
