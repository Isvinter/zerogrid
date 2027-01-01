use image::{Rgb, RgbImage};
use tempfile::TempDir;
use uuid::Uuid;

use super::*;
use crate::calendar::Cut;
use crate::render::tests::{from_jpeg, mean_difference, page_box};
use crate::review::ReviewKind;
use crate::review::book::tests::sample;
use crate::review::relief::LEVEL;
use crate::review::tables::{BLUE, GROUND};
use crate::templates::Rect;

mod map;
mod texts;
mod writing;

/// Each photo in another colour, at the edges lighter than in the middle.
fn drawn(at: usize, (w, h): (u32, u32)) -> RgbImage {
    let at = at as u32;
    let base = [50 + 13 * at % 150, 200 - 11 * at % 150, 40 * (at % 5) + 20];
    let edge = |x: u32, y: u32| x.min(w - 1 - x) * 12 < w || y.min(h - 1 - y) * 12 < h;
    RgbImage::from_fn(w, h, |x, y| {
        let more = if edge(x, y) { 25 } else { 0 };
        Rgb(base.map(|part| (part + more).min(255) as u8))
    })
}

/// The folder of a review with a copy of each of its photos.
fn folder(review: &Review) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("photos")).unwrap();
    for (at, (id, photo)) in review.photos.iter().enumerate() {
        let jpeg = encode(&drawn(at, (photo.width, photo.height)), 95).unwrap();
        std::fs::write(copy_of(&dir, *id), jpeg).unwrap();
    }
    dir
}

fn copy_of(dir: &TempDir, photo: Uuid) -> std::path::PathBuf {
    dir.path().join("photos").join(format!("{photo}.jpg"))
}

/// The pixel of a page with 2 px a mm at a place in mm, from the corner of its bleed.
fn pixel(page: &RgbImage, x: f32, y: f32) -> [u8; 3] {
    page.get_pixel((2.0 * x) as u32, (2.0 * y) as u32).0
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 6)
}

const DPI: f32 = 2.0 * 25.4;

fn ground(review: &Review, page: ReviewPage) -> [u8; 3] {
    match page {
        ReviewPage::Cover => review.cover.colour,
        ReviewPage::Numbers | ReviewPage::Closing => GROUND,
        ReviewPage::Map => LEVEL,
        ReviewPage::Opener(chapter) | ReviewPage::Photos(chapter, _) => {
            review.chapters[chapter].colour
        }
    }
}

#[test]
fn all_pages_are_a4_and_a_print_has_a_multiple_of_four() {
    for (kind, pages, printed) in [
        (ReviewKind::Outdoor, 19, 20),
        (ReviewKind::Mixed, 19, 20),
        (ReviewKind::Family, 17, 20),
    ] {
        let review = sample(kind);
        let dir = folder(&review);
        let pdf = |purpose| review_pdf(&review, dir.path(), purpose).unwrap();
        let (screen, print) = (pdf(Purpose::Screen), pdf(Purpose::Print));
        let count = |pdf: &[u8]| lopdf::Document::load_mem(pdf).unwrap().get_pages().len();
        assert_eq!(
            (count(&screen), count(&print)),
            (pages, printed),
            "{kind:?}"
        );
        assert_eq!(printed - pages, blank_pages(&review));
        assert_eq!(page_box(&screen, "MediaBox"), Some((297.0, 210.0)));
        assert_eq!(page_box(&print, "MediaBox"), Some((303.0, 216.0)));
        assert_eq!(page_box(&print, "TrimBox"), Some((297.0, 210.0)));
    }
}

#[test]
fn the_same_review_gives_the_same_pdf() {
    let review = sample(ReviewKind::Mixed);
    let dir = folder(&review);
    let pdf = || review_pdf(&review, dir.path(), Purpose::Screen).unwrap();
    let first = pdf();
    assert_eq!(first, pdf());
    let path = dir.path().to_str().unwrap().as_bytes();
    assert!(!first.windows(path.len()).any(|part| part == path));
}

