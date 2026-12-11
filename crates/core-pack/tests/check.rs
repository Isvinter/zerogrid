use core_pack::{
    Category, Conditions, DurationCondition, GearInput, MODULE_FORMAT, ModuleData, ModuleInput,
    ModuleItem, PackError, PackSport, check_gear, check_module,
};
use uuid::Uuid;

fn gear(name: &str, weight_g: Option<u32>) -> GearInput {
    GearInput {
        name: name.to_string(),
        category: Category::Clothing,
        weight_g,
        worn: false,
    }
}

fn module(conditions: Conditions, items: Vec<ModuleItem>) -> ModuleInput {
    ModuleInput {
        name: "Module".to_string(),
        conditions,
        items,
    }
}

fn item(gear: Uuid, count: u32) -> ModuleItem {
    ModuleItem { gear, count }
}

#[test]
fn gear_name_is_trimmed() {
    let checked = check_gear(gear("  Regenjacke ", None)).map(|g| g.name);
    assert_eq!(checked, Ok("Regenjacke".to_string()));
}

#[test]
fn gear_name_empty_or_blank_is_refused() {
    assert_eq!(check_gear(gear("", None)), Err(PackError::NameEmpty));
    assert_eq!(check_gear(gear("   ", None)), Err(PackError::NameEmpty));
}

#[test]
fn gear_name_of_80_chars_passes_81_fails() {
    assert!(check_gear(gear(&"ä".repeat(80), None)).is_ok());
    assert_eq!(
        check_gear(gear(&"ä".repeat(81), None)),
        Err(PackError::NameTooLong)
    );
}

#[test]
fn gear_weight_zero_and_too_heavy_are_refused() {
    assert_eq!(check_gear(gear("a", Some(0))), Err(PackError::Weight));
    assert_eq!(check_gear(gear("a", Some(100_001))), Err(PackError::Weight));
    assert!(check_gear(gear("a", Some(100_000))).is_ok());
    assert!(check_gear(gear("a", None)).is_ok());
}

#[test]
fn module_merges_duplicate_gear_with_largest_count() {
    let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let checked = check_module(module(
        Conditions::default(),
        vec![item(a, 1), item(b, 2), item(a, 3)],
    ));
    assert_eq!(checked.map(|m| m.items), Ok(vec![item(a, 3), item(b, 2)]));
}

#[test]
fn module_count_zero_and_over_99_are_refused() {
    let a = Uuid::from_u128(1);
    for count in [0, 100] {
        let checked = check_module(module(Conditions::default(), vec![item(a, count)]));
        assert_eq!(checked, Err(PackError::Count));
    }
    assert!(check_module(module(Conditions::default(), vec![item(a, 99)])).is_ok());
}

#[test]
fn module_sports_are_deduplicated_in_all_order() {
    let conditions = Conditions {
        sports: vec![PackSport::Hike, PackSport::Mtb, PackSport::Hike],
        ..Conditions::default()
    };
    let checked = check_module(module(conditions, vec![]));
    assert_eq!(
        checked.map(|m| m.conditions.sports),
        Ok(vec![PackSport::Mtb, PackSport::Hike])
    );
}

#[test]
fn manual_only_clears_the_other_conditions() {
    let conditions = Conditions {
        sports: vec![PackSport::Hike],
        duration: DurationCondition::Tent,
        min_ele_m: Some(2000),
        manual_only: true,
    };
    let checked = check_module(module(conditions, vec![])).map(|m| m.conditions);
    assert_eq!(
        checked,
        Ok(Conditions {
            sports: vec![],
            duration: DurationCondition::Any,
            min_ele_m: None,
            manual_only: true,
        })
    );
}

#[test]
fn min_elevation_zero_is_none_and_over_9000_refused() {
    let with = |m| Conditions {
        min_ele_m: m,
        ..Conditions::default()
    };
    let checked = check_module(module(with(Some(0)), vec![]));
    assert_eq!(checked.map(|m| m.conditions.min_ele_m), Ok(None));
    assert_eq!(
        check_module(module(with(Some(9_001)), vec![])),
        Err(PackError::Elevation)
    );
    assert!(check_module(module(with(Some(9_000)), vec![])).is_ok());
}

#[test]
fn module_with_more_than_1000_items_is_refused() {
    let items = |n: u128| (0..n).map(|i| item(Uuid::from_u128(i + 1), 99)).collect();
    assert_eq!(
        check_module(module(Conditions::default(), items(1_001))),
        Err(PackError::TooManyItems)
    );
    let ok = check_module(module(Conditions::default(), items(1_000)));
    let Ok(ok) = ok else {
        return assert!(ok.is_ok());
    };
    let data = ModuleData {
        format: MODULE_FORMAT,
        conditions: ok.conditions,
        items: ok.items,
    };
    let json = serde_json::to_string(&data).unwrap_or_default();
    assert!(!json.is_empty() && json.len() < 256 * 1024);
}

#[test]
fn category_all_is_in_spec_order_and_round_trips() {
    assert_eq!(
        Category::ALL.map(Category::as_str),
        [
            "clothing",
            "shoes",
            "safety",
            "sport_gear",
            "tools",
            "tech",
            "overnight",
            "food",
            "other"
        ]
    );
    for c in Category::ALL {
        assert_eq!(Category::parse(c.as_str()), Some(c));
    }
    assert_eq!(Category::parse("x"), None);
}

#[test]
fn conditions_default_reads_from_empty_json() {
    let parsed = serde_json::from_str::<Conditions>("{}").ok();
    assert_eq!(parsed, Some(Conditions::default()));
}
