//! Photos that cannot be read, or are not there any more.

use std::sync::atomic::AtomicUsize;

use super::*;
use crate::picture::{encode, read_copy};

/// Neither the names of files nor the folder.
#[track_caller]
fn tells_nothing_private(remarks: &[String]) {
    for remark in remarks {
        assert!(
            !remark.contains("private") && !remark.contains('/'),
            "{remark}"
        );
    }
}

#[test]
fn the_sheet_of_a_month_with_broken_photos_only_borrows_one() {
    needs_ffmpeg!();
    let files = Files::with(&[(6, 4), (7, 2), (8, 4)]);
    let (whole, _) = files.plain();
    assert_eq!(whole.sheets[6].from[0], None);
    let july: Vec<&Offer> = files.of_month(7).collect();
    std::fs::write(&july[0].file, "no picture").unwrap();
    std::fs::remove_file(&july[1].file).unwrap();

    let mut done = Done::default();
    let made = files.make("broken", None, &mut done, &Run::to_the_end());
    let (calendar, remarks) = made.unwrap();
    let from = calendar.sheets[6].from[0].unwrap();
    assert!([(2027, 6), (2027, 8)].contains(&from), "{from:?}");
    assert!(
        july.iter()
            .all(|gone| !calendar.photos.contains_key(&gone.id))
    );
    assert_eq!((done.measured.len(), done.unreadable.len()), (8, 2));
    let told = "2 Fotos fehlen oder lassen sich nicht lesen. Sie sind nicht im Kalender.";
    assert_eq!(remarks[0], told);
    tells_nothing_private(&remarks);
}

#[test]
fn others_of_the_month_take_the_place_of_a_broken_photo() {
    needs_ffmpeg!();
    // All of one burst of their own, so 25 of the 28 are listed.
    let files = Files::with(&[(5, 28)]);
    let run = Run::to_the_end();
    let mut done = Done::default();
    files.make("whole", None, &mut done, &run).unwrap();
    assert_eq!(done.measured.len(), 25);

    let broken = files
        .offers
        .iter()
        .find(|o| done.measured.contains_key(&o.id));
    std::fs::write(&broken.unwrap().file, "no picture").unwrap();
    let told = Mutex::new(Vec::new());
    let run = Run {
        progress: &|_, n, all| told.lock().unwrap().push((n, all)),
        ..Run::to_the_end()
    };
    let mut done = Done::default();
    let (_, remarks) = files.make("again", None, &mut done, &run).unwrap();
    assert_eq!((done.measured.len(), done.unreadable.len()), (25, 1));
    assert_eq!(
        remarks[0],
        "1 Foto fehlt oder lässt sich nicht lesen. Es ist nicht im Kalender."
    );
    // It goes on counting where it was.
    let first = (1..=25).map(|n| (n, 25));
    let expected: Vec<_> = first.chain([(26, 26)]).collect();
    assert_eq!(told.into_inner().unwrap(), expected);
}

#[test]
fn a_folder_that_is_gone_is_not_looked_through_photo_by_photo() {
    let mut files = Files::new();
    files.offers = (0..2000)
        .map(|i| {
            offer(
                i + 1,
                at(2027, 1 + (i % 12) as u8, 1 + (i / 12 % 28) as u8, 600),
            )
        })
        .collect();
    let mut done = Done::default();
    let made = files.make("gone", None, &mut done, &Run::to_the_end());
    let (calendar, remarks) = made.unwrap();
    assert!(standing(&calendar).is_empty());
    assert_eq!(done.unreadable.len(), 300);
    // But all are told.
    assert!(
        remarks[0].starts_with("2000 Fotos fehlen"),
        "{}",
        remarks[0]
    );
    tells_nothing_private(&remarks);
}

#[test]
fn a_copy_does_for_a_photo_that_is_gone() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 3), (2, 3)]);
    let whole = files.plain();
    let mut done = Done::default();
    let run = Run::to_the_end();
    files.make("copies", None, &mut done, &run).unwrap();
    for offer in &files.offers {
        std::fs::remove_file(&offer.file).unwrap();
    }
    let made = files.make("copies", None, &mut done, &run);
    assert_eq!(made.unwrap(), whole);
}

/// The decoder takes it for whole and shows grey where the rest was.
fn cut_off(jpeg: &[u8]) -> Vec<u8> {
    let end = jpeg.len() - jpeg.len() / 8;
    let left = jpeg[..end].to_vec();
    assert!(image::load_from_memory(&left).is_ok());
    left
}

