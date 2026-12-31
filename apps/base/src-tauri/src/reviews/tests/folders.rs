//! What the form offers, and the photo folders that count as outdoors.

use super::*;

fn form(year: &Year) -> serde_json::Value {
    json_of(ReviewForm::of(&year.sources()).unwrap())
}

fn ticked(form: &serde_json::Value) -> usize {
    let folders = form["folders"].as_array().unwrap().iter();
    folders
        .filter(|folder| folder["always_outdoor"] == json!(true))
        .count()
}

#[test]
fn the_form_knows_years_persons_and_folders() {
    let year = Year::new();
    let library = year.s.place.photos.library().unwrap();
    let ids = ["Oma", "emma"].map(|name| library.person_named(None, name).unwrap());
    let form = form(&year);
    // A tour of the place is of 2027.
    assert_eq!(form["years"], json!([2027, 2025]));
    assert_eq!(
        form["persons"],
        json!([
            { "id": ids[1], "name": "emma" },
            { "id": ids[0], "name": "Oma" },
        ])
    );
    let folders = form["folders"].as_array().unwrap();
    let of = |id| folders.iter().find(|f| f["id"] == json!(id)).unwrap();
    assert_eq!(
        *of(year.outdoor),
        json!({
            "id": year.outdoor,
            "path": year.path,
            "photos": 6,
            "away": false,
            "always_outdoor": true,
        })
    );
    assert_eq!((folders.len(), ticked(&form)), (2, 1));
}

#[test]
fn a_tick_makes_the_list_out_of_date() {
    let year = Year::new();
    let id = year.composed();
    let set = |folder, on| year.sources().set_outdoor(folder, on);
    assert_eq!(code(set(Uuid::from_u128(5), true)), "not_found");
    set(year.outdoor, true).unwrap();
    assert!(!year.list(id).outdated);
    set(year.outdoor, false).unwrap();
    assert!(year.list(id).outdated);
    let renewed = year.reviews().renew(&year.sources(), id).unwrap();
    let list = renewed.list.unwrap();
    // Nobody knows that these were days outdoors.
    assert_eq!((list.chapters.len(), list.loose.len()), (2, 0));
    assert_eq!(ticked(&form(&year)), 0);
}

#[test]
fn a_folder_that_is_not_connected_is_told_and_its_photos_are_missing() {
    let year = Year::new();
    let id = year.composed();
    let away = year.path.with_file_name("away");
    fs::rename(&year.path, &away).unwrap();
    crate::library::tests::read_all(&year.s.place, &year.s.accounts);
    let list = year.list(id);
    assert!(list.outdated);
    assert_eq!(list.chapters[0].photos, 0);
    let told = "1 Fotoordner ist nicht angeschlossen, seine Fotos fehlen im Rückblick";
    assert_eq!(list.hints, [told]);
    fs::rename(&away, &year.path).unwrap();
}
