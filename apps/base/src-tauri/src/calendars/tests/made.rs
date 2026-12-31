//! What the page is told of a calendar, and what it changes about its days.

use core_book::calendar::{Land, Regional};

use super::super::check::check;
use super::*;
use crate::book_models::tests::{helpful, ollama, settings};
use crate::book_models::{ModelSettings, ModelState};
use crate::library::find::tests::{Setup, west};

fn no_models() -> ModelState {
    ModelState::now(&settings("http://127.0.0.1:1".to_owned()))
}

#[test]
fn an_open_calendar_tells_all_the_page_needs() {
    needs_ffmpeg!();
    // April has no photo of its own.
    let year = Year::of(Setup::new(), (1..=12).filter(|month| *month != 4));
    // The font has no letters for the second one, and March has more than fit.
    let mut list = vec![birthday("Emma", (1, 6)), birthday("奶奶", (2, 3))];
    list.extend((1..=30).map(|day| birthday(&format!("Paul {day}"), (3, day))));
    year.set_days(&list);
    let mut asked = asked();
    asked.order.holidays.land = Some(Land::Bayern);
    let id = year.made_of(asked.clone());
    let calendars = year.calendars();
    // Longer than the form allows: up to there there is room for most.
    let lengthen = |calendar: &mut Calendar| {
        calendar.title = "Ein sehr langer Titel ".repeat(60);
        Ok(())
    };
    calendars.store.change(id, lengthen).unwrap();
    let stored = calendars.store.calendar(id).unwrap();
    let open = json_of(calendars.open(NOBODY, id).unwrap());

    let entry = &open["entry"];
    assert_eq!(
        (&entry["id"], &entry["stage"]),
        (&json!(id), &json!("finished"))
    );
    assert_eq!(
        (&entry["first"], &entry["unread"]),
        (&json!([2028, 1]), &json!(null))
    );
    assert_eq!(entry["cover"], open["made"]["pages"][0]["key"]);
    assert_eq!(open["asked"]["period"], json!("all"));
    assert_eq!(open["asked"]["order"]["first"], json!([2028, 1]));
    let remarks = open["remarks"].as_array().unwrap();
    assert!(remarks.len() == 1 && remarks[0].as_str().unwrap().contains("hat niemand geprüft"));
    let made = &open["made"];
    assert_eq!(
        (&made["below"], &made["title_cut_off"]),
        (&json!("Unser Jahr"), &json!(true))
    );
    assert_eq!(made["below_cut_off"], json!(false));
    // Beside the photo, one below the other.
    let (title, below) = (&made["title_at"], &made["below_at"]);
    let number = |place: &serde_json::Value, side: &str| place[side].as_f64().unwrap();
    let photo = number(&made["pages"][0]["fields"][0], "w");
    assert!(number(title, "x") > photo && number(title, "w") > 50.0);
    assert!(number(title, "y") + number(title, "h") <= number(below, "y"));
    assert_eq!(made["size"], json!({ "width": 297.0, "height": 210.0 }));
    assert_eq!(
        made["holidays"],
        json!({ "land": "bayern", "regional": [] })
    );
    assert_eq!(made["own"], json!(list));
    assert_eq!(
        (&made["days_changed"], &made["days_unread"]),
        (&json!(false), &json!(null))
    );

    let pages = made["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 13);
    let cover = &pages[0];
    assert_eq!(
        (&cover["name"], &cover["month"]),
        (&json!("Deckblatt"), &json!(null))
    );
    assert_eq!(cover["entries"], json!([]));
    assert_eq!(cover["fields"][0]["photo"], json!(stored.cover.photo));
    let january = &pages[1];
    assert_eq!(
        (&january["name"], &january["month"]),
        (&json!("Januar 2028"), &json!([2028, 1]))
    );
    let entries = january["entries"].as_array().unwrap();
    assert!(entries.contains(&json!({ "day": 1, "text": "Neujahr", "own": null })));
    assert!(entries.contains(&json!({ "day": 6, "text": "Geburtstag Emma", "own": list[0].id })));
    assert_eq!(january["fields"][0]["from"], json!(null));
    let missing = json!({
        "day": 3, "text": "Geburtstag 奶奶", "own": list[1].id, "why": "no_letters",
    });
    assert_eq!(pages[2]["no_room"], json!([missing]));
    let full = &pages[3];
    let left_out = full["no_room"].as_array().unwrap();
    assert!(!left_out.is_empty() && left_out.len() < 30);
    assert!(left_out.iter().all(|entry| entry["why"] == "no_room"));
    assert!(full["entries"].as_array().unwrap().len() >= 30);
    // Borrowed from a month near it.
    let from = &pages[4]["fields"][0]["from"];
    let near = [2, 3, 5, 6].map(|month| json!([2025, month]));
    assert!(near.contains(from), "{from}");
    let field = &pages[4]["fields"][0];
    assert_eq!(field["photo"], json!(stored.sheets[3].photos[0]));
    assert!(field["w"].as_f64().unwrap() > 100.0 && field["h"].as_f64().unwrap() > 100.0);
    // The drawn photos are small.
    assert!(pages[4]["coarse"][0].as_u64().unwrap() < 150);

    let text = open.to_string();
    assert!(!text.contains("IMG-") && !text.contains(year.s.place.dir.to_str().unwrap()));
}

#[test]
fn nobody_else_gets_at_a_calendar() {
    let place = Place::new();
    let id = add_calendar(&place, OF_ALEX);
    let calendars = &place.calendars;
    let pdf = Path::new("/nowhere/x.pdf");
    for (scope, expected) in [(KIM, "not_found"), (NOBODY, "not_found")] {
        assert_eq!(code(calendars.open(scope, id)), expected);
        assert_eq!(code(calendars.calendar(scope, id)), expected);
        assert_eq!(code(calendars.begin_again(scope, id, &MUCH)), expected);
        assert_eq!(code(calendars.save_pdf(&|| scope, id, true, pdf)), expected);
        assert_eq!(code(calendars.take_days(scope, id)), expected);
        let days = calendars.set_days(scope, id, Holidays::default(), Default::default());
        assert_eq!(code(days), expected);
        assert_eq!(code(calendars.delete(scope, id)), expected);
        assert!(calendars.overview(scope).calendars.is_empty());
    }
    let locked = Scope::Nobody;
    assert_eq!(code(calendars.open(locked, id)), "not_signed_in");
    assert_eq!(code(calendars.delete(locked, id)), "not_signed_in");
    assert_eq!(
        code(calendars.set_preset(locked, &Preset::default())),
        "not_signed_in"
    );
    assert_eq!(code(calendars.cancel(locked)), "not_signed_in");
    assert_eq!(calendars.overview(OF_ALEX).calendars.len(), 1);
    // One that is not made yet has no pages and no days.
    assert!(calendars.open(OF_ALEX, id).unwrap().made.is_none());
    assert_eq!(
        code(calendars.save_pdf(&|| OF_ALEX, id, true, pdf)),
        "not_found"
    );
}

#[test]
fn a_damaged_calendar_has_its_own_codes_and_can_be_deleted() {
    let place = Place::new();
    let calendars = &place.calendars;
    let id = add_calendar(&place, NOBODY);
    let folder = calendars.store.folder(id);
    let state = fs::read(folder.join("state.json")).unwrap();
    for (content, expected) in [("{", "damaged"), (r#"{"version": 999}"#, "newer")] {
        for file in ["state.json", "calendar.json"] {
            fs::write(folder.join("state.json"), &state).unwrap();
            let _ = fs::remove_file(folder.join("calendar.json"));
            fs::write(folder.join(file), content).unwrap();
            let entry = &calendars.overview(NOBODY).calendars[0];
            assert_eq!(entry.unread, Some(expected), "{file}");
            let error = calendars.open(NOBODY, id).unwrap_err();
            assert_eq!(error.code, format!("calendar_{expected}"));
        }
    }
    calendars.delete(NOBODY, id).unwrap();
    assert!(!folder.exists());
}

#[test]
fn a_calendar_takes_changed_birthdays_only_when_asked() {
    needs_ffmpeg!();
    let year = Year::new();
    let calendars = year.calendars();
    let (emma, oma) = (birthday("Emma", (8, 21)), birthday("Oma", (3, 9)));
    year.set_days(&[emma.clone(), oma.clone()]);
    let id = year.made();
    let made = || calendars.open(NOBODY, id).unwrap().made.unwrap();
    assert!(!made().days_changed);
    assert_eq!(made().pages[8].entries[0].text, "Geburtstag Emma");
    let key = made().pages[8].key.clone();

    // Hidden in this one only. What is no day of it is not kept.
    let holidays = Holidays {
        land: Some(Land::Bayern),
        regional: [Regional::Friedensfest].into(),
    };
    let hidden = [emma.id, Uuid::now_v7()].into();
    let open = calendars
        .set_days(NOBODY, id, holidays.clone(), hidden)
        .unwrap();
    let now = open.made.unwrap();
    assert_eq!((&now.holidays, &now.hidden), (&holidays, &[emma.id].into()));
    let texts: Vec<&str> = now.pages[8].entries.iter().map(|e| &*e.text).collect();
    assert!(
        !texts.contains(&"Geburtstag Emma") && texts.contains(&"Friedensfest"),
        "{texts:?}"
    );
    assert_ne!(now.pages[8].key, key);
    assert!(!now.days_changed);

    // The list changes; the calendar only says so.
    let opa = birthday("Opa", (5, 1));
    year.set_days(&[birthday("Emma", (8, 21)), opa.clone()]);
    let now = made();
    assert!(now.days_changed && now.own.contains(&oma) && !now.own.contains(&opa));
    let now = calendars.take_days(NOBODY, id).unwrap().made.unwrap();
    assert!(!now.days_changed && !now.own.contains(&oma) && now.own.contains(&opa));
    // Emma was entered anew and is hidden still.
    assert_eq!(now.hidden, [now.own[0].id].into());
    assert_ne!(now.own[0].id, emma.id);
    let preset = calendars.store.preset(None).unwrap();
    assert_eq!(preset.own.len(), 2, "the list stays as it is");

    // Unreadable, it is told, and the calendar keeps its days.
    spoil_birthdays(&year.s.place);
    let unread = made();
    assert_eq!(
        (unread.days_unread, unread.days_changed),
        (Some("days_damaged"), false)
    );
    assert_eq!(code(calendars.take_days(NOBODY, id)), "days_damaged");
    assert_eq!(made().own, now.own);
}

#[test]
fn a_stored_list_comes_back_with_its_ids() {
    let place = Place::new();
    let new = OwnDay {
        id: Uuid::nil(),
        ..birthday(" Emma ", (8, 21))
    };
    let preset = |own: Vec<OwnDay>| Preset {
        own,
        ..Preset::default()
    };
    let stored = place
        .calendars
        .set_preset(NOBODY, &preset(vec![new.clone()]));
    let stored = json_of(stored.unwrap());
    let day = &stored["own"][0];
    assert_eq!(
        (&day["text"], &stored["left_unread"]),
        (&json!("Emma"), &json!(false))
    );
    assert_ne!(day["id"], json!(Uuid::nil()));
    assert_eq!(json_of(place.calendars.preset(NOBODY).unwrap()), stored);
    let wrong = OwnDay { day: 32, ..new };
    let refused = place.calendars.set_preset(NOBODY, &preset(vec![wrong]));
    assert_eq!(code(refused), "day_date");
    assert_eq!(json_of(place.calendars.preset(NOBODY).unwrap()), stored);
}

#[test]
fn a_pdf_has_all_pages_and_goes_not_among_the_data() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let out = tempfile::tempdir().unwrap();
    let save = |print, to: &Path| year.calendars().save_pdf(&|| NOBODY, id, print, to);
    for print in [false, true] {
        let file = out.path().join(format!("Kalender {print}.pdf"));
        let saved = save(print, &file).unwrap();
        assert_eq!(saved.pages, 13);
        assert!(
            saved
                .coarse
                .iter()
                .any(|(page, dpi)| page == "Januar 2028" && *dpi < 150)
        );
        assert!(fs::read(&file).unwrap().starts_with(b"%PDF"));
    }
    // Another account was opened while the pages were set.
    let looks = std::cell::Cell::new(0);
    let scope = || {
        looks.set(looks.get() + 1);
        if looks.get() == 1 { NOBODY } else { KIM }
    };
    let late = year
        .calendars()
        .save_pdf(&scope, id, false, &out.path().join("late.pdf"));
    assert_eq!(code(late), "not_found");
    let data = &year.s.place.dir;
    assert_eq!(code(save(true, &data.join("x.pdf"))), "in_data_folder");
    // Without its photos none is written, and nothing says which is missing.
    let photos = year.calendars().store.folder(id).join("photos");
    fs::rename(&photos, photos.with_extension("away")).unwrap();
    let failed = save(true, &out.path().join("other.pdf")).unwrap_err();
    assert_eq!(
        (failed.code, &*failed.message),
        ("calendar_pages", "the pages cannot be made")
    );
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 2);
}

