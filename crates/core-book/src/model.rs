//! What a model does for a book. How one is asked is up to other crates.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::picture::{Measured, for_model};
use crate::select::{Judgement, standing};
use crate::source::Photo;

/// What a photo shows most of all.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Landscape,
    People,
    Lodging,
    Detail,
    Other,
}

/// Why a model gave nothing that can be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    /// Nobody answers any more: do not ask again.
    #[error("the model is gone: {0}")]
    Gone(String),
    /// This one answer is no good.
    #[error("the answer of the model is no good: {0}")]
    Answer(String),
}

/// Says how good a photo is and what it shows.
pub trait Judge {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError>;
}

/// Writes a text as ordered, perhaps about a photo.
pub trait Writer {
    fn write(&self, order: &str, jpeg: Option<&[u8]>) -> Result<String, ModelError>;
}

/// Judges the photos that can be chosen, one after the other, by their copies
/// in `copies`, and tells `progress` before the first and after each how many of
/// all are done. The second part says what went wrong, in words for the user. Once the judge is
/// gone it stops, so `progress` does not hear of the rest.
pub fn judge_all(
    judge: &dyn Judge,
    days: &[Vec<(Photo, Measured)>],
    copies: &Path,
    progress: &dyn Fn(usize, usize),
) -> (HashMap<Uuid, Judgement>, Vec<String>) {
    let photos: Vec<Uuid> = days.iter().flat_map(|day| standing(day)).collect();
    let mut marks = HashMap::new();
    let mut failed = 0;
    let mut unreadable = 0;
    let mut unasked = 0;
    if !photos.is_empty() {
        progress(0, photos.len());
    }
    for (done, &id) in photos.iter().enumerate() {
        if let Ok(jpeg) = for_model(&copies.join(format!("{id}.jpg"))) {
            match judge.judge(&jpeg) {
                Ok(judgement) if (1.0..=9.0).contains(&judgement.mark) => {
                    marks.insert(id, judgement);
                }
                Ok(_) | Err(ModelError::Answer(_)) => failed += 1,
                Err(ModelError::Gone(_)) => {
                    unasked = photos.len() - done;
                    break;
                }
            }
        } else {
            unreadable += 1;
        }
        progress(done + 1, photos.len());
    }
    let mut problems = Vec::new();
    if failed > 0 {
        let photos = if failed == 1 { "Foto" } else { "Fotos" };
        problems.push(format!(
            "{failed} {photos} konnte das Modell nicht bewerten."
        ));
    }
    let left = |n| match n {
        1 => "1 Foto ist ohne Bewertung geblieben".to_owned(),
        n => format!("{n} Fotos sind ohne Bewertung geblieben"),
    };
    if unreadable > 0 {
        problems.push(format!(
            "{}: Die Kopie ließ sich nicht lesen.",
            left(unreadable)
        ));
    }
    if unasked > 0 {
        problems.push(format!(
            "Das Modell antwortet nicht mehr. {}.",
            left(unasked)
        ));
    }
    (marks, problems)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use image::RgbImage;

    use super::*;
    use crate::when::LocalTime;

    const HOUR: i64 = 3_600_000;

    /// Gives the answers of a list, one after the other.
    struct Played {
        answers: RefCell<Vec<Result<Judgement, ModelError>>>,
        calls: Cell<usize>,
    }

    impl Played {
        fn new(answers: Vec<Result<Judgement, ModelError>>) -> Self {
            Played {
                answers: RefCell::new(answers),
                calls: Cell::new(0),
            }
        }
    }

    impl Judge for Played {
        fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
            assert!(jpeg.starts_with(&[0xFF, 0xD8]));
            self.calls.set(self.calls.get() + 1);
            self.answers.borrow_mut().remove(0)
        }
    }

    fn good(mark: f32) -> Result<Judgement, ModelError> {
        Ok(Judgement {
            mark,
            kind: Kind::Landscape,
        })
    }

    fn bad() -> Result<Judgement, ModelError> {
        Err(ModelError::Answer("secret words".into()))
    }

    fn gone() -> Result<Judgement, ModelError> {
        Err(ModelError::Gone("secret words".into()))
    }

    /// Photos of their own view, an hour apart, the first with this id.
    fn day(first: u128, n: u128) -> Vec<(Photo, Measured)> {
        (0..n)
            .map(|i| {
                let photo = Photo {
                    id: Uuid::from_u128(first + i),
                    file: format!("{}.jpg", first + i).into(),
                    tour: None,
                    taken: Some(LocalTime(i as i64 * HOUR)),
                    place: None,
                };
                let measured = Measured {
                    width: 8,
                    height: 6,
                    sharpness: 1.0,
                    exposure: 1.0,
                    print: 0,
                    middle: 0.5,
                };
                (photo, measured)
            })
            .collect()
    }

    fn copies(days: &[Vec<(Photo, Measured)>]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (photo, _) in days.iter().flatten() {
            let copy = dir.path().join(format!("{}.jpg", photo.id));
            RgbImage::new(8, 6).save(copy).unwrap();
        }
        dir
    }

    #[test]
    fn once_the_judge_is_gone_it_is_not_asked_again() {
        let days = [day(1, 2), day(11, 3)];
        let dir = copies(&days);
        let judge = Played::new(vec![good(7.0), good(6.0), gone()]);
        let (marks, problems) = judge_all(&judge, &days, dir.path(), &|_, _| {});
        let calls = judge.calls.get();
        assert_eq!((calls, marks.len(), problems.len()), (3, 2, 1));
        assert_eq!(marks[&Uuid::from_u128(1)].mark, 7.0);
        assert_eq!(marks[&Uuid::from_u128(2)].mark, 6.0);
        assert_eq!(
            problems,
            ["Das Modell antwortet nicht mehr. 3 Fotos sind ohne Bewertung geblieben."]
        );
    }

    #[test]
    fn photos_that_cannot_be_judged_are_only_counted_by_the_cause() {
        let days = [day(1, 5)];
        let dir = copies(&days);
        // This one has no copy: nobody is asked, and it is not the fault of the model.
        let missing = dir.path().join(format!("{}.jpg", Uuid::from_u128(2)));
        std::fs::remove_file(missing).unwrap();
        let judge = Played::new(vec![good(7.0), bad(), good(6.0), bad()]);
        let seen = RefCell::new(Vec::new());
        let progress = |done, all| seen.borrow_mut().push((done, all));
        let (marks, problems) = judge_all(&judge, &days, dir.path(), &progress);
        assert_eq!((judge.calls.get(), marks.len()), (4, 2));
        assert_eq!(
            problems,
            [
                "2 Fotos konnte das Modell nicht bewerten.",
                "1 Foto ist ohne Bewertung geblieben: Die Kopie ließ sich nicht lesen.",
            ]
        );
        assert_eq!(
            *seen.borrow(),
            [(0, 5), (1, 5), (2, 5), (3, 5), (4, 5), (5, 5)]
        );
    }

    #[test]
    fn a_mark_off_the_scale_is_none() {
        let days = [day(1, 7)];
        let dir = copies(&days);
        let marks = [f32::NAN, 0.99, 1.0, 9.0, 9.01, f32::INFINITY, -5.0];
        let judge = Played::new(marks.map(good).into());
        let (marks, problems) = judge_all(&judge, &days, dir.path(), &|_, _| {});
        let mut kept: Vec<Uuid> = marks.into_keys().collect();
        kept.sort_unstable();
        assert_eq!(kept, [Uuid::from_u128(3), Uuid::from_u128(4)]);
        assert_eq!(problems, ["5 Fotos konnte das Modell nicht bewerten."]);
    }

    #[test]
    fn what_failed_before_the_judge_was_gone_is_told_too() {
        let days = [day(1, 3)];
        let dir = copies(&days);
        let judge = Played::new(vec![bad(), good(5.0), gone()]);
        let (marks, problems) = judge_all(&judge, &days, dir.path(), &|_, _| {});
        assert_eq!(marks.len(), 1);
        assert_eq!(
            problems,
            [
                "1 Foto konnte das Modell nicht bewerten.",
                "Das Modell antwortet nicht mehr. 1 Foto ist ohne Bewertung geblieben.",
            ]
        );
    }

    #[test]
    fn of_a_burst_one_photo_is_judged() {
        let mut burst = day(1, 3);
        for (i, (photo, _)) in burst.iter_mut().enumerate() {
            photo.taken = Some(LocalTime(i as i64 * 1000));
        }
        burst[1].1.sharpness = 2.0;
        let days = [burst];
        let dir = copies(&days);
        let judge = Played::new(vec![good(7.0)]);
        let seen = RefCell::new(Vec::new());
        let progress = |done, all| seen.borrow_mut().push((done, all));
        let (marks, problems) = judge_all(&judge, &days, dir.path(), &progress);
        assert_eq!(marks.keys().collect::<Vec<_>>(), [&Uuid::from_u128(2)]);
        assert!(problems.is_empty());
        assert_eq!(*seen.borrow(), [(0, 1), (1, 1)]);
    }

    #[test]
    fn without_photos_nobody_is_asked() {
        let judge = Played::new(Vec::new());
        let dir = tempfile::tempdir().unwrap();
        let progress = |_, _| panic!("nothing to tell");
        let (marks, problems) = judge_all(&judge, &[Vec::new()], dir.path(), &progress);
        assert!(marks.is_empty() && problems.is_empty());
    }
}
