use crate::model::{Conditions, GearInput, ModuleInput, ModuleItem, PackSport};

/// Maximum name length in characters (not bytes).
pub const NAME_MAX: usize = 80;
pub const WEIGHT_MAX_G: u32 = 100_000;
pub const COUNT_MAX: u32 = 99;
pub const ELEVATION_MAX_M: u32 = 9_000;
pub const MODULE_ITEMS_MAX: usize = 1_000;

#[derive(Debug, thiserror::Error, PartialEq, Eq, Clone, Copy)]
pub enum PackError {
    #[error("name is empty")]
    NameEmpty,
    #[error("name is too long")]
    NameTooLong,
    #[error("weight is out of range")]
    Weight,
    #[error("count is out of range")]
    Count,
    #[error("elevation is out of range")]
    Elevation,
    #[error("too many items in the module")]
    TooManyItems,
}

impl PackError {
    /// The stable code the apps know the error by, one per field it is about.
    pub fn code(self) -> &'static str {
        match self {
            PackError::NameEmpty => "pack_name_empty",
            PackError::NameTooLong => "pack_name_long",
            PackError::Weight => "pack_weight",
            PackError::Count => "pack_count",
            PackError::Elevation => "pack_elevation",
            PackError::TooManyItems => "pack_too_many",
        }
    }
}

fn check_name(name: &str) -> Result<String, PackError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PackError::NameEmpty);
    }
    if name.chars().count() > NAME_MAX {
        return Err(PackError::NameTooLong);
    }
    Ok(name.to_string())
}

/// Trims the name and refuses a weight of 0 or above the limit.
pub fn check_gear(input: GearInput) -> Result<GearInput, PackError> {
    let name = check_name(&input.name)?;
    if input.weight_g.is_some_and(|w| w == 0 || w > WEIGHT_MAX_G) {
        return Err(PackError::Weight);
    }
    Ok(GearInput { name, ..input })
}

fn check_conditions(conditions: Conditions) -> Result<Conditions, PackError> {
    if conditions.manual_only {
        return Ok(Conditions {
            manual_only: true,
            ..Conditions::default()
        });
    }
    let min_ele_m = match conditions.min_ele_m {
        Some(m) if m > ELEVATION_MAX_M => return Err(PackError::Elevation),
        Some(0) => None,
        other => other,
    };
    let sports: Vec<PackSport> = PackSport::ALL
        .into_iter()
        .filter(|s| conditions.sports.contains(s))
        .collect();
    Ok(Conditions {
        sports,
        duration: conditions.duration,
        min_ele_m,
        manual_only: false,
    })
}

/// Trims the name, normalises the conditions and merges duplicate gear
/// (largest count wins, order of first occurrence).
pub fn check_module(input: ModuleInput) -> Result<ModuleInput, PackError> {
    let name = check_name(&input.name)?;
    let conditions = check_conditions(input.conditions)?;
    let mut items: Vec<ModuleItem> = Vec::with_capacity(input.items.len());
    for item in input.items {
        if item.count == 0 || item.count > COUNT_MAX {
            return Err(PackError::Count);
        }
        match items.iter_mut().find(|i| i.gear == item.gear) {
            Some(known) => known.count = known.count.max(item.count),
            None => items.push(item),
        }
    }
    if items.len() > MODULE_ITEMS_MAX {
        return Err(PackError::TooManyItems);
    }
    Ok(ModuleInput {
        name,
        conditions,
        items,
    })
}
