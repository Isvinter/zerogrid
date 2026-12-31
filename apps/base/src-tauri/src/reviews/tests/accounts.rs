//! Reviews and ticked folders follow the accounts.

use core_app::{App, AppError};

use super::*;
use crate::account::{Removed, ask_to_take_over, remove_account, switch_with_books};
use crate::following::Following;
use crate::library::find::tests::Setup;
use crate::library::notes::Pending;

fn switch<T>(s: &Setup, change: impl FnOnce(&App) -> Result<T, AppError>) -> CommandResult<T> {
    let wait = std::time::Duration::ZERO;
    switch_with_books(
        &s.accounts,
        &s.place.app,
        s.place.belongings(),
        wait,
        change,
    )
    .0
}

fn remove(s: &Setup) -> Removed {
    let removed = switch(s, |app| remove_account(app, s.place.belongings(), PASSWORD));
    removed.unwrap()
}

/// One of this account, with nothing in its list.
fn add(place: &Place, scope: Scope) -> Uuid {
    let input = Default::default();
    let list = core_book::review::StoredOutline {
        outline: core_book::review::outline(&input, &asked().order),
        made_from: Uuid::nil(),
    };
    let store = &place.reviews.store;
    store
        .create(owner_of(scope).unwrap(), &asked(), &list)
        .unwrap()
}

#[test]
fn a_sign_in_asks_before_it_takes_reviews_over() {
    let place = Place::new();
    place.app.set_account_server("http://base.invalid").unwrap();
    let ask = |claim| ask_to_take_over(&place.app, place.belongings(), claim);
    add(&place, KIM);
    ask(false).unwrap();
    add(&place, NOBODY);
    let asked = ask(false).unwrap_err();
    assert_eq!(
        (asked.code, asked.claim.unwrap().reviews),
        ("claim_needed", 1)
    );
    ask(true).unwrap();
    // What is meant for one account is not promised to another.
    let meant = |pending: &mut Pending| pending.claim_for = Some(ALEX);
    place.reviews.notes.change(meant);
    ask(false).unwrap();
}

#[test]
fn signing_in_takes_over_reviews_and_ticks() {
    let year = Year::signed_in("reviews-claim");
    let s = &year.s;
    let app = &s.place.app;
    let id = add(&s.place, NOBODY);
    // As if the folder and its tick had been there before the account.
    app.set_outdoor_folder(year.outdoor, false).unwrap();
    switch(s, |app| app.lock()).unwrap();
    let ticks = format!("[\"{}\"]", year.outdoor);
    let storage = core_storage::Storage::open(&s.place.dir.join("outdoor.sqlite"));
    let mut storage = storage.unwrap();
    storage.set_setting("outdoor_folders", &ticks, 1).unwrap();
    switch(s, |app| app.unlock(ALEX, PASSWORD)).unwrap();
    assert_eq!(s.place.reviews.count(OF_ALEX), 1);
    assert_eq!(s.place.reviews.store.list(Some(ALEX))[0].id, id);
    let (_, ticked) = year.sources().folders().unwrap();
    assert!(ticked.contains(&year.outdoor));
    assert_eq!(storage.setting("outdoor_folders").unwrap(), None);
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn removing_the_account_removes_its_reviews_and_ticks() {
    let year = Year::signed_in("reviews-remove");
    let place = &year.s.place;
    year.composed();
    add(place, KIM);
    remove(&year.s).reviews.unwrap();
    assert_eq!(place.reviews.count(OF_ALEX), 0);
    assert_eq!(place.reviews.count(KIM), 1);
    assert!(place.reviews.notes.read() == Pending::default());
    let storage = core_storage::Storage::open(&place.dir.join("outdoor.sqlite")).unwrap();
    let key = format!("outdoor_folders:{}", ALEX.simple());
    assert_eq!(storage.setting(&key).unwrap(), None);
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_removal_that_was_cut_is_finished_at_the_next_start() {
    let (place, accounts) = Place::signed_in("reviews-cut");
    add(&place, OF_ALEX);
    // Base ended before anything was removed: the account is still there.
    place.reviews.will_forget(ALEX);
    place.reviews.finish_pending(&place.app, &accounts);
    assert_eq!(place.reviews.count(OF_ALEX), 1);
    assert!(place.reviews.notes.read() == Pending::default());

    // Base ended before the reviews were removed.
    place.reviews.will_forget(ALEX);
    place.app.remove_account_from_device().unwrap();
    let again = Reviews::new(&place.dir, Default::default());
    again.finish_pending(&place.app, &accounts);
    assert_eq!(again.count(OF_ALEX), 0);
    assert!(again.notes.read() == Pending::default());
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_removal_that_failed_is_told() {
    let (place, accounts) = Place::signed_in("reviews-left");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let dir = &s.place.dir;
    add(&s.place, OF_ALEX);
    // A folder that cannot be looked into, but also for root.
    let (folder, away) = (dir.join("reviews"), dir.join("away"));
    fs::rename(&folder, &away).unwrap();
    fs::write(&folder, b"x").unwrap();
    assert_eq!(code(remove(&s).reviews), "reviews_left");
    assert_eq!(s.place.reviews.notes.read().removed, [ALEX]);
    fs::remove_dir_all(dir).unwrap();
}
