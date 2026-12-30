use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, RgbImage};
use lopdf::{Document, Object};
use tempfile::TempDir;
use typst::layout::{Frame, FrameItem, Point};
use typst::text::TextItem;
use typst::visualize::{Color, ImageKind, Paint};
use uuid::Uuid;

use super::axis::{AXIS, Axis, LEFT_AXIS, RIGHT_AXIS};
use super::fonts::FONTS;
use super::pages::{BELOW_HEADING, FOLD, TEXT_MARGIN, below_heading, caption_text, item, rect};
use super::route::{MARK, way};
use super::world::{TEMPLATE, source_of};
use super::*;
use crate::book::tests::{HOUR, L, P, days_of, note, source, tour};
use crate::book::{BookDay, Spread, make};
use crate::edit::{CAPTION_MOST, DAY_TEXT_MOST, QUOTE_MOST, TITLE_MOST};
use crate::layout::relayout;
use crate::picture::Crop;
use crate::select::Amount;
use crate::source::Source;
use crate::store::PHOTOS;
use crate::templates::{CAPTION, Rect, SHORT_TEXT, Start};
use crate::when::LocalTime;
use crate::write::Texts;

const PT_PER_MM: f64 = 72.0 / 25.4;

/// As the pages of a book are set, but with any template.
fn compile(template: &str, files: HashMap<String, Vec<u8>>) -> Result<Typeset, BookError> {
    super::compile(source_of(template).unwrap(), files)
}

fn copy_of(dir: &TempDir, photo: Uuid) -> PathBuf {
    dir.path().join(PHOTOS).join(format!("{photo}.jpg"))
}

/// A book of all photos of a source, and its folder with their copies.
pub(super) fn sample(source: &Source) -> (Book, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(PHOTOS)).unwrap();
    for photo in &source.photos {
        let upright = photo.file.to_str() == Some("3000x4000");
        let (w, h) = if upright { (90, 120) } else { (120, 90) };
        let image = RgbImage::from_fn(w, h, |x, y| [2 * x as u8, 2 * y as u8, 90].into());
        let file = std::fs::File::create(copy_of(&dir, photo.id));
        JpegEncoder::new(file.unwrap())
            .encode_image(&image)
            .unwrap();
    }
    (
        make(source, &days_of(source), Amount::Normal, &Texts::default()),
        dir,
    )
}

pub(super) fn set(sample: &(Book, TempDir)) -> Typeset {
    typeset(&sample.0, sample.1.path(), Purpose::Screen).unwrap()
}

fn walk(frame: &Frame, from: Point, see: &mut impl FnMut(Point, &FrameItem)) {
    for (at, item) in frame.items() {
        let at = from + *at;
        see(at, item);
        if let FrameItem::Group(group) = item {
            let moved = Point::new(group.transform.tx, group.transform.ty);
            walk(&group.frame, at + moved, see);
        }
    }
}

/// The texts of a page with their left, upper, right and lower edge in mm.
pub(crate) fn texts(t: &Typeset, page: usize) -> Vec<(TextItem, [f64; 4])> {
    let mut found = Vec::new();
    walk(
        &t.document.pages()[page].frame,
        Point::zero(),
        &mut |at, item| {
            if let FrameItem::Text(text) = item {
                let (x, y, size) = (at.x.to_mm(), at.y.to_mm(), text.size.to_mm());
                let right = x + text.width().to_mm();
                found.push((text.clone(), [x, y - 0.75 * size, right, y + 0.25 * size]));
            }
        },
    );
    found
}

/// What is written on a page, without the marks where a word may break.
pub(super) fn text(t: &Typeset, page: usize) -> String {
    let texts = texts(t, page);
    let texts: Vec<&str> = texts.iter().map(|(t, _)| t.text.as_str()).collect();
    texts.join("|").replace('\u{200b}', "")
}

pub(crate) fn missing_glyphs(t: &Typeset) -> usize {
    (0..t.pages())
        .flat_map(|page| texts(t, page))
        .flat_map(|(text, _)| text.glyphs)
        .filter(|glyph| glyph.id == 0)
        .count()
}

/// Whether all texts of a page keep 8 mm from its edges, the fold too.
pub(crate) fn inside_page(t: &Typeset, page: usize) -> bool {
    texts(t, page)
        .iter()
        .all(|(_, [left, top, right, bottom])| {
            *left >= 8.0 && *top >= 8.0 && *right <= 289.0 && *bottom <= 202.0
        })
}

/// Where the dots of the time axis are on a page: their middle in mm.
fn places_of_dots(t: &Typeset, page: usize) -> Vec<f64> {
    let red = Paint::Solid(Color::from_u8(0xc8, 0x20, 0x2b, 0xff));
    let mut found = Vec::new();
    walk(
        &t.document.pages()[page].frame,
        Point::zero(),
        &mut |at, item| {
            if let FrameItem::Shape(shape, _) = item
                && shape.fill.as_ref() == Some(&red)
            {
                found.push(at.x.to_mm() + 1.7);
            }
        },
    );
    found
}

fn dots_on(t: &Typeset, page: usize) -> usize {
    places_of_dots(t, page).len()
}

fn dots(t: &Typeset) -> usize {
    (0..t.pages()).map(|page| dots_on(t, page)).sum()
}

/// Width and height in mm of a box of the first page.
pub(crate) fn page_box(pdf: &[u8], name: &str) -> Option<(f64, f64)> {
    let pdf = Document::load_mem(pdf).unwrap();
    let page = pdf.get_dictionary(pdf.get_pages()[&1]).unwrap();
    let corners: Vec<f64> = page
        .get(name.as_bytes())
        .ok()?
        .as_array()
        .unwrap()
        .iter()
        .map(|n| f64::from(n.as_float().unwrap()) / PT_PER_MM)
        .collect();
    let rounded = |mm: f64| (mm * 100.0).round() / 100.0;
    Some((
        rounded(corners[2] - corners[0]),
        rounded(corners[3] - corners[1]),
    ))
}

