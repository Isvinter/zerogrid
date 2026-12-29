use image::{Rgb, RgbImage};
use tempfile::TempDir;
use uuid::Uuid;

use super::super::book::tests::{COLOUR, birthday, empty, photo};
use super::*;
use crate::calendar::{Cut, page_fields};
use crate::picture::{Crop, encode};
use crate::render::tests::{from_jpeg, mean_difference, page_box};
use crate::templates::Rect;

mod writing;

/// The colour the photos are drawn in: each has another one, at the edges
/// lighter than in the middle.
fn drawn(at: usize, (w, h): (u32, u32)) -> RgbImage {
    let [r, g, b] = [
        40 + 12 * at as u32 % 200,
        220 - 9 * at as u32 % 200,
        30 * (at as u32 % 7),
    ];
    let edge = |x: u32, y: u32| x.min(w - 1 - x) * 12 < w || y.min(h - 1 - y) * 12 < h;
    RgbImage::from_fn(w, h, |x, y| {
        let more = if edge(x, y) { 25 } else { 0 };
        Rgb([r, g, b].map(|part| (part + more).min(255) as u8))
    })
}

/// A calendar from July with all cuts, and its folder with the copies.
fn sample() -> (Calendar, TempDir) {
    let mut calendar = empty((2027, 7));
    let (wide, tall) = ((400, 300), (300, 400));
    let cuts = (1..=4).flat_map(Cut::of);
    for (sheet, cut) in cuts.enumerate() {
        let sizes = (0..cut.count()).map(|at| if at % 2 == 0 { wide } else { tall });
        let photos = sizes.map(|size| photo(size, &[[0.4, 0.3, 0.2, 0.2]]));
        calendar.put(sheet, *cut, photos.collect());
        calendar.sheets[sheet].colour = [60, 20 + 5 * sheet as u8, 40];
    }
    // The tenth is there; one field is empty, and the last two sheets.
    calendar.sheets[9].photos[2] = None;
    calendar.cover.photo = Some(calendar.add(photo(tall, &[])));
    calendar.own = vec![birthday(1, "Emma", (8, 21)), birthday(2, "Opa", (2, 29))];

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("photos")).unwrap();
    for (at, (id, photo)) in calendar.photos.iter().enumerate() {
        let jpeg = encode(&drawn(at, (photo.width, photo.height)), 95).unwrap();
        std::fs::write(copy_of(&dir, *id), jpeg).unwrap();
    }
    (calendar, dir)
}

fn copy_of(dir: &TempDir, photo: Uuid) -> std::path::PathBuf {
    dir.path().join("photos").join(format!("{photo}.jpg"))
}

fn typeset((calendar, dir): &(Calendar, TempDir), purpose: Purpose) -> Typeset {
    let pages: Vec<Page> = calendar.pages().collect();
    let (dpi, bleed) = purpose.dpi_and_bleed();
    set(calendar, &pages, dir.path(), dpi, bleed).unwrap()
}

/// The pixel of a page with 2 px a mm at a place in mm, from the corner of its
/// bleed.
fn pixel(page: &RgbImage, x: f32, y: f32) -> [u8; 3] {
    page.get_pixel((2.0 * x) as u32, (2.0 * y) as u32).0
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 6)
}

const DPI: f32 = 2.0 * 25.4;

#[test]
fn a_calendar_has_thirteen_pages_in_a4() {
    let (calendar, dir) = sample();
    let pdf = |purpose| calendar_pdf(&calendar, dir.path(), purpose).unwrap();
    let (screen, print) = (pdf(Purpose::Screen), pdf(Purpose::Print));
    for pdf in [&screen, &print] {
        let pages = lopdf::Document::load_mem(pdf).unwrap().get_pages();
        assert_eq!(pages.len(), 13);
    }
    assert_eq!(page_box(&screen, "MediaBox"), Some((297.0, 210.0)));
    assert_eq!(page_box(&print, "MediaBox"), Some((303.0, 216.0)));
    assert_eq!(page_box(&print, "TrimBox"), Some((297.0, 210.0)));
}

#[test]
fn the_same_calendar_gives_the_same_pdf() {
    let (calendar, dir) = sample();
    // `calendar_pdf` forgets what Typst remembers.
    let pdf = || calendar_pdf(&calendar, dir.path(), Purpose::Screen).unwrap();
    let first = pdf();
    assert_eq!(first, pdf());
    let path = dir.path().to_str().unwrap().as_bytes();
    assert!(!first.windows(path.len()).any(|part| part == path));
}

