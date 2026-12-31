//! What is none for a calendar, or could not be judged.

use std::collections::BTreeSet;

use super::*;
use crate::Shows;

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

/// Says nothing about every third photo, and finds all others the better the darker.
struct Refusing;

impl Judge for Refusing {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        match Strict.judge(jpeg)? {
            mark if mark.kind == Kind::Unsuitable => Err(ModelError::Answer("no".into())),
            mark => Ok(mark),
        }
    }
}

#[test]
fn what_the_model_refuses_to_judge_is_in_no_calendar() {
    let (files, mut done) = all_copied("copies");
    let run = Run::to_the_end();
    let made = files.make("copies", Some(&Refusing), &mut done, &run);
    let whole = made.unwrap();
    let refused = done.marks.values().filter(|mark| mark.is_none()).count();
    assert!(refused > 20 && named(&whole.0).len() > 50);
    for id in named(&whole.0) {
        assert!(done.marks[&id].is_some());
    }
    let told = format!("{refused} Fotos konnte das Modell nicht beurteilen, sie bleiben draußen.");
    assert!(whole.1.contains(&told), "{:?}", whole.1);
    let again = files.make("copies", Some(&Refusing), &mut done, &run);
    assert_eq!(again.unwrap(), whole);
    // Nor if nobody is asked any more.
    let plain = files.make("copies", None, &mut done, &run).unwrap();
    let is_refused = |id: &Uuid| done.marks.get(id) == Some(&None);
    assert!(!named(&plain.0).iter().any(is_refused));
}

#[test]
fn it_is_told_how_many_photos_nobody_checked() {
    needs_ffmpeg!();
    let mut files = Files::with(&[(1, 2), (2, 2)]);
    let run = Run::to_the_end();
    let told = |files: &Files, judge, done: &mut Done| {
        let (calendar, remarks) = files.make("copies", judge, done, &run).unwrap();
        let mut told = remarks.into_iter().filter(|r| r.contains("niemand"));
        (told.next(), calendar.photos.len())
    };
    let mut done = Done::default();
    let all =
        Some("4 Fotos hat niemand geprüft: Sieh nach, ob etwas dabei ist, das nicht hineingehört.");
    assert_eq!(told(&files, None, &mut done), (all.map(str::to_owned), 4));
    // One has a label, one was found fit, one is refused.
    files.offers[0].shows = Some(Shows::Landscape);
    done.checked = BTreeSet::from([files.offers[1].id]);
    done.marks.insert(files.offers[2].id, None);
    let (one, there) = told(&files, None, &mut done.clone());
    assert!(one.unwrap().starts_with("1 Foto hat niemand geprüft"));
    assert_eq!(there, 3);
    done.checked.clear();
    assert_eq!(told(&files, Some(&Model::default()), &mut done).0, None);
}

#[test]
fn a_copy_the_judge_cannot_be_shown_is_made_again() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 3), (2, 3)]);
    let run = Run::to_the_end();
    let whole = files.make("whole", Some(&Model::default()), &mut Done::default(), &run);
    let mut done = Done::default();
    files.make("copies", None, &mut done, &run).unwrap();
    let copy = format!("{}.jpg", files.offers[1].id);
    std::fs::write(files.folder("copies").join(PHOTOS).join(copy), "half").unwrap();
    let again = files.make("copies", Some(&Model::default()), &mut done, &run);
    assert_eq!(again.unwrap(), whole.unwrap());
}
