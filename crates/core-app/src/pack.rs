//! Gear and packing modules of the current account, checked by `core-pack`
//! and kept by `core-storage`.
//!
//! Every read and write goes through the scope of the storage; signed out
//! there is nothing. Reading is lenient: gear of an unknown category counts
//! as `Other`, a module that cannot be read is left out, and items whose gear
//! is gone are not shown (they stay stored until the module is saved again).

use std::collections::HashSet;

use core_pack::{
    Category, Gear, GearInput, MODULE_FORMAT, Module, ModuleData, ModuleInput, WeightSum,
    check_gear, check_module, sort_key, weight_of,
};
use core_storage::{GearFields, GearRow, ModuleRow, Storage, StorageError};
use serde::Serialize;
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, now_ms};

/// A piece of gear and in how many modules of the account it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GearView {
    #[serde(flatten)]
    pub gear: Gear,
    pub modules: u32,
}

/// A module with only the gear that exists, and what that weighs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModuleView {
    #[serde(flatten)]
    pub module: Module,
    pub weight: WeightSum,
}

/// Everything the gear page shows, read at once so counts and weights agree.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PackOverview {
    pub gear: Vec<GearView>,
    pub modules: Vec<ModuleView>,
}

impl App {
    /// The account's gear by category and name, and its modules by name.
    pub fn pack_overview(&self) -> Result<PackOverview, AppError> {
        let inner = self.shared.inner();
        let mut gear = read_gear(&inner.storage)?;
        let mut modules = read_modules(&inner.storage, &gear)?;
        drop(inner);

        gear.sort_by(|a, b| {
            let rank = |g: &Gear| Category::ALL.iter().position(|c| *c == g.fields.category);
            rank(a)
                .cmp(&rank(b))
                .then_with(|| sort_key(&a.fields.name).cmp(&sort_key(&b.fields.name)))
        });
        modules
            .sort_by(|a, b| sort_key(&a.module.fields.name).cmp(&sort_key(&b.module.fields.name)));
        let gear = gear
            .into_iter()
            .map(|gear| {
                let in_modules = modules
                    .iter()
                    .filter(|m| m.module.fields.items.iter().any(|i| i.gear == gear.id))
                    .count();
                GearView {
                    gear,
                    modules: u32::try_from(in_modules).unwrap_or(u32::MAX),
                }
            })
            .collect();
        Ok(PackOverview { gear, modules })
    }

    pub fn add_gear(&self, input: GearInput) -> Result<Uuid, AppError> {
        let input = check_gear(input)?;
        let id = self
            .shared
            .inner()
            .storage
            .save_gear(&fields(&input), now_ms())?;
        self.shared.changed_locally();
        Ok(id)
    }

    /// Replaces a piece of gear; writes nothing if it is unchanged.
    pub fn update_gear(&self, id: Uuid, input: GearInput) -> Result<(), AppError> {
        let input = check_gear(input)?;
        {
            let mut inner = self.shared.inner();
            let stored = inner.storage.list_gear()?.into_iter().find(|g| g.id == id);
            let Some(stored) = stored else {
                return Err(StorageError::NotFound(id).into());
            };
            if stored_fields(&stored) == fields(&input) {
                return Ok(());
            }
            inner.storage.update_gear(id, &fields(&input), now_ms())?;
        }
        self.shared.changed_locally();
        Ok(())
    }

    /// Deletes a piece of gear; modules that hold it skip it from now on.
    pub fn delete_gear(&self, id: Uuid) -> Result<(), AppError> {
        self.shared.inner().storage.delete_gear(id, now_ms())?;
        self.shared.changed_locally();
        Ok(())
    }

    /// Stores a new module; items whose gear does not exist are dropped.
    pub fn add_module(&self, input: ModuleInput) -> Result<Uuid, AppError> {
        let input = check_module(input)?;
        let id = {
            let mut inner = self.shared.inner();
            let json = module_json(&module_data(&inner.storage, &input)?)?;
            inner.storage.save_module(&input.name, &json, now_ms())?
        };
        self.shared.changed_locally();
        Ok(id)
    }

