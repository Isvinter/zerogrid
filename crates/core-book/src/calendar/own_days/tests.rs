use std::collections::BTreeSet;
use std::path::Path;

use serde_json::json;

use super::*;
use crate::calendar::book::tests::birthday;
use crate::calendar::store::tests::{ANNA, BEN, Place, cut, make_newer};
use crate::calendar::{Land, Regional};

mod taken;

fn listed(own: Vec<OwnDay>) -> Preset {
    Preset {
        own,
        ..Preset::default()
    }
}

fn emma() -> OwnDay {
    birthday(1, "Emma", (8, 21))
}

fn bayern() -> Option<Holidays> {
    Some(Holidays {
        land: Some(Land::Bayern),
        regional: [Regional::Friedensfest].into(),
    })
}

fn texts(preset: &Preset) -> Vec<&str> {
    preset.own.iter().map(|day| day.text.as_str()).collect()
}

fn file_of(place: &Place, owner: Option<Uuid>) -> PathBuf {
    place.file(&match owner {
        None => "preset.json".to_owned(),
        Some(user) => format!("preset-{user}.json"),
    })
}

/// Why this is refused.
fn refused(place: &Place, days: Vec<OwnDay>) -> Option<DayError> {
    match place.calendars.set_preset(None, &listed(days)) {
        Ok(_) => None,
        Err(StoreError::Days(error)) => Some(error),
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn each_account_has_its_own_list() {
    let place = Place::new();
    let calendars = &place.calendars;
    let preset = Preset {
        own: vec![emma()],
        holidays: bayern(),
        period: Period::All,
        sources: Sources {
            tours: false,
            folders: Some(vec![BEN]),
        },
    };
    calendars.set_preset(Some(ANNA), &preset).unwrap();
    assert_eq!(calendars.preset(Some(ANNA)).unwrap(), preset);
    for other in [None, Some(BEN)] {
        assert_eq!(calendars.preset(other).unwrap(), Preset::default());
    }
    calendars.set_preset(None, &listed(vec![])).unwrap();
    assert_eq!(calendars.preset(Some(ANNA)).unwrap(), preset);
    // It is no calendar.
    assert!(calendars.list(Some(ANNA)).is_empty());
}

#[test]
fn a_text_has_1_to_80_characters() {
    let place = Place::new();
    let named = |text: &str| vec![birthday(1, text, (8, 21))];
    let most = "ä".repeat(80);
    for good in ["O", &most, &format!("  {most}\n")] {
        assert_eq!(refused(&place, named(good)), None);
        let stored = place.calendars.preset(None).unwrap();
        assert_eq!(texts(&stored), [good.trim()]);
    }
    let long = format!("{most}ä");
    for bad in ["", "  \t ", &long, "Em\nma", "Em\u{7}ma", "Em\u{2028}ma"] {
        assert_eq!(refused(&place, named(bad)), Some(DayError::Text), "{bad:?}");
    }
    // What was there stays.
    assert_eq!(texts(&place.calendars.preset(None).unwrap()), [most]);
}

#[test]
fn a_day_must_be_in_the_calendar() {
    let place = Place::new();
    for (month, day) in [(2, 29), (1, 31), (4, 30), (12, 31)] {
        assert_eq!(
            refused(&place, vec![birthday(1, "Oma", (month, day))]),
            None
        );
    }
    for (month, day) in [(2, 30), (4, 31), (1, 32), (1, 0), (0, 1), (13, 1)] {
        let days = vec![emma(), birthday(2, "Oma", (month, day))];
        assert_eq!(refused(&place, days), Some(DayError::Date));
    }
}

#[test]
fn a_year_is_from_1900_to_2100() {
    let place = Place::new();
    let kinds = |year| [OwnKind::Birthday { born: Some(year) }, OwnKind::Once(year)];
    for (year, wanted) in [
        (1899, Some(DayError::Year)),
        (1900, None),
        (2100, None),
        (2101, Some(DayError::Year)),
    ] {
        for kind in kinds(year) {
            assert_eq!(refused(&place, vec![OwnDay { kind, ..emma() }]), wanted);
        }
    }
}

#[test]
fn a_list_has_at_most_200_days() {
    let place = Place::new();
    let days = |count: u128| -> Vec<OwnDay> {
        let days = (0..count).map(|id| birthday(id, &format!("Gast {id}"), (8, 21)));
        days.collect()
    };
    assert_eq!(refused(&place, days(200)), None);
    assert_eq!(refused(&place, days(201)), Some(DayError::TooMany));
    // Two lists become one without losing any, and that can be made shorter.
    let mut mine = days(150);
    for day in &mut mine {
        day.id = Uuid::now_v7();
        day.month = 9;
    }
    let calendars = &place.calendars;
    calendars.set_preset(Some(ANNA), &listed(mine)).unwrap();
    calendars.claim(ANNA).unwrap();
    let mut all = calendars.preset(Some(ANNA)).unwrap();
    assert_eq!(all.own.len(), 350);
    all.own.pop();
    calendars.set_preset(Some(ANNA), &all).unwrap();
    all.own.extend(days(2));
    let more = calendars.set_preset(Some(ANNA), &all);
    assert!(matches!(more, Err(StoreError::Days(DayError::TooMany))));
}

#[test]
fn a_list_that_cannot_be_read_is_told_and_left_alone() {
    for (spoil, newer) in [(cut as fn(&Path), false), (make_newer, true)] {
        let place = Place::new();
        let calendars = &place.calendars;
        let told = |result: Result<(), StoreError>| match result {
            Err(StoreError::DaysNewer) => newer,
            Err(StoreError::DaysDamaged) => !newer,
            _ => false,
        };
        for owner in [None, Some(ANNA)] {
            calendars.set_preset(owner, &listed(vec![emma()])).unwrap();
        }
        let nobodys = file_of(&place, None);
        spoil(&nobodys);
        let before = fs::read(&nobodys).unwrap();
        assert!(told(calendars.preset(None).map(drop)));
        assert!(told(
            calendars.set_preset(None, &Preset::default()).map(drop)
        ));
        // All else is taken over.
        let id = place.finished(None);
        assert!(told(calendars.claim(ANNA).map(drop)));
        assert_eq!(calendars.list(Some(ANNA))[0].id, id);
        assert_eq!(texts(&calendars.preset(Some(ANNA)).unwrap()), ["Emma"]);
        assert_eq!(fs::read(&nobodys).unwrap(), before);

        // Nor is one of the account written over by that of nobody.
        fs::remove_file(&nobodys).unwrap();
        calendars.set_preset(None, &listed(vec![emma()])).unwrap();
        let mine = file_of(&place, Some(ANNA));
        spoil(&mine);
        let before = fs::read(&mine).unwrap();
        assert!(told(calendars.claim(ANNA).map(drop)));
        assert_eq!(fs::read(&mine).unwrap(), before);
        assert_eq!(texts(&calendars.preset(None).unwrap()), ["Emma"]);
        // It goes with its account all the same: whose it is, is known.
        calendars.delete_of(ANNA).unwrap();
        assert!(!mine.exists() && nobodys.exists());
    }
}

#[test]
fn a_new_account_gets_the_list_of_nobody() {
    let place = Place::new();
    let calendars = &place.calendars;
    let preset = Preset {
        own: vec![emma()],
        holidays: bayern(),
        period: Period::Months(36),
        ..Preset::default()
    };
    calendars.set_preset(None, &preset).unwrap();
    // Only calendars are counted.
    assert_eq!(calendars.claim(ANNA).unwrap(), 0);
    assert_eq!(calendars.preset(Some(ANNA)).unwrap(), preset);
    assert_eq!(calendars.preset(None).unwrap(), Preset::default());
    assert!(!file_of(&place, None).exists());
    calendars.claim(BEN).unwrap();
    assert_eq!(calendars.preset(Some(BEN)).unwrap(), Preset::default());
}

#[test]
fn two_lists_become_one_with_each_day_once() {
    let place = Place::new();
    let calendars = &place.calendars;
    let yearly = OwnDay {
        kind: OwnKind::Yearly,
        ..birthday(4, "Emma", (8, 21))
    };
    let nobodys = Preset {
        own: vec![
            birthday(2, "Emma", (8, 21)),
            birthday(3, "Emma", (8, 22)),
            yearly,
            birthday(5, "Paul", (1, 2)),
        ],
        holidays: bayern(),
        period: Period::All,
        ..Preset::default()
    };
    let mine = listed(vec![emma(), birthday(6, "Oma", (3, 4))]);
    calendars.set_preset(None, &nobodys).unwrap();
    calendars.set_preset(Some(ANNA), &mine).unwrap();
    calendars.claim(ANNA).unwrap();
    let all = calendars.preset(Some(ANNA)).unwrap();
    let ids: Vec<u128> = all.own.iter().map(|day| day.id.as_u128()).collect();
    assert_eq!(ids, [1, 6, 3, 4, 5]);
    // What the account chose stays; the Land it had not chosen yet.
    assert_eq!((all.holidays, all.period), (bayern(), mine.period));

    // As if Base had ended before the list of nobody was gone, and a name had
    // been corrected since.
    let mut mine = calendars.preset(Some(ANNA)).unwrap();
    mine.own[4].text = "Paula".to_owned();
    mine.holidays = Some(Holidays::default());
    calendars.set_preset(Some(ANNA), &mine).unwrap();
    calendars.set_preset(None, &nobodys).unwrap();
    calendars.claim(ANNA).unwrap();
    assert_eq!(calendars.preset(Some(ANNA)).unwrap(), mine);
}

#[test]
fn each_day_gets_an_id_of_its_own() {
    let place = Place::new();
    let calendars = &place.calendars;
    let own = vec![
        birthday(0, "Emma", (8, 21)),
        birthday(0, "Oma", (8, 21)),
        birthday(7, "Opa", (8, 21)),
        birthday(7, "Paul", (8, 21)),
    ];
    calendars.set_preset(None, &listed(own)).unwrap();
    let stored = calendars.preset(None).unwrap();
    assert_eq!(texts(&stored), ["Emma", "Oma", "Opa", "Paul"]);
    assert_eq!(stored.own[2].id, Uuid::from_u128(7));
    assert_unique(&stored);
    // They stay from now on.
    calendars.set_preset(None, &stored).unwrap();
    assert_eq!(calendars.preset(None).unwrap(), stored);
    // The page leaves out the id of a new one.
    let day = json!({ "text": "Emma", "month": 8, "day": 21, "kind": "yearly" });
    let day: OwnDay = serde_json::from_value(day).unwrap();
    assert!(day.id.is_nil());
}

fn assert_unique(preset: &Preset) {
    let ids: BTreeSet<Uuid> = preset.own.iter().map(|day| day.id).collect();
    assert!(ids.len() == preset.own.len() && !ids.contains(&Uuid::nil()));
}

/// Stores a list as it is, as no version of Base would do it.
fn write_raw(place: &Place, owner: Option<Uuid>, own: Vec<OwnDay>) {
    let calendars = &place.calendars;
    calendars.set_preset(owner, &Preset::default()).unwrap();
    let stored = json!({ "version": 1, "preset": listed(own) });
    fs::write(file_of(place, owner), stored.to_string()).unwrap();
}

#[test]
fn no_day_is_lost_because_of_its_id() {
    let names = ["Emma", "Oma"];
    for id in [0, 7] {
        let [emma, oma] = names.map(|name| birthday(id, name, (8, 21)));
        // To an account with no list, with an empty one, and with one of them.
        for mine in [None, Some(vec![]), Some(vec![emma.clone()])] {
            let place = Place::new();
            write_raw(&place, None, vec![emma.clone(), oma.clone()]);
            if let Some(mine) = mine {
                write_raw(&place, Some(ANNA), mine);
            }
            place.calendars.claim(ANNA).unwrap();
            let all = place.calendars.preset(Some(ANNA)).unwrap();
            assert_eq!(texts(&all), names);
            assert_unique(&all);
        }
    }
    // The other one is only in the account's list.
    let place = Place::new();
    write_raw(&place, None, vec![birthday(0, "Oma", (8, 21))]);
    write_raw(&place, Some(ANNA), vec![birthday(0, "Emma", (8, 21))]);
    place.calendars.claim(ANNA).unwrap();
    let all = place.calendars.preset(Some(ANNA)).unwrap();
    assert_eq!(texts(&all), names);
    assert_unique(&all);
}

#[test]
fn a_birthday_with_and_without_a_year_is_one() {
    let born = |id, born| OwnDay {
        kind: OwnKind::Birthday { born },
        ..birthday(id, "Emma", (8, 21))
    };
    for (mine, nobodys, wanted) in [
        (None, Some(2025), vec![Some(2025)]),
        (Some(2025), None, vec![Some(2025)]),
        (Some(2025), Some(2025), vec![Some(2025)]),
        // Two of the same name.
        (Some(2020), Some(2025), vec![Some(2020), Some(2025)]),
    ] {
        let wanted: Vec<OwnKind> = wanted
            .into_iter()
            .map(|born| OwnKind::Birthday { born })
            .collect();
        let kinds = |preset: Preset| -> Vec<OwnKind> {
            preset.own.into_iter().map(|day| day.kind).collect()
        };
        let place = Place::new();
        let calendars = &place.calendars;
        let [mine, nobodys] = [born(1, mine), born(2, nobodys)];
        calendars
            .set_preset(Some(ANNA), &listed(vec![mine.clone()]))
            .unwrap();
        calendars
            .set_preset(None, &listed(vec![nobodys.clone()]))
            .unwrap();
        calendars.claim(ANNA).unwrap();
        let all = calendars.preset(Some(ANNA)).unwrap();
        assert_eq!(all.own[0].id, mine.id);
        assert_eq!(kinds(all), wanted);
        // Also if both are entered in one list.
        calendars
            .set_preset(None, &listed(vec![mine, nobodys]))
            .unwrap();
        assert_eq!(kinds(calendars.preset(None).unwrap()), wanted);
    }
}

#[test]
fn a_removed_account_takes_its_list_along() {
    let place = Place::new();
    let calendars = &place.calendars;
    for owner in [None, Some(ANNA), Some(BEN)] {
        calendars.set_preset(owner, &listed(vec![emma()])).unwrap();
    }
    assert_eq!(calendars.delete_of(ANNA).unwrap(), 0);
    assert!(!file_of(&place, Some(ANNA)).exists());
    for owner in [None, Some(BEN)] {
        assert_eq!(texts(&calendars.preset(owner).unwrap()), ["Emma"]);
    }
}

#[test]
fn a_list_of_before_is_read_and_a_strange_version_is_not() {
    let place = Place::new();
    place
        .calendars
        .set_preset(None, &Preset::default())
        .unwrap();
    let file = file_of(&place, None);
    fs::write(&file, json!({ "version": 1 }).to_string()).unwrap();
    assert_eq!(place.calendars.preset(None).unwrap(), Preset::default());
    fs::write(&file, json!({ "version": 0 }).to_string()).unwrap();
    let read = place.calendars.preset(None);
    assert!(matches!(read, Err(StoreError::DaysDamaged)));
}

#[cfg(unix)]
#[test]
fn only_the_user_may_read_the_list() {
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new();
    place
        .calendars
        .set_preset(Some(ANNA), &listed(vec![emma()]))
        .unwrap();
    let mode = fs::metadata(file_of(&place, Some(ANNA))).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
}

#[test]
fn debug_and_errors_show_nothing_private() {
    let mut own = emma();
    own.kind = OwnKind::Birthday { born: Some(2025) };
    let mut preset = listed(vec![own]);
    preset.period = Period::Years(2024, 2026);
    let shown = format!("{preset:?}");
    assert!(shown.contains("own: 1"), "{shown}");
    for private in ["Emma", "21", "2025", "2024"] {
        assert!(!shown.contains(private), "{private} in {shown}");
    }
    let place = Place::new();
    preset.own[0].text = "Emma\u{7}".to_owned();
    let error = place.calendars.set_preset(None, &preset).unwrap_err();
    assert!(!format!("{error} {error:?}").contains("Emma"));
}
