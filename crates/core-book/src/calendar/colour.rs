//! The colours of the sheets, out of their photos.

use std::path::Path;

use image::{RgbImage, imageops};

use super::{Calendar, Page};
use crate::BookError;
use crate::picture::read_copy;

/// For a sheet without a photo, or without a colour that differs from the one
/// before.
pub(crate) const ANTHRACITE: [u8; 3] = [0x2b, 0x2e, 0x33];
/// Sundays, holidays and dots.
const WARM: [u8; 3] = [0xff, 0xc2, 0x7a];
/// How much of white there is in the ink for all that is less important.
const SOFT: f32 = 0.69;

/// The most tones of a photo.
const MOST: usize = 4;
/// The side a photo is made small to, to look for its colours.
const SIDE: u32 = 64;
/// Colours of a photo that belong together are at most this far from their
/// middle, in degrees.
const REACH: f32 = 15.0;
/// So far from a tone there is no other one of the same photo.
const BESIDE: f32 = 30.0;
/// Below this, a pixel is grey, or so dark that its hue is only noise.
const FAINT: f32 = 0.1;
/// Below this, a tone is too weak or too small to name it. A strong one on a
/// hundredth of the photo has as much.
const WEAK: f32 = 0.05;
/// A pixel this strong has a tint, as the sky over snow. Grey as a camera makes
/// it in lamp light is below.
const TINTED: f32 = 0.04;
/// The least share of a photo a tint needs. Where two strong colours meet there
/// is a little of all between them.
const BROAD: f32 = 0.1;

/// What a colour needs at least to be a tone.
struct Least {
    /// How strong a pixel is that counts.
    pixel: f32,
    score: f32,
    /// How much of the photo it is.
    share: f32,
}

const STRONG: Least = Least {
    pixel: FAINT,
    score: WEAK,
    share: 0.0,
};
const TINT: Least = Least {
    pixel: TINTED,
    score: 0.0,
    share: BROAD,
};

/// Sheets less far from each other, in degrees, look the same.
const ALIKE: f32 = 25.0;

// What a page costs, beside the place of its colour among those it can have.
// Each is more than all smaller ones of a year together.
/// For one in anthracite.
const GREY_PAGE: u32 = 1_000;
/// For two in a row.
const GREY_PAIR: u32 = 100_000;
/// For two in a row that look the same: never, as there is always anthracite.
const SAME: u32 = 10_000_000;

// A strip is dark and muted.
const LIGHTNESS: f32 = 0.24;
const MOST_SATURATION: f32 = 0.42;
/// Of a strip; less than any that comes from a tone.
const GREY: f32 = 0.12;

/// Up to 4 clearly different colours of a copy: the strong ones, the strongest
/// first, and then weaker tints of large parts. None if all of it is grey.
pub fn tones(copy: &Path) -> Result<Vec<[u8; 3]>, BookError> {
    Ok(tones_of(&read_copy(copy)?))
}

/// The [`tones`] of a copy that is read already.
pub(super) fn tones_of(copy: &RgbImage) -> Vec<[u8; 3]> {
    // The shape does not matter, only how much there is of each colour.
    let small = imageops::thumbnail(copy, SIDE, SIDE);
    let count = small.pixels().len().max(1) as f32;
    let all: Vec<Pixel> = small.pixels().map(|pixel| Pixel::of(pixel.0)).collect();

    let mut tones: Vec<[u8; 3]> = Vec::new();
    for least in [STRONG, TINT] {
        let strong_enough = all.iter().filter(|p| p.strength >= least.pixel);
        let mut pixels: Vec<&Pixel> = strong_enough.collect();
        loop {
            let hues: Vec<f32> = tones.iter().map(|tone| hsv(*tone).0).collect();
            pixels.retain(|p| hues.iter().all(|hue| between(p.hue, *hue) > BESIDE));
            if tones.len() == MOST {
                break;
            }
            let Some(tone) = strongest(&pixels, count, &least) else {
                break;
            };
            tones.push(tone);
        }
    }
    tones
}

struct Pixel {
    hue: f32,
    strength: f32,
    colour: [u8; 3],
}

