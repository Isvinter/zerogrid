//! The same photo under two ids: its file in two places, or a smaller copy that a
//! messenger sent.

use super::*;

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

impl Files {
    /// The file of the photo `of` once more, under another id.
    fn add_file_again(&mut self, of: usize, taken: crate::LocalTime) -> &mut Offer {
        let file = self.offers[of].file.clone();
        let again = self.add((64, 48), taken);
        std::fs::copy(file, &again.file).unwrap();
        again
    }

    /// The photo `of` as a messenger sends it.
    fn add_smaller(&mut self, of: usize, taken: crate::LocalTime) -> &mut Offer {
        let number = self.offers[of].id.as_u128() as usize;
        let smaller = self.add((32, 24), taken);
        drawn(number, (32, 24)).save(&smaller.file).unwrap();
        smaller
    }

    /// A photo that shows this.
    fn add_shown(&mut self, shown: &RgbImage, taken: crate::LocalTime) -> &mut Offer {
        let offer = self.add((8, 6), taken);
        shown.save(&offer.file).unwrap();
        offer
    }

    fn id(&self, at: usize) -> Uuid {
        self.offers[at].id
    }
}

/// Only the first two photos of all are looked at: whether they stand.
#[track_caller]
fn stands_once(files: &Files, which: usize) -> Calendar {
    let (calendar, remarks) = files.plain();
    let pair = [files.id(0), files.id(1)];
    let standing = standing(&calendar);
    let of_pair: Vec<&Uuid> = standing.iter().filter(|id| pair.contains(id)).collect();
    assert_eq!(of_pair, [&pair[which]]);
    // Nor can it be chosen in exchange.
    assert!(!calendar.photos.contains_key(&pair[1 - which]));
    let missing = remarks.iter().any(|remark| remark.contains("fehl"));
    assert!(!missing, "{remarks:?}");
    calendar
}

#[test]
fn the_same_file_under_two_ids_stands_once_whatever_the_times() {
    needs_ffmpeg!();
    for minutes in [60, 120, 300] {
        for known in [0, 1] {
            let mut files = Files::with(&[(4, 1)]);
            let mut taken = files.offers[0].taken;
            taken.0 += minutes * MINUTE;
            files.add_file_again(0, taken);
            // Only one of the two was looked through for faces.
            files.offers[known].faces = vec![FACE];
            files.offers[known].persons = vec![EMMA];
            let calendar = stands_once(&files, known);
            let photo = &calendar.photos[&files.id(known)];
            assert_eq!(photo.taken, Some(files.offers[known].taken));
            assert_eq!(photo.faces, [FACE]);
        }
    }
}

#[test]
fn a_smaller_copy_sent_up_to_thirty_days_later_does_not_stand() {
    needs_ffmpeg!();
    for days in [0, 1, 30] {
        let mut files = Files::new();
        files.add((64, 48), at(2027, 3, 31, 600));
        let sent = at(2027, 3, 31, 0).0 + days * DAY;
        files.add_smaller(0, crate::LocalTime(sent));
        let calendar = stands_once(&files, 0);
        // On the sheet of March, though that of April could have had the copy; and
        // April is not empty, for that can borrow.
        assert_eq!(calendar.sheets[2].photos, [Some(files.id(0))], "{days}");
    }
}

#[test]
fn a_smaller_photo_of_another_time_is_another_one() {
    needs_ffmpeg!();
    let taken = at(2027, 3, 1, 600);
    // 31 days later, a day before, and one whose hour is known.
    for other in [at(2027, 4, 1, 0), at(2027, 2, 28, 0), at(2027, 3, 2, 600)] {
        let mut files = Files::new();
        files.add((64, 48), taken);
        files.add_smaller(0, other);
        assert_eq!(standing(&files.plain().0).len(), 2);
    }
}

#[test]
fn two_photos_of_the_same_scene_stay_two() {
    needs_ffmpeg!();
    // As large as each other, of two days and only a little different.
    let mut files = Files::with(&[(4, 1)]);
    let mut second = drawn(1, (64, 48));
    for x in 20..24 {
        second.put_pixel(x, 30, image::Rgb([90, 90, 90]));
    }
    for taken in [at(2027, 4, 9, 0), at(2027, 4, 9, 600)] {
        files.offers.truncate(1);
        let other = files.add((64, 48), taken);
        second.save(&other.file).unwrap();
        assert_eq!(standing(&files.plain().0).len(), 2);
    }
}

