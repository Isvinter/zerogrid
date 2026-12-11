use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{Category, Conditions, DurationCondition, Gear, Module, ModuleItem, PackSport};
use crate::weight::{WeightSum, sort_key, weight_of};

/// How long a tour lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TourLength {
    #[default]
    Day,
    MultiDay,
    MultiDayTent,
}

/// What the user set on a packing list; everything else is computed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ListData {
    #[serde(default)]
    pub format: u32,
    #[serde(default)]
    pub length: TourLength,
    #[serde(default)]
    pub sports_on: Vec<PackSport>,
    #[serde(default)]
    pub sports_off: Vec<PackSport>,
    #[serde(default)]
    pub modules_on: Vec<Uuid>,
    #[serde(default)]
    pub modules_off: Vec<Uuid>,
    /// Gear struck from this list.
    #[serde(default)]
    pub removed: Vec<Uuid>,
    /// Gear taken along by hand.
    #[serde(default)]
    pub added: Vec<ModuleItem>,
    #[serde(default)]
    pub checked: Vec<Uuid>,
}

pub const LIST_FORMAT: u32 = 1;

/// What a packing list takes from its route.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteFacts {
    pub sports: Vec<PackSport>,
    pub max_ele_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SportState {
    pub sport: PackSport,
    pub on: bool,
    pub from_route: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModuleState {
    pub id: Uuid,
    pub name: String,
    pub on: bool,
    /// What the conditions give on their own.
    pub automatic: bool,
    pub manual_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListItem {
    pub id: Uuid,
    pub name: String,
    pub weight_g: Option<u32>,
    pub worn: bool,
    pub count: u32,
    pub checked: bool,
    /// Names of the modules that bring this gear, ordered like `sort_key`.
    pub sources: Vec<String>,
    /// Also taken along by hand.
    pub by_hand: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListGroup {
    pub category: Category,
    pub items: Vec<ListItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RemovedItem {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PackList {
    pub length: TourLength,
    /// All six sports, in the order of `PackSport::ALL`.
    pub sports: Vec<SportState>,
    /// Every module given, ordered by name like `sort_key`.
    pub modules: Vec<ModuleState>,
    /// In the order of `Category::ALL` without empty ones; inside by name.
    pub groups: Vec<ListGroup>,
    /// Struck gear that would be in the list otherwise, ordered by name.
    pub removed: Vec<RemovedItem>,
    pub weight: WeightSum,
    /// Gear entries, not pieces.
    pub packed: u32,
    pub total: u32,
}

/// Whether a module's conditions hold for these sports, this length and this height.
pub fn applies(
    conditions: &Conditions,
    sports: &[PackSport],
    length: TourLength,
    max_ele_m: Option<f64>,
) -> bool {
    if conditions.manual_only {
        return false;
    }
    if !conditions.sports.is_empty() && !conditions.sports.iter().any(|s| sports.contains(s)) {
        return false;
    }
    let length_fits = match conditions.duration {
        DurationCondition::Any => true,
        DurationCondition::MultiDay => length != TourLength::Day,
        DurationCondition::Tent => length == TourLength::MultiDayTent,
    };
    if !length_fits {
        return false;
    }
    match conditions.min_ele_m {
        None => true,
        Some(min) => max_ele_m.is_some_and(|ele| ele >= f64::from(min)),
    }
}

/// The sports that are on: the route's, overridden by hand; on wins over off.
fn active_sports(facts: &RouteFacts, data: &ListData) -> Vec<PackSport> {
    PackSport::ALL
        .into_iter()
        .filter(|s| {
            data.sports_on.contains(s) || (!data.sports_off.contains(s) && facts.sports.contains(s))
        })
        .collect()
}

fn module_on(module: &Module, automatic: bool, data: &ListData) -> bool {
    data.modules_on.contains(&module.id) || (!data.modules_off.contains(&module.id) && automatic)
}

struct Entry {
    count: u32,
    sources: Vec<String>,
    by_hand: bool,
}

pub fn assemble(
    facts: &RouteFacts,
    data: &ListData,
    modules: &[Module],
    gear: &[Gear],
) -> PackList {
    let sports_active = active_sports(facts, data);
    let sports = PackSport::ALL
        .into_iter()
        .map(|sport| SportState {
            sport,
            on: sports_active.contains(&sport),
            from_route: facts.sports.contains(&sport),
        })
        .collect();

    let mut module_states: Vec<ModuleState> = modules
        .iter()
        .map(|module| {
            let conditions = &module.fields.conditions;
            let automatic = applies(conditions, &sports_active, data.length, facts.max_ele_m);
            ModuleState {
                id: module.id,
                name: module.fields.name.clone(),
                on: module_on(module, automatic, data),
                automatic,
                manual_only: conditions.manual_only,
            }
        })
        .collect();

    let by_id: HashMap<Uuid, &Gear> = gear.iter().map(|g| (g.id, g)).collect();

    // Gear the modules that are on bring, before striking and adding.
    let mut entries: HashMap<Uuid, Entry> = HashMap::new();
    for (module, state) in modules.iter().zip(&module_states) {
        if !state.on {
            continue;
        }
        for item in &module.fields.items {
            if !by_id.contains_key(&item.gear) {
                continue;
            }
            let entry = entries.entry(item.gear).or_insert(Entry {
                count: 0,
                sources: Vec::new(),
                by_hand: false,
            });
            // A count of 0 only comes from unvalidated stored data: one, as by hand.
            entry.count = entry.count.max(item.count.max(1));
            if !entry.sources.contains(&module.fields.name) {
                entry.sources.push(module.fields.name.clone());
            }
        }
    }

    let added: HashSet<Uuid> = data.added.iter().map(|a| a.gear).collect();
    let mut removed: Vec<RemovedItem> = Vec::new();
    for id in &data.removed {
        if added.contains(id) {
            continue;
        }
        if entries.remove(id).is_some()
            && let Some(found) = by_id.get(id)
        {
            removed.push(RemovedItem {
                id: *id,
                name: found.fields.name.clone(),
            });
        }
    }
    removed.sort_by(|a, b| sort_key(&a.name).cmp(&sort_key(&b.name)));

    for item in &data.added {
        if !by_id.contains_key(&item.gear) {
            continue;
        }
        let entry = entries.entry(item.gear).or_insert(Entry {
            count: 0,
            sources: Vec::new(),
            by_hand: true,
        });
        entry.count = entry.count.max(item.count.max(1));
        entry.by_hand = true;
    }

    let checked: HashSet<Uuid> = data.checked.iter().copied().collect();
    let mut groups: Vec<ListGroup> = Category::ALL
        .into_iter()
        .map(|category| ListGroup {
            category,
            items: Vec::new(),
        })
        .collect();
    let mut final_items: Vec<ModuleItem> = Vec::with_capacity(entries.len());
    for (id, mut entry) in entries {
        let Some(found) = by_id.get(&id) else {
            continue;
        };
        let Some(group) = groups
            .iter_mut()
            .find(|g| g.category == found.fields.category)
        else {
            continue;
        };
        entry.sources.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
        final_items.push(ModuleItem {
            gear: id,
            count: entry.count,
        });
        group.items.push(ListItem {
            id,
            name: found.fields.name.clone(),
            weight_g: found.fields.weight_g,
            worn: found.fields.worn,
            count: entry.count,
            checked: checked.contains(&id),
            sources: entry.sources,
            by_hand: entry.by_hand,
        });
    }
    groups.retain(|g| !g.items.is_empty());
    let mut total: u32 = 0;
    let mut packed: u32 = 0;
    for group in &mut groups {
        group.items.sort_by(|a, b| {
            sort_key(&a.name)
                .cmp(&sort_key(&b.name))
                .then(a.id.cmp(&b.id))
        });
        for item in &group.items {
            total = total.saturating_add(1);
            if item.checked {
                packed = packed.saturating_add(1);
            }
        }
    }

    module_states.sort_by(|a, b| sort_key(&a.name).cmp(&sort_key(&b.name)));

    PackList {
        length: data.length,
        sports,
        modules: module_states,
        groups,
        removed,
        weight: weight_of(&final_items, gear),
        packed,
        total,
    }
}

/// Keeps the first of each value.
fn dedup<T: PartialEq + Copy>(values: &[T]) -> Vec<T> {
    let mut out: Vec<T> = Vec::with_capacity(values.len());
    for value in values {
        if !out.contains(value) {
            out.push(*value);
        }
    }
    out
}

/// Drops what says nothing: overrides equal to the automatic value, duplicates,
/// and nothing else. Unknown gear and module ids stay.
pub fn normalize(data: ListData, facts: &RouteFacts, modules: &[Module]) -> ListData {
    // A sport in both lists counts as on, so it leaves `sports_off`.
    let sports_on: Vec<PackSport> = dedup(&data.sports_on)
        .into_iter()
        .filter(|s| !facts.sports.contains(s))
        .collect();
    let sports_off: Vec<PackSport> = dedup(&data.sports_off)
        .into_iter()
        .filter(|s| facts.sports.contains(s) && !data.sports_on.contains(s))
        .collect();
    let sports_active = active_sports(facts, &data);

    let automatic: HashMap<Uuid, bool> = modules
        .iter()
        .map(|m| {
            let auto = applies(
                &m.fields.conditions,
                &sports_active,
                data.length,
                facts.max_ele_m,
            );
            (m.id, auto)
        })
        .collect();
    let modules_on: Vec<Uuid> = dedup(&data.modules_on)
        .into_iter()
        .filter(|id| automatic.get(id) != Some(&true))
        .collect();
    let modules_off: Vec<Uuid> = dedup(&data.modules_off)
        .into_iter()
        .filter(|id| match automatic.get(id) {
            None => true,
            Some(auto) => *auto && !data.modules_on.contains(id),
        })
        .collect();

    let mut added: Vec<ModuleItem> = Vec::with_capacity(data.added.len());
    for item in &data.added {
        let count = item.count.max(1);
        match added.iter_mut().find(|a| a.gear == item.gear) {
            Some(existing) => existing.count = existing.count.max(count),
            None => added.push(ModuleItem {
                gear: item.gear,
                count,
            }),
        }
    }
    let removed: Vec<Uuid> = dedup(&data.removed)
        .into_iter()
        .filter(|id| !added.iter().any(|a| a.gear == *id))
        .collect();

    ListData {
        format: LIST_FORMAT,
        length: data.length,
        sports_on,
        sports_off,
        modules_on,
        modules_off,
        removed,
        added,
        checked: dedup(&data.checked),
    }
}
