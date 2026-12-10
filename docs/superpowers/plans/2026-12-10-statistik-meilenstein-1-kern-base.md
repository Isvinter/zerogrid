# Statistik, Meilenstein 1: Kern und Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Jede Tour trägt gespeicherte Werte je Abschnitt, die im Abgleich mitreisen; darüber rechnet ein reines Crate die Statistik, und Base zeigt sie auf einer eigenen Seite mit den Reitern „Touren“ und „Flüge“.

**Architecture:** `core-track` liefert die Abschnittswerte einer Tour, `core-storage` speichert sie neben `stats_json` (Migration 13) und `core-sync` trägt sie als optionales Feld. Ein Durchgang in `core-app` rechnet alte Touren nach und füllt Geländehöhen. Das neue Crate `core-stats` ist eine reine Funktion Eingabe → Statistik; `core-app` holt die Eingaben je Konto, Base ruft das über drei Tauri-Befehle. Die Oberfläche rechnet nichts, sie liefert nur die Grenzen der Zeiträume in Ortszeit.

**Tech Stack:** Rust (Workspace, rusqlite, serde), Tauri 2, TypeScript ohne Framework, SVG von Hand, `node --test` für reine UI-Logik.

**Spec:** `docs/superpowers/specs/2026-12-10-statistik-design.md` – vor jeder Aufgabe lesen. Dieser Plan deckt Meilenstein 1 ab; Trail (2) und Sky (3) bekommen eigene Pläne.

## Global Constraints

- Branch `feature/statistik`; nach diesem Meilenstein anhalten und dem Nutzer zeigen, nicht pushen ohne Nachfrage.
- Lints des Workspace gelten: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Code und Kommentare Englisch; UI-Texte Deutsch und nur in `apps/base/ui/src/i18n/de.ts`.
- Die Oberfläche rechnet keine Summen, Rekorde oder Reihenfolgen (PLAN.md 2.2); sie formatiert mit `format.ts`.
- `TRACK_FORMAT` bleibt 1. Neue serialisierte Felder sind `Option` mit `#[serde(default)]`.
- Statistik je Konto: alle Lesewege gehen über `Scope`.
- Eine unlesbare Tour fällt aus der Statistik heraus; sie macht nie die Seite leer.
- Keine neue Abhängigkeit für Diagramme; Farben nur aus `design/tokens.css`.
- Selbsttests der Oberfläche fahren echte Mausereignisse.
- Temporäre Worktrees für Probe-Merges brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, mit der Zeile `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>` am Ende.

## Review Focus

