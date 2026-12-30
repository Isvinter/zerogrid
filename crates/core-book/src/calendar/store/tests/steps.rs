//! Changes that are stored, and how they are taken back.

mod broken;

use std::collections::BTreeSet;

use super::*;
use crate::calendar::edit::tests::random::{Dice, check};
use crate::calendar::edit::tests::sample;
use crate::calendar::store::added::Part;
use crate::calendar::{CalendarEdit, CalendarEditError, CalendarPhoto, FoundPhoto, NewPhoto};
use crate::picture::Crop;
use crate::picture::tests::needs_ffmpeg;

/// A calendar of [`sample`] with its copies.
pub(super) fn changeable(place: &Place, owner: Option<Uuid>) -> Uuid {
    let id = place.started(owner);
    for photo in sample().photos.keys() {
        fs::write(copy_of(place, id, *photo), photo.to_string()).unwrap();
    }
    place.calendars.finish(id, &sample(), Vec::new()).unwrap();
    id
}

pub(super) fn copy_of(place: &Place, id: Uuid, photo: Uuid) -> PathBuf {
    place.of(id, PHOTOS).join(format!("{photo}.jpg"))
}

/// The ids of the copies there are.
pub(super) fn copies(place: &Place, id: Uuid) -> BTreeSet<Uuid> {
    let names = names(&place.of(id, PHOTOS)).into_iter();
    names
        .map(|name| name.strip_suffix(".jpg").unwrap().parse().unwrap())
        .collect()
}

/// One that was found, with its copy as a run of it leaves it.
fn found(place: &Place, id: Uuid, number: u128) -> NewPhoto {
    let photo = Uuid::from_u128(number);
    let copy = Part(place.of(id, PHOTOS).join(format!("{photo}.x.part")));
    fs::write(&copy.0, photo.to_string()).unwrap();
    let known = CalendarPhoto {
        months: Vec::new(),
        ..crate::calendar::book::tests::photo((400, 300), &[])
    };
    NewPhoto {
        id: photo,
        photo: known,
        copy,
    }
}

fn put(sheet: usize, with: Uuid) -> CalendarEdit {
    let field = 0;
    CalendarEdit::Photo { sheet, field, with }
}

fn title(text: impl ToString) -> CalendarEdit {
    CalendarEdit::Title(text.to_string())
}

impl Place {
    fn now(&self, id: Uuid) -> Calendar {
        self.calendars.calendar(id).unwrap()
    }

    fn edit(&self, id: Uuid, edit: CalendarEdit) -> Calendar {
        self.calendars.edit(id, edit, None).unwrap()
    }

    /// Puts a found photo on a sheet.
    fn bring(&self, id: Uuid, sheet: usize, number: u128) -> Uuid {
        let new = found(self, id, number);
        let photo = new.id;
        self.calendars
            .edit(id, put(sheet, photo), Some(new))
            .unwrap();
        photo
    }

    fn can_undo(&self, id: Uuid) -> bool {
        self.calendars.can_undo(id, &self.now(id))
    }

    /// The step files, the oldest first.
    fn steps(&self, id: Uuid) -> Vec<PathBuf> {
        let numbers = self.calendars.steps(id).unwrap().into_iter();
        numbers
            .map(|number| self.of(id, &format!("step-{number}.json")))
            .collect()
    }

    /// Every photo of the calendar has its copy.
    fn check(&self, id: Uuid) {
        let now = self.now(id);
        check(&now, &self.calendars.proposal(id).unwrap());
        let copies = copies(self, id);
        assert!(now.photos.keys().all(|photo| copies.contains(photo)));
    }
}

#[test]
fn whatever_was_done_goes_back_one_by_one() {
    let place = Place::new();
    for seed in 0..25 {
        let id = changeable(&place, None);
        let mut dice = Dice::new(1000 + seed);
        let first = place.now(id);
        let mut before = Vec::new();
        for step in 0..20 {
            let now = place.now(id);
            let new = (dice.below(4) == 0).then(|| found(&place, id, 5000 + dice.below(3) as u128));
            let edit = match &new {
                Some(new) => put(dice.below(3), new.id),
                None => dice.edit(&now),
            };
            match place.calendars.edit(id, edit, new) {
                Ok(changed) => assert!(changed == place.now(id)),
                Err(StoreError::CalendarEdit(_)) => assert!(now == place.now(id)),
                Err(error) => panic!("{error}"),
            }
            place.check(id);
            if now != place.now(id) {
                before.push(now);
            }
            // At times one goes back in between.
            if step % 7 == 6 {
                let back = place.calendars.undo(id).unwrap();
                assert!(back == before.pop());
                place.check(id);
            }
        }
        while let Some(expected) = before.pop() {
            assert!(place.can_undo(id));
            // As after a restart.
            let calendars = Calendars::at(place.dir.path());
            assert!(calendars.undo(id).unwrap().unwrap() == expected);
            assert!(place.now(id) == expected);
            place.check(id);
        }
        assert!(place.now(id) == first && !place.can_undo(id));
        assert!(place.calendars.undo(id).unwrap().is_none());
        // Nothing of all that is left.
        assert_eq!(copies(&place, id), first.photos.into_keys().collect());
        assert!(place.steps(id).is_empty());
    }
}

