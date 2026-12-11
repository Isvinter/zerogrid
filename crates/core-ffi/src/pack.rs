//! Gear, packing modules and the packing lists of routes for the apps.
//!
//! Field for field the views of the core: ids as text, the words of
//! `core-pack` (category, sport, duration, length) as their snake_case serde
//! names. Unknown words are refused with `pack_unknown_value` before anything
//! is written. Unlike the other calls here, a missing entry is `not_found`,
//! as in Base: the packing pages close or read again on it.

use core_app::{AppError, GearView, ModuleView, PackListSummary, PackListView, PackOverview};
use core_pack::{
    Category, Conditions, DurationCondition, GearInput, ListGroup, ListItem, ModuleInput,
    ModuleItem, ModuleState, PackSport, RemovedItem, SportState, TourLength, WeightSum,
};
use core_storage::StorageError;
use uuid::Uuid;

use crate::plan::route_id;
use crate::sync::serde_name;
use crate::{CoreApp, CoreError};

/// What counted gear weighs; gear without a weight is named in `missing`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackWeight {
    pub total_g: u64,
    /// Without gear worn on the body.
    pub pack_g: u64,
    pub missing: Vec<String>,
    /// Gear entries; an entry with a count of 2 is one.
    pub gear_count: u32,
}

/// A piece of gear and in how many modules it is.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackGear {
    pub id: String,
    pub name: String,
    /// `clothing`, `shoes`, `safety`, `sport_gear`, `tools`, `tech`,
    /// `overnight`, `food` or `other`.
    pub category: String,
    pub weight_g: Option<u32>,
    pub worn: bool,
    pub modules: u32,
}

/// A piece of gear as the form gives it; checked by the core.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackGearInput {
    pub name: String,
    pub category: String,
    pub weight_g: Option<u32>,
    pub worn: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackModuleItem {
    /// Id of the gear.
    pub gear: String,
    pub count: u32,
}

/// A module with only the gear that exists, and what that weighs.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackModule {
    pub id: String,
    pub name: String,
    /// `road_bike`, `trekking`, `mtb`, `longboard`, `hike` or `ski_tour`.
    pub sports: Vec<String>,
    /// `any`, `multi_day` or `tent`.
    pub duration: String,
    pub min_ele_m: Option<u32>,
    pub manual_only: bool,
    pub items: Vec<PackModuleItem>,
    pub weight: PackWeight,
}

/// A module as the form gives it; checked by the core.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackModuleInput {
    pub name: String,
    pub sports: Vec<String>,
    pub duration: String,
    pub min_ele_m: Option<u32>,
    pub manual_only: bool,
    pub items: Vec<PackModuleItem>,
}

/// Gear by category and name, modules by name.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackOverviewInfo {
    pub gear: Vec<PackGear>,
    pub modules: Vec<PackModule>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackSportState {
    pub sport: String,
    pub on: bool,
    /// Whether the route brings the sport.
    pub from_route: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackModuleState {
    pub id: String,
    pub name: String,
    pub on: bool,
    /// What the conditions give on their own.
    pub automatic: bool,
    pub manual_only: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackItem {
    /// Id of the gear.
    pub id: String,
    pub name: String,
    pub weight_g: Option<u32>,
    pub worn: bool,
    pub count: u32,
    pub checked: bool,
    /// Names of the modules that bring it.
    pub sources: Vec<String>,
    /// Also taken along by hand.
    pub by_hand: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackGroup {
    pub category: String,
    pub items: Vec<PackItem>,
}

/// Struck gear that would be in the list otherwise.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackRemoved {
    pub id: String,
    pub name: String,
}

/// The packing list of a route as the page shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackListInfo {
    pub route_id: String,
    pub route_name: String,
    /// Whether the list is stored; it is from its first change on.
    pub exists: bool,
    /// Whether the account has modules at all.
    pub has_modules: bool,
    /// `day`, `multi_day` or `multi_day_tent`.
    pub length: String,
    /// All six sports, in a fixed order.
    pub sports: Vec<PackSportState>,
    pub modules: Vec<PackModuleState>,
    /// By category without empty ones; inside by name.
    pub groups: Vec<PackGroup>,
    pub removed: Vec<PackRemoved>,
    pub weight: PackWeight,
    /// Gear entries, not pieces.
    pub packed: u32,
    pub total: u32,
}

/// A stored packing list in the overview of the account.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PackListSummaryInfo {
    pub route_id: String,
    pub route_name: String,
    /// Both 0 for a list that cannot be read.
    pub packed: u32,
    pub total: u32,
}

