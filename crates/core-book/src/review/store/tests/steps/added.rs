//! Photos that were found.

use super::*;

#[test]
fn a_photo_goes_with_the_change_that_brought_it() {
    let place = Place::new();
    let id = changeable(&place, None);
    let count = place.copies(id).len();
    let photo = place.bring(id, Cover, 5000);
    let copy = copy_of(&place, id, photo);
    assert!(copy.exists());
    place.reviews.undo(id).unwrap();
    assert!(!copy.exists());
    // One that was refused leaves nothing either.
    let new = found(&place, id, 5001);
    let refused = place.send(id, put(Photos(1, 9), new.id), Some(new));
    assert!(is_refused(refused, ReviewEditError::NotHere));
    assert_eq!(names(&place.of(id, PHOTOS)).len(), count);
    // Brought twice it is there once, and stays as it is known.
    let [one, other] = [0, 1].map(|_| found(&place, id, 5002));
    let photo = one.id;
    place.send(id, put(Cover, photo), Some(one)).unwrap();
    let crop = Some(Crop { x: 0.1, y: 0.1 });
    place.edit(id, ReviewEdit::Crop { photo, crop });
    let now = place.send(id, put(Photos(1, 1), photo), Some(other));
    assert_eq!(now.unwrap().photos[&photo].crop, crop);
    place.check(id);
}

/// It would stand nowhere, and take room.
#[test]
fn a_photo_the_change_does_not_ask_for_stays_away() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    let before = files(&place.reviews.folder(id));
    let new = found(&place, id, 5000);
    let same = place.send(id, title(&first.cover.title), Some(new));
    assert!(same.unwrap() == first);
    // Nor does it come instead of another one, whatever it looks like.
    let (known, wanted) = (of_day(8, 3, 1), of_day(8, 4, 2));
    let new = found_as(&place, id, Uuid::from_u128(5001), &known.to_string(), &[]);
    assert!(files(&place.reviews.folder(id)).len() == before.len() + 1);
    let now = place.send(id, put(Cover, wanted), Some(new)).unwrap();
    assert_eq!(now.cover.photo, Some(wanted));
    assert_eq!(now.photos.len(), first.photos.len());
    place.reviews.undo(id).unwrap();
    assert!(files(&place.reviews.folder(id)) == before);
}

#[test]
fn a_photo_that_has_another_id_by_now_is_known_again() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    let all = place.copies(id);
    let on_a_page = first.chapters[1].pages[1].photos[0].unwrap();
    let is_spare = |photo: &&Uuid| first.place_of(**photo).is_none();
    let spare = *first.photos.keys().find(is_spare).unwrap();
    let mut number = 7000;
    let mut other_id = |content: &str, also: &[Uuid]| {
        number += 1;
        found_as(&place, id, Uuid::from_u128(number), content, also)
    };
    // By its copy, or, should that look different, by what the library knows.
    for (known, by_copy) in [
        (on_a_page, true),
        (spare, true),
        (on_a_page, false),
        (spare, false),
    ] {
        let new = match by_copy {
            true => other_id(&known.to_string(), &[]),
            false => other_id("made by another program", &[Uuid::from_u128(1), known]),
        };
        let unknown = new.id;
        let now = place.send(id, put(Cover, unknown), Some(new)).unwrap();
        assert_eq!(now.cover.photo, Some(known));
        assert!(!now.photos.contains_key(&unknown));
        assert_eq!(now.photos.len(), first.photos.len());
        assert_eq!(place.copies(id), all);
        place.check(id);
        // An exchange with where it stood.
        let was_on_cover = first.cover.photo.unwrap();
        let now_at = now.place_of(was_on_cover).map(|(page, _)| page);
        let was_at = first.place_of(known).map(|(page, _)| page);
        assert_eq!(now_at, was_at);
        assert!(place.reviews.undo(id).unwrap().unwrap() == first);
    }
    // Where it stands already nothing changes.
    let on_cover = first.cover.photo.unwrap();
    let same = other_id(&on_cover.to_string(), &[]);
    place.send(id, put(Cover, same.id), Some(same)).unwrap();
    assert!(!place.can_undo(id) && place.now(id) == first);
    // As long as another one, but not the same.
    let new = other_id(&Uuid::from_u128(9).to_string(), &[]);
    let photo = new.id;
    let now = place.send(id, put(Cover, photo), Some(new)).unwrap();
    assert_eq!(now.cover.photo, Some(photo));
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
    let before = names(&place.of(id, PHOTOS));
    drop(place.reviews.new_photo(id, &photo).unwrap());
    assert_eq!(names(&place.of(id, PHOTOS)), before);
    let new = place.reviews.new_photo(id, &photo).unwrap();
    // The original stays as it was, and may go.
    fs::remove_file(&file).unwrap();
    let old = place.now(id).cover.photo.unwrap();
    let now = place.send(id, put(Cover, photo.id), Some(new)).unwrap();
    let known = &now.photos[&photo.id];
    assert_eq!((known.width, known.height), (90, 60));
    assert_eq!((known.taken, &known.faces), (None, &photo.faces));
    assert!(known.months.is_empty() && !known.tones.is_empty());
    // It weighs as much as the one it came for.
    assert_eq!(known.weight, now.photos[&old].weight);
    let copy = copy_of(&place, id, photo.id);
    assert!(crate::picture::read_whole_copy(&copy, (90, 60)).is_ok());

    let missing = place.reviews.new_photo(id, &photo).unwrap_err();
    assert!(matches!(
        missing,
        StoreError::Book(crate::BookError::Picture(_))
    ));
    assert!(!missing.to_string().contains("Emma"));
    assert_eq!(names(&place.of(id, PHOTOS)).len(), before.len() + 1);
}
