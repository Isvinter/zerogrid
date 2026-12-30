use std::collections::BTreeSet;
use std::path::PathBuf;

use tempfile::TempDir;
use uuid::Uuid;

use super::*;
use crate::calendar::Cut;
use crate::calendar::book::tests::{empty, photo};

/// A calendar with a photo in January and on the cover, and so many beside them
/// for each of the first sheets, the later the heavier. With the copies.
fn sample(spare: &[usize]) -> (Calendar, TempDir) {
    let mut calendar = empty((2028, 1));
    calendar.put(0, Cut::One, vec![photo((400, 300), &[])]);
    calendar.cover.photo = Some(calendar.add(photo((400, 300), &[])));
    for (sheet, count) in spare.iter().enumerate() {
        for at in 0..*count {
            let mut photo = photo((400, 300), &[]);
            photo.months = vec![sheet];
            photo.weight = at as f32 / 100.0;
            calendar.add(photo);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(PHOTOS)).unwrap();
    for id in calendar.photos.keys() {
        std::fs::write(copy_of(&dir, *id), "a copy").unwrap();
    }
    (calendar, dir)
}

fn copy_of(dir: &TempDir, id: Uuid) -> PathBuf {
    dir.path().join(PHOTOS).join(format!("{id}.jpg"))
}

/// The names of all files.
fn files(dir: &TempDir) -> BTreeSet<String> {
    let files = std::fs::read_dir(dir.path().join(PHOTOS)).unwrap();
    let name = |file: std::fs::DirEntry| file.file_name().into_string().unwrap();
    files.map(|file| name(file.unwrap())).collect()
}

fn named(calendar: &Calendar) -> BTreeSet<String> {
    let ids = calendar.photos.keys();
    ids.map(|id| format!("{id}.jpg")).collect()
}

#[test]
fn eight_a_month_stay_beside_those_on_the_pages() {
    let (mut calendar, dir) = sample(&[12, 3]);
    let before = calendar.clone();
    tidy_copies(&mut calendar, dir.path()).unwrap();
    assert_eq!(calendar.photos.len(), 2 + 8 + 3);
    assert_eq!(files(&dir), named(&calendar));
    // The heaviest ones.
    let gone = before.photos.iter();
    let gone = gone.filter(|(id, _)| !calendar.photos.contains_key(id));
    assert!(gone.into_iter().all(|(_, photo)| photo.weight < 0.04));
    // Nothing else changed.
    calendar.photos = before.photos.clone();
    assert!(calendar == before);
}

#[test]
fn a_photo_for_two_months_stays_if_one_wants_it() {
    let (mut calendar, dir) = sample(&[9, 1]);
    // The lightest of January, but the second of February.
    let lightest = *calendar.photos.keys().nth(2).unwrap();
    let photo = calendar.photos.get_mut(&lightest).unwrap();
    assert_eq!((photo.weight, photo.months.as_slice()), (0.0, &[0][..]));
    photo.months.push(1);
    tidy_copies(&mut calendar, dir.path()).unwrap();
    assert_eq!(calendar.photos.len(), 2 + 9 + 1);
    // It is not one of nine for January.
    assert_eq!(calendar.photos[&lightest].months, [1]);
}

#[test]
fn no_file_is_left_over() {
    let (mut calendar, dir) = sample(&[2]);
    let copies = dir.path().join(PHOTOS);
    let other = Uuid::from_u128(5);
    // A copy nobody names, and what a crash left while some were written.
    let named_one = *calendar.photos.keys().next().unwrap();
    for name in [
        format!("{other}.jpg"),
        format!("{other}.4711.part"),
        format!("{named_one}.4711.part"),
    ] {
        std::fs::write(copies.join(name), "left").unwrap();
    }
    let before = calendar.clone();
    tidy_copies(&mut calendar, dir.path()).unwrap();
    assert!(calendar == before);
    assert_eq!(files(&dir), named(&calendar));
    // Again it does nothing.
    tidy_copies(&mut calendar, dir.path()).unwrap();
    assert_eq!(files(&dir), named(&calendar));
}

#[test]
fn what_is_no_copy_is_not_touched() {
    let (mut calendar, dir) = sample(&[1]);
    let other = dir.path().join(PHOTOS).join("holiday.jpg");
    std::fs::write(&other, "of somebody else").unwrap();
    tidy_copies(&mut calendar, dir.path()).unwrap();
    assert!(other.is_file());
}

#[test]
fn a_folder_that_is_gone_is_an_error_without_its_name() {
    let (mut calendar, dir) = sample(&[1]);
    let missing = dir.path().join("secret");
    let error = tidy_copies(&mut calendar, &missing).unwrap_err();
    assert!(!error.to_string().contains("secret"), "{error}");
}
