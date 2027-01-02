//! What the page is told of each page, to offer what can be done there.

use super::*;

fn actions<'a>(open: &'a Value, id: &str) -> &'a Value {
    &page(open, id)["actions"]
}

#[test]
fn each_page_tells_what_can_be_done_with_it() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let open = year.opened(id);
    let pages = [
        "cover", "numbers", "map", "c0", "c0-p0", "c1", "c1-p0", "c2-p0", "c2-p1", "closing",
    ];
    assert_eq!(order(&open), pages);
    // Each tells by what a change names it, and that it is as it was made.
    let named = |id: &str| page(&open, id)["page"].clone();
    assert_eq!(named("cover"), json!("cover"));
    assert_eq!(named("c1"), json!({ "opener": 1 }));
    assert_eq!(named("c2-p1"), photos(2, 1));
    for id in pages {
        let has_photo = !["map", "closing"].contains(&id);
        let expected = if has_photo { json!(true) } else { Value::Null };
        assert_eq!(actions(&open, id)["as_proposed"], expected, "{id}");
        assert_eq!(page(&open, id)["empty"], false);
    }
    // Which can go, where others can come, and for how many photos there is room.
    let all = |action: &str| pages.map(|id| actions(&open, id)[action].clone());
    let [f, t, n] = [json!(false), json!(true), Value::Null];
    let [f, t, n] = [&f, &t, &n];
    assert_eq!(
        all("remove").each_ref(),
        [f, f, f, f, t, f, t, t, t, f],
        "remove"
    );
    let insert = |chapter: usize, after: Option<usize>| json!({"chapter": chapter, "after": after});
    let places = [
        insert(0, None),
        insert(0, Some(0)),
        insert(1, None),
        insert(1, Some(0)),
        insert(2, Some(0)),
        insert(2, Some(1)),
    ];
    let [c0, c0p0, c1, c1p0, c2p0, c2p1] = &places;
    assert_eq!(
        all("insert").each_ref(),
        [n, n, n, c0, c0p0, c1, c1p0, c2p0, c2p1, n]
    );
    for id in pages {
        let photos = on(&open, id).len();
        let is_for_photos = id.contains("-p");
        let count = if is_for_photos {
            json!(photos)
        } else {
            Value::Null
        };
        assert_eq!(actions(&open, id)["count"], count, "{id}");
        // There is only one for a single photo.
        let other_cut = is_for_photos && photos > 1;
        assert_eq!(actions(&open, id)["other_cut"], other_cut, "{id}");
    }

    // What an insertion is told is what a change takes.
    let open = year.change(id, json!({ "insert_page": places[3] }));
    assert_eq!(order(&open)[5..8], ["c1", "c1-p0", "c1-a0"]);
    assert_eq!(actions(&open, "c1-a0")["as_proposed"], Value::Null);
    // The id of a page stays while its place moves.
    let first = json!({ "insert_page": { "chapter": 1, "after": null } });
    let open = year.change(id, first);
    assert_eq!(order(&open)[5..9], ["c1", "c1-a1", "c1-p0", "c1-a0"]);
    assert_eq!(page(&open, "c1-p0")["page"], photos(1, 1));
}

/// No button could bring it back.
#[test]
fn the_only_page_of_a_month_is_not_removed() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let remove = |page| json!({ "remove_page": { "chapter": 2, "page": page } });
    let open = year.change(id, remove(0));
    assert_eq!(actions(&open, "c2-p1")["remove"], false);
    let before = year.files(id);
    // Also if the page asks for it all the same.
    assert_eq!(code(year.try_change(id, remove(0))), "review_not_in_book");
    assert_eq!(year.files(id), before);
    let behind = actions(&open, "c2-p1")["insert"].clone();
    let open = year.change(id, json!({ "insert_page": behind }));
    for page in ["c2-p1", "c2-a0"] {
        assert_eq!(actions(&open, page)["remove"], true, "{page}");
    }
}

