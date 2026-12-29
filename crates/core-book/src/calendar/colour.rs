//! The colours of the sheets, out of their photos.

use std::path::Path;

use image::imageops;

use super::{Calendar, Page};
use crate::BookError;
use crate::picture::read_copy;

/// For a sheet without a photo, or without a colour that differs from the one
/// before.
pub(super) const ANTHRACITE: [u8; 3] = [0x2b, 0x2e, 0x33];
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
/// Sheets less far from each other, in degrees, look the same.
const ALIKE: f32 = 25.0;

// A strip is dark and muted.
const LIGHTNESS: f32 = 0.24;
const MOST_SATURATION: f32 = 0.42;
/// Of a strip; less than any that comes from a tone.
const GREY: f32 = 0.12;

/// Up to 4 clearly different colours of a copy, the strongest first; none if
/// all of it is grey.
pub fn tones(copy: &Path) -> Result<Vec<[u8; 3]>, BookError> {
    // The shape does not matter, only how much there is of each colour.
    let small = imageops::thumbnail(&read_copy(copy)?, SIDE, SIDE);
    let count = small.pixels().len().max(1) as f32;
    let pixels = small.pixels().filter_map(|pixel| {
        let (hue, saturation, value) = hsv(pixel.0);
        let strength = saturation * value.min(0.8);
        (strength >= FAINT).then_some((hue, strength, pixel.0))
    });
    let mut pixels: Vec<(f32, f32, [u8; 3])> = pixels.collect();

    let mut tones = Vec::new();
    while tones.len() < MOST {
        let around = |hue: f32| {
            let mut near = 0.0;
            let mut all = 0.0;
            let mut mean = [0.0; 3];
            for (_, strength, colour) in pixels.iter().filter(|p| between(p.0, hue) <= REACH) {
                near += 1.0;
                all += strength;
                for (mean, part) in mean.iter_mut().zip(colour) {
                    *mean += strength * f32::from(*part);
                }
            }
            // How strong it is counts more than how much there is of it.
            let score = if near > 0.0 {
                all / near * (near / count).sqrt()
            } else {
                0.0
            };
            (score, mean.map(|part| (part / all).round() as u8))
        };
        let hues = (0..36).map(|step| around(10.0 * step as f32));
        let best = hues.reduce(|best, next| if next.0 > best.0 { next } else { best });
        let Some((_, tone)) = best.filter(|(score, _)| *score >= WEAK) else {
            break;
        };
        let hue = hsv(tone).0;
        pixels.retain(|pixel| between(pixel.0, hue) > BESIDE);
        tones.push(tone);
    }
    Ok(tones)
}

/// Gives every page a colour out of its photos, the cover first: the strongest
/// one of the largest photo that differs from the page before.
pub fn choose_colours(calendar: &mut Calendar) {
    let mut before = None;
    for page in calendar.pages() {
        let differs = |colour: &[u8; 3]| before.is_none_or(|before| apart(*colour, before));
        let colour = colours_of(calendar, page).into_iter().find(differs);
        let colour = colour.unwrap_or(ANTHRACITE);
        before = Some(colour);
        match page {
            Page::Cover => calendar.cover.colour = colour,
            Page::Month(sheet) => calendar.sheets[sheet].colour = colour,
        }
    }
}

/// The colours a page can have: those of its photos, the largest first, and
/// last anthracite.
pub fn colours_of(calendar: &Calendar, page: Page) -> Vec<[u8; 3]> {
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for (_, photo) in calendar.photos_on(page) {
        for colour in photo.tones.iter().map(|tone| muted(*tone)) {
            if colours.iter().all(|other| apart(colour, *other)) {
                colours.push(colour);
            }
        }
    }
    colours.push(ANTHRACITE);
    colours
}

/// Whether two colours of strips are clearly different.
fn apart(a: [u8; 3], b: [u8; 3]) -> bool {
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
pub(super) struct Inks {
    pub(super) white: [u8; 3],
    /// Paler, without transparency, as not every print shop takes that.
    pub(super) soft: [u8; 3],
    pub(super) warm: [u8; 3],
}

pub(super) fn inks(colour: [u8; 3]) -> Inks {
    let soft = |part: u8| (255.0 * SOFT + f32::from(part) * (1.0 - SOFT)).round() as u8;
    Inks {
        white: [255; 3],
        soft: colour.map(soft),
        warm: WARM,
    }
}

/// As "#rrggbb".
pub(super) fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests;
