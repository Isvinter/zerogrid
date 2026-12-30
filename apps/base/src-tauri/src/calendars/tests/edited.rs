//! Changing, taking back and copying as the page asks for it.

mod candidates;
mod same;

use std::collections::BTreeSet;

use core_book::calendar::{Asked, CalendarEdit, Holidays, Period, Sources};
use serde_json::Value;

use super::super::forms::OpenCalendar;
use super::year::{MUCH, Year, asked, birthday};
use super::*;
use crate::library::Photos;
use crate::library::find::tests::west;

/// Of the year 2025 from January to June.
fn half() -> Asked {
    Asked {
        period: Period::Months(120),
        ..asked()
    }
}

impl Year {
    /// As a page does that shows the calendar as it is, unless `seen` says else.
    fn try_edit(&self, scope: Scope, id: Uuid, mut edit: Value) -> CommandResult<Value> {
        if let Ok(open) = self.calendars().open(self.scope(), id) {
            see(&json_of(open), &mut edit);
        }
        let edit: CalendarEdit = serde_json::from_value(edit).unwrap();
        let place = &self.s.place;
        let find = |photo| {
            let owner = owner_of(scope)?;
            place.photos.found(&place.app, owner, photo, &west())
        };
        let edit = super::super::edit::checked(edit)?;
        let new = place.calendars.new_photo(scope, id, &edit, find)?;
        place.calendars.edit(scope, id, edit, new).map(json_of)
    }

    fn edit(&self, id: Uuid, edit: Value) -> Value {
        self.try_edit(self.scope(), id, edit).unwrap()
    }

    /// The pictures of these tests all look the same, and so do their copies. Afterwards
    /// none of the calendar is like a new one, `but` this.
    fn tell_copies_apart(&self, id: Uuid, but: Option<Uuid>) {
        let store = &self.calendars().store;
        for photo in store.calendar(id).unwrap().photos.keys() {
            if Some(*photo) != but {
                let copy = store.folder(id).join(format!("photos/{photo}.jpg"));
                let bytes = fs::read(&copy).unwrap();
                fs::write(&copy, [&*bytes, b"x"].concat()).unwrap();
            }
        }
    }

    fn undo(&self, id: Uuid) -> Value {
        json_of(self.calendars().undo(self.scope(), id).unwrap())
    }

    fn opened(&self, id: Uuid) -> Value {
        json_of(self.calendars().open(self.scope(), id).unwrap())
    }

    fn candidates(&self, id: Uuid, sheet: Option<usize>) -> Value {
        let place = &self.s.place;
        let scope = || self.scope();
        let (app, photos) = (&place.app, &place.photos);
        let calendars = self.calendars();
        json_of(
            calendars
                .candidates((app, photos, &west()), &scope, id, sheet)
                .unwrap(),
        )
    }
}

/// The photos of a page, 0 being the cover.
fn on(open: &Value, page: usize) -> Vec<Value> {
    let fields = open["made"]["pages"][page]["fields"].as_array().unwrap();
    fields.iter().map(|field| field["photo"].clone()).collect()
}

/// Tells for a field what is there.
fn see(open: &Value, edit: &mut Value) {
    if let Some(photo) = edit.get("cover_photo").filter(|photo| photo.is_string()) {
        *edit = json!({ "cover_photo": { "with": photo } });
    }
    for (kind, edit) in edit.as_object_mut().unwrap() {
        let page = match &**kind {
            "cover_photo" => Some(0),
            "photo" | "leave_out" => edit["sheet"].as_u64().map(|sheet| sheet as usize + 1),
            _ => None,
        };
        let field = edit.get("field").and_then(Value::as_u64).unwrap_or(0) as usize;
        if let Some(page) = page.filter(|_| edit.get("seen").is_none()) {
            let fields = &open["made"]["pages"][page]["fields"];
            edit["seen"] = fields[field]["photo"].clone();
        }
    }
}

fn title(text: &str) -> Value {
    json!({ "title": text })
}

fn put(sheet: usize, field: usize, with: Uuid) -> Value {
    json!({ "photo": { "sheet": sheet, "field": field, "with": with } })
}

