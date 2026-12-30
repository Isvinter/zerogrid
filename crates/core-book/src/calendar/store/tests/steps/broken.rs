//! After a crash, and with files that cannot be read.

use super::*;

#[test]
fn a_crash_loses_at_most_the_last_step() {
    let place = Place::new();
    let id = changeable(&place, None);
    place.edit(id, title("eins"));
    let calendar = fs::read(place.of(id, CALENDAR)).unwrap();
    place.edit(id, title("zwei"));
    // Between the step and the calendar: "zwei" never came.
    fs::write(place.of(id, CALENDAR), &calendar).unwrap();
    assert_eq!(place.steps(id).len(), 2);
    assert!(place.can_undo(id));
    // The next change takes that place.
    place.edit(id, title("drei"));
    assert_eq!(place.steps(id).len(), 2);
    let titles = || place.calendars.undo(id).unwrap().map(|back| back.title);
    assert_eq!(titles().as_deref(), Some("eins"));

    // While one was taken back: its file is still there.
    let step = fs::read(&place.steps(id)[0]).unwrap();
    assert_eq!(titles(), Some(sample().title));
    fs::write(place.of(id, "step-0.json"), step).unwrap();
    assert!(!place.can_undo(id));
    assert_eq!(titles(), None);

    // The copy came, the calendar that names it did not.
    let orphan = Uuid::from_u128(5005);
    fs::write(copy_of(&place, id, orphan), "a copy").unwrap();
    place.edit(id, title("vier"));
    assert!(!copy_of(&place, id, orphan).exists());
    place.check(id);
}

#[test]
fn what_was_taken_back_does_not_come_again() {
    let place = Place::new();
    let id = changeable(&place, None);
    place.edit(id, title("eins"));
    place.edit(id, title("zwei"));
    // The program ended after the step of a third change.
    let latest = place.of(id, "step-2.json");
    fs::copy(place.of(id, CALENDAR), &latest).unwrap();
    // And again while "zwei" is taken back, here before the calendar is written: that
    // step has to be gone by then, or it would be "zwei" once more.
    let blocked = crate::folders::part_of(&place.of(id, CALENDAR));
    fs::create_dir(&blocked).unwrap();
    assert!(matches!(place.calendars.undo(id), Err(StoreError::Io(_))));
    assert_eq!(place.now(id).title, "zwei");
    assert!(!latest.exists() && place.steps(id).len() == 2);
    fs::remove_dir(&blocked).unwrap();
    let undo = || place.calendars.undo(id).unwrap().map(|back| back.title);
    assert_eq!(undo().as_deref(), Some("eins"));
    assert_eq!(undo(), Some(sample().title));
    assert_eq!(undo(), None);
}

#[test]
fn a_damaged_step_takes_only_the_steps_with_it() {
    for spoil in [cut as fn(&Path), make_newer] {
        let place = Place::new();
        let id = changeable(&place, None);
        let photo = place.bring(id, 0, 5000);
        let other = sample().sheets[0].photos[0].unwrap();
        place.edit(id, put(0, other));
        spoil(&place.steps(id)[1]);
        assert!(!place.can_undo(id));
        assert!(place.calendars.undo(id).unwrap().is_none());
        assert_eq!(place.calendars.list(None)[0].unread, None);
        // What comes from now on goes back.
        let now = place.now(id);
        place.edit(id, title("neu"));
        assert!(place.can_undo(id));
        // Nobody gets at the photo any more.
        assert!(!copy_of(&place, id, photo).exists());
        assert!(place.calendars.undo(id).unwrap().unwrap() == now);
        assert!(place.calendars.undo(id).unwrap().is_none());
        place.check(id);
    }
}

#[test]
fn nothing_goes_back_behind_a_damaged_step() {
    let place = Place::new();
    let id = changeable(&place, None);
    for text in ["eins", "zwei", "drei"] {
        place.edit(id, title(text));
    }
    cut(&place.steps(id)[1]);
    let undo = || place.calendars.undo(id).unwrap().map(|back| back.title);
    assert_eq!(undo().as_deref(), Some("zwei"));
    assert!(!place.can_undo(id));
    assert_eq!(undo(), None);
}

#[test]
fn a_run_that_is_finished_late_leaves_what_the_steps_need() {
    let place = Place::new();
    let id = changeable(&place, None);
    let photo = place.bring(id, 0, 5000);
    let page = Page::Month(0);
    place.edit(id, CalendarEdit::AsProposed { page });
    assert!(place.now(id) == place.calendars.proposal(id).unwrap());
    // The program ended before the calendar was noted as finished.
    place.calendars.set_stage(id, STOPPED, Vec::new()).unwrap();
    place.calendars.finish(id, &sample(), Vec::new()).unwrap();
    let back = place.calendars.undo(id).unwrap().unwrap();
    assert_eq!(back.sheets[0].photos, [Some(photo)]);
    place.check(id);
}

#[test]
fn without_its_proposal_a_calendar_can_be_changed_all_the_same() {
    for spoil in [cut as fn(&Path), make_newer] {
        let place = Place::new();
        let id = changeable(&place, None);
        spoil(&place.of(id, PROPOSAL));
        let back = CalendarEdit::AsProposed { page: Page::Cover };
        assert!(matches!(
            place.calendars.edit(id, back, None),
            Err(StoreError::CalendarEdit(CalendarEditError::NoProposal))
        ));
        let photo = place.bring(id, 0, 5000);
        assert!(place.now(id).place_of(photo).is_some());
        // Nobody knows what the proposal needs.
        place.calendars.undo(id).unwrap();
        assert!(copy_of(&place, id, photo).exists());
    }
}
