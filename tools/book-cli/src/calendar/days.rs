//! Birthdays and other days of one's own, from a file.

use std::path::Path;

use core_book::calendar::{OwnDay, OwnKind};
use jiff::civil::Date;
use serde::Deserialize;
use uuid::Uuid;

/// As an [`OwnDay`], but nobody has to invent an id.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Day {
    text: String,
    month: u8,
    day: u8,
    kind: OwnKind,
}

/// Errors do not say what is in the file.
pub fn read(file: &Path) -> Result<Vec<OwnDay>, String> {
    let shown = file.display();
    let json = std::fs::read(file).map_err(|e| format!("„{shown}“ lässt sich nicht lesen: {e}"))?;
    let days: Vec<Day> = serde_json::from_slice(&json).map_err(|e| {
        format!(
            "„{shown}“ ist nicht so aufgebaut, wie es in docs/KOMMANDOZEILE.md unter \
             „Fotokalender“ steht (Zeile {}).",
            e.line()
        )
    })?;
    let own = (1_u128..).zip(days).map(|(number, day)| {
        // A leap year has them all.
        let exists = || Date::new(2028, day.month as i8, day.day as i8).is_ok();
        if day.text.trim().is_empty() || !exists() {
            return Err(format!(
                "„{shown}“: Eintrag {number} hat keinen Text, oder den Tag gibt es nicht."
            ));
        }
        Ok(OwnDay {
            id: Uuid::from_u128(number),
            text: day.text.trim().to_owned(),
            month: day.month,
            day: day.day,
            kind: day.kind,
        })
    });
    own.collect()
}
