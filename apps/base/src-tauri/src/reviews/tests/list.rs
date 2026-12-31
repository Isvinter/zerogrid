//! The list of a review, before there is a book.

use core_book::review::{Extent, ReviewKind, StoredOutline};

use super::year::{add_tour, add_tour_at};
use super::*;

const SEPTEMBER: usize = 1;

fn stored(year: &Year, id: Uuid) -> StoredOutline {
    year.reviews().store.outline(id).unwrap()
}

fn titles(open: &OpenReview) -> Vec<&str> {
    let chapters = open.list.as_ref().unwrap().chapters.iter();
    chapters.map(|chapter| &*chapter.title).collect()
}

#[test]
fn a_draft_is_made_and_shown_with_all_there_is() {
    let year = Year::new();
    let id = year.composed();
    let overview = json_of(year.reviews().overview(year.scope()));
    let entry = &overview["reviews"][0];
    assert_eq!(
        (&entry["id"], &entry["stage"], &entry["kind"]),
        (&json!(id), &json!("draft"), &json!("mixed"))
    );
    assert_eq!(
        (&entry["from"], &entry["to"], &entry["title"]),
        (&json!("2025-01-01"), &json!("2025-12-31"), &json!("2025"))
    );
    assert_eq!(
        (&entry["cover"], &entry["pages"]),
        (&json!(null), &json!(0))
    );
    assert_eq!(overview["running"], json!(null));

    let open = year.open(id);
    assert_eq!(
        titles(&open),
        ["Draußen im Februar", "Zu Fuß im September", "Dezember"]
    );
    let shown = json_of(open);
    assert_eq!(shown["entry"], *entry);
    assert_eq!(shown["asked"], json_of(asked()));
    assert_eq!(
        (&shown["remarks"], &shown["made"]),
        (&json!([]), &json!(null))
    );
    let list = &shown["list"];
    let september = &list["chapters"][SEPTEMBER];
    assert_eq!(september["kind"], "group");
    assert_eq!(september["when"], "5. – 26. September");
    assert_eq!(september["values"], "4 Touren · 17,8 km · 800 Hm");
    assert_eq!(
        (&september["photos"], &september["ticked"]),
        (&json!(12), &json!(true))
    );
    assert_eq!(
        september["days"][0],
        json!({
            "date": "2025-09-05",
            "when": "5. September",
            "what": { "tour": "hike" },
            "name": "Wanderung",
            "recorded": true,
            "unrecorded": false,
            "tours": [year.hikes[0]],
            "values": "4,4 km · 200 Hm",
            "until": null,
            "goes_on": false,
            "photos": 3,
            "ticked": true,
        })
    );
    let skiing = &list["chapters"][0]["days"][0];
    assert_eq!(
        (&skiing["what"], &skiing["recorded"], &skiing["values"]),
        (
            &json!("outdoors"),
            &json!(false),
            &json!("ohne Aufzeichnung")
        )
    );
    assert_eq!(
        list["chapters"][2]["kind"],
        json!({ "month": { "year": 2025, "month": 12 } })
    );
    let between = &list["between"];
    assert_eq!(
        (&between["ticked"], &between["values"]),
        (&json!(true), &json!("3 Touren · 13,3 km"))
    );
    let rides = between["recordings"].as_array().unwrap().iter();
    let rides: Vec<&serde_json::Value> = rides.map(|ride| &ride["id"]).collect();
    assert_eq!(json!(rides), json!(year.rides));
    assert_eq!(between["recordings"][0]["name"], "Radtour");
    assert_eq!(list["loose"][0]["date"], "2025-11-10");
    assert_eq!(
        (&list["left_out"], &list["hints"], &list["suspects"]),
        (&json!([]), &json!([]), &json!(0))
    );
    assert_eq!(list["outdated"], json!(false));
    assert!(list["pages"].as_u64().unwrap() > 10);
}

#[test]
fn a_family_counts_nothing() {
    let year = Year::new();
    let mut asked = asked();
    asked.order.kind = ReviewKind::Family;
    let id = year.reviews().compose(&year.sources(), asked).unwrap();
    let list = year.list(id);
    assert!(list.between.is_none());
    let days = list.chapters.iter().flat_map(|chapter| &chapter.days);
    let values: Vec<&str> = days.map(|day| &*day.values).collect();
    assert!(values.iter().all(|v| ["", "ohne Aufzeichnung"].contains(v)));
}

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

