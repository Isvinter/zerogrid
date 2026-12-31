use std::fs;
use std::sync::Arc;

use core_book::review::{At, DayKind, OutlineEdit};
use core_track::Activity;
use serde_json::json;

use super::forms::{OpenReview, ReviewForm};
use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{KIM, PASSWORD, Place, code, json_of};

mod folders;
mod list;
mod year;

pub(super) use self::year::{Year, asked, date};
