use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use image::RgbImage;
use tempfile::TempDir;

use super::*;
use crate::calendar::book::tests::birthday;
use crate::calendar::shortlist::tests::{at, offer};
use crate::calendar::{Land, calendar_pdf};
use crate::model::{Kind, ModelError};
use crate::picture::Measured;
use crate::picture::tests::needs_ffmpeg;
use crate::render::Purpose;
use crate::select::Judgement;
use crate::work::{OnGone, Stage};

mod doubles;
mod missing;
mod stopped;

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const FACE: [f32; 4] = [0.4, 0.3, 0.2, 0.25];

/// A pattern of its own for each number.
fn drawn(number: usize, (w, h): (u32, u32)) -> RgbImage {
    let bits = (number as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let tint = [
        60 + 13 * (number as u32 % 14),
        90,
        200 - 11 * (number as u32 % 15),
    ];
    RgbImage::from_fn(w, h, |x, y| {
        let cell = x * 8 / w + y * 8 / h * 8;
        let lit = if bits >> cell & 1 == 1 { 50 } else { 0 };
        image::Rgb(tint.map(|part| (part + lit) as u8))
    })
}

/// Photos with files, and the folder of a calendar.
struct Files {
    dir: TempDir,
    offers: Vec<Offer>,
}

impl Files {
    fn new() -> Files {
        let dir = tempfile::tempdir().unwrap();
        let offers = Vec::new();
        Files { dir, offers }
    }

    /// So many photos for each of these months, a day apart.
    fn with(months: &[(u8, usize)]) -> Files {
        let mut files = Files::new();
        for &(month, count) in months {
            for day in 1..=count {
                files.add((64, 48), at(2027, month, day as u8, 600));
            }
        }
        files
    }

    fn add(&mut self, size: (u32, u32), taken: crate::LocalTime) -> &mut Offer {
        let number = self.offers.len() + 1;
        let file = self.dir.path().join(format!("private-{number}.png"));
        drawn(number, size).save(&file).unwrap();
        let known = offer(number, taken);
        self.offers.push(Offer { file, ..known });
        self.offers.last_mut().unwrap()
    }

    fn of_month(&self, month: u8) -> impl Iterator<Item = &Offer> {
        let of = move |offer: &&Offer| u8::from(offer.taken.date().month()) == month;
        self.offers.iter().filter(of)
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.dir.path().join(name);
        std::fs::create_dir_all(folder.join(PHOTOS)).unwrap();
        folder
    }

    fn make(
        &self,
        folder: &str,
        judge: Option<&dyn Judge>,
        done: &mut Done,
        run: &Run,
    ) -> Result<(Calendar, Vec<String>), Halt> {
        let own = [birthday(1, "Emma", (8, 21))];
        let dir = self.folder(folder);
        produce_calendar(&order(), &own, &self.offers, &dir, judge, done, run)
    }

    fn plain(&self) -> (Calendar, Vec<String>) {
        let mut done = Done::default();
        let made = self.make("plain", None, &mut done, &Run::to_the_end());
        made.unwrap()
    }
}

fn order() -> CalendarOrder {
    CalendarOrder {
        first: (2028, 1),
        title: "2028".to_owned(),
        below: "Unser Jahr".to_owned(),
        persons: Vec::new(),
        holidays: Holidays {
            land: Some(Land::Bayern),
            regional: BTreeSet::new(),
        },
    }
}

/// Its answer depends on the picture alone.
#[derive(Default)]
struct Model {
    asked: RefCell<Vec<Vec<u8>>>,
    /// Gone after so many answers.
    answers: Cell<Option<usize>>,
}

impl Model {
    fn gone_after(answers: usize) -> Model {
        let model = Model::default();
        model.answers.set(Some(answers));
        model
    }

    fn asked(self) -> Vec<Vec<u8>> {
        self.asked.into_inner()
    }
}

impl Judge for Model {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        match self.answers.get() {
            Some(0) => return Err(ModelError::Gone("secret words".into())),
            left => self.answers.set(left.map(|n| n - 1)),
        }
        self.asked.borrow_mut().push(jpeg.to_vec());
        let sum: u32 = jpeg.iter().map(|byte| u32::from(*byte)).sum();
        Ok(Judgement::new(1.0 + (sum % 9) as f32, Kind::Other))
    }
}

/// All photos on the pages.
fn standing(calendar: &Calendar) -> Vec<Uuid> {
    let sheets = calendar.sheets.iter().flat_map(|sheet| &sheet.photos);
    sheets
        .chain([&calendar.cover.photo])
        .filter_map(|id| *id)
        .collect()
}

