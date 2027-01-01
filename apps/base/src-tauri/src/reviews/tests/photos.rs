//! The photos of one row of the list, asked for when the page unfolds it.

use core_app::MediaInput;
use core_book::Progress;
use core_storage::{MediaKind, MediaSource};

use super::super::forms::{DayForm, DayPhoto, ListForm, RowAt};
use super::*;
use crate::library::Hit;
use crate::library::find::tests::picture;
use crate::tour_photos_selftest::photo;

/// As the page names a row.
fn at(row: serde_json::Value) -> RowAt {
    serde_json::from_value(row).unwrap()
}

/// Every row of a list.
fn rows(list: &ListForm) -> Vec<(RowAt, &DayForm)> {
    let chapters = list.chapters.iter().flat_map(|chapter| {
        let days = chapter.days.iter();
        days.map(|day| {
            let row = json!({ "day": { "chapter": chapter.id, "date": day.date.to_string() } });
            (at(row), day)
        })
    });
    let between = list.between.iter().flat_map(|between| &between.recordings);
    let between = between.map(|one| (at(json!({ "between": one.id })), &one.day));
    let loose = list.loose.iter();
    let loose = loose.map(|day| (at(json!({ "loose": day.date.to_string() })), day));
    let left_out = list.left_out.iter().enumerate();
    let left_out = left_out.map(|(i, left)| (at(json!({ "left_out": i })), &left.day));
    chapters
        .chain(between)
        .chain(loose)
        .chain(left_out)
        .collect()
}

impl Year {
    fn photos_of(&self, id: Uuid, row: RowAt) -> CommandResult<Vec<DayPhoto>> {
        self.reviews().day_photos(&self.sources(), id, row)
    }

    /// The photo of the days outdoors with this name.
    fn outdoors(&self, name: &str) -> Hit {
        let id = self.s.id(&self.path.join(format!("IMG-2025{name}.jpg")));
        Hit { id, tour: false }
    }

    fn photos_on(&self, tour: Uuid) -> Vec<Uuid> {
        let media = self.s.place.app.track_detail(tour).unwrap().media;
        media.iter().map(|media| media.record.id).collect()
    }

    /// As [`Year::add_photo`], with a time that is known.
    fn with_the_camera(&self, tour: Uuid, minute: i64) -> Uuid {
        let app = &self.s.place.app;
        let begin = app.track_detail(tour).unwrap().record.started_at_ms;
        let file = format!("media/{}.jpg", Uuid::now_v7());
        picture(&self.s.place.dir.join(&file), &file);
        let input = MediaInput {
            kind: MediaKind::Photo,
            source: MediaSource::Camera,
            file: Some(file),
            text: None,
            time_ms: begin.map(|ms| ms + minute * 60_000),
            lat: None,
            lon: None,
        };
        app.add_track_media(tour, None, input).unwrap().record.id
    }

    /// Of the day a chapter has on this date.
    fn day(&self, id: Uuid, chapter: usize, date: Date) -> RowAt {
        let chapter = self.list(id).chapters[chapter].id;
        at(json!({ "day": { "chapter": chapter, "date": date.to_string() } }))
    }
}

fn hits(photos: CommandResult<Vec<DayPhoto>>) -> Vec<Hit> {
    photos.unwrap().into_iter().map(|photo| photo.hit).collect()
}

const fn of_tour(id: Uuid) -> Hit {
    Hit { id, tour: true }
}

#[test]
fn each_kind_of_row_gives_as_many_photos_as_its_line_says() {
    let year = Year::new();
    let on_ride = [5, 20].map(|minute| year.add_photo(year.rides[0], minute));
    let on_left_out = year.add_photo(year.rides[1], 5);
    let id = year.composed();
    let skiing = year.list(id).chapters[0].id;
    for edit in [
        OutlineEdit::LeaveOut(At::Day {
            chapter: skiing,
            date: date(2, 7),
        }),
        OutlineEdit::LeaveOut(At::Between(year.rides[1])),
    ] {
        year.edit(id, edit).unwrap();
    }
    let list = year.list(id);
    let rows = rows(&list);
    assert_eq!(rows.len(), 2 + 4 + 5 + 2 + 1 + 2);
    for (row, day) in rows {
        assert_eq!(hits(year.photos_of(id, row)).len(), day.photos);
    }
    for (row, wanted) in [
        (
            json!({ "between": year.rides[0] }),
            on_ride.map(of_tour).to_vec(),
        ),
        (json!({ "between": year.rides[2] }), vec![]),
        (
            json!({ "loose": "2025-11-10" }),
            vec![year.outdoors("1110-1")],
        ),
        (
            json!({ "left_out": 0 }),
            ["0207-1", "0207-2"]
                .map(|name| year.outdoors(name))
                .to_vec(),
        ),
        (json!({ "left_out": 1 }), vec![of_tour(on_left_out)]),
    ] {
        let mut found = hits(year.photos_of(id, at(row)));
        if wanted.iter().any(|hit| !hit.tour) {
            // Nobody knows the time of those in the folders.
            found.sort_by_key(|hit| wanted.iter().position(|other| other == hit));
        }
        assert_eq!(found, wanted);
    }
}

