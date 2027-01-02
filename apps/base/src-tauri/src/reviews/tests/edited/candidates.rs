//! What a page can choose from.

use core_book::review::ReviewPage;
use core_book::{Judgement, Kind};
use photo_library::Label;

use super::*;
use crate::library::Photos;
use crate::library::find::tests::label;
use crate::reviews::gathered::Sources;

impl Year {
    fn try_candidates(&self, id: Uuid, page: Value) -> CommandResult<Value> {
        let page: ReviewPage = serde_json::from_value(page).unwrap();
        let of = self.reviews().candidates(&self.sources(), id, page);
        of.map(json_of)
    }

    #[track_caller]
    fn candidates(&self, id: Uuid, page: Value) -> Value {
        self.try_candidates(id, page).unwrap()
    }
}

fn ids(candidates: &Value) -> BTreeSet<Uuid> {
    let all = candidates.as_array().unwrap().iter();
    all.map(|one| uuid(&one["photo"])).collect()
}

/// Both lists.
fn all(candidates: &Value) -> BTreeSet<Uuid> {
    &ids(&candidates["kept"]) | &ids(&candidates["chapter"])
}

#[test]
fn a_page_can_choose_from_what_was_kept_and_from_the_days_of_its_chapter() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let open = year.opened(id);
    let review = year.reviews().store.review(id).unwrap();
    let list = year.reviews().store.outline(id).unwrap().outline;
    let days = |chapter: usize| -> BTreeSet<Uuid> {
        let days = list.chapters[chapter].days.iter();
        days.flat_map(|day| &day.photos).copied().collect()
    };
    for (page_of, chapter) in [
        (photos(0, 0), 0),
        (json!({ "opener": 1 }), 1),
        (photos(1, 0), 1),
        (photos(2, 1), 2),
    ] {
        let of = year.candidates(id, page_of);
        assert_eq!((&of["unread"], &of["away"]), (&Value::Null, &json!([])));
        let (kept, others) = (ids(&of["kept"]), ids(&of["chapter"]));
        assert!(!kept.is_empty() && kept.is_disjoint(&others));
        assert!(days(chapter).is_subset(&(&kept | &others)));
        assert!(others.is_subset(&days(chapter)));
        for part in ["kept", "chapter"] {
            let all = of[part].as_array().unwrap();
            assert!(all.is_sorted_by_key(|one| one["taken"].as_i64()));
        }
    }

    // Where those of a page stand, and small pictures of all.
    let of = year.candidates(id, photos(2, 0));
    let candidate = |photo: &Value| {
        let mut all = of["kept"].as_array().unwrap().iter();
        all.find(|one| one["photo"] == *photo).unwrap().clone()
    };
    for (field, photo) in on(&open, "c2-p0").iter().enumerate() {
        let one = candidate(photo);
        assert_eq!(
            one["at"],
            json!({ "page": { "photos": [2, 0] }, "field": field })
        );
        let path = format!("{id}/photo/{}?thumb", photo.as_str().unwrap());
        assert_eq!(one["picture"], json!({ "scheme": "review", "path": path }));
    }

    // Cover and page of numbers have all of the book.
    for page in ["cover", "numbers"] {
        let of = year.candidates(id, json!(page));
        assert_eq!(ids(&of["kept"]), review.photos.keys().copied().collect());
        assert_eq!(of["chapter"], json!([]));
    }
    for page in [
        json!("map"),
        json!("closing"),
        photos(2, 2),
        photos(9, 0),
        json!({ "opener": 2 }),
    ] {
        assert_eq!(code(year.try_candidates(id, page)), "review_not_in_book");
    }
    // Nor a page that is hidden, whose photo stands nowhere then.
    let numbers = on(&open, "numbers")[0].clone();
    year.change(id, json!({ "hide": { "page": "numbers", "hidden": true } }));
    assert_eq!(
        code(year.try_candidates(id, json!("numbers"))),
        "review_not_in_book"
    );
    let of = year.candidates(id, json!("cover"));
    let mut kept = of["kept"].as_array().unwrap().iter();
    let hidden = kept.find(|one| one["photo"] == numbers).unwrap();
    assert_eq!(hidden["at"], Value::Null);
}

