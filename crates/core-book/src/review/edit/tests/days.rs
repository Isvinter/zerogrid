//! Days that go elsewhere, and what is left out.

use super::*;

fn between(id: u128) -> At {
    At::Between(Uuid::from_u128(id))
}

fn of(outline: &Outline, chapter: Uuid) -> &Chapter {
    let mut chapters = outline.chapters.iter();
    chapters.find(|c| c.id == chapter).unwrap()
}

#[test]
fn a_day_goes_into_another_chapter() {
    let (input, mut outline) = year();
    let all = everything(&outline, &input);
    let (from, to) = (day_of(&outline, SKI_AGAIN, 0), Some(id(&outline, RIDE)));
    let ski = id(&outline, SKI_AGAIN);
    change(&mut outline, &input, OutlineEdit::Move { from, to });
    // It is the first one now, and with it its chapter, but for the days before.
    assert_eq!(
        titles_of(&outline),
        [
            "Auf Ski, 5. – 6. Februar",
            "Mit dem Rad von Februar bis August",
            "Auf Ski, 20. Februar",
            "Zu Fuß im Juni",
            "Zu Fuß im September",
        ]
    );
    assert_eq!(dates(&outline.chapters[1])[..2], [date(2, 12), date(8, 3)]);
    assert_eq!(dates(of(&outline, ski)), [date(2, 20)]);
    assert!(everything(&outline, &input) == all);
}

#[test]
fn an_empty_chapter_is_gone() {
    let (input, mut outline) = year();
    let (from, to) = (id(&outline, SKI), id(&outline, SKI_AGAIN));
    for at in [1, 0] {
        let edit = OutlineEdit::Move {
            from: day_of(&outline, SKI, at),
            to: Some(to),
        };
        change(&mut outline, &input, edit);
    }
    assert!(outline.chapters.iter().all(|chapter| chapter.id != from));
    assert_eq!(of(&outline, to).days.len(), 4);
    assert!(outline.emptied.is_empty());
}

#[test]
fn the_only_day_of_a_month_stays_in_it() {
    let (input, mut outline) = mixed();
    let hikes = Some(id(&outline, HIKES + 1));
    let first = OutlineEdit::Move {
        from: day_of(&outline, OCTOBER, 1),
        to: hikes,
    };
    change(&mut outline, &input, first);
    let from = day_of(&outline, OCTOBER, 0);
    for to in [hikes, None] {
        let error = refused(&outline, &input, OutlineEdit::Move { from, to });
        assert_eq!(error, OutlineEditError::OnlyDay);
    }
    // It can be left out.
    change(&mut outline, &input, OutlineEdit::LeaveOut(from));
    assert!(!titles_of(&outline).contains(&"Oktober"));
}

#[test]
fn a_date_is_one_day_of_a_chapter() {
    let mut input = varied();
    // Beside the ride of 3 August there was a round at home, earlier that day.
    let mut walk = tour(800, Activity::Longboard, date(8, 3), [HOME; 2]);
    walk.start.0 -= 60 * 60 * 1000;
    add_tour(&mut input, walk, 1);
    let early = input.photos.last_mut().unwrap();
    early.offer.taken.0 -= 3 * 60 * 60 * 1000;
    let mut outline = outlined(&input, ReviewKind::Outdoor);
    let all = everything(&outline, &input);
    let ride = id(&outline, RIDE);
    let edit = OutlineEdit::TickDay {
        chapter: ride,
        date: date(8, 3),
        on: false,
    };
    change(&mut outline, &input, edit);
    let edit = OutlineEdit::Move {
        from: between(800),
        to: Some(ride),
    };
    change(&mut outline, &input, edit);
    let day = &of(&outline, ride).days[0];
    let ids = |ids: &[Uuid]| ids.iter().map(Uuid::as_u128).collect::<Vec<_>>();
    assert_eq!(ids(&day.tours), [800, 1]);
    assert_eq!(ids(&day.photos), [80_000, 100, 101, 102]);
    assert_eq!(day.what, DayKind::Tour(Activity::Bike));
    // It is in the book, as something was put there.
    assert!(day.ticked);
    assert!(everything(&outline, &input) == all);
}