#[test]
fn a_check_counts_what_there_is() {
    let year = Year::of(Setup::new(), [1, 5, 9]);
    let s = &year.s;
    let names = [
        "IMG-20240501-1.jpg",
        "IMG-20240502-1.jpg",
        "IMG-20240503-1.jpg",
    ];
    let (_, path) = s.folder("b", &names);
    let (gone, away) = s.folder("c", &["IMG-20240901-1.jpg"]);
    fs::rename(&away, away.with_extension("aside")).unwrap();
    s.faces(
        year.photo(1),
        &[crate::library::find::tests::people::face_of(1, 1.0)],
    );
    s.label(s.id(&path.join(names[0])), &["Berg"]);
    let asked = asked();
    let photos = &s.place.photos;
    let offers = photos.offers(&s.place.app, &asked.sources, &asked.period, &west(), 0);
    let models = no_models();
    let told = json_of(check(9, offers.unwrap(), models.clone()));
    let thin = [
        (9, 2),
        (10, 0),
        (11, 0),
        (12, 0),
        (1, 2),
        (2, 0),
        (3, 0),
        (4, 0),
        (6, 0),
    ];
    let thin: Vec<(u8, usize)> = thin.into_iter().chain([(7, 0), (8, 0)]).collect();
    let expected = json!({
        "photos": 9, "with_people": 1, "thin": thin, "unlabelled": 8, "away": [gone],
        "models": models,
    });
    assert_eq!(told, expected);
}

