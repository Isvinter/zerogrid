use super::*;
use crate::review::marks::ink_of;

fn rows(count: usize) -> Vec<(String, [u8; 3])> {
    let names = [
        "Radfahren",
        "Wandern",
        "Skitouren",
        "Longboard",
        "Fliegen",
        "Ohne Aufzeichnung",
    ];
    let inks = [ink_of(core_track::Activity::Bike); 5];
    let inks = inks.into_iter().chain([DOT]);
    let rows = names.into_iter().zip(inks).take(count);
    rows.map(|(name, ink)| (name.to_owned(), ink)).collect()
}

fn texts(sheet: &Sheet) -> Vec<&str> {
    let names = sheet.names.iter();
    names.map(|name| name.parts[0].text.as_str()).collect()
}

#[test]
fn the_legend_is_as_large_as_what_it_says() {
    assert_eq!(legend_size(&[], 0), None);
    let place = |(w, h)| Rect {
        x: 8.0,
        y: 8.0,
        w,
        h,
    };
    for (count, elsewhere, last) in [
        (1, 0, "Radfahren"),
        (6, 0, "Ohne Aufzeichnung"),
        (6, 1, "und 1 Tag anderswo"),
        (2, 3, "und 3 Tage anderswo"),
        (0, 3, "3 Tage anderswo"),
    ] {
        let size = legend_size(&rows(count), elsewhere).unwrap();
        let sheet = legend(place(size), &rows(count), elsewhere);
        assert_eq!(texts(&sheet).last(), Some(&last));
        assert_eq!(texts(&sheet).len(), count + usize::from(elsewhere > 0));
        for name in &sheet.names {
            let right = name.x + LABEL * width(&name.parts[0].text, false);
            assert!(right <= size.0 - PAD + 0.01, "{last}");
            assert!(name.y <= size.1 - PAD + 0.01, "{last}");
        }
        assert_eq!(sheet.dots.len(), usize::from(count == 6));
        // It never gets as large as a window.
        assert!(size.0 < 74.0 && size.1 < 70.0);
    }
}

#[test]
fn the_credit_is_small_and_in_one_line() {
    let page = |credit: &str| MapPage {
        main: MapView {
            name: String::new(),
            relief: None,
            lines: Vec::new(),
            dots: Vec::new(),
            labels: Vec::new(),
        },
        insets: Vec::new(),
        legend: None,
        elsewhere: 0,
        credit: Some(credit.to_owned()),
    };
    let sheets = sheets(&page("© Karte\u{200b} · Höhen: Amt"));
    let line = sheets[0].credit.as_ref().unwrap();
    let part = &line.parts[0];
    // 5.5 pt.
    assert_eq!(
        (part.text.as_str(), part.size),
        ("© Karte · Höhen: Amt", 1.94)
    );
    let many = super::sheets(&page(&"© Karte und Höhen · ".repeat(16)));
    let part = &many[0].credit.as_ref().unwrap().parts[0];
    assert!(part.size < 1.94 && !part.text.ends_with('…'));
    assert!(part.size * width(&part.text, false) <= 281.0);
    assert!(super::sheets(&page(" "))[0].credit.is_none());
}

#[test]
fn a_recording_all_in_one_place_is_a_spot() {
    let view = MapView {
        name: String::new(),
        relief: None,
        lines: vec![
            ([1, 2, 3], vec![[5.0, 6.0], [5.0, 6.0]]),
            ([1, 2, 3], vec![[5.0, 6.0], [7.0, 6.0]]),
            ([1, 2, 3], Vec::new()),
        ],
        dots: vec![[9.0, 9.0]],
        labels: vec![([1.0, 2.0], "Ort".into())],
    };
    let sheet = sheet(&view, wider(&PAGE, BLEED), BLEED);
    assert_eq!((sheet.ways.len(), sheet.dots.len()), (1, 2));
    // From the corner of the bleed.
    assert_eq!((sheet.dots[0].x, sheet.dots[0].y), (8.0, 9.0));
    assert_eq!(sheet.dots[1].ink, "#e08a00");
    assert_eq!((sheet.names[0].x, sheet.names[0].y), (4.0, 5.0));
}