#[test]
fn a_merged_day_is_called_as_a_new_list_would_call_it() {
    let (input, mut outline) = year();
    let hikes = id(&outline, HIKES);
    let edit = OutlineEdit::Move {
        from: At::Loose(date(5, 25)),
        to: Some(hikes),
    };
    change(&mut outline, &input, edit);
    let day = of(&outline, hikes).days[0].clone();
    assert_eq!((day.what, day.ticked), (DayKind::Outdoors, true));
    let same = OutlineDay {
        date: date(9, 2),
        what: DayKind::Ski,
        ..day.clone()
    };
    let mut days = of(&outline, hikes).days.clone();
    put(&mut days, same, &input);
    assert_eq!(days[1].what, DayKind::Ski);
    let less = OutlineDay {
        date: date(9, 9),
        ..day
    };
    put(&mut days, less, &input);
    assert_eq!(days[2].what, DayKind::Tour(Activity::Hike));
}

#[test]
fn what_is_in_between_gets_a_chapter_of_its_own() {
    let (input, before) = year();
    let mut outline = before.clone();
    let edit = |from| OutlineEdit::Move { from, to: None };
    change(&mut outline, &input, edit(between(ROUND)));
    let round = outline.chapters.last().unwrap();
    assert_eq!(round.title, "Mit dem Rad im Oktober");
    assert_eq!((round.kind, round.own_title), (ChapterKind::Group, false));
    assert_eq!(numbers(&round.days[0].tours), [ROUND]);
    assert_eq!(numbers(&round.days[0].photos), [72_000, 72_001]);
    assert!(round.ticked && round.days[0].ticked);

    // One over several days has all that have something to show.
    change(&mut outline, &input, edit(between(LONG)));
    let long = &outline.chapters[HIKES + 1];
    assert_eq!(long.kind, ChapterKind::Journey);
    assert_eq!(dates(long), [date(10, 20), date(10, 22)]);
    let photos: Vec<_> = long.days.iter().map(|day| numbers(&day.photos)).collect();
    assert_eq!(photos, [[71_000], [71_010]]);
    assert_eq!((long.days[0].tours.len(), long.days[1].tours.len()), (1, 0));

    change(&mut outline, &input, edit(between(FLIGHT)));
    change(&mut outline, &input, edit(At::Loose(date(5, 25))));
    let titles = titles_of(&outline);
    assert!(titles.contains(&"Fliegen im Juli") && titles.contains(&"Draußen im Mai"));
    assert_eq!(outline.loose.len(), 1);
    assert!(everything(&outline, &input) == everything(&before, &input));

    // A chapter of a single day is one already.
    let last = outline.chapters.len() - 1;
    let same = outline.clone();
    let from = day_of(&outline, last, 0);
    change(&mut outline, &input, edit(from));
    assert!(outline == same);
}

#[test]
fn photos_that_are_in_a_month_stay_there() {
    let (input, mut outline) = mixed();
    let all = everything(&outline, &input);
    let edit = OutlineEdit::Move {
        from: between(LONG),
        to: None,
    };
    change(&mut outline, &input, edit);
    let october = titles_of(&outline).iter().position(|t| *t == "Oktober");
    let october = &outline.chapters[october.unwrap()];
    assert!(numbers(&october.days[1].photos) == [71_010]);
    assert!(everything(&outline, &input) == all);
}

#[test]
fn what_is_left_out_goes_back_to_where_it_was() {
    for (input, mut before) in [year(), mixed()] {
        before.changed = true;
        let all = everything(&before, &input);
        let mut places = vec![between(4), between(FLIGHT), between(LONG), between(ROUND)];
        places.push(At::Loose(date(5, 25)));
        for (at, chapter) in before.chapters.iter().enumerate() {
            places.extend((0..chapter.days.len()).map(|day| day_of(&before, at, day)));
        }
        for place in places {
            let mut outline = before.clone();
            change(&mut outline, &input, OutlineEdit::LeaveOut(place));
            assert_eq!(outline.left_out.len(), 1);
            assert!(outline != before && everything(&outline, &input) == all);
            change(&mut outline, &input, OutlineEdit::TakeBack { at: 0 });
            assert!(outline == before, "{place:?}");
        }
    }
}

