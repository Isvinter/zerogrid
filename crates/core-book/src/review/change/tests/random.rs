//! Whatever is done one after the other, the review stays whole and tells what is true.

use std::collections::BTreeSet;

use time::Date;

use super::*;
use crate::review::testing::{at, date, mixed};
use crate::review::{MadeAs, PhotoPage, days_line};

const SEQUENCES: u64 = 2_000;

/// The same numbers for the same seed, which is told if a test fails.
pub struct Dice {
    seed: u64,
    rolled: u64,
}

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice { seed, rolled: 0 }
    }

    pub fn below(&mut self, end: usize) -> usize {
        self.rolled += 1;
        (mixed(self.seed * 1_000 + self.rolled) % end as u64) as usize
    }

    /// Sometimes a page there is not.
    fn photos(&mut self, review: &Review) -> (usize, usize) {
        let chapter = self.below(3);
        let pages = review.chapters[chapter].pages.len();
        (chapter, self.below(pages + 1))
    }

    fn page(&mut self, review: &Review) -> ReviewPage {
        match self.below(12) {
            0 | 1 => Cover,
            2 => Numbers,
            3 => [Map, Closing][self.below(2)],
            4 | 5 => Opener(self.below(3)),
            _ => {
                let (chapter, page) = self.photos(review);
                Photos(chapter, page)
            }
        }
    }

    /// One the page could send; seldom it shows an older review.
    pub fn edit(&mut self, book: &Book) -> ReviewEdit {
        let edit = self.any_edit(&book.review);
        match self.below(12) {
            0 => edit,
            _ => book.as_seen(edit),
        }
    }

    fn any_edit(&mut self, review: &Review) -> ReviewEdit {
        let ((chapter, page), field) = (self.photos(review), self.below(4));
        let known = self.below(review.photos.len());
        let known = *review.photos.keys().nth(known).unwrap();
        let text = (field > 0).then(|| ["", "Neu", "Anders"][field - 1].to_owned());
        match self.below(28) {
            0 => ReviewEdit::Title(text.unwrap_or_default()),
            1 => ReviewEdit::Below(text.unwrap_or_default()),
            2 => ReviewEdit::ChapterTitle {
                chapter,
                title: text,
            },
            3 => ReviewEdit::ChapterText { chapter, text },
            4 => ReviewEdit::Place {
                chapter,
                page,
                place: text,
            },
            5..=12 => match self.page(review) {
                at @ Photos(..) => put(at, field, known),
                at => put(at, 0, known),
            },
            13 | 14 => out(chapter, page, field),
            15 => ReviewEdit::Crop {
                photo: known,
                crop: (field > 0).then_some(Crop {
                    x: 0.3,
                    y: 0.25 * field as f32,
                }),
            },
            16 | 17 => count(chapter, page, field + 1),
            18 => ReviewEdit::NextCut { chapter, page },
            19 => ReviewEdit::NextColour {
                page: self.page(review),
            },
            20 => ReviewEdit::RemovePage { chapter, page },
            21 => insert(chapter, page.checked_sub(1)),
            22 | 23 => ReviewEdit::Hide {
                page: [Numbers, Map, Closing][self.below(3)],
                hidden: self.below(2) == 0,
            },
            _ => back(self.page(review)),
        }
    }
}

/// The book with photos the user found: on a day of the journey, long ago, and without a
/// time. Of some its pages have no number yet, as of one that was made before there were any.
fn any_book(dice: &mut Dice) -> Book {
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let mut book = book_of(kinds[dice.below(3)]);
    let is_old = dice.below(3) == 0;
    for review in [&mut book.review, &mut book.proposed] {
        let pages = review.chapters.iter_mut().flat_map(|c| &mut c.pages);
        for page in pages.filter(|_| is_old) {
            page.made_as = MadeAs::Unknown;
        }
    }
    let long_ago = Date::from_calendar_date(2019, time::Month::May, 12).unwrap();
    for (id, day) in [(1, Some(date(8, 5))), (2, Some(long_ago)), (3, None)] {
        let photo = crate::calendar::CalendarPhoto {
            taken: day.map(|day| at(day, 700)),
            months: Vec::new(),
            ..known(8, 5, 1, 0)
        };
        book.review.photos.insert(Uuid::from_u128(id), photo);
    }
    book
}