/// Also what the run did not take into the book, as it had enough.
#[test]
fn other_photos_of_the_days_are_offered_with_the_pictures_of_the_library() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let store = &year.reviews().store;
    let of_book = store.review(id).unwrap().photos;
    let list = store.outline(id).unwrap().outline;
    for chapter in [0, 1, 2] {
        let days = list.chapters[chapter].days.iter();
        let days = days.flat_map(|day| &day.photos).copied();
        let not_taken: BTreeSet<Uuid> = days.filter(|id| !of_book.contains_key(id)).collect();
        let of = year.candidates(id, photos(chapter, 0));
        let others = of["chapter"].as_array().unwrap().iter();
        let others = others.filter(|one| !of_book.contains_key(&uuid(&one["photo"])));
        let others: Vec<&Value> = others.collect();
        assert_eq!(
            others
                .iter()
                .map(|one| uuid(&one["photo"]))
                .collect::<BTreeSet<Uuid>>(),
            not_taken
        );
        // Those of the hikes came with the tours.
        assert!(chapter != 1 || !others.is_empty());
        let scheme = if chapter == 1 { "media" } else { "library" };
        for one in others {
            let path = format!("{}?thumb", one["photo"].as_str().unwrap());
            assert_eq!(one["at"], Value::Null);
            assert_eq!(one["picture"], json!({ "scheme": scheme, "path": path }));
        }
    }

    // One that is put into another chapter can be chosen there from then on.
    let tour = year.s.of_tour("elsewhere", Some("2025-06-01T12:00:00Z"));
    year.tell_copies_apart(id);
    year.change(id, put(photos(1, 0), 0, tour));
    assert!(ids(&year.candidates(id, photos(1, 0))["kept"]).contains(&tour));
    assert!(!all(&year.candidates(id, photos(0, 0))).contains(&tour));
}

#[test]
fn what_is_none_for_the_book_is_not_offered() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    year.change(id, count(2, 0, 1));
    let page_of = || year.candidates(id, photos(2, 0));
    let before = all(&page_of());
    let open = year.opened(id);
    let on_page = |id: &str| -> BTreeSet<Uuid> { on(&open, id).iter().map(uuid).collect() };
    let standing = &on_page("c2-p0") | &on_page("c2-p1");
    let free: Vec<Uuid> = before.difference(&standing).copied().collect();
    assert!(!free.is_empty());

    let store = &year.reviews().store;
    let mut done = store.done(id).unwrap();
    let unfit = Judgement::new(9.0, Kind::Unsuitable);
    done.photos.marks.insert(free[0], Some(unfit));
    // What stands on a page can be exchanged all the same.
    let first = *on_page("c2-p0").first().unwrap();
    done.photos.marks.insert(first, None);
    store.keep(id, &done).unwrap();
    let now = all(&page_of());
    assert!(!now.contains(&free[0]) && now.contains(&first));
    assert!(standing.is_subset(&now));
    // Nor in a copy of it, nor for the cover.
    let copy = year.reviews().copy(year.scope(), id, "Für Oma", &MUCH);
    let copy = uuid(&json_of(copy.unwrap())["entry"]["id"]);
    assert_eq!(all(&year.candidates(copy, photos(2, 0))), now);
    assert!(!all(&year.candidates(id, json!("cover"))).contains(&free[0]));

    // By words that came later.
    let owner = owner_of(year.scope()).unwrap();
    let library = year.s.place.photos.library().unwrap();
    let label = Label {
        kind: "people".into(),
        people: 1,
        words: vec!["Mann".into(), "Nacktheit".into()],
        sentence: String::new(),
        model: "gespielt:1b".into(),
        version: 1,
        made_at_ms: 2,
    };
    assert!(library.set_label(owner, free[1], &label).unwrap());
    let gone: Vec<Uuid> = now.difference(&all(&page_of())).copied().collect();
    assert_eq!(gone, [free[1]]);
}