#[test]
fn a_change_that_changes_nothing_makes_no_step() {
    let place = Place::new();
    let id = changeable(&place, None);
    let now = place.now(id);
    let there = now.sheets[1].photos[0].unwrap();
    place.edit(id, title(&now.title));
    place.edit(id, put(1, there));
    place.edit(id, CalendarEdit::Count { sheet: 1, count: 2 });
    place.calendars.change(id, |_| Ok(())).unwrap();
    assert!(!place.can_undo(id) && place.steps(id).is_empty());
    assert!(matches!(
        place
            .calendars
            .edit(id, CalendarEdit::NextCut { sheet: 0 }, None),
        Err(StoreError::CalendarEdit(CalendarEditError::NoOther))
    ));
    assert!(place.steps(id).is_empty() && place.now(id) == now);
}

#[test]
fn days_and_all_else_go_back_in_their_order() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    let list = [birthday(1, "Emma", (8, 21))];
    let days = |calendar: &mut Calendar| {
        calendar.take_days(&list);
        Ok(())
    };
    place.calendars.change(id, days).unwrap();
    place.edit(id, title("Für Oma"));
    let hide = |calendar: &mut Calendar| {
        calendar.hidden.insert(list[0].id);
        calendar.holidays = Holidays::default();
        Ok(())
    };
    place.calendars.change(id, hide).unwrap();
    let undo = || place.calendars.undo(id).unwrap().unwrap();
    let back = undo();
    assert!(back.hidden.is_empty() && back.holidays == first.holidays);
    assert_eq!(back.title, "Für Oma");
    assert_eq!(undo().own.len(), 1);
    assert!(undo() == first);
}

#[test]
fn only_the_last_fifty_are_kept_and_copies_as_long_as_one_needs_them() {
    let place = Place::new();
    let id = changeable(&place, None);
    let photo = place.bring(id, 0, 5000);
    let other = sample().sheets[0].photos[0].unwrap();
    // The step before this one names it, the calendar does not any more.
    place.edit(id, put(0, other));
    assert!(!place.now(id).photos.contains_key(&photo));
    for number in 0..49 {
        assert!(copy_of(&place, id, photo).exists(), "{number}");
        place.edit(id, title(number));
    }
    assert_eq!(place.steps(id).len(), 50);
    assert!(copy_of(&place, id, photo).exists());
    place.edit(id, title("one more"));
    assert_eq!(place.steps(id).len(), 50);
    assert!(!copy_of(&place, id, photo).exists());
    let mut back = 0;
    while place.calendars.undo(id).unwrap().is_some() {
        place.check(id);
        back += 1;
    }
    assert_eq!(back, 50);
    assert_eq!(place.now(id).title, sample().title);
}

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
    place.calendars.edit(id, put(0, photo), Some(one)).unwrap();
    let crop = Some(Crop { x: 0.1, y: 0.1 });
    place.edit(id, CalendarEdit::Crop { photo, crop });
    let now = place
        .calendars
        .edit(id, put(1, photo), Some(other))
        .unwrap();
    assert_eq!(now.photos[&photo].crop, crop);
    place.check(id);
}

#[test]
fn what_was_proposed_keeps_its_copies() {
    let place = Place::new();
    let id = changeable(&place, None);
    let spare = sample()
        .photos
        .into_iter()
        .find(|(id, _)| sample().place_of(*id).is_none());
    let (spare, _) = spare.unwrap();
    for number in 0..60 {
        let change = |calendar: &mut Calendar| {
            calendar.photos.remove(&spare);
            calendar.title = number.to_string();
            Ok(())
        };
        place.calendars.change(id, change).unwrap();
    }
    // Neither the calendar nor a step knows it any more.
    assert!(copy_of(&place, id, spare).exists());
}

#[test]
fn changes_at_the_same_time_are_all_kept() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    std::thread::scope(|scope| {
        for sheet in 0..4 {
            let place = &place;
            scope.spawn(move || {
                let calendars = Calendars::at(place.dir.path());
                let new = found(place, id, 6000 + sheet as u128);
                calendars.edit(id, put(sheet, new.id), Some(new)).unwrap();
                let count = CalendarEdit::Count { sheet, count: 4 };
                calendars.edit(id, count, None).unwrap();
            });
        }
    });
    let now = place.now(id);
    for sheet in 0..4 {
        let photo = Uuid::from_u128(6000 + sheet as u128);
        assert_eq!(now.place_of(photo).unwrap().0, Page::Month(sheet));
        assert_eq!(now.sheets[sheet].photos.len(), 4);
    }
    place.check(id);
    while place.calendars.undo(id).unwrap().is_some() {}
    assert!(place.now(id) == first);
}

#[test]
fn a_calendar_that_is_gone_or_not_made_is_not_changed() {
    let place = Place::new();
    let calendars = &place.calendars;
    let not_made = place.started(None);
    assert!(gone(calendars.edit(not_made, title("x"), None)));
    assert!(gone(calendars.undo(not_made)));
    let id = changeable(&place, None);
    let new = found(&place, id, 5000);
    calendars.delete(id).unwrap();
    assert!(gone(calendars.edit(id, put(0, new.id), Some(new))));
    assert!(gone(calendars.undo(id)));
    let photo = FoundPhoto {
        id: Uuid::from_u128(1),
        file: PathBuf::from("nowhere"),
        taken: None,
        faces: Vec::new(),
    };
    assert!(gone(calendars.new_photo(id, &photo)));
    assert!(!calendars.folder(id).exists());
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
    };
    assert!(!format!("{photo:?}").contains("Emma"));
    let photos = || names(&place.of(id, PHOTOS)).len();
    let before = photos();
    drop(place.calendars.new_photo(id, &photo).unwrap());
    assert_eq!(photos(), before);
    let new = place.calendars.new_photo(id, &photo).unwrap();
    // The original stays as it was, and may go.
    fs::remove_file(&file).unwrap();
    let now = place
        .calendars
        .edit(id, put(0, photo.id), Some(new))
        .unwrap();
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
