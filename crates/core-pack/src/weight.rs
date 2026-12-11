use std::collections::HashMap;

use serde::Serialize;
use uuid::Uuid;

use crate::model::{Gear, ModuleItem};

/// Weight of counted gear. Gear without a weight counts nowhere and is named.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WeightSum {
    /// Everything that has a weight.
    pub total_g: u64,
    /// Like `total_g`, without gear that is worn on the body.
    pub pack_g: u64,
    /// Names of gear without a weight, ordered like `sort_key`.
    pub missing: Vec<String>,
    /// Number of gear entries found; an entry with a count of 2 is one.
    pub gear_count: u32,
}

/// `items` whose gear is not in `gear` are skipped.
pub fn weight_of(items: &[ModuleItem], gear: &[Gear]) -> WeightSum {
    let by_id: HashMap<Uuid, &Gear> = gear.iter().map(|g| (g.id, g)).collect();
    let mut sum = WeightSum::default();
    for item in items {
        let Some(found) = by_id.get(&item.gear) else {
            continue;
        };
        sum.gear_count = sum.gear_count.saturating_add(1);
        match found.fields.weight_g {
            Some(weight) => {
                let grams = u64::from(weight) * u64::from(item.count);
                sum.total_g += grams;
                if !found.fields.worn {
                    sum.pack_g += grams;
                }
            }
            None => sum.missing.push(found.fields.name.clone()),
        }
    }
    sum.missing.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
    sum
}

/// Order of names in lists: case-insensitive with umlauts as their vowel and
/// ß as ss, as German dictionaries sort, then by the name itself.
pub fn sort_key(name: &str) -> (String, &str) {
    let mut key = String::with_capacity(name.len());
    for c in name.to_lowercase().chars() {
        match c {
            'ä' => key.push('a'),
            'ö' => key.push('o'),
            'ü' => key.push('u'),
            'ß' => key.push_str("ss"),
            other => key.push(other),
        }
    }
    (key, name)
}
