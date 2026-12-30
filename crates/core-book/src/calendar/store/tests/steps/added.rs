//! Photos that were found.

use super::*;

#[test]
fn a_photo_goes_with_the_change_that_brought_it() {
    let place = Place::new();
    let id = changeable(&place, None);
    let photo = place.bring(id, 0, 5000);
    let copy = copy_of(&place, id, photo);
    assert!(copy.exists());
    place.calendars.undo(id).unwrap();
    assert!(!copy.exists());
    // One that was refused leaves nothing either.
    let new = found(&place, id, 5001);
    let refused = place.calendars.edit(id, put(12, new.id), Some(new));
    assert!(refused.is_err());
    assert_eq!(names(&place.of(id, PHOTOS)).len(), sample().photos.len());
    // Brought twice it is there once, and stays as it is known.
    let twice = [found(&place, id, 5002), found(&place, id, 5003)];
    let [one, mut other] = twice;
    other.id = one.id;
    let photo = one.id;
    place.send(id, put(0, photo), Some(one)).unwrap();
    let crop = Some(Crop { x: 0.1, y: 0.1 });
    place.edit(id, CalendarEdit::Crop { photo, crop });
    let now = place.send(id, put(1, photo), Some(other)).unwrap();
    assert_eq!(now.photos[&photo].crop, crop);
    place.check(id);
}

#[test]
fn a_photo_that_has_another_id_by_now_is_known_again() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    let copy_count = copies(&place, id).len();
    let of_march = first.sheets[2].photos[0].unwrap();
    let is_spare = |photo: &&Uuid| first.place_of(**photo).is_none();
    let spare = *first.photos.keys().find(is_spare).unwrap();
    let mut number = 7000;
    let mut other_id = |content: &str, also: &[Uuid]| {
        number += 1;
        let mut new = found_as(&place, id, Uuid::from_u128(number), content);
        new.also = also.to_vec();
        new
    };
    // By its copy, or, should that look different, by what the library knows.
    for (known, by_copy) in [
        (of_march, true),
        (spare, true),
        (of_march, false),
        (spare, false),
    ] {
        let new = match by_copy {
            true => other_id(&known.to_string(), &[]),
            false => other_id("made by another program", &[Uuid::from_u128(1), known]),
        };
        let unknown = new.id;
        let now = place.send(id, put(0, unknown), Some(new)).unwrap();
        assert_eq!(now.sheets[0].photos, [Some(known)]);
        assert!(!now.photos.contains_key(&unknown));
        assert_eq!(now.photos.len(), first.photos.len());
        assert_eq!(copies(&place, id).len(), copy_count);
        place.check(id);
        // An exchange with where it stood.
        let january = first.sheets[0].photos[0].unwrap();
        let now_at = now.place_of(january).map(|(page, _)| page);
        let was_at = first.place_of(known).map(|(page, _)| page);
        assert_eq!(now_at, was_at);
        place.calendars.undo(id).unwrap();
    }
    // Where it stands already nothing changes.
    let january = first.sheets[0].photos[0].unwrap();
    let same = other_id(&january.to_string(), &[]);
    place.send(id, put(0, same.id), Some(same)).unwrap();
    assert!(!place.can_undo(id) && place.now(id) == first);
    // As long as another one, but not the same.
    let new = other_id(&Uuid::from_u128(9).to_string(), &[]);
    let photo = new.id;
    let now = place.send(id, put(0, photo), Some(new)).unwrap();
    assert_eq!(now.sheets[0].photos, [Some(photo)]);
}

#[test]
fn a_found_photo_is_copied_and_measured() {
    needs_ffmpeg!();
    let place = Place::new();
    let id = changeable(&place, None);
    let file = place.dir.path().join("private-Emma.png");
    let red = image::RgbImage::from_pixel(90, 60, image::Rgb([200, 30, 30]));
    red.save(&file).unwrap();
    let photo = FoundPhoto {
        id: Uuid::from_u128(5000),
        file: file.clone(),
        taken: None,
        faces: vec![[0.1, 0.2, 0.3, 0.4]],
        also: Vec::new(),
    };
    assert!(!format!("{photo:?}").contains("Emma"));
    let photos = || names(&place.of(id, PHOTOS)).len();
    let before = photos();
    drop(place.calendars.new_photo(id, &photo).unwrap());
    assert_eq!(photos(), before);
    let new = place.calendars.new_photo(id, &photo).unwrap();
    // Neither where the copy is, nor when it was taken.
    let told = format!("{new:?}");
    assert!(!told.contains("part") && !told.contains(PHOTOS), "{told}");
    // The original stays as it was, and may go.
    fs::remove_file(&file).unwrap();
    let now = place.send(id, put(0, photo.id), Some(new)).unwrap();
    let known = &now.photos[&photo.id];
    assert_eq!((known.width, known.height), (90, 60));
    assert_eq!((known.taken, &known.faces), (None, &photo.faces));
    assert!(known.months.is_empty() && !known.tones.is_empty());
    // It weighs as much as the one it came for.
    let old = sample().sheets[0].photos[0].unwrap();
    assert_eq!(known.weight, now.photos[&old].weight);
    assert_eq!(names(&place.of(id, PHOTOS)).len(), before + 1);
    let copy = copy_of(&place, id, photo.id);
    assert!(crate::picture::read_whole_copy(&copy, (90, 60)).is_ok());

    let missing = place.calendars.new_photo(id, &photo).unwrap_err();
    assert!(matches!(
        missing,
        StoreError::Book(crate::BookError::Picture(_))
    ));
    assert!(!missing.to_string().contains("Emma"));
    assert_eq!(photos(), before + 1);
}