fn ids(candidates: &Value) -> BTreeSet<String> {
    let all = candidates.as_array().unwrap().iter();
    all.map(|one| one["photo"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_change_gives_back_the_calendar_and_can_be_taken_back() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let first = year.opened(id);
    assert_eq!(first["undo"], false);
    for page in first["made"]["pages"].as_array().unwrap() {
        assert_eq!(page["as_proposed"], true);
    }
    let open = year.edit(id, title("  Für Oma "));
    assert_eq!(open["made"]["title"], "Für Oma");
    assert_eq!((&open["undo"], &open), (&json!(true), &year.opened(id)));

    // The photo of February in January.
    let february = on(&first, 2)[0].clone();
    let with = february.as_str().unwrap().parse().unwrap();
    let open = year.edit(id, put(0, 0, with));
    assert!(on(&open, 1).contains(&february));
    let pages = &open["made"]["pages"];
    assert_eq!(pages[1]["as_proposed"], false);
    assert_eq!(
        (&pages[0]["as_proposed"], &pages[5]["as_proposed"]),
        (&json!(true), &json!(true))
    );
    assert_ne!(pages[1]["key"], first["made"]["pages"][1]["key"]);
    assert_eq!(pages[5], first["made"]["pages"][5]);

    // Days go back the same way.
    year.set_days(&[birthday("Emma", (8, 21))]);
    let calendars = year.calendars();
    let took = calendars.take_days(year.scope(), id).unwrap();
    assert_eq!(json_of(took)["made"]["own"].as_array().unwrap().len(), 1);
    let own = |open: &Value| open["made"]["own"].as_array().unwrap().len();
    let back = year.undo(id);
    assert_eq!((own(&back), &back["undo"]), (0, &json!(true)));
    let back = year.undo(id);
    assert_eq!(back["made"]["pages"][1], first["made"]["pages"][1]);
    let back = year.undo(id);
    assert_eq!(
        (&back["undo"], &back["made"]["title"]),
        (&json!(false), &json!("2028"))
    );
    // Nothing is left to take back.
    assert_eq!(year.undo(id), back);
}

#[test]
fn the_page_knows_what_it_can_offer() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let open = year.edit(id, json!({ "count": { "sheet": 0, "count": 2 } }));
    let january = &open["made"]["pages"][1];
    assert_eq!(january["fields"].as_array().unwrap().len(), 2);
    assert_eq!(january["other_cut"], true);
    let out = |field| json!({ "leave_out": { "sheet": 0, "field": field } });
    year.edit(id, out(0));
    let open = year.edit(id, out(0));
    let january = &open["made"]["pages"][1];
    let empty = &january["fields"][0];
    assert_eq!(
        (&empty["photo"], &empty["shown"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&january["other_cut"], &january["other_colour"]),
        (&json!(false), &json!(false))
    );

    // What is needed to choose the part of a photo.
    let shown = &open["made"]["pages"][2]["fields"][0]["shown"];
    assert_eq!(shown["crop_edited"], false);
    assert!(shown["width"].as_u64().unwrap() > 0 && shown["crop"]["x"].is_number());
    let photo = &on(&open, 2)[0];
    let crop = json!({ "x": 0.25, "y": 0.75 });
    let open = year.edit(id, json!({ "crop": { "photo": photo, "crop": crop } }));
    let shown = &open["made"]["pages"][2]["fields"][0]["shown"];
    assert_eq!(
        (&shown["crop"], &shown["crop_edited"]),
        (&crop, &json!(true))
    );
}

#[test]
fn a_found_photo_is_read_in() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_of(half());
    // One of a tour and one of a folder, long ago and without a date.
    let tour = year.s.of_tour("tour", Some("1999-05-01T10:00:00Z"));
    let (_, folder) = year.s.folder("b", &["Oma.jpg"]);
    let undated = year.s.id(&folder.join("Oma.jpg"));
    year.tell_copies_apart(id, None);
    let open = year.edit(id, put(0, 0, tour));
    assert!(on(&open, 1).contains(&json!(tour)));
    let fields = open["made"]["pages"][1]["fields"].as_array().unwrap();
    let field = fields.iter().find(|field| field["photo"] == json!(tour));
    assert_eq!(field.unwrap()["from"], json!([1999, 5]));
    year.tell_copies_apart(id, None);
    let open = year.edit(id, json!({ "cover_photo": undated }));
    assert_eq!(on(&open, 0), [json!(undated)]);

    // The originals may go, and what is in the calendar can still be moved.
    fs::remove_file(folder.join("Oma.jpg")).unwrap();
    let open = year.edit(id, put(3, 0, undated));
    assert!(on(&open, 4).contains(&json!(undated)));
    // Taken back beyond its coming it is new again, and gone.
    for _ in 0..2 {
        year.undo(id);
    }
    let gone = year.try_edit(year.scope(), id, put(3, 0, undated));
    assert_eq!(code(gone), "calendar_photo_gone");
    let unknown = year.try_edit(year.scope(), id, put(3, 0, Uuid::now_v7()));
    assert_eq!(code(unknown), "calendar_photo_gone");
}

#[test]
fn a_photo_that_cannot_be_read_changes_nothing() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let before = year.opened(id);
    let broken = year.s.of_tour("broken", None);
    let file = year.s.place.app.photo_file(broken).unwrap();
    fs::write(file, b"Emma").unwrap();
    let error = year
        .try_edit(year.scope(), id, put(0, 0, broken))
        .unwrap_err();
    assert_eq!(error.code, "calendar_photo");
    assert!(!format!("{error:?}").contains("media"));
    assert_eq!(year.opened(id), before);
}

