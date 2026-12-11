//! The packing list of a saved route: what the user set on it is stored with
//! `core-storage`, everything else is assembled by `core-pack` from the route,
//! the gear and the modules each time it is read.
//!
//! Each step reads all it needs and writes under one lock. The list is written
//! only when a step changes what is stored; opening a list writes nothing. A
//! list written by a newer version, or one that cannot be read, is neither
//! shown nor changed; it can only be deleted.

use core_pack::{
    COUNT_MAX, Gear, LIST_FORMAT, ListData, Module, ModuleItem, PackError, PackList, PackSport,
    RouteFacts, TourLength, assemble, normalize, sort_key,
};
use core_storage::{PackListRow, Storage, StorageError};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, now_ms};
use crate::pack::{read_gear, read_modules};

/// The packing list of a route as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PackListView {
    pub route_id: Uuid,
    pub route_name: String,
    /// Whether the list is stored; it is from its first change on.
    pub exists: bool,
    /// Whether the account has modules at all.
    pub has_modules: bool,
    pub list: PackList,
}

/// A stored packing list in the overview of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackListSummary {
    pub route_id: Uuid,
    pub route_name: String,
    /// As in [`PackList`]; both 0 for a list that cannot be read.
    pub packed: u32,
    pub total: u32,
}