#[test]
fn a_month_that_had_only_the_copy_borrows_a_photo() {
    needs_ffmpeg!();
    let mut files = Files::new();
    files.add((64, 48), at(2027, 4, 28, 600));
    files.add_smaller(0, at(2027, 5, 3, 0));
    for day in 1..=4 {
        files.add((64, 48), at(2027, 6, day, 600));
    }
    let calendar = stands_once(&files, 0);
    assert_eq!(calendar.sheets[3].photos, [Some(files.id(0))]);
    assert_eq!(calendar.sheets[4].from, [Some((2027, 6))]);
}

#[test]
fn the_copy_of_a_photo_that_gave_way_to_a_better_one_does_not_stand() {
    needs_ffmpeg!();
    // The first gives way to the third of the same moment, which shows Emma.
    let mut files = Files::with(&[(4, 1)]);
    files.add_smaller(0, at(2027, 4, 20, 0));
    let mut better = drawn(1, (64, 48));
    for (x, y) in (0..14).flat_map(|x| (0..10).map(move |y| (x, y))) {
        let image::Rgb(pixel) = *better.get_pixel(x, y);
        better.put_pixel(x, y, image::Rgb(pixel.map(|part| part ^ 0x3c)));
    }
    let mut taken = files.offers[0].taken;
    taken.0 += MINUTE;
    let third = files.add((64, 48), taken);
    better.save(&third.file).unwrap();
    third.persons = vec![EMMA];
    let third = third.id;
    let (calendar, _) = files.plain();
    assert_eq!(standing(&calendar), [third]);
    assert_eq!(calendar.photos.len(), 1);
}

#[test]
fn an_original_on_the_cover_is_on_no_sheet_as_a_copy() {
    needs_ffmpeg!();
    let mut files = Files::new();
    files.add((64, 48), at(2027, 4, 2, 600));
    files.add_smaller(0, at(2027, 4, 12, 0));
    // The only photo of a person is for the cover, and so would be its copy.
    for at in [0, 1] {
        files.offers[at].persons = vec![EMMA];
        files.offers[at].faces = vec![FACE];
    }
    for month in 1..=12 {
        for day in [5, 15, 25] {
            files.add((64, 48), at(2027, month, day, 600));
        }
    }
    let calendar = stands_once(&files, 0);
    assert_eq!(calendar.cover.photo, Some(files.id(0)));
}

#[test]
fn whom_only_the_copy_shows_is_not_lost() {
    needs_ffmpeg!();
    let mut files = Files::with(&[(4, 1)]);
    let other = [0.05, 0.1, 0.1, 0.15];
    files.offers[0].faces = vec![[0.41, 0.29, 0.2, 0.25]];
    let copy = files.add_smaller(0, at(2027, 4, 20, 0));
    copy.persons = vec![EMMA];
    copy.faces = vec![FACE, other];
    let calendar = stands_once(&files, 0);
    let photo = &calendar.photos[&files.id(0)];
    // A photo with a known person weighs so much. Each face is there once.
    assert!(photo.weight >= 0.7, "{}", photo.weight);
    assert_eq!(photo.faces, [files.offers[0].faces[0], other]);
}

#[test]
fn only_the_original_is_judged() {
    needs_ffmpeg!();
    let mut files = Files::with(&[(4, 1)]);
    files.add_smaller(0, at(2027, 4, 20, 0));
    files.add_file_again(0, at(2027, 4, 1, 900));
    let model = Model::default();
    let run = Run::to_the_end();
    let mut done = Done::default();
    files.make("copies", Some(&model), &mut done, &run).unwrap();
    assert_eq!(model.asked().len(), 1);
    assert_eq!(done.marks.keys().collect::<Vec<_>>(), [&files.id(0)]);
}

