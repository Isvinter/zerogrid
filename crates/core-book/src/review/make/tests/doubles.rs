//! What shows the same as an unsuitable photo stays out of the book, also once the user took
//! the unsuitable one out.

use std::collections::BTreeSet;

use super::*;
use crate::review::ReviewPhoto;
use crate::review::testing::at;

/// Finds these unsuitable, will say nothing of those, and likes all others.
#[derive(Default)]
struct Strict {
    unfit: Vec<Vec<u8>>,
    refused: Vec<Vec<u8>>,
    seen: RefCell<Vec<Vec<u8>>>,
}

impl Judge for Strict {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        self.seen.borrow_mut().push(jpeg.to_vec());
        let is_in = |photos: &[Vec<u8>]| photos.iter().any(|photo| photo == jpeg);
        if is_in(&self.refused) {
            return Err(ModelError::Answer("secret words".into()));
        }
        Ok(match is_in(&self.unfit) {
            true => Judgement::new(9.0, Kind::Unsuitable),
            false => Judgement::new(6.0, Kind::Landscape),
        })
    }
}

/// A year with two photos of one day by bike, a minute apart, that these words tell of.
fn twins(words: [&str; 2]) -> (Files, [Uuid; 2]) {
    let mut files = Files::year(4);
    let photos = &mut files.input.photos;
    let first = photos.iter().position(|p| p.offer.id.as_u128() == 400);
    let first = first.unwrap();
    let began = photos[first].offer.taken.0;
    photos[first + 1].offer.taken.0 = began + 60_000;
    for (at, words) in (first..).zip(words) {
        photos[at].words = words.split(' ').map(str::to_owned).collect();
    }
    let ids = [first, first + 1].map(|at| photos[at].offer.id);
    (files, ids)
}

/// Made twice, as a run that goes on must come to the same.
fn made(
    files: &Files,
    without: &[Uuid],
    judge: Option<&dyn Judge>,
    done: &mut ReviewDone,
) -> (Review, Vec<String>) {
    let kind = ReviewKind::Mixed;
    let mut outline = outlined(&files.input, kind);
    outline.without.extend(without);
    let helpers = ReviewHelpers { judge, ..NOBODY };
    let mut make = || {
        let (order, run) = (order(kind), to_the_end());
        let made = files.make("made", &order, &outline, &helpers, done, &run);
        made.unwrap()
    };
    let made = make();
    assert!(make() == made);
    tells_nothing_private(&made.1);
    made
}

fn copies(files: &Files) -> BTreeSet<String> {
    let copies = std::fs::read_dir(files.folder("made").join(PHOTOS)).unwrap();
    let names = copies.map(|copy| copy.unwrap().file_name().into_string().unwrap());
    names.collect()
}

/// As a model sees it.
fn seen(files: &Files, photo: Uuid) -> Vec<u8> {
    let copy = files.folder("made").join(PHOTOS);
    crate::picture::for_model(&copy.join(format!("{photo}.jpg"))).unwrap()
}

/// How the remarks on what was kept out begin.
fn kept_out(remarks: &[String]) -> Vec<&str> {
    let remarks = remarks.iter().filter(|told| told.contains("draußen"));
    let begins = remarks.map(|told| told.split(" und ").next().unwrap());
    begins.collect()
}

const IS_UNFIT: &str = "1 Foto ist ungeeignet";
const IS_ALIKE: &str = "1 Foto zeigt fast dasselbe wie eines davon";
/// Nobody is told of the other one again.
const ALIKE_ALONE: &str = "1 Foto zeigt fast dasselbe wie eines, das ungeeignet schien";

#[test]
fn by_its_words() {
    needs_ffmpeg!();
    let (files, [unfit, double]) = twins(["Bett Mann Lampe Nacktheit", "Mann Bett Lampe"]);
    let is_there = |review: &Review| [unfit, double].map(|id| review.photos.contains_key(&id));
    let (before, remarks) = made(&files, &[], None, &mut ReviewDone::default());
    assert_eq!(is_there(&before), [false; 2]);
    assert_eq!(kept_out(&remarks), [IS_UNFIT, IS_ALIKE]);

    std::fs::remove_dir_all(files.folder("made")).unwrap();
    let mut done = ReviewDone::default();
    let (after, remarks) = made(&files, &[unfit], None, &mut done);
    assert_eq!(is_there(&after), [false; 2]);
    assert!(after == before);
    assert_eq!(kept_out(&remarks), [ALIKE_ALONE]);
    let copies = copies(&files);
    for photo in [unfit, double] {
        assert!(!copies.contains(&format!("{photo}.jpg")));
        assert!(!done.photos.measured.contains_key(&photo));
    }
}

