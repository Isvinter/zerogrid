//! Gear and packing modules: types and input rules, independent of storage and UI.

mod check;
mod model;
mod weight;

pub use check::{
    COUNT_MAX, ELEVATION_MAX_M, MODULE_ITEMS_MAX, NAME_MAX, PackError, WEIGHT_MAX_G, check_gear,
    check_module,
};
pub use model::{
    Category, Conditions, DurationCondition, Gear, GearInput, MODULE_FORMAT, Module, ModuleData,
    ModuleInput, ModuleItem, PackSport,
};
pub use weight::{WeightSum, sort_key, weight_of};