#[test]
fn a_calendar_is_made_of_the_photos_there_are() {
    needs_ffmpeg!();
    let mut files = Files::with(&[(1, 2), (2, 16), (3, 2), (5, 2), (8, 1)]);
    let large = files.add((3700, 555), at(2027, 6, 3, 600));
    large.faces = vec![FACE];
    large.persons = vec![EMMA];
    let large = large.id;
    let (calendar, remarks) = files.plain();

    assert_eq!((calendar.version, calendar.id), (1, Uuid::nil()));
    assert_eq!(
        (calendar.first, calendar.title.as_str()),
        ((2028, 1), "2028")
    );
    assert_eq!(calendar.below, "Unser Jahr");
    assert_eq!(calendar.holidays.land, Some(Land::Bayern));
    assert_eq!((calendar.own.len(), calendar.hidden.len()), (1, 0));
    assert_eq!(calendar.sheets.len(), 12);
    assert_ne!(calendar.cover.colour, [0; 3]);
    for sheet in &calendar.sheets {
        assert_ne!(sheet.colour, [0; 3]);
        assert_eq!(sheet.photos.len(), sheet.cut.count());
        assert_eq!(sheet.from.len(), sheet.cut.count());
    }
    // The only photo within two months of October is that of August.
    assert_eq!(calendar.sheets[9].photos, [None]);
    let borrowed = &calendar.sheets[3];
    let from = borrowed.from[0].unwrap();
    assert!([2, 3, 5, 6].contains(&from.1), "{from:?}");
    assert_eq!(calendar.sheets[7].from[0], None);
    assert!(
        remarks.contains(&"Ohne Foto geblieben: September 2028, Oktober 2028.".to_owned()),
        "{remarks:?}"
    );

    // The copy is smaller than the photo, the faces are shares of both.
    let photo = &calendar.photos[&large];
    assert_eq!((photo.width, photo.height), (3600, 540));
    assert_eq!(photo.faces, [FACE]);
    assert_eq!(photo.taken, Some(at(2027, 6, 3, 600)));
    assert!(
        photo.weight > 0.7 && photo.weight <= 1.0,
        "{}",
        photo.weight
    );
    assert!(photo.crop.is_none() && !photo.tones.is_empty());

    let on_pages = standing(&calendar);
    let different: HashSet<Uuid> = on_pages.iter().copied().collect();
    assert_eq!(on_pages.len(), different.len());
    let copies = files.folder("plain").join(PHOTOS);
    for (id, photo) in &calendar.photos {
        assert!(copies.join(format!("{id}.jpg")).is_file());
        assert!(!photo.months.is_empty());
    }
    assert!(on_pages.iter().all(|id| calendar.photos.contains_key(id)));
    // Beside those on the pages at most eight for each month.
    let spare = calendar.photos.iter();
    let spare = spare.filter(|(id, _)| !different.contains(id));
    let mut for_month = [0; 12];
    for month in spare.flat_map(|(_, photo)| &photo.months) {
        for_month[*month] += 1;
    }
    assert_eq!(for_month.iter().max(), Some(&8), "{for_month:?}");
    // Its pages can be set.
    let pdf = calendar_pdf(&calendar, &files.folder("plain"), Purpose::Screen);
    assert!(pdf.unwrap().starts_with(b"%PDF"));
}

#[test]
fn the_same_photos_give_the_same_calendar() {
    needs_ffmpeg!();
    let mut files = Files::with(&[(1, 3), (2, 2), (7, 3)]);
    let first = files.plain();
    files.offers.reverse();
    assert_eq!(files.plain(), first);
}

#[test]
fn without_photos_all_sheets_are_empty() {
    let (calendar, remarks) = Files::new().plain();
    assert!(standing(&calendar).is_empty() && calendar.photos.is_empty());
    assert_eq!(calendar.sheets.len(), 12);
    assert_eq!(remarks.len(), 2, "{remarks:?}");
    assert!(remarks[1].contains("Deckblatt"), "{remarks:?}");
}