#[test]
fn the_photos_of_a_day_come_in_the_order_of_time_with_their_time() {
    let year = Year::new();
    let of_day = year.photos_on(year.hikes[0]);
    // Added last, taken first.
    let late = year.with_the_camera(year.hikes[0], 30);
    let early = year.with_the_camera(year.hikes[0], 5);
    let id = year.composed();
    let hike = year.day(id, SEPTEMBER, date(9, 5));
    let photos = year.photos_of(id, hike).unwrap();
    // Of those there only the day is known, so they come first.
    let in_order = of_day.into_iter().chain([early, late]);
    let in_order: Vec<serde_json::Value> = in_order
        .zip([None, None, None, Some("06:05"), Some("06:30")])
        .map(|(id, clock)| json!({ "id": id, "tour": true, "day": "2025-09-05", "clock": clock }))
        .collect();
    assert_eq!(json_of(photos), json!(in_order));

    let skiing = year.day(id, 0, date(2, 6));
    let photo = &json_of(year.photos_of(id, skiing).unwrap())[0];
    assert_eq!(
        (&photo["tour"], &photo["day"], &photo["clock"]),
        (&json!(false), &json!("2025-02-06"), &json!(null))
    );
}

/// What was taken on a tour can be in a folder, and a photo of a tour can have lost its file
/// there and have it in a folder still.
#[test]
fn a_photo_is_told_to_be_where_its_picture_is() {
    let year = Year::new();
    let app = &year.s.place.app;
    let hike = year.hikes[0];
    let of_hike = year.photos_on(hike);
    let file = app.media_path(of_hike[1]).unwrap();
    let copies = year.path.join("copies");
    fs::create_dir(&copies).unwrap();
    fs::copy(&file, copies.join("same.jpg")).unwrap();
    // On the tour, as its time tells.
    let begin = app.track_detail(hike).unwrap().record.started_at_ms;
    let taken = Some((begin.unwrap() + 15 * 60_000, &year.zone));
    photo(7, taken, None, &copies.join("only-there.jpg")).unwrap();
    year.read_folders();
    crate::photo_labels::read_tours(app, &year.s.accounts, &year.s.place.photos);
    let only_there = year.s.id(&copies.join("only-there.jpg"));
    let copy = year.s.id(&copies.join("same.jpg"));
    let id = year.composed();
    let day = year.day(id, SEPTEMBER, date(9, 5));
    let found = hits(year.photos_of(id, day));
    assert_eq!(found.len(), 4);
    assert!(of_hike.iter().all(|photo| found.contains(&of_tour(*photo))));
    assert!(found.contains(&Hit {
        id: only_there,
        tour: false
    }));

    fs::remove_file(&file).unwrap();
    let found = hits(year.photos_of(id, day));
    assert!(found.contains(&Hit {
        id: copy,
        tour: false
    }));
    assert!(!found.contains(&of_tour(of_hike[1])) && found.len() == 4);
}

#[test]
fn photos_that_are_away_are_not_given() {
    let year = Year::new();
    let (_, more) = year.s.folder("more", &["IMG-20250206-9.jpg"]);
    let third = year.s.id(&more.join("IMG-20250206-9.jpg"));
    year.s.label(third, &["Schnee"]);
    let id = year.composed();
    let [skiing, next] = [6, 7].map(|day| year.day(id, 0, date(2, day)));
    let loose = || at(json!({ "loose": "2025-11-10" }));
    let count = |row| hits(year.photos_of(id, row)).len();
    assert_eq!([count(skiing), count(next), count(loose())], [3, 2, 1]);
    year.unplug();
    let list = year.list(id);
    let days = &list.chapters[0].days;
    assert_eq!(
        [days[0].photos, days[1].photos, list.loose[0].photos],
        [1, 0, 0]
    );
    assert_eq!([count(skiing), count(next), count(loose())], [1, 0, 0]);
    year.plug_in();
}