/// A name would stay after its day has gone.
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
fn names_from_the_maps_are_shown_and_not_stored() {
    let year = Year::new();
    let id = year.composed();
    let kept = year.reviews().gathered.of(year.scope(), id).unwrap();
    let before = stored(&year, id);
    kept.name_for_tests(&before.outline, "Beispielspitze");
    let list = year.edit(id, OutlineEdit::TickBetween(false)).unwrap();
    let titles: Vec<&str> = list.chapters.iter().map(|c| &*c.title).collect();
    assert_eq!(titles, ["Beispielspitze"; 3]);
    assert!(list.chapters.iter().all(|chapter| !chapter.own_title));
    assert!(stored(&year, id).outline.chapters == before.outline.chapters);
    // Another day may have another name.
    let day = At::Day {
        chapter: list.chapters[SEPTEMBER].id,
        date: date(9, 5),
    };
    let list = year.edit(id, OutlineEdit::LeaveOut(day)).unwrap();
    let mut titles = list.chapters.iter().map(|c| &*c.title);
    assert!(titles.all(|title| title != "Beispielspitze"));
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

#[test]
fn a_year_with_nothing_makes_no_review_and_says_why() {
    let year = Year::new();
    let mut undated = fs::read(year.path.join("IMG-20250206-1.jpg")).unwrap();
    undated.push(1);
    fs::write(year.path.join("x.jpg"), undated).unwrap();
    crate::library::tests::read_all(&year.s.place, &year.s.accounts);
    let mut asked = asked();
    asked.order.from = date(3, 1);
    asked.order.to = date(3, 31);
    let refused = year.reviews().compose(&year.sources(), asked);
    let refused = json_of(refused.unwrap_err());
    assert_eq!(refused["code"], "review_nothing");
    assert_eq!(
        refused["reasons"],
        json!([
            "In diesem Zeitraum gibt es nicht genug für ein Kapitel",
            "1 Foto hat kein Datum und fehlt im Rückblick",
        ])
    );
    assert!(year.reviews().overview(year.scope()).reviews.is_empty());
}

#[test]
fn only_a_year_at_most_and_a_short_title_are_taken() {
    let period = |from, to| {
        let mut asked = asked();
        (asked.order.from, asked.order.to) = (from, to);
        checked(asked)
    };
    let day = |year, month, day| {
        let month = time::Month::try_from(month).unwrap();
        Date::from_calendar_date(year, month, day).unwrap()
    };
    for (from, to) in [
        (day(2025, 1, 1), day(2025, 12, 31)),
        (day(2025, 7, 1), day(2026, 6, 30)),
        (day(2024, 2, 29), day(2025, 2, 28)),
        (day(2025, 5, 5), day(2025, 5, 5)),
    ] {
        period(from, to).unwrap();
    }
    for (from, to) in [
        (day(2025, 1, 1), day(2026, 1, 1)),
        (day(2024, 2, 29), day(2025, 3, 1)),
        (day(2025, 5, 5), day(2025, 5, 4)),
    ] {
        assert_eq!(code(period(from, to)), "review_period");
    }
    assert_eq!(code(period(day(1899, 1, 1), day(1899, 2, 1))), "invalid");
    let mut long = asked();
    long.order.extent = Extent::Long;
    long.order.title = "  2025 ".into();
    assert_eq!(checked(long.clone()).unwrap().order.title, "2025");
    long.order.below = "x".repeat(81);
    let refused = checked(long).unwrap_err();
    assert_eq!((refused.code, refused.most), ("review_too_long", Some(80)));
}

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

#[test]
fn what_cannot_be_read_is_told() {
    let year = Year::new();
    let id = year.composed();
    let file = year.reviews().store.folder(id).join("outline.json");
    fs::write(&file, b"{\"version\":99}").unwrap();
    let entry = json_of(year.reviews().overview(year.scope()));
    assert_eq!(entry["reviews"][0]["unread"], "newer");
    let from = year.sources();
    assert_eq!(code(year.reviews().open(&from, id)), "review_newer");
    fs::write(&file, b"{").unwrap();
    assert_eq!(code(year.reviews().open(&from, id)), "review_damaged");
}

/// The page shows errors, and the terminal has what `Debug` writes.
#[test]
fn nothing_private_is_told() {
    let year = Year::new();
    let id = year.composed();
    let form = ReviewForm::of(&year.sources()).unwrap();
    let overview = year.reviews().overview(year.scope());
    let told = format!("{:?} {form:?} {overview:?}", year.open(id));
    for private in ["2025", "Geheim", "Unser", "September", "IMG", "outdoors"] {
        assert!(!told.contains(private), "{private}: {told}");
    }
    assert!(told.contains(&id.to_string()));
}
