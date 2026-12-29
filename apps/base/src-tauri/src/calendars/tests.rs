use std::fs;
use std::sync::Arc;
use std::time::Duration;

use core_app::{App, AppError};
use core_book::StoreError;
use core_book::calendar::{
    Asked, CalendarOrder, DayError, Holidays, OwnDay, OwnKind, Period, Preset, Sources,
};
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::account::tests::ALEX;
use crate::account::{Removed, Viewer, ask_to_take_over, remove_account, switch_with_books};
use crate::books::tests::{KIM, PASSWORD, Place, code, json_of};
use crate::error::CommandError;
use crate::library::notes::Pending;

const NOBODY: Scope = Scope::Unowned;
const OF_ALEX: Scope = Scope::Owner(ALEX);

fn count(calendars: usize, own_days: usize) -> Count {
    Count {
        calendars,
        own_days,
        days_unread: false,
    }
}

/// As [`count`], with a list that cannot be read.
fn unread(calendars: usize) -> Count {
    Count {
        days_unread: true,
        ..count(calendars, 0)
    }
}

fn add_calendar(place: &Place, scope: Scope) -> Uuid {
    let asked = Asked {
        order: CalendarOrder {
            first: (2028, 1),
            title: "2028".to_owned(),
            below: "Unser Jahr".to_owned(),
            persons: Vec::new(),
            holidays: Holidays::default(),
        },
        period: Period::All,
        sources: Sources::default(),
    };
    let owner = owner_of(scope).unwrap();
    place.calendars.store.create(owner, &asked).unwrap()
}

fn set_birthdays(place: &Place, scope: Scope, names: &[&str]) {
    let birthday = |name: &&str| OwnDay {
        id: Uuid::now_v7(),
        text: (*name).to_owned(),
        month: 8,
        day: 21,
        kind: OwnKind::Birthday { born: None },
    };
    let preset = Preset {
        own: names.iter().map(birthday).collect(),
        ..Preset::default()
    };
    let owner = owner_of(scope).unwrap();
    place.calendars.store.set_preset(owner, &preset).unwrap();
}

fn accounts_of(app: &App) -> Accounts {
    let viewer = Arc::new(Viewer::new());
    viewer.refresh(app);
    Accounts::new(viewer)
}

fn switch<T>(
    place: &Place,
    accounts: &Accounts,
    change: impl FnOnce(&App) -> Result<T, AppError>,
) -> CommandResult<T> {
    let wait = Duration::ZERO;
    switch_with_books(accounts, &place.app, place.belongings(), wait, change).0
}

fn remove(place: &Place, accounts: &Accounts, password: &str) -> CommandResult<Removed> {
    switch(place, accounts, |app| {
        remove_account(app, &place.calendars, &place.photos, password)
    })
}

/// The list of nobody cannot be read any more.
fn spoil_birthdays(place: &Place) -> Vec<u8> {
    let file = place.dir.join("calendars/preset.json");
    fs::write(&file, b"{\"version\":").unwrap();
    fs::read(file).unwrap()
}

#[test]
fn only_its_own_are_counted() {
    let place = Place::new();
    assert_eq!(place.calendars.count(NOBODY), count(0, 0));
    add_calendar(&place, NOBODY);
    add_calendar(&place, OF_ALEX);
    set_birthdays(&place, OF_ALEX, &["Emma", "Opa"]);
    assert_eq!(place.calendars.count(NOBODY), count(1, 0));
    assert_eq!(place.calendars.count(OF_ALEX), count(1, 2));
    assert_eq!(place.calendars.count(KIM), count(0, 0));
    assert_eq!(place.calendars.count(Scope::Nobody), count(0, 0));
    // Nobody knows whose this one is.
    let unknown = add_calendar(&place, NOBODY);
    let state = place.calendars.store.folder(unknown).join("state.json");
    fs::write(state, b"{").unwrap();
    assert_eq!(place.calendars.count(NOBODY), count(1, 0));
    assert_eq!(
        json_of(place.calendars.count(OF_ALEX)),
        json!({ "calendars": 1, "own_days": 2, "days_unread": false })
    );
}