/// 400 photos as if a run was stopped after all of them were copied.
fn all_copied(folder: &str) -> (Files, Done) {
    let mut files = Files::new();
    let taken = |i: usize| at(2027, 1 + (i % 12) as u8, 1 + (i / 12 % 28) as u8, 600);
    files.offers = (0..400).map(|i| offer(i + 1, taken(i))).collect();
    let copies = files.folder(folder).join(PHOTOS);
    let mut done = Done::default();
    for (i, offer) in files.offers.iter().enumerate() {
        let copy = copies.join(format!("{}.jpg", offer.id));
        drawn(i, (32, 24)).save(copy).unwrap();
        let measured = Measured {
            width: 32,
            height: 24,
            sharpness: i as f32,
            exposure: 1.0,
            print: (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15),
            middle: 0.5,
        };
        done.measured.insert(offer.id, measured);
    }
    (files, done)
}

/// All that a calendar names.
fn named(calendar: &Calendar) -> Vec<Uuid> {
    calendar.photos.keys().copied().collect()
}

#[test]
fn a_model_is_asked_150_times_and_for_what_a_calendar_would_name() {
    let (files, mut done) = all_copied("copies");
    let model = Model::default();
    let told = Mutex::new(Vec::new());
    let run = Run {
        progress: &|stage, n, all| told.lock().unwrap().push((stage, n, all)),
        ..Run::to_the_end()
    };
    let made = files.make("copies", Some(&model), &mut done, &run);
    let whole = made.unwrap();
    // Those that are to win a place by their marks, then those that got one without.
    let asked = model.asked().len();
    assert!((151..=250).contains(&asked), "{asked}");
    assert!(named(&whole.0).iter().all(|id| done.marks.contains_key(id)));
    let told = told.into_inner().unwrap();
    // 25 for each of the twelve sheets.
    let photos = (1..=300).map(|n| (Stage::Photos, n, 300));
    let judged = (0..=150).map(|n| (Stage::Judge, n, 150));
    let expected: Vec<_> = photos.chain(judged).collect();
    assert_eq!(told[..expected.len()], expected);

    // Marks a run for another order left of other photos do not count.
    for offer in &files.offers {
        let mark = Judgement::new(9.0, Kind::People);
        done.marks.entry(offer.id).or_insert(Some(mark));
    }
    let model = Model::default();
    let made = files.make("copies", Some(&model), &mut done, &Run::to_the_end());
    assert_eq!(made.unwrap(), whole);
    assert!(model.asked().is_empty());
}

/// Finds every third photo unsuitable, and all others the better the darker.
struct Strict;

impl Judge for Strict {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        let sum: u32 = jpeg.iter().map(|byte| u32::from(*byte)).sum();
        Ok(match sum % 3 {
            0 => Judgement::new(9.0, Kind::Unsuitable),
            _ => Judgement::new(1.0 + (sum % 9) as f32, Kind::Landscape),
        })
    }
}

#[test]
fn nothing_unsuitable_gets_in_without_having_been_judged() {
    let (files, mut done) = all_copied("copies");
    let run = Run::to_the_end();
    let made = files.make("copies", Some(&Strict), &mut done, &run);
    let whole = made.unwrap();
    for id in named(&whole.0) {
        let mark = done.marks[&id].unwrap();
        assert_ne!(mark.kind, Kind::Unsuitable);
    }
    assert!(named(&whole.0).len() > 50);
    // All is known now, and it is the same calendar.
    let again = files.make("copies", Some(&Strict), &mut done, &run);
    assert_eq!(again.unwrap(), whole);
    // What is known of a photo keeps it out also if nobody is asked any more.
    let plain = files.make("copies", None, &mut done, &run).unwrap();
    let unfit = |id: &Uuid| {
        let mark = done.marks.get(id).copied().flatten();
        mark.is_some_and(|mark| mark.kind == Kind::Unsuitable)
    };
    assert!(!named(&plain.0).iter().any(unfit));
}

#[test]
fn the_folder_of_a_deleted_calendar_is_not_made_again() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 1)]);
    let dir = files.dir.path().join("deleted");
    let run = Run::to_the_end();
    let mut done = Done::default();
    let made = produce_calendar(&order(), &[], &files.offers, &dir, None, &mut done, &run);
    assert!(matches!(made, Err(Halt::Failed(BookError::Io(_)))));
    assert!(!dir.exists());
}

#[test]
fn debug_of_an_order_shows_nothing_private() {
    let mut order = order();
    order.title = "Familie".to_owned();
    order.persons = vec![EMMA];
    let shown = format!("{order:?}");
    for private in ["Familie", "Unser Jahr", &EMMA.to_string()] {
        assert!(!shown.contains(private), "{shown}");
    }
    let stored = serde_json::to_string(&order).unwrap();
    assert!(serde_json::from_str::<CalendarOrder>(&stored).unwrap() == order);
}
