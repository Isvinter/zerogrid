//! Photos that have another id by now.

use super::*;

/// The photo of a page that shows it now, and nothing stands twice.
fn stands_once(open: &Value, page: usize, photo: Uuid) {
    let all: Vec<Value> = (0..13).flat_map(|page| on(open, page)).collect();
    let times = all.iter().filter(|on| **on == json!(photo)).count();
    assert_eq!(times, 1);
    assert!(on(open, page).contains(&json!(photo)));
}

#[test]
fn a_photo_that_came_into_a_tour_meanwhile_is_the_same() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let of_folder: Uuid = on(&year.opened(id), 1)[0]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let is_it = |day: &&&str| year.s.id(&year.folder.join(day)) == of_folder;
    let names = ["IMG-20250115-1.jpg", "IMG-20250120-1.jpg"];
    let name = names.iter().find(is_it).unwrap();
    // The same file, which nobody has read there yet.
    let of_tour = year.s.of_tour(name, Some("2025-01-15T12:00:00Z"));
    let onto_cover = json!({ "cover_photo": of_tour });
    stands_once(&year.edit(id, onto_cover.clone()), 0, of_folder);
    year.undo(id);
    // Also if the copy was made in another way.
    year.tell_copies_apart(id, None);
    stands_once(&year.edit(id, onto_cover), 0, of_folder);

    // Once it is read, it is offered once.
    year.s.hand_over();
    for sheet in [Some(0), None] {
        let all = year.candidates(id, sheet);
        assert!(!ids(&all["month"]).contains(&of_tour.to_string()));
        assert!(!ids(&all["month"]).contains(&of_folder.to_string()));
        assert!(ids(&all["kept"]).contains(&of_folder.to_string()));
    }
}

#[test]
fn a_photo_whose_tour_is_gone_is_the_same() {
    needs_ffmpeg!();
    let year = Year::new();
    let name = "IMG-20250315-1.jpg";
    let of_folder = year.photo(3);
    // It counts as one of the tour as soon as it is read.
    let of_tour = year.s.of_tour(name, Some("2025-03-15T12:00:00Z"));
    year.s.hand_over();
    let id = year.made();
    let calendar = year.calendars().store.calendar(id).unwrap();
    assert!(calendar.photos.contains_key(&of_tour));
    assert!(!calendar.photos.contains_key(&of_folder));
    year.s.place.app.delete_media(of_tour).unwrap();

    let onto = |sheet| put(sheet, 0, of_folder);
    let march = year.candidates(id, Some(2));
    assert!(ids(&march["kept"]).contains(&of_tour.to_string()));
    assert!(!ids(&march["month"]).contains(&of_folder.to_string()));
    stands_once(&year.edit(id, onto(4)), 5, of_tour);
    // The library forgets it; its copy is still the same.
    year.s.hand_over();
    year.tell_copies_apart(id, Some(of_tour));
    stands_once(&year.edit(id, onto(6)), 7, of_tour);
}