fn unknown(what: &str, text: &str) -> CoreError {
    CoreError::Failed {
        code: "pack_unknown_value".into(),
        message: format!("unknown {what}: {text}"),
    }
}

fn category(text: &str) -> Result<Category, CoreError> {
    Category::parse(text).ok_or_else(|| unknown("category", text))
}

/// The words below are read through their serde names, the one place they
/// are defined.
fn word(text: &str) -> serde_json::Value {
    serde_json::Value::String(text.to_owned())
}

fn pack_sport(text: &str) -> Result<PackSport, CoreError> {
    serde_json::from_value(word(text)).map_err(|_| unknown("sport", text))
}

fn pack_duration(text: &str) -> Result<DurationCondition, CoreError> {
    serde_json::from_value(word(text)).map_err(|_| unknown("duration", text))
}

fn tour_length(text: &str) -> Result<TourLength, CoreError> {
    serde_json::from_value(word(text)).map_err(|_| unknown("length", text))
}

fn gear_id(id: &str) -> Result<Uuid, CoreError> {
    Uuid::parse_str(id).map_err(|_| CoreError::Failed {
        code: "gear_id".into(),
        message: format!("not a gear id: {id}"),
    })
}

fn module_id(id: &str) -> Result<Uuid, CoreError> {
    Uuid::parse_str(id).map_err(|_| CoreError::Failed {
        code: "module_id".into(),
        message: format!("not a module id: {id}"),
    })
}

/// As `CoreError::from`, but a missing entry is `not_found`.
fn pack_error(error: AppError) -> CoreError {
    match error {
        AppError::Storage(StorageError::NotFound(_)) => CoreError::Failed {
            code: "not_found".into(),
            message: error.to_string(),
        },
        error => error.into(),
    }
}

impl TryFrom<PackGearInput> for GearInput {
    type Error = CoreError;

    fn try_from(input: PackGearInput) -> Result<Self, CoreError> {
        Ok(GearInput {
            category: category(&input.category)?,
            name: input.name,
            weight_g: input.weight_g,
            worn: input.worn,
        })
    }
}

impl TryFrom<PackModuleItem> for ModuleItem {
    type Error = CoreError;

    fn try_from(item: PackModuleItem) -> Result<Self, CoreError> {
        Ok(ModuleItem {
            gear: gear_id(&item.gear)?,
            count: item.count,
        })
    }
}

impl TryFrom<PackModuleInput> for ModuleInput {
    type Error = CoreError;

