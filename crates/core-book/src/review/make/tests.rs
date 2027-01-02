use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use core_track::Activity;
use image::RgbImage;
use tempfile::TempDir;

use super::*;
use crate::model::{Kind, ModelError, Proof, Prover, Writer};
use crate::picture::tests::needs_ffmpeg;
use crate::render::Purpose;
use crate::review::telling::testing::Made;
use crate::review::testing::{add_tour, at_home, date, km, order, outlined, people, tour, views};
use crate::review::{
    Away, ChapterText, Heights, NoGround, Place, Reading, ReviewKind, ReviewPage, review_pdf,
};
use crate::select::Judgement;
use crate::store::PHOTOS;

mod anew;
mod away;
mod doubles;
mod left_out;
mod missing;
mod pages;
mod placed;
mod placed_anew;
mod stopped;
mod stored;
mod strips;
mod told;
mod unfit;
mod values;

/// Keeps the fixed rules, whatever the chapter.
const TOLD: &str = "Früh ging es los, und an jedem dieser Tage war der Weg ein anderer. \
    Am Ende war alles geschafft, und die Schuhe standen wieder still neben der Tür.";
const PLAIN_BIKE: &str = "Vier Tage mit dem Rad im August, 240 km und 2.000 Höhenmeter.";

/// A pattern of its own for each number.
fn drawn(number: usize) -> RgbImage {
    let bits = (number as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let tint = [
        60 + 13 * (number as u32 % 14),
        90,
        200 - 11 * (number as u32 % 15),
    ];
    RgbImage::from_fn(64, 48, |x, y| {
        let lit = if bits >> (x / 8 + y / 6 * 8) & 1 == 1 {
            50
        } else {
            0
        };
        image::Rgb(tint.map(|part| (part + lit) as u8))
    })
}

/// A year whose photos have files, and the folders of reviews of it.
struct Files {
    dir: TempDir,
    input: ReviewInput,
    ground: Box<dyn Ground>,
}

/// Slopes everywhere, and no names.
struct Hills;

impl Ground for Hills {
    fn places(&self, _: [f64; 2], _: f64) -> Vec<Place> {
        Vec::new()
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        let side = 256;
        let metres = (0..side * side).map(|i| 500.0 + 4.0 * (i % side % 100) as f32);
        Some(Heights {
            side,
            metres: metres.collect(),
        })
    }
}

impl Files {
    fn of(mut input: ReviewInput) -> Files {
        let dir = tempfile::tempdir().unwrap();
        for (number, photo) in input.photos.iter_mut().enumerate() {
            photo.offer.file = dir.path().join(format!("private-{number}.png"));
            drawn(number).save(&photo.offer.file).unwrap();
        }
        let ground = Box::new(NoGround);
        Files { dir, input, ground }
    }

    /// Three days on ski in February, three with the family in June, four by bike in
    /// August with so many photos each, and in October the family at home. Each of the
    /// journeys has something to tell of.
    fn year(of_day: u128) -> Files {
        let mut input = at_home();
        for day in 3..=6 {
            let way = [km(100.0 + f64::from(day)), km(101.0 + f64::from(day))];
            let tour = tour(day.into(), Activity::Bike, date(8, day), way);
            let mut tour = Made::with_values(tour, 60_000.0, 500.0);
            tour.notes.push("Gegenwind bis zum Abend".into());
            add_tour(&mut input, tour, of_day);
        }
        input.photos.extend(people(5_000, date(10, 3), 4, km(1.0)));
        for (week, (snowy, sunny)) in
            (0..).zip([("See", "Burg"), ("Schneefeld", "Strand"), ("Alm", "Kirche")])
        {
            let mut ski = views(
                6_000 + 10 * week,
                date(2, 2 + 7 * week as u8),
                3,
                "Skitour",
                km(90.0),
            );
            let day = date(6, 10 + week as u8);
            let mut away = people(7_000 + 10 * week, day, 2, km(150.0));
            // Something to tell of; a chapter without it is not written.
            ski.iter_mut().for_each(|p| p.words.push(snowy.into()));
            away.iter_mut().for_each(|p| p.words.push(sunny.into()));
            input.photos.extend(ski);
            input.photos.extend(away);
        }
        Files::of(input)
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.dir.path().join(name);
        std::fs::create_dir_all(folder.join(PHOTOS)).unwrap();
        folder
    }

    fn make(
        &self,
        folder: &str,
        order: &ReviewOrder,
        outline: &Outline,
        helpers: &ReviewHelpers,
        done: &mut ReviewDone,
        run: &ReviewRun,
    ) -> Produced {
        let dir = self.folder(folder);
        let (review, told, remarks) = produce_review(
            order,
            outline,
            &self.input,
            &*self.ground,
            &dir,
            helpers,
            done,
            run,
        )?;
        // As one that was stored without could be told.
        if self.input.away == Away::default() {
            let anew = told_anew(&review, outline, &self.input, &*self.ground);
            assert!(anew.is_whole && anew.told == told);
        }
        Ok((review, remarks))
    }

    fn of_kind(&self, kind: ReviewKind, helpers: &ReviewHelpers) -> (Review, Vec<String>) {
        let outline = outlined(&self.input, kind);
        let mut done = ReviewDone::default();
        let run = to_the_end();
        let made = self.make("made", &order(kind), &outline, helpers, &mut done, &run);
        made.unwrap()
    }

    fn pdf(&self, folder: &str, review: &Review) -> Vec<u8> {
        review_pdf(review, &self.folder(folder), Purpose::Screen).unwrap()
    }
}

type Produced = Result<(Review, Vec<String>), Halt>;

fn to_the_end() -> ReviewRun<'static> {
    static NEVER: AtomicBool = AtomicBool::new(false);
    ReviewRun {
        progress: &|_, _, _| {},
        keep: &|_| Ok(()),
        stop: &NEVER,
        on_gone: OnGone::Plain,
    }
}