#[test]
fn every_photo_is_in_its_place() {
    let mut review = sample(ReviewKind::Outdoor);
    review.chapters[0].pages[8].photos[2] = None;
    let dir = folder(&review);
    let ids: Vec<Uuid> = review.photos.keys().copied().collect();
    for purpose in [Purpose::Screen, Purpose::Print] {
        let t = whole(&review, dir.path(), purpose).unwrap();
        assert_eq!(t.warnings(), [""; 0]);
        let bleed = purpose.dpi_and_bleed().1;
        let (w, h) = (297.0 + 2.0 * bleed, 210.0 + 2.0 * bleed);
        for (number, page) in review.pages().into_iter().enumerate() {
            let seen = t.picture(number, DPI).unwrap();
            let ground = ground(&review, page);
            for (field, id) in review.fields_on(page) {
                let Rect { x, y, w, h } = field;
                let middle = pixel(&seen, bleed + x + w / 2.0, bleed + y + h / 2.0);
                let expected = match id {
                    Some(id) => {
                        let at = ids.iter().position(|other| *other == id).unwrap();
                        drawn(at, (400, 300)).get_pixel(200, 150).0
                    }
                    None => ground,
                };
                assert!(close(middle, expected), "{page:?} {middle:?} {expected:?}");
                if x + w < 296.0 {
                    let beside = pixel(&seen, bleed + x + w + 0.8, bleed + y + h / 2.0);
                    assert!(close(beside, ground), "{page:?} {beside:?}");
                }
            }
            // The photo goes on into the bleed, and so does the ground.
            let upper = pixel(&seen, 0.5, 0.5);
            let has_photo = !review.fields_on(page).is_empty();
            assert_eq!(close(upper, ground), !has_photo, "{page:?} {upper:?}");
            assert!(close(pixel(&seen, w - 1.0, h - 1.0), ground), "{page:?}");
            if let ReviewPage::Photos(..) = page {
                for y in [bleed + 187.0, h - 1.0] {
                    assert!(close(pixel(&seen, 0.5, y), ground), "{page:?}");
                }
            }
        }
        for number in review.pages().len()..t.pages() {
            let seen = t.picture(number, DPI).unwrap();
            assert!(seen.pixels().all(|pixel| pixel.0 == review.cover.colour));
        }
    }
}

#[test]
fn bars_and_way_are_drawn() {
    let review = sample(ReviewKind::Outdoor);
    let dir = folder(&review);
    let page = |page| from_jpeg(&review_page(&review, dir.path(), page, DPI).unwrap());
    let all = page(ReviewPage::Closing);
    // Of June, the longest, and of August, which has none.
    let long = |month: usize| {
        // Within the 4 mm of the bar, though all went a little up.
        let y = 65.0 + 10.2 * month as f32;
        let seen = (0..150).filter(|half| {
            let colour = pixel(&all, 51.0 + *half as f32 / 2.0, y);
            colour.iter().zip(BLUE).all(|(a, b)| a.abs_diff(b) < 30)
        });
        seen.count() as f32 / 2.0
    };
    assert!((long(5) - 62.0).abs() <= 2.5, "{}", long(5));
    assert!((long(3) - 30.5).abs() <= 2.5, "{}", long(3));
    assert_eq!(long(7), 0.0);
    // White below the text, 60 mm wide and 36 high.
    let opener = page(ReviewPage::Opener(0));
    let (mut left, mut right, mut top) = (f32::MAX, 0.0_f32, f32::MAX);
    for (x, y, colour) in opener.enumerate_pixels() {
        let (x, y) = (x as f32 / 2.0, y as f32 / 2.0);
        if x > 200.0 && y > 150.0 && y < 195.0 && colour.0.iter().all(|part| *part > 180) {
            (left, right, top) = (left.min(x), right.max(x), top.min(y));
        }
    }
    assert!(
        (left - 209.0).abs() < 1.5 && (right - 269.0).abs() < 1.5,
        "{left} {right}"
    );
    assert!((top - 154.0).abs() < 1.5, "{top}");
}

#[test]
fn a_single_page_looks_like_that_of_the_pdf() {
    let review = sample(ReviewKind::Mixed);
    let dir = folder(&review);
    let t = whole(&review, dir.path(), Purpose::Screen).unwrap();
    for (number, page) in review.pages().into_iter().enumerate() {
        let one = review_page(&review, dir.path(), page, DPI).unwrap();
        let of_pdf = t.picture(number, DPI).unwrap();
        assert!(mean_difference(&from_jpeg(&one), &of_pdf) < 2.0, "{page:?}");
    }
}

