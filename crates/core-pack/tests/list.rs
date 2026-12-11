use core_pack::{
    Category, Conditions, DurationCondition, Gear, GearInput, LIST_FORMAT, ListData, Module,
    ModuleInput, ModuleItem, PackList, PackSport, RouteFacts, TourLength, applies, assemble,
    normalize,
};
use uuid::Uuid;

fn id_of(name: &str) -> Uuid {
    // Derived from the name, so every test gear and module has its own id.
    Uuid::from_u128(name.bytes().fold(1, |a, b| a * 31 + u128::from(b)))
}

fn gear(name: &str, category: Category, weight_g: Option<u32>, worn: bool) -> Gear {
    Gear {
        id: id_of(name),
        fields: GearInput {
            name: name.to_string(),
            category,
            weight_g,
            worn,
        },
    }
}

fn clothing(name: &str) -> Gear {
    gear(name, Category::Clothing, Some(100), false)
}

fn item(gear: &Gear, count: u32) -> ModuleItem {
    ModuleItem {
        gear: gear.id,
        count,
    }
}

fn module(name: &str, conditions: Conditions, items: Vec<ModuleItem>) -> Module {
    Module {
        id: id_of(&format!("module {name}")),
        fields: ModuleInput {
            name: name.to_string(),
            conditions,
            items,
        },
    }
}

fn always(name: &str, items: Vec<ModuleItem>) -> Module {
    module(name, Conditions::default(), items)
}

fn for_sport(sport: PackSport) -> Conditions {
    Conditions {
        sports: vec![sport],
        ..Conditions::default()
    }
}

fn route(sports: &[PackSport]) -> RouteFacts {
    RouteFacts {
        sports: sports.to_vec(),
        max_ele_m: None,
    }
}

fn sport_on(list: &PackList, sport: PackSport) -> bool {
    list.sports.iter().any(|s| s.sport == sport && s.on)
}

fn module_on(list: &PackList, name: &str) -> bool {
    list.modules.iter().any(|m| m.name == name && m.on)
}

fn names(list: &PackList) -> Vec<&str> {
    list.groups
        .iter()
        .flat_map(|g| g.items.iter().map(|i| i.name.as_str()))
        .collect()
}

#[test]
fn sports_come_from_the_route_and_can_be_overridden_both_ways() {
    let facts = route(&[PackSport::Mtb, PackSport::Hike]);
    let data = ListData {
        sports_on: vec![PackSport::SkiTour, PackSport::RoadBike],
        sports_off: vec![PackSport::Hike, PackSport::RoadBike],
        ..ListData::default()
    };
    let list = assemble(&facts, &data, &[], &[]);
    assert_eq!(
        list.sports.iter().map(|s| s.sport).collect::<Vec<_>>(),
        PackSport::ALL
    );
    assert!(sport_on(&list, PackSport::Mtb));
    assert!(!sport_on(&list, PackSport::Hike));
    assert!(sport_on(&list, PackSport::SkiTour));
    // In both lists: on wins.
    assert!(sport_on(&list, PackSport::RoadBike));
    assert!(!sport_on(&list, PackSport::Trekking));
    let from_route: Vec<PackSport> = list
        .sports
        .iter()
        .filter(|s| s.from_route)
        .map(|s| s.sport)
        .collect();
    assert_eq!(from_route, [PackSport::Mtb, PackSport::Hike]);
}