#[test]
fn a_page_without_a_photo_beside_its_text_takes_one() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, open) = year.made_with_one();
    assert!(
        order(&open)
            .iter()
            .all(|id| page(&open, id)["takes_photo"] == false)
    );
    let cover = on(&open, "cover")[0].clone();
    // Onto a page where nothing is: then the cover has none.
    let out = json!({ "leave_out": { "chapter": 1, "page": 0, "field": 0 } });
    let open = year.change(id, out);
    let empty = &page(&open, "c1-p0")["fields"][0];
    assert_eq!(
        (&empty["photo"], &empty["shown"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(page(&open, "c1-p0")["takes_photo"], false);
    let open = year.change(id, put(photos(1, 0), 0, uuid(&cover)));
    assert_eq!(on(&open, "c1-p0")[0], cover);
    assert!(on(&open, "cover").is_empty());
    assert_eq!(page(&open, "cover")["takes_photo"], true);
    assert_eq!(page(&open, "map")["takes_photo"], false);
    // The field is 0, and nothing is seen there.
    let mut back = put(json!("cover"), 0, uuid(&cover));
    back["photo"]["seen"] = Value::Null;
    let open = year.change(id, back);
    assert_eq!(on(&open, "cover"), [cover]);
}

#[test]
fn the_part_of_a_photo_can_be_chosen() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let open = year.opened(id);
    let field = &page(&open, "c0-p0")["fields"][0];
    let shown = &field["shown"];
    assert_eq!(shown["crop_edited"], false);
    assert!(shown["width"].as_u64().unwrap() > 0 && shown["crop"]["x"].is_number());
    assert!(field["w"].as_f64().unwrap() > 100.0);
    let crop = json!({ "x": 0.25, "y": 0.75 });
    let edit = json!({ "crop": { "photo": field["photo"], "crop": crop } });
    let open = year.change(id, edit);
    let shown = &page(&open, "c0-p0")["fields"][0]["shown"];
    assert_eq!(
        (&shown["crop"], &shown["crop_edited"]),
        (&crop, &json!(true))
    );
}

#[test]
fn texts_tell_whose_they_are_and_what_was_proposed() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let first = year.opened(id);
    let whats = |id: &str| {
        let texts = page(&first, id)["texts"].as_array().unwrap().iter();
        texts
            .map(|t| t["what"].as_str().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(whats("cover"), ["title", "below"]);
    assert_eq!(whats("c0"), ["title", "text"]);
    assert_eq!(whats("c0-p0"), ["place"]);
    // A month has no page to open it.
    assert_eq!(whats("c2-p0"), ["title", "place"]);
    assert_eq!(whats("c2-p1"), ["place"]);
    assert!(whats("numbers").is_empty() && whats("map").is_empty());
    for id in order(&first) {
        for text in page(&first, id)["texts"].as_array().unwrap() {
            assert_eq!(
                (&text["own"], &text["proposed"], &text["cut_off"]),
                (&json!(false), &text["text"], &json!(false))
            );
        }
    }

    let edits = [
        ("cover", "title", json!({ "title": "Für Oma" })),
        ("cover", "below", json!({ "below": "" })),
        (
            "c2-p0",
            "title",
            json!({ "chapter_title": { "chapter": 2, "title": " Advent " } }),
        ),
        (
            "c1",
            "text",
            json!({ "chapter_text": { "chapter": 1, "text": "" } }),
        ),
        (
            "c0-p0",
            "place",
            json!({ "place": { "chapter": 0, "page": 0, "place": "Im Schnee" } }),
        ),
    ];
    let written = ["Für Oma", "", "Advent", "", "Im Schnee"];
    for ((id_of, what, edit), written) in edits.into_iter().zip(written) {
        let open = year.change(id, edit);
        let (before, now) = (text(&first, id_of, what), text(&open, id_of, what));
        assert_eq!(
            (&now["text"], &now["own"], &now["proposed"]),
            (&json!(written), &json!(true), &before["text"]),
            "{id_of} {what}"
        );
    }
    // As it was made again.
    let back = [
        ("cover", "title", json!({ "title": " " })),
        (
            "c0-p0",
            "place",
            json!({ "place": { "chapter": 0, "page": 0, "place": null } }),
        ),
    ];
    for (id_of, what, edit) in back {
        let open = year.change(id, edit);
        assert_eq!(text(&open, id_of, what), text(&first, id_of, what));
    }

    // Too long for its page, but not for the review.
    let wide = "W".repeat(80);
    let open = year.change(
        id,
        json!({ "place": { "chapter": 0, "page": 0, "place": wide } }),
    );
    assert_eq!(text(&open, "c0-p0", "place")["cut_off"], true);
    assert_eq!(page(&open, "c0-p0")["strip"]["place"], json!(wide));
}

#[test]
fn pages_that_are_hidden_can_be_taken_back() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let optional = |open: &Value| {
        let pages = open["made"]["optional"].as_array().unwrap().iter();
        let pages = pages.map(|page| (page["page"].clone(), page["hidden"].clone()));
        pages.collect::<Vec<_>>()
    };
    let first = year.opened(id);
    let names = first["made"]["optional"].as_array().unwrap().iter();
    let names: Vec<&str> = names.map(|page| page["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "Das Jahr in Zahlen",
            "Das Jahr auf der Karte",
            "Schlussseite"
        ]
    );
    let hide = |page: &str, hidden| json!({ "hide": { "page": page, "hidden": hidden } });
    let open = year.change(id, hide("map", true));
    let of = |map| {
        [("numbers", false), ("map", map), ("closing", false)]
            .map(|(page, hidden)| (json!(page), json!(hidden)))
    };
    assert_eq!(optional(&open), of(true));
    assert!(!order(&open).contains(&"map"));
    assert_eq!(open["entry"]["pages"], json!(order(&open).len()));
    let open = year.change(id, hide("map", false));
    assert_eq!(optional(&open), of(false));
    assert_eq!(open["made"], first["made"]);
}

/// The list of the family has none.
#[test]
fn a_book_offers_only_the_pages_it_has_something_for() {
    needs_ffmpeg!();
    let year = Year::new();
    let mut asked = asked();
    asked.order.kind = core_book::review::ReviewKind::Family;
    let id = year.reviews().compose(&year.sources(), asked).unwrap();
    year.run(&year.begin(id), &PLAIN);
    let open = year.opened(id);
    let optional = open["made"]["optional"].as_array().unwrap().iter();
    let optional: BTreeSet<&str> = optional
        .map(|page| page["page"].as_str().unwrap())
        .collect();
    assert!(!optional.contains("numbers") && !optional.contains("closing"));
    for page in open["made"]["pages"].as_array().unwrap() {
        let strip = &page["strip"];
        assert!(strip.is_null() || strip["values"] == "");
    }
    let hide = json!({ "hide": { "page": "numbers", "hidden": false } });
    assert_eq!(code(year.try_change(id, hide)), "review_not_in_book");
}