#[test]
fn a_page_that_cannot_be_drawn_is_an_error_without_private_words() {
    let mut review = sample(ReviewKind::Outdoor);
    let dir = folder(&review);
    let told = |review: &Review, page, dpi| {
        let made = review_page(review, dir.path(), page, dpi);
        made.unwrap_err().to_string()
    };
    let missing = [
        ReviewPage::Opener(4),
        ReviewPage::Photos(0, 10),
        ReviewPage::Opener(3),
    ];
    for page in missing {
        assert!(told(&review, page, 60.0).contains("no page"), "{page:?}");
    }
    let family = sample(ReviewKind::Family);
    assert!(told(&family, ReviewPage::Numbers, 60.0).contains("no page"));
    for dpi in [0.0, f32::NAN, 1e9] {
        assert!(
            told(&review, ReviewPage::Cover, dpi).contains("dpi"),
            "{dpi}"
        );
    }
    let id = review.chapters[1].pages[0].photos[1].unwrap();
    std::fs::remove_file(copy_of(&dir, id)).unwrap();
    let error = told(&review, ReviewPage::Photos(1, 0), 60.0);
    assert!(error.contains("Kapitel 2, Fotoseite 1"), "{error}");
    assert!(!error.contains(&id.to_string()) && !error.contains("Geheim"));
    let pdf = review_pdf(&review, dir.path(), Purpose::Print);
    assert!(pdf.unwrap_err().to_string().contains("Kapitel 2"));
    // One the review does not know.
    review.photos.remove(&id);
    assert!(told(&review, ReviewPage::Photos(1, 0), 60.0).contains("Kapitel 2"));
    assert!(review_page(&review, dir.path(), ReviewPage::Photos(0, 0), 60.0).is_ok());
}

#[test]
fn the_smallest_review_is_a_cover() {
    let mut review = sample(ReviewKind::Outdoor);
    review.chapters.clear();
    review.numbers = Default::default();
    review.closing = Default::default();
    review.cover.photo = None;
    let dir = tempfile::tempdir().unwrap();
    let print = review_pdf(&review, dir.path(), Purpose::Print).unwrap();
    assert_eq!(
        lopdf::Document::load_mem(&print).unwrap().get_pages().len(),
        4
    );
    assert_eq!(Cut::of(1), [Cut::One]);
}

#[test]
fn only_the_page_that_changed_has_a_new_key() {
    let dir = tempfile::tempdir().unwrap();
    let review = map::with_map(&dir);
    let pages = review.pages();
    let keys = |review: &Review| -> Vec<String> {
        let pages = pages.iter();
        pages.map(|page| review_page_key(review, *page)).collect()
    };
    let before = keys(&review);
    assert_eq!(before, keys(&review.clone()));
    let different: std::collections::BTreeSet<&String> = before.iter().collect();
    assert_eq!(different.len(), pages.len());
    let changed = |change: &dyn Fn(&mut Review)| -> Vec<ReviewPage> {
        let mut review = review.clone();
        change(&mut review);
        let after = keys(&review);
        let changed = pages.iter().zip(before.iter().zip(&after));
        let changed = changed.filter(|(_, (before, after))| before != after);
        changed.map(|(page, _)| *page).collect()
    };
    use ReviewPage::{Closing, Cover, Map, Numbers, Opener, Photos};
    assert_eq!(changed(&|r| r.cover.title = "Neu".into()), [Cover]);
    assert_eq!(changed(&|r| r.numbers.photo = None), [Numbers]);
    let relief = |r: &mut Review| r.map.as_mut().unwrap().main.relief = None;
    assert_eq!(changed(&relief), [Map]);
    assert_eq!(changed(&|r| r.chapters[0].text.clear()), [Opener(0)]);
    let place = |r: &mut Review| r.chapters[1].pages[0].place = "Neu".into();
    assert_eq!(changed(&place), [Photos(1, 0)]);
    // The name of a month is on its first page only.
    assert_eq!(
        changed(&|r| r.chapters[3].title = "Neu".into()),
        [Photos(3, 0)]
    );
    assert_eq!(changed(&|r| r.closing.most.clear()), [Closing]);
    let crop = |r: &mut Review| {
        let photo = r.chapters[0].pages[2].photos[0].unwrap();
        r.photos.get_mut(&photo).unwrap().crop = Some(crate::Crop { x: 0.1, y: 0.5 });
    };
    assert_eq!(changed(&crop), [Photos(0, 2)]);
    // Of no other chapter, and not of the map or the numbers.
    let colour = |r: &mut Review| r.chapters[0].colour = [1, 2, 3];
    let of_first = |page: &&ReviewPage| matches!(page, Opener(0) | Photos(0, _));
    let of_first: Vec<ReviewPage> = pages.iter().filter(of_first).copied().collect();
    assert_eq!(of_first.len(), 1 + review.chapters[0].pages.len());
    assert_eq!(changed(&colour), of_first);
    // Not seen on a page.
    assert!(changed(&|r| r.id = Uuid::from_u128(8)).is_empty());
    let kept = |r: &mut Review| {
        r.add((9, 9));
    };
    assert!(changed(&kept).is_empty());
}

