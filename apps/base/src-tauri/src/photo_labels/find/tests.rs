use serde_json::json;

use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{GPX, PASSWORD, Place, json_of};
use crate::library::find::tests::Setup;
use crate::media::tests::fixture;

mod speed;

fn photos(place: &Place) -> Vec<Uuid> {
    let photos = place.app.photos_by_label(PhotoRange::All).unwrap();
    photos.unlabelled
}

fn found(place: &Place, text: &str, within: &Within) -> Found {
    find(&place.app, &place.photos, text, None, within).unwrap()
}

/// Gives a photo a label with these words.
fn set(app: &App, photo: Uuid, words: &[&str], people: u32) {
    let label = core_storage::PhotoLabel {
        kind: "landscape".into(),
        people,
        words: words.iter().map(|word| word.to_string()).collect(),
        sentence: "Ein Bild.".into(),
        model: "gespielt:1b".into(),
        version: 1,
        made_at_ms: 1,
    };
    assert!(app.set_photo_label(photo, &label).unwrap());
}

#[test]
fn photos_are_found_by_words_and_kind_newest_tour_first() {
    let place = Place::new();
    let app = &place.app;
    // Imported later, but from the year before.
    let gpx = GPX.replace("2027-", "2026-");
    let old = app.import_gpx(&gpx, None).unwrap()[0].id;
    app.add_photo_file(old, &fixture("a.jpg"), 0).unwrap();
    let new = photos(&place);
    let of_tour = |tour| {
        let detail = app.track_detail(tour).unwrap();
        detail.media.iter().map(|m| m.record.id).collect::<Vec<_>>()
    };
    let (a, b) = (of_tour(place.tour)[0], of_tour(place.tour)[1]);
    let c = of_tour(old)[0];
    assert_eq!(new.len(), 3);
    set(app, a, &["Eisberg"], 0);
    set(app, c, &["Bergbahn"], 2);

    let ids = |found: &Found| found.found.iter().map(|f| f.media).collect::<Vec<_>>();
    let all = found(&place, "berg", &Within::All);
    assert_eq!((ids(&all), all.unlabelled), (vec![a, c], 1));
    let json = json_of(&all.found[0]);
    assert_eq!(json["tour"], json!(place.tour));
    assert_eq!(json["tour_name"], "Rund um den See");
    assert!(json["time_ms"].is_i64());

    let tours = found(&place, "", &Within::Tours(vec![old]));
    assert_eq!((ids(&tours), tours.unlabelled), (vec![c], 0));
    let photos = found(
        &place,
        "BERG",
        &Within::Photos(vec![b, c, Uuid::from_u128(9)]),
    );
    assert_eq!((ids(&photos), photos.unlabelled), (vec![c], 1));
    assert!(found(&place, "wald", &Within::All).found.is_empty());
    let people = find(app, &place.photos, "", Some("people"), &Within::All).unwrap();
    assert_eq!(ids(&people), [c]);
    let odd = find(app, &place.photos, "geheim", Some("Berge"), &Within::All)
        .err()
        .unwrap();
    assert_eq!(odd.code, "invalid");
    assert!(!odd.message.contains("geheim") && !odd.message.contains("Berge"));
}