#[test]
fn each_condition_alone() {
    let sport = for_sport(PackSport::Mtb);
    assert!(applies(&sport, &[PackSport::Mtb], TourLength::Day, None));
    assert!(!applies(&sport, &[PackSport::Hike], TourLength::Day, None));
    assert!(!applies(&sport, &[], TourLength::Day, None));

    let multi_day = Conditions {
        duration: DurationCondition::MultiDay,
        ..Conditions::default()
    };
    assert!(!applies(&multi_day, &[], TourLength::Day, None));
    assert!(applies(&multi_day, &[], TourLength::MultiDay, None));
    assert!(applies(&multi_day, &[], TourLength::MultiDayTent, None));

    let tent = Conditions {
        duration: DurationCondition::Tent,
        ..Conditions::default()
    };
    assert!(!applies(&tent, &[], TourLength::Day, None));
    assert!(!applies(&tent, &[], TourLength::MultiDay, None));
    assert!(applies(&tent, &[], TourLength::MultiDayTent, None));

    let height = Conditions {
        min_ele_m: Some(2000),
        ..Conditions::default()
    };
    assert!(!applies(&height, &[], TourLength::Day, Some(1999.9)));
    assert!(applies(&height, &[], TourLength::Day, Some(2000.0)));
    assert!(!applies(&height, &[], TourLength::Day, None));

    let manual = Conditions {
        manual_only: true,
        ..Conditions::default()
    };
    assert!(!applies(
        &manual,
        &PackSport::ALL,
        TourLength::MultiDayTent,
        Some(9000.0)
    ));

    assert!(applies(&Conditions::default(), &[], TourLength::Day, None));
}

#[test]
fn conditions_combine_with_and() {
    let both = Conditions {
        sports: vec![PackSport::Mtb],
        duration: DurationCondition::MultiDay,
        ..Conditions::default()
    };
    assert!(applies(
        &both,
        &[PackSport::Mtb],
        TourLength::MultiDay,
        None
    ));
    assert!(!applies(&both, &[PackSport::Mtb], TourLength::Day, None));
    assert!(!applies(
        &both,
        &[PackSport::Hike],
        TourLength::MultiDay,
        None
    ));
}

#[test]
fn a_module_can_be_forced_on_and_off() {
    let jacket = clothing("Jacke");
    let lamp = clothing("Stirnlampe");
    let base = always("Basis", vec![item(&jacket, 1)]);
    let mtb = module("MTB", for_sport(PackSport::Mtb), vec![item(&lamp, 1)]);
    let data = ListData {
        modules_on: vec![mtb.id],
        modules_off: vec![base.id],
        ..ListData::default()
    };
    let list = assemble(
        &route(&[]),
        &data,
        &[base, mtb],
        &[jacket.clone(), lamp.clone()],
    );
    assert!(!module_on(&list, "Basis"));
    assert!(module_on(&list, "MTB"));
    assert_eq!(names(&list), ["Stirnlampe"]);
    let automatic: Vec<(&str, bool)> = list
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m.automatic))
        .collect();
    assert_eq!(automatic, [("Basis", true), ("MTB", false)]);
}

