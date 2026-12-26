//! The tours in a copy of the data folder of Base.

use std::path::Path;
use std::sync::Arc;

use core_app::{App, AppKind, AppListener, MediaKind, RecordingStatus};
use core_book::{Source, from_tours};
use core_location::{Fix, SourceStatus};
use core_track::Activity;
use uuid::Uuid;

use crate::german::{self, count};
use crate::live::DATABASE;
use crate::zone::{NO_DATE, Zone};

/// Nobody is there to be told; what fails is returned.
struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// Refuses a folder without a database; opening it would make a new one.
pub fn check(data: &Path) -> Result<(), String> {
    match data.join(DATABASE).is_file() {
        true => Ok(()),
        false => Err(format!(
            "In „{}“ ist keine Datenbank ({DATABASE}). Gemeint ist die Kopie des ganzen \
             Datenordners von Base.",
            data.display()
        )),
    }
}

/// Opens the copy and, if it has accounts, that of `login`. Nothing is
/// synchronised.
pub fn open(data: &Path, login: Option<&str>) -> Result<App, String> {
    let app = App::open(&data.join(DATABASE), Arc::new(Quiet))
        .map_err(|e| format!("Die Datenbank lässt sich nicht öffnen: {e}"))?;
    core_app::testing::set_sync_manual(&app, true);
    app.set_app_kind(AppKind::Base);
    let accounts = app.accounts().map_err(unreadable)?.accounts;
    if accounts.is_empty() {
        if login.is_some() {
            crate::say("In dieser Kopie gibt es keine Konten. --login zählt hier nicht.");
        }
    } else {
        let Some(account) = accounts.iter().find(|a| Some(a.login.as_str()) == login) else {
            let logins: Vec<&str> = accounts.iter().map(|a| a.login.as_str()).collect();
            return Err(format!(
                "Bitte ein Konto wählen mit --login <name>. Es gibt: {}",
                logins.join(", ")
            ));
        };
        core_app::testing::open_account(&app, account.user_id).map_err(unreadable)?;
    }
    Ok(app)
}

fn unreadable(error: core_app::AppError) -> String {
    format!("Die Datenbank lässt sich nicht lesen: {error}")
}

/// A line for each tour, flights left out.
pub fn list(app: &App, zone: &Zone) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for track in entries(app, zone)? {
        if track.flight {
            continue;
        }
        let media = app.track_detail(track.id).map_err(unreadable)?.media;
        let photos = media.iter().filter(|m| m.record.kind == MediaKind::Photo);
        lines.push(format!(
            "{}  {}",
            track.line(),
            count(photos.count(), "Foto", "Fotos")
        ));
    }
    if lines.is_empty() {
        lines.push("Hier sind keine Touren.".to_owned());
    }
    Ok(lines)
}

struct Entry {
    id: Uuid,
    name: Option<String>,
    date: String,
    flight: bool,
}

impl Entry {
    fn line(&self) -> String {
        let name = self.name.as_deref().unwrap_or("(ohne Namen)");
        let flight = if self.flight { "  (Flug)" } else { "" };
        format!("{}  {}  {name}{flight}", self.id, self.date)
    }
}

fn entries(app: &App, zone: &Zone) -> Result<Vec<Entry>, String> {
    let tracks = app.list_tracks().map_err(unreadable)?;
    Ok(tracks
        .into_iter()
        .map(|track| Entry {
            id: track.id,
            date: track
                .started_at_ms
                .map_or_else(|| NO_DATE.to_owned(), |ms| zone.date(ms)),
            name: track.name,
            flight: track.activity == Activity::Flight,
        })
        .collect())
}

/// The source of a book of the tours `wanted`, each an id or a name.
pub fn read(app: &App, wanted: &[String], other_days: bool, zone: &Zone) -> Result<Source, String> {
    let entries = entries(app, zone)?;
    let ids = wanted
        .iter()
        .map(|wanted| choose(&entries, wanted))
        .collect::<Result<Vec<_>, _>>()?;
    from_tours(app, &ids, other_days, &|ms| zone.offset_min(ms)).map_err(german::error)
}

fn choose(entries: &[Entry], wanted: &str) -> Result<Uuid, String> {
    let wanted = wanted.trim();
    let is_id = |e: &&Entry| e.id.to_string().eq_ignore_ascii_case(wanted);
    if let Some(entry) = entries.iter().find(is_id) {
        return Ok(entry.id);
    }
    let named = |same: &dyn Fn(&str) -> bool| -> Vec<&Entry> {
        let is_named = |e: &&Entry| e.name.as_deref().is_some_and(|name| same(name.trim()));
        entries.iter().filter(is_named).collect()
    };
    // Written exactly, the others do not count.
    let mut named_so = named(&|name| name == wanted);
    if named_so.is_empty() {
        named_so = named(&|name| name.to_lowercase() == wanted.to_lowercase());
    }
    match &named_so[..] {
        [entry] => Ok(entry.id),
        [] => Err(format!(
            "Eine Tour „{wanted}“ gibt es nicht. Alle Touren zeigt --list."
        )),
        several => {
            let lines: Vec<String> = several
                .iter()
                .map(|e| format!("\n  {}", e.line()))
                .collect();
            Err(format!(
                "„{wanted}“ heißen mehrere Touren. Bitte statt des Namens die ID angeben:{}",
                lines.concat()
            ))
        }
    }
}
