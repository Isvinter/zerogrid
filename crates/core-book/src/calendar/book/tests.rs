use super::*;
use crate::calendar::{Land, OwnKind};

pub(crate) const COLOUR: [u8; 3] = [0x24, 0x3c, 0x57];

pub(crate) fn photo((width, height): (u32, u32), faces: &[[f32; 4]]) -> CalendarPhoto {
    CalendarPhoto {
        taken: Some(LocalTime(1_785_000_000_000)),
        width,
        height,
        middle: 0.5,
        faces: faces.to_vec(),
        weight: 0.5,
        crop: None,
        months: vec![0],
        tones: Vec::new(),
    }
}

pub(crate) fn birthday(id: u128, name: &str, (month, day): (u8, u8)) -> OwnDay {
    OwnDay {
        id: Uuid::from_u128(id),
        text: name.to_owned(),
        month,
        day,
        kind: OwnKind::Birthday { born: None },
    }
}

/// Twelve sheets with an empty field each.
pub(crate) fn empty(first: (i32, u8)) -> Calendar {
    let sheet = MonthSheet {
        cut: Cut::One,
        cut_picked: false,
        photos: vec![None],
        colour: COLOUR,
        picked: false,
        from: vec![None],
    };
    Calendar {
        version: CALENDAR_VERSION,
        id: Uuid::from_u128(7),
        first,
        title: year_title(first),
        below: "Unser Jahr".to_owned(),
        cover: CoverSheet {
            photo: None,
            colour: COLOUR,
            picked: false,
        },
        sheets: vec![sheet; 12],
        photos: BTreeMap::new(),
        holidays: Holidays {
            land: Some(Land::Bayern),
            regional: BTreeSet::new(),
        },
        own: Vec::new(),
        hidden: BTreeSet::new(),
    }
}

impl Calendar {
    /// Puts photos on a sheet and says their ids, which go on from those there
    /// are.
    pub(crate) fn put(&mut self, sheet: usize, cut: Cut, photos: Vec<CalendarPhoto>) -> Vec<Uuid> {
        let ids: Vec<Uuid> = photos.into_iter().map(|photo| self.add(photo)).collect();
        self.sheets[sheet].cut = cut;
        self.sheets[sheet].from = vec![None; ids.len()];
        self.sheets[sheet].photos = ids.iter().copied().map(Some).collect();
        ids
    }

    pub(crate) fn add(&mut self, photo: CalendarPhoto) -> Uuid {
        let id = Uuid::from_u128(1000 + self.photos.len() as u128);
        self.photos.insert(id, photo);
        id
    }
}

#[test]
fn a_calendar_goes_over_the_turn_of_the_year() {
    let calendar = empty((2027, 7));
    let months: Vec<_> = (0..12).map(|sheet| calendar.month(sheet)).collect();
    assert_eq!(months[0], (2027, 7));
    assert_eq!(months[5..7], [(2027, 12), (2028, 1)]);
    assert_eq!(months[11], (2028, 6));
    assert_eq!(calendar.month_and_year(8), ("März", 2028));
    // The leap year, and Easter of the second year.
    let february = calendar.days(7);
    assert_eq!((february.year, february.days.len()), (2028, 29));
    assert!(calendar.days(9).entries.iter().any(|e| e.day == 16));
    assert_eq!(empty((2028, 1)).month(11), (2028, 12));
}

#[test]
fn an_own_day_is_that_of_the_year_of_its_sheet() {
    let mut calendar = empty((2027, 7));
    let born = Some(2025);
    let mut emma = birthday(1, "Emma", (2, 3));
    emma.kind = OwnKind::Birthday { born };
    let mut once = birthday(2, "Umzug", (2, 4));
    once.kind = OwnKind::Once(2028);
    calendar.own = vec![emma, once];
    let texts = |calendar: &Calendar| -> Vec<String> {
        let entries = calendar.days(7).entries.into_iter();
        entries.map(|entry| entry.text).collect()
    };
    assert_eq!(texts(&calendar), ["Emma wird 3", "Umzug"]);
    calendar.hidden = [Uuid::from_u128(1)].into();
    assert_eq!(texts(&calendar), ["Umzug"]);
}

