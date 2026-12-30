//! Days that go from the list into a calendar, and what the form remembers.

use super::*;
use crate::calendar::CalendarOrder;
use crate::calendar::book::tests::empty;

fn oma(born: Option<i32>) -> OwnDay {
    OwnDay {
        kind: OwnKind::Birthday { born },
        ..birthday(2, "Oma", (3, 9))
    }
}

/// The same day with another id.
fn anew(day: &OwnDay) -> OwnDay {
    OwnDay {
        id: Uuid::now_v7(),
        ..day.clone()
    }
}

fn with(own: Vec<OwnDay>, hidden: &[&OwnDay]) -> Calendar {
    Calendar {
        own,
        hidden: hidden.iter().map(|day| day.id).collect(),
        ..empty((2028, 1))
    }
}

#[test]
fn only_what_a_day_says_makes_a_list_another_one() {
    let made = with(vec![emma(), oma(None)], &[]);
    assert!(!made.has_other_days(&[emma(), oma(None)]));
    assert!(!made.has_other_days(&[anew(&oma(None)), anew(&emma())]));
    // The strip shows how old somebody gets.
    let known = with(vec![emma(), oma(Some(1950))], &[]);
    assert!(made.has_other_days(&[emma(), oma(Some(1950))]));
    assert!(known.has_other_days(&[emma(), oma(Some(1951))]));
    assert!(known.has_other_days(&[emma(), oma(None)]));
    assert!(!known.has_other_days(&[emma(), anew(&oma(Some(1950)))]));

    assert!(made.has_other_days(&[]));
    assert!(made.has_other_days(&[emma()]));
    let paul = birthday(3, "Paul", (8, 3));
    assert!(made.has_other_days(&[emma(), oma(None), paul.clone()]));
    assert!(made.has_other_days(&[emma(), paul]));
    let moved = OwnDay {
        day: 10,
        ..oma(None)
    };
    let renamed = OwnDay {
        text: "Omi".to_owned(),
        ..oma(None)
    };
    let yearly = OwnDay {
        kind: OwnKind::Yearly,
        ..oma(None)
    };
    for other in [moved, renamed, yearly] {
        assert!(made.has_other_days(&[emma(), other]));
    }
    assert!(!with(vec![], &[]).has_other_days(&[]));
}

#[test]
fn hidden_days_stay_hidden_in_the_new_list() {
    let (emma, oma) = (emma(), oma(None));
    // Entered anew, or changed with its id.
    let moved = OwnDay {
        day: 22,
        ..emma.clone()
    };
    for same in [emma.clone(), anew(&emma), moved] {
        let mut made = with(vec![emma.clone(), oma.clone()], &[&emma]);
        let list = [oma.clone(), same.clone()];
        made.take_days(&list);
        assert_eq!(made.own, list);
        assert_eq!(made.hidden, BTreeSet::from([same.id]));
        assert!(!made.has_other_days(&list));
    }
    // Also if the year of birth was added to a day entered anew.
    let mut made = with(vec![emma.clone(), oma.clone()], &[&oma]);
    let with_year = anew(&self::oma(Some(1950)));
    made.take_days(&[emma.clone(), with_year.clone()]);
    assert_eq!(made.hidden, BTreeSet::from([with_year.id]));
    // What is gone from the list is not remembered.
    let mut made = with(vec![emma.clone(), oma.clone()], &[&emma]);
    made.take_days(&[oma]);
    assert!(made.hidden.is_empty());
}

#[test]
fn a_form_is_remembered_beside_the_list() {
    let place = Place::new();
    let calendars = &place.calendars;
    let asked = Asked {
        order: CalendarOrder {
            first: (2028, 1),
            title: "2028".to_owned(),
            below: String::new(),
            persons: Vec::new(),
            holidays: bayern().unwrap(),
        },
        period: Period::Years(2024, 2026),
        sources: Sources {
            tours: true,
            folders: Some(vec![BEN]),
        },
    };
    calendars
        .set_preset(Some(ANNA), &listed(vec![emma()]))
        .unwrap();
    calendars.remember(Some(ANNA), &asked).unwrap();
    let expected = Preset {
        own: vec![emma()],
        holidays: bayern(),
        period: asked.period,
        sources: asked.sources.clone(),
    };
    assert_eq!(calendars.preset(Some(ANNA)).unwrap(), expected);
    assert_eq!(calendars.preset(None).unwrap(), Preset::default());

    // Damaged, the list may still be saved by somebody.
    let file = file_of(&place, Some(ANNA));
    fs::write(&file, b"{").unwrap();
    let error = calendars.remember(Some(ANNA), &asked).unwrap_err();
    assert!(matches!(error, StoreError::DaysDamaged));
    assert_eq!(fs::read(file).unwrap(), b"{");
}

#[test]
fn a_list_is_returned_as_it_is_stored() {
    let place = Place::new();
    let twice = vec![
        emma(),
        OwnDay {
            text: " Oma ".to_owned(),
            ..emma()
        },
    ];
    let stored = place.calendars.set_preset(None, &listed(twice)).unwrap();
    assert_eq!(texts(&stored), ["Emma", "Oma"]);
    assert_ne!(stored.own[0].id, stored.own[1].id);
    assert_eq!(place.calendars.preset(None).unwrap(), stored);
}
