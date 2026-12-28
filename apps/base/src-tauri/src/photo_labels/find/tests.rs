use serde_json::json;

use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{GPX, Place, json_of};
use crate::media::tests::fixture;

fn photos(place: &Place) -> Vec<Uuid> {
    let photos = place.app.photos_by_label(PhotoRange::All).unwrap();
    photos.unlabelled
}

fn found(place: &Place, text: &str, within: &Within) -> Found {
    find(&place.app, text, None, within).unwrap()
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
    let people = find(app, "", Some("people"), &Within::All).unwrap();
    assert_eq!(ids(&people), [c]);
    let odd = find(app, "geheim", Some("Berge"), &Within::All)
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