impl Pixel {
    fn of(colour: [u8; 3]) -> Pixel {
        Pixel {
            hue: hsv(colour).0,
            strength: strength(colour),
            colour,
        }
    }
}

/// How much of a colour a colour is: 0 for black, grey and white.
fn strength(colour: [u8; 3]) -> f32 {
    let (_, saturation, value) = hsv(colour);
    saturation * value.min(0.8)
}

/// The mean of those `pixels` of about one hue that stand out the most, if they
/// are as much as `least` says. `count` are all of the photo.
fn strongest(pixels: &[&Pixel], count: f32, least: &Least) -> Option<[u8; 3]> {
    let around = |hue: f32| {
        let mut near = 0.0;
        let mut all = 0.0;
        let mut mean = [0.0; 3];
        for pixel in pixels.iter().filter(|p| between(p.hue, hue) <= REACH) {
            near += 1.0;
            all += pixel.strength;
            for (mean, part) in mean.iter_mut().zip(pixel.colour) {
                *mean += pixel.strength * f32::from(part);
            }
        }
        if near == 0.0 || near < least.share * count {
            return None;
        }
        // How strong it is counts more than how much there is of it.
        let score = all / near * (near / count).sqrt();
        (score >= least.score).then(|| (score, mean.map(|part| (part / all).round() as u8)))
    };
    let hues = (0..36).filter_map(|step| around(10.0 * step as f32));
    let best = hues.reduce(|best, next| if next.0 > best.0 { next } else { best });
    best.map(|(_, tone)| tone)
}

/// Gives every page a colour out of its photos, for the whole year at once, so
/// that each differs from the page before. Rather than two pages in a row, and
/// rather than one, being anthracite, a page takes one of its later colours.
pub fn choose_colours(calendar: &mut Calendar) {
    let pages: Vec<Page> = calendar.pages().collect();
    choose_colours_of(calendar, &pages);
}

/// The same for some pages only: the others keep theirs, and those chosen go with
/// them.
pub(super) fn choose_colours_of(calendar: &mut Calendar, some: &[Page]) {
    let pages: Vec<Page> = calendar.pages().collect();
    let choices = pages.iter().map(|page| match page {
        page if some.contains(page) => colours_of(calendar, *page),
        Page::Cover => vec![calendar.cover.colour],
        Page::Month(sheet) => vec![calendar.sheets[*sheet].colour],
    });
    let choices: Vec<Vec<[u8; 3]>> = choices.collect();
    for (page, colour) in pages.into_iter().zip(best_together(&choices)) {
        match page {
            Page::Cover => calendar.cover.colour = colour,
            Page::Month(sheet) => calendar.sheets[sheet].colour = colour,
        }
    }
}

/// Of the `choices` of each page, the best first and anthracite last, those that
/// cost least together; of equal ways the one with the better first pages.
pub(crate) fn best_together(choices: &[Vec<[u8; 3]>]) -> Vec<[u8; 3]> {
    // From the last page to the first: for each choice what it costs with the
    // pages behind it, and the choice there.
    let mut ways: Vec<Vec<(u32, usize)>> = Vec::new();
    let mut behind: Option<&Vec<[u8; 3]>> = None;
    for colours in choices.iter().rev() {
        let later = ways.last();
        let way = |(place, &colour): (usize, &[u8; 3])| {
            let own = if colour == ANTHRACITE {
                GREY_PAGE
            } else {
                place as u32
            };
            let next = behind.zip(later).and_then(|(next, later)| {
                let costs = next.iter().zip(later).map(|(&next, (cost, _))| {
                    match (colour == ANTHRACITE, next == ANTHRACITE) {
                        (true, true) => cost + GREY_PAIR,
                        _ if apart(colour, next) => *cost,
                        _ => cost + SAME,
                    }
                });
                costs.zip(0..).min()
            });
            let (cost, next) = next.unwrap_or((0, 0));
            (own + cost, next)
        };
        let of_page = colours.iter().enumerate().map(way).collect();
        ways.push(of_page);
        behind = Some(colours);
    }
    ways.reverse();
    let first = ways
        .first()
        .and_then(|first| first.iter().map(|way| way.0).zip(0..).min());
    let mut at = first.map_or(0, |(_, at)| at);
    let mut chosen = Vec::new();
    for (colours, ways) in choices.iter().zip(&ways) {
        chosen.push(colours[at]);
        at = ways[at].1;
    }
    chosen
}

