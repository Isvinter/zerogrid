use core_pack::{Category, Gear, GearInput, ModuleItem, WeightSum, sort_key, weight_of};
use uuid::Uuid;

fn gear(name: &str, weight_g: Option<u32>, worn: bool) -> Gear {
    Gear {
        // Derived from the name, so every test gear has its own id.
        id: Uuid::from_u128(name.bytes().fold(1, |a, b| a * 31 + u128::from(b))),
        fields: GearInput {
            name: name.to_string(),
            category: Category::Clothing,
            weight_g,
            worn,
        },
    }
}

fn item(gear: &Gear, count: u32) -> ModuleItem {
    ModuleItem {
        gear: gear.id,
        count,
    }
}

#[test]
fn sums_weight_times_count() {
    let jacket = gear("Jacke", Some(310), false);
    let tube = gear("Schlauch", Some(120), false);
    let items = [item(&jacket, 1), item(&tube, 2)];
    let sum = weight_of(&items, &[jacket, tube]);
    assert_eq!(sum.total_g, 550);
    assert_eq!(sum.pack_g, 550);
    assert_eq!(sum.gear_count, 2);
}

#[test]
fn the_page_reads_the_gear_count_by_its_name() {
    let tube = gear("Schlauch", Some(120), false);
    let sum = weight_of(&[item(&tube, 2)], &[tube]);
    let json = serde_json::to_value(&sum).unwrap();
    assert_eq!(json["gear_count"], 1);
    assert!(json.get("pieces").is_none(), "{json}");
}

#[test]
fn worn_gear_counts_in_total_only() {
    let helmet = gear("Helm", Some(300), true);
    let items = [item(&helmet, 1)];
    let sum = weight_of(&items, &[helmet]);
    assert_eq!(sum.total_g, 300);
    assert_eq!(sum.pack_g, 0);
}

#[test]
fn gear_without_weight_is_named_and_not_summed() {
    let lamp = gear("Stirnlampe", None, false);
    let tube = gear("schlauch", None, false);
    let jacket = gear("Jacke", Some(310), false);
    let items = [item(&lamp, 1), item(&tube, 1), item(&jacket, 1)];
    let sum = weight_of(&items, &[lamp, tube, jacket]);
    assert_eq!(sum.total_g, 310);
    assert_eq!(sum.missing, ["schlauch", "Stirnlampe"]);
}

#[test]
fn unknown_gear_is_skipped() {
    let jacket = gear("Jacke", Some(310), false);
    let items = [
        item(&jacket, 1),
        ModuleItem {
            gear: Uuid::from_u128(0),
            count: 3,
        },
    ];
    let sum = weight_of(&items, &[jacket]);
    assert_eq!(sum.gear_count, 1);
    assert_eq!(sum.total_g, 310);
    assert!(sum.missing.is_empty());
}

#[test]
fn empty_items_give_zero() {
    assert_eq!(weight_of(&[], &[]), WeightSum::default());
}

#[test]
fn large_sum_does_not_overflow() {
    let anvil = gear("Amboss", Some(100_000), false);
    let items: Vec<ModuleItem> = (0..1000).map(|_| item(&anvil, 99)).collect();
    let sum = weight_of(&items, &[anvil]);
    assert_eq!(sum.total_g, 9_900_000_000);
}

#[test]
fn umlauts_sort_like_their_vowels() {
    let mut names = [
        "Zelt",
        "Überschuhe",
        "Ärmlinge",
        "Armlinge",
        "Socken",
        "Öl",
        "Straße",
    ];
    names.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
    assert_eq!(
        names,
        [
            "Armlinge",
            "Ärmlinge",
            "Öl",
            "Socken",
            "Straße",
            "Überschuhe",
            "Zelt"
        ]
    );
    assert_eq!(sort_key("ÄÖÜẞ").0, "aouss");
}