/// The page asks again only then.
#[test]
fn the_key_of_a_row_is_another_one_whenever_its_photos_are() {
    let year = Year::new();
    let id = year.composed();
    let keys = |list: &ListForm| -> Vec<String> {
        let rows = rows(list).into_iter();
        rows.map(|(_, day)| day.photos_key.clone()).collect()
    };
    let list = year.list(id);
    let before = keys(&list);
    let some: Vec<&String> = before.iter().filter(|key| !key.is_empty()).collect();
    let different: std::collections::HashSet<_> = some.iter().collect();
    assert_eq!(different.len(), some.len());
    for (key, (_, day)) in before.iter().zip(rows(&list)) {
        assert_eq!(key.is_empty(), day.photos == 0);
    }
    // No change of anything else, and it goes along.
    let september = list.chapters[SEPTEMBER].id;
    year.edit(
        id,
        OutlineEdit::TickDay {
            chapter: september,
            date: date(9, 5),
            on: false,
        },
    )
    .unwrap();
    assert_eq!(keys(&year.list(id)), before);
    let skiing = At::Day {
        chapter: list.chapters[0].id,
        date: date(2, 6),
    };
    let left = year.edit(id, OutlineEdit::LeaveOut(skiing)).unwrap();
    assert_eq!(left.left_out[0].day.photos_key, before[0]);

    // One for another: as many as before.
    let hike = year.hikes[0];
    let day = |list: &ListForm| {
        let day = &list.chapters[SEPTEMBER].days[0];
        (day.photos, day.photos_key.clone())
    };
    let (count, key) = day(&year.list(id));
    year.s
        .place
        .app
        .delete_media(year.photos_on(hike)[0])
        .unwrap();
    year.add_photo(hike, 50);
    let (again, other) = day(&year.renew(id));
    assert_eq!(again, count);
    assert_ne!(other, key);
}

#[test]
fn a_row_that_is_not_there_is_refused() {
    let year = Year::new();
    let id = year.composed();
    let chapter = year.list(id).chapters[0].id;
    let nobody = Uuid::from_u128(5);
    for row in [
        json!({ "day": { "chapter": chapter, "date": "2025-02-08" } }),
        json!({ "day": { "chapter": nobody, "date": "2025-02-06" } }),
        json!({ "between": nobody }),
        // It has a chapter.
        json!({ "between": year.hikes[0] }),
        json!({ "loose": "2025-02-06" }),
        json!({ "left_out": 0 }),
    ] {
        assert_eq!(code(year.photos_of(id, at(row))), "review_not_here");
    }
    let loose = || at(json!({ "loose": "2025-11-10" }));
    assert_eq!(code(year.photos_of(nobody, loose())), "not_found");
}

#[test]
fn another_account_gets_no_photos() {
    let year = Year::signed_in("reviews-photos");
    let id = year.composed();
    let (reviews, from) = (year.reviews(), year.sources());
    let list = stored(&year, id);
    let of_kim = owner_of(KIM).unwrap();
    let of_kim = reviews.store.create(of_kim, &asked(), &list).unwrap();
    let loose = || at(json!({ "loose": "2025-11-10" }));
    assert_eq!(hits(year.photos_of(id, loose())), [year.outdoors("1110-1")]);
    assert_eq!(code(year.photos_of(of_kim, loose())), "not_found");
    let lock = || year.s.switch(|app| app.lock());
    lock();
    assert_eq!(code(year.photos_of(id, loose())), "not_signed_in");
    year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    // Nothing is gathered any more, and meanwhile the account is closed.
    let gone = reviews.day_photos_while(&from, id, loose(), lock);
    assert_eq!(code(gone), "account_changed");
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}

#[test]
fn photos_are_given_while_another_book_is_made() {
    needs_ffmpeg!();
    let year = Year::new();
    let other = year.composed();
    let id = year.composed();
    let loose = || at(json!({ "loose": "2025-11-10" }));
    let started = year.begin(other);
    assert_eq!(hits(year.photos_of(id, loose())).len(), 1);
    // That one has no list now.
    assert_eq!(code(year.photos_of(other, loose())), "book_busy");
    year.run(&started, &PLAIN);
    let (stage, _) = year.state(other);
    assert_eq!(stage, ReviewStage::Book(Progress::Finished));
    assert_eq!(code(year.photos_of(other, loose())), "review_finished");
    assert_eq!(hits(year.photos_of(id, loose())).len(), 1);

    // Begun while the photos were gathered: nothing of it stays in memory.
    year.reviews().forget_gathered();
    let begin = || drop(year.begin(id));
    let late = (year.reviews()).day_photos_while(&year.sources(), id, loose(), begin);
    assert_eq!(code(late), "book_busy");
    assert!(year.reviews().gathered.of(year.scope(), id).is_none());
}

/// An error names nothing of what was asked for.
#[test]
fn nothing_private_is_told_of_a_row() {
    let year = Year::new();
    let id = year.composed();
    let refused = year.photos_of(id, at(json!({ "loose": "2025-02-06" })));
    let told = format!("{:?}", refused.err().unwrap());
    assert!(!told.contains("2025") && !told.contains("02-06"), "{told}");
}
