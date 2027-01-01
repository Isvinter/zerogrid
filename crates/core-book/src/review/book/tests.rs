use super::*;
use crate::review::coarse;
use crate::review::testing::order;
use crate::when::LocalTime;

pub(in crate::review) const WIDE: (u32, u32) = (400, 300);
pub(in crate::review) const TALL: (u32, u32) = (300, 400);

pub(in crate::review) fn photo((width, height): (u32, u32)) -> CalendarPhoto {
    CalendarPhoto {
        taken: Some(LocalTime(1_785_000_000_000)),
        width,
        height,
        middle: 0.5,
        faces: vec![[0.4, 0.3, 0.2, 0.2]],
        weight: 0.5,
        crop: None,
        months: vec![0],
        tones: Vec::new(),
    }
}

impl Review {
    pub(in crate::review) fn add(&mut self, size: (u32, u32)) -> Uuid {
        let id = Uuid::from_u128(1000 + self.photos.len() as u128);
        self.photos.insert(id, photo(size));
        id
    }

    /// A page with photos for a cut, landscape and portrait in turn.
    pub(in crate::review) fn page(&mut self, cut: Cut) -> PhotoPage {
        let sizes = (0..cut.count()).map(|at| if at % 2 == 0 { WIDE } else { TALL });
        let photos = sizes.map(|size| Some(self.add(size))).collect();
        PhotoPage {
            cut,
            photos,
            date: "3. August".into(),
            place: "Geheimtal".into(),
            values: "42 km · 1.230 Hm".into(),
            cut_picked: false,
            own_place: None,
            made_as: MadeAs::Unknown,
        }
    }
}

fn best(value: &str, date: &str) -> Option<Best> {
    Some(Best {
        value: value.into(),
        date: date.into(),
    })
}

pub(in crate::review) fn numbers_page() -> NumbersPage {
    let figure = |value: &str, what: &str| (value.to_owned(), what.to_owned());
    let row = |name: &str, count: &str, far: &str, up: &str| SportLine {
        name: name.into(),
        count: count.into(),
        far: far.into(),
        up: up.into(),
    };
    NumbersPage {
        photo: None,
        figures: vec![
            figure("142", "Touren aufgezeichnet"),
            figure("3.204", "Kilometer aufgezeichnet"),
            figure("61.230", "Höhenmeter aufgezeichnet"),
            figure("118", "Tage aufgezeichnet"),
        ],
        rows: vec![
            row("Radfahren", "84 Touren", "2.410 km", "21.300 Hm"),
            row("Wandern", "31 Touren", "402 km", "24.810 Hm"),
            row("Longboard", "19 Touren", "262 km", "310 Hm"),
            row("Skitouren", "8 Touren", "98,4 km", "9.870 Hm"),
            row("Fliegen", "12 Flüge", "über 4:35 h", ""),
        ],
        unrecorded: "Dazu kommen 20 Tage draußen ohne Aufzeichnung.".into(),
    }
}

pub(in crate::review) fn closing_page() -> ClosingPage {
    let months = [
        ("Januar", 0.0),
        ("Februar", 12.0),
        ("März", 48.0),
        ("April", 61.0),
        ("Mai", 90.5),
        ("Juni", 124.0),
        ("Juli", 80.0),
        ("August", 0.0),
        ("September", 102.0),
        ("Oktober", 34.0),
        ("November", 9.0),
        ("Dezember", 0.3),
    ];
    let month = |(name, km): (&str, f32)| MonthBar {
        name: name.into(),
        value: crate::review::german::distance(f64::from(km) * 1000.0).unwrap_or_default(),
        share: km / 124.0,
    };
    let line = |name: &str, far: &str, up: &str| MostLine {
        name: name.into(),
        far: best(far, "3. August"),
        up: best(up, "12. September").filter(|_| !up.is_empty()),
    };
    ClosingPage {
        between: Some(BetweenBars {
            total: "61 Touren · 561 km · 2 Flüge".into(),
            months: months.map(month).to_vec(),
        }),
        most: vec![
            line("Radfahren", "184 km", "1.210 Hm"),
            line("Wandern", "24,3 km", "1.820 Hm"),
            line("Longboard", "31 km", ""),
            line("Skitouren", "16,2 km", "1.640 Hm"),
        ],
        others: vec![
            (
                "Höchster Punkt".into(),
                best("3.012 m", "3. August").unwrap(),
            ),
            ("Längster Flug".into(), best("1:12 h", "9. Juni").unwrap()),
        ],
    }
}

