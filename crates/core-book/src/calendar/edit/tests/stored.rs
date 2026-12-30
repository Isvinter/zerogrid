//! What the page sends, and calendars of before.

use super::*;

#[test]
fn an_edit_is_told_by_its_name() {
    let id = Uuid::from_u128(1);
    let page = Page::Month(3);
    for (edit, told) in [
        (
            CalendarEdit::Title("2028".to_owned()),
            json!({ "title": "2028" }),
        ),
        (
            on_cover(id),
            json!({ "cover_photo": { "with": id, "seen": null } }),
        ),
        (
            CalendarEdit::LeaveOut {
                sheet: 1,
                field: 0,
                seen: Some(id),
            },
            json!({ "leave_out": { "sheet": 1, "field": 0, "seen": id } }),
        ),
        (
            put(1, 0, id),
            json!({ "photo": { "sheet": 1, "field": 0, "with": id, "seen": null } }),
        ),
        (
            CalendarEdit::Crop {
                photo: id,
                crop: None,
            },
            json!({ "crop": { "photo": id, "crop": null } }),
        ),
        (
            CalendarEdit::NextColour { page: Page::Cover },
            json!({ "next_colour": { "page": "cover" } }),
        ),
        (
            CalendarEdit::AsProposed { page },
            json!({ "as_proposed": { "page": { "month": 3 } } }),
        ),
    ] {
        assert_eq!(serde_json::to_value(&edit).unwrap(), told);
        assert!(serde_json::from_value::<CalendarEdit>(told).unwrap() == edit);
    }
    let private = CalendarEdit::Title("Familie".to_owned());
    assert_eq!(format!("{private:?}"), "Title");
}

#[test]
fn an_older_calendar_has_no_chosen_colours_and_cuts() {
    let calendar = sample();
    let mut stored = serde_json::to_value(&calendar).unwrap();
    stored["cover"].as_object_mut().unwrap().remove("picked");
    for sheet in stored["sheets"].as_array_mut().unwrap() {
        let sheet = sheet.as_object_mut().unwrap();
        sheet.remove("picked").unwrap();
        sheet.remove("cut_picked").unwrap();
    }
    assert!(serde_json::from_value::<Calendar>(stored).unwrap() == calendar);
}