#[test]
fn the_models_are_not_asked_for_at_every_change() {
    let place = Place::new();
    let server = ollama(vec![("m", ollama_model::server::sees())], helpful);
    let there = settings(server.address());
    let models = &place.calendars.models;
    let first = models.now(&there);
    assert_eq!(first.used.judge.as_deref(), Some("m"));
    drop(server);
    assert_eq!(models.now(&there), first);
    // But at once if the user chose others.
    let other = ModelSettings {
        judge: Some("other".to_owned()),
        ..there
    };
    assert_eq!(models.now(&other).problem, Some("ollama_silent"));
}

#[test]
fn nothing_private_is_told_by_debug_or_errors() {
    needs_ffmpeg!();
    let year = Year::new();
    let calendars = year.calendars();
    year.set_days(&[birthday("Emma", (8, 21))]);
    let mut asked = asked();
    asked.order.title = "Familie Beispiel".to_owned();
    let id = year.made_of(asked.clone());
    let open = calendars.open(NOBODY, id).unwrap();
    let mut told = vec![
        format!("{open:?}"),
        format!("{:?}", calendars.overview(NOBODY)),
        format!("{:?}", calendars.preset(NOBODY).unwrap()),
        format!("{:?}", calendars.progress("photos", 1, 2)),
        format!("{:?}", calendars.begin(NOBODY, asked, &MUCH).unwrap()),
    ];
    calendars.end();
    let error = |error: CommandError| format!("{error:?}");
    let file = calendars.store.folder(id).join("calendar.json");
    fs::write(&file, b"{\"title\": \"Familie Beispiel\"").unwrap();
    told.push(error(calendars.open(NOBODY, id).unwrap_err()));
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    told.push(error(calendars.open(NOBODY, id).unwrap_err()));
    spoil_birthdays(&year.s.place);
    told.push(error(calendars.preset(NOBODY).unwrap_err()));
    let dir = year.s.place.dir.to_str().unwrap();
    for told in told {
        for private in ["Familie", "Unser Jahr", "Emma", "IMG", dir] {
            assert!(!told.contains(private), "{private}: {told}");
        }
    }
}