    /// Replaces a module; items whose gear does not exist are dropped.
    /// Writes nothing if name and data stay as stored.
    pub fn update_module(&self, id: Uuid, input: ModuleInput) -> Result<(), AppError> {
        let input = check_module(input)?;
        {
            let mut inner = self.shared.inner();
            let stored = inner
                .storage
                .list_modules()?
                .into_iter()
                .find(|m| m.id == id);
            let Some(stored) = stored else {
                return Err(StorageError::NotFound(id).into());
            };
            let data = module_data(&inner.storage, &input)?;
            let unchanged = stored.name == input.name
                && serde_json::from_str::<ModuleData>(&stored.data_json)
                    .is_ok_and(|stored| stored == data);
            if unchanged {
                return Ok(());
            }
            let json = module_json(&data)?;
            inner
                .storage
                .update_module(id, &input.name, &json, now_ms())?;
        }
        self.shared.changed_locally();
        Ok(())
    }

    pub fn delete_module(&self, id: Uuid) -> Result<(), AppError> {
        self.shared.inner().storage.delete_module(id, now_ms())?;
        self.shared.changed_locally();
        Ok(())
    }
}

fn fields(input: &GearInput) -> GearFields<'_> {
    GearFields {
        name: &input.name,
        category: input.category.as_str(),
        weight_g: input.weight_g,
        worn: input.worn,
    }
}

/// What is stored of `row`, to compare with [`fields`].
fn stored_fields(row: &GearRow) -> GearFields<'_> {
    GearFields {
        name: &row.name,
        category: &row.category,
        weight_g: row.weight_g,
        worn: row.worn,
    }
}

pub(crate) fn read_gear(storage: &Storage) -> Result<Vec<Gear>, StorageError> {
    Ok(storage.list_gear()?.into_iter().map(gear_of).collect())
}

fn gear_of(row: GearRow) -> Gear {
    Gear {
        id: row.id,
        fields: GearInput {
            name: row.name,
            category: Category::parse(&row.category).unwrap_or(Category::Other),
            weight_g: row.weight_g,
            worn: row.worn,
        },
    }
}

/// The readable modules, each with only the items of `gear`.
pub(crate) fn read_modules(
    storage: &Storage,
    gear: &[Gear],
) -> Result<Vec<ModuleView>, StorageError> {
    let known: HashSet<Uuid> = gear.iter().map(|g| g.id).collect();
    Ok(storage
        .list_modules()?
        .into_iter()
        .filter_map(|row| module_of(row, &known))
        .map(|module| ModuleView {
            weight: weight_of(&module.fields.items, gear),
            module,
        })
        .collect())
}

/// `None` if the data cannot be read or is of a newer format.
fn module_of(row: ModuleRow, known: &HashSet<Uuid>) -> Option<Module> {
    let data: ModuleData = serde_json::from_str(&row.data_json).ok()?;
    if data.format > MODULE_FORMAT {
        return None;
    }
    let items = data
        .items
        .into_iter()
        .filter(|item| known.contains(&item.gear))
        .collect();
    Some(Module {
        id: row.id,
        fields: ModuleInput {
            name: row.name,
            conditions: data.conditions,
            items,
        },
    })
}

/// What is stored of a checked module besides its name: its items whose gear exists.
fn module_data(storage: &Storage, input: &ModuleInput) -> Result<ModuleData, StorageError> {
    let known: HashSet<Uuid> = storage.list_gear()?.into_iter().map(|g| g.id).collect();
    Ok(ModuleData {
        format: MODULE_FORMAT,
        conditions: input.conditions.clone(),
        items: input
            .items
            .iter()
            .filter(|item| known.contains(&item.gear))
            .cloned()
            .collect(),
    })
}

fn module_json(data: &ModuleData) -> Result<String, StorageError> {
    serde_json::to_string(data).map_err(|e| StorageError::Invalid(e.to_string()))
}
