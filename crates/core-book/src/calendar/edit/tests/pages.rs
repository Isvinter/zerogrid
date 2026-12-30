//! How a page looks, and how it goes back to what was made.

use super::*;

#[test]
fn the_cuts_go_round_and_each_looks_different() {
    for (sheet, count) in [(1, 2), (2, 3)] {
        let mut calendar = sample();
        let photos = all_on(&calendar, sheet);
        let next = CalendarEdit::NextCut { sheet };
        let mut seen = vec![calendar.sheets[sheet].cut];
        for _ in Cut::of(count) {
            change(&mut calendar, next.clone());
            let now = &calendar.sheets[sheet];
            assert_ne!(Some(&now.cut), seen.last());
            seen.push(now.cut);
            assert_eq!(all_on(&calendar, sheet), photos);
        }
        assert_eq!(seen.first(), seen.last());
        assert!(Cut::of(count).iter().all(|cut| seen.contains(cut)));
    }
    let mut calendar = sample();
    let only = CalendarEdit::NextCut { sheet: 0 };
    let refused = apply_calendar(&mut calendar, &sample(), only);
    assert_eq!(refused, Err(CalendarEditError::NoOther));
}

#[test]
fn a_chosen_cut_holds_until_the_photos_change() {
    let mut calendar = sample();
    change(&mut calendar, CalendarEdit::NextCut { sheet: 1 });
    let chosen = calendar.sheets[1].clone();
    let photo = on(&calendar, 1)[0].unwrap();
    let crop = Some(Crop { x: 0.4, y: 0.6 });
    change(&mut calendar, CalendarEdit::Crop { photo, crop });
    let of_other = spares(&calendar, 2)[0];
    change(&mut calendar, put(2, 0, of_other));
    let spare = spares(&calendar, 1)[0];
    change(&mut calendar, CalendarEdit::CoverPhoto(spare));
    assert!(calendar.sheets[1] == chosen);
    // Two standing ones share the sheet best in halves.
    for old in all_on(&calendar, 1) {
        let mut tall = taken(1, 21);
        (tall.width, tall.height) = (3000, 4000);
        let tall = calendar.add(tall);
        let field = calendar.place_of(old).unwrap().1;
        change(&mut calendar, put(1, field, tall));
    }
    assert_eq!(calendar.sheets[1].cut, Cut::Halves);
}

#[test]
fn a_new_cut_is_not_that_of_a_neighbour() {
    let mut calendar = sample();
    // Both would be best in halves.
    for photo in calendar.photos.values_mut() {
        (photo.width, photo.height) = (3000, 4000);
    }
    for sheet in [4, 5] {
        change(&mut calendar, CalendarEdit::Count { sheet, count: 2 });
        let new = spares(&calendar, sheet)[0];
        change(&mut calendar, put(sheet, 0, new));
    }
    let [a, b] = [4, 5].map(|sheet| calendar.sheets[sheet].cut);
    assert!(!a.alike(b), "{a:?} {b:?}");
}

#[test]
fn the_colours_go_round_and_stay_as_chosen() {
    let mut calendar = sample();
    for page in [Page::Cover, Page::Month(1)] {
        let colour = |calendar: &Calendar| match page {
            Page::Cover => calendar.cover.colour,
            Page::Month(sheet) => calendar.sheets[sheet].colour,
        };
        let all = colours_of(&calendar, page);
        let first = colour(&calendar);
        let mut seen = Vec::new();
        for _ in &all {
            let before = colour(&calendar);
            change(&mut calendar, CalendarEdit::NextColour { page });
            assert_ne!(colour(&calendar), before);
            seen.push(colour(&calendar));
        }
        assert_eq!(seen.last(), Some(&first));
        assert!(all.iter().all(|colour| seen.contains(colour)));
        rest_is_as_made(&calendar, &[]);
    }
    // February has the colour of the user, March one of its photos.
    change(
        &mut calendar,
        CalendarEdit::NextColour {
            page: Page::Month(1),
        },
    );
    let chosen = calendar.sheets[1].colour;
    for sheet in [1, 2] {
        let new = spares(&calendar, sheet)[0];
        let tones = vec![[180, 170, 20]];
        calendar.photos.get_mut(&new).unwrap().tones = tones;
        for field in (0..on(&calendar, sheet).len()).rev() {
            if field > 0 {
                change(&mut calendar, CalendarEdit::LeaveOut { sheet, field });
            }
        }
        change(&mut calendar, put(sheet, 0, new));
    }
    assert_eq!(calendar.sheets[1].colour, chosen);
    let of_photo = colours_of(&calendar, Page::Month(2));
    assert_eq!(calendar.sheets[2].colour, of_photo[0]);
    assert!(
        !sample()
            .sheets
            .iter()
            .any(|sheet| sheet.colour == of_photo[0])
    );
}