#[test]
fn what_cannot_be_done_has_a_code() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let before = year.opened(id);
    let photo = on(&before, 1)[0].clone();
    let refused = |edit| code(year.try_edit(year.scope(), id, edit));
    let long = "x".repeat(COVER_CHARS + 1);
    let error = year.try_edit(year.scope(), id, title(&long)).unwrap_err();
    assert_eq!(
        (error.code, error.most),
        ("calendar_too_long", Some(COVER_CHARS))
    );
    assert_eq!(refused(json!({ "below": long })), "calendar_too_long");
    let count = json!({ "count": { "sheet": 0, "count": 5 } });
    assert_eq!(refused(count), "calendar_not_here");
    // Another photo stands there by now.
    let mut old = put(0, 0, Uuid::now_v7());
    old["photo"]["seen"] = json!(Uuid::now_v7());
    old["photo"]["with"] = on(&before, 2)[0].clone();
    assert_eq!(refused(old), "calendar_changed");
    let old = json!({ "leave_out": { "sheet": 0, "field": 0, "seen": null } });
    assert_eq!(refused(old), "calendar_changed");
    let wide = json!({ "crop": { "photo": photo, "crop": { "x": 7.0, "y": 0.5 } } });
    assert_eq!(refused(wide), "calendar_crop");
    assert_eq!(year.opened(id), before);

    year.edit(id, json!({ "count": { "sheet": 0, "count": 1 } }));
    let next = json!({ "next_cut": { "sheet": 0 } });
    assert_eq!(refused(next), "calendar_no_other");
    let proposal = year.calendars().store.folder(id).join("proposal.json");
    fs::write(proposal, b"{").unwrap();
    let back = json!({ "as_proposed": { "page": { "month": 0 } } });
    assert_eq!(refused(back), "calendar_no_proposal");
    // Nobody knows, but all else goes on.
    let open = year.edit(id, title("neu"));
    assert_eq!(open["made"]["pages"][1]["as_proposed"], Value::Null);
}

#[test]
fn only_a_finished_calendar_of_the_account_is_changed() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, scope) = (year.made(), year.scope());
    let calendars = year.calendars();
    let copy = |scope, id| calendars.copy(scope, id, "neu", &MUCH);
    let all = |scope, id| {
        [
            code(year.try_edit(scope, id, title("neu"))),
            code(year.try_edit(scope, id, put(0, 0, Uuid::now_v7()))),
            code(calendars.undo(scope, id)),
            code(copy(scope, id)),
        ]
    };
    assert_eq!(all(KIM, id), ["not_found"; 4]);
    assert_eq!(all(Scope::Nobody, id), ["not_signed_in"; 4]);
    let started = calendars.begin(scope, asked(), &MUCH).unwrap();
    assert_eq!(all(scope, started.calendar), ["book_busy"; 4]);
    // Another one can be changed meanwhile.
    year.edit(id, title("neu"));
    calendars.end();
    assert_eq!(all(scope, started.calendar), ["not_found"; 4]);
    calendars.delete(scope, id).unwrap();
    assert_eq!(all(scope, id), ["not_found"; 4]);
}

#[test]
fn a_copy_is_opened_and_goes_its_own_way() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, scope) = (year.made(), year.scope());
    let calendars = year.calendars();
    let first = year.edit(id, json!({ "count": { "sheet": 0, "count": 2 } }));
    let nothing = |_: &Path| Ok(0);
    let copy: OpenCalendar = calendars.copy(scope, id, " Für Opa ", &nothing).unwrap();
    let copy = json_of(copy);
    assert_eq!(
        (&copy["made"]["title"], &copy["undo"]),
        (&json!("Für Opa"), &json!(false))
    );
    assert_eq!(copy["entry"]["stage"], "finished");
    assert_eq!(
        (on(&copy, 1), &copy["asked"]),
        (on(&first, 1), &first["asked"])
    );
    let copy = copy["entry"]["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(calendars.count(scope).calendars, 2);
    calendars.delete(scope, id).unwrap();
    let back = year.edit(copy, json!({ "as_proposed": { "page": { "month": 0 } } }));
    assert_eq!(back["made"]["pages"][1]["as_proposed"], true);
    let long = "x".repeat(COVER_CHARS + 1);
    let refused = calendars.copy(scope, copy, &long, &MUCH);
    assert_eq!(code(refused), "calendar_too_long");
}