#[test]
fn a_book_has_covers_and_two_pages_per_spread() {
    let mut source = source(&[&[L, P, L], &[L], &[P]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let sample = sample(&source);
    assert_eq!(sample.0.spreads.len(), 3);
    assert_eq!(set(&sample).pages(), 2 + 2 * 3);
    // Nothing but the covers, and also without a photo on them.
    assert_eq!(set(&self::sample(&Source::default())).pages(), 2);
}

/// The table shares measures with this page: books of before must not change
/// with them.
#[test]
fn the_page_of_a_way_of_version_two_stays_as_it_was() {
    let json = crate::store::tests::of_version_two(Uuid::nil());
    let mut book: Book = serde_json::from_value(json).unwrap();
    book.routes[0].profile = vec![[0.0, 700.0], [100.0, 800.0]];
    let dir = tempfile::tempdir().unwrap();
    let t = typeset(&book, dir.path(), Purpose::Screen).unwrap();
    assert_eq!(texts(&t, 1).len(), 0);
    let round = |mm: f64| (100.0 * mm).round() / 100.0;
    let found: Vec<_> = texts(&t, 2)
        .into_iter()
        .map(|(text, area)| {
            (
                text.text.to_string(),
                area.map(round),
                round(text.size.to_mm()),
            )
        })
        .collect();
    let expected = [
        ("Die Strecke", [20.0, 22.0, 71.02, 30.5], 8.5),
        ("Zum See", [20.0, 34.0, 40.1, 39.0], 5.0),
        ("Strecke", [20.0, 46.4, 37.28, 51.4], 5.0),
        ("0,1 km", [154.43, 46.4, 170.0, 51.4], 5.0),
        ("Dauer", [20.0, 57.7, 34.45, 62.7], 5.0),
        ("1:00 Stunden", [139.28, 57.7, 170.0, 62.7], 5.0),
        (
            "Höhenprofil vom Start bis zum Ziel",
            [20.0, 172.0, 81.73, 175.8],
            3.8,
        ),
    ];
    assert_eq!(
        found,
        expected.map(|(text, area, size)| (text.to_owned(), area, size))
    );
    let items = &content_of(&book, Part::Spread(0)).unwrap().0.spreads[0];
    let others = items
        .iter()
        .filter(|i| !matches!(i.what, What::Text { .. }));
    let others: Vec<_> = others
        .map(|i| [i.x, i.y, i.w, i.h].map(|mm| round(mm.into())))
        .collect();
    // The way, two rules and the profile.
    let expected = [
        [24.0, 24.0, 250.0, 146.0],
        [317.0, 55.3, 150.0, 0.2],
        [317.0, 66.6, 150.0, 0.2],
        [317.0, 120.0, 257.0, 50.0],
    ];
    assert_eq!(others, expected);
}

#[test]
fn print_has_bleed_screen_has_none() {
    let (book, dir) = sample(&source(&[&[L]]));
    let of = |purpose| {
        let t = typeset(&book, dir.path(), purpose).unwrap();
        t.pdf().unwrap()
    };
    let (print, screen) = (of(Purpose::Print), of(Purpose::Screen));
    assert_eq!(page_box(&print, "MediaBox"), Some((303.0, 216.0)));
    assert_eq!(page_box(&print, "TrimBox"), Some((297.0, 210.0)));
    assert_eq!(page_box(&screen, "MediaBox"), Some((297.0, 210.0)));
}

#[test]
fn markup_in_texts_is_printed_as_it_is() {
    let markup = r#"#panic() $x$ "a" \ *b* -- [c] @d <e> //f"#;
    let mut source = source(&[&[L]]);
    source.title = Some(markup.into());
    source.notes.push(note(0, markup));
    let mut sample = sample(&source);
    sample.0.days[0].text.edited = Some(markup.into());
    for photo in sample.0.photos.values_mut() {
        photo.caption.edited = Some(markup.into());
    }
    let t = set(&sample);
    assert!(text(&t, 0).contains(markup), "{}", text(&t, 0));
    assert!(text(&t, 1).contains(markup), "{}", text(&t, 1));
    let quote = text(&t, 1).replace('|', "");
    assert!(quote.contains(&format!("„{markup}“")), "{quote}");
    assert!(text(&t, 2).contains(markup), "{}", text(&t, 2));
}

#[test]
fn a_long_title_fits() {
    let mut source = source(&[&[L]]);
    source.title = Some("M".repeat(200));
    let t = set(&sample(&source));
    assert_eq!(t.pages(), 4);
    assert!(inside_page(&t, 0));
    assert!(text(&t, 0).contains("MM…"), "{}", text(&t, 0));
    // Two lines with the period below them.
    let [title, period] = title_and_period(&t);
    assert!(title[3] <= period[1] && title[3] - title[1] > 15.0);
}

/// The areas the title, which is of the letter M or n, and the period take.
fn title_and_period(t: &Typeset) -> [[f64; 4]; 2] {
    let around = |of_title: bool| {
        texts(t, 0)
            .iter()
            .filter(|(t, _)| t.text.contains("1970") != of_title)
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, (_, b)| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
    };
    [around(true), around(false)]
}

#[test]
fn a_title_takes_two_lines_before_it_is_cut() {
    let two = "Mm nn ".repeat(13);
    for (shape, top, photo_end) in [(L, 156.0, 143.0), (P, 156.0, 147.0), (L, 90.0, 0.0)] {
        let mut sample = sample(&source(&[&[shape]]));
        sample.0.cover = Some(sample.0.days[0].photos[0]).into();
        if photo_end == 0.0 {
            sample.0.cover.edited = Some(None);
        }
        let mut of = |title: &str| {
            sample.0.title.edited = Some(title.into());
            let t = set(&sample);
            assert!(inside_page(&t, 0), "{title}");
            let size = texts(&t, 0)[0].0.size.to_mm();
            (title_and_period(&t), size, text(&t, 0))
        };
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        let ([title, period], size, _) = of("Mm nn");
        assert!(near(title[1], top) && near(period[1], top + 18.0) && near(size, 13.0));
        let ([title, period], size, all) = of(&two);
        assert!(near(title[1], top) && title[1] > photo_end + 8.0);
        assert!(
            near(size, 9.1) && near(title[3] - title[1], 2.35 * 9.1),
            "{size}"
        );
        assert!(near(period[1], title[3] + 5.0), "{title:?} {period:?}");
        assert!(!all.contains('…'), "{all}");
        assert!(of(&two.repeat(2)).2.contains('…'));
    }
}

#[test]
fn quotation_marks_stay_in_the_area_with_their_word() {
    // A wide and a narrow quote, on either page. Among these lengths are words
    // that fit only without the marks, at every size.
    for (place, lengths) in [
        (rect(150.0, 60.0, 132.0, 60.0), 30..=75),
        (rect(518.0, 20.0, 56.0, 120.0), 10..=35),
    ] {
        let data = Data {
            title: String::new(),
            bleed: 0.0,
            cover: Some(Vec::new()),
            spreads: lengths
                .clone()
                .map(|n| vec![pages::text("quote", place, &"n".repeat(n))])
                .collect(),
            back: true,
        };
        let data = serde_json::to_vec(&data).unwrap();
        let t = compile(TEMPLATE, HashMap::from([(DATA_NAME.into(), data)])).unwrap();
        let mut seen = 0;
        for page in 0..t.pages() {
            let from = if place.x > FOLD { FOLD } else { 0.0 };
            for (text, [left, _, right, _]) in texts(&t, page) {
                seen += 1;
                assert!(left >= f64::from(place.x - from) - 0.01, "{}", text.text);
                assert!(
                    right <= f64::from(place.x - from + place.w) + 0.01,
                    "{} ends at {right}",
                    text.text
                );
                assert!(text.text.contains('n'), "a mark alone: {}", text.text);
            }
        }
        assert!(seen >= lengths.count());
    }
}

/// 160 characters, with words that are nearly as wide as the column.
const LONG_NOTE: &str = "Laut Wegbeschreibung kam diese Sonnenaufgangsstimmung, dann \
    Regenschauer, Hochnebelfelder und eine Rucksackverpflegung, die fast bis zum \
    Aussichtspunkt reichte.";

#[test]
fn a_second_note_is_whole_in_its_column() {
    assert_eq!(LONG_NOTE.chars().count(), 160);
    let mut sample = sample(&source(&[&[L; 8]]));
    sample.0.days[0].second = Some(LONG_NOTE.to_owned()).into();
    for (name, page, x) in [("L quote | LLLb", 3, 225.0), ("LLLa | L quote", 4, 224.0)] {
        let Spread::Day { laid, .. } = &mut sample.0.spreads[1] else {
            unreachable!()
        };
        laid.template = name.to_owned().into();
        let t = set(&sample);
        assert!(inside_page(&t, page));
        let lines: Vec<_> = texts(&t, page)
            .into_iter()
            .filter(|(_, [left, top, ..])| *left >= x - 0.01 && *top < 167.0)
            .collect();
        let words: Vec<&str> = lines.iter().map(|(t, _)| t.text.trim()).collect();
        assert_eq!(words.join(" "), format!("„{LONG_NOTE}“"));
        for (line, [left, _, right, bottom]) in &lines {
            assert!(*left >= x - 0.01 && *right <= x + 58.01 && *bottom <= 167.01);
            assert!(line.size.to_mm() > 3.8, "{}", line.size.to_mm());
        }
    }
}

#[test]
fn a_photo_has_the_resolution_of_its_purpose() {
    let source = source(&[&[L]]);
    let (book, dir) = sample(&source);
    let large = RgbImage::new(2000, 1500);
    large.save(copy_of(&dir, source.photos[0].id)).unwrap();
    let narrowest = |t: Typeset| {
        let pdf = Document::load_mem(&t.pdf().unwrap()).unwrap();
        let widths = pdf.objects.values().filter_map(|object| {
            let dict = &object.as_stream().ok()?.dict;
            let image = dict.get(b"Subtype").ok()?.as_name().ok()? == b"Image";
            image.then(|| dict.get(b"Width").unwrap().as_i64().unwrap())
        });
        // The smaller one is on the cover, 140 mm wide.
        widths.min()
    };
    let whole = |purpose| typeset(&book, dir.path(), purpose).unwrap();
    assert_eq!(narrowest(whole(Purpose::Screen)), Some(827));
    assert_eq!(narrowest(whole(Purpose::Print)), Some(1654));
    // A single part is no finer than asked for.
    let cover = set_part(&book, dir.path(), Part::Cover, 60.0).unwrap();
    assert_eq!(narrowest(cover), Some(331));
}

/// The decoded photos on the pages.
fn decoded(t: &Typeset) -> Vec<Weak<DynamicImage>> {
    let mut found = Vec::new();
    for page in t.document.pages() {
        walk(&page.frame, Point::zero(), &mut |_, item| {
            if let FrameItem::Image(image, ..) = item
                && let ImageKind::Raster(raster) = image.kind()
            {
                found.push(Arc::downgrade(raster.dynamic()));
            }
        });
    }
    found
}

#[test]
fn nothing_stays_of_the_photos_once_forgotten() {
    let source = source(&[&[L, P, L]]);
    let (book, dir) = sample(&source);
    // Not those of the other tests, which run at the same time.
    for photo in &source.photos {
        let own = RgbImage::from_pixel(120, 90, [7, 77, photo.id.as_u128() as u8].into());
        own.save(copy_of(&dir, photo.id)).unwrap();
    }
    let set = typeset(&book, dir.path(), Purpose::Print).unwrap();
    set.pdf().unwrap();
    set.png(1, 40.0).unwrap();
    let photos = decoded(&set);
    assert!(photos.len() > 3 && photos.iter().all(|photo| photo.upgrade().is_some()));
    drop(set);
    forget_photos();
    assert!(photos.iter().all(|photo| photo.upgrade().is_none()));
}

#[test]
fn a_page_is_the_same_while_photos_are_forgotten() {
    let (book, dir) = sample(&source(&[&[L, P, L]]));
    let draw = || preview(&book, dir.path(), Part::Spread(0), 60.0).unwrap();
    let alone = draw();
    let over = AtomicBool::new(false);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            while !over.load(Ordering::Relaxed) {
                forget_photos();
            }
        });
        let same = (0..8).all(|_| draw() == alone);
        over.store(true, Ordering::Relaxed);
        assert!(same);
    });
}