#[test]
fn a_run_from_before_goes_on_and_the_order_does_not_matter() {
    needs_ffmpeg!();
    let mut files = Files::with(&[(1, 2), (4, 1), (5, 2)]);
    files.add_file_again(2, at(2027, 4, 1, 720));
    files.add_file_again(2, at(2027, 4, 1, 720));
    files.add_smaller(2, at(2027, 5, 1, 0));
    let run = Run::to_the_end();
    let mut done = Done::default();
    let whole = files.make("whole", Some(&Model::default()), &mut done, &run);
    let whole = whole.unwrap();
    // One that did not know of them had all judged.
    for (n, offer) in (1..).zip(&files.offers) {
        let mark = Judgement {
            mark: n as f32,
            kind: Kind::Other,
        };
        done.marks.entry(offer.id).or_insert(Some(mark));
    }
    let model = Model::default();
    let resumed = files.make("whole", Some(&model), &mut done, &run);
    assert_eq!(resumed.unwrap(), whole);
    assert!(model.asked().is_empty());
    files.offers.reverse();
    let turned = files.make(
        "turned",
        Some(&Model::default()),
        &mut Done::default(),
        &run,
    );
    assert_eq!(turned.unwrap(), whole);
}

#[test]
fn others_come_into_the_list_for_copies_and_only_broken_ones_are_missing() {
    needs_ffmpeg!();
    // 25 photos, each twice, and one that cannot be read.
    let mut files = Files::with(&[(5, 25)]);
    for photo in 0..25 {
        let mut taken = files.offers[photo].taken;
        taken.0 += 2 * 60 * MINUTE;
        files.add_file_again(photo, taken);
    }
    let broken = files.add((64, 48), at(2027, 6, 1, 600)).file.clone();
    std::fs::write(broken, "no picture").unwrap();
    let mut done = Done::default();
    let made = files.make("copies", None, &mut done, &Run::to_the_end());
    let (calendar, remarks) = made.unwrap();
    // Each of which either the one or the other was listed is there once.
    let names: HashSet<u128> = calendar
        .photos
        .keys()
        .map(|id| (id.as_u128() - 1) % 25)
        .collect();
    assert_eq!(names.len(), calendar.photos.len());
    assert!(calendar.photos.len() >= 8, "{}", calendar.photos.len());
    assert_eq!(
        remarks[0],
        "1 Foto fehlt oder lässt sich nicht lesen. Es ist nicht im Kalender."
    );
}

// --- plain pictures, whose prints are nearly the same ----------------------------------

/// The colours at the top and at the bottom.
type Light = [[f32; 3]; 2];
const SKY: Light = [[60.0, 110.0, 200.0], [170.0, 200.0, 235.0]];
const SUNSET: Light = [[70.0, 50.0, 110.0], [250.0, 150.0, 60.0]];

/// A plain picture with somebody small and dark at each of these places.
fn plain_view(light: Light, (w, h): (u32, u32), places: &[(f32, f32)]) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        let (x, y) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        let is_there = |&(left, top): &(f32, f32)| {
            (left..left + 0.06).contains(&x) && (top..top + 0.08).contains(&y)
        };
        if places.iter().any(is_there) {
            return image::Rgb([30, 25, 35]);
        }
        let [top, bottom] = light;
        // A little darker to the right, as the sun is on the left.
        let shade = |part: usize| top[part] + (bottom[part] - top[part]) * y - 40.0 * x;
        image::Rgb([0, 1, 2].map(|part| shade(part) as u8))
    })
}

const LARGE: (u32, u32) = (320, 240);
const SMALL: (u32, u32) = (160, 120);
/// Each in the middle of a cell of the print, of which that changes a bit.
const LEFT: (f32, f32) = (0.137, 0.272);
const RIGHT: (f32, f32) = (0.692, 0.522);

/// Makes the calendar, once more from what is done, and in the other order.
#[track_caller]
fn made_in_any_order(files: &mut Files) -> (Calendar, Done) {
    let run = Run::to_the_end();
    let mut done = Done::default();
    let (calendar, _) = files.make("whole", None, &mut done, &run).unwrap();
    let (resumed, _) = files.make("whole", None, &mut done, &run).unwrap();
    files.offers.reverse();
    let (turned, _) = files
        .make("turned", None, &mut Done::default(), &run)
        .unwrap();
    files.offers.reverse();
    assert!(calendar == resumed && calendar == turned);
    (calendar, done)
}

#[test]
fn two_skies_with_a_paraglider_elsewhere_are_two_photos() {
    needs_ffmpeg!();
    let mut files = Files::new();
    files.add_shown(&plain_view(SKY, LARGE, &[LEFT]), at(2027, 4, 1, 600));
    files.add_shown(&plain_view(SKY, SMALL, &[RIGHT]), at(2027, 4, 18, 0));
    let (calendar, done) = made_in_any_order(&mut files);
    // By their prints they could be one.
    let print = |at| done.measured[&files.id(at)].print;
    assert!((print(0) ^ print(1)).count_ones() <= 2);
    let standing = standing(&calendar);
    assert!([0, 1].iter().all(|&at| standing.contains(&files.id(at))));
}