/// With all kinds of pages: a journey by bike with every cut, a chapter that begins
/// with a portrait, one without a photo, and a month.
pub(in crate::review) fn sample(kind: ReviewKind) -> Review {
    let mut review = Review {
        version: REVIEW_VERSION,
        id: Uuid::from_u128(7),
        order: order(kind),
        cover: CoverPage {
            photo: None,
            title: "2030".into(),
            below: "Unterwegs".into(),
            colour: [36, 60, 87],
            picked: false,
        },
        numbers: numbers_page(),
        map: None,
        chapters: Vec::new(),
        closing: closing_page(),
        photos: BTreeMap::new(),
        hidden: BTreeSet::new(),
    };
    review.cover.photo = Some(review.add(WIDE));
    review.numbers.photo = Some(review.add(TALL));
    let journey = ReviewChapter {
        number: 0,
        title: "Mit dem Rad ans Meer".into(),
        when: "3. – 8. August".into(),
        text: "Sechs Tage am Fluss entlang bis dorthin, wo er aufhört. Am zweiten Tag kam \
               der Wind von vorn, danach nur noch von der Seite. Am Hafen gab es Eis."
            .into(),
        values: "6 Touren · 312 km · 2.140 Hm".into(),
        colour: [30, 70, 80],
        opener: Some(review.add(WIDE)),
        way: vec![
            vec![[0.0, 0.0], [0.2, 0.15], [0.35, 0.1], [0.5, 0.3]],
            vec![[0.5, 0.3], [0.7, 0.25], [0.8, 0.5], [1.0, 0.6]],
        ],
        pages: (1..=4)
            .flat_map(Cut::of)
            .map(|cut| review.page(*cut))
            .collect(),
        ..ReviewChapter::default()
    };
    let group = ReviewChapter {
        title: "Auf Ski".into(),
        when: "10. – 24. Januar".into(),
        text: "Drei Wochenenden im Schnee.".into(),
        colour: [80, 40, 50],
        opener: Some(review.add(TALL)),
        pages: vec![review.page(Cut::Halves)],
        ..ReviewChapter::default()
    };
    let bare = ReviewChapter {
        title: "Klettern".into(),
        colour: [50, 60, 40],
        ..ReviewChapter::default()
    };
    let month = ReviewChapter {
        title: "September".into(),
        colour: [70, 50, 30],
        pages: vec![review.page(Cut::TwoRight), review.page(Cut::One)],
        month: true,
        ..ReviewChapter::default()
    };
    review.chapters = vec![journey, group, bare, month];
    review
}

fn chapters_of_sample() -> Vec<ReviewPage> {
    use ReviewPage::{Opener, Photos};
    let journey = (0..10).map(|page| Photos(0, page));
    let others = [
        Opener(1),
        Photos(1, 0),
        Opener(2),
        Photos(3, 0),
        Photos(3, 1),
    ];
    [Opener(0)]
        .into_iter()
        .chain(journey)
        .chain(others)
        .collect()
}

#[test]
fn the_pages_of_each_kind_are_in_their_order() {
    use ReviewPage::{Closing, Cover, Numbers};
    let all = [vec![Cover, Numbers], chapters_of_sample(), vec![Closing]].concat();
    for kind in [ReviewKind::Outdoor, ReviewKind::Mixed] {
        assert_eq!(sample(kind).pages(), all, "{kind:?}");
    }
    // The family is not counted.
    let family = [vec![Cover], chapters_of_sample()].concat();
    assert_eq!(sample(ReviewKind::Family).pages(), family);
}

#[test]
fn there_is_no_page_without_content() {
    let mut review = sample(ReviewKind::Outdoor);
    review.chapters.clear();
    assert_eq!(review.pages().len(), 3);
    // A sentence and a photo alone make no page of numbers.
    review.numbers.figures.clear();
    review.numbers.rows.clear();
    review.closing.between = None;
    review.closing.most.clear();
    assert_eq!(review.pages(), [ReviewPage::Cover, ReviewPage::Closing]);
    review.closing.others.clear();
    assert_eq!(review.pages(), [ReviewPage::Cover]);
    // Nor does a sum without bars.
    review.closing.between = Some(BetweenBars {
        total: "1 Flug".into(),
        months: Vec::new(),
    });
    assert_eq!(review.pages(), [ReviewPage::Cover]);
}

