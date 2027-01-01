//! The list of a review, before there is a book.

use core_book::review::{Extent, ReviewKind};

use super::*;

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
            "photos_key": september["days"][0]["photos_key"],
            "photos_without": [],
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
fn why_one_waits_is_told_without_gathering() {
    let year = Year::new();
    let (id, reviews) = (year.composed(), year.reviews());
    let told = vec!["Ollama antwortet nicht.".to_owned()];
    let stage = ReviewStage::Book(Progress::Unfinished(core_book::Why::ModelGone));
    reviews.store.set_stage(id, stage, told.clone()).unwrap();
    reviews.forget_gathered();
    assert_eq!(reviews.remarks(year.scope(), id).unwrap(), told);
    assert!(reviews.gathered.of(year.scope(), id).is_none());
    for (scope, wanted) in [(KIM, "not_found"), (Scope::Nobody, "not_signed_in")] {
        assert_eq!(code(reviews.remarks(scope, id)), wanted);
    }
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