#[test]
fn a_sign_in_asks_before_it_takes_calendars_over() {
    type Add = fn(&Place);
    let adds: [(Add, Count); 2] = [
        (
            |place| {
                add_calendar(place, NOBODY);
            },
            count(1, 0),
        ),
        (
            |place| set_birthdays(place, NOBODY, &["Emma", "Oma"]),
            count(0, 2),
        ),
    ];
    for (add, wanted) in adds {
        let place = Place::new();
        let ask = |claim| ask_to_take_over(&place.app, &place.calendars, &place.photos, claim);
        place.app.set_account_server("http://base.invalid").unwrap();
        // Those of others are nothing to be told of.
        add_calendar(&place, KIM);
        set_birthdays(&place, KIM, &["Paul"]);
        ask(false).unwrap();
        add(&place);
        let asked = ask(false).unwrap_err();
        assert_eq!(asked.code, "claim_needed");
        let claim = asked.claim.unwrap();
        assert_eq!(count(claim.calendars, claim.own_days), wanted);
        assert_eq!((claim.entries.tours, claim.folders), (1, 0));
        ask(true).unwrap();

        // What is meant for one account is not promised to another, but the
        // photo folders still are.
        let meant = |pending: &mut Pending| pending.claim_for = Some(ALEX);
        place.calendars.notes.change(meant);
        ask(false).unwrap();
        place
            .photos
            .library()
            .unwrap()
            .person_named(None, "Emma")
            .unwrap();
        let claim = ask(false).unwrap_err().claim.unwrap();
        assert_eq!(count(claim.calendars, claim.own_days), count(0, 0));
        assert_eq!(claim.persons, 1);
    }
}

#[test]
fn calendars_are_asked_for_though_the_folders_are_meant_for_somebody() {
    let place = Place::new();
    place.app.set_account_server("http://base.invalid").unwrap();
    add_calendar(&place, NOBODY);
    // As a sign-in leaves it that could not take them over.
    let noted = format!("{{\"claim_for\":\"{ALEX}\"}}");
    fs::write(place.dir.join("photos-pending.json"), noted).unwrap();
    let asked = ask_to_take_over(&place.app, &place.calendars, &place.photos, false);
    assert_eq!(asked.unwrap_err().claim.unwrap().calendars, 1);
}