#[test]
fn an_empty_sunset_does_not_stand_for_that_with_a_person() {
    needs_ffmpeg!();
    let mut files = Files::new();
    files.add_shown(&plain_view(SUNSET, LARGE, &[]), at(2027, 4, 1, 1200));
    let with_her = files.add_shown(&plain_view(SUNSET, SMALL, &[LEFT]), at(2027, 4, 1, 0));
    with_her.persons = vec![EMMA];
    with_her.faces = vec![[LEFT.0, LEFT.1, 0.05, 0.05]];
    let (calendar, _) = made_in_any_order(&mut files);
    // The rule for a series may leave the empty one out, but not her.
    assert!(standing(&calendar).contains(&files.id(1)));
    let empty = calendar.photos.get(&files.id(0));
    assert!(empty.is_none_or(|photo| photo.faces.is_empty()));
}

#[test]
fn two_sunsets_keep_their_own_people() {
    needs_ffmpeg!();
    let face = |(x, y): (f32, f32)| [x, y, 0.05, 0.05];
    for (day, minute) in [(1, 0), (18, 0), (1, 1200)] {
        let mut files = Files::new();
        for (size, place, person, taken) in [
            (LARGE, LEFT, EMMA, at(2027, 4, 1, 1200)),
            (
                SMALL,
                RIGHT,
                Uuid::from_u128(2 << 100),
                at(2027, 4, day, minute),
            ),
        ] {
            let offer = files.add_shown(&plain_view(SUNSET, size, &[place]), taken);
            offer.persons = vec![person];
            offer.faces = vec![face(place)];
        }
        let (calendar, _) = made_in_any_order(&mut files);
        if day == 18 {
            assert_eq!(standing(&calendar).len(), 2);
        }
        for (at, place) in [LEFT, RIGHT].into_iter().enumerate() {
            let photo = calendar.photos.get(&files.id(at));
            assert!(photo.is_none_or(|photo| photo.faces == [face(place)]));
        }
    }
}

#[test]
fn a_copy_compressed_and_scaled_by_somebody_else_is_one() {
    needs_ffmpeg!();
    let mut original = plain_view(SUNSET, (2400, 1800), &[LEFT]);
    // With fine detail, as another scaler and quality change that most.
    for (x, y, pixel) in original.enumerate_pixels_mut() {
        if (x / 3 + y / 5) % 7 == 0 {
            pixel.0 = pixel.0.map(|part| part / 2);
        }
    }
    let smaller = image::imageops::resize(
        &original,
        1600,
        1200,
        image::imageops::FilterType::CatmullRom,
    );
    let sent = crate::picture::encode(&smaller, 40).unwrap();
    for day in [1, 21] {
        let mut files = Files::new();
        files.add_shown(&original, at(2027, 4, 1, 600));
        let copy = files.add((8, 6), at(2027, 4, day, 0));
        copy.file.set_extension("jpg");
        std::fs::write(&copy.file, &sent).unwrap();
        copy.persons = vec![EMMA];
        copy.faces = vec![FACE];
        let calendar = stands_once(&files, 0);
        let photo = &calendar.photos[&files.id(0)];
        assert_eq!(photo.faces, [FACE]);
        assert!(photo.weight >= 0.7, "{}", photo.weight);
    }
}

#[test]
fn a_damaged_copy_is_made_again_before_it_is_compared() {
    needs_ffmpeg!();
    let mut files = Files::with(&[(4, 1)]);
    files.add_smaller(0, at(2027, 4, 20, 0));
    let mut done = Done::default();
    let run = Run::to_the_end();
    let whole = files.make("whole", None, &mut done, &run).unwrap();
    for at in [0, 1] {
        let copies = files.folder("whole").join(PHOTOS);
        let copy = copies.join(format!("{}.jpg", files.id(at)));
        let bytes = std::fs::read(&copy).unwrap();
        std::fs::write(&copy, &bytes[..bytes.len() / 2]).unwrap();
        let again = files.make("whole", None, &mut done, &run).unwrap();
        assert!(again == whole);
        assert_eq!(std::fs::read(&copy).unwrap(), bytes);
    }
}