const NOBODY: ReviewHelpers = ReviewHelpers {
    judge: None,
    writers: ReviewWriters {
        writer: None,
        prover: None,
    },
};

/// All three models in one. What it says depends on what it is asked alone.
struct Model {
    judged: RefCell<Vec<Vec<u8>>>,
    orders: RefCell<Vec<String>>,
    read: RefCell<Vec<String>>,
    says: String,
    /// Gone after so many answers.
    answers: Cell<Option<usize>>,
}

impl Model {
    fn new() -> Model {
        Model {
            judged: RefCell::default(),
            orders: RefCell::default(),
            read: RefCell::default(),
            says: TOLD.to_owned(),
            answers: Cell::new(None),
        }
    }

    fn gone_after(answers: usize) -> Model {
        let model = Model::new();
        model.answers.set(Some(answers));
        model
    }

    fn answer(&self) -> Result<(), ModelError> {
        match self.answers.get() {
            Some(0) => Err(ModelError::Gone("secret words".into())),
            left => {
                self.answers.set(left.map(|n| n - 1));
                Ok(())
            }
        }
    }

    fn all(&self) -> ReviewHelpers<'_> {
        ReviewHelpers {
            judge: Some(self),
            writers: ReviewWriters {
                writer: Some(self),
                prover: Some(self),
            },
        }
    }

    /// How many photos, texts and sentences it was asked for.
    fn asked(&self) -> [usize; 3] {
        let (judged, orders) = (self.judged.borrow().len(), self.orders.borrow().len());
        [judged, orders, self.read.borrow().len()]
    }
}

impl Judge for Model {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        self.answer()?;
        self.judged.borrow_mut().push(jpeg.to_vec());
        let sum: u32 = jpeg.iter().map(|byte| u32::from(*byte)).sum();
        Ok(Judgement::new(4.0 + (sum % 6) as f32, Kind::Other))
    }
}

impl Writer for Model {
    fn write(&self, order: &str, _: Option<&[u8]>) -> Result<String, ModelError> {
        self.answer()?;
        self.orders.borrow_mut().push(order.to_owned());
        Ok(self.says.clone())
    }
}

impl Prover for Model {
    fn proves(&self, _: &str, sentence: &str) -> Result<Proof, ModelError> {
        self.answer()?;
        self.read.borrow_mut().push(sentence.to_owned());
        Ok(Proof::Stands)
    }
}

/// Neither names of files nor folders nor what is told of the tours.
#[track_caller]
fn tells_nothing_private(remarks: &[String]) {
    for remark in remarks {
        let private = ["private", "/", "Geheim", "secret"];
        assert!(!private.iter().any(|p| remark.contains(p)), "{remark}");
    }
}

fn texts(review: &Review) -> Vec<&str> {
    let chapters = review.chapters.iter().filter(|chapter| !chapter.month);
    chapters.map(|chapter| chapter.text.as_str()).collect()
}

#[test]
fn debug_of_what_is_done_shows_nothing_private() {
    let mut done = ReviewDone::default();
    let text = ChapterText::Draft {
        text: "Geheimtext".into(),
        reading: Reading::default(),
    };
    done.texts.insert(Uuid::from_u128(1), text);
    done.photos
        .unreadable
        .insert(Uuid::from_u128(2), "geheim.jpg".into());
    let told = format!("{done:?}");
    assert!(
        told.contains("texts: 1") && told.contains("unreadable: 1"),
        "{told}"
    );
    assert!(!told.to_lowercase().contains("geheim"), "{told}");
}