#[test]
fn a_page_that_lost_its_photos_is_shown_but_not_printed() {
    let mut review = sample(ReviewKind::Family);
    review.chapters.drain(..3);
    review.chapters[0].pages[0].photos = vec![None, None];
    let [empty, left] = [0, 1].map(|page| ReviewPage::Photos(0, page));
    assert_eq!(review.pages(), [ReviewPage::Cover, empty, left]);
    assert_eq!(review.printed(), [ReviewPage::Cover, left]);
    assert_eq!(blank_pages(&review), 2);
    // Its name is the same before and after.
    assert_eq!(review.page_name(left), "Kapitel 1, Fotoseite 2");
    // What is missing there is too coarse for nobody.
    assert!(coarse(&review).iter().all(|(page, _)| *page != empty));
    // One of several may be missing.
    let two = review.page(Cut::Halves);
    review.chapters[0].pages[0] = two;
    review.chapters[0].pages[0].photos[0] = None;
    assert_eq!(review.printed(), review.pages());
}

#[test]
fn a_hidden_page_is_not_there_but_can_come_back() {
    use ReviewPage::{Closing, Numbers};
    let mut review = sample(ReviewKind::Mixed);
    let all = review.pages();
    assert_eq!(review.optional_pages(), [Numbers, Closing]);
    review.hidden = [Numbers, ReviewPage::Map, Closing].into();
    let left: Vec<ReviewPage> = all
        .iter()
        .copied()
        .filter(|page| ![Numbers, Closing].contains(page))
        .collect();
    assert_eq!(review.pages(), left);
    assert_eq!(review.printed(), left);
    // It is known all the same that there are some.
    assert_eq!(review.optional_pages(), [Numbers, Closing]);
    let stored = serde_json::to_string(&review).unwrap();
    assert!(serde_json::from_str::<Review>(&stored).unwrap() == review);
    review.hidden.clear();
    assert_eq!(review.pages(), all);
    assert_eq!(sample(ReviewKind::Family).optional_pages(), []);
}

#[test]
fn every_page_has_a_name_that_no_other_one_has() {
    let mut review = sample(ReviewKind::Mixed);
    review.chapters.drain(1..3);
    let chapter = &mut review.chapters[0];
    chapter.pages.truncate(4);
    chapter.pages[1].made_as = MadeAs::Added(0);
    chapter.pages[2].made_as = MadeAs::Page(1);
    chapter.pages[3].made_as = MadeAs::Added(12);
    let ids = |review: &Review| -> Vec<String> {
        let pages = review.pages().into_iter();
        pages.map(|page| review.page_id(page).unwrap()).collect()
    };
    // One without a number is that at its own place. A month has no opener.
    let of_chapters = ["c0", "c0-p0", "c0-a0", "c0-p1", "c0-a12", "c1-p0", "c1-p1"];
    let all = [&["cover", "numbers"][..], &of_chapters, &["closing"]].concat();
    assert_eq!(ids(&review), all);
    // Also of a page that is hidden, but of none there is not.
    review.hidden.insert(ReviewPage::Numbers);
    let id = |page| review.page_id(page);
    assert_eq!(id(ReviewPage::Numbers).as_deref(), Some("numbers"));
    for page in [
        ReviewPage::Map,
        ReviewPage::Opener(1),
        ReviewPage::Opener(2),
        ReviewPage::Photos(0, 4),
        ReviewPage::Photos(2, 0),
    ] {
        assert_eq!(id(page), None, "{page:?}");
    }
    review.order.kind = ReviewKind::Family;
    assert_eq!(review.page_id(ReviewPage::Numbers), None);
}

/// As the third stage wrote them.
#[test]
fn a_review_stored_without_what_can_be_changed_is_read() {
    let review = sample(ReviewKind::Outdoor);
    let mut stored = serde_json::to_value(&review).unwrap();
    let forget = |of: &mut serde_json::Value, names: &[&str]| {
        for name in names {
            assert!(of.as_object_mut().unwrap().remove(*name).is_some());
        }
    };
    forget(&mut stored, &["hidden"]);
    forget(&mut stored["cover"], &["picked"]);
    for chapter in stored["chapters"].as_array_mut().unwrap() {
        forget(chapter, &["own_title", "own_text", "picked"]);
        for page in chapter["pages"].as_array_mut().unwrap() {
            forget(page, &["cut_picked", "own_place", "made_as"]);
        }
    }
    assert!(serde_json::from_value::<Review>(stored).unwrap() == review);
}

#[test]
fn what_the_user_wrote_goes_first() {
    let mut review = sample(ReviewKind::Mixed);
    let chapter = &mut review.chapters[0];
    assert_eq!(chapter.shown_title(), "Mit dem Rad ans Meer");
    assert!(chapter.shown_text().starts_with("Sechs Tage"));
    assert_eq!(chapter.pages[0].shown_place(), "Geheimtal");
    chapter.own_title = Some("Ans Geheimmeer".into());
    chapter.own_text = Some(String::new());
    chapter.pages[0].own_place = Some(String::new());
    assert_eq!(chapter.shown_title(), "Ans Geheimmeer");
    assert_eq!(
        (chapter.shown_text(), chapter.pages[0].shown_place()),
        ("", "")
    );
    assert!(!format!("{review:?}").contains("Geheim"));
}

