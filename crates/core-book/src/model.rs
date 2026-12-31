//! What a model does for a book. How one is asked is up to other crates.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::picture::{Measured, for_model};
use crate::select::{Judgement, standing};
use crate::source::Photo;
use crate::work::{Done, Halt, Run, Stage};

/// What a photo shows most of all.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Landscape,
    People,
    Lodging,
    Detail,
    /// No photo for a book: a screenshot, a page, somebody naked. It is in none, whatever
    /// its mark.
    Unsuitable,
    Other,
}

/// Goes up when a model is asked for something about a photo that it was not before. What
/// was judged by an older question is judged again.
pub const JUDGE_VERSION: u32 = 1;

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

/// Says whether a sentence rests on the facts, and on nothing else, and is right German.
pub trait Prover {
    /// `sentence` alone; what it refers to stands in `facts`, too.
    fn proves(&self, facts: &str, sentence: &str) -> Result<Proof, ModelError>;
}

/// What a [`Prover`] finds.
#[derive(Clone, PartialEq, Eq)]
pub enum Proof {
    Stands,
    /// In German: what is not in the facts, or no right German.
    Fails(String),
}

/// Without the reason, which may repeat a note.
impl fmt::Debug for Proof {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Proof::Stands => "Stands",
            Proof::Fails(_) => "Fails",
        })
    }
}

/// Judges the photos that can be chosen, one after the other, by their copies in `copies`,
/// unless `done` has what a judge said to the question of today. `None` is noted for one it
/// gave no answer for that can be used: that one goes nowhere. Tells the progress before the
/// first and after each. If the judge is gone, the work halts, for nobody would know which
/// photos are none for a book. Returns those whose copies cannot be read.
pub(crate) fn judge_all(
    judge: Option<&dyn Judge>,
    days: &[Vec<(Photo, Measured)>],
    copies: &Path,
    done: &mut Done,
    run: &Run,
) -> Result<Vec<Uuid>, Halt> {
    let mut unreadable = Vec::new();
    let Some(judge) = judge else {
        return Ok(unreadable);
    };
    let photos: Vec<Uuid> = days.iter().flat_map(|day| standing(day)).collect();
    if !photos.is_empty() {
        (run.progress)(Stage::Judge, 0, photos.len());
    }
    for (i, &id) in photos.iter().enumerate() {
        let is_known = match done.marks.get(&id) {
            None => false,
            Some(None) => true,
            Some(Some(mark)) => mark.version >= JUDGE_VERSION,
        };
        if !is_known {
            run.go_on()?;
            match for_model(&copies.join(format!("{id}.jpg"))) {
                Ok(jpeg) => {
                    let mark = match judge.judge(&jpeg) {
                        Ok(judgement) => valid(judgement),
                        Err(ModelError::Answer(_)) => None,
                        Err(ModelError::Gone(_)) => return Err(Halt::Gone),
                    };
                    done.marks.insert(id, mark);
                    (run.keep)(done)?;
                }
                Err(_) => unreadable.push(id),
            }
        }
        (run.progress)(Stage::Judge, i + 1, photos.len());
    }
    Ok(unreadable)
}