/// Every field of it, also on hidden pages.
fn all_fields(review: &Review) -> Vec<Uuid> {
    let beside = [review.cover.photo, review.numbers.photo];
    let chapters = review.chapters.iter().flat_map(|chapter| {
        let pages = chapter.pages.iter().flat_map(|page| &page.photos);
        pages.chain([&chapter.opener]).copied()
    });
    beside.into_iter().chain(chapters).flatten().collect()
}

/// Nothing stands twice, every field is there, and every page tells of its own photos.
pub fn check(book: &Book) {
    let review = &book.review;
    let mut seen = BTreeSet::new();
    for photo in all_fields(review) {
        assert!(seen.insert(photo), "a photo stands twice");
        assert!(review.photos.contains_key(&photo), "an unknown photo");
    }
    let first = &book.proposed.photos;
    assert!(first.keys().all(|id| review.photos.contains_key(id)));
    for (at, chapter) in review.chapters.iter().enumerate() {
        for page in &chapter.pages {
            assert_eq!(page.photos.len(), page.cut.count());
            assert_eq!(page.date, date_of(review, page));
            if !page.has_photo() {
                assert_eq!((&*page.place, &*page.values), ("", ""));
            }
        }
        let values = chapter.pages.iter().map(|page| &page.values);
        assert!(values.eq(&values_of(review, at)), "the values are not true");
    }
    let pages = review.pages();
    let printed = review.printed();
    assert!(printed.iter().all(|page| pages.contains(page)));
    assert!(review.hidden.iter().all(|page| !pages.contains(page)));
}

/// Reckoned another way than the strips are: from the numbers of the photos.
fn date_of(review: &Review, page: &PhotoPage) -> String {
    let taken = page.photos.iter().flatten();
    let days = taken.filter_map(|id| Some(review.photos[id].taken?.date()));
    let days: Vec<Date> = days.collect();
    let line = days_line(days.iter().copied());
    let years: BTreeSet<i32> = days.iter().map(|day| day.year()).collect();
    match (years.contains(&2019), years.len()) {
        (true, 1) => format!("{line} 2019"),
        // Over the years a line has them already.
        _ => line,
    }
}

/// What was recorded in the chapters of [`finished`]: the month, the first and the last
/// day, and the kilometres, metres of ascent and flights.
const RECORDED: [(u8, u8, u8, [u32; 3]); 7] = [
    (2, 10, 12, [30, 900, 0]),
    (2, 20, 20, [8, 1_050, 0]),
    (2, 21, 21, [0, 0, 1]),
    (8, 3, 3, [30, 0, 0]),
    (8, 4, 4, [40, 0, 0]),
    (8, 5, 5, [50, 0, 0]),
    (8, 6, 6, [60, 0, 0]),
];
/// The month of each chapter and the days it tells of. None is in two of them.
const DAYS: [(u8, &[u8]); 3] = [(2, &[10, 12, 20, 21]), (8, &[3, 4, 5, 6]), (9, &[2, 9, 16])];