type Damage = fn(&[u8]) -> Vec<u8>;

/// What can become of a copy: empty, half of its file, a little less than all,
/// or a photo of another size.
const DAMAGES: [Damage; 4] = [
    |_| Vec::new(),
    |jpeg| jpeg[..jpeg.len() / 2].to_vec(),
    cut_off,
    |_| encode(&drawn(3, (48, 64)), 90).unwrap(),
];

/// Damages the copy of a photo that stands on a page, and names it.
fn damage_one(
    files: &Files,
    folder: &str,
    calendar: &Calendar,
    damaged: Damage,
) -> (Uuid, PathBuf) {
    let id = standing(calendar)[0];
    let copy = files.folder(folder).join(PHOTOS).join(format!("{id}.jpg"));
    std::fs::write(&copy, damaged(&std::fs::read(&copy).unwrap())).unwrap();
    (id, copy)
}

#[test]
fn a_damaged_copy_is_made_again() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 3), (2, 3)]);
    let run = Run::to_the_end();
    for (at, damaged) in DAMAGES.into_iter().enumerate() {
        for judged in [false, true] {
            let folder = format!("copies-{at}-{judged}");
            let model = Model::default();
            let judge = judged.then_some(&model as &dyn Judge);
            let mut done = Done::default();
            let whole = files.make(&folder, judge, &mut done, &run).unwrap();
            let before = done.clone();
            let (_, copy) = damage_one(&files, &folder, &whole.0, damaged);
            let again = files.make(&folder, judge, &mut done, &run).unwrap();
            assert_eq!(again, whole, "{at}");
            assert_eq!(read_copy(&copy).unwrap().dimensions(), (64, 48));
            assert_eq!(done, before);
            let pdf = calendar_pdf(&again.0, &files.folder(&folder), Purpose::Screen);
            assert!(pdf.is_ok(), "{at}");
        }
    }
}

#[test]
fn a_mark_for_half_a_photo_does_not_count() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 3), (2, 3)]);
    let run = Run::to_the_end();
    let mut done = Done::default();
    let whole = files.make("whole", Some(&Model::default()), &mut done, &run);
    // Copied by a run that stopped before the model saw them.
    let mut done = Done::default();
    let (plain, _) = files.make("half", None, &mut done, &run).unwrap();
    damage_one(&files, "half", &plain, cut_off);
    let made = files.make("half", Some(&Model::default()), &mut done, &run);
    assert_eq!(made.unwrap(), whole.unwrap());
}

#[test]
fn a_damaged_copy_of_a_photo_that_is_gone_is_left_out() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 3), (2, 3)]);
    let run = Run::to_the_end();
    let mut done = Done::default();
    let (whole, _) = files.make("copies", None, &mut done, &run).unwrap();
    let (id, _) = damage_one(&files, "copies", &whole, cut_off);
    let source = files.offers.iter().find(|offer| offer.id == id).unwrap();
    std::fs::remove_file(&source.file).unwrap();
    let (calendar, remarks) = files.make("copies", None, &mut done, &run).unwrap();
    assert!(!calendar.photos.contains_key(&id));
    assert!(done.unreadable.contains_key(&id) && !done.measured.contains_key(&id));
    assert!(remarks[0].starts_with("1 Foto fehlt"), "{remarks:?}");
    tells_nothing_private(&remarks);
}

#[test]
fn a_copy_that_is_damaged_again_and_again_does_not_hold_the_calendar_up() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 3), (2, 3)]);
    let mut done = Done::default();
    let made = files.make("copies", None, &mut done, &Run::to_the_end());
    let (id, copy) = damage_one(&files, "copies", &made.unwrap().0, cut_off);
    let kept = AtomicUsize::new(0);
    // As a bad disk does it, right behind the copying.
    let keep = |_: &Done| {
        assert!(kept.fetch_add(1, Ordering::Relaxed) < 20);
        let jpeg = std::fs::read(&copy).unwrap();
        if jpeg.ends_with(&[0xFF, 0xD9]) {
            std::fs::write(&copy, cut_off(&jpeg)).unwrap();
        }
        Ok(())
    };
    let run = Run {
        keep: &keep,
        ..Run::to_the_end()
    };
    let (calendar, remarks) = files.make("copies", None, &mut done, &run).unwrap();
    assert!(!calendar.photos.contains_key(&id) && done.unreadable.contains_key(&id));
    assert_eq!(
        remarks[0],
        "1 Foto fehlt oder lässt sich nicht lesen. Es ist nicht im Kalender."
    );
}