#[test]
fn a_chapter_comes_back_with_all_the_user_said_of_it() {
    for (input, mut before) in [year(), mixed()] {
        let last = before.chapters.len() - 1;
        for at in [0, 1, last] {
            before.chapters[at].title = format!("Emmas Tage {at}");
            before.chapters[at].own_title = true;
            before.chapters[at].keywords = "Eis mit Oma".into();
            before.chapters[at].days[1].ticked = false;
        }
        before.changed = true;
        for at in 0..before.chapters.len() {
            let mut outline = before.clone();
            let chapter = id(&outline, at);
            change(
                &mut outline,
                &input,
                OutlineEdit::LeaveOutChapter { chapter },
            );
            assert_eq!(outline.chapters.len(), last);
            assert_eq!(outline.left_out.len(), before.chapters[at].days.len());
            // In whatever order.
            while let Some(at) = outline.left_out.len().checked_sub(1) {
                change(&mut outline, &input, OutlineEdit::TakeBack { at });
            }
            assert!(outline == before, "{at}");
        }
    }
}

#[test]
fn what_was_left_out_goes_where_its_chapter_went() {
    let (input, mut outline) = year();
    let [first, second] = [SKI, SKI_AGAIN].map(|at| id(&outline, at));
    let last = day_of(&outline, SKI_AGAIN, 1);
    change(&mut outline, &input, OutlineEdit::LeaveOut(last));
    change(&mut outline, &input, OutlineEdit::Join { chapter: first });
    let from = date(2, 12);
    let split = OutlineEdit::Split {
        chapter: first,
        from,
    };
    change(&mut outline, &input, split);
    change(&mut outline, &input, OutlineEdit::TakeBack { at: 0 });
    let days = outline.chapters[1].days.len();
    assert!(outline.chapters[1].id != second && days == 2);
}

#[test]
fn the_hint_that_there_is_no_chapter_goes_with_the_first_one() {
    let mut input = varied();
    input.tours.clear();
    input.photos.retain(|photo| {
        let id = photo.offer.id.as_u128();
        (57_000..58_000).contains(&id) || id > 900_000
    });
    let mut outline = outlined(&input, ReviewKind::Outdoor);
    assert_eq!(outline.hints.len(), 1);
    let from = At::Loose(date(5, 25));
    change(&mut outline, &input, OutlineEdit::Move { from, to: None });
    assert_eq!((outline.chapters.len(), outline.hints.len()), (1, 0));
}

#[test]
fn a_proposed_title_follows_the_days() {
    let (input, before) = year();
    let hikes = id(&before, HIKES);
    let to = Some(hikes);
    let from = At::Loose(date(5, 25));
    let mut outline = before.clone();
    change(&mut outline, &input, OutlineEdit::Move { from, to });
    let with_may = of(&outline, hikes).title.clone();
    assert_eq!(with_may, "Zu Fuß von Mai bis September");
    let first = At::Day {
        chapter: hikes,
        date: date(5, 25),
    };
    change(&mut outline, &input, OutlineEdit::LeaveOut(first));
    assert_eq!(of(&outline, hikes).title, before.chapters[HIKES].title);
    change(&mut outline, &input, OutlineEdit::TakeBack { at: 0 });
    assert_eq!(of(&outline, hikes).title, with_may);
    let split = OutlineEdit::Split {
        chapter: hikes,
        from: date(9, 2),
    };
    change(&mut outline, &input, split);
    assert_eq!(of(&outline, hikes).title, "Draußen im Mai");
    let edit = OutlineEdit::Kind {
        chapter: hikes,
        date: date(5, 25),
        what: DayKind::Climbing,
    };
    change(&mut outline, &input, edit);
    assert_eq!(of(&outline, hikes).title, "Klettern und Hochtouren im Mai");

    // One of the user stays.
    let mut outline = before;
    let title = "Gipfel".to_owned();
    let edit = OutlineEdit::Title {
        chapter: hikes,
        title,
    };
    change(&mut outline, &input, edit);
    change(&mut outline, &input, OutlineEdit::Move { from, to });
    assert_eq!(of(&outline, hikes).title, "Gipfel");
}