1. Tour mit beschädigtem oder nicht zur Segmentzahl passendem `sections_json` → zählt nicht, erscheint in `waiting`, Seite lädt (Test in Aufgabe 2 und 7).
2. Konto ohne Touren oder abgemeldet (`Scope::Nobody`) → leere Statistik mit Nullen, kein Fehler, keine `NaN`-Balken (Tests in Aufgabe 5, 7, 9).
3. Abschnitt mit Zeit in der Zukunft, Zeit 0 oder ohne Zeit → nur „Gesamt“, Rekorde, Meilensteine; kein Balken (Test in Aufgabe 5).
4. Zeitraumgrenzen über Sommerzeitwechsel und Jahreswechsel: „4 Wochen“ sind 28 Kalendertage, nicht 28 × 24 h (Test in Aufgabe 8).
5. Nicht endliche oder negative Zahlen in gespeicherten Werten (`NaN`, `inf`) → der Abschnitt wird ausgelassen statt Summen zu vergiften (Test in Aufgabe 5).
6. Kontowechsel bei offener Statistikseite → Seite zeigt danach die Zahlen des neuen Kontos (Selbsttest-Schritt in Aufgabe 10, wenn `OUTDOOR_SELFTEST_ACCOUNTS` kombiniert verfügbar ist, sonst Test in Aufgabe 7 mit zwei Scopes).

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-track/src/sections.rs` (neu) | Typen der Abschnittswerte, `tour_values` |
| `crates/core-storage/src/migrations.rs`, `storage.rs`, `sync.rs` | Spalten, Schreiben/Lesen, Marke „geprüft“ |
| `crates/core-sync/src/content.rs`, `crates/core-app/src/sync/entry.rs` | Feld im Abgleich |
| `crates/core-app/src/tour_values.rs` (neu) | Nachrechnen, Geländewerte, Sperre ohne Punkte |
| `crates/core-stats/` (neu: `lib.rs`, `query.rs`, `tours.rs`, `flights.rs`, `milestones.rs`) | reine Statistik |
| `crates/core-app/src/statistics.rs` (neu), `flights/logbook.rs` | Eingaben holen, Startwert je Konto |
| `apps/base/src-tauri/src/stats.rs` (neu), `main.rs` | Tauri-Befehle |
| `apps/base/ui/src/stats-periods.ts`, `stats-chart.ts`, `stats-view.ts`, `stats-selftest.ts` (neu) | Zeiträume, Balken, Seite, Selbsttest |
| `apps/base/ui/src/shell.ts`, `main.ts`, `api.ts`, `icons.ts`, `i18n/de.ts`, `index.html`, `design/components.css`, `diagnostics.ts` | Einbindung |

---

### Task 1: Abschnittswerte in `core-track`

**Files:**
- Create: `crates/core-track/src/sections.rs`
- Modify: `crates/core-track/src/lib.rs` (Modul und `pub use`)
- Test: `crates/core-track/tests/sections.rs`

**Interfaces:**
- Consumes: `compute_section_stats`, `Track::segment_activity`, `Segment::is_rest`, `StatsParams::for_activity`.
- Produces:

```rust
pub const SECTION_RULES_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionValues {
    pub activity: Activity,          // effective activity of the segment
    pub rest: bool,
    pub start_ms: Option<i64>,       // first fix with a time
    pub distance_m: f64,
    pub ascent_m: f64,               // receiver elevation
    pub descent_m: f64,
    #[serde(default)] pub dem_ascent_m: Option<f64>,
    #[serde(default)] pub dem_descent_m: Option<f64>,
    pub total_time_s: f64,
    pub moving_time_s: f64,
    pub max_speed_mps: f64,
    pub max_ele_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TourSections { pub v: u32, pub sections: Vec<SectionValues> }

#[derive(Debug, Clone, PartialEq)]
pub struct TourValues { pub stats: TrackStats, pub sections: TourSections }

/// Total and section values from one computation, without terrain values.
pub fn tour_values(track: &Track) -> TourValues;

impl TourSections {
    /// Sets the terrain ascent/descent of every section from `dem`, the
    /// per-section result of a terrain computation; false if the lengths differ.
    pub fn set_terrain(&mut self, dem: &[TrackStats]) -> bool;
    pub fn has_terrain(&self) -> bool;       // every non-rest section has both values
    /// Current rules and one entry per segment.
    pub fn fits(&self, segments: usize) -> bool;
}

impl SectionValues {
    pub fn ascent(&self) -> f64;   // dem if present, else receiver
    pub fn descent(&self) -> f64;
    pub fn pause_s(&self) -> f64;  // (total_time_s - moving_time_s).max(0.0)
    pub fn is_sound(&self) -> bool; // all numbers finite and >= 0
}
```

- [ ] **Step 1: Tests schreiben** (`tests/sections.rs`, Tracks wie in `tests/stats.rs` bauen):
  - `sections_sum_to_the_total`: Tour mit Rad-, Rast- und Wander-Abschnitt; Summe von `distance_m`, `ascent_m`, `total_time_s`, `moving_time_s` über `sections` gleich `stats` (Toleranz 1e-6); `sections.v == SECTION_RULES_VERSION`; `sections.len() == segments.len()`.
  - `a_rest_is_marked_and_has_only_time`: `rest == true`, `distance_m == 0.0`, `moving_time_s == 0.0`, `total_time_s > 0.0`.
  - `a_section_takes_the_activity_of_the_tour_without_its_own`.
  - `start_is_the_first_fix_with_a_time`; ohne Zeiten `None`.
  - `terrain_replaces_receiver_elevation`: nach `set_terrain` liefert `ascent()` den Geländewert, vorher den GPS-Wert; falsche Länge → `false`, nichts geändert.
  - `fits_checks_version_and_count`.
  - `old_json_without_terrain_fields_reads`: JSON ohne `dem_*` deserialisiert mit `None`.
  - `non_finite_values_are_not_sound`.
- [ ] **Step 2:** `cargo test -p core-track --test sections` → schlägt fehl (Modul fehlt).
- [ ] **Step 3: Implementieren.** `tour_values` ruft einmal `compute_section_stats(track, StatsParams::for_activity)` und bildet daraus beide Teile.
- [ ] **Step 4:** `cargo test -p core-track` → grün.
- [ ] **Step 5: Commit** `Add per-section values of a tour to core-track`.

---

### Task 2: Speichern und Lesen in `core-storage`

**Files:**
- Modify: `crates/core-storage/src/migrations.rs` (Migration 13), `storage.rs`, `lib.rs`
- Modify (nur damit es baut): alle Aufrufer in `crates/core-app/src/{app.rs,trip.rs,tour_import.rs}` und Tests
- Test: `crates/core-storage/tests/storage.rs`

**Interfaces:**
- Consumes: `TourValues`, `TourSections` aus Task 1.
- Produces:
  - Migration 13: `ALTER TABLE tracks ADD COLUMN sections_json TEXT; ALTER TABLE tracks ADD COLUMN sections_checked INTEGER;` (`sections_checked` ist Gerätewissen, wird nie abgeglichen).
  - `import_track`, `import_track_with_ids`, `replace_segments`, `set_track_activity` nehmen `&TourValues` statt `&TrackStats` und schreiben `stats_json` und `sections_json` zusammen; sie setzen `sections_checked = NULL`. `set_track_stats` (ohne Aufrufer) entfällt.
  - `TrackRecord` bekommt `pub sections: Option<TourSections>`; beide Leser (`into_record`, `into_readable`) lesen nachsichtig: unlesbar → `None`, nie `Corrupt`.
  - `pub fn set_tour_values(&mut self, track: Uuid, values: &TourValues, checked: i64, now_ms: i64) -> Result<(), StorageError>` – lokale Änderung (`local_change`), schreibt beide Spalten und die Marke.
  - `pub fn set_sections_checked(&mut self, track: Uuid, checked: i64) -> Result<(), StorageError>` – keine Änderung von `rev`/`updated_at`.
  - `pub fn tours_to_check(&self, stamp: i64) -> Result<Vec<Uuid>, StorageError>` – fertige Touren des Scopes ohne Flüge, bei denen `sections_json IS NULL OR sections_checked IS NOT stamp`.

- [ ] **Step 1: Tests schreiben:**
  - `migration_13_adds_the_columns_and_keeps_tours`: Datenbank auf Version 12 mit einer Tour, dann öffnen → Tour da, `sections == None`.
  - `import_stores_sections_with_the_stats`; ebenso für `replace_segments` und `set_track_activity`.
  - `damaged_sections_read_as_none`: `UPDATE tracks SET sections_json = 'x'` → `list_tracks` und `readable_tracks` liefern die Tour mit `sections == None`, `stats` unverändert.
  - `set_tour_values_is_a_change_and_marks_checked`: `rev` steigt um 1; `tours_to_check(stamp)` enthält die Tour nicht mehr, `tours_to_check(stamp + 1)` schon.
  - `set_sections_checked_is_no_change`: `rev` und `updated_at_ms` gleich.
  - `tours_to_check_leaves_out_flights_and_other_owners` (zwei Scopes wie in `tests/scope.rs`).
- [ ] **Step 2:** `cargo test -p core-storage` → schlägt fehl.
- [ ] **Step 3: Implementieren**; Aufrufer in `core-app` auf `core_track::tour_values(&track)` umstellen (an jeder Stelle, die heute `compute_section_stats(..).0` speichert: `app.rs` `store_stats`, `retag_activity`, GPX-Import; `tour_import.rs:429,764`). Stellen, die nur anzeigen (`trip.rs`, `app.rs:270,430`), bleiben.
- [ ] **Step 4:** `cargo test -p core-storage -p core-app` → grün.
- [ ] **Step 5: Commit** `Store the section values of a tour next to its statistics`.

---

### Task 3: Abschnittswerte im Abgleich

**Files:**
- Modify: `crates/core-sync/src/content.rs`, `crates/core-storage/src/sync.rs` (`SyncTrack`, `sync_track`, `put_synced_track`), `crates/core-app/src/sync/entry.rs`
- Test: `crates/core-storage/tests/sync.rs`, `crates/core-app/tests/sync_store.rs` (oder die Datei, die heute Touren hin und zurück prüft)

**Interfaces:**
- Produces: `TrackData.values: Option<TourSections>` mit `#[serde(default)]`; `SyncTrack.values: Option<TourSections>`. `put_synced_track` schreibt `sections_json` wie gesendet (auch `NULL`) und setzt `sections_checked = NULL`.

- [ ] **Step 1: Tests schreiben:**
  - `track_data_without_values_reads` (`core-sync`): heutiges JSON ohne `values` → `values == None`.
  - `values_travel_with_the_tour`: Gerät A speichert Tour, Abgleich, Gerät B hat dieselben `sections`, auch bevor die Punkte da sind.
  - `a_tour_from_an_old_client_counts_as_not_computed`: empfangene Daten ohne `values` → `sections == None`, Tour in `tours_to_check`.
  - `receiving_clears_the_checked_mark`.
- [ ] **Step 2:** Tests laufen lassen → schlagen fehl.
- [ ] **Step 3: Implementieren.** `TRACK_FORMAT` nicht anfassen.
- [ ] **Step 4:** `cargo test -p core-sync -p core-storage -p core-app` → grün.
- [ ] **Step 5: Commit** `Sync the section values of a tour`.

---

### Task 4: Nachrechnen, Geländewerte, Sperre ohne Punkte

**Files:**
- Create: `crates/core-app/src/tour_values.rs`
- Modify: `crates/core-app/src/app.rs` (`dem_stats` nach `tour_values.rs` verschieben oder von dort nutzen; `set_track_activity`, `set_section_activity`, `retag_activity`), `lib.rs`
- Test: `crates/core-app/tests/tour_values.rs` (Aufbau mit Geländemodell wie `tests/track_elevation.rs`)

**Interfaces:**
- Consumes: Task 1–3; `crate::sync::points_not_here`; `App::dem_stats`.
- Produces:

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ValuesRefresh { pub recomputed: u32, pub terrain: u32, pub waiting: u32 }

impl App {
    /// Brings the stored values of the account's tours up to date. Safe to
    /// call often: a second run without news writes nothing.
    pub fn refresh_tour_values(&self) -> Result<ValuesRefresh, AppError>;
}
```

Regeln von `refresh_tour_values` (Spec „Nachrechnen“), je Tour aus `tours_to_check(stamp)`:

1. Die Tour wird gerade aufgezeichnet oder ihre Punkte sind nicht hier → `waiting += 1`, nichts schreiben.
2. `sections` fehlt oder `!fits(segmentzahl)` → `tour_values(&track)` neu; `recomputed += 1`. Das erneuert auch `stats_json` (Entscheidung des Nutzers).
3. Hat das Ergebnis oder der vorhandene Stand keine Geländewerte und liefert `dem_stats` für die ganze Tour Werte → `set_terrain`; `terrain += 1`. Vorhandene Geländewerte werden nie überschrieben.
4. Hat sich nach 2/3 etwas geändert → `set_tour_values(.., stamp, now)` und am Ende einmal `changed_locally()`; sonst nur `set_sections_checked(.., stamp)`.

`stamp` ist ein `i64` aus dem Stand der installierten Karten des Geräts (Hash über deren Kennungen und Fassungen, wie `maps` sie führt), sodass eine neu installierte Region die Touren ohne Geländewerte wieder prüfbar macht. Tourweise arbeiten und die Sperre `inner()` zwischen den Touren freigeben, damit eine Aufzeichnung nicht hängt.

Schreibende Wege (`finish`, `set_track_activity`, `set_section_activity`, `retag_activity`, GPX- und Paket-Import) rufen am Ende `refresh_tour_values` nicht selbst; die App stößt es an (Task 8). Sperre: `set_track_activity`, `set_section_activity` und `retag_activity` (für jede betroffene Tour, vor jeder Änderung) geben `AppError::NotFetchedYet` zurück, wenn `points_not_here`.

- [ ] **Step 1: Tests schreiben:**
  - `old_tours_get_values_and_fresh_stats`: Tour mit `sections_json = NULL` und absichtlich falschem `stats_json` → danach `sections` da, `stats` gleich `tour_values(..).stats`, `recomputed == 1`.
  - `a_second_run_writes_nothing`: `rev` aller Touren unverändert, Ergebnis `ValuesRefresh::default()`.
  - `terrain_is_filled_where_the_model_covers_the_tour`: mit Geländemodell `dem_ascent_m` gesetzt und gleich dem Abschnittswert aus `track_detail`; außerhalb des Modells `None` und kein Anstieg von `rev` beim zweiten Lauf.
  - `terrain_already_there_stays`: Geländewerte von Hand auf 1.0 gesetzt, Lauf → bleiben 1.0.
  - `tours_without_points_wait`: synchronisierte Tour ohne Punkte → `waiting == 1`, unverändert.
  - `nothing_but_the_values_changes`: Name, Sportart, Abschnitte, Punkte, Medien vor und nach dem Lauf gleich.
  - `flights_are_left_alone`.
  - `changing_the_activity_without_points_is_refused`: alle drei Wege → `Err(AppError::NotFetchedYet)`, Tour unverändert.
  - `a_new_region_makes_tours_checkable_again` (Stempel ändert sich).
- [ ] **Step 2:** `cargo test -p core-app --test tour_values` → schlägt fehl.
- [ ] **Step 3: Implementieren.**
- [ ] **Step 4:** `cargo test -p core-app` → grün (bestehende Tests zu `retag_activity` und Sportartwechsel anpassen, falls sie Touren ohne Punkte benutzen).
- [ ] **Step 5: Commit** `Recompute stored tour values and fill terrain elevation`.

---

### Task 5: `core-stats` – Touren

**Files:**
- Create: `crates/core-stats/Cargo.toml`, `src/lib.rs`, `src/query.rs`, `src/tours.rs`, `src/milestones.rs`
- Modify: `Cargo.toml` (Workspace-Abhängigkeit `core-stats`)
- Test: `crates/core-stats/tests/tours.rs`

**Interfaces:**
- Consumes: `Activity`, `SectionValues` aus `core-track`. Keine weiteren Abhängigkeiten außer `serde`, `uuid`.
- Produces:

```rust
// query.rs
/// From inclusive, to exclusive; the days are local calendar days "YYYY-MM-DD".
pub struct Span { pub from_ms: i64, pub to_ms: i64, pub from_day: String, pub to_day: String }
pub enum Metric { Time, Distance, Ascent }
pub struct Query {
    pub period: Option<Span>,      // None = "Gesamt"
    pub previous: Option<Span>,
    pub bars: Vec<Span>,
    pub metric: Metric,            // order of the sports
}

// tours.rs
pub struct TourInput { pub id: Uuid, pub name: Option<String>, pub sections: Vec<SectionValues> }
pub struct Sums { pub distance_m: f64, pub ascent_m: f64, pub descent_m: f64,
                  pub moving_s: f64, pub pause_s: f64, pub tours: u32 }
pub struct SportRow { pub activity: Activity, pub distance_m: f64, pub ascent_m: f64,
                      pub descent_m: f64, pub moving_s: f64 }
pub struct Bar { pub moving_s: f64, pub distance_m: f64, pub ascent_m: f64 }
pub enum RecordKind { LongestTour, MostAscent, LongestMoving, HighestPoint, TopSpeed }
pub struct Record { pub kind: RecordKind, pub activity: Option<Activity>, pub value: f64,
                    pub tour: Uuid, pub name: Option<String> }
pub struct TourStatistics { pub sums: Sums, pub previous: Option<Sums>,
    pub sports: Vec<SportRow>, pub bars: Vec<Bar>, pub records: Vec<Record>,
    pub milestones: Vec<Milestone> }
pub fn tour_statistics(tours: &[TourInput], query: &Query) -> TourStatistics;

// milestones.rs
pub enum Ladder { Ascent, Distance, DistanceOf(Activity), Flights, FlightHours }
pub struct Milestone { pub ladder: Ladder, pub current: f64,
    pub reached: Option<f64>, pub reached_at_ms: Option<i64>, pub next: Option<f64> }
```

Alle Ausgabetypen `Serialize` mit `#[serde(rename_all = "snake_case")]` für die Enums.

Festlegungen aus der Spec, die der Code treffen muss:
- Ein Abschnitt zählt in dem Zeitraum/Balken, in dem `start_ms` liegt; ohne `start_ms`, mit `start_ms <= 0` oder ohne `is_sound()`-Bestehen: ohne Zeit nur „Gesamt“, Rekorde, Meilensteine; nicht `is_sound` gar nicht.
- `tours` eines Zeitraums: Touren, deren erster Abschnitt mit Zeit darin beginnt; ohne jede Zeit nur bei „Gesamt“.
- Aufstieg/Abstieg über `SectionValues::ascent()`/`descent()`.
- Rast: nur `pause_s` der Summe (ihre `total_time_s`), keine Sportart. `pause_s` der Summe = Σ `pause_s()` der übrigen Abschnitte + Σ `total_time_s` der Rasten.
- `sports`: nur Sportarten mit Werten im Zeitraum, absteigend nach `metric`, Gleichstand in der Reihenfolge von `Activity::TOURS`. `Other` ist dabei.
- Rekorde immer über alles: vier über die ganze Tour (`activity: None`; `HighestPoint` aus `max_ele_m`); je Sportart außer `Other` `LongestTour` und `MostAscent`, bei `Longboard` statt `MostAscent` `TopSpeed`; je Sportart nur deren Abschnitte der Tour. Kein Rekord mit Wert 0. Gleichstand: die Tour mit dem früheren Beginn, dann die kleinere Id.
- Leitern (Werte in m bzw. km): Aufstieg 10 000 · 25 000 · 50 000 · 100 000 · 250 000 · 500 000; Distanz 500 · 1 000 · 2 500 · 5 000 · 10 000 · 25 000; Distanz je Sportart 100 · 250 · 500 · 1 000 · 2 500 · 5 000 · 10 000. `Ascent` und `Distance` immer in der Ausgabe, `DistanceOf` nur mit `reached`. Oberhalb der letzten Stufe `next == None`.
- `reached_at_ms`: Abschnitte nach `start_ms` aufsummieren, die ohne Zeit zuerst; der `start_ms` des Abschnitts, mit dem die Stufe überschritten wird; `None`, wenn sie schon durch Abschnitte ohne Zeit erreicht ist.

- [ ] **Step 1: Tests schreiben** (Hilfsfunktion `section(activity, start_ms, km, ascent, moving_s)`):
  - `sums_only_count_sections_that_begin_in_the_period`.
  - `a_tour_over_midnight_of_new_year_splits_by_section` – zwei Abschnitte, zwei Jahres-Spans; `tours` zählt nur im ersten.
  - `a_mixed_tour_feeds_two_sports` – Rad 10 km + Wandern 5 km → zwei Zeilen, Summe 15 km, `tours == 1`.
  - `a_rest_is_pause_and_no_sport`.
  - `terrain_ascent_wins_over_receiver_ascent`.
  - `sports_follow_the_metric` – Reihenfolge wechselt zwischen `Metric::Distance` und `Metric::Time`.
  - `previous_period_is_summed_separately`; ohne `previous` → `None`.
  - `bars_have_one_entry_per_span_even_when_empty`.
  - `sections_without_time_count_only_overall` – `start_ms: None` und `Some(0)`; ein Abschnitt in der Zukunft außerhalb aller Spans ebenso.
  - `unsound_sections_are_left_out` – `distance_m = f64::NAN` → Summen endlich.
  - `records_per_sport_use_only_their_sections`; `longboard_has_top_speed_instead_of_ascent`; `other_has_no_records`; `ties_go_to_the_earlier_tour`; `no_record_of_zero`.
  - `milestones_know_when_they_were_reached` – drei Touren à 4 000 m Aufstieg → `reached == Some(10_000.0)`, `reached_at_ms` = Beginn der dritten, `next == Some(25_000.0)`, `current == 12_000.0`.
  - `a_milestone_reached_by_undated_sections_has_no_date`.
  - `no_tours_give_zeros` – leere Eingabe: alle Summen 0, `records` leer, zwei Meilensteine ohne `reached`.
- [ ] **Step 2:** `cargo test -p core-stats` → schlägt fehl.
- [ ] **Step 3: Implementieren.**
- [ ] **Step 4:** `cargo test -p core-stats` und `cargo clippy -p core-stats --all-targets -- -D warnings` → grün.
- [ ] **Step 5: Commit** `Add core-stats with the statistics of tours`.

---

### Task 6: `core-stats` – Flüge

**Files:**
- Create: `crates/core-stats/src/flights.rs`
- Test: `crates/core-stats/tests/flights.rs`

**Interfaces:**
- Produces:

```rust
pub struct FlightInput { pub id: Uuid, pub label: String,
    pub at_ms: Option<i64>,          // takeoff, with a recording
    pub day: Option<String>,         // "YYYY-MM-DD", entered by hand
    pub duration_s: Option<u32>, pub max_altitude_m: Option<i32>, pub path_m: Option<f64>,
    pub max_climb_mps: Option<f64>, pub min_climb_mps: Option<f64>, pub site: Option<String> }
pub struct Before { pub flights: u32, pub minutes: Option<u32> }
pub struct FlightSums { pub flights: u32, pub seconds: u64, pub at_least: bool,
    pub longest_s: Option<u32>, pub sites: u32 }
pub struct FlightBar { pub seconds: u64, pub flights: u32 }
pub enum FlightRecordKind { Longest, Path, Altitude, Climb, Sink }
pub struct FlightRecord { pub kind: FlightRecordKind, pub value: f64, pub flight: Uuid, pub label: String }
pub struct FlightStatistics { pub sums: FlightSums, pub previous: Option<FlightSums>,
    pub before: Option<Before>,      // only without a period, and only if flights > 0
    pub bars: Vec<FlightBar>, pub records: Vec<FlightRecord>, pub milestones: Vec<Milestone> }
pub fn flight_statistics(flights: &[FlightInput], before: Before, query: &Query) -> FlightStatistics;
```

Festlegungen: Ein Flug mit `at_ms` liegt nach Zeitpunkt im Span, sonst mit `day` nach `from_day <= day < to_day`, sonst nur bei „Gesamt“. `before` zählt nur ohne `period` in `flights`/`seconds`; `at_least`, wenn einem gezählten Flug die Dauer fehlt oder `before.minutes == None` bei `before.flights > 0` (wie `totals()` in `tour-filter.ts`). `sites`: verschiedene nichtleere Namen, ohne Groß/Klein und Rand-Leerzeichen zu unterscheiden. `Sink` ist das kleinste `min_climb_mps`, nur wenn negativ; `Climb` nur wenn positiv. Leitern: Flüge 10 · 25 · 50 · 100 · 250 · 500; Flugstunden 5 · 10 · 25 · 50 · 100 · 250; beide immer in der Ausgabe; `before` zählt mit und gilt als vor allen Flügen gewesen.

- [ ] **Step 1: Tests schreiben:** `the_start_value_counts_only_overall`; `a_flight_by_hand_lands_on_its_day` (Tag gleich `from_day` drin, gleich `to_day` draußen); `a_flight_without_duration_makes_the_time_a_minimum`; `sites_are_counted_once`; `records_need_a_recording` (Flug nur mit `duration_s` kann `Longest` halten, aber nicht `Path`/`Altitude`); `a_flight_that_only_sinks_has_no_best_climb`; `milestones_include_the_start_value` (12 Startwert-Flüge + 0 → `reached == Some(10.0)`, `reached_at_ms == None`); `no_flights_give_zeros`.
- [ ] **Step 2–4:** fehlschlagen lassen, implementieren, `cargo test -p core-stats` grün.
- [ ] **Step 5: Commit** `Add the statistics of flights to core-stats`.

---

### Task 7: Statistik je Konto in `core-app`, Startwert je Konto

**Files:**
- Create: `crates/core-app/src/statistics.rs`
- Modify: `crates/core-app/src/lib.rs`, `crates/core-app/Cargo.toml`, `crates/core-app/src/flights/logbook.rs`, ggf. `crates/core-storage/src/flights.rs` (Abfrage der Besitzer)
- Test: `crates/core-app/tests/statistics.rs`

**Interfaces:**
- Consumes: Task 4–6, `readable_tracks`, `readable_flights`, `readable_recordings`, `flights::entry`, `FlightRow.data_json`, `start_value`.
- Produces:

```rust
#[derive(Serialize)]
pub struct TourStatisticsView { #[serde(flatten)] pub statistics: core_stats::TourStatistics,
    /// Finished tours that have no usable section values yet.
    pub waiting: u32 }
#[derive(Serialize)]
pub struct StatisticsExtent { pub first_tour_ms: Option<i64>, pub first_flight_ms: Option<i64>,
    pub first_flight_day: Option<String>, pub has_flights: bool }

impl App {
    pub fn tour_statistics(&self, query: &core_stats::Query) -> Result<TourStatisticsView, AppError>;
    pub fn flight_statistics(&self, query: &core_stats::Query) -> Result<core_stats::FlightStatistics, AppError>;
    pub fn statistics_extent(&self) -> Result<StatisticsExtent, AppError>;
}
```

`Query`, `Span`, `Metric` bekommen dafür `Deserialize`. `has_flights`: das Konto hat einen bestätigten Flug oder einen Startwert > 0. Eine Tour zählt, wenn `sections` da ist und `fits` zur Zahl ihrer Abschnitte (`track_activities`) passt; sonst `waiting`. Flüge: nur `confirmed`; `label` = Startplatz, sonst leer (die Oberfläche setzt das Datum davor); Werte aus `data_json`, bei Flügen von Hand nur `day` und `duration_s`.

Startwert je Konto: Schlüssel `flight_start_value` für `Scope::Unowned`, `flight_start_value:<uuid simple>` für `Scope::Owner`. Übernahme beim Lesen: fehlt der eigene Schlüssel, gibt es den alten, und gehören alle Flüge des Geräts (über alle Besitzer, mindestens einer) diesem Konto → eigenen Schlüssel schreiben, alten löschen. Sonst bleibt der alte beim Zustand ohne Konto. `Scope::Nobody` → Vorgabewert, Schreiben schlägt fehl wie bisher für Einträge.

- [ ] **Step 1: Tests schreiben:**
  - `statistics_are_per_account`: zwei Konten auf einem Gerät (Aufbau wie `core-storage/tests/scope.rs`), je eine Tour → jedes sieht nur seine Distanz.
  - `signed_out_gives_empty_statistics`: kein Fehler, Summen 0.
  - `a_tour_without_values_waits`: `waiting == 1`, Summen ohne sie; nach `refresh_tour_values` `waiting == 0`.
  - `a_damaged_tour_is_left_out`: `sections_json = '{'` → zählt als wartend, die andere Tour zählt.
  - `tours_being_recorded_do_not_count`.
  - `flights_use_the_stored_flight_data`: IGC aus `fixtures/flights` importieren → Rekord `Altitude` gleich `FlightDetail.data.max_altitude_m`.
  - `unconfirmed_flights_do_not_count`; `a_flight_by_hand_counts_with_its_duration`.
  - `the_start_value_moves_to_the_account_that_owns_the_flights`; `with_flights_of_two_accounts_it_stays_unowned`; `each_account_has_its_own_start_value`; `tours_overview` zeigt denselben Wert.
  - `extent_names_the_first_tour_and_flight`.
- [ ] **Step 2–4:** fehlschlagen lassen, implementieren, `cargo test -p core-app` grün.
- [ ] **Step 5: Commit** `Read the statistics of an account; keep the flight start value per account`.

---

### Task 8: Tauri-Befehle, API und Zeiträume in Base

**Files:**
- Create: `apps/base/src-tauri/src/stats.rs`, `apps/base/ui/src/stats-periods.ts`, `apps/base/ui/tests/stats-periods.test.mjs`
- Modify: `apps/base/src-tauri/src/main.rs` (`generate_handler!`, Start), `apps/base/ui/src/api.ts`

**Interfaces:**
- Produces (Rust): Befehle `tour_statistics(query)`, `flight_statistics(query)`, `statistics_extent()`, `refresh_tour_values()` (über `blocking`/`blocking_job` wie in `flights.rs`). Base stößt `refresh_tour_values` im Hintergrund an: nach dem Start, nach jeder Abgleichrunde und nach Import oder Sportartwechsel einer Tour (dort, wo Base heute auf diese Ereignisse reagiert); danach das Ereignis `stats:changed`, wenn `recomputed + terrain > 0`.
- Produces (TS, `api.ts`): Typen spiegelbildlich zu Task 5–7 (`Span`, `StatsQuery`, `TourStatistics`, `FlightStatistics`, `StatisticsExtent`) und `tourStatistics(query)`, `flightStatistics(query)`, `statisticsExtent()`.
- Produces (TS, `stats-periods.ts`, rein, ohne DOM):

```ts
export type PeriodChoice = { kind: "weeks" } | { kind: "year"; year: number } | { kind: "all" };
export type Metric = "time" | "distance" | "ascent";
/** Period, previous period and bars for a choice; `now` and `firstYear` come from outside. */
export function queryFor(choice: PeriodChoice, metric: Metric, now: Date, firstYear: number): StatsQuery;
export function barLabels(choice: PeriodChoice, now: Date, firstYear: number): string[];
```

  „weeks“: die 28 Kalendertage bis einschließlich heute, Vorzeitraum die 28 davor, 28 Balken je Tag. „year“: Kalenderjahr, Vorzeitraum das Jahr davor, 12 Balken je Monat. „all“: `period` und `previous` leer, ein Balken je Jahr von `firstYear` bis zum laufenden. Grenzen sind lokale Mitternachten (`new Date(y, m, d)`), `from_day`/`to_day` wie `localDay` in `tour-filter.ts`.

- [ ] **Step 1: Tests schreiben** (`stats-periods.test.mjs`, Aufbau wie `ui-logic.test.mjs`; mit `process.env.TZ = "Europe/Berlin"` vor dem Import):
  - `weeks: 28 bars, the last one is today`; `to_day` ist morgen.
  - `weeks across the end of summer time are 28 calendar days` (`now` = 2026-11-10): jeder Balken beginnt um lokale Mitternacht; der Span ist eine Stunde länger als 28 × 24 h.
  - `year: twelve bars, previous is the year before`; Dezember-Balken endet am 1. Januar des Folgejahres.
  - `all: one bar per year from the first year, no period`; `firstYear` nach dem laufenden Jahr → ein Balken.
  - `barLabels` hat so viele Einträge wie `bars`.
- [ ] **Step 2:** UI-Tests laufen lassen, wie das README es für `ui-logic.test.mjs` nennt → schlagen fehl.
- [ ] **Step 3: Implementieren** (Rust-Befehle, `api.ts`, `stats-periods.ts`).
- [ ] **Step 4:** UI-Tests grün; `pnpm typecheck` in `apps/base/ui`; `cargo build -p zerogrid-base`.
- [ ] **Step 5: Commit** `Expose the statistics to Base and compute the periods`.

---

### Task 9: Statistikseite in Base

**Files:**
- Create: `apps/base/ui/src/stats-view.ts`, `apps/base/ui/src/stats-chart.ts`
- Modify: `apps/base/ui/src/shell.ts` (`ViewName`, `VIEWS`, `PARENTS`: `stats`), `index.html` (Knopf `rail-stats` zwischen `rail-tours` und `rail-maps`; `<div class="view" id="view-stats">`), `icons.ts` (Symbol `stats`), `i18n/de.ts`, `design/components.css`, `main.ts`
- Test: `apps/base/ui/tests/stats-chart.test.mjs` für die reine Geometrie

**Interfaces:**
- Consumes: Task 8; `tours.reveal`, `tours.revealFlight`, `tours.select`, `shell.show("tours")` nach dem Muster von `IncomingPanel.show` (`incoming.ts:144-165`, einschließlich `saveNote` und `nameUnsaved`); `format.ts` (`kilometres`, `elevation`, `hours`, `speed`, `climb`).
- Produces:

```ts
// stats-chart.ts
/** Heights 0..1 of the bars; all 0 when nothing is finite and positive. */
export function barHeights(values: number[]): number[];
export function renderBars(svg: SVGSVGElement, values: number[], labels: string[], title: (i: number) => string): void;

// stats-view.ts
export class StatsView {
  constructor(host: { openTour(id: string): Promise<void>; openFlight(id: string): Promise<void>; showError(e: unknown): void });
  setActive(active: boolean): void;   // loads when it comes into sight
  refresh(): Promise<void>;           // after "stats:changed", a sync round or an account switch
}
```

Aufbau wie in der Spec „Was gezeigt wird“ und im Entwurf `statistik-aufbau.html` Variante B / `statistik-fluege-handy.html` links:
- Kopf: Reiter „Touren“ / „Flüge“ (Flüge nur bei `has_flights`), darunter Zeitraum-Schalter „4 Wochen“ · Jahr mit ‹ › · „Gesamt“. ‹ geht bis zum ersten Jahr mit Daten, › bis zum laufenden.
- Touren: vier Kacheln (Distanz; Aufstieg mit Abstieg klein; In Bewegung mit „Pausen …“ klein; Touren), je mit Vorzeitraum klein (bei Jahr „2025: …“, bei 4 Wochen „davor: …“, bei Gesamt nichts); Aktivität mit Schalter Zeit/Distanz/Aufstieg; Sportarten (Balkenbreite relativ zur größten, daneben Zeit · Distanz · ↑ · ↓); Rekorde (Überschrift mit „immer gesamt“); Meilensteine (erreicht mit Datum, nächster mit „noch x“). Bei `waiting > 0` eine Zeile „{n} Touren werden noch berechnet“.
- Flüge: Zeile „Eigene Auswertung, kein amtlicher Flugnachweis“; Kacheln Flüge („davon n Startwert“), Flugzeit („mind.“ bei `at_least`, „davon … Startwert“), Längster Flug, Startplätze; Aktivität Flugzeit/Flüge; Rekorde; Meilensteine.
- Der Schalter der Messgröße gilt für Diagramm und Reihenfolge der Sportarten zugleich und fragt neu ab.
- Leerer Zustand: ohne Touren bzw. Flüge ein Satz statt leerer Blöcke.
- Die Seite füllt die Seitenleiste; die Karte bleibt daneben wie bei „Einstellungen“. Bei schmaler Leiste brechen die Kacheln auf zwei Spalten um.
- Sportartnamen über die vorhandenen Schlüssel `activity.*`; alle neuen Texte unter `statistics.*` und `nav.stats` („Statistik“).
- In `main.ts`: `StatsView` anlegen, im `Shell`-Callback `stats.setActive(area === "stats")`, auf `stats:changed` und dort, wo `tours` nach Abgleich und Kontowechsel neu lädt, `stats.refresh()`.

- [ ] **Step 1: Test schreiben** (`stats-chart.test.mjs`): `barHeights([0, 5, 10])` → `[0, 0.5, 1]`; `barHeights([0, 0])` → `[0, 0]`; `barHeights([NaN, 4])` → `[0, 1]`; `barHeights([])` → `[]`.
- [ ] **Step 2:** läuft fehl.
- [ ] **Step 3: Implementieren** (Chart, Seite, Einbindung, Texte, Stile).
- [ ] **Step 4:** UI-Tests grün, `pnpm build` in `apps/base/ui` grün.
- [ ] **Step 5:** Base mit Testdaten starten und je ein Bild der Seite in hell, dunkel und OLED über `OUTDOOR_SNAPSHOT` mit `OUTDOOR_SNAPSHOT_STYLE=window:<…>` ansehen (dafür `showForSnapshot` in `diagnostics.ts` um die Statistikseite erweitern); gegen den Entwurf prüfen.
- [ ] **Step 6: Commit** `Show the statistics page in Base`.

---

### Task 10: Selbsttest, Doku, Abschluss von Meilenstein 1

**Files:**
- Create: `apps/base/ui/src/stats-selftest.ts`
- Modify: `apps/base/ui/src/diagnostics.ts` (Kopfkommentar, Aufruf), `apps/base/src-tauri/src/{commands.rs,selftest.rs}` (Variable durchreichen), `README.md`, `PLAN.md` (§5: Spalte `sections_json`, Version der Rechenregeln; §6: Verweis), `docs/ALGORITHMEN.md` (Abschnittswerte, Gelände vor GPS, Nachrechnen)

**Interfaces:**
- Produces: `OUTDOOR_SELFTEST_STATS=<Tourpaket.zip>;<Ordner mit IGC>` – importiert das Tourpaket (wie `OUTDOOR_SELFTEST_TOURS`) und die Flüge aus `fixtures/flights`, öffnet „Statistik“ mit einem echten Klick auf die Leiste, und prüft mit echten Mausereignissen:
  1. Kachel „Touren“ zeigt die Zahl der importierten Touren; Distanz gleich der Summe der Distanzen der Tourenliste.
  2. Schalter „Gesamt“ → Balken je Jahr; „4 Wochen“ → 28 Balken; Messgröße „Distanz“ ändert die Reihenfolge oder lässt sie stehen, die Seite bleibt gefüllt.
  3. Klick auf den Rekord „Längste Tour“ → Bereich „Touren“ ist offen und diese Tour ist gewählt.
  4. Zurück zu „Statistik“, Reiter „Flüge“ → Hinweiszeile da; Zahl der Flüge gleich der Summenzeile der Flugliste bei Filter „Flüge“/„Alle“; Startwert setzen (über das vorhandene Feld) → „davon n Startwert“ nur bei „Gesamt“.
  5. Klick auf den Rekord „Größte Höhe“ → der Flug ist geöffnet.
  6. Bericht und Ende wie die anderen Selbsttests; kein Pfad im Bericht.

- [ ] **Step 1:** Selbsttest schreiben und einbinden.
- [ ] **Step 2:** Laufen lassen (Aufruf wie für `OUTDOOR_SELFTEST_FLIGHTS` im README) → Bericht ohne Fehler. Fehler, die er findet, in der zuständigen Aufgabe beheben.
- [ ] **Step 3:** Die bestehenden Selbsttests `OUTDOOR_SELFTEST_TOURS` und `OUTDOOR_SELFTEST_FLIGHTS` laufen lassen → weiter grün (Startwert, Sportartwechsel).
- [ ] **Step 4:** Doku ergänzen.
- [ ] **Step 5: Gesamtprüfung:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo check -p core-ffi` (Trail baut weiter, auch wenn es die Statistik noch nicht zeigt); UI-Tests; `pnpm build`.
- [ ] **Step 6: Commit** `Self-test and document the statistics in Base`.
- [ ] **Step 7 (nach Task 11): Anhalten.** Dem Nutzer zeigen: Bilder der Seite, Ergebnis der Prüfungen, und die Schritte für die echten Daten – Datenbank sichern (Pfad wie bei Longboard), Base starten, Nachrechnen abwarten, Distanz/Zeit/Tourenzahl mit der Tourenliste vergleichen, einen Rekord anklicken. Vor Merge und Push fragen.

---

### Task 11: Sportart einer Tour und eines Abschnitts in Base ändern

Nachtrag vom 2026-12-10, vom Nutzer freigegeben; Spec-Abschnitt „Sportart in Base ändern“.

**Files:**
- Modify: `apps/base/src-tauri/src/tours.rs` (zwei Befehle), `main.rs` (`generate_handler!`), `apps/base/ui/src/api.ts`, `apps/base/ui/src/tours.ts` (Tour-Ansicht: Kopf und Abschnittsliste), `i18n/de.ts`, `design/components.css` falls nötig, `apps/base/ui/src/stats-selftest.ts`
- Test: Rust-Test der Befehle, wo Base seine Befehle heute testet; Selbsttest-Schritt

**Interfaces:**
- Consumes: `App::set_track_activity(id, activity) -> Result<TrackRecord, AppError>`, `App::set_section_activity(id, index, activity) -> Result<TrackDetail, AppError>` (beide mit `AppError::NotFetchedYet`, `FlightActivity`, `RecordingActive`, `InvalidSection`); `TrackDetail.points_here`; `SectionDetail { index, activity, reason }`; der Anstoß des Nachrechnens aus Task 8 (`stats.rs`).
- Produces:
  - Tauri-Befehle `track_set_activity(id, activity) -> TrackDetail` und `track_set_section_activity(id, index, activity) -> TrackDetail` (über `blocking_job`; danach das Nachrechnen im Hintergrund anstoßen wie nach einem Import).
  - `api.trackSetActivity(id, activity)`, `api.trackSetSectionActivity(id, index, activity)`.

Festlegungen:
- Auswahl je Abschnitt in der Abschnittsliste (`tours.ts`, dort wo heute `activity.${section.activity}` als Text steht): Rad, Longboard, MTB, Wandern, Skitour, Sonstiges in der Reihenfolge, die Base sonst benutzt. Rasten zeigen weiter nur „Rast“.
- Auswahl im Kopf der Tour (dort wo die Sportart der Tour steht): stellt alle Abschnitte außer Rasten um. Hat die Tour Abschnitte verschiedener Sportarten, zeigt sie vorher die gelistete Sportart der Tour; nach der Wahl sind alle gleich.
- Flüge: keine Auswahl, Text wie heute.
- `points_here == false`: beide Auswahlen gesperrt, darunter der Hinweis `tours.activity_needs_points` = „Die Sportart lässt sich ändern, sobald die Tour vollständig abgeglichen ist.“ Kommt `not_fetched_yet` dennoch vom Kern, dieselbe Meldung statt eines Fehlerdialogs.
- Nach Erfolg: Ansicht aus dem zurückgegebenen `TrackDetail` neu zeichnen (Werte, Abschnitte, Karte/Farben wie nach dem Laden), Listenzeile der Tour aktualisieren (Sportart, Werte), Statistikseite über den vorhandenen Weg auffrischen.
- Ungespeicherter Name oder Notiz: erst speichern wie bei den anderen Aktionen der Ansicht; schlägt das fehl, wird nichts geändert.
- Die Auswahl ist per Tastatur bedienbar; während des Befehls gesperrt, damit kein zweiter Wechsel überholt.

- [ ] **Step 1: Rust-Tests schreiben:** `set_section_activity_changes_one_section` (Rückgabe trägt die neue Sportart und neue Werte); `set_activity_changes_all_but_rests`; `a_flight_refuses` (Fehlercode `flight_activity`); Fehlercode `not_fetched_yet` wird durchgereicht.
- [ ] **Step 2:** laufen lassen → schlagen fehl.
- [ ] **Step 3: Implementieren** (Befehle, API, Oberfläche, Texte).
- [ ] **Step 4: Selbsttest erweitern** (`stats-selftest.ts`): eine importierte Tour öffnen, mit echten Mausereignissen die Sportart eines Abschnitts auf eine andere stellen → Abschnitt zeigt die neue Sportart; „Statistik“ öffnen → die Zeile der neuen Sportart enthält die Distanz dieses Abschnitts, die der alten ist um sie kleiner (oder fehlt). Dann im Kopf die ganze Tour umstellen → alle Abschnitte außer Rasten tragen sie.
- [ ] **Step 5:** `cargo test -p zerogrid-base`, UI-Tests, `pnpm build`, Selbsttest `OUTDOOR_SELFTEST_STATS` und `OUTDOOR_SELFTEST_TOURS` grün; README (Bedienung „Touren“) ergänzen.
- [ ] **Step 6: Commit** `Change the sport of a tour and its sections in Base`.
- [ ] **Step 7:** weiter mit Task 10, Step 7 (Anhalten und zeigen).
