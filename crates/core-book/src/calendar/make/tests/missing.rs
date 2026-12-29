//! Photos that cannot be read, or are not there any more.

use super::*;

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