/// The user took the day out of the book.
#[test]
fn a_day_without_a_tick_offers_nothing() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let december = year.list(id).chapters.last().unwrap().id;
    let untick = OutlineEdit::TickDay {
        chapter: december,
        date: date(12, 4),
        on: false,
    };
    let list = year.edit(id, untick).unwrap();
    let at = list.chapters.iter().position(|one| one.id == december);
    let outline = year.reviews().store.outline(id).unwrap().outline;
    let day = &outline.chapters[at.unwrap()].days[0];
    assert!(!day.ticked && !day.photos.is_empty());
    year.run(&year.begin(id), &PLAIN);
    let open = year.opened(id);
    for page in open["made"]["pages"].as_array().unwrap() {
        if let Ok(of) = year.try_candidates(id, page["page"].clone()) {
            assert!(all(&of).is_disjoint(&day.photos.iter().copied().collect()));
        }
    }
}

/// Two of one moment of a hike, of which one is private and the other shows the same.
fn private_and_same(year: &Year) -> [Uuid; 2] {
    let both = [57, 58].map(|minute| year.with_the_camera(year.hikes[0], minute));
    let words = [
        &["Bett", "Mann", "Lampe", "Nacktheit"][..],
        &["Mann", "Bett", "Lampe"],
    ];
    for (photo, words) in both.iter().zip(words) {
        let app = &year.s.place.app;
        app.set_photo_label(*photo, &label(words)).unwrap();
    }
    both
}

/// The user took photos out of a day before the book was made.
#[test]
fn what_was_taken_out_of_the_list_is_offered_nowhere() {
    needs_ffmpeg!();
    let year = Year::new();
    let fine = year.add_photo(year.hikes[0], 55);
    let [private, same] = private_and_same(&year);
    let id = year.composed();
    let chapter = year.list(id).chapters[SEPTEMBER].id;
    let date = date(9, 5);
    for photo in [fine, private] {
        let at = At::Day { chapter, date };
        let on = false;
        year.edit(id, OutlineEdit::Photo { at, photo, on }).unwrap();
    }
    year.run(&year.begin(id), &PLAIN);
    let is_offered = |photo: Uuid, page: Value| {
        let of = all(&year.candidates(id, page));
        assert!(!of.is_empty());
        of.contains(&photo)
    };
    let hikes = || photos(SEPTEMBER, 0);
    for photo in [fine, private, same] {
        assert!(!is_offered(photo, hikes()) && !is_offered(photo, json!("cover")));
    }
    // Looked up it can stand in the book all the same, and then be exchanged.
    year.change(id, put(json!("numbers"), 0, fine));
    assert!(is_offered(fine, json!("cover")) && is_offered(fine, hikes()));
    year.change(id, json!({ "hide": { "page": "numbers", "hidden": true } }));
    let review = year.reviews().store.review(id).unwrap();
    assert!(review.photos.contains_key(&fine));
    assert!(!is_offered(fine, json!("cover")) && !is_offered(fine, hikes()));
}

#[test]
fn what_shows_the_same_as_an_unsuitable_photo_of_another_chapter_is_not_offered() {
    needs_ffmpeg!();
    let year = Year::new();
    let [private, same] = private_and_same(&year);
    let id = year.made();
    let file = year.reviews().store.folder(id).join("outline.json");
    let text = fs::read_to_string(&file).unwrap();
    let mut list: Value = serde_json::from_str(&text).unwrap();
    let mut photos_of = |chapter: usize, change: &dyn Fn(&mut Vec<Value>)| {
        let day = &mut list["outline"]["chapters"][chapter]["days"][0];
        change(day["photos"].as_array_mut().unwrap());
    };
    photos_of(SEPTEMBER, &|photos| {
        photos.retain(|photo| *photo != json!(private))
    });
    photos_of(2, &|photos| photos.push(json!(private)));
    fs::write(file, list.to_string()).unwrap();
    let is_offered = || all(&year.candidates(id, photos(SEPTEMBER, 0))).contains(&same);
    assert!(!is_offered());
    let app = &year.s.place.app;
    app.set_photo_label(private, &label(&["Himmel"])).unwrap();
    assert!(is_offered());
}

