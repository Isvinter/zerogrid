//! What a list was gathered from stays in memory until something changes.

use super::year::add_tour;
use super::*;

#[test]
fn a_list_is_gathered_again_only_after_a_change() {
    let year = Year::new();
    let id = year.composed();
    let kept = || year.reviews().gathered.of(year.scope(), id).unwrap();
    let first = kept();
    year.list(id);
    year.edit(id, OutlineEdit::TickBetween(false)).unwrap();
    year.list(id);
    assert!(Arc::ptr_eq(&first, &kept()));
    let sport = |activity| {
        let app = &year.s.place.app;
        app.set_track_activity(year.hikes[0], activity).unwrap();
    };
    sport(Activity::SkiTour);
    // A click does not wait for it.
    let list = year.edit(id, OutlineEdit::TickBetween(true)).unwrap();
    assert!(!list.outdated && Arc::ptr_eq(&first, &kept()));
    assert!(year.list(id).outdated);
    assert!(!Arc::ptr_eq(&first, &kept()));
    // It is what it was again.
    sport(Activity::Hike);
    assert!(!year.list(id).outdated);

    // Only that of one review is kept.
    let other = year.composed();
    assert!(year.reviews().gathered.of(year.scope(), id).is_none());
    assert!(year.reviews().gathered.of(year.scope(), other).is_some());
    year.edit(id, OutlineEdit::TickBetween(false)).unwrap();
}

#[test]
fn a_new_list_has_what_changed_and_keeps_what_the_user_did() {
    let year = Year::new();
    let id = year.composed();
    let february = year.list(id).chapters[0].id;
    let title = OutlineEdit::Title {
        chapter: february,
        title: "Schnee".into(),
    };
    year.edit(id, title).unwrap();
    let app = &year.s.place.app;
    app.delete_track(year.hikes[3]).unwrap();
    app.delete_track(year.rides[0]).unwrap();
    add_tour(&year.s.place, "cycling", "2025-05-08");
    // What is gone is in no number any more.
    let list = year.list(id);
    assert!(list.outdated);
    let hikes = &list.chapters[SEPTEMBER];
    assert_eq!((hikes.photos, hikes.days[3].photos), (9, 0));
    assert_eq!(hikes.values, "3 Touren · 13,3 km · 600 Hm");
    assert_eq!(list.between.unwrap().recordings.len(), 2);

    let renewed = year.reviews().renew(&year.sources(), id).unwrap();
    let list = renewed.list.unwrap();
    assert!(!list.outdated);
    assert_eq!(list.chapters[0].title, "Schnee");
    assert_eq!(list.chapters[SEPTEMBER].days.len(), 3);
    assert_eq!(list.between.unwrap().recordings.len(), 3);
}

#[test]
fn another_account_sees_and_changes_nothing() {
    let year = Year::signed_in("reviews-others");
    let id = year.composed();
    let (reviews, from) = (year.reviews(), year.sources());
    let list = stored(&year, id);
    let of_kim = reviews
        .store
        .create(owner_of(KIM).unwrap(), &asked(), &list);
    let of_kim = of_kim.unwrap();
    let mine = year.scope();
    assert!(reviews.gathered.of(mine, id).is_some());
    assert_eq!(reviews.overview(year.scope()).reviews.len(), 1);
    assert_eq!(code(reviews.open(&from, of_kim)), "not_found");
    let tick = || OutlineEdit::TickBetween(false);
    assert_eq!(code(reviews.edit(&from, of_kim, tick())), "not_found");
    assert_eq!(code(reviews.renew(&from, of_kim)), "not_found");
    year.s.switch(|app| app.lock());
    // Nothing of it stays in memory.
    assert!(reviews.gathered.of(mine, id).is_none());
    assert_eq!(code(reviews.open(&from, id)), "not_signed_in");
    assert_eq!(code(reviews.edit(&from, id, tick())), "not_signed_in");
    assert_eq!(code(reviews.compose(&from, asked())), "not_signed_in");
    assert_eq!(code(ReviewForm::of(&from)), "not_signed_in");
    assert!(reviews.overview(Scope::Nobody).reviews.is_empty());
    year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    let form = ReviewForm::of_while(&from, || year.s.switch(|app| app.lock()));
    assert_eq!(code(form), "account_changed");
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}