#[test]
fn what_is_hidden_or_without_a_photo_is_not_in_the_pdf() {
    let mut review = sample(ReviewKind::Mixed);
    let dir = folder(&review);
    let pages = |review: &Review, purpose| {
        let pdf = review_pdf(review, dir.path(), purpose).unwrap();
        lopdf::Document::load_mem(&pdf).unwrap().get_pages().len()
    };
    let all = review.pages().len();
    assert_eq!(pages(&review, Purpose::Screen), all);
    review.hidden.insert(ReviewPage::Numbers);
    review.chapters[0].pages[1].photos.fill(None);
    assert_eq!(pages(&review, Purpose::Screen), all - 2);
    let print = pages(&review, Purpose::Print);
    assert_eq!(print, all - 2 + blank_pages(&review));
    assert_eq!(print % 4, 0);
    // One without a photo can be looked at all the same, a hidden one cannot.
    let look = |page| review_page(&review, dir.path(), page, 30.0);
    assert!(look(ReviewPage::Photos(0, 1)).is_ok());
    assert!(look(ReviewPage::Numbers).is_err());
}

/// So that the month is named in the PDF.
#[test]
fn the_title_of_a_month_is_on_its_first_page_with_a_photo() {
    let mut review = sample(ReviewKind::Mixed);
    let named = |review: &Review| -> Vec<bool> {
        let mut other = review.clone();
        other.chapters[3].own_title = Some("Herbst".into());
        let of_month = (0..2).map(|page| ReviewPage::Photos(3, page));
        let key = |of: &Review, page| review_page_key(of, page);
        of_month
            .map(|page| key(review, page) != key(&other, page))
            .collect()
    };
    assert_eq!(named(&review), [true, false]);
    review.chapters[3].pages[0].photos.fill(None);
    assert_eq!(named(&review), [false, true]);
    review.chapters[3].pages[1].photos.fill(None);
    assert_eq!(named(&review), [true, false]);
}

#[test]
fn what_the_user_wrote_is_printed() {
    let review = sample(ReviewKind::Mixed);
    let key = |change: &dyn Fn(&mut Review), page| {
        let mut review = review.clone();
        change(&mut review);
        review_page_key(&review, page)
    };
    let (opener, photos) = (ReviewPage::Opener(0), ReviewPage::Photos(0, 0));
    // As if it had been made so.
    let same = |own: &dyn Fn(&mut Review), made: &dyn Fn(&mut Review), page| {
        assert_eq!(key(own, page), key(made, page));
        assert_ne!(key(own, page), key(&|_| {}, page));
    };
    same(
        &|r| r.chapters[0].own_title = Some("Neu".into()),
        &|r| r.chapters[0].title = "Neu".into(),
        opener,
    );
    same(
        &|r| r.chapters[0].own_text = Some(String::new()),
        &|r| r.chapters[0].text.clear(),
        opener,
    );
    same(
        &|r| r.chapters[0].pages[0].own_place = Some(String::new()),
        &|r| r.chapters[0].pages[0].place.clear(),
        photos,
    );
}