#[test]
fn every_photo_and_the_strip_are_in_their_place() {
    let sample = sample();
    let calendar = &sample.0;
    let ids: Vec<Uuid> = calendar.photos.keys().copied().collect();
    for purpose in [Purpose::Screen, Purpose::Print] {
        let t = typeset(&sample, purpose);
        assert_eq!(t.warnings(), [""; 0]);
        let bleed = purpose.dpi_and_bleed().1;
        for (number, page) in calendar.pages().enumerate() {
            let seen = t.picture(number, DPI).unwrap();
            let colour = match page {
                Page::Cover => calendar.cover.colour,
                Page::Month(sheet) => calendar.sheets[sheet].colour,
            };
            let on = page_fields(calendar, page);
            for (Rect { x, y, w, h }, id) in &on {
                let expected = match id {
                    Some(id) => {
                        let at = ids.iter().position(|other| other == id).unwrap();
                        drawn(at, (400, 300)).get_pixel(200, 150).0
                    }
                    None => colour,
                };
                let middle = pixel(&seen, bleed + x + w / 2.0, bleed + y + h / 2.0);
                assert!(close(middle, expected), "{page:?} {middle:?} {expected:?}");
                // Up to the edge, and just beyond it the strip or a gap.
                let last = pixel(&seen, bleed + x + w - 1.0, bleed + y + h / 2.0);
                assert!(id.is_none() || !close(last, colour), "{page:?}");
                if x + w < 296.0 {
                    let gap = pixel(&seen, bleed + x + w + 0.6, bleed + y + h / 2.0);
                    assert!(close(gap, colour), "{page:?} {gap:?}");
                    // Also in the bleed.
                    let gap = pixel(&seen, bleed + x + w + 0.6, 0.5);
                    assert!(*y > 0.0 || close(gap, colour), "{page:?} {gap:?}");
                }
            }
            // The corners of the sheet, that is of the bleed: the photo above,
            // the strip below.
            let upper = pixel(&seen, 0.5, 0.5);
            let empty = on
                .iter()
                .any(|(at, id)| at.x == 0.0 && at.y == 0.0 && id.is_none());
            assert_eq!(close(upper, colour), empty, "{page:?} {upper:?}");
            let (w, h) = (297.0 + 2.0 * bleed, 210.0 + 2.0 * bleed);
            assert!(close(pixel(&seen, w - 1.0, h - 1.0), colour), "{page:?}");
            if page != Page::Cover {
                assert!(close(pixel(&seen, 0.5, h - 1.0), colour), "{page:?}");
                assert!(close(pixel(&seen, 0.5, bleed + 169.0), colour), "{page:?}");
            }
        }
    }
}

#[test]
fn a_page_of_base_looks_like_that_of_the_pdf() {
    let sample = sample();
    let t = typeset(&sample, Purpose::Screen);
    for (number, page) in sample.0.pages().enumerate() {
        let one = calendar_page(&sample.0, sample.1.path(), page, DPI).unwrap();
        let of_pdf = t.picture(number, DPI).unwrap();
        assert!(mean_difference(&from_jpeg(&one), &of_pdf) < 2.0, "{page:?}");
    }
}

#[test]
fn a_page_that_cannot_be_drawn_is_an_error_without_private_words() {
    let (mut calendar, dir) = sample();
    let told = |calendar: &Calendar, page, dpi| {
        let made = calendar_page(calendar, dir.path(), page, dpi);
        made.unwrap_err().to_string()
    };
    assert!(told(&calendar, Page::Month(12), 60.0).contains("no sheet 12"));
    for dpi in [0.0, f32::NAN, 1e9] {
        assert!(told(&calendar, Page::Cover, dpi).contains("dpi"), "{dpi}");
    }
    let id = calendar.sheets[1].photos[0].unwrap();
    std::fs::remove_file(copy_of(&dir, id)).unwrap();
    let missing = told(&calendar, Page::Month(1), 60.0);
    assert!(missing.contains("August 2027"), "{missing}");
    assert!(!missing.contains(&id.to_string()) && !missing.contains("Emma"));
    let pdf = calendar_pdf(&calendar, dir.path(), Purpose::Print);
    assert!(pdf.unwrap_err().to_string().contains("August 2027"));
    assert!(calendar_page(&calendar, dir.path(), Page::Month(0), 60.0).is_ok());
    // One the calendar does not know, and one without a size.
    calendar.photos.remove(&id);
    assert!(told(&calendar, Page::Month(1), 60.0).contains("August 2027"));
    let on_cover = calendar.cover.photo.unwrap();
    calendar.photos.get_mut(&on_cover).unwrap().width = 0;
    assert!(told(&calendar, Page::Cover, 60.0).contains("Deckblatt"));
}