#[test]
fn nothing_is_stored_for_an_account_that_is_gone_meanwhile() {
    let year = Year::signed_in("reviews-meanwhile");
    let (reviews, from) = (year.reviews(), year.sources());
    let lock = || year.s.switch(|app| app.lock());
    let unlock = || year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    let gone = reviews.compose_while(&from, asked(), lock);
    assert_eq!(code(gone), "account_changed");
    unlock();
    assert!(reviews.overview(year.scope()).reviews.is_empty());

    let id = year.composed();
    let kept = reviews.gathered.of(year.scope(), id);
    let before = stored(&year, id);
    let kept_while = |_| {
        lock();
        kept
    };
    let gone = reviews.change(&from, id, kept_while, |list, _, _| {
        list.outline.between_ticked = false;
        Ok(())
    });
    assert_eq!(code(gone), "account_changed");
    unlock();
    assert!(stored(&year, id) == before);
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}

/// The page had asked for the list just before the user had the book made.
#[test]
fn a_late_answer_shows_no_list_of_a_review_that_is_being_made() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let (reviews, from) = (year.reviews(), year.sources());
    let has_kept = || reviews.gathered.of(year.scope(), id).is_some();
    let started = std::cell::OnceCell::new();
    reviews.forget_gathered();
    let begin = || started.set(year.begin(id)).unwrap();
    let open = reviews.open_while(&from, id, begin).unwrap();
    assert!(open.list.is_none() && open.made.is_none());
    assert!(!has_kept());

    // It was even finished meanwhile.
    let started = started.into_inner().unwrap();
    year.run(&started, &PLAIN);
    let other = year.composed();
    reviews.forget_gathered();
    let make = || year.run(&year.begin(other), &PLAIN);
    let open = reviews.open_while(&from, other, make).unwrap();
    assert!(open.list.is_none() && open.made.is_some());
    assert!(reviews.gathered.of(year.scope(), other).is_none());
}

/// A run began and ended while the page waited for the list.
#[test]
fn a_late_answer_says_how_it_is_now() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let (reviews, from) = (year.reviews(), year.sources());
    let told = vec!["Ollama antwortet nicht.".to_owned()];
    reviews.forget_gathered();
    let halt = || {
        let stop = |_: &'static str, _: usize, _: usize| year.s.place.books.making().stop();
        let how = How {
            tell: &stop,
            ..PLAIN
        };
        year.run(&year.begin(id), &how);
        let stage = ReviewStage::Book(Progress::Unfinished(core_book::Why::ModelGone));
        reviews.store.set_stage(id, stage, told.clone()).unwrap();
    };
    let open = json_of(reviews.open_while(&from, id, halt).unwrap());
    assert!(!open["list"].is_null());
    assert_eq!(open["entry"], json_of(year.open(id))["entry"]);
    assert_ne!(open["entry"]["stage"], "draft");
    assert_eq!(open["remarks"], json!(told));
}

#[test]
fn other_maps_are_looked_at_the_next_time() {
    let year = Year::new();
    let app = &year.s.place.app;
    let id = year.composed();
    let mut before = year.reviews().gathered.of(year.scope(), id).unwrap();
    let mut is_gathered_again = || {
        year.list(id);
        let now = year.reviews().gathered.of(year.scope(), id).unwrap();
        let is_other = !Arc::ptr_eq(&before, &now);
        before = now;
        is_other
    };
    assert!(!is_gathered_again());
    let maps = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/regions");
    app.set_catalog_source(maps).unwrap();
    app.install_region("mini").unwrap();
    assert!(is_gathered_again() && !is_gathered_again());
    app.set_region_enabled("mini", false).unwrap();
    assert!(is_gathered_again() && !is_gathered_again());
    app.set_region_enabled("mini", true).unwrap();
    assert!(is_gathered_again());
    // The list is made from the same tours and photos.
    assert!(!year.list(id).outdated);
}