/// Prints what a large book takes, for a look at it by hand:
/// `cargo test -p core-book --lib memory_of -- --ignored --nocapture`.
#[test]
#[ignore = "takes minutes and only prints"]
fn memory_of_a_large_book() {
    let mib = || {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
        line.unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse::<usize>()
            .unwrap()
            / 1024
    };
    let source = source(&[&[L, P, L, L, P, L] as &[_]; 33]);
    let (book, dir) = sample(&source);
    source.photos.iter().for_each(|photo| {
        let (w, h) = if photo.file.to_str() == Some("3000x4000") {
            (2700, 3600)
        } else {
            (3600, 2700)
        };
        let of = photo.id.as_u128() as u32;
        let pixel =
            |x: u32, y: u32| [(x / 9 + of) as u8, (y / 7) as u8, (x * y / 999 * of) as u8].into();
        RgbImage::from_fn(w, h, pixel)
            .save(copy_of(&dir, photo.id))
            .unwrap();
    });
    println!(
        "{} spreads, {} photos: {} MiB",
        book.spreads.len(),
        source.photos.len(),
        mib()
    );
    for round in 1..=2 {
        for i in 0..book.spreads.len() {
            preview(&book, dir.path(), Part::Spread(i), 100.0).unwrap();
            if i % 8 == 7 {
                println!("round {round}, {} spreads seen: {} MiB", i + 1, mib());
            }
        }
    }
    forget_photos();
    println!("forgotten: {} MiB", mib());
    for purpose in [Purpose::Print, Purpose::Screen, Purpose::Print] {
        let set = typeset(&book, dir.path(), purpose).unwrap();
        let pdf = set.pdf().unwrap();
        println!("{purpose:?}, {} MiB of PDF: {} MiB", pdf.len() >> 20, mib());
        drop((set, pdf));
        println!("dropped: {} MiB", mib());
        forget_photos();
        println!("forgotten: {} MiB", mib());
    }
}

#[test]
fn typst_has_nothing_to_warn_of_and_all_fonts() {
    let mut source = source(&[&[L, P, L], &[L], &[P]]);
    source.notes.push(note(0, "kurz und gut"));
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let mut sample = sample(&source);
    sample.0.routes[0].profile = vec![[0.0, 100.0], [50.0, 200.0]];
    assert_eq!(set(&sample).warnings(), [""; 0]);
    assert_eq!(FONTS.fonts.len(), 3);
    // Warnings do get here.
    let odd = compile("#set text(font: \"Nirgends\")\nx", HashMap::new());
    assert_eq!(odd.unwrap().warnings().len(), 1);
}

#[test]
fn what_is_around_a_sign_without_a_glyph_does_not_join() {
    for (text, expected) in [
        ("Hütte\u{1f3d4}Gipfel", "Hütte Gipfel"),
        ("Hütte\u{1f3d4}\u{fe0f} Gipfel", "Hütte Gipfel"),
        ("12\u{27a1}\u{fe0f}15 km", "12 15 km"),
        // Never seen, so nothing.
        ("Gip\u{200d}fel\u{feff}", "Gipfel"),
        ("\u{1f3d4}", ""),
    ] {
        assert_eq!(clean(text, false), expected);
    }
}

#[test]
fn umlauts_and_dashes_have_glyphs() {
    let all = "Größe – „Übergang“ … ÄÖÜäöüß ‚é‘ 3.798 m · 5 °C − ½ × » « ’ €";
    let mut source = source(&[&[L]]);
    source.title = Some(all.into());
    source.notes.push(note(0, all));
    let mut sample = sample(&source);
    sample.0.days[0].text.edited = Some(all.into());
    let t = set(&sample);
    assert_eq!(missing_glyphs(&t), 0);
    assert!(text(&t, 0).contains("„Übergang“"), "{}", text(&t, 0));
}

#[test]
fn signs_without_a_glyph_are_left_out_and_split_umlauts_are_joined() {
    let mut source = source(&[&[L]]);
    // As macOS writes file names.
    source.title = Some("Gro\u{308}ße \u{1f3d4}\u{fe0f} am See\u{7}\n".into());
    let t = set(&sample(&source));
    assert_eq!(missing_glyphs(&t), 0);
    assert!(text(&t, 0).contains("Größe am See"), "{}", text(&t, 0));
}

#[test]
fn an_undated_day_has_no_time_axis() {
    let mut source = source(&[&[L, L]]);
    source.photos.iter_mut().for_each(|p| p.taken = None);
    let t = set(&sample(&source));
    assert!(text(&t, 1).contains("Ohne Datum"));
    for page in 1..3 {
        assert!(!text(&t, page).contains("Uhr"), "{}", text(&t, page));
    }
    assert_eq!(dots(&t), 0);
}

#[test]
fn a_photo_without_a_time_has_no_dot_and_no_clock() {
    let mut source = source(&[&[L, L, L]]);
    source.photos[1].taken = None;
    let t = set(&sample(&source));
    assert_eq!(dots(&t), 2);
    let all = text(&t, 1) + &text(&t, 2);
    assert!(all.contains("08:00") && all.contains("10:00"), "{all}");
    assert!(!all.contains("09:00"), "{all}");
}

