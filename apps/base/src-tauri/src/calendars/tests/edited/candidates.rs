//! What a page can choose from.

use core_book::{Judgement, Kind};

use super::*;

#[test]
fn a_page_can_choose_from_what_was_kept_and_the_whole_month() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let more = year.s.of_tour("more", Some("2024-01-03T12:00:00Z"));
    let of_january = year.candidates(id, Some(0));
    assert_eq!(
        (&of_january["unread"], &of_january["away"]),
        (&Value::Null, &json!([]))
    );
    let (kept, month) = (ids(&of_january["kept"]), ids(&of_january["month"]));
    assert!(!kept.is_empty() && kept.is_disjoint(&month));
    assert!(month.contains(&more.to_string()));
    let january: BTreeSet<String> = kept.union(&month).cloned().collect();
    assert!(january.contains(&year.photo(1).to_string()));
    assert_eq!(january.len(), 3);
    for part in ["kept", "month"] {
        let all = of_january[part].as_array().unwrap();
        assert!(all.is_sorted_by_key(|one| one["taken"].as_i64()));
    }

    // Where those of the sheet stand, and small pictures of all.
    let standing = on(&year.opened(id), 1);
    let candidate = |photo: &Value| {
        let mut all = of_january["kept"].as_array().unwrap().iter();
        all.find(|one| one["photo"] == *photo).unwrap().clone()
    };
    for (field, photo) in standing.iter().enumerate() {
        let one = candidate(photo);
        assert_eq!(one["at"], json!({ "page": { "month": 0 }, "field": field }));
        let path = format!("{id}/photo/{}?thumb", photo.as_str().unwrap());
        assert_eq!(
            one["picture"],
            json!({ "scheme": "calendar", "path": path })
        );
    }
    let of_tour = of_january["month"].as_array().unwrap().iter();
    let of_tour = of_tour
        .clone()
        .find(|one| one["photo"] == json!(more))
        .unwrap();
    assert_eq!(of_tour["at"], Value::Null);
    let path = format!("{more}?thumb");
    assert_eq!(
        of_tour["picture"],
        json!({ "scheme": "media", "path": path })
    );

    // The cover has all of the calendar.
    let of_cover = year.candidates(id, None);
    let calendar = year.calendars().store.calendar(id).unwrap();
    assert_eq!(ids(&of_cover["kept"]).len(), calendar.photos.len());
    assert_eq!(of_cover["month"], json!([]));

    // One of July can be put into January, and is of January then, too.
    let july = year.photo(7);
    year.edit(id, put(0, 0, july));
    let now = year.candidates(id, Some(0));
    assert!(ids(&now["kept"]).contains(&july.to_string()));
}

#[test]
fn what_is_none_for_a_calendar_is_not_offered_again() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let more = [1, 2, 3, 4].map(|day| {
        let time = format!("2024-01-0{day}T12:0{day}:00Z");
        year.s.of_tour(&format!("more-{day}"), Some(&time))
    });
    let offered = || {
        let all = year.candidates(id, Some(0));
        let (kept, month) = (ids(&all["kept"]), ids(&all["month"]));
        kept.union(&month).cloned().collect::<BTreeSet<String>>()
    };
    let before = offered();
    assert!(more.iter().all(|photo| before.contains(&photo.to_string())));

    let store = &year.calendars().store;
    let standing = on(&year.opened(id), 1)[0].as_str().unwrap().to_owned();
    let mut done = store.done(id).unwrap();
    let unfit = Judgement::new(9.0, Kind::Unsuitable);
    done.marks.insert(more[0], Some(unfit));
    done.marks.insert(more[1], None);
    // What stands on a page can be exchanged all the same.
    done.marks.insert(standing.parse().unwrap(), None);
    store.keep(id, &done).unwrap();
    let words = crate::library::find::tests::label;
    let app = &year.s.place.app;
    let label = words(&["Mann", "Nacktheit"]);
    app.set_photo_label(more[2], &label).unwrap();
    let now = offered();
    let gone: BTreeSet<String> = before.difference(&now).cloned().collect();
    // Nor in a copy of it.
    let copy = year.calendars().copy(year.scope(), id, "Für Oma", &MUCH);
    let copy = json_of(copy.unwrap())["entry"]["id"]
        .as_str()
        .unwrap()
        .parse();
    let copied = year.candidates(copy.unwrap(), Some(0));
    let copied = &ids(&copied["kept"]) | &ids(&copied["month"]);
    assert_eq!(copied, now);
    let expected = more[..3].iter().map(Uuid::to_string);
    assert_eq!(gone, expected.collect::<BTreeSet<String>>());
    assert!(now.contains(&standing));
}