/// An unsuitable photo is that without a mark as well.
fn valid(judgement: Judgement) -> Option<Judgement> {
    let has_mark = (1.0..=9.0).contains(&judgement.mark);
    match judgement.kind {
        _ if has_mark => Some(judgement),
        Kind::Unsuitable => Some(Judgement {
            mark: 1.0,
            ..judgement
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use image::RgbImage;

    use super::*;
    use crate::when::LocalTime;
    use crate::work::OnGone;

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
        Ok(Judgement::new(mark, Kind::Landscape))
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

    /// Everything in one go: what is noted, and whose copies cannot be read.
    fn judged(
        judge: &Played,
        days: &[Vec<(Photo, Measured)>],
        copies: &Path,
        progress: &(dyn Fn(Stage, usize, usize) + Sync),
    ) -> (BTreeMap<Uuid, Option<Judgement>>, Vec<Uuid>) {
        let mut done = Done::default();
        let run = Run {
            progress,
            ..Run::to_the_end()
        };
        let unreadable = judge_all(Some(judge), days, copies, &mut done, &run).unwrap();
        (done.marks, unreadable)
    }

    /// Whatever is to come of a model that is gone while it writes.
    #[test]
    fn once_the_judge_is_gone_the_work_halts() {
        let days = [day(1, 2), day(11, 3)];
        let dir = copies(&days);
        for on_gone in [OnGone::Plain, OnGone::Stop] {
            let judge = Played::new(vec![good(7.0), bad(), gone()]);
            let mut done = Done::default();
            let run = Run {
                on_gone,
                ..Run::to_the_end()
            };
            let halt = judge_all(Some(&judge), &days, dir.path(), &mut done, &run);
            assert!(matches!(halt, Err(Halt::Gone)), "{halt:?}");
            assert_eq!(judge.calls.get(), 3);
            let marks: Vec<_> = done.marks.into_values().collect();
            assert_eq!(marks, [good(7.0).ok(), None]);
        }
    }

    #[test]
    fn a_photo_without_an_answer_is_noted_and_one_without_a_copy_is_told() {
        let days = [day(1, 5)];
        let dir = copies(&days);
        // Nobody is asked about this one: it is not the fault of the model.
        let missing = Uuid::from_u128(2);
        std::fs::remove_file(dir.path().join(format!("{missing}.jpg"))).unwrap();
        let judge = Played::new(vec![good(7.0), bad(), good(6.0), bad()]);
        let seen = Mutex::new(Vec::new());
        let progress = |_, done, all| seen.lock().unwrap().push((done, all));
        let (marks, unreadable) = judged(&judge, &days, dir.path(), &progress);
        assert_eq!((judge.calls.get(), unreadable), (4, vec![missing]));
        let marks: Vec<_> = marks.into_iter().collect();
        let id = Uuid::from_u128;
        assert_eq!(
            marks,
            [
                (id(1), good(7.0).ok()),
                (id(3), None),
                (id(4), good(6.0).ok()),
                (id(5), None)
            ]
        );
        assert_eq!(
            *seen.lock().unwrap(),
            [(0, 5), (1, 5), (2, 5), (3, 5), (4, 5), (5, 5)]
        );
    }

    #[test]
    fn a_mark_off_the_scale_is_none_but_unsuitable_is_unsuitable() {
        let days = [day(1, 7)];
        let dir = copies(&days);
        let marks = [f32::NAN, 0.99, 1.0, 9.0, 9.01, f32::INFINITY, -5.0];
        let judged = |kind| {
            let answers = marks.map(|mark| Ok(Judgement::new(mark, kind)));
            let judge = Played::new(answers.into());
            let (marks, _) = judged(&judge, &days, dir.path(), &|_, _, _| {});
            let marks = marks.into_values().map(|mark| Some(mark?.mark));
            marks.collect::<Vec<_>>()
        };
        let one = Some(1.0);
        let of_view = judged(Kind::Landscape);
        assert_eq!(of_view, [None, None, one, Some(9.0), None, None, None]);
        let unfit = judged(Kind::Unsuitable);
        assert_eq!(unfit, [one, one, one, Some(9.0), one, one, one]);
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
        let seen = Mutex::new(Vec::new());
        let progress = |_, done, all| seen.lock().unwrap().push((done, all));
        let (marks, _) = judged(&judge, &days, dir.path(), &progress);
        assert_eq!(marks.keys().collect::<Vec<_>>(), [&Uuid::from_u128(2)]);
        assert_eq!(*seen.lock().unwrap(), [(0, 1), (1, 1)]);
    }

    #[test]
    fn without_photos_nobody_is_asked() {
        let judge = Played::new(Vec::new());
        let dir = tempfile::tempdir().unwrap();
        let progress = |_, _, _| panic!("nothing to tell");
        let (marks, unreadable) = judged(&judge, &[Vec::new()], dir.path(), &progress);
        assert!(marks.is_empty() && unreadable.is_empty());
    }

    #[test]
    fn what_was_judged_by_an_older_question_is_judged_again() {
        let days = [day(1, 4)];
        let dir = copies(&days);
        let id = Uuid::from_u128;
        // As stored before there was a version.
        let old: Judgement = serde_json::from_str(r#"{"mark":7.5,"kind":"Other"}"#).unwrap();
        assert_eq!((old.mark, old.kind, old.version), (7.5, Kind::Other, 0));
        let mut done = Done::default();
        let today = Judgement::new(5.0, Kind::People);
        done.marks
            .extend([(id(1), Some(old)), (id(2), Some(today)), (id(3), Some(old))]);
        done.marks.insert(id(4), None);
        let run = Run::to_the_end();
        let mut judge = |answers: Vec<_>| {
            let judge = Played::new(answers);
            let made = judge_all(Some(&judge), &days, dir.path(), &mut done, &run);
            (done.marks.clone(), made, judge.calls.get())
        };

        // Without an answer it is still to be asked about.
        let (marks, made, _) = judge(vec![gone()]);
        assert_eq!(marks[&id(1)], Some(old));
        assert!(matches!(made, Err(Halt::Gone)));
        let unfit = Judgement::new(8.0, Kind::Unsuitable);
        let (marks, _, calls) = judge(vec![Ok(unfit), good(6.0)]);
        assert_eq!((marks[&id(1)], marks[&id(2)]), (Some(unfit), Some(today)));
        assert_eq!((marks[&id(3)].unwrap().mark, calls), (6.0, 2));
        assert_eq!(judge(Vec::new()).2, 0);
    }
}