impl App {
    /// The stored lists of the account whose route lives here and has its
    /// plan, ordered by the name of the route; writes nothing. A list that
    /// cannot be read is there with nothing packed of nothing, so that it
    /// can be opened and deleted.
    pub fn pack_lists(&self) -> Result<Vec<PackListSummary>, AppError> {
        let inner = self.shared.inner();
        let storage = &inner.storage;
        let rows = storage.pack_lists()?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let routes = storage.list_routes()?;
        let gear = read_gear(storage)?;
        let modules: Vec<Module> = read_modules(storage, &gear)?
            .into_iter()
            .map(|view| view.module)
            .collect();
        let mut summaries = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(record) = routes.iter().find(|r| r.id == row.route_id) else {
                continue;
            };
            let plan = match storage.route_plan(row.route_id) {
                Ok(plan) => plan,
                Err(StorageError::NotFound(_)) => continue,
                Err(e) => return Err(e.into()),
            };
            let (packed, total) = match read_list(&row) {
                Ok(data) => {
                    let facts = route_facts(&plan, &record.profile);
                    let data = normalize(data, &facts, &modules);
                    let list = assemble(&facts, &data, &modules, &gear);
                    (list.packed, list.total)
                }
                Err(AppError::PackListUnreadable) => (0, 0),
                Err(e) => return Err(e),
            };
            summaries.push(PackListSummary {
                route_id: row.route_id,
                route_name: record.name.clone(),
                packed,
                total,
            });
        }
        summaries.sort_by(|a, b| sort_key(&a.route_name).cmp(&sort_key(&b.route_name)));
        Ok(summaries)
    }

    /// The list of `route` as it is now; writes nothing.
    pub fn pack_list(&self, route: Uuid) -> Result<PackListView, AppError> {
        self.pack_step(route, |_, _| Ok(()))
    }

    pub fn set_pack_length(
        &self,
        route: Uuid,
        length: TourLength,
    ) -> Result<PackListView, AppError> {
        self.pack_step(route, |data, _| {
            data.length = length;
            Ok(())
        })
    }

    /// Switches a sport on or off; back to what the route gives drops the override.
    pub fn set_pack_sport(
        &self,
        route: Uuid,
        sport: PackSport,
        on: bool,
    ) -> Result<PackListView, AppError> {
        self.pack_step(route, |data, loaded| {
            let automatic = loaded.facts.sports.contains(&sport);
            data.sports_on.retain(|s| *s != sport);
            data.sports_off.retain(|s| *s != sport);
            if on != automatic {
                if on {
                    data.sports_on.push(sport);
                } else {
                    data.sports_off.push(sport);
                }
            }
            Ok(())
        })
    }

    /// Switches a module on or off; back to what its conditions give drops
    /// the override.
    pub fn set_pack_module(
        &self,
        route: Uuid,
        module: Uuid,
        on: bool,
    ) -> Result<PackListView, AppError> {
        self.pack_step(route, |data, loaded| {
            let automatic = loaded
                .assemble(data)
                .modules
                .into_iter()
                .find(|m| m.id == module)
                .map(|m| m.automatic)
                .ok_or(StorageError::NotFound(module))?;
            data.modules_on.retain(|m| *m != module);
            data.modules_off.retain(|m| *m != module);
            if on != automatic {
                if on {
                    data.modules_on.push(module);
                } else {
                    data.modules_off.push(module);
                }
            }
            Ok(())
        })
    }

    pub fn set_pack_checked(
        &self,
        route: Uuid,
        gear: Uuid,
        checked: bool,
    ) -> Result<PackListView, AppError> {
        self.pack_step(route, |data, loaded| {
            loaded.known_gear(gear)?;
            data.checked.retain(|g| *g != gear);
            if checked {
                data.checked.push(gear);
            }
            Ok(())
        })
    }

    pub fn reset_pack_checks(&self, route: Uuid) -> Result<PackListView, AppError> {
        self.pack_step(route, |data, _| {
            data.checked.clear();
            Ok(())
        })
    }

    /// Takes a piece of gear out of the list: no longer by hand, and struck
    /// if modules still bring it.
    pub fn remove_pack_item(&self, route: Uuid, gear: Uuid) -> Result<PackListView, AppError> {
        self.pack_step(route, |data, loaded| {
            data.added.retain(|a| a.gear != gear);
            let still_listed = loaded
                .assemble(data)
                .groups
                .iter()
                .any(|g| g.items.iter().any(|i| i.id == gear));
            if still_listed {
                data.removed.push(gear);
            }
            Ok(())
        })
    }

    /// Brings struck gear back.
    pub fn restore_pack_item(&self, route: Uuid, gear: Uuid) -> Result<PackListView, AppError> {
        self.pack_step(route, |data, _| {
            data.removed.retain(|g| *g != gear);
            Ok(())
        })
    }

    /// Takes `count` pieces of a piece of gear along by hand.
    pub fn add_pack_item(
        &self,
        route: Uuid,
        gear: Uuid,
        count: u32,
    ) -> Result<PackListView, AppError> {
        if count == 0 || count > COUNT_MAX {
            return Err(PackError::Count.into());
        }
        self.pack_step(route, |data, loaded| {
            loaded.known_gear(gear)?;
            match data.added.iter_mut().find(|a| a.gear == gear) {
                Some(item) => item.count = count,
                None => data.added.push(ModuleItem { gear, count }),
            }
            data.removed.retain(|g| *g != gear);
            Ok(())
        })
    }

    /// Deletes the stored list, also one that cannot be read; the route keeps
    /// the list it would have without it.
    pub fn delete_pack_list(&self, route: Uuid) -> Result<PackListView, AppError> {
        let (view, deleted) = {
            let mut inner = self.shared.inner();
            let loaded = load(&inner.storage, route)?;
            let deleted = loaded.row.is_some();
            if deleted {
                inner.storage.delete_pack_list(route, now_ms())?;
            }
            (loaded.view(false, &ListData::default()), deleted)
        };
        if deleted {
            self.shared.changed_locally();
        }
        Ok(view)
    }

    /// Reads the list of `route`, applies `change` to what is stored and
    /// writes the result if it differs from it.
    fn pack_step(
        &self,
        route: Uuid,
        change: impl FnOnce(&mut ListData, &Loaded) -> Result<(), AppError>,
    ) -> Result<PackListView, AppError> {
        let (view, written) = {
            let mut inner = self.shared.inner();
            let loaded = load(&inner.storage, route)?;
            let stored = loaded.stored_data()?;
            let exists = stored.is_some();
            let stored = stored.unwrap_or_default();
            let before = normalize(stored.clone(), &loaded.facts, &loaded.modules);
            let mut data = stored;
            change(&mut data, &loaded)?;
            let data = normalize(data, &loaded.facts, &loaded.modules);
            if data == before {
                (loaded.view(exists, &data), false)
            } else {
                let json = serde_json::to_string(&data)
                    .map_err(|e| StorageError::Invalid(e.to_string()))?;
                inner.storage.put_pack_list(route, &json, now_ms())?;
                (loaded.view(true, &data), true)
            }
        };
        if written {
            self.shared.changed_locally();
        }
        Ok(view)
    }
}