#[test]
fn a_print_is_filled_up_to_four_pages() {
    let mut review = sample(ReviewKind::Outdoor);
    review.chapters.truncate(1);
    review.closing = ClosingPage::default();
    for (pages, blanks) in [(0, 1), (1, 0), (2, 3), (3, 2), (4, 1), (5, 0)] {
        review.chapters[0].pages.truncate(5);
        while review.chapters[0].pages.len() > pages {
            review.chapters[0].pages.pop();
        }
        while review.chapters[0].pages.len() < pages {
            let page = review.page(Cut::One);
            review.chapters[0].pages.push(page);
        }
        assert_eq!(review.printed().len(), 3 + pages);
        assert_eq!(blank_pages(&review), blanks, "{pages}");
    }
}

#[test]
fn photos_lie_where_the_design_says() {
    let review = sample(ReviewKind::Outdoor);
    let widths = |page| -> Vec<f32> {
        let fields = review.fields_on(page).into_iter();
        fields.map(|(field, _)| field.w).collect()
    };
    assert_eq!(widths(ReviewPage::Cover), [205.0]);
    assert_eq!(widths(ReviewPage::Numbers), [118.0]);
    assert_eq!(widths(ReviewPage::Opener(0)), [197.0]);
    assert_eq!(widths(ReviewPage::Opener(1)), [150.0]);
    assert_eq!(widths(ReviewPage::Opener(2)), [0.0; 0]);
    assert_eq!(widths(ReviewPage::Closing), [0.0; 0]);
    for (at, cut) in (1..=4).flat_map(Cut::of).enumerate() {
        let on_page = review.fields_on(ReviewPage::Photos(0, at));
        assert_eq!(on_page.len(), cut.count());
        let lowest = on_page.iter().map(|(field, _)| field.y + field.h);
        assert!((lowest.fold(0.0, f32::max) - 186.0).abs() < 0.001);
    }
    for page in [
        ReviewPage::Opener(9),
        ReviewPage::Photos(0, 99),
        ReviewPage::Photos(9, 0),
    ] {
        assert!(review.fields_on(page).is_empty());
    }
    let mut portrait = review.clone();
    portrait.cover.photo = portrait.numbers.photo;
    assert_eq!(portrait.fields_on(ReviewPage::Cover)[0].0.w, 157.5);
}

#[test]
fn a_review_is_stored_and_tells_nothing_private() {
    let review = sample(ReviewKind::Mixed);
    let stored = serde_json::to_string(&review).unwrap();
    assert!(serde_json::from_str::<Review>(&stored).unwrap() == review);
    assert!(stored.contains(r#""version":1"#));
    let told = format!("{review:?} {:?}", review.closing.between);
    let private = [
        "Meer",
        "August",
        "Geheim",
        "2030",
        "Unterwegs",
        "Wind",
        "312",
        "3.204",
        "20 Tage",
        "184",
        "Ski",
        "September",
        "3.012",
    ];
    for word in private {
        assert!(!told.contains(word), "{word}: {told}");
    }
    assert_eq!(
        review.page_name(ReviewPage::Photos(1, 0)),
        "Kapitel 2, Fotoseite 1"
    );
}

#[test]
fn photos_too_coarse_for_a_print_are_told_with_their_page() {
    let mut review = sample(ReviewKind::Mixed);
    assert_eq!(coarse(&review).len(), printed(&review));
    for photo in review.photos.values_mut() {
        (photo.width, photo.height) = (9 * photo.width, 9 * photo.height);
    }
    assert_eq!(coarse(&review), []);
    // 157.5 mm of an upright one at 150 dpi are 930 pixels.
    review.cover.photo = Some(review.add((1200, 1600)));
    assert_eq!(coarse(&review), []);
    let id = review.add((900, 1200));
    review.cover.photo = Some(id);
    let [(page, dpi)] = coarse(&review)[..] else {
        panic!()
    };
    assert_eq!(page, ReviewPage::Cover);
    assert!((130..150).contains(&dpi), "{dpi}");
    // One that is only kept to change for is on no page.
    review.cover.photo = None;
    assert_eq!(coarse(&review), []);
}

fn printed(review: &Review) -> usize {
    let pages = review.printed().into_iter();
    let fields = pages.flat_map(|page| review.fields_on(page));
    fields.filter(|(_, photo)| photo.is_some()).count()
}