/// The values of each page of a chapter, from the lists above and the photos alone: day by
/// day, as a reader with a diary would look whether they are true.
fn values_of(review: &Review, chapter: usize) -> Vec<String> {
    let (month, days) = DAYS[chapter];
    let of_chapter: Vec<Date> = days.iter().map(|day| date(month, *day)).collect();
    let mut left = RECORDED.to_vec();
    let pages = review.chapters[chapter].pages.iter().map(|page| {
        let photos = page.photos.iter().flatten();
        let dates = photos.filter_map(|id| Some(review.photos[id].taken?.date()));
        let dates: BTreeSet<Date> = dates.collect();
        // The ends of what is printed have to be days of the chapter.
        let ends = [dates.first(), dates.last()];
        let is_told = ends
            .iter()
            .all(|end| end.is_some_and(|end| of_chapter.contains(end)));
        if review.order.kind == ReviewKind::Family || !is_told {
            return String::new();
        }
        let (mut day, last) = (*ends[0].unwrap(), *ends[1].unwrap());
        let mut read = BTreeSet::from([day]);
        while day < last {
            day = day.next_day().unwrap();
            read.insert(day);
        }
        let mut sums = [0; 3];
        left.retain(|(month, first, last, amounts)| {
            let is_here = (*first..=*last).all(|day| read.contains(&date(*month, day)));
            if is_here {
                sums = [0, 1, 2].map(|at| sums[at] + amounts[at]);
            }
            !is_here
        });
        let ascent = match sums[1] {
            up @ 1_000.. => format!("{}.{:03} Hm", up / 1_000, up % 1_000),
            up => format!("{up} Hm"),
        };
        let parts = [
            format!("{} km", sums[0]),
            ascent,
            "1 Flug, 0:30 h".to_owned(),
        ];
        let parts = parts.into_iter().zip(sums).filter(|(_, sum)| *sum > 0);
        parts.map(|(part, _)| part).collect::<Vec<_>>().join(" · ")
    });
    pages.collect()
}

/// A cut of the user's changes only with the number of photos, or if they want it.
fn keeps_what_was_chosen(before: &Review, now: &Review, edit: &ReviewEdit) {
    if matches!(edit, ReviewEdit::AsProposed { .. }) {
        return;
    }
    let colours = |review: &Review| -> Vec<([u8; 3], bool)> {
        let chapters = review.chapters.iter().map(|c| (c.colour, c.picked));
        let cover = (review.cover.colour, review.cover.picked);
        [cover].into_iter().chain(chapters).collect()
    };
    for (before, now) in colours(before).into_iter().zip(colours(now)) {
        let is_meant = matches!(edit, ReviewEdit::NextColour { .. });
        assert!(!before.1 || before == now || is_meant, "{edit:?}");
    }
    if matches!(edit, ReviewEdit::NextCut { .. }) {
        return;
    }
    for (before, now) in before.chapters.iter().zip(&now.chapters) {
        for page in before.pages.iter().filter(|page| page.cut_picked) {
            let same = now.pages.iter().find(|other| other.made_as == page.made_as);
            if let Some(other) = same.filter(|other| other.photos.len() == page.photos.len()) {
                assert_eq!((other.cut, other.cut_picked), (page.cut, true), "{edit:?}");
            }
        }
    }
}

/// The names of all pages, also of hidden ones.
fn names(review: &Review) -> Vec<String> {
    let mut review = review.clone();
    review.hidden.clear();
    let pages = review.pages().into_iter();
    pages.map(|page| review.page_id(page).unwrap()).collect()
}

/// No name is there twice, and only a page that comes or goes changes what names there are.
fn keeps_names(before: &Review, now: &Review, edit: &ReviewEdit) {
    let (before, mut now) = (names(before), names(now));
    let different: BTreeSet<&String> = now.iter().collect();
    assert_eq!(different.len(), now.len(), "{now:?}");
    let place = |chapter, page| format!("c{chapter}-{page}");
    match *edit {
        ReviewEdit::InsertPage { chapter, .. } => {
            let new = now.iter().position(|name| !before.contains(name)).unwrap();
            assert!(now.remove(new).starts_with(&place(chapter, "a")));
            assert_eq!(now, before);
        }
        ReviewEdit::RemovePage { chapter, .. } => {
            let gone = before.iter().filter(|name| !now.contains(name));
            let gone: Vec<&String> = gone.collect();
            assert!(matches!(&gone[..], [one] if one.starts_with(&place(chapter, ""))));
            let left = before.iter().filter(|name| **name != *gone[0]);
            assert!(left.eq(&now));
        }
        _ => assert_eq!(now, before, "{edit:?}"),
    }
}