#[test]
fn the_month_is_that_of_the_period_and_the_folders() {
    needs_ffmpeg!();
    let year = Year::new();
    let mut only = asked();
    only.sources = Sources {
        tours: false,
        ..Sources::default()
    };
    only.period = Period::Years(2025, 2025);
    let id = year.made_of(only);
    let tour = year.s.of_tour("tour", Some("2025-01-03T12:00:00Z"));
    let (_, folder) = year
        .s
        .folder("b", &["IMG-20240111-1.jpg", "IMG-20250111-1.jpg"]);
    let [before, within] = ["IMG-20240111-1.jpg", "IMG-20250111-1.jpg"]
        .map(|name| year.s.id(&folder.join(name)).to_string());
    let all = |of: &Value| {
        let (kept, month) = (ids(&of["kept"]), ids(&of["month"]));
        kept.union(&month).cloned().collect::<BTreeSet<_>>()
    };
    let january = all(&year.candidates(id, Some(0)));
    assert!(january.contains(&within));
    assert!(!january.contains(&before) && !january.contains(&tour.to_string()));

    // Without its disk a folder is told of, and what the calendar has stays.
    fs::rename(&year.folder, year.folder.with_extension("away")).unwrap();
    fs::rename(&folder, folder.with_extension("away")).unwrap();
    let away = year.candidates(id, Some(0));
    assert_eq!(away["month"], json!([]));
    assert_eq!(away["away"].as_array().unwrap().len(), 2);
    assert!(!ids(&away["kept"]).is_empty());
}

#[test]
fn candidates_are_only_for_the_account() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let place = &year.s.place;
    let ask = |scope: &dyn Fn() -> Scope, id, sheet| {
        let (app, photos) = (&place.app, &place.photos);
        let calendars = &place.calendars;
        let asked = calendars.candidates((app, photos, &west()), scope, id, sheet);
        asked.map(json_of)
    };
    let own = || year.scope();
    assert_eq!(code(ask(&|| KIM, id, None)), "not_found");
    assert_eq!(code(ask(&own, Uuid::now_v7(), None)), "not_found");
    assert_eq!(code(ask(&own, id, Some(12))), "calendar_not_here");
    // Another account is opened while they are looked for.
    let asked = std::cell::Cell::new(0);
    let changing = || match asked.replace(asked.get() + 1) {
        0 => own(),
        _ => KIM,
    };
    assert_eq!(code(ask(&changing, id, Some(0))), "not_found");
    // Without the library there is still what the calendar has.
    let holidays = Holidays::default();
    let calendars = &place.calendars;
    calendars
        .set_days(own(), id, holidays, BTreeSet::new())
        .unwrap();
    let broken = Photos::open(&place.dir.join("nowhere"));
    let of = calendars.candidates((&place.app, &broken, &west()), &own, id, Some(0));
    let of = json_of(of.unwrap());
    // But only what stands on a page: nobody can tell which of the others are none for it.
    let calendar = calendars.store.calendar(id).unwrap();
    let all_stand = |kept: &BTreeSet<String>| {
        let mut kept = kept.iter();
        kept.all(|id| calendar.place_of(id.parse().unwrap()).is_some())
    };
    let kept = ids(&of["kept"]);
    assert!(of["unread"].is_string() && !kept.is_empty() && all_stand(&kept));
    let of = calendars.candidates((&place.app, &broken, &west()), &own, id, None);
    let of = json_of(of.unwrap());
    let kept = ids(&of["kept"]);
    assert!(of["unread"].is_string() && kept.len() >= 12 && all_stand(&kept));
    assert!(kept.len() < calendar.photos.len());
    // Nor without the marks.
    fs::write(calendars.store.folder(id).join("done.json"), "{").unwrap();
    let of = year.candidates(id, None);
    assert!(of["unread"].is_string() && ids(&of["kept"]) == kept);
}
