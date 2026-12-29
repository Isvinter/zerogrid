use image::RgbImage;
use uuid::Uuid;

use super::super::book::tests::{empty, photo};
use super::*;
use crate::calendar::Cut;
use crate::picture::encode;

const RED: [u8; 3] = [200, 40, 40];
const BLUE: [u8; 3] = [40, 90, 200];
const GREEN: [u8; 3] = [50, 160, 60];
const YELLOW: [u8; 3] = [220, 190, 40];
const VIOLET: [u8; 3] = [140, 40, 190];
const GREY: [u8; 3] = [128, 128, 128];

/// The tones of a picture with stripes of these colours, so many percent wide.
fn tones_of(stripes: &[([u8; 3], u32)]) -> Vec<[u8; 3]> {
    let columns: Vec<[u8; 3]> = stripes
        .iter()
        .flat_map(|&(colour, share)| std::iter::repeat_n(colour, 4 * share as usize))
        .collect();
    assert_eq!(columns.len(), 400);
    let image = RgbImage::from_fn(400, 300, |x, _| columns[x as usize].into());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.jpg");
    std::fs::write(&file, encode(&image, 92).unwrap()).unwrap();
    tones(&file).unwrap()
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 14)
}

/// A number that looks random, from 0 to `below`.
fn dice(state: &mut u64, below: u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) % below
}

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

#[test]
fn a_photo_gives_its_strong_colours_the_strongest_first() {
    let found = tones_of(&[(GREY, 40), (BLUE, 35), (RED, 15), (GREEN, 10)]);
    assert_eq!(found.len(), 3, "{found:?}");
    for (found, painted) in found.iter().zip([BLUE, RED, GREEN]) {
        assert!(near(*found, painted), "{found:?} {painted:?}");
    }
}

#[test]
fn there_are_at_most_four_and_all_are_clearly_different() {
    let five = [
        (RED, 30),
        (BLUE, 25),
        (GREEN, 20),
        (YELLOW, 15),
        (VIOLET, 10),
    ];
    let found = tones_of(&five);
    assert_eq!(found.len(), 4, "{found:?}");
    // A second blue is none of its own.
    let found = tones_of(&[(BLUE, 60), ([40, 110, 200], 30), (RED, 10)]);
    assert_eq!(found.len(), 2, "{found:?}");
    for (i, a) in found.iter().enumerate() {
        assert!(found[i + 1..].iter().all(|b| apart(muted(*a), muted(*b))));
    }
}

#[test]
fn a_photo_without_colour_gives_none() {
    let grey = [(GREY, 50), ([20, 20, 22], 30), ([240, 240, 240], 20)];
    assert_eq!(tones_of(&grey), [[0; 3]; 0]);
}

#[test]
fn writing_on_any_strip_can_be_read() {
    let mut state = 5;
    let rolled = (0..1000).map(|_| [(); 3].map(|()| dice(&mut state, 256) as u8));
    // Yellow is the lightest of all.
    let strips = rolled
        .chain([[255, 255, 0], [255, 0, 0], [0; 3], [255; 3]])
        .map(muted);
    for strip in strips.chain([ANTHRACITE]) {
        let Inks { white, soft, warm } = inks(strip);
        for ink in [white, soft, warm] {
            let contrast = contrast(ink, strip);
            assert!(contrast >= 4.5, "{ink:?} on {strip:?}: {contrast}");
        }
        let (most, least) = (strip.iter().max().unwrap(), strip.iter().min().unwrap());
        let (most, least) = (f64::from(*most) / 255.0, f64::from(*least) / 255.0);
        if strip != ANTHRACITE {
            assert!(((most + least) / 2.0 - 0.24).abs() < 0.005, "{strip:?}");
        }
        assert!((most - least) / (most + least) < 0.43, "{strip:?}");
    }
}

#[test]
fn a_strip_has_the_hue_of_its_tone() {
    for tone in [RED, BLUE, GREEN, YELLOW, VIOLET, [90, 80, 75]] {
        let (of_tone, of_strip) = (hsv(tone).0, hsv(muted(tone)).0);
        assert!(between(of_tone, of_strip) < 3.0, "{of_tone} {of_strip}");
        assert!(hue_of_strip(muted(tone)).is_some());
    }
    assert_eq!(hue_of_strip(ANTHRACITE), None);
    assert_eq!(muted(GREY), ANTHRACITE);
    // As in the sample the user chose from: hue 210, saturation 42 %.
    assert_eq!(muted([0, 128, 255]), [35, 61, 87]);
}

/// A calendar with a photo of these tones on the cover and on each sheet.
fn coloured(tones: &[&[[u8; 3]]]) -> Calendar {
    let mut calendar = empty((2028, 1));
    for (at, tones) in tones.iter().enumerate() {
        let mut photo = photo((400, 300), &[]);
        photo.tones = tones.to_vec();
        match at {
            0 => calendar.cover.photo = Some(calendar.add(photo)),
            _ => drop(calendar.put(at - 1, Cut::One, vec![photo])),
        }
    }
    calendar
}

#[test]
fn two_sheets_in_a_row_differ() {
    let bluish = [40, 110, 200];
    let mut calendar = coloured(&[
        &[BLUE, RED],
        &[BLUE, GREEN],
        &[BLUE],
        &[bluish, YELLOW],
        &[bluish],
        &[],
    ]);
    choose_colours(&mut calendar);
    assert_eq!(calendar.cover.colour, muted(BLUE));
    let colours: Vec<_> = calendar.sheets.iter().map(|sheet| sheet.colour).collect();
    let expected = [muted(GREEN), muted(BLUE), muted(YELLOW), muted(bluish)];
    assert_eq!(colours[..4], expected);
    // Without a colour, and without a photo.
    assert!(colours[4..].iter().all(|colour| *colour == ANTHRACITE));
    // Without another colour there is always anthracite.
    let mut calendar = coloured(&[&[BLUE], &[bluish], &[BLUE]]);
    choose_colours(&mut calendar);
    assert_eq!(calendar.sheets[0].colour, ANTHRACITE);
    assert_eq!(calendar.sheets[1].colour, muted(BLUE));
}

#[test]
fn the_largest_photo_gives_the_colour() {
    let mut calendar = empty((2028, 1));
    let of = |tones: &[[u8; 3]]| {
        let mut photo = photo((400, 300), &[]);
        photo.tones = tones.to_vec();
        photo
    };
    let photos = vec![of(&[GREEN, YELLOW]), of(&[RED, [60, 170, 70], VIOLET])];
    calendar.put(0, Cut::TwoRight, photos);
    let expected = [GREEN, YELLOW, RED, VIOLET].map(muted);
    let colours = colours_of(&calendar, Page::Month(0));
    // Those of the first photo, what is new in the second, and anthracite.
    assert_eq!(colours[..4], expected);
    assert_eq!(colours[4..], [ANTHRACITE]);
    assert_eq!(colours_of(&calendar, Page::Cover), [ANTHRACITE]);
    assert_eq!(colours_of(&calendar, Page::Month(20)), [ANTHRACITE]);
    choose_colours(&mut calendar);
    assert_eq!(calendar.sheets[0].colour, muted(GREEN));
    // A photo that is not there any more is passed over.
    calendar.sheets[0].photos[0] = Some(Uuid::nil());
    assert_eq!(colours_of(&calendar, Page::Month(0))[0], muted(RED));
}