#[test]
fn by_what_a_model_said_of_it() {
    needs_ffmpeg!();
    let (files, [unfit, double]) = twins(["Bett Mann Lampe Kissen", "Mann Bett Lampe Kissen"]);
    let is_there = |review: &Review| [unfit, double].map(|id| review.photos.contains_key(&id));
    made(&files, &[], None, &mut ReviewDone::default());
    let photo = || vec![seen(&files, unfit)];
    let finds_unfit = Strict {
        unfit: photo(),
        ..Strict::default()
    };
    let refuses = Strict {
        refused: photo(),
        ..Strict::default()
    };
    let refused = "1 Foto konnte das Modell nicht beurteilen, es bleibt draußen.";
    for (judge, told) in [(&finds_unfit, IS_UNFIT), (&refuses, refused)] {
        let mut done = ReviewDone::default();
        let (before, remarks) = made(&files, &[], Some(judge), &mut done);
        assert_eq!(is_there(&before), [false; 2]);
        assert_eq!(kept_out(&remarks), [told, IS_ALIKE]);

        // As a list that is changed: of a photo is known what a model said of it before.
        judge.seen.take();
        let (after, remarks) = made(&files, &[unfit], Some(judge), &mut done);
        assert_eq!(is_there(&after), [false; 2]);
        assert!(after == before);
        assert_eq!(kept_out(&remarks), [ALIKE_ALONE]);
        assert!(judge.seen.take().is_empty());
        assert!(done.photos.is_out(unfit));
    }
}

/// No word tells of it, but the pictures are much the same.
#[test]
fn by_what_it_looks_like() {
    needs_ffmpeg!();
    let mut files = Files::year(4);
    let (whole, _) = made(&files, &[], None, &mut ReviewDone::default());
    let double = whole.chapters[2].opener.unwrap();
    let photos = &mut files.input.photos;
    let at = photos.iter().position(|p| p.offer.id == double).unwrap();
    let taken = photos[at].offer.taken;
    let mut others = photos.iter_mut();
    let other = others.find(|p| p.offer.id != double && p.offer.taken.date() == taken.date());
    let unfit = &mut other.unwrap().offer;
    unfit.taken.0 = taken.0 + 60_000;
    let unfit = unfit.id;
    let mut done = ReviewDone::default();
    let (before, _) = made(&files, &[unfit], None, &mut done);
    assert!(before.photos.contains_key(&double));
    let photos = &mut done.photos;
    photos.measured.insert(unfit, photos.measured[&double]);
    photos.marks.insert(unfit, None);
    let (after, remarks) = made(&files, &[unfit], None, &mut done);
    assert!(!after.photos.contains_key(&double));
    assert_eq!(kept_out(&remarks), [ALIKE_ALONE]);
}

/// The book is the same, and each photo that is kept out has one cause.
#[test]
fn whole_days_that_show_the_same() {
    needs_ffmpeg!();
    let mut files = Files::year(6);
    let (mut firsts, mut seconds) = (Vec::new(), Vec::new());
    for day in [400, 500, 600] {
        let photos = files.input.photos.iter_mut();
        let photos = photos.filter(|p| (day..day + 6).contains(&p.offer.id.as_u128()));
        let mut photos: Vec<&mut ReviewPhoto> = photos.collect();
        let began = photos[0].offer.taken.0;
        for (number, photo) in (0..).zip(&mut photos) {
            photo.offer.taken.0 = began + number * 1_000;
            photo.words = ["Bett", "Mann", "Lampe", "Kissen"]
                .map(str::to_owned)
                .into();
        }
        firsts.push(photos[0].offer.id);
        seconds.push(photos[1].offer.id);
    }
    let mut done = ReviewDone::default();
    made(&files, &[], None, &mut done);
    let refuse = |done: &mut ReviewDone, photos: &[Uuid]| {
        let refused = photos.iter().map(|photo| (*photo, None));
        done.photos.marks.extend(refused);
    };
    refuse(&mut done, &firsts);
    let refused = "3 Fotos konnte das Modell nicht beurteilen, sie bleiben draußen.";
    let alike = "12 Fotos zeigen fast dasselbe wie eines davon";
    let (before, remarks) = made(&files, &[], None, &mut done);
    assert_eq!(kept_out(&remarks), [refused, alike]);
    let (after, remarks) = made(&files, &firsts, None, &mut done);
    assert!(after == before);
    let of_them = "15 Fotos zeigen fast dasselbe wie eines, das ungeeignet schien";
    assert_eq!(kept_out(&remarks), [of_them]);

    refuse(&mut done, &seconds);
    let (after, remarks) = made(&files, &firsts, None, &mut done);
    assert!(after == before);
    assert_eq!(kept_out(&remarks), [refused, alike]);
}