/// The colours a page can have: the strong ones of its photos, the largest photo
/// first, then their weaker tints, and last anthracite.
pub fn colours_of(calendar: &Calendar, page: Page) -> Vec<[u8; 3]> {
    let photos = calendar.photos_on(page);
    colours_from(photos.flat_map(|(_, photo)| photo.tones.clone()))
}

/// The same out of these tones, the most important first.
pub(crate) fn colours_from(tones: impl IntoIterator<Item = [u8; 3]>) -> Vec<[u8; 3]> {
    let (strong, weak): (Vec<_>, Vec<_>) =
        tones.into_iter().partition(|tone| strength(*tone) >= FAINT);
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for colour in strong.into_iter().chain(weak).map(muted) {
        if colour != ANTHRACITE && colours.iter().all(|other| apart(colour, *other)) {
            colours.push(colour);
        }
    }
    colours.push(ANTHRACITE);
    colours
}

/// Whether two colours of strips are clearly different.
pub(crate) fn apart(a: [u8; 3], b: [u8; 3]) -> bool {
    match (hue_of_strip(a), hue_of_strip(b)) {
        (Some(a), Some(b)) => between(a, b) >= ALIKE,
        (None, None) => false,
        _ => true,
    }
}

/// `None` for anthracite.
fn hue_of_strip(colour: [u8; 3]) -> Option<f32> {
    let [most, least] = ends(colour);
    (most - least >= GREY * (most + least)).then(|| hsv(colour).0)
}

/// The colour of a strip for a tone: with its hue, but dark enough for white
/// writing.
fn muted(tone: [u8; 3]) -> [u8; 3] {
    let (hue, saturation, _) = hsv(tone);
    if saturation == 0.0 {
        return ANTHRACITE;
    }
    let saturation = (0.15 + 0.4 * saturation).min(MOST_SATURATION);
    // From lightness and saturation to red, green and blue.
    let reach = saturation * LIGHTNESS;
    [0.0, 240.0, 120.0].map(|shift| {
        // From 2 at the hue of this part to -1 opposite.
        let at = ((hue + shift) % 360.0 / 60.0 - 3.0).abs() - 1.0;
        let part = LIGHTNESS + reach * (2.0 * at.clamp(0.0, 1.0) - 1.0);
        (255.0 * part).round() as u8
    })
}

/// How far two hues are from each other, in degrees.
fn between(a: f32, b: f32) -> f32 {
    let apart = (a - b).abs() % 360.0;
    apart.min(360.0 - apart)
}

/// The largest and the smallest part, from 0 to 1.
fn ends(colour: [u8; 3]) -> [f32; 2] {
    let [r, g, b] = colour;
    [r.max(g).max(b), r.min(g).min(b)].map(|part| f32::from(part) / 255.0)
}

/// Hue in degrees, saturation and value from 0 to 1.
fn hsv(colour: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = colour.map(|part| f32::from(part) / 255.0);
    let [most, least] = ends(colour);
    let range = most - least;
    if range <= 0.0 {
        return (0.0, 0.0, most);
    }
    let hue = if most == r {
        (g - b) / range
    } else if most == g {
        2.0 + (b - r) / range
    } else {
        4.0 + (r - g) / range
    };
    ((60.0 * hue).rem_euclid(360.0), range / most, most)
}

/// What is written with on a strip.
pub(crate) struct Inks {
    pub(crate) white: [u8; 3],
    /// Paler, without transparency, as not every print shop takes that.
    pub(crate) soft: [u8; 3],
    pub(super) warm: [u8; 3],
}

pub(crate) fn inks(colour: [u8; 3]) -> Inks {
    let soft = |part: u8| (255.0 * SOFT + f32::from(part) * (1.0 - SOFT)).round() as u8;
    Inks {
        white: [255; 3],
        soft: colour.map(soft),
        warm: WARM,
    }
}

/// As "#rrggbb".
pub(crate) fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests;