#[test]
fn the_title_names_both_years() {
    for (first, title) in [
        ((2028, 1), "2028"),
        ((2027, 7), "2027/28"),
        ((2027, 12), "2027/28"),
        ((2099, 2), "2099/00"),
        ((2008, 2), "2008/09"),
    ] {
        assert_eq!(year_title(first), title);
    }
}

#[test]
fn a_page_tells_its_fields_and_what_is_in_them() {
    let mut calendar = empty((2028, 1));
    let wide = photo((400, 300), &[]);
    let ids = calendar.put(2, Cut::TwoRight, vec![wide.clone(), wide.clone()]);
    let on = page_fields(&calendar, Page::Month(2));
    let places: Vec<Rect> = on.iter().map(|(place, _)| *place).collect();
    assert_eq!(places, fields(Cut::TwoRight));
    // The list of the photos may be shorter than that of the fields.
    let there: Vec<_> = on.iter().map(|(_, id)| *id).collect();
    assert_eq!(there, [Some(ids[0]), Some(ids[1]), None]);
    assert_eq!(page_fields(&calendar, Page::Month(12)), []);

    let on_cover = |calendar: &Calendar| page_fields(calendar, Page::Cover);
    assert_eq!(on_cover(&calendar), [(cover_field(true), None)]);
    let tall = calendar.add(photo((300, 400), &[]));
    for (id, portrait) in [(ids[0], false), (tall, true)] {
        calendar.cover.photo = Some(id);
        assert_eq!(on_cover(&calendar), [(cover_field(portrait), Some(id))]);
    }
}

#[test]
fn coarse_photos_are_told_with_their_sheet() {
    let mut calendar = empty((2028, 1));
    // 297 mm at 150 dpi are 1754 px; the field is wider than 4 : 3.
    calendar.put(3, Cut::One, vec![photo((1754, 1316), &[])]);
    calendar.put(4, Cut::One, vec![photo((1740, 1305), &[])]);
    let small = photo((700, 525), &[]);
    calendar.put(5, Cut::Halves, vec![photo((3600, 2700), &[]), small]);
    calendar.cover.photo = calendar.sheets[5].photos[1];
    // On the cover it is cut to a narrower part.
    let expected = [
        (Page::Cover, 64),
        (Page::Month(4), 149),
        (Page::Month(5), 79),
    ];
    assert_eq!(coarse(&calendar), expected);
}

#[test]
fn a_calendar_is_read_as_it_was_written() {
    let mut calendar = empty((2027, 7));
    calendar.put(
        0,
        Cut::One,
        vec![photo((400, 300), &[[0.1, 0.2, 0.3, 0.4]])],
    );
    calendar.own.push(birthday(1, "Emma", (8, 21)));
    calendar.hidden.insert(Uuid::from_u128(1));
    let stored = serde_json::to_string(&calendar).unwrap();
    assert_eq!(serde_json::from_str::<Calendar>(&stored).unwrap(), calendar);
    let page = |page| serde_json::to_string(&page).unwrap();
    assert_eq!(page(Page::Cover), r#""cover""#);
    assert_eq!(page(Page::Month(3)), r#"{"month":3}"#);
}

#[test]
fn debug_shows_nothing_private() {
    let mut calendar = empty((2027, 7));
    calendar.title = "Familie".to_owned();
    calendar.put(0, Cut::One, vec![photo((400, 300), &[])]);
    calendar.sheets[0].from = vec![Some((2019, 4))];
    calendar.own.push(birthday(1, "Emma", (8, 21)));
    let shown = format!("{calendar:?} {:?}", calendar.photos);
    for private in ["Familie", "Unser Jahr", "Emma", "2019", "1785"] {
        assert!(!shown.contains(private), "{private} in {shown}");
    }
}
