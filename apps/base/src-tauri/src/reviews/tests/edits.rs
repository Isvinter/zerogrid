//! What the user changes in the list.

use core_book::review::StoredOutline;

use super::year::add_tour_at;
use super::*;

#[test]
fn changes_come_back_and_are_stored_as_the_user_made_them() {
    let year = Year::new();
    let id = year.composed();
    let list = year.list(id);
    let [february, september] = [0, SEPTEMBER].map(|at| list.chapters[at].id);
    let day = At::Day {
        chapter: september,
        date: date(9, 12),
    };
    let edits = [
        OutlineEdit::Title {
            chapter: february,
            title: " Schnee ".into(),
        },
        OutlineEdit::Keywords {
            chapter: february,
            keywords: "Pulver".into(),
        },
        OutlineEdit::Kind {
            chapter: february,
            date: date(2, 6),
            what: DayKind::Ski,
        },
        OutlineEdit::TickDay {
            chapter: september,
            date: date(9, 5),
            on: false,
        },
        OutlineEdit::TickBetween(false),
        OutlineEdit::LeaveOut(day),
        OutlineEdit::LeaveOut(At::Between(year.rides[1])),
        OutlineEdit::Move {
            from: At::Loose(date(11, 10)),
            to: None,
        },
    ];
    for edit in edits {
        year.edit(id, edit).unwrap();
    }
    let last = year.list(id);
    let changed = &last.chapters[0];
    assert_eq!(
        (&*changed.title, changed.own_title, &*changed.keywords),
        ("Schnee", true, "Pulver")
    );
    assert_eq!(
        (changed.days[0].what, &*changed.days[0].name),
        (DayKind::Ski, "Skitag")
    );
    let days = &last.chapters[SEPTEMBER].days;
    assert_eq!((days.len(), days[0].ticked), (3, false));
    let between = last.between.as_ref().unwrap();
    assert_eq!(
        (between.ticked, &*between.values, between.recordings.len()),
        (false, "2 Touren · 8,9 km", 2)
    );
    let left_out: Vec<_> = last
        .left_out
        .iter()
        .map(|l| (l.chapter, l.day.date))
        .collect();
    assert_eq!(
        left_out,
        [(Some(september), date(9, 12)), (None, date(5, 4))]
    );
    assert_eq!((last.loose.len(), last.chapters.len()), (0, 4));
    let stored = stored(&year, id).outline;
    assert!(stored.changed);

    let list = year.edit(id, OutlineEdit::TakeBack { at: 0 }).unwrap();
    assert_eq!(list.chapters[SEPTEMBER].days.len(), 4);
}

/// A loose day can be one that a recording covers, as after a day was taken back.
#[test]
fn a_day_tells_whether_nobody_recorded_it() {
    let year = Year::new();
    add_tour_at(&year.s.place, "cycling", "2025-07-10", 12);
    let id = year.composed();
    let loose = |year: &Year| json_of(year.open(id))["list"]["loose"][0].clone();
    let day = loose(&year);
    assert_eq!(day["values"], "ohne Aufzeichnung");
    assert_eq!(day["unrecorded"], true);
    let store = &year.reviews().store;
    let to_a_ride = |list: &mut StoredOutline| {
        list.outline.loose[0].date = date(7, 10);
        Ok(())
    };
    store.change_outline(id, to_a_ride).unwrap();
    let day = loose(&year);
    assert_eq!(
        (&day["date"], &day["values"]),
        (&json!("2025-07-10"), &json!(""))
    );
    assert_eq!(
        (&day["unrecorded"], &day["recorded"]),
        (&json!(false), &json!(false))
    );
    let list = json_of(year.list(id));
    assert_eq!(list["chapters"][0]["days"][0]["unrecorded"], true);
    assert_eq!(list["chapters"][1]["days"][0]["unrecorded"], false);
    // Nobody misses a recording of a day at home.
    assert_eq!(list["chapters"][2]["days"][0]["unrecorded"], false);
}

/// The titles of other chapters can change too, so the page takes all of it.
#[test]
fn a_change_answers_with_the_whole_list() {
    let year = Year::new();
    let id = year.composed();
    let chapter = year.list(id).chapters[1].id;
    let whole = |at| OutlineEdit::Move {
        from: At::Loose(at),
        to: Some(chapter),
    };
    let edits = [
        whole(date(11, 10)),
        OutlineEdit::LeaveOutChapter { chapter },
    ];
    for edit in edits {
        let from = year.sources();
        let answer = json_of(year.reviews().edit(&from, id, edit).unwrap());
        assert_eq!(answer, json_of(year.open(id)));
    }
}

#[test]
fn a_refused_change_has_a_code_and_changes_nothing() {
    let year = Year::new();
    let id = year.composed();
    let list = year.list(id);
    let ids: Vec<Uuid> = list.chapters.iter().map(|chapter| chapter.id).collect();
    let before = stored(&year, id);
    let title = |chapter, title: String| OutlineEdit::Title { chapter, title };
    for (edit, wanted) in [
        (title(Uuid::from_u128(5), "x".into()), "review_not_here"),
        (
            OutlineEdit::Kind {
                chapter: ids[SEPTEMBER],
                date: date(9, 5),
                what: DayKind::Ski,
            },
            "review_recorded",
        ),
        (title(ids[0], "x".repeat(81)), "review_too_long"),
        (
            OutlineEdit::Split {
                chapter: ids[0],
                from: date(2, 6),
            },
            "review_only_day",
        ),
        (
            OutlineEdit::Join {
                chapter: ids[SEPTEMBER],
            },
            "review_month",
        ),
        (OutlineEdit::TakeBack { at: 0 }, "review_not_here"),
    ] {
        let refused = year.edit(id, edit).err().unwrap();
        assert_eq!(refused.code, wanted);
        assert_eq!(refused.most, (wanted == "review_too_long").then_some(80));
        assert!(stored(&year, id) == before);
    }
    let no_such = year.edit(Uuid::from_u128(5), OutlineEdit::TickBetween(false));
    assert_eq!(no_such.err().unwrap().code, "not_found");
}