    fn try_from(input: PackModuleInput) -> Result<Self, CoreError> {
        Ok(ModuleInput {
            conditions: Conditions {
                sports: input
                    .sports
                    .iter()
                    .map(|s| pack_sport(s))
                    .collect::<Result<_, _>>()?,
                duration: pack_duration(&input.duration)?,
                min_ele_m: input.min_ele_m,
                manual_only: input.manual_only,
            },
            name: input.name,
            items: input
                .items
                .into_iter()
                .map(ModuleItem::try_from)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl From<WeightSum> for PackWeight {
    fn from(sum: WeightSum) -> Self {
        PackWeight {
            total_g: sum.total_g,
            pack_g: sum.pack_g,
            missing: sum.missing,
            gear_count: sum.gear_count,
        }
    }
}

impl From<GearView> for PackGear {
    fn from(view: GearView) -> Self {
        let fields = view.gear.fields;
        PackGear {
            id: view.gear.id.to_string(),
            name: fields.name,
            category: fields.category.as_str().into(),
            weight_g: fields.weight_g,
            worn: fields.worn,
            modules: view.modules,
        }
    }
}

impl From<ModuleItem> for PackModuleItem {
    fn from(item: ModuleItem) -> Self {
        PackModuleItem {
            gear: item.gear.to_string(),
            count: item.count,
        }
    }
}

impl From<ModuleView> for PackModule {
    fn from(view: ModuleView) -> Self {
        let fields = view.module.fields;
        let conditions = fields.conditions;
        PackModule {
            id: view.module.id.to_string(),
            name: fields.name,
            sports: conditions
                .sports
                .into_iter()
                .map(|s| serde_name(serde_json::to_value(s)))
                .collect(),
            duration: serde_name(serde_json::to_value(conditions.duration)),
            min_ele_m: conditions.min_ele_m,
            manual_only: conditions.manual_only,
            items: fields.items.into_iter().map(PackModuleItem::from).collect(),
            weight: view.weight.into(),
        }
    }
}

impl From<PackOverview> for PackOverviewInfo {
    fn from(overview: PackOverview) -> Self {
        PackOverviewInfo {
            gear: overview.gear.into_iter().map(PackGear::from).collect(),
            modules: overview.modules.into_iter().map(PackModule::from).collect(),
        }
    }
}

impl From<SportState> for PackSportState {
    fn from(state: SportState) -> Self {
        PackSportState {
            sport: serde_name(serde_json::to_value(state.sport)),
            on: state.on,
            from_route: state.from_route,
        }
    }
}

impl From<ModuleState> for PackModuleState {
    fn from(state: ModuleState) -> Self {
        PackModuleState {
            id: state.id.to_string(),
            name: state.name,
            on: state.on,
            automatic: state.automatic,
            manual_only: state.manual_only,
        }
    }
}

impl From<ListItem> for PackItem {
    fn from(item: ListItem) -> Self {
        PackItem {
            id: item.id.to_string(),
            name: item.name,
            weight_g: item.weight_g,
            worn: item.worn,
            count: item.count,
            checked: item.checked,
            sources: item.sources,
            by_hand: item.by_hand,
        }
    }
}

impl From<ListGroup> for PackGroup {
    fn from(group: ListGroup) -> Self {
        PackGroup {
            category: group.category.as_str().into(),
            items: group.items.into_iter().map(PackItem::from).collect(),
        }
    }
}

impl From<RemovedItem> for PackRemoved {
    fn from(item: RemovedItem) -> Self {
        PackRemoved {
            id: item.id.to_string(),
            name: item.name,
        }
    }
}

impl From<PackListView> for PackListInfo {
    fn from(view: PackListView) -> Self {
        let list = view.list;
        PackListInfo {
            route_id: view.route_id.to_string(),
            route_name: view.route_name,
            exists: view.exists,
            has_modules: view.has_modules,
            length: serde_name(serde_json::to_value(list.length)),
            sports: list.sports.into_iter().map(PackSportState::from).collect(),
            modules: list
                .modules
                .into_iter()
                .map(PackModuleState::from)
                .collect(),
            groups: list.groups.into_iter().map(PackGroup::from).collect(),
            removed: list.removed.into_iter().map(PackRemoved::from).collect(),
            weight: list.weight.into(),
            packed: list.packed,
            total: list.total,
        }
    }
}

impl From<PackListSummary> for PackListSummaryInfo {
    fn from(summary: PackListSummary) -> Self {
        PackListSummaryInfo {
            route_id: summary.route_id.to_string(),
            route_name: summary.route_name,
            packed: summary.packed,
            total: summary.total,
        }
    }
}

/// The new view of a list after a step, or the step's error.
fn list_info(result: Result<PackListView, AppError>) -> Result<PackListInfo, CoreError> {
    result.map(PackListInfo::from).map_err(pack_error)
}

#[uniffi::export]
impl CoreApp {
    /// The account's gear and modules, read at once so that counts and
    /// weights agree. Call it off the main thread.
    pub fn pack_overview(&self) -> Result<PackOverviewInfo, CoreError> {
        Ok(self.app.pack_overview().map_err(pack_error)?.into())
    }

    /// Stores a new piece of gear and returns its id. Call it off the main thread.
    pub fn pack_add_gear(&self, input: PackGearInput) -> Result<String, CoreError> {
        let input = GearInput::try_from(input)?;
        Ok(self.app.add_gear(input).map_err(pack_error)?.to_string())
    }

    /// Replaces a piece of gear; read `pack_overview` after it. Call it off
    /// the main thread.
    pub fn pack_update_gear(&self, id: String, input: PackGearInput) -> Result<(), CoreError> {
        let id = gear_id(&id)?;
        let input = GearInput::try_from(input)?;
        self.app.update_gear(id, input).map_err(pack_error)
    }

    /// Deletes a piece of gear; modules that hold it skip it from now on.
    /// Call it off the main thread.
    pub fn pack_delete_gear(&self, id: String) -> Result<(), CoreError> {
        self.app.delete_gear(gear_id(&id)?).map_err(pack_error)
    }

    /// Stores a new module and returns its id; items whose gear does not
    /// exist are dropped. Call it off the main thread.
    pub fn pack_add_module(&self, input: PackModuleInput) -> Result<String, CoreError> {
        let input = ModuleInput::try_from(input)?;
        Ok(self.app.add_module(input).map_err(pack_error)?.to_string())
    }

    /// Replaces a module; read `pack_overview` after it. Call it off the
    /// main thread.
    pub fn pack_update_module(&self, id: String, input: PackModuleInput) -> Result<(), CoreError> {
        let id = module_id(&id)?;
        let input = ModuleInput::try_from(input)?;
        self.app.update_module(id, input).map_err(pack_error)
    }

    /// Deletes a module. Call it off the main thread.
    pub fn pack_delete_module(&self, id: String) -> Result<(), CoreError> {
        self.app.delete_module(module_id(&id)?).map_err(pack_error)
    }

    /// The stored lists of the account, ordered by the name of the route; a
    /// list that cannot be read has nothing packed of nothing. Call it off
    /// the main thread.
    pub fn pack_lists(&self) -> Result<Vec<PackListSummaryInfo>, CoreError> {
        Ok(self
            .app
            .pack_lists()
            .map_err(pack_error)?
            .into_iter()
            .map(PackListSummaryInfo::from)
            .collect())
    }

    /// The packing list of `route` as it is now; writes nothing. Call it off
    /// the main thread.
    pub fn pack_list(&self, route: String) -> Result<PackListInfo, CoreError> {
        list_info(self.app.pack_list(route_id(&route)?))
    }

    /// Sets the length of the tour; returns the new list. Call it off the
    /// main thread.
    pub fn pack_set_length(
        &self,
        route: String,
        length: String,
    ) -> Result<PackListInfo, CoreError> {
        let route = route_id(&route)?;
        let length = tour_length(&length)?;
        list_info(self.app.set_pack_length(route, length))
    }

    /// Switches a sport on or off; returns the new list. Call it off the
    /// main thread.
    pub fn pack_set_sport(
        &self,
        route: String,
        sport: String,
        on: bool,
    ) -> Result<PackListInfo, CoreError> {
        let route = route_id(&route)?;
        let sport = pack_sport(&sport)?;
        list_info(self.app.set_pack_sport(route, sport, on))
    }

    /// Switches a module on or off; returns the new list. Call it off the
    /// main thread.
    pub fn pack_set_module(
        &self,
        route: String,
        module: String,
        on: bool,
    ) -> Result<PackListInfo, CoreError> {
        let route = route_id(&route)?;
        let module = module_id(&module)?;
        list_info(self.app.set_pack_module(route, module, on))
    }

    /// Checks or unchecks a piece of gear; returns the new list. Call it off
    /// the main thread.
    pub fn pack_set_checked(
        &self,
        route: String,
        gear: String,
        checked: bool,
    ) -> Result<PackListInfo, CoreError> {
        let route = route_id(&route)?;
        let gear = gear_id(&gear)?;
        list_info(self.app.set_pack_checked(route, gear, checked))
    }

    /// Unchecks everything; returns the new list. Call it off the main thread.
    pub fn pack_reset_checks(&self, route: String) -> Result<PackListInfo, CoreError> {
        list_info(self.app.reset_pack_checks(route_id(&route)?))
    }

    /// Takes a piece of gear out of the list; returns the new list. Call it
    /// off the main thread.
    pub fn pack_remove_item(&self, route: String, gear: String) -> Result<PackListInfo, CoreError> {
        let route = route_id(&route)?;
        let gear = gear_id(&gear)?;
        list_info(self.app.remove_pack_item(route, gear))
    }

    /// Brings struck gear back; returns the new list. Call it off the main thread.
    pub fn pack_restore_item(
        &self,
        route: String,
        gear: String,
    ) -> Result<PackListInfo, CoreError> {
        let route = route_id(&route)?;
        let gear = gear_id(&gear)?;
        list_info(self.app.restore_pack_item(route, gear))
    }

    /// Takes `count` pieces of a piece of gear along by hand; returns the new
    /// list. Call it off the main thread.
    pub fn pack_add_item(
        &self,
        route: String,
        gear: String,
        count: u32,
    ) -> Result<PackListInfo, CoreError> {
        let route = route_id(&route)?;
        let gear = gear_id(&gear)?;
        list_info(self.app.add_pack_item(route, gear, count))
    }

    /// Deletes the stored list, also one that cannot be read; returns the
    /// list the route has without it. Call it off the main thread.
    pub fn pack_delete_list(&self, route: String) -> Result<PackListInfo, CoreError> {
        list_info(self.app.delete_pack_list(route_id(&route)?))
    }
}