#[test]
fn a_photo_that_is_fit_or_of_no_page_keeps_nothing_out() {
    needs_ffmpeg!();
    let (files, [fit, double]) = twins(["Bett Mann Lampe Kissen", "Mann Bett Lampe Kissen"]);
    let mut done = ReviewDone::default();
    made(&files, &[], None, &mut done);
    assert!(done.photos.measured.contains_key(&fit));
    let (review, remarks) = made(&files, &[fit], None, &mut done);
    assert!(review.photos.contains_key(&double));
    assert!(kept_out(&remarks).is_empty());

    // Without a tick its day gives no photo, and keeps none out of the next one.
    let (files, [unfit, double]) = twins(["Bett Mann Lampe Nacktheit", "Mann Bett Lampe"]);
    let mut outline = outlined(&files.input, ReviewKind::Mixed);
    let days = outline.chapters.iter_mut().flat_map(|c| &mut c.days);
    let day = days.into_iter().find(|day| day.photos.contains(&unfit));
    let day = day.unwrap();
    day.photos.retain(|photo| *photo != double);
    let mut alone = day.clone();
    (day.ticked, alone.photos) = (false, vec![double]);
    alone.date = alone.date.next_day().unwrap();
    let of_it = outline.chapters.iter_mut();
    let mut of_it = of_it.filter(|c| c.days.iter().any(|day| !day.ticked));
    of_it.next().unwrap().days.push(alone);
    for without in [vec![], vec![unfit]] {
        outline.without.extend(without);
        let (order, mut done) = (order(ReviewKind::Mixed), ReviewDone::default());
        let run = to_the_end();
        let made = files.make("other", &order, &outline, &NOBODY, &mut done, &run);
        let (review, _) = made.unwrap();
        assert!(review.photos.contains_key(&double));
    }
}

/// What shows the same as a taken-out photo makes no pages either: else the chapters would
/// share them in another way.
#[test]
fn the_chapters_share_the_pages_without_the_doubles() {
    needs_ffmpeg!();
    let mut input = Files::year(40).input;
    for week in 0..3 {
        let (ski, away) = (date(2, 2 + 7 * week), date(6, 10 + week));
        let id = 20_000 + 100 * u128::from(week);
        input.photos.extend(views(id, ski, 25, "Skitour", km(90.0)));
        input.photos.extend(people(id + 1_000, away, 25, km(150.0)));
    }
    let mut middle = Vec::new();
    for day in 3..=6 {
        let photos = input.photos.iter_mut();
        let of_tour = 100 * day..100 * day + 21;
        let photos = photos.filter(|p| of_tour.contains(&p.offer.id.as_u128()));
        for (number, photo) in photos.enumerate() {
            photo.offer.taken = at(date(8, day as u8), 600);
            photo.offer.taken.0 += number as i64 * 200_000;
            let group = number / 7;
            let words = ["Brot", "Kanne", "Decke"].map(|word| format!("{word}{group}"));
            photo.words = words.into();
            photo.words.push(format!("Ding{number}"));
            if number % 7 == 3 {
                middle.push(photo.offer.id);
            }
        }
    }
    assert_eq!(middle.len(), 12);
    let files = Files::of(input);
    let mut done = ReviewDone::default();
    made(&files, &[], None, &mut done);
    let refused = middle.iter().map(|photo| (*photo, None));
    done.photos.marks.extend(refused);
    let (before, _) = made(&files, &[], None, &mut done);
    let (after, _) = made(&files, &middle, None, &mut done);
    assert!(after == before);
}
