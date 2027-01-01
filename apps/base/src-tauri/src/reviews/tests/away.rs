//! A photo folder that is not connected for a while, and a tour that stands out.

use core_book::Progress;
use core_book::review::{PhotoFrom, Standing};

use super::super::forms::{self, ListForm};
use super::*;

const TOLD: &str = "1 Fotoordner ist nicht angeschlossen, seine Fotos fehlen im Rückblick";
const LOST: &str = "Ein Kapitel mit eigenem Titel oder Stichworten ist weggefallen: Seine Tage \
    gibt es nicht mehr.";

impl Year {
    /// Takes the disk with the photos of the days outdoors off.
    pub(super) fn unplug(&self) {
        fs::rename(&self.path, self.path.with_file_name("away")).unwrap();
    }

    pub(super) fn plug_in(&self) {
        fs::rename(self.path.with_file_name("away"), &self.path).unwrap();
    }

    pub(super) fn read_folders(&self) {
        crate::library::tests::read_all(&self.s.place, &self.s.accounts);
    }

    pub(super) fn renew(&self, id: Uuid) -> ListForm {
        let renewed = self.reviews().renew(&self.sources(), id).unwrap();
        renewed.list.unwrap()
    }

    /// The days on skis get a title and keywords, and 6 February is left out.
    pub(super) fn changed(&self) -> Uuid {
        let id = self.composed();
        let chapter = self.list(id).chapters[0].id;
        for edit in [
            OutlineEdit::Title {
                chapter,
                title: "Emmas Schnee".into(),
            },
            OutlineEdit::Keywords {
                chapter,
                keywords: "Pulver".into(),
            },
            OutlineEdit::LeaveOut(At::Day {
                chapter,
                date: date(2, 6),
            }),
        ] {
            self.edit(id, edit).unwrap();
        }
        id
    }

    /// Chapters of the book and when they were.
    pub(super) fn printed(&self, id: Uuid) -> Vec<(String, String)> {
        let review = self.reviews().store.review(id).unwrap();
        let chapters = review.chapters.iter();
        chapters
            .map(|chapter| (chapter.title.clone(), chapter.when.clone()))
            .collect()
    }
}

#[test]
fn a_folder_that_is_not_connected_is_told_and_its_photos_are_missing() {
    let year = Year::new();
    let id = year.composed();
    let whole = year.list(id);
    year.unplug();
    year.read_folders();
    let list = year.list(id);
    assert!(list.outdated);
    assert_eq!(list.chapters[0].photos, 0);
    assert_eq!(list.hints, [TOLD]);
    assert!(list.pages < whole.pages);
    for (day, told) in [
        (&list.chapters[0].days[0], "2 Fotos zurzeit nicht da"),
        (&list.loose[0], "1 Foto zurzeit nicht da"),
    ] {
        assert_eq!((day.photos, day.unrecorded), (0, false));
        assert_eq!(day.values, told);
    }
    year.plug_in();
}

/// Taking a disk off changes no row, and nobody may have read the folders since.
#[test]
fn a_folder_is_missed_as_soon_as_its_disk_is_off() {
    let year = Year::new();
    let id = year.composed();
    let whole = json_of(year.list(id));
    year.unplug();
    let list = year.list(id);
    assert!(list.outdated);
    assert_eq!(list.hints, [TOLD]);
    year.plug_in();
    assert_eq!(json_of(year.list(id)), whole);
}

#[test]
fn a_changed_list_keeps_all_while_its_folder_is_away() {
    for read in [false, true] {
        let year = Year::new();
        let read_folders = || read.then(|| year.read_folders());
        let id = year.changed();
        let whole = json_of(year.list(id));
        year.unplug();
        read_folders();
        assert!(year.list(id).outdated);
        let renewed = year.renew(id);
        assert!(!renewed.outdated);
        assert_eq!(renewed.hints, [TOLD]);
        let february = &renewed.chapters[0];
        assert_eq!(
            (&*february.title, &*february.keywords, &*february.when),
            ("Emmas Schnee", "Pulver", "7. – 13. Februar")
        );
        assert_eq!(renewed.left_out[0].day.date, date(2, 6));
        // Once is enough, however often it is looked at.
        for _ in 0..2 {
            read_folders();
            assert!(!year.list(id).outdated);
        }
        let on = |on| OutlineEdit::TickChapter {
            chapter: february.id,
            on,
        };
        year.edit(id, on(false)).unwrap();
        year.edit(id, on(true)).unwrap();

        year.plug_in();
        read_folders();
        let list = year.list(id);
        assert!(list.outdated && list.hints.is_empty());
        assert_eq!(json_of(year.renew(id)), whole);
        assert_eq!(json_of(year.list(id)), whole);
    }
}

