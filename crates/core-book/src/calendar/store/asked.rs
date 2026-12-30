//! What a calendar is made of, as the user asked for it.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::calendar::CalendarOrder;

/// What the form asked for, so that it can be filled again for a new calendar.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub order: CalendarOrder,
    #[serde(default)]
    pub period: Period,
    #[serde(default)]
    pub sources: Sources,
}

/// When the photos were taken.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    /// So many, back from the day it is made.
    Months(u32),
    All,
    /// The first and the last.
    Years(i32, i32),
}

/// Where the photos come from.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sources {
    pub tours: bool,
    /// `None`: all.
    pub folders: Option<Vec<Uuid>>,
}

impl Default for Period {
    fn default() -> Self {
        Period::Months(12)
    }
}

impl Default for Sources {
    fn default() -> Self {
        Sources {
            tours: true,
            folders: None,
        }
    }
}

/// As its parts: without what is private.
impl fmt::Debug for Asked {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Asked")
            .field("order", &self.order)
            .field("period", &self.period)
            .field("sources", &self.sources)
            .finish()
    }
}

/// Without the years, which tell when photos were taken.
impl fmt::Debug for Period {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Period::Months(_) => "Months",
            Period::All => "All",
            Period::Years(..) => "Years",
        })
    }
}

/// Only how many folders.
impl fmt::Debug for Sources {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Sources")
            .field("tours", &self.tours)
            .field("folders", &self.folders.as_ref().map(Vec::len))
            .finish()
    }
}