#[test]
fn a_copy_that_is_not_what_it_was_is_an_error() {
    let (calendar, dir) = sample();
    let copy = copy_of(&dir, calendar.sheets[1].photos[0].unwrap());
    let whole = std::fs::read(&copy).unwrap();
    let told = || {
        let page = calendar_page(&calendar, dir.path(), Page::Month(1), 60.0);
        let pdf = calendar_pdf(&calendar, dir.path(), Purpose::Print);
        let (page, pdf) = (page.unwrap_err().to_string(), pdf.unwrap_err().to_string());
        assert!(page.contains("August 2027") && pdf.contains("August 2027"));
        assert!(!page.contains(copy.file_stem().unwrap().to_str().unwrap()));
        page
    };
    // It is 400 x 300: half as large, larger, and turned.
    for size in [(200, 150), (800, 600), (300, 400), (400, 299)] {
        std::fs::write(&copy, encode(&drawn(1, size), 90).unwrap()).unwrap();
        assert!(told().contains("another size"), "{size:?}");
    }
    let half = &whole[..whole.len() / 2];
    let padded = [half, &vec![0; whole.len() / 2]].concat();
    for damaged in [half, &whole[..whole.len() - 1], &padded] {
        std::fs::write(&copy, damaged).unwrap();
        assert!(told().contains("not complete"));
    }
    std::fs::write(&copy, whole).unwrap();
    assert!(calendar_page(&calendar, dir.path(), Page::Month(1), 60.0).is_ok());
}

#[test]
fn only_the_sheet_that_changed_has_a_new_key() {
    let (calendar, _dir) = sample();
    let keys = |calendar: &Calendar| -> Vec<String> {
        let pages = calendar.pages();
        pages.map(|page| page_key(calendar, page)).collect()
    };
    let before = keys(&calendar);
    assert_eq!(before.len(), 13);
    assert_eq!(before, keys(&calendar.clone()));
    let changed = |change: &dyn Fn(&mut Calendar)| -> Vec<usize> {
        let mut calendar = calendar.clone();
        change(&mut calendar);
        let after = keys(&calendar);
        (0..13).filter(|&i| before[i] != after[i]).collect()
    };
    assert_eq!(changed(&|c| c.title = "Neu".into()), [0]);
    assert_eq!(changed(&|c| c.below.clear()), [0]);
    assert_eq!(changed(&|c| c.cover.photo = None), [0]);
    assert_eq!(changed(&|c| c.cover.colour = [1, 2, 3]), [0]);
    assert_eq!(changed(&|c| c.sheets[4].colour = [1, 2, 3]), [5]);
    assert_eq!(changed(&|c| c.sheets[4].cut = Cut::ThreeTall), [5]);
    assert_eq!(changed(&|c| c.sheets[4].photos.swap(0, 1)), [5]);
    let crop = |c: &mut Calendar| {
        let id = c.sheets[2].photos[0].unwrap();
        c.photos.get_mut(&id).unwrap().crop = Some(Crop { x: 0.1, y: 0.5 });
    };
    assert_eq!(changed(&crop), [3]);
    // August, and February with the birthday of the 29th.
    assert_eq!(changed(&|c| c.own.truncate(1)), [8]);
    let hide = |c: &mut Calendar| c.hidden = [Uuid::from_u128(1)].into();
    assert_eq!(changed(&hide), [2]);
    assert_eq!(changed(&|c| c.holidays.land = None).len(), 7);
    // Not seen on a page.
    assert!(changed(&|c| c.sheets[4].from = vec![Some((2020, 1)); 3]).is_empty());
    let kept = |c: &mut Calendar| {
        c.add(photo((9, 9), &[]));
    };
    assert!(changed(&kept).is_empty());
}

#[test]
fn a_print_has_the_photos_as_fine_as_they_are_up_to_300_dpi() {
    let mut calendar = empty((2028, 1));
    // In the upper field on the right, 97.6 mm wide.
    let id = calendar.put(0, Cut::ThreeRight, vec![photo((1500, 1125), &[])])[0];
    calendar.sheets[0].photos = vec![None, Some(id)];
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("photos")).unwrap();
    let copy = encode(&RgbImage::from_pixel(1500, 1125, Rgb(COLOUR)), 90).unwrap();
    std::fs::write(copy_of(&dir, id), copy).unwrap();
    let width = |purpose| {
        let pdf = calendar_pdf(&calendar, dir.path(), purpose).unwrap();
        let pdf = lopdf::Document::load_mem(&pdf).unwrap();
        let widths = pdf.objects.values().filter_map(|object| {
            let dict = &object.as_stream().ok()?.dict;
            let image = dict.get(b"Subtype").ok()?.as_name().ok()? == b"Image";
            image.then(|| dict.get(b"Width").unwrap().as_i64().unwrap())
        });
        widths.max()
    };
    assert_eq!(width(Purpose::Screen), Some(576));
    // 100.6 mm with the bleed.
    assert_eq!(width(Purpose::Print), Some(1188));
}

#[test]
fn a_calendar_without_a_photo_is_all_strip() {
    let calendar = empty((2028, 1));
    let dir = tempfile::tempdir().unwrap();
    let seen = calendar_page(&calendar, dir.path(), Page::Month(0), DPI).unwrap();
    assert!(close(pixel(&from_jpeg(&seen), 150.0, 80.0), COLOUR));
    assert!(calendar_pdf(&calendar, dir.path(), Purpose::Print).is_ok());
}
