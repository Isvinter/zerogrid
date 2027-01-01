use std::fs;
use std::sync::Arc;

use core_book::review::{At, DayKind, OutlineEdit, StoredOutline};
use core_track::Activity;
use serde_json::json;

use super::forms::{OpenReview, ReviewForm};
use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{KIM, PASSWORD, Place, code, json_of};

mod accounts;
mod away;
mod edited;
mod edits;
mod folders;
mod kept;
mod list;
mod made;
mod named;
mod photos;
mod without_values;
mod year;

pub(super) use self::year::{How, MUCH, PLAIN, Year, asked, date};

macro_rules! needs_ffmpeg {
    () => {
        if !crate::media::ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
    };
}
pub(super) use needs_ffmpeg;

const SEPTEMBER: usize = 1;
const NOBODY: Scope = Scope::Unowned;
const OF_ALEX: Scope = Scope::Owner(ALEX);

fn stored(year: &Year, id: Uuid) -> StoredOutline {
    year.reviews().store.outline(id).unwrap()
}