#[test]
fn both_questions_tell_of_a_list_that_cannot_be_read() {
    let (place, accounts) = Place::signed_in("calendars-unread");
    place.app.set_account_server("http://base.invalid").unwrap();
    set_birthdays(&place, OF_ALEX, &["Emma"]);
    let file = |name: String| place.dir.join("calendars").join(name);
    let mine = file(format!("preset-{ALEX}.json"));
    let newer: &[u8] = b"{\"version\":99}";
    for bytes in [b"{\"version\":", newer] {
        // Before the account is removed.
        fs::write(&mine, bytes).unwrap();
        assert_eq!(place.calendars.count(OF_ALEX), unread(0));
        assert_eq!(place.calendars.count(KIM), count(0, 0));
        // Before a sign-in, also if there is nothing else.
        let ask = || ask_to_take_over(&place.app, &place.calendars, &place.photos, false);
        ask().unwrap();
        fs::write(file("preset.json".to_owned()), bytes).unwrap();
        let claim = ask().unwrap_err().claim.unwrap();
        assert!(claim.days_unread);
        assert_eq!((claim.calendars, claim.own_days), (0, 0));
        fs::remove_file(file("preset.json".to_owned())).unwrap();
    }
    let removed = remove(&place, &accounts, PASSWORD).unwrap();
    removed.calendars.unwrap();
    assert!(!mine.exists());
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn the_page_hears_of_a_list_that_stayed_behind() {
    let (place, accounts) = Place::signed_in("calendars-left");
    let preset = |scope| place.calendars.preset(scope);
    set_birthdays(&place, OF_ALEX, &["Emma"]);
    set_birthdays(&place, NOBODY, &["Oma"]);
    let shown = json_of(preset(OF_ALEX).unwrap());
    assert_eq!(shown["left_unread"], json!(false));
    assert_eq!(shown["own"][0]["text"], "Emma");

    let file = place.dir.join("calendars/preset.json");
    let healthy = fs::read(&file).unwrap();
    spoil_birthdays(&place);
    assert_eq!(code(preset(NOBODY)), "days_damaged");
    assert_eq!(code(preset(Scope::Nobody)), "not_signed_in");
    place.calendars.claim(OF_ALEX);
    let shown = preset(OF_ALEX).unwrap();
    assert!(shown.left_unread);
    assert_eq!(shown.preset.own.len(), 1);
    // It is no business of others.
    assert!(!preset(KIM).unwrap().left_unread);

    fs::write(&file, healthy).unwrap();
    place.calendars.finish_pending(&place.app, &accounts);
    let shown = preset(OF_ALEX).unwrap();
    assert_eq!((shown.preset.own.len(), shown.left_unread), (2, false));
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn signing_in_takes_over_what_is_of_no_account() {
    let (place, _) = Place::signed_in("calendars-claim");
    let id = add_calendar(&place, NOBODY);
    set_birthdays(&place, NOBODY, &["Emma", "Oma"]);
    set_birthdays(&place, OF_ALEX, &["Emma"]);
    place.app.lock().unwrap();
    let accounts = accounts_of(&place.app);
    switch(&place, &accounts, |app| app.unlock(ALEX, PASSWORD)).unwrap();
    assert_eq!(place.calendars.count(OF_ALEX), count(1, 2));
    assert_eq!(place.calendars.count(NOBODY), count(0, 0));
    assert_eq!(place.calendars.store.list(Some(ALEX))[0].id, id);
    assert!(!place.calendars.are_meant_for_somebody());
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn what_failed_goes_to_whom_it_was_meant_for() {
    let (place, accounts) = Place::signed_in("calendars-meant");
    let calendars = &place.calendars;
    add_calendar(&place, NOBODY);
    set_birthdays(&place, NOBODY, &["Emma"]);
    let healthy = fs::read(place.dir.join("calendars/preset.json")).unwrap();
    let spoilt = spoil_birthdays(&place);
    calendars.claim(OF_ALEX);
    // All that can be done is done, and nothing written over.
    assert_eq!(calendars.count(OF_ALEX), count(1, 0));
    let file = place.dir.join("calendars/preset.json");
    assert_eq!(fs::read(&file).unwrap(), spoilt);
    assert!(calendars.are_meant_for_somebody());
    fs::write(&file, healthy).unwrap();
    // The next time somebody else is the first.
    calendars.claim(KIM);
    assert_eq!(calendars.count(KIM), count(0, 0));
    assert_eq!(calendars.count(OF_ALEX), count(1, 1));
    // That was once.
    add_calendar(&place, NOBODY);
    calendars.claim(KIM);
    assert_eq!(calendars.count(KIM), count(1, 0));

    // The next start does it as well.
    add_calendar(&place, NOBODY);
    calendars.finish_pending(&place.app, &accounts);
    assert_eq!(calendars.count(OF_ALEX), count(2, 1));
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn removing_the_account_removes_its_calendars() {
    let (place, accounts) = Place::signed_in("calendars-remove");
    for scope in [OF_ALEX, KIM] {
        add_calendar(&place, scope);
        set_birthdays(&place, scope, &["Emma"]);
    }
    let refused = remove(&place, &accounts, "wrong horse battery");
    assert_eq!(code(refused), "wrong_password");
    assert_eq!(place.calendars.count(OF_ALEX), count(1, 1));
    let removed = remove(&place, &accounts, PASSWORD).unwrap();
    removed.calendars.unwrap();
    assert_eq!(place.calendars.count(OF_ALEX), count(0, 0));
    assert_eq!(place.calendars.count(KIM), count(1, 1));
    assert!(place.calendars.notes.read() == Pending::default());
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_removal_that_failed_is_told_and_finished_at_the_next_start() {
    let (place, accounts) = Place::signed_in("calendars-cut");
    add_calendar(&place, OF_ALEX);
    set_birthdays(&place, OF_ALEX, &["Emma"]);
    // Base ended before anything was removed: the account is still there.
    place.calendars.will_forget(ALEX);
    place.calendars.finish_pending(&place.app, &accounts);
    assert_eq!(place.calendars.count(OF_ALEX), count(1, 1));
    assert!(place.calendars.notes.read() == Pending::default());

    // A folder that cannot be looked into, but also for root.
    let (folder, away) = (place.dir.join("calendars"), place.dir.join("away"));
    fs::rename(&folder, &away).unwrap();
    fs::write(&folder, b"x").unwrap();
    let removed = remove(&place, &accounts, PASSWORD).unwrap();
    assert_eq!(code(removed.calendars), "calendars_left");
    assert_eq!(place.calendars.notes.read().removed, [ALEX]);
    fs::remove_file(&folder).unwrap();
    fs::rename(&away, &folder).unwrap();
    assert_eq!(place.calendars.count(OF_ALEX), count(1, 1));
    place.calendars.finish_pending(&place.app, &accounts);
    assert_eq!(place.calendars.count(OF_ALEX), count(0, 0));
    assert!(place.calendars.notes.read() == Pending::default());
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_removed_account_gets_nothing_that_comes_later() {
    let (place, _) = Place::signed_in("calendars-later");
    let meant = |pending: &mut Pending| pending.claim_for = Some(ALEX);
    // What was meant for it before goes with it.
    add_calendar(&place, NOBODY);
    place.calendars.notes.change(meant);
    place.calendars.will_forget(ALEX);
    assert_eq!(place.calendars.count(OF_ALEX), count(1, 0));
    place.app.remove_account_from_device().unwrap();
    // Base ended here; what comes now is of nobody.
    set_birthdays(&place, NOBODY, &["Oma"]);
    let accounts = accounts_of(&place.app);
    place.calendars.finish_pending(&place.app, &accounts);
    assert_eq!(place.calendars.count(OF_ALEX), count(0, 0));
    assert_eq!(place.calendars.count(NOBODY), count(0, 1));
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_list_of_birthdays_has_codes_of_its_own() {
    for (error, code) in [
        (StoreError::DaysDamaged, "days_damaged"),
        (StoreError::DaysNewer, "days_newer"),
        (DayError::Text.into(), "day_text"),
        (DayError::Date.into(), "day_date"),
        (DayError::Year.into(), "day_year"),
        (DayError::TooMany.into(), "days_too_many"),
    ] {
        assert_eq!(CommandError::from(error).code, code);
    }
}
