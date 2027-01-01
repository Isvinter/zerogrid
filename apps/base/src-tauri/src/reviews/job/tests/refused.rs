//! When no run begins, and what cannot be done during one.

use super::*;

#[test]
fn nothing_else_is_made_meanwhile_and_the_list_stays() {
    let year = Year::new();
    let (id, other) = (year.composed(), year.composed());
    let (reviews, from) = (year.reviews(), year.sources());
    let started = year.begin(id);
    let before = reviews.store.outline(id).unwrap();
    let open = year.open(id);
    assert!(open.list.is_none() && open.made.is_none());
    let tick = || OutlineEdit::TickBetween(false);
    assert_eq!(year.edit(id, tick()).err().unwrap().code, "book_busy");
    assert_eq!(code(reviews.renew(&from, id)), "book_busy");
    assert_eq!(code(reviews.delete(year.scope(), id)), "book_busy");
    assert!(reviews.store.outline(id).unwrap() == before);
    for review in [id, other] {
        let begun = reviews.begin(year.scope(), review, &MUCH);
        assert_eq!(code(begun), "book_busy");
    }
    // Of another one the list can be changed.
    year.edit(other, tick()).unwrap();
    reviews.delete(year.scope(), other).unwrap();
    let place = &year.s.place;
    assert!(place.books.making().is_busy());
    let stop = started.stop.clone();
    reviews.cancel(Scope::Owner(ALEX)).unwrap();
    assert!(!stop.load(Ordering::SeqCst));
    reviews.cancel(year.scope()).unwrap();
    assert!(stop.load(Ordering::SeqCst));
    year.run(&started, &PLAIN);
    assert_eq!(year.state(id), (STOPPED_ONE, vec![]));

    begin_calendar(place, year.scope());
    let begun = reviews.begin(year.scope(), id, &MUCH);
    assert_eq!(code(begun), "book_busy");
    // The list does not wait for a calendar.
    year.edit(id, tick()).unwrap();
    place.calendars.end();
}

/// A change that looked whether a run is on before one began.
#[test]
fn a_run_that_begins_during_a_change_refuses_it() {
    let year = Year::new();
    let id = year.composed();
    let before = year.reviews().store.outline(id).unwrap();
    let kept = year.reviews().gathered.of(year.scope(), id);
    let begun = |_| {
        year.begin(id);
        kept
    };
    let refused = year
        .reviews()
        .change(&year.sources(), id, begun, |list, _, _| {
            list.outline.between_ticked = false;
            Ok(())
        });
    assert_eq!(code(refused), "book_busy");
    assert!(year.reviews().store.outline(id).unwrap() == before);
    year.reviews().end();
}

#[test]
fn a_list_without_a_tick_makes_no_book() {
    let year = Year::new();
    let id = year.composed();
    let chapters = year.list(id).chapters;
    let begin = |free| year.reviews().begin(year.scope(), id, free);
    for chapter in &chapters {
        begin(&MUCH).unwrap();
        year.reviews().end();
        let off = OutlineEdit::TickChapter {
            chapter: chapter.id,
            on: false,
        };
        year.edit(id, off).unwrap();
    }
    // What is in between is still in the book.
    begin(&MUCH).unwrap();
    year.reviews().end();
    year.edit(id, OutlineEdit::TickBetween(false)).unwrap();
    let refused = json_of(begin(&MUCH).unwrap_err());
    assert_eq!(refused["code"], "review_nothing");
    assert_eq!(refused["reasons"][0], "In der Liste ist nichts angehakt.");
    // Not one day of the chapter that is ticked again.
    let chapter = &chapters[0];
    let on = OutlineEdit::TickChapter {
        chapter: chapter.id,
        on: true,
    };
    year.edit(id, on).unwrap();
    for day in &chapter.days {
        let off = OutlineEdit::TickDay {
            chapter: chapter.id,
            date: day.date,
            on: false,
        };
        begin(&MUCH).unwrap();
        year.reviews().end();
        year.edit(id, off).unwrap();
    }
    assert_eq!(code(begin(&MUCH)), "review_nothing");
    assert!(!year.s.place.books.making().is_busy());
}

#[test]
fn without_room_nothing_begins() {
    let year = Year::new();
    let id = year.composed();
    let begun = year.reviews().begin(year.scope(), id, &|_| Ok(1_000_000));
    assert_eq!(code(begun), "review_no_space");
    assert!(!year.s.place.books.making().is_busy());
    assert_eq!(year.state(id).0, ReviewStage::Draft);
}