#[test]
fn a_day_with_a_track_only_has_an_axis_without_dots() {
    let mut source = source(&[&[L]]);
    source.photos[0].taken = None;
    source.tours.push(tour(1, &[8 * HOUR, 11 * HOUR]));
    let t = set(&sample(&source));
    assert!(text(&t, 1).starts_with("8 Uhr|9 Uhr|D"), "{}", text(&t, 1));
    assert!(text(&t, 2).starts_with("10 Uhr|11 Uhr"), "{}", text(&t, 2));
    assert_eq!(dots(&t), 0);
}

#[test]
fn a_track_without_elevation_has_no_profile() {
    let mut source = source(&[&[L]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let mut sample = sample(&source);
    let t = set(&sample);
    assert!(!text(&t, 4).contains("Höhenprofil"), "{}", text(&t, 4));
    assert!(text(&t, 4).contains("Die Strecke|Strecke|0,1 km"));
    sample.0.routes[0].profile = vec![[0.0, 100.0], [50.0, 200.0], [111.0, 150.0]];
    assert!(text(&set(&sample), 4).contains("Höhenprofil"));
}

#[test]
fn a_route_is_named_only_among_several() {
    let mut source = source(&[&[L]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    source.tours[0].name = Some("Rund um den See".into());
    assert!(!text(&set(&sample(&source)), 4).contains("Rund"));
    source.tours.push(tour(2, &[10 * HOUR, 11 * HOUR]));
    assert!(text(&set(&sample(&source)), 4).contains("Rund um den See"));
}

#[test]
fn a_track_keeps_its_angles_with_north_up() {
    let room = rect(24.0, 24.0, 250.0, 146.0);
    // At 60° north a degree of longitude is half as long as one of
    // latitude, so this is a square with a gap.
    let square = vec![
        vec![[10.0, 59.995], [10.0, 60.005]],
        vec![[10.02, 60.005], [10.02, 59.995], [10.02, 59.995]],
    ];
    let way = way(&square, &room);
    let (a, b, c, d) = (way[0][0], way[0][1], way[1][0], way[1][1]);
    let close = |a: f32, b: f32| (a - b).abs() < 0.1;
    assert!(a[1] > b[1], "north is up");
    assert!(c[0] > b[0], "east is right");
    assert!(close(a[1] - b[1], c[0] - b[0]), "{way:?}");
    assert!(close(b[1], MARK) && close(d[1], 146.0 - MARK), "{way:?}");
    assert!(close((a[0] + c[0]) / 2.0, 125.0), "in the middle: {way:?}");
    // The last point says nothing new.
    assert_eq!(way[1].len(), 2);
    // Over the edge of the calendar day it is not round the world.
    let over = self::way(&[vec![[179.99, 0.0], [-179.99, 0.01]]], &room);
    assert!(over[0][1][0] - over[0][0][0] > 100.0, "{over:?}");
    // One place only.
    assert_eq!(self::way(&[vec![[1.0, 2.0]]], &room), [[[125.0, 73.0]]]);
    assert!(self::way(&[], &room).is_empty());
}

#[test]
fn the_time_axis_goes_on_over_the_fold() {
    let mut source = source(&[&[L, L]]);
    source.photos[1].taken = Some(LocalTime(16 * HOUR));
    let t = set(&sample(&source));
    assert_eq!((dots_on(&t, 1), dots_on(&t, 2)), (1, 1));
    // From end to end; 12 Uhr would stand in the fold.
    assert!((places_of_dots(&t, 1)[0] - 15.0).abs() < 0.01);
    assert!((places_of_dots(&t, 2)[0] - 282.0).abs() < 0.01);
    assert!(text(&t, 1).starts_with("8 Uhr|10 Uhr|D"), "{}", text(&t, 1));
    assert!(
        text(&t, 2).starts_with("14 Uhr|16 Uhr|1"),
        "{}",
        text(&t, 2)
    );
}

#[test]
fn two_short_days_have_an_axis_each() {
    let t = set(&sample(&source(&[&[L, L], &[P]])));
    let (left, right) = (places_of_dots(&t, 1), places_of_dots(&t, 2));
    assert_eq!((left.len(), right.len()), (2, 1));
    assert!((left[1] - 282.0).abs() < 0.01, "{left:?}");
    assert!((right[0] - 15.0).abs() < 0.01, "{right:?}");
    assert!(text(&t, 1).starts_with("8 Uhr|9 Uhr|"), "{}", text(&t, 1));
    assert!(text(&t, 2).starts_with("8 Uhr|9 Uhr|"), "{}", text(&t, 2));
}

/// The axis of a day between two minutes of it.
fn axis(from: i64, to: i64, (x, w): (f32, f32)) -> Axis {
    let day = BookDay {
        from: Some(LocalTime(from * HOUR / 60)),
        to: Some(LocalTime(to * HOUR / 60)),
        date: None,
        heading: String::new(),
        text: String::new().into(),
        quote: None.into(),
        quote_note: None,
        second: None.into(),
        second_note: None,
        photos: Vec::new(),
    };
    Axis::of(&day, x, w).unwrap()
}

#[test]
fn the_hours_of_an_axis_are_full_ones() {
    let hours = |from, to| axis(from, to, AXIS).labels();
    // Three hours, exactly six, and a minute more.
    assert_eq!(hours(750, 930), [12, 13, 14, 15, 16]);
    assert_eq!(hours(480, 840), [8, 9, 10, 11, 12, 13, 14]);
    assert_eq!(hours(480, 841), [8, 10, 12, 14]);
    // Exactly twelve, and a minute more.
    assert_eq!(hours(360, 1080), [6, 8, 10, 12, 14, 16, 18]);
    assert_eq!(hours(360, 1081), [6, 9, 12, 15, 18]);
    assert_eq!(hours(0, 1439), [0, 3, 6, 9, 12, 15, 18, 21, 24]);
    // One moment.
    assert_eq!(hours(480, 480), [8, 9]);
    for half in [LEFT_AXIS, RIGHT_AXIS] {
        let hours = |from, to| axis(from, to, half).labels();
        assert_eq!(hours(480, 720), [8, 9, 10, 11, 12]);
        assert_eq!(hours(480, 721), [8, 10, 12]);
        assert_eq!(hours(360, 1080), [6, 8, 10, 12, 14, 16, 18]);
        assert_eq!(hours(360, 1081), [6, 9, 12, 15, 18]);
    }
    let at = |from, to| axis(from, to, (0.0, 100.0)).at(LocalTime(to * HOUR / 60));
    assert_eq!(
        (at(360, 1080), at(480, 480), at(510, 510)),
        (100.0, 0.0, 50.0)
    );
}

#[test]
fn the_hours_of_an_axis_never_touch() {
    let book = sample(&Source::default()).0;
    for place in [AXIS, LEFT_AXIS, RIGHT_AXIS] {
        for (from, to) in (0..24).flat_map(|a| (a + 1..=24).map(move |b| (a, b))) {
            let items = axis(from * 60, to * 60, place).items(&book, &[]);
            let hours: Vec<&Item> = items
                .iter()
                .filter(|item| matches!(item.what, What::Text { .. }))
                .collect();
            assert!(hours.len() >= 2, "{place:?} {from} to {to}");
            for pair in hours.windows(2) {
                // The room of each is wider than "24 Uhr".
                assert!(pair[0].x + pair[0].w + 5.0 < pair[1].x, "{from} to {to}");
            }
            for hour in hours {
                assert!(
                    hour.x + hour.w <= FOLD - TEXT_MARGIN + 0.01
                        || hour.x >= FOLD + TEXT_MARGIN - 0.01,
                    "{place:?} {from} to {to}"
                );
            }
        }
    }
}

#[test]
fn the_cover_does_not_say_the_period_twice() {
    let mut sample = sample(&source(&[&[L]]));
    assert_eq!(sample.0.period, "1. Januar 1970");
    let mut shown = |title: &str| {
        sample.0.title.edited = Some(title.into());
        text(&set(&sample), 0)
    };
    for title in [
        "Wandern am 1. Januar 1970",
        "1. Januar 1970: am See",
        "Am See (1.  Januar 1970)",
    ] {
        let all = shown(title);
        assert_eq!(all.matches("1970").count(), 1, "{all}");
    }
    for title in [
        "Wandern am 1. Januar",
        "Januar 1970",
        // Another day, another year.
        "Wandern am 11. Januar 1970",
        "Lauf 1. Januar 19700",
    ] {
        let all = shown(title);
        assert!(all.ends_with("|1. Januar 1970"), "{all}");
    }
    assert_eq!(sample.0.period, "1. Januar 1970");
}

#[test]
fn long_texts_stay_in_their_areas() {
    // Far more than a user may write.
    let words = "Über Stock und Stein bis zum See. ".repeat(300);
    let mut source = source(&[&[L, L, L, L, L, L], &[P], &[L]]);
    source.notes.push(note(1, &"Weit".repeat(40)));
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    source.tours.push(tour(2, &[8 * HOUR, 9 * HOUR]));
    source.tours[0].name = Some("x".repeat(400));
    let mut sample = sample(&source);
    for day in &mut sample.0.days {
        day.text.edited = Some(words.clone());
    }
    for photo in sample.0.photos.values_mut() {
        photo.caption.edited = Some("Donaudampfschifffahrt".repeat(20));
    }
    stay_in_their_areas(&sample);
    // With the templates for long texts.
    for spread in 0..sample.0.spreads.len() {
        relayout(&mut sample.0, spread);
    }
    stay_in_their_areas(&sample);
}

fn stay_in_their_areas(sample: &(Book, TempDir)) {
    let t = set(sample);
    for page in 0..t.pages() {
        assert!(inside_page(&t, page), "page {page}");
    }
    let room = spots(&sample.0, 0);
    let (_, room) = room.iter().find(|(s, _)| *s == Spot::DayText(0)).unwrap();
    let (x, y) = (f64::from(room.x), f64::from(room.y + BELOW_HEADING));
    let (end, low) = (f64::from(room.x + room.w), f64::from(room.y + room.h));
    // In its area and cut short, but not in the smallest size: more words would
    // not help here.
    let is_body = |t: &TextItem| t.text.contains("Stock");
    let body: Vec<_> = texts(&t, 1)
        .into_iter()
        .filter(|(t, _)| is_body(t))
        .collect();
    assert!(!body.is_empty());
    for (text, [left, top, right, bottom]) in body {
        assert!(left >= x && right <= end + 0.01 && top >= y && bottom <= low);
        assert!((text.size.to_mm() - 0.7 * 4.8).abs() < 0.01);
    }
    assert!(text(&t, 1).contains('…'));
    nothing_overlaps(&t);
}

/// The user may take the title away; the period stays where it is.
#[test]
fn a_book_without_a_title_has_a_cover() {
    let mut sample = sample(&source(&[&[L]]));
    let period = |t: &Typeset| texts(t, 0).pop().unwrap().1;
    let before = period(&set(&sample));
    for title in ["", "\u{1F44D}"] {
        sample.0.title.edited = Some(title.into());
        let t = set(&sample);
        assert_eq!(text(&t, 0), "1. Januar 1970");
        assert_eq!(period(&t), before);
        assert!(t.pdf().is_ok());
        let cover = preview(&sample.0, sample.1.path(), Part::Cover, 50.0);
        assert!(cover.is_ok());
    }
}

/// Texts of `most` characters that need the most room, the first of them as a
/// user would write it.
fn longest(most: usize, lines: bool) -> Vec<String> {
    let of = |words: &str| -> String {
        let text: String = words.chars().cycle().take(most).collect();
        // Not one less for the blank at the end.
        text.trim_end().to_owned() + if text.ends_with(' ') { "n" } else { "" }
    };
    let mut texts = vec![
        of("Früh am Morgen über den Bergrücken, später Mittagspause an der Hütte. "),
        of("DONAUDAMPFSCHIFF MIT MÄNNERGESANGSVEREIN "),
        of("n"),
        of("W"),
        // As wide as it is high.
        of("—"),
        of("W—\u{1F44D}\u{1F3D4}\u{FE0F}"),
        of("Ж漢"),
    ];
    if lines {
        texts.extend([of("W\n"), of("Rast am See.\n\n"), of("WWWWWWWWWWWWWWW\n")]);
    }
    texts
}

/// In every place such a text can have, as long as the user may write it.
#[test]
fn the_longest_texts_stay_whole_in_their_place() {
    let clock = || Some("08:00".to_owned());
    let mut items: Vec<(String, Item)> = Vec::new();
    let mut seen = HashSet::new();
    for t in crate::templates::tests::all() {
        let mut add =
            |style: &str, place: Rect, texts: Vec<String>, item: &dyn Fn(&str) -> Item| {
                let size = [place.w, place.h].map(f32::to_bits);
                if seen.insert((style.to_owned(), size, place.x > FOLD, texts.len())) {
                    items.extend(texts.into_iter().map(|text| {
                        let item = item(&text);
                        (text, item)
                    }));
                }
            };
        if let Some(place) = t.text {
            // A longer text is not in the templates for a line.
            let texts = match t.start() {
                Start::Line => longest(SHORT_TEXT, false),
                _ => longest(DAY_TEXT_MOST, true),
            };
            let body = below_heading(place);
            add("body", place, texts, &|text| {
                pages::text("body", body, text)
            });
        }
        if let Some(place) = t.quote {
            let texts = longest(QUOTE_MOST, true);
            add("quote", place, texts, &|text| {
                pages::text("quote", place, text)
            });
        }
        for photo in &t.places {
            let room = Rect {
                y: photo.y + photo.h,
                h: CAPTION,
                ..*photo
            };
            add("caption", room, longest(CAPTION_MOST, false), &|text| {
                caption_text(room, clock(), text)
            });
        }
    }
    let title = rect(20.0, 156.0, 257.0, 46.0);
    items.extend(longest(TITLE_MOST, false).into_iter().map(|text| {
        let what = What::Title {
            text: clean(&text, false),
            period: "1. bis 2. Januar 1970".into(),
            below: 18.0,
        };
        (text, item(title, what))
    }));
    assert!(items.len() > 200, "{}", items.len());

    let about: Vec<(String, &str, [f64; 4])> = items
        .iter()
        .map(|(text, item)| {
            let style = match &item.what {
                What::Text { style, .. } => style,
                _ => "title",
            };
            let from = if item.x > FOLD { FOLD } else { 0.0 };
            let (x, y) = (item.x - from, item.y);
            let place = [x, y, x + item.w, y + item.h].map(f64::from);
            (text.clone(), style, place)
        })
        .collect();
    let right: Vec<bool> = items.iter().map(|(_, item)| item.x > FOLD).collect();
    let data = Data {
        title: String::new(),
        bleed: 0.0,
        cover: None,
        spreads: items.into_iter().map(|(_, item)| vec![item]).collect(),
        back: false,
    };
    let data = serde_json::to_vec(&data).unwrap();
    let t = compile(TEMPLATE, HashMap::from([(DATA_NAME.into(), data)])).unwrap();
    let letters = |text: &str| -> String {
        let seen = |c: &char| !c.is_whitespace() && *c != '\u{200b}';
        text.chars().filter(seen).collect()
    };
    let mut bad = Vec::new();
    for (i, (wanted, style, [left, top, right_end, low])) in about.iter().enumerate() {
        let page = 2 * i + usize::from(right[i]);
        let found = texts(&t, page);
        let inside = found.iter().all(|(_, [x, y, end, bottom])| {
            *x >= left - 0.01
                && *y >= top - 0.01
                && *end <= right_end + 0.01
                && *bottom <= low + 0.01
        });
        let printed: String = found.iter().map(|(t, _)| letters(&t.text)).collect();
        let whole = printed.contains(&letters(&clean(wanted, false)));
        if !inside || !whole {
            let start: String = wanted.chars().take(12).collect();
            bad.push(format!(
                "{style} {:.0}x{:.0} {start:?} {inside} {whole}",
                right_end - left,
                low - top
            ));
        }
        // What one would write is not smaller than 6 pt.
        let small = found.iter().any(|(t, _)| t.size.to_pt() < 6.0);
        if small && wanted.starts_with("Früh") {
            bad.push(format!(
                "{style} {:.0} mm wide is too small",
                right_end - left
            ));
        }
    }
    assert!(bad.is_empty(), "{} {bad:#?}", bad.len());
}

/// No text lies on another one.
pub(super) fn nothing_overlaps(t: &Typeset) {
    for page in 0..t.pages() {
        let texts = texts(t, page);
        for (i, (a, p)) in texts.iter().enumerate() {
            for (b, q) in &texts[i + 1..] {
                let apart = p[2] <= q[0] + 0.01
                    || q[2] <= p[0] + 0.01
                    || p[3] <= q[1] + 0.01
                    || q[3] <= p[1] + 0.01;
                assert!(apart, "page {page}: {} / {}", a.text, b.text);
            }
        }
    }
}

#[test]
fn a_text_is_made_smaller_before_it_is_cut() {
    let mut sample = sample(&source(&[&[L]]));
    sample.0.days[0].text.edited = Some("Über Stock und Stein. ".repeat(64));
    relayout(&mut sample.0, 0);
    let t = set(&sample);
    let size = |t: &Typeset| {
        let texts = texts(t, 1);
        let body = texts.iter().find(|(t, _)| t.text.contains("Stock"));
        body.unwrap().0.size.to_mm()
    };
    assert!((3.4..4.7).contains(&size(&t)), "{}", size(&t));
    assert!(!text(&t, 1).contains('…'));
    sample.0.days[0].text.edited = Some("Über Stock und Stein.".into());
    assert!((size(&set(&sample)) - 4.8).abs() < 0.01);
}

/// Puts photo 9, taken at 20:00, in the place of the first one.
fn replaced(sample: &mut (Book, TempDir)) -> [Uuid; 2] {
    let (book, dir) = sample;
    let (first, spare) = (book.days[0].photos[0], Uuid::from_u128(9));
    let mut photo = book.photos[&first].clone();
    photo.taken = Some(LocalTime(20 * HOUR));
    photo.caption = "Abends am See".to_owned().into();
    book.photos.insert(spare, photo);
    book.photos.get_mut(&first).unwrap().caption = "Morgens".to_owned().into();
    std::fs::rename(copy_of(dir, first), copy_of(dir, spare)).unwrap();
    book.cover.edited = Some(None);
    // Else it names the hours of the day.
    book.days[0].text = String::new().into();
    let Spread::Day { laid, .. } = &mut book.spreads[0] else {
        unreachable!()
    };
    laid.slots[0].photo.edited = Some(spare);
    [first, spare]
}

#[test]
fn a_replaced_photo_stands_on_the_page_and_in_the_time_line() {
    let source = source(&[&[L, L, L]]);
    let mut sample = sample(&source);
    sample.0.days[0].to = Some(LocalTime(20 * HOUR));
    let [first, spare] = replaced(&mut sample);
    for _ in 0..2 {
        let spots = spots(&sample.0, 0);
        let shown: Vec<Uuid> = spots
            .iter()
            .filter_map(|(spot, _)| match spot {
                Spot::Photo(id) => Some(*id),
                _ => None,
            })
            .collect();
        assert!(shown.contains(&spare) && !shown.contains(&first));
        assert!(spots.iter().any(|(s, _)| *s == Spot::Caption(spare)));
        // The copy of the first one is gone, so nothing asks for it.
        let t = set(&sample);
        let all = text(&t, 1) + &text(&t, 2);
        assert!(
            all.contains("20:00") && all.contains("Abends am See"),
            "{all}"
        );
        assert!(!all.contains("08:00") && !all.contains("Morgens"), "{all}");
        // The end of the axis, and none at its start.
        assert_eq!(dots(&t), 3);
        assert!((places_of_dots(&t, 2).last().unwrap() - 282.0).abs() < 0.01);
        assert!(places_of_dots(&t, 1)[0] > 16.0);
        relayout(&mut sample.0, 0);
    }
}

#[test]
fn a_replaced_photo_is_named_by_the_day_it_is_on() {
    let mut sample = sample(&source(&[&[L, L]]));
    let [_, spare] = replaced(&mut sample);
    let photo = sample.0.photos.get_mut(&spare).unwrap();
    (photo.width, photo.height) = (400, 300);
    let coarse = too_coarse(&sample.0);
    assert_eq!(coarse.len(), 1);
    assert_eq!(coarse[0].0, "Donnerstag, 1. Januar");
    std::fs::remove_file(copy_of(&sample.1, spare)).unwrap();
    let error = typeset(&sample.0, sample.1.path(), Purpose::Screen).unwrap_err();
    assert!(error.to_string().contains("Donnerstag"), "{error}");
}

#[test]
fn a_photo_left_out_is_neither_on_the_page_nor_in_the_time_line() {
    let source = source(&[&[L, L, L]]);
    let mut sample = sample(&source);
    let id = source.photos[1].id;
    // So that no dot is on both pages, in the fold.
    sample.0.days[0].to = Some(LocalTime(13 * HOUR));
    sample.0.photos.get_mut(&id).unwrap().left_out = true;
    // Also before the others get its room.
    for _ in 0..2 {
        assert!(
            !spots(&sample.0, 0)
                .iter()
                .any(|(s, _)| *s == Spot::Photo(id))
        );
        let t = set(&sample);
        assert_eq!(dots(&t), 2);
        assert!(!(text(&t, 1) + &text(&t, 2)).contains("09:00"));
        relayout(&mut sample.0, 0);
    }
    // Back again without a place, it must not be missing without a word.
    sample.0.photos.get_mut(&id).unwrap().left_out = false;
    assert!(typeset(&sample.0, sample.1.path(), Purpose::Screen).is_err());
    relayout(&mut sample.0, 0);
    assert_eq!(dots(&set(&sample)), 3);
}

#[test]
fn a_spread_left_out_is_not_printed() {
    let mut source = source(&[&[L; 3], &[L], &[L]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let (mut book, dir) = sample(&source);
    book.cover.edited = Some(None);
    for photo in book.photos.values_mut() {
        (photo.width, photo.height) = (400, 300);
    }
    assert_eq!(book.spreads.len(), 3);
    for i in 0..3 {
        let mut book = book.clone();
        let before = typeset(&book, dir.path(), Purpose::Screen).unwrap().pages();
        let coarse = too_coarse(&book).len();
        let photos = match &mut book.spreads[i] {
            Spread::Day { left_out, laid, .. } => {
                *left_out = true;
                laid.slots.len()
            }
            Spread::TwoDays { left_out, .. } => {
                *left_out = true;
                2
            }
            Spread::Route { left_out, .. } | Spread::Tours { left_out, .. } => {
                *left_out = true;
                0
            }
        };
        assert_eq!(
            typeset(&book, dir.path(), Purpose::Screen).unwrap().pages(),
            before - 2
        );
        assert_eq!(too_coarse(&book).len(), coarse - photos);
    }
}

#[test]
fn a_photo_that_is_not_there_is_an_error_with_its_day() {
    let source = source(&[&[L, L]]);
    let (mut book, dir) = sample(&source);
    std::fs::remove_file(copy_of(&dir, source.photos[1].id)).unwrap();
    let error = |book: &Book| {
        let made = typeset(book, dir.path(), Purpose::Screen);
        made.unwrap_err().to_string()
    };
    let told = error(&book);
    assert!(told.contains("Donnerstag, 1. Januar"), "{told}");
    assert!(!told.contains(dir.path().to_str().unwrap()), "{told}");
    book.cover.edited = Some(Some(source.photos[1].id));
    assert!(error(&book).contains("Einband"), "{}", error(&book));
}

#[test]
fn a_layout_that_is_not_known_is_an_error() {
    let (mut book, dir) = sample(&source(&[&[L, L]]));
    let Spread::Day { laid, .. } = &mut book.spreads[0] else {
        unreachable!()
    };
    laid.template.edited = Some("9z".into());
    let error = typeset(&book, dir.path(), Purpose::Screen).unwrap_err();
    assert!(error.to_string().contains("9z"), "{error}");
    book.spreads = vec![Spread::Route {
        route: 0,
        left_out: false,
    }];
    assert!(typeset(&book, dir.path(), Purpose::Screen).is_err());
}

#[test]
fn nothing_outside_is_read() {
    for template in [
        r#"#read("/etc/hostname")"#,
        r#"#read("../../../../etc/hostname")"#,
        r#"#image("/etc/hostname")"#,
        r#"#include "/etc/hostname""#,
        r#"#import "@preview/example:0.1.0": add"#,
    ] {
        let error = compile(template, HashMap::new()).unwrap_err();
        assert!(matches!(error, BookError::Typeset(_)), "{error}");
    }
    assert!(compile("#read(\"a\")", HashMap::from([("a".into(), b"b".to_vec())])).is_ok());
}

#[test]
fn the_same_book_gives_the_same_pdf() {
    let mut source = source(&[&[L, P, L]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let sample = sample(&source);
    let first = set(&sample).pdf().unwrap();
    // Not from what Typst remembers.
    typst::comemo::evict(0);
    assert_eq!(first, set(&sample).pdf().unwrap());
}

#[test]
fn a_pdf_tells_its_title_and_nothing_else() {
    let mut source = source(&[&[L]]);
    source.title = Some("Vier Tage".into());
    let (book, dir) = sample(&source);
    let pdf = typeset(&book, dir.path(), Purpose::Print).unwrap();
    let bytes = pdf.pdf().unwrap();
    let pdf = Document::load_mem(&bytes).unwrap();
    let info = pdf.trailer.get(b"Info").unwrap().as_reference().unwrap();
    let info = pdf.get_dictionary(info).unwrap();
    let title = info.get(b"Title").and_then(Object::as_str).unwrap();
    assert_eq!(title, b"Vier Tage");
    let keys: Vec<_> = info.iter().map(|(key, _)| key.as_slice()).collect();
    for key in [&b"Author"[..], b"CreationDate", b"ModDate"] {
        assert!(!keys.contains(&key), "{keys:?}");
    }
    let path = dir.path().to_str().unwrap().as_bytes();
    assert!(!bytes.windows(path.len()).any(|part| part == path));
}

#[test]
fn a_page_is_a_picture_with_its_bleed() {
    let (book, dir) = sample(&source(&[&[L]]));
    let size = |purpose, dpi| {
        let t = typeset(&book, dir.path(), purpose).unwrap();
        let png = t.png(0, dpi).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let at = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
        (at(16), at(20))
    };
    assert_eq!(size(Purpose::Screen, 25.4), (297, 210));
    assert_eq!(size(Purpose::Print, 50.8), (606, 432));
    let t = typeset(&book, dir.path(), Purpose::Screen).unwrap();
    for (page, dpi) in [(4, 50.0), (0, 0.0), (0, f32::NAN), (0, 1e9)] {
        assert!(t.png(page, dpi).is_err(), "{page} {dpi}");
    }
}

#[test]
fn too_coarse_names_the_day_and_the_resolution() {
    let mut source = source(&[&[L, L]]);
    let (mut book, _) = sample(&source);
    assert_eq!(too_coarse(&book), []);
    // 700 px on the 140 mm of the cover, and on the 268 mm of a whole page.
    let second = book.photos.get_mut(&source.photos[1].id).unwrap();
    (second.width, second.height) = (700, 525);
    book.cover.edited = Some(Some(source.photos[1].id));
    assert_eq!(
        too_coarse(&book),
        [
            ("Einband".to_owned(), 127),
            ("Donnerstag, 1. Januar".to_owned(), 66)
        ]
    );
    // Without a date there is a name, too.
    source.photos.iter_mut().for_each(|p| p.taken = None);
    let (mut book, _) = sample(&source);
    book.cover.edited = Some(None);
    for photo in book.photos.values_mut() {
        (photo.width, photo.height) = (700, 525);
    }
    assert_eq!(too_coarse(&book)[1], ("Ohne Datum".to_owned(), 66));
}

fn from_png(png: &[u8]) -> RgbImage {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    let rgb = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]]);
    RgbImage::from_raw(info.width, info.height, rgb.collect()).unwrap()
}

pub(crate) fn from_jpeg(jpeg: &[u8]) -> RgbImage {
    image::load_from_memory(jpeg).unwrap().into_rgb8()
}

pub(crate) fn mean_difference(a: &RgbImage, b: &RgbImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let off = a
        .iter()
        .zip(b.iter())
        .map(|(a, b)| f64::from(a.abs_diff(*b)));
    off.sum::<f64>() / a.len() as f64
}

#[test]
fn a_part_looks_like_its_pages_in_the_book() {
    let mut source = source(&[&[L, P, L], &[L], &[P]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let sample = sample(&source);
    let t = set(&sample);
    assert_eq!(t.pages(), 8);
    let page = |page| from_png(&t.png(page, 60.0).unwrap());
    let seen = |part| from_jpeg(&preview(&sample.0, sample.1.path(), part, 60.0).unwrap());
    assert!(mean_difference(&seen(Part::Cover), &page(0)) < 2.0);
    assert!(mean_difference(&seen(Part::Back), &page(7)) < 2.0);
    for spread in 0..3 {
        let (left, right) = (page(1 + 2 * spread), page(2 + 2 * spread));
        let part = seen(Part::Spread(spread));
        assert_eq!(part.width(), left.width() + right.width());
        let half = |x| imageops::crop_imm(&part, x, 0, left.width(), part.height()).to_image();
        let empty = RgbImage::from_pixel(left.width(), left.height(), [255; 3].into());
        for (half, page) in [(half(0), &left), (half(left.width()), &right)] {
            let off = mean_difference(&half, page);
            assert!(off < 2.0, "{spread}: {off}");
            // Not only because there is little on the page.
            assert!(3.0 * off < mean_difference(&empty, page), "{spread}: {off}");
        }
    }
}

#[test]
fn a_spread_left_out_looks_as_before() {
    let mut sample = sample(&source(&[&[L, P, L]]));
    let seen = |book: &Book| preview(book, sample.1.path(), Part::Spread(0), 40.0).unwrap();
    let before = (seen(&sample.0), part_key(&sample.0, Part::Spread(0)));
    let Spread::Day { left_out, .. } = &mut sample.0.spreads[0] else {
        unreachable!()
    };
    *left_out = true;
    let after = (seen(&sample.0), part_key(&sample.0, Part::Spread(0)));
    assert!(before == after);
}

#[test]
fn a_part_that_cannot_be_drawn_is_an_error() {
    let source = source(&[&[L, L]]);
    let (book, dir) = sample(&source);
    let told = |part, dpi| {
        let made = preview(&book, dir.path(), part, dpi);
        made.unwrap_err().to_string()
    };
    assert!(told(Part::Spread(1), 60.0).contains("no spread 1"));
    for dpi in [0.0, f32::NAN, 1e9] {
        assert!(told(Part::Spread(0), dpi).contains("dpi"), "{dpi}");
    }
    std::fs::remove_file(copy_of(&dir, source.photos[1].id)).unwrap();
    let told = told(Part::Spread(0), 60.0);
    assert!(told.contains("Donnerstag, 1. Januar"), "{told}");
    // It is not on this one.
    assert!(preview(&book, dir.path(), Part::Back, 60.0).is_ok());
}

#[test]
fn only_the_part_that_changed_has_a_new_key() {
    let mut source = source(&[&[L; 3], &[L; 3], &[L; 3]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let (book, _) = sample(&source);
    assert_eq!(book.spreads.len(), 4);
    let (route, on_cover) = (1, book.cover.suggested.unwrap());
    assert!(matches!(book.spreads[route], Spread::Route { .. }));
    // The cover, the spreads, the back.
    let keys = |book: &Book| -> Vec<String> {
        let spreads = (0..4).map(Part::Spread);
        let parts = [Part::Cover].into_iter().chain(spreads).chain([Part::Back]);
        parts.map(|part| part_key(book, part)).collect()
    };
    let before = keys(&book);
    assert_eq!(before, keys(&book.clone()));
    // The places in `keys` of what `change` gave a new one.
    let changed = |change: &dyn Fn(&mut Book)| -> Vec<usize> {
        let mut book = book.clone();
        change(&mut book);
        let after = keys(&book);
        (0..6).filter(|&i| before[i] != after[i]).collect()
    };
    let photo = |day: usize| {
        let mut photos = book.days[day].photos.iter();
        *photos.find(|id| **id != on_cover).unwrap()
    };
    let (second, third) = (photo(1), photo(2));
    let caption = |b: &mut Book| {
        b.photos.get_mut(&second).unwrap().caption.edited = Some("Am See".into());
    };
    assert_eq!(changed(&caption), [3]);
    let crop = |b: &mut Book| {
        b.photos.get_mut(&third).unwrap().crop.edited = Some(Crop { x: 0.2, y: 0.5 });
    };
    assert_eq!(changed(&crop), [4]);
    // By one with the same time and words.
    let replaced = |b: &mut Book| {
        let twin = Uuid::from_u128(999);
        b.photos.insert(twin, b.photos[&second].clone());
        let Spread::Day { laid, .. } = &mut b.spreads[2] else {
            unreachable!()
        };
        let slot = laid.slots.iter_mut();
        let slot = slot.filter(|s| s.photo.suggested == second);
        slot.for_each(|s| s.photo.edited = Some(twin));
    };
    assert_eq!(changed(&replaced), [3]);
    assert_eq!(changed(&|b| b.title.edited = Some("Neu".into())), [0]);
    assert_eq!(changed(&|b| b.cover.edited = Some(None)), [0]);
    assert_eq!(
        changed(&|b| b.days[2].text.edited = Some("Regen".into())),
        [4]
    );
    assert_eq!(
        changed(&|b| b.routes[0].map = Some("map-0.jpg".into())),
        [1 + route]
    );
    let credited = |b: &mut Book| b.routes[0].credit = Some("Karte".into());
    assert!(changed(&credited).is_empty(), "there is no map");
    // On no page at all.
    assert!(changed(&|b| b.photos.get_mut(&second).unwrap().score = 0.1).is_empty());
}

/// A book with the page of a way as its second spread, and its folder.
fn with_way() -> (Book, TempDir) {
    let mut source = source(&[&[L]]);
    source.tours.push(tour(1, &[8 * HOUR, 9 * HOUR]));
    let (mut book, dir) = sample(&source);
    assert!(matches!(book.spreads[1], Spread::Route { .. }));
    book.routes[0].credit = Some("© OpenStreetMap-Mitwirkende".into());
    (book, dir)
}

fn is_green(pixel: [u8; 3]) -> bool {
    let [r, g, b] = pixel;
    g > 120 && r < 60 && b < 60
}

#[test]
fn a_map_takes_the_place_of_the_line_and_names_its_source() {
    let (mut book, dir) = with_way();
    // A square: what is red does not belong to the shape of the place.
    let (w, h) = map_place();
    let edge = (500.0 * (1.0 - h / w) / 2.0) as u32;
    let map = RgbImage::from_fn(500, 500, |_, y| match (edge..500 - edge).contains(&y) {
        true => [20, 160, 20].into(),
        false => [200, 20, 20].into(),
    });
    map.save(dir.path().join("map-0.jpg")).unwrap();
    book.routes[0].map = Some("map-0.jpg".into());

    let seen = from_jpeg(&preview(&book, dir.path(), Part::Spread(1), 50.8).unwrap());
    // Two pixels per millimetre.
    let at = |x: f32, y: f32| seen.get_pixel((2.0 * x) as u32, (2.0 * y) as u32).0;
    let (left, top) = (MAP.x + 1.5, MAP.y + 1.5);
    let (right, low) = (MAP.x + MAP.w - 1.5, MAP.y + MAP.h - 1.5);
    for (x, y) in [(left, top), (right, top), (left, low)] {
        assert!(is_green(at(x, y)), "{x} {y}: {:?}", at(x, y));
    }
    // The way lies across the place; nothing of it is left.
    for y in (30..160).step_by(2) {
        for x in (30..268).step_by(2) {
            assert!(is_green(at(x as f32, y as f32)), "{x} {y}");
        }
    }
    assert_eq!(at(MAP.x - 2.0, MAP.y + 50.0), [255; 3]);

    let t = typeset(&book, dir.path(), Purpose::Print).unwrap();
    assert_eq!(t.warnings(), [""; 0]);
    let credit = |t: &Typeset| {
        let texts = texts(t, 3).into_iter();
        texts
            .filter(|(t, _)| t.text.contains("OpenStreetMap"))
            .collect::<Vec<_>>()
    };
    let [(line, [_, y, x, low])] = &credit(&t)[..] else {
        unreachable!()
    };
    assert!(line.size.to_pt() >= 6.0);
    let (right, bottom) = (f64::from(MAP.x + MAP.w), f64::from(MAP.y + MAP.h));
    assert!((right - 3.0..=right).contains(x) && *y > bottom - 6.0 && *low <= bottom);
    // Without a map there is nobody to name.
    book.routes[0].map = None;
    let t = typeset(&book, dir.path(), Purpose::Print).unwrap();
    assert!(credit(&t).is_empty());
}

#[test]
fn a_long_credit_stays_on_its_map() {
    let (mut book, dir) = with_way();
    let map = RgbImage::new(250, 146);
    map.save(dir.path().join("map-0.jpg")).unwrap();
    book.routes[0].map = Some("map-0.jpg".into());
    book.routes[0].credit = Some("© Alle, die mitgezeichnet haben, ".repeat(12));
    let t = typeset(&book, dir.path(), Purpose::Screen).unwrap();
    let texts = texts(&t, 3);
    assert!(texts.len() > 1);
    for (_, [left, _, right, low]) in texts {
        assert!(left >= f64::from(MAP.x) && right <= f64::from(MAP.x + MAP.w));
        assert!(low <= f64::from(MAP.y + MAP.h));
    }
}

#[test]
fn without_its_file_a_map_is_the_line_again() {
    let (mut book, dir) = with_way();
    let line = preview(&book, dir.path(), Part::Spread(1), 60.0).unwrap();
    let folder = dir.path().join("inner");
    std::fs::create_dir(&folder).unwrap();
    RgbImage::new(250, 146)
        .save(dir.path().join("map-0.jpg"))
        .unwrap();
    std::fs::write(folder.join("no-picture.jpg"), "not a picture").unwrap();
    let whole = dir.path().join("map-0.jpg");
    for map in [
        "map-7.jpg",
        "no-picture.jpg",
        "",
        "..",
        // Such a file is there, but it is none of the book.
        "../map-0.jpg",
        whole.to_str().unwrap(),
    ] {
        book.routes[0].map = Some(map.into());
        let seen = preview(&book, &folder, Part::Spread(1), 60.0).unwrap();
        assert!(seen == line, "{map}");
    }
    assert!(preview(&book, dir.path(), Part::Spread(0), 60.0).is_ok());
    book.routes[0].map = Some("map-7.jpg".into());
    let t = typeset(&book, dir.path(), Purpose::Print).unwrap();
    assert!(!text(&t, 3).contains("OpenStreetMap"));
    // The line itself is there: the same page with a map differs.
    book.routes[0].map = Some("map-0.jpg".into());
    assert!(preview(&book, dir.path(), Part::Spread(1), 60.0).unwrap() != line);
}