#[test]
fn what_was_left_out_is_in_no_later_book_either() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.changed();
    year.unplug();
    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    assert_eq!(stage, ReviewStage::Book(Progress::Finished), "{remarks:?}");
    let told = remarks.iter().filter(|told| told.contains("Fotoordner"));
    assert_eq!(told.collect::<Vec<_>>(), [TOLD]);
    assert!(!remarks.iter().any(|told| told == LOST));
    // No page of a chapter of which nothing is there.
    let titles: Vec<String> = year
        .printed(id)
        .into_iter()
        .map(|(title, _)| title)
        .collect();
    assert_eq!(titles, ["Zu Fuß im September", "Dezember"]);

    year.plug_in();
    let change = year.reviews().change_list(year.scope(), id, &MUCH);
    let next = change.unwrap();
    year.run(&year.begin(next), &PLAIN);
    let february = ("Emmas Schnee".to_owned(), "7. – 13. Februar".to_owned());
    assert_eq!(year.printed(next)[0], february);
    let (_, remarks) = year.state(next);
    assert!(!remarks.iter().any(|told| told.contains("Fotoordner")));
}

#[test]
fn a_folder_that_was_removed_is_gone() {
    let year = Year::new();
    let id = year.changed();
    year.unplug();
    year.renew(id);
    let library = year.s.place.photos.library().unwrap();
    library.remove_folder(None, year.outdoor).unwrap();
    assert!(year.list(id).outdated);
    let list = year.renew(id);
    assert_eq!(list.hints, [LOST]);
    assert_eq!(list.chapters.len(), 2);
    assert!(list.left_out.is_empty() && list.loose.is_empty());
}

#[test]
fn of_what_is_away_alone_there_is_no_book() {
    let year = Year::new();
    let mut asked = asked();
    (asked.order.from, asked.order.to) = (date(2, 1), date(2, 28));
    let id = year.reviews().compose(&year.sources(), asked).unwrap();
    let before = stored(&year, id);
    year.unplug();
    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    let failed = Progress::Unfinished(core_book::Why::Failed);
    assert_eq!(stage, ReviewStage::Book(failed));
    assert!(remarks.iter().any(|told| told == TOLD), "{remarks:?}");
    assert!(stored(&year, id) == before);
    year.plug_in();
}

#[test]
fn a_day_whose_tour_stands_out_says_so() {
    let year = Year::new();
    let id = year.changed();
    let asked = asked();
    let gathered = year.sources();
    let mut gathered = gathered
        .gather(year.scope(), &asked, &year.s.place.dir)
        .unwrap();
    let hike = year.hikes[0];
    let tours = &mut gathered.input.tours;
    let tour = tours.iter_mut().find(|tour| tour.id == hike).unwrap();
    tour.standing = Standing::LeftOut;
    for photo in &mut gathered.input.photos {
        if photo.from == PhotoFrom::Tour(hike) {
            photo.from = PhotoFrom::None;
        }
    }
    let list = forms::list(stored(&year, id), &gathered, &asked.order);
    let september = &list.chapters[SEPTEMBER];
    assert_eq!(september.values, "3 Touren · 13,3 km · 600 Hm");
    let day = &september.days[0];
    assert_eq!((&*day.name, &*day.values), ("Wanderung", "fällt auf"));
    assert_eq!((day.photos, &day.tours[..]), (3, &[hike][..]));
    assert_eq!(list.suspects, 1);
}