#[test]
fn a_page_without_colours_has_no_other_one() {
    let mut calendar = sample();
    change(&mut calendar, CalendarEdit::LeaveOut { sheet: 0, field: 0 });
    let next = CalendarEdit::NextColour {
        page: Page::Month(0),
    };
    let refused = apply_calendar(&mut calendar, &sample(), next);
    assert_eq!(refused, Err(CalendarEditError::NoOther));
}

#[test]
fn a_whole_page_goes_back_to_what_was_made() {
    let made = sample();
    let back = |page| CalendarEdit::AsProposed { page };
    let mut calendar = sample();
    // March gives one photo to June and one to the cover, gets others for them, and
    // changes its cut, colour and a crop.
    let [a, b, c] = on(&calendar, 2)[..] else {
        panic!("not three");
    };
    let of_june = on(&calendar, 5)[0].unwrap();
    change(&mut calendar, put(5, 0, a.unwrap()));
    change(&mut calendar, CalendarEdit::CoverPhoto(b.unwrap()));
    let crop = Some(Crop { x: 0.1, y: 0.1 });
    change(
        &mut calendar,
        CalendarEdit::Crop {
            photo: c.unwrap(),
            crop,
        },
    );
    change(&mut calendar, CalendarEdit::NextCut { sheet: 2 });
    change(
        &mut calendar,
        CalendarEdit::NextColour {
            page: Page::Month(2),
        },
    );
    change(&mut calendar, CalendarEdit::Title("Für Oma".to_owned()));
    assert!(!is_as_proposed(&calendar, &made, Page::Month(2)));
    change(&mut calendar, back(Page::Month(2)));
    assert!(calendar.sheets[2] == made.sheets[2]);
    assert_eq!(calendar.photos[&c.unwrap()].crop, None);
    // Both that changed places are back, each on its own page.
    assert_eq!(calendar.cover.photo, made.cover.photo);
    assert_eq!(calendar.place_of(of_june).unwrap().0, Page::Month(5));
    assert_eq!(all_on(&calendar, 5), all_on(&made, 5));
    change(&mut calendar, back(Page::Month(5)));
    change(&mut calendar, back(Page::Cover));
    rest_is_as_made(&calendar, &[]);
    assert_eq!(calendar.title, "Für Oma");
    let before = calendar.clone();
    change(&mut calendar, back(Page::Month(2)));
    assert!(calendar == before);
}

#[test]
fn whoever_came_for_a_photo_goes_home_for_it() {
    // March has one of June and one of August for two of its own, in either order.
    for turned in [false, true] {
        let mut calendar = sample();
        let [a, b, _] = on(&calendar, 2)[..] else {
            panic!("not three");
        };
        change(&mut calendar, put(5, 0, a.unwrap()));
        change(&mut calendar, put(7, 0, b.unwrap()));
        if turned {
            let first = on(&calendar, 2)[0].unwrap();
            let is_guest = |field: &usize| {
                let made = &sample().sheets[2].photos;
                *field > 0 && !made.contains(&on(&calendar, 2)[*field])
            };
            let other = (0..3).rev().find(is_guest).unwrap();
            change(&mut calendar, put(2, other, first));
        }
        change(
            &mut calendar,
            CalendarEdit::AsProposed {
                page: Page::Month(2),
            },
        );
        for sheet in 0..12 {
            assert_eq!(all_on(&calendar, sheet), all_on(&sample(), sheet));
        }
    }
}

#[test]
fn a_page_goes_back_though_it_has_nothing_to_give_for_it() {
    let made = sample();
    let mut calendar = sample();
    // The cover has the only photo of January, whose field is empty; its own photo
    // stands nowhere.
    let only = on(&calendar, 0)[0].unwrap();
    change(&mut calendar, CalendarEdit::LeaveOut { sheet: 0, field: 0 });
    change(&mut calendar, CalendarEdit::CoverPhoto(only));
    assert_eq!(on(&calendar, 0), [None]);
    change(
        &mut calendar,
        CalendarEdit::AsProposed {
            page: Page::Month(0),
        },
    );
    assert!(calendar.sheets[0] == made.sheets[0]);
    assert_eq!(calendar.cover.photo, made.cover.photo);
    // If that one stands elsewhere, the field of the other stays empty.
    change(&mut calendar, CalendarEdit::LeaveOut { sheet: 0, field: 0 });
    change(&mut calendar, put(3, 0, only));
    change(&mut calendar, put(0, 0, on(&made, 3)[0].unwrap()));
    change(&mut calendar, CalendarEdit::LeaveOut { sheet: 0, field: 0 });
    change(&mut calendar, put(4, 0, on(&made, 3)[0].unwrap()));
    change(
        &mut calendar,
        CalendarEdit::AsProposed {
            page: Page::Month(0),
        },
    );
    assert_eq!(
        (on(&calendar, 0), on(&calendar, 3)),
        (vec![Some(only)], vec![None])
    );
}