#[test]
fn a_folder_that_is_not_connected_is_told() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let before = year.candidates(id, photos(0, 0));
    year.unplug();
    let of = year.candidates(id, photos(0, 0));
    assert_eq!(of["away"], json!([year.outdoor]));
    assert_eq!((&of["chapter"], &of["kept"]), (&json!([]), &before["kept"]));
    // These have the photos of the book, and nothing is missing there.
    for page in ["cover", "numbers"] {
        assert_eq!(year.candidates(id, json!(page))["away"], json!([]));
    }
    // One the book is not from is none of its business.
    let (folder, path) = year.s.folder("other", &["IMG-20250206-9.jpg"]);
    fs::rename(&path, path.with_extension("away")).unwrap();
    let file = year.reviews().store.folder(id).join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    state["asked"]["folders"] = json!([year.outdoor]);
    fs::write(file, state.to_string()).unwrap();
    let of = year.candidates(id, photos(0, 0));
    assert!(of["away"] == json!([year.outdoor]) && folder != year.outdoor);
}

#[test]
fn without_what_tells_it_only_what_stands_is_offered() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let review = year.reviews().store.review(id).unwrap();
    let only_standing = |of: Value| {
        assert!(of["unread"].is_string(), "{}", of["unread"]);
        assert_eq!(of["chapter"], json!([]));
        let kept = ids(&of["kept"]);
        assert!(!kept.is_empty());
        assert!(kept.iter().all(|photo| review.place_of(*photo).is_some()));
    };
    let broken = Photos::open(&year.s.place.dir.join("nowhere"));
    let from = Sources {
        photos: &broken,
        ..year.sources()
    };
    for page in [ReviewPage::Cover, ReviewPage::Photos(2, 0)] {
        let of = year.reviews().candidates(&from, id, page).unwrap();
        only_standing(json_of(of));
    }
    // Nor without the marks, or without the list.
    let folder = year.reviews().store.folder(id);
    for name in ["done.json", "outline.json"] {
        let file = folder.join(name);
        let before = fs::read(&file).unwrap();
        fs::write(&file, "{").unwrap();
        only_standing(year.candidates(id, photos(2, 0)));
        fs::write(&file, before).unwrap();
    }
    assert_eq!(year.candidates(id, photos(2, 0))["unread"], Value::Null);
}

#[test]
fn candidates_are_only_for_the_account() {
    needs_ffmpeg!();
    let year = Year::signed_in("reviews-candidates");
    let (id, draft) = (year.made(), year.composed());
    let cover = || json!("cover");
    assert_eq!(code(year.try_candidates(draft, cover())), "not_found");
    assert_eq!(
        code(year.try_candidates(Uuid::now_v7(), cover())),
        "not_found"
    );
    // Another account is opened while they are looked for, or the book is deleted.
    let while_in = |meanwhile: &dyn Fn()| {
        let (reviews, from) = (year.reviews(), year.sources());
        let of = reviews.candidates_while(&from, id, ReviewPage::Cover, meanwhile);
        code(of.map(json_of))
    };
    let lock = || year.s.switch(core_app::App::lock);
    assert_eq!(while_in(&lock), "account_changed");
    assert_eq!(code(year.try_candidates(id, cover())), "not_signed_in");
    year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    refused::to_kim(&year, draft);
    assert_eq!(code(year.try_candidates(draft, cover())), "not_found");
    let delete = || year.reviews().delete(year.scope(), id).unwrap();
    assert_eq!(while_in(&delete), "not_found");
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}