/// What can be seen of a review but for the texts of the user.
fn without_texts(review: &Review) -> Review {
    let mut review = review.clone();
    (review.cover.title, review.cover.below) = Default::default();
    review.cover.picked = false;
    review.hidden.clear();
    review.photos.clear();
    for chapter in &mut review.chapters {
        (chapter.own_title, chapter.own_text, chapter.picked) = (None, None, false);
        for page in &mut chapter.pages {
            (page.own_place, page.cut_picked) = (None, false);
            page.made_as = MadeAs::Unknown;
        }
    }
    review
}

/// Page by page all goes back to what was made.
fn goes_back(mut book: Book) -> bool {
    for page in [Numbers, Map, Closing] {
        // What the book does not have is not hidden either.
        let _ = book.apply(ReviewEdit::Hide {
            page,
            hidden: false,
        });
    }
    let mut is_whole = true;
    for page in book.review.pages() {
        if matches!(page, Map | Closing) {
            continue;
        }
        let is_added = book.as_proposed(page).is_none();
        let done = book.apply(back(page));
        assert_eq!(done, if is_added { Err(NoProposal) } else { Ok(()) });
        check(&book);
        if !is_added {
            assert_eq!(book.as_proposed(page), Some(true), "{page:?}");
        }
        is_whole &= !is_added;
    }
    let count =
        |review: &Review| -> Vec<usize> { review.chapters.iter().map(|c| c.pages.len()).collect() };
    is_whole &= count(&book.review) == count(&book.proposed);
    if is_whole {
        assert!(without_texts(&book.review) == without_texts(&book.proposed));
        for (id, photo) in &book.proposed.photos {
            if all_fields(&book.proposed).contains(id) {
                assert!(book.review.photos[id] == *photo);
            }
        }
    }
    is_whole
}

/// How often something was changed, refused, and all came back.
fn run(seed: u64) -> [usize; 3] {
    let mut dice = Dice::new(seed);
    let mut book = any_book(&mut dice);
    let (mut done, mut refused) = (0, 0);
    for _ in 0..3 + dice.below(12) {
        let before = book.review.clone();
        let edit = dice.edit(&book);
        match book.apply(edit.clone()) {
            Err(_) => {
                refused += 1;
                assert!(book.review == before, "{edit:?}");
            }
            Ok(()) if book.review == before => {}
            Ok(()) => {
                done += 1;
                check(&book);
                keeps_what_was_chosen(&before, &book.review, &edit);
                keeps_names(&before, &book.review, &edit);
            }
        }
    }
    let is_whole = goes_back(book);
    [done, refused, usize::from(is_whole)]
}

#[test]
fn a_review_stays_whole_whatever_is_done() {
    const AT_A_TIME: u64 = 8;
    let sums: Vec<[usize; 3]> = std::thread::scope(|scope| {
        let start = |first: u64| {
            scope.spawn(move || {
                let mut sums = [0; 3];
                for seed in (first..SEQUENCES).step_by(AT_A_TIME as usize) {
                    let of_it = std::panic::catch_unwind(|| run(seed));
                    let of_it = of_it.unwrap_or_else(|_| panic!("the seed was {seed}"));
                    sums = [0, 1, 2].map(|at| sums[at] + of_it[at]);
                }
                sums
            })
        };
        let started: Vec<_> = (0..AT_A_TIME).map(start).collect();
        started
            .into_iter()
            .map(|of_it| of_it.join().unwrap())
            .collect()
    });
    let [done, refused, whole] = [0, 1, 2].map(|at| sums.iter().map(|sum| sum[at]).sum::<usize>());
    // Else the dice roll mostly what is not there.
    let enough = done > 6_000 && refused > 2_000 && whole > 800;
    assert!(enough, "{done} {refused} {whole}");
}