/// What a step of a list reads before it changes anything.
struct Loaded {
    route_id: Uuid,
    route_name: String,
    facts: RouteFacts,
    gear: Vec<Gear>,
    modules: Vec<Module>,
    row: Option<PackListRow>,
}

impl Loaded {
    /// What is stored of the list; `None` if there is no list.
    fn stored_data(&self) -> Result<Option<ListData>, AppError> {
        self.row.as_ref().map(read_list).transpose()
    }

    fn assemble(&self, data: &ListData) -> PackList {
        assemble(&self.facts, data, &self.modules, &self.gear)
    }

    fn known_gear(&self, id: Uuid) -> Result<(), StorageError> {
        if self.gear.iter().any(|g| g.id == id) {
            Ok(())
        } else {
            Err(StorageError::NotFound(id))
        }
    }

    fn view(&self, exists: bool, data: &ListData) -> PackListView {
        PackListView {
            route_id: self.route_id,
            route_name: self.route_name.clone(),
            exists,
            has_modules: !self.modules.is_empty(),
            list: self.assemble(data),
        }
    }
}

/// What is stored of a list; [`AppError::PackListUnreadable`] if it cannot
/// be read or was written by a newer version.
fn read_list(row: &PackListRow) -> Result<ListData, AppError> {
    let data: ListData =
        serde_json::from_str(&row.data_json).map_err(|_| AppError::PackListUnreadable)?;
    if data.format > LIST_FORMAT {
        return Err(AppError::PackListUnreadable);
    }
    Ok(data)
}

/// [`StorageError::NotFound`] with the id of the route if it is not a saved
/// route of the scope, or its plan is not here yet.
fn load(storage: &Storage, route: Uuid) -> Result<Loaded, AppError> {
    let record = storage
        .list_routes()?
        .into_iter()
        .find(|r| r.id == route)
        .ok_or(StorageError::NotFound(route))?;
    let plan = storage.route_plan(route)?;
    let gear = read_gear(storage)?;
    let modules = read_modules(storage, &gear)?
        .into_iter()
        .map(|view| view.module)
        .collect();
    Ok(Loaded {
        route_id: route,
        route_name: record.name,
        facts: route_facts(&plan, &record.profile),
        gear,
        modules,
        row: storage.pack_list(route)?,
    })
}

/// Of a stored plan only what a packing list needs; anything else, a missing
/// part or a plan that cannot be read at all counts as not given.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PlanFacts {
    legs: Vec<LegFacts>,
    total: TotalFacts,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LegFacts {
    profile: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TotalFacts {
    max_ele_m: Option<f64>,
}

/// The sports of the profiles of the legs, or of `profile_column` (names
/// joined by `+`) for a plan without legs, and the highest point.
fn route_facts(plan_json: &str, profile_column: &str) -> RouteFacts {
    let plan: PlanFacts = serde_json::from_str(plan_json).unwrap_or_default();
    let profiles: Vec<&str> = if plan.legs.is_empty() {
        profile_column.split('+').collect()
    } else {
        plan.legs
            .iter()
            .filter_map(|leg| leg.profile.as_deref())
            .collect()
    };
    let found: Vec<PackSport> = profiles.into_iter().filter_map(sport_of).collect();
    RouteFacts {
        sports: PackSport::ALL
            .into_iter()
            .filter(|s| found.contains(s))
            .collect(),
        max_ele_m: plan.total.max_ele_m,
    }
}

/// The sport of a routing profile as `core-routing` names it; car, manual
/// and unknown profiles have none.
fn sport_of(profile: &str) -> Option<PackSport> {
    match profile.trim() {
        "road_bike" => Some(PackSport::RoadBike),
        "trekking" => Some(PackSport::Trekking),
        "mtb" => Some(PackSport::Mtb),
        "longboard" => Some(PackSport::Longboard),
        "hike" => Some(PackSport::Hike),
        _ => None,
    }
}