#[test]
fn a_module_in_both_lists_is_on() {
    let jacket = clothing("Jacke");
    let base = always("Basis", vec![item(&jacket, 1)]);
    let data = ListData {
        modules_on: vec![base.id],
        modules_off: vec![base.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[base], &[jacket]);
    assert!(module_on(&list, "Basis"));
}

#[test]
fn manual_only_module_is_off_until_ticked() {
    let tent = clothing("Zelt");
    let camping = module(
        "Camping",
        Conditions {
            manual_only: true,
            ..Conditions::default()
        },
        vec![item(&tent, 1)],
    );
    let gear = [tent];
    let list = assemble(
        &route(&PackSport::ALL),
        &ListData {
            length: TourLength::MultiDayTent,
            ..ListData::default()
        },
        std::slice::from_ref(&camping),
        &gear,
    );
    assert!(!module_on(&list, "Camping"));
    assert!(list.modules[0].manual_only);
    assert!(!list.modules[0].automatic);
    assert!(names(&list).is_empty());

    let ticked = ListData {
        modules_on: vec![camping.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &ticked, &[camping], &gear);
    assert!(module_on(&list, "Camping"));
    assert_eq!(names(&list), ["Zelt"]);
}

#[test]
fn height_module_without_elevation_can_be_ticked() {
    let down = clothing("Daunenjacke");
    let high = module(
        "Über 2000 m",
        Conditions {
            min_ele_m: Some(2000),
            ..Conditions::default()
        },
        vec![item(&down, 1)],
    );
    let gear = [down];
    let list = assemble(
        &route(&[]),
        &ListData::default(),
        std::slice::from_ref(&high),
        &gear,
    );
    assert!(!module_on(&list, "Über 2000 m"));

    let facts = RouteFacts {
        sports: vec![],
        max_ele_m: Some(2400.0),
    };
    let list = assemble(
        &facts,
        &ListData::default(),
        std::slice::from_ref(&high),
        &gear,
    );
    assert!(module_on(&list, "Über 2000 m"));

    let ticked = ListData {
        modules_on: vec![high.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &ticked, &[high], &gear);
    assert!(module_on(&list, "Über 2000 m"));
    assert_eq!(names(&list), ["Daunenjacke"]);
}

#[test]
fn modules_see_overridden_sports_and_length() {
    let tent = clothing("Zelt");
    let skis = clothing("Ski");
    let camping = module(
        "Zelten",
        Conditions {
            duration: DurationCondition::Tent,
            ..Conditions::default()
        },
        vec![item(&tent, 1)],
    );
    let ski = module(
        "Skitour",
        for_sport(PackSport::SkiTour),
        vec![item(&skis, 1)],
    );
    let data = ListData {
        length: TourLength::MultiDayTent,
        sports_on: vec![PackSport::SkiTour],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[camping, ski], &[tent, skis]);
    assert_eq!(list.length, TourLength::MultiDayTent);
    assert_eq!(names(&list), ["Ski", "Zelt"]);
}

#[test]
fn gear_in_two_modules_appears_once_with_the_largest_count() {
    let tube = gear("Schlauch", Category::Tools, None, false);
    let base = always("Basis", vec![item(&tube, 1)]);
    let mtb = always("MTB", vec![item(&tube, 2)]);
    let list = assemble(&route(&[]), &ListData::default(), &[mtb, base], &[tube]);
    assert_eq!(list.total, 1);
    let entry = &list.groups[0].items[0];
    assert_eq!(entry.count, 2);
    assert_eq!(entry.sources, ["Basis", "MTB"]);
    assert!(!entry.by_hand);
}

#[test]
fn gear_twice_in_one_module_appears_once() {
    let tube = clothing("Schlauch");
    let base = always("Basis", vec![item(&tube, 1), item(&tube, 3)]);
    let list = assemble(&route(&[]), &ListData::default(), &[base], &[tube]);
    assert_eq!(list.total, 1);
    let entry = &list.groups[0].items[0];
    assert_eq!(entry.count, 3);
    assert_eq!(entry.sources, ["Basis"]);
}

#[test]
fn removed_gear_is_gone_and_listed_as_removed() {
    let jacket = clothing("Jacke");
    let lamp = clothing("Stirnlampe");
    let base = always("Basis", vec![item(&lamp, 1), item(&jacket, 1)]);
    let data = ListData {
        removed: vec![lamp.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[base], &[jacket, lamp.clone()]);
    assert_eq!(names(&list), ["Jacke"]);
    assert_eq!(list.removed.len(), 1);
    assert_eq!(list.removed[0].id, lamp.id);
    assert_eq!(list.removed[0].name, "Stirnlampe");
    assert_eq!(list.total, 1);
}

#[test]
fn removed_gear_no_module_brings_is_not_listed() {
    let jacket = clothing("Jacke");
    let lamp = clothing("Stirnlampe");
    let mtb = module("MTB", for_sport(PackSport::Mtb), vec![item(&lamp, 1)]);
    let data = ListData {
        removed: vec![lamp.id, jacket.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[mtb], &[jacket, lamp]);
    assert!(names(&list).is_empty());
    assert!(list.removed.is_empty());
}

#[test]
fn removed_names_are_sorted() {
    let a = clothing("Zelt");
    let b = clothing("Ärmlinge");
    let c = clothing("Brille");
    let base = always("Basis", vec![item(&a, 1), item(&b, 1), item(&c, 1)]);
    let data = ListData {
        removed: vec![a.id, b.id, c.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[base], &[a, b, c]);
    let removed: Vec<&str> = list.removed.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(removed, ["Ärmlinge", "Brille", "Zelt"]);
}

#[test]
fn added_gear_joins_with_by_hand_and_no_sources() {
    let jacket = clothing("Jacke");
    let data = ListData {
        added: vec![item(&jacket, 2)],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[], &[jacket]);
    let entry = &list.groups[0].items[0];
    assert_eq!(entry.name, "Jacke");
    assert_eq!(entry.count, 2);
    assert!(entry.by_hand);
    assert!(entry.sources.is_empty());
}

#[test]
fn added_gear_already_in_a_module_keeps_sources_and_the_larger_count() {
    let tube = clothing("Schlauch");
    let jacket = clothing("Jacke");
    let mtb = always("MTB", vec![item(&tube, 2), item(&jacket, 1)]);
    let data = ListData {
        added: vec![item(&tube, 1), item(&jacket, 3)],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[mtb], &[tube, jacket]);
    let items = &list.groups[0].items;
    assert_eq!(items[0].name, "Jacke");
    assert_eq!(items[0].count, 3);
    assert_eq!(items[0].sources, ["MTB"]);
    assert!(items[0].by_hand);
    assert_eq!(items[1].name, "Schlauch");
    assert_eq!(items[1].count, 2);
    assert_eq!(items[1].sources, ["MTB"]);
    assert!(items[1].by_hand);
}

#[test]
fn added_wins_over_removed() {
    let jacket = clothing("Jacke");
    let base = always("Basis", vec![item(&jacket, 1)]);
    let data = ListData {
        removed: vec![jacket.id],
        added: vec![item(&jacket, 1)],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[base], &[jacket]);
    assert_eq!(names(&list), ["Jacke"]);
    assert!(list.removed.is_empty());
}

#[test]
fn checked_counts_only_what_is_in_the_list() {
    let jacket = clothing("Jacke");
    let lamp = clothing("Stirnlampe");
    let base = always("Basis", vec![item(&jacket, 1)]);
    let mtb = module("MTB", for_sport(PackSport::Mtb), vec![item(&lamp, 1)]);
    let gear = [jacket.clone(), lamp.clone()];
    let modules = [base, mtb];
    let mut data = ListData {
        checked: vec![lamp.id, jacket.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &modules, &gear);
    assert_eq!((list.packed, list.total), (1, 1));
    assert!(list.groups[0].items[0].checked);

    data.sports_on = vec![PackSport::Mtb];
    let list = assemble(&route(&[]), &data, &modules, &gear);
    assert_eq!((list.packed, list.total), (2, 2));
    assert!(list.groups[0].items.iter().all(|i| i.checked));
}

#[test]
fn deleted_gear_and_modules_are_skipped() {
    let jacket = clothing("Jacke");
    let gone = clothing("Weg");
    let base = always("Basis", vec![item(&jacket, 1), item(&gone, 1)]);
    let gone_module = Uuid::from_u128(7);
    let data = ListData {
        modules_on: vec![gone_module],
        modules_off: vec![Uuid::from_u128(8)],
        removed: vec![gone.id, Uuid::from_u128(9)],
        added: vec![item(&gone, 2)],
        checked: vec![gone.id, jacket.id],
        ..ListData::default()
    };
    let list = assemble(&route(&[]), &data, &[base], &[jacket]);
    assert_eq!(names(&list), ["Jacke"]);
    assert_eq!((list.packed, list.total), (1, 1));
    assert_eq!(list.modules.len(), 1);
    assert!(list.removed.is_empty());
    assert_eq!(list.weight.gear_count, 1);
}

#[test]
fn groups_follow_category_order_then_name() {
    let tube = gear("Schlauch", Category::Tools, None, false);
    let pump = gear("Pumpe", Category::Tools, None, false);
    let jacket = gear("jacke", Category::Clothing, None, false);
    let armlets = gear("Ärmlinge", Category::Clothing, None, false);
    let shoes = gear("Schuhe", Category::Shoes, None, false);
    let base = always(
        "Basis",
        vec![
            item(&tube, 1),
            item(&shoes, 1),
            item(&jacket, 1),
            item(&pump, 1),
            item(&armlets, 1),
        ],
    );
    let list = assemble(
        &route(&[]),
        &ListData::default(),
        &[base],
        &[tube, pump, jacket, armlets, shoes],
    );
    let categories: Vec<Category> = list.groups.iter().map(|g| g.category).collect();
    assert_eq!(
        categories,
        [Category::Clothing, Category::Shoes, Category::Tools]
    );
    assert_eq!(
        names(&list),
        ["Ärmlinge", "jacke", "Schuhe", "Pumpe", "Schlauch"]
    );
}

#[test]
fn modules_are_sorted_by_name() {
    let modules = [
        always("Regen", vec![]),
        always("Über 2000 m", vec![]),
        always("Basis", vec![]),
    ];
    let list = assemble(&route(&[]), &ListData::default(), &modules, &[]);
    let names: Vec<&str> = list.modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Basis", "Regen", "Über 2000 m"]);
}

#[test]
fn empty_inputs_give_an_empty_list_with_six_sports() {
    let list = assemble(&route(&[]), &ListData::default(), &[], &[]);
    assert_eq!(list.length, TourLength::Day);
    assert_eq!(list.sports.len(), 6);
    assert!(list.sports.iter().all(|s| !s.on && !s.from_route));
    assert!(list.modules.is_empty());
    assert!(list.groups.is_empty());
    assert!(list.removed.is_empty());
    assert_eq!((list.packed, list.total), (0, 0));
    assert_eq!(list.weight, core_pack::WeightSum::default());
}

#[test]
fn weight_separates_worn_and_names_missing() {
    let helmet = gear("Helm", Category::Safety, Some(300), true);
    let jacket = gear("Jacke", Category::Clothing, Some(310), false);
    let tube = gear("Schlauch", Category::Tools, None, false);
    let base = always(
        "Basis",
        vec![item(&helmet, 1), item(&jacket, 1), item(&tube, 2)],
    );
    let list = assemble(
        &route(&[]),
        &ListData::default(),
        &[base],
        &[helmet, jacket, tube],
    );
    assert_eq!(list.weight.total_g, 610);
    assert_eq!(list.weight.pack_g, 310);
    assert_eq!(list.weight.missing, ["Schlauch"]);
    assert_eq!(list.weight.gear_count, 3);
}

#[test]
fn normalize_drops_overrides_that_equal_the_route() {
    let facts = route(&[PackSport::Mtb]);
    let data = ListData {
        sports_on: vec![PackSport::Mtb, PackSport::SkiTour],
        sports_off: vec![PackSport::Hike],
        ..ListData::default()
    };
    let normal = normalize(data, &facts, &[]);
    assert_eq!(normal.format, LIST_FORMAT);
    assert_eq!(normal.sports_on, [PackSport::SkiTour]);
    assert!(normal.sports_off.is_empty());
}

#[test]
fn normalize_keeps_the_meaning_of_a_sport_in_both_lists() {
    let facts = route(&[PackSport::Mtb]);
    let data = ListData {
        sports_on: vec![PackSport::Mtb, PackSport::Hike, PackSport::Hike],
        sports_off: vec![PackSport::Mtb, PackSport::Hike, PackSport::Mtb],
        ..ListData::default()
    };
    let before = assemble(&facts, &data, &[], &[]);
    let normal = normalize(data, &facts, &[]);
    assert_eq!(normal.sports_on, [PackSport::Hike]);
    assert!(normal.sports_off.is_empty());
    assert_eq!(assemble(&facts, &normal, &[], &[]).sports, before.sports);
}

#[test]
fn normalize_drops_module_overrides_that_equal_the_conditions_but_keeps_unknown_modules() {
    let base = always("Basis", vec![]);
    let mtb = module("MTB", for_sport(PackSport::Mtb), vec![]);
    let ski = module("Skitour", for_sport(PackSport::SkiTour), vec![]);
    let unknown_on = Uuid::from_u128(7);
    let unknown_off = Uuid::from_u128(8);
    let modules = [base.clone(), mtb.clone(), ski.clone()];
    let data = ListData {
        // The sport override makes the ski module apply on its own.
        sports_on: vec![PackSport::SkiTour],
        modules_on: vec![base.id, unknown_on, mtb.id, ski.id],
        modules_off: vec![unknown_off, base.id, mtb.id],
        ..ListData::default()
    };
    let facts = route(&[]);
    let before = assemble(&facts, &data, &modules, &[]);
    let normal = normalize(data, &facts, &modules);
    assert_eq!(normal.modules_on, [unknown_on, mtb.id]);
    assert_eq!(normal.modules_off, [unknown_off]);
    assert_eq!(assemble(&facts, &normal, &modules, &[]), before);
}

#[test]
fn normalize_merges_added_and_clears_removed_of_added_gear() {
    let jacket = clothing("Jacke");
    let lamp = clothing("Stirnlampe");
    let tube = clothing("Schlauch");
    let data = ListData {
        removed: vec![lamp.id, jacket.id, lamp.id, tube.id],
        added: vec![
            item(&jacket, 1),
            item(&tube, 0),
            item(&jacket, 3),
            item(&jacket, 2),
        ],
        checked: vec![tube.id, jacket.id, tube.id],
        ..ListData::default()
    };
    let normal = normalize(data, &route(&[]), &[]);
    assert_eq!(normal.added, [item(&jacket, 3), item(&tube, 1)]);
    assert_eq!(normal.removed, [lamp.id]);
    assert_eq!(normal.checked, [tube.id, jacket.id]);
}

#[test]
fn list_data_reads_from_empty_json() {
    let data: ListData = serde_json::from_str("{}").unwrap();
    assert_eq!(data, ListData::default());
    assert_eq!(data.length, TourLength::Day);
}

#[test]
fn list_data_round_trips_in_snake_case() {
    let data = ListData {
        format: LIST_FORMAT,
        length: TourLength::MultiDayTent,
        sports_on: vec![PackSport::SkiTour],
        ..ListData::default()
    };
    let json = serde_json::to_value(&data).unwrap();
    assert_eq!(json["length"], "multi_day_tent");
    assert_eq!(json["sports_on"][0], "ski_tour");
    let back: ListData = serde_json::from_value(json).unwrap();
    assert_eq!(back, data);
}

#[test]
fn a_module_item_with_count_zero_counts_as_one() {
    // Only reachable with unvalidated stored module data.
    let tube = gear("Schlauch", Category::Tools, None, false);
    let jacket = gear("Jacke", Category::Clothing, Some(310), false);
    let base = always("Basis", vec![item(&tube, 0), item(&jacket, 0)]);
    let list = assemble(&route(&[]), &ListData::default(), &[base], &[tube, jacket]);
    let counts: Vec<(&str, u32)> = list
        .groups
        .iter()
        .flat_map(|g| g.items.iter().map(|i| (i.name.as_str(), i.count)))
        .collect();
    assert_eq!(counts, [("Jacke", 1), ("Schlauch", 1)]);
    assert_eq!(list.weight.total_g, 310);
    assert_eq!(list.weight.missing, ["Schlauch"]);
    assert_eq!(list.weight.gear_count, 2);
}
