use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Fixed gear categories, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Clothing,
    Shoes,
    Safety,
    SportGear,
    Tools,
    Tech,
    Overnight,
    Food,
    Other,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Clothing,
        Category::Shoes,
        Category::Safety,
        Category::SportGear,
        Category::Tools,
        Category::Tech,
        Category::Overnight,
        Category::Food,
        Category::Other,
    ];

    /// The stable storage and wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Clothing => "clothing",
            Category::Shoes => "shoes",
            Category::Safety => "safety",
            Category::SportGear => "sport_gear",
            Category::Tools => "tools",
            Category::Tech => "tech",
            Category::Overnight => "overnight",
            Category::Food => "food",
            Category::Other => "other",
        }
    }

    pub fn parse(text: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.as_str() == text)
    }
}

/// Sports a module can be limited to (separate from profiles and activities).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackSport {
    RoadBike,
    Trekking,
    Mtb,
    Longboard,
    Hike,
    SkiTour,
}

impl PackSport {
    pub const ALL: [PackSport; 6] = [
        PackSport::RoadBike,
        PackSport::Trekking,
        PackSport::Mtb,
        PackSport::Longboard,
        PackSport::Hike,
        PackSport::SkiTour,
    ];
}

/// Which tours a module is for by their length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurationCondition {
    #[default]
    Any,
    MultiDay,
    Tent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GearInput {
    pub name: String,
    pub category: Category,
    pub weight_g: Option<u32>,
    pub worn: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    pub id: Uuid,
    #[serde(flatten)]
    pub fields: GearInput,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleItem {
    pub gear: Uuid,
    pub count: u32,
}

/// When a module applies; the default applies always.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Conditions {
    #[serde(default)]
    pub sports: Vec<PackSport>,
    #[serde(default)]
    pub duration: DurationCondition,
    #[serde(default)]
    pub min_ele_m: Option<u32>,
    #[serde(default)]
    pub manual_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleInput {
    pub name: String,
    pub conditions: Conditions,
    pub items: Vec<ModuleItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub id: Uuid,
    #[serde(flatten)]
    pub fields: ModuleInput,
}

/// What a module row stores besides its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleData {
    pub format: u32,
    pub conditions: Conditions,
    pub items: Vec<ModuleItem>,
}

pub const MODULE_FORMAT: u32 = 1;