#[test]
fn photos_of_another_account_are_never_found() {
    let (place, _) = Place::signed_in("labels-foreign");
    let both = photos(&place);
    set(&place.app, both[0], &["Berg"], 0);
    let ranges = || {
        [
            Within::All,
            Within::Tours(vec![place.tour]),
            Within::Photos(both.clone()),
        ]
    };
    for within in ranges() {
        let found = found(&place, "berg", &within);
        assert_eq!((found.found.len(), found.unlabelled), (1, 1));
    }
    let mut storage = core_storage::Storage::open(&place.dir.join("outdoor.sqlite")).unwrap();
    let mut account = storage.account(ALEX).unwrap().unwrap();
    account.user_id = Uuid::from_u128(0xb2);
    account.login = "kim".into();
    storage.save_account(&account).unwrap();
    core_app::testing::open_account(&place.app, account.user_id).unwrap();
    for within in ranges() {
        let found = found(&place, "berg", &within);
        assert_eq!((found.found.len(), found.unlabelled), (0, 0));
    }
    assert!(place.app.photo_label(both[0]).is_err());
    std::fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn the_page_says_where_to_look() {
    let read = |json| serde_json::from_value::<Within>(json);
    let id = Uuid::from_u128(5);
    assert!(matches!(read(json!("all")), Ok(Within::All)));
    assert!(matches!(read(json!({"tours": [id]})), Ok(Within::Tours(ids)) if ids == [id]));
    assert!(matches!(read(json!({"photos": [id]})), Ok(Within::Photos(ids)) if ids == [id]));
}

/// The photos that are found, in their order, and how many have no label.
fn hits(s: &Setup, text: &str, within: &Within) -> (Vec<Uuid>, usize) {
    let found = found(&s.place, text, within);
    let ids = found.found.iter().map(|hit| hit.media).collect();
    (ids, found.unlabelled)
}

#[test]
fn photos_are_found_by_who_is_on_them_in_the_order_of_the_tour() {
    let s = Setup::new();
    let at = |minute: u32| {
        s.of_tour(
            &minute.to_string(),
            Some(&format!("2027-01-15T08:{minute}:00Z")),
        )
    };
    let [first, second, third, fourth] = [11, 12, 13, 14].map(at);
    set(&s.place.app, second, &["Schnee"], 0);
    set(&s.place.app, fourth, &["Berg"], 0);
    // Before anybody is known a name finds nothing.
    assert_eq!(hits(&s, "emma", &Within::All), (vec![], 2));
    for photo in [first, second, third] {
        s.is_on(photo, 1, "Emma");
    }
    s.is_on(fourth, 2, "Oma");
    assert_eq!(
        hits(&s, "emm", &Within::All),
        (vec![first, second, third], 2)
    );
    assert_eq!(hits(&s, "schnee emma", &Within::All), (vec![second], 2));
    assert_eq!(hits(&s, "oma", &Within::All), (vec![fourth], 2));
    assert!(hits(&s, "mma", &Within::All).0.is_empty());
    let tour = Within::Tours(vec![s.place.tour]);
    assert_eq!(hits(&s, "emma", &tour).0, [first, second, third]);
    assert!(hits(&s, "emma", &Within::Tours(vec![])).0.is_empty());
    let some = Within::Photos(vec![fourth, third, second]);
    assert_eq!(hits(&s, "emma", &some), (vec![second, third], 1));
    // A kind is only said by a label; without words all are found that have one.
    let landscape = find(
        &s.place.app,
        &s.place.photos,
        "emma",
        Some("landscape"),
        &Within::All,
    );
    let landscape = landscape.unwrap().found;
    assert_eq!(
        landscape.iter().map(|hit| hit.media).collect::<Vec<_>>(),
        [second]
    );
    assert_eq!(hits(&s, "", &Within::All), (vec![second, fourth], 2));
    let found = found(&s.place, "emma", &Within::All).found;
    assert_eq!(found[0].time_ms, Some(1_800_000_660_000));
    assert_eq!(found[0].tour_name.as_deref(), Some("Rund um den See"));
}

#[test]
fn a_photo_says_what_it_shows_and_who_is_on_it() {
    let s = Setup::new();
    let [photo, other] = ["a", "b"].map(|content| s.of_tour(content, None));
    let says = |photo| says(&s.place.app, &s.place.photos, photo).map(|says| json_of(&says));
    assert_eq!(says(photo).unwrap(), json!({ "label": null, "people": [] }));
    s.is_on(photo, 1, "Emma");
    assert_eq!(
        says(photo).unwrap(),
        json!({ "label": null, "people": ["Emma"] })
    );
    set(&s.place.app, photo, &["Schnee"], 1);
    let whole = says(photo).unwrap();
    assert_eq!(
        (&whole["label"]["words"], &whole["people"]),
        (&json!(["Schnee"]), &json!(["Emma"]))
    );
    assert_eq!(says(other).unwrap()["people"], json!([]));
    assert_eq!(says(Uuid::from_u128(9)).unwrap_err().code, "not_found");
}

#[test]
fn an_account_that_goes_meanwhile_takes_its_people_along() {
    let (place, accounts) = Place::signed_in("labels-people");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let photo = s.of_tour("a", None);
    s.is_on(photo, 1, "Emma");
    let (app, photos) = (&s.place.app, &s.place.photos);
    let lock = || s.switch(|app| app.lock());
    let late = find_while(app, photos, "emma", None, &Within::All, lock);
    assert_eq!(late.err().unwrap().code, "busy");
    s.switch(|app| app.unlock(ALEX, PASSWORD));
    assert_eq!(
        says_while(app, photos, photo, lock).err().unwrap().code,
        "not_found"
    );
    // Whoever is not signed in finds nothing, as ever.
    assert!(hits(&s, "emma", &Within::All).0.is_empty());
    std::fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn only_words_have_the_contents_of_photos_read() {
    let s = Setup::new();
    let photo = s.of_tour("a", None);
    set(&s.place.app, photo, &["Schnee"], 0);
    s.is_on(photo, 1, "Emma");
    let db = rusqlite::Connection::open(s.place.dir.join("photos.sqlite")).unwrap();
    db.execute_batch("ALTER TABLE tour_prints RENAME TO away")
        .unwrap();
    let (app, photos) = (&s.place.app, &s.place.photos);
    let ask = |text, shows| find(app, photos, text, shows, &Within::All);
    assert!(ask("schnee", None).is_err());
    for text in ["", " … "] {
        assert_eq!(ask(text, Some("landscape")).unwrap().found.len(), 1);
        assert_eq!(ask(text, None).unwrap().found.len(), 1);
    }
}
