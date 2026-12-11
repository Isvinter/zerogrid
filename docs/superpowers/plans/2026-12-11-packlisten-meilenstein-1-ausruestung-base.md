# Packlisten, Meilenstein 1: Ausrüstung und Module in Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Jedes Konto kann in Base seine Ausrüstung (Gegenstände mit Kategorie, Gewicht, „am Körper“) und seine Module (Gegenstände mit Anzahl, Bedingungen) anlegen, ändern und löschen; der neue Bereich „Ausrüstung“ in der Symbolleiste zeigt beides.

**Architecture:** Ein neues reines Crate `core-pack` hält Typen, Prüfregeln und die Gewichtssumme (das Zusammenstellen der Packliste kommt in Meilenstein 2 dazu). `core-storage` speichert Gegenstände und Module je Besitzer in neuen Tabellen (Migration 14, gleich mit der Tabelle der Packlisten und den Spalten für den Abgleich). `core-app` verbindet beides hinter der `App`-Fassade, Base ruft das über Tauri-Befehle. Die Oberfläche rechnet nichts.

**Tech Stack:** Rust (Workspace, rusqlite, serde, thiserror, uuid), Tauri 2, TypeScript ohne Framework, `node --test` für reine UI-Logik.

**Spec:** `docs/superpowers/specs/2026-12-11-packlisten-design.md` – vor jeder Aufgabe lesen. Dieser Plan deckt Meilenstein 1 ab; Packliste an der Route (2), Abgleich (3) und Trail (4) bekommen eigene Pläne.

## Global Constraints

- Branch `feature/packlisten`; nach diesem Meilenstein anhalten und dem Nutzer zeigen, nicht pushen ohne Nachfrage.
- Lints des Workspace gelten: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Code und Kommentare Englisch; UI-Texte Deutsch und nur in `apps/base/ui/src/i18n/de.ts`.
- Die Oberfläche rechnet keine Summen und prüft keine Eingaben fachlich (PLAN.md 2.2); sie formatiert mit `format.ts` und zeigt Fehler des Kerns nach ihrem Code.
- Keine voreingestellten Gegenstände oder Module: eine neue Datenbank hat leere Tabellen.
- Kategorien fest, in dieser Reihenfolge: Bekleidung, Schuhe, Schutz & Sicherheit, Sportgerät, Werkzeug & Ersatzteile, Technik, Übernachtung, Verpflegung, Sonstiges.
- Sportarten der Module: Rennrad, Trekkingrad, MTB, Longboard, Wandern, Skitour. Eigene Aufzählung, weder `Profile` noch `Activity`.
- Je Konto: alle Lese- und Schreibwege gehen über `Scope`; ohne Konto (`Scope::Unowned`) funktioniert alles lokal.
- Jede Änderung zählt `rev` hoch (`local_change`), Löschen setzt `deleted_at` (Grabstein), damit Meilenstein 3 ohne Migration abgleichen kann. In diesem Meilenstein wird nichts abgeglichen und `SYNC_LEVEL` bleibt 3.
- Ein gelöschter oder unbekannter Gegenstand in einem Modul wird übersprungen, nie ein Fehler.
- Farben und Abstände nur aus `design/tokens.css`, Bausteine aus `design/components.css`.
- Selbsttests der Oberfläche fahren echte Mausereignisse.
- Temporäre Worktrees für Probe-Merges brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, mit der Zeile `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>` am Ende.

## Review Focus

1. Modul, dessen gespeichertes JSON unlesbar ist oder ein neueres Format hat → das Modul fehlt in der Liste, die anderen Module und die Seite laden (Test in Aufgabe 4).
2. Name nur aus Leerzeichen, sehr lang, oder doppelt vergeben → leer und über 80 Zeichen werden abgelehnt, doppelte Namen sind erlaubt (Tests in Aufgabe 1 und 4).
3. Gewicht 0, negativ, mit Komma oder in kg getippt („1,2 kg“) → die Oberfläche liest Gramm als ganze Zahl; leer heißt „kein Gewicht“; alles andere zeigt den Fehler am Feld, nichts wird gespeichert (Tests in Aufgabe 1 und 6).
4. Gegenstand löschen, der in Modulen steckt → Module bleiben, zeigen ihn nicht mehr, ihr Gewicht und ihre Zahl sinken; die Rückfrage nennt die Zahl der betroffenen Module (Tests in Aufgabe 4 und 8).
5. Kontowechsel oder Abmelden bei offenem Bereich „Ausrüstung“ → danach die Ausrüstung des neuen Kontos, abgemeldet eine leere Seite ohne Fehler (Test in Aufgabe 4 mit zwei Scopes, Schritt im Selbsttest Aufgabe 8, wenn kombinierbar).
6. Modul mit einigen hundert Gegenständen und Ausrüstung mit einigen hundert Einträgen → Liste und Bearbeiten bleiben bedienbar; `data_json` bleibt weit unter den 256 KiB, die der Server je Eintrag annimmt (Test der Obergrenze in Aufgabe 1).

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-pack/` (neu: `Cargo.toml`, `src/lib.rs`, `src/model.rs`, `src/check.rs`, `src/weight.rs`, `tests/`) | Typen, Prüfregeln, Gewichtssumme |
| `Cargo.toml` (Workspace) | `core-pack` als Abhängigkeit |
| `crates/core-storage/src/migrations.rs`, `pack.rs` (neu), `scope.rs`, `sync.rs`, `lib.rs` | Tabellen, Lesen/Schreiben, Besitzer |
| `crates/core-app/src/pack.rs` (neu), `error.rs`, `lib.rs` | Fassade: Ausrüstung und Module |
| `apps/base/src-tauri/src/pack.rs` (neu), `main.rs`, `error.rs`, `commands.rs`, `selftest.rs` | Tauri-Befehle, Fehlercodes, Selbsttest-Schalter |
| `apps/base/ui/src/gear-logic.ts`, `gear-items.ts`, `gear-modules.ts`, `gear-view.ts`, `gear-selftest.ts` (neu) | Eingabe lesen, Reiter „Gegenstände“, Reiter „Module“, Bereich, Selbsttest |
| `apps/base/ui/src/shell.ts`, `main.ts`, `api.ts`, `format.ts`, `design/icons.ts`, `icons.ts`, `i18n/de.ts`, `index.html`, `design/components.css`, `diagnostics.ts` | Einbindung |
| `README.md` | Bedienung „Ausrüstung“ |

---

### Task 1: Crate `core-pack` – Typen und Prüfregeln

**Files:**
- Create: `crates/core-pack/Cargo.toml`, `crates/core-pack/src/lib.rs`, `src/model.rs`, `src/check.rs`
- Modify: `Cargo.toml` (Workspace: `core-pack = { path = "crates/core-pack" }`)
- Test: `crates/core-pack/tests/check.rs`

**Interfaces:**
- Produces (alles `pub`, re-exportiert aus `lib.rs`; alle Typen `Debug, Clone, PartialEq, Serialize, Deserialize`, Aufzählungen zusätzlich `Copy, Eq, Hash` und `#[serde(rename_all = "snake_case")]`):

```rust
pub enum Category { Clothing, Shoes, Safety, SportGear, Tools, Tech, Overnight, Food, Other }
impl Category { pub const ALL: [Category; 9]; /* in der Reihenfolge der Spec */
    pub fn as_str(self) -> &'static str; pub fn parse(text: &str) -> Option<Category>; }

pub enum PackSport { RoadBike, Trekking, Mtb, Longboard, Hike, SkiTour }
impl PackSport { pub const ALL: [PackSport; 6]; }

/// Which tours a module is for by their length.
pub enum DurationCondition { Any, MultiDay, Tent }   // Default: Any

pub struct GearInput { pub name: String, pub category: Category,
                       pub weight_g: Option<u32>, pub worn: bool }
pub struct Gear { pub id: Uuid, #[serde(flatten)] pub fields: GearInput }

pub struct ModuleItem { pub gear: Uuid, pub count: u32 }
pub struct Conditions {                      // Default: greift immer
    #[serde(default)] pub sports: Vec<PackSport>,
    #[serde(default)] pub duration: DurationCondition,
    #[serde(default)] pub min_ele_m: Option<u32>,
    #[serde(default)] pub manual_only: bool,
}
pub struct ModuleInput { pub name: String, pub conditions: Conditions, pub items: Vec<ModuleItem> }
pub struct Module { pub id: Uuid, #[serde(flatten)] pub fields: ModuleInput }

/// What a module row stores besides its name.
pub struct ModuleData { pub format: u32, pub conditions: Conditions, pub items: Vec<ModuleItem> }
pub const MODULE_FORMAT: u32 = 1;

pub const NAME_MAX: usize = 80;          // Zeichen, nicht Bytes
pub const WEIGHT_MAX_G: u32 = 100_000;
pub const COUNT_MAX: u32 = 99;
pub const ELEVATION_MAX_M: u32 = 9_000;
pub const MODULE_ITEMS_MAX: usize = 1_000;

#[derive(Debug, thiserror::Error, PartialEq, Eq, Clone, Copy)]
pub enum PackError { NameEmpty, NameTooLong, Weight, Count, Elevation, TooManyItems }

pub fn check_gear(input: GearInput) -> Result<GearInput, PackError>;
pub fn check_module(input: ModuleInput) -> Result<ModuleInput, PackError>;
```

- [ ] **Step 1: Tests schreiben** (`tests/check.rs`):
  - `gear_name_is_trimmed`: `"  Regenjacke "` → `"Regenjacke"`.
  - `gear_name_empty_or_blank_is_refused`: `""`, `"   "` → `Err(NameEmpty)`.
  - `gear_name_of_80_chars_passes_81_fails`: mit `"ä".repeat(80)` und `…(81)` (Zeichen zählen) → `Ok` / `Err(NameTooLong)`.
  - `gear_weight_zero_and_too_heavy_are_refused`: `Some(0)` → `Err(Weight)`; `Some(100_001)` → `Err(Weight)`; `Some(100_000)` und `None` → `Ok`.
  - `module_merges_duplicate_gear_with_largest_count`: Items `[(a,1),(b,2),(a,3)]` → `[(a,3),(b,2)]` (Reihenfolge des ersten Auftretens).
  - `module_count_zero_and_over_99_are_refused` → `Err(Count)`.
  - `module_sports_are_deduplicated_in_all_order`: `[Hike, Mtb, Hike]` → `[Mtb, Hike]` (Reihenfolge von `PackSport::ALL`).
  - `manual_only_clears_the_other_conditions`: `manual_only: true` mit Sport, `Tent`, `min_ele_m: Some(2000)` → `sports` leer, `Any`, `None`, `manual_only` bleibt `true`.
  - `min_elevation_zero_is_none_and_over_9000_refused`: `Some(0)` → `None`; `Some(9_001)` → `Err(Elevation)`.
  - `module_with_more_than_1000_items_is_refused` → `Err(TooManyItems)`; und `serde_json::to_string(&ModuleData{…1000 Items…}).len() < 256 * 1024`.
  - `category_all_is_in_spec_order_and_round_trips`: `Category::ALL.map(Category::as_str) == ["clothing","shoes","safety","sport_gear","tools","tech","overnight","food","other"]`; `parse(as_str(c)) == Some(c)`; `parse("x") == None`.
  - `conditions_default_reads_from_empty_json`: `serde_json::from_str::<Conditions>("{}")` == `Conditions::default()`.
- [ ] **Step 2:** `cargo test -p core-pack` → schlägt fehl (Crate fehlt).
- [ ] **Step 3: Implementieren.** `Cargo.toml` nach dem Muster von `crates/core-stats/Cargo.toml` (serde, serde_json nur dev, thiserror, uuid mit serde). Keine Abhängigkeit auf andere Crates des Workspace.
- [ ] **Step 4:** `cargo test -p core-pack` und `cargo clippy -p core-pack --all-targets -- -D warnings` → grün.
- [ ] **Step 5: Commit** `Add core-pack with the types and rules of gear and modules`.

---

### Task 2: `core-pack` – Gewichtssumme

**Files:**
- Create: `crates/core-pack/src/weight.rs`
- Modify: `crates/core-pack/src/lib.rs`
- Test: `crates/core-pack/tests/weight.rs`

**Interfaces:**
- Consumes: `Gear`, `ModuleItem` aus Aufgabe 1.
- Produces:

```rust
/// Weight of counted gear. Gear without a weight counts nowhere and is named.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WeightSum {
    pub total_g: u64,          // alles mit Gewicht
    pub pack_g: u64,           // wie total_g, ohne „am Körper“
    pub missing: Vec<String>,  // Namen ohne Gewicht, sortiert wie `sort_key`
    pub pieces: u32,           // Zahl der gefundenen Gegenstände (nicht Stücke)
}
/// `items` whose gear is not in `gear` are skipped.
pub fn weight_of(items: &[ModuleItem], gear: &[Gear]) -> WeightSum;
/// Order of names in lists: case-insensitive, then by the name itself.
pub fn sort_key(name: &str) -> (String, &str);
```

Meilenstein 2 benutzt `weight_of` für die Packliste; deshalb nimmt es Items und nicht ein Modul.

- [ ] **Step 1: Tests schreiben:**
  - `sums_weight_times_count`: Jacke 310 g × 1, Schlauch 120 g × 2 → `total_g == 550`, `pack_g == 550`, `pieces == 2`.
  - `worn_gear_counts_in_total_only`: Helm 300 g `worn` → `total_g == 300`, `pack_g == 0`.
  - `gear_without_weight_is_named_and_not_summed`: Stirnlampe `None`, „schlauch“ `None`, Jacke 310 → `total_g == 310`, `missing == ["schlauch", "Stirnlampe"]`.
  - `unknown_gear_is_skipped`: Item mit fremder Kennung → `pieces` zählt es nicht, kein Eintrag in `missing`.
  - `empty_items_give_zero`: `WeightSum::default()`.
  - `large_sum_does_not_overflow`: 1000 Items × 99 × 100 000 g → `total_g == 9_900_000_000`.
- [ ] **Step 2–4:** fehlschlagen lassen, implementieren, `cargo test -p core-pack` grün.
- [ ] **Step 5: Commit** `Sum the weight of counted gear in core-pack`.

---

### Task 3: Speichern in `core-storage`

**Files:**
- Modify: `crates/core-storage/src/migrations.rs` (Migration 14 anhängen), `scope.rs` (`OWNED_TABLES`), `sync.rs` (Löschen der Einträge eines Kontos, bei `DELETE FROM routes WHERE owner = ?1`), `lib.rs`
- Create: `crates/core-storage/src/pack.rs`
- Test: `crates/core-storage/tests/pack.rs`, Ergänzung in `tests/scope.rs`

**Interfaces:**
- Produces (in `impl Storage`, re-exportiert `GearFields`, `GearRow`, `ModuleRow`):

```rust
pub struct GearFields<'a> { pub name: &'a str, pub category: &'a str,
                            pub weight_g: Option<u32>, pub worn: bool }
pub struct GearRow { pub id: Uuid, pub name: String, pub category: String,
                     pub weight_g: Option<u32>, pub worn: bool,
                     pub updated_at_ms: i64, pub rev: i64 }
pub struct ModuleRow { pub id: Uuid, pub name: String, pub data_json: String,
                       pub updated_at_ms: i64, pub rev: i64 }

pub fn save_gear(&mut self, fields: &GearFields, now_ms: i64) -> Result<Uuid, StorageError>;
pub fn update_gear(&mut self, id: Uuid, fields: &GearFields, now_ms: i64) -> Result<(), StorageError>;
pub fn delete_gear(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError>;
pub fn list_gear(&self) -> Result<Vec<GearRow>, StorageError>;      // nicht gelöscht, Reihenfolge der Anlage
pub fn save_module(&mut self, name: &str, data_json: &str, now_ms: i64) -> Result<Uuid, StorageError>;
pub fn update_module(&mut self, id: Uuid, name: &str, data_json: &str, now_ms: i64) -> Result<(), StorageError>;
pub fn delete_module(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError>;
pub fn list_modules(&self) -> Result<Vec<ModuleRow>, StorageError>; // nicht gelöscht, Reihenfolge der Anlage
```

`core-storage` bekommt keine Abhängigkeit auf `core-pack`: Kategorie und Moduldaten sind hier Text, wie `plan_json` bei Routen.

- [ ] **Step 1: Tests schreiben** (`tests/pack.rs`, Aufbau wie `tests/storage.rs` und zwei Scopes wie `tests/scope.rs`):
  - `schema_version_is_14`.
  - `new_database_has_no_gear_and_no_modules`.
  - `gear_round_trips`: speichern, `list_gear` liefert Name, Kategorie, `Some(310)`, `worn`, `rev == 1`.
  - `update_gear_raises_rev_and_time`: danach `rev == 2`, `updated_at_ms` größer; bei gleichem `now_ms` trotzdem größer (wie `local_change`).
  - `delete_gear_leaves_a_tombstone`: nicht mehr in `list_gear`; Zeile mit `deleted_at` noch da (direkt per SQL über eine zweite Verbindung oder vorhandenen Testhelfer prüfen); zweites `delete_gear` → `NotFound`.
  - `update_and_delete_of_unknown_id_are_not_found`.
  - `gear_and_modules_are_per_owner`: unter `Scope::Owner(a)` angelegt, unter `Owner(b)` leer und `update`/`delete` → `NotFound`; unter `Scope::Nobody` leer, `save_gear` → `NoOwner`.
  - `module_round_trips_and_keeps_json_as_given`.
  - In `tests/scope.rs`: `claim_unowned_takes_gear_and_modules` (ohne Konto angelegt, nach `claim_unowned(a)` unter `Owner(a)` sichtbar) und `removing_an_account_removes_its_gear_and_modules` (an den vorhandenen Test zum Entfernen eines Kontos anlehnen).
- [ ] **Step 2:** `cargo test -p core-storage --test pack` → schlägt fehl.
- [ ] **Step 3: Migration 14** (ein Eintrag in `MIGRATIONS`, Kommentar `// 14: gear, modules and packing lists`):

```sql
CREATE TABLE gear (
    id BLOB PRIMARY KEY NOT NULL, owner BLOB, name TEXT NOT NULL, category TEXT NOT NULL,
    weight_g INTEGER, worn INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, deleted_at INTEGER,
    rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX gear_owner ON gear (owner);
-- Conditions and gear of a module as JSON (`core_pack::ModuleData`).
CREATE TABLE pack_modules (
    id BLOB PRIMARY KEY NOT NULL, owner BLOB, name TEXT NOT NULL, data_json TEXT NOT NULL,
    created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, deleted_at INTEGER,
    rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX pack_modules_owner ON pack_modules (owner);
-- At most one packing list per route; its id is derived from the route's. Filled from milestone 2 on.
CREATE TABLE pack_lists (
    id BLOB PRIMARY KEY NOT NULL, route_id BLOB NOT NULL UNIQUE, owner BLOB, data_json TEXT NOT NULL,
    created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, deleted_at INTEGER,
    rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0
) STRICT;
```

  Kein `synced_rev`: das heißt bei Routen „vom Desktop übernommen“ und hat hier keine Bedeutung.
- [ ] **Step 4: `pack.rs` implementieren** nach dem Muster der Routen in `storage.rs` (`atomic`, `self.scope.new_owner(&tx)`, `Uuid::now_v7()`, `local_change`, `self.scope.owns("owner")`, Löschen mit `deleted_at = MAX(?2, updated_at + 1)`). `OWNED_TABLES` um `gear`, `pack_modules`, `pack_lists` erweitern; dieselben drei Tabellen beim Entfernen eines Kontos in `sync.rs` löschen.
- [ ] **Step 5:** `cargo test -p core-storage -p core-app` → grün (Tests, die die Schema-Version oder die Zahl der Tabellen mit Besitzer festschreiben, anpassen).
- [ ] **Step 6: Commit** `Store gear and modules per owner (schema 14)`.

---

### Task 4: Fassade in `core-app`

**Files:**
- Create: `crates/core-app/src/pack.rs`
- Modify: `crates/core-app/src/lib.rs` (Modul, `pub use`), `error.rs` (`Pack(#[from] core_pack::PackError)`), `crates/core-app/Cargo.toml`
- Test: `crates/core-app/tests/pack.rs`

**Interfaces:**
- Consumes: Aufgabe 1–3.
- Produces (`pub use pack::{GearView, ModuleView, PackOverview}`):

```rust
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GearView { #[serde(flatten)] pub gear: Gear,
                      pub modules: u32 }            // in wie vielen Modulen des Kontos
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModuleView { #[serde(flatten)] pub module: Module,   // items: nur vorhandene Gegenstände
                        pub weight: WeightSum }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PackOverview { pub gear: Vec<GearView>, pub modules: Vec<ModuleView> }

impl App {
    pub fn pack_overview(&self) -> Result<PackOverview, AppError>;
    pub fn add_gear(&self, input: GearInput) -> Result<Uuid, AppError>;
    pub fn update_gear(&self, id: Uuid, input: GearInput) -> Result<(), AppError>;
    pub fn delete_gear(&self, id: Uuid) -> Result<(), AppError>;
    pub fn add_module(&self, input: ModuleInput) -> Result<Uuid, AppError>;
    pub fn update_module(&self, id: Uuid, input: ModuleInput) -> Result<(), AppError>;
    pub fn delete_module(&self, id: Uuid) -> Result<(), AppError>;
}
```

Eine Abfrage für die ganze Seite (`pack_overview`), damit Zähler und Gewichte nach jeder Änderung zusammenpassen. Sortierung: Gegenstände nach `Category::ALL`, darin nach `core_pack::sort_key`; Module nach `sort_key`. Schreibende Wege rufen `check_gear`/`check_module`, dann den Speicher mit `now_ms()`, dann `self.shared.changed_locally()` wie `rename_route`.

Lesen ist nachsichtig: Ein Gegenstand mit unbekannter Kategorie zählt als `Other`; ein Modul, dessen `data_json` sich nicht lesen lässt oder dessen `format` größer als `MODULE_FORMAT` ist, fehlt in der Übersicht; Items mit Gegenständen, die es nicht (mehr) gibt, fehlen in `ModuleView.module.items`, bleiben aber gespeichert, bis das Modul das nächste Mal gesichert wird. `add_module`/`update_module` nehmen unbekannte Gegenstände ohne Fehler an und speichern sie nicht.

- [ ] **Step 1: Tests schreiben** (`tests/pack.rs`, App wie in `tests/statistics.rs` aus `tests/common`):
  - `overview_of_a_new_app_is_empty`.
  - `gear_is_sorted_by_category_then_name`: „Zelt“ (Overnight), „regenjacke“ und „Daunenjacke“ (Clothing) → Daunenjacke, regenjacke, Zelt.
  - `gear_counts_its_modules`: Jacke in zwei Modulen → `modules == 2`; nach `delete_module` → 1.
  - `module_view_has_weight_and_missing`: Jacke 310 g, 2 × Schlauch ohne Gewicht → `weight.total_g == 310`, `missing == ["Schlauch"]`, `pieces == 2`.
  - `deleting_gear_drops_it_from_module_views`: danach `items.len()` und `weight.pieces` um 1 kleiner, kein Fehler; ein späteres `update_module` mit den gezeigten Items speichert den gelöschten nicht mehr.
  - `invalid_input_is_refused_and_writes_nothing`: `add_gear` mit leerem Namen → `AppError::Pack(PackError::NameEmpty)`, Übersicht bleibt leer.
  - `duplicate_names_are_allowed`: zwei Gegenstände „Socken“.
  - `unreadable_module_is_left_out` (Review Focus 1): ein Modul mit `data_json = "{"` und eines mit `{"format":2,…}` über `core_storage` direkt anlegen (wie andere Tests des Crates den Speicher erreichen), dazu ein gutes → Übersicht hat genau das gute, kein Fehler.
  - `unknown_category_reads_as_other`.
  - `overview_is_per_account` (Review Focus 5): zwei Konten wie in `tests/accounts.rs`; nach dem Wechsel sieht B nichts von A; abgemeldet (`Scope::Nobody`) leere Übersicht ohne Fehler.
- [ ] **Step 2:** `cargo test -p core-app --test pack` → schlägt fehl.
- [ ] **Step 3:** implementieren.
- [ ] **Step 4:** `cargo test -p core-app` → grün; `cargo check -p core-ffi` → grün (Trail baut weiter).
- [ ] **Step 5: Commit** `Add gear and modules to the app facade`.

---

### Task 5: Tauri-Befehle und Fehlercodes

**Files:**
- Create: `apps/base/src-tauri/src/pack.rs`
- Modify: `apps/base/src-tauri/src/main.rs` (`mod pack;`, Befehle in `generate_handler!`), `error.rs` (`code_of`), `apps/base/src-tauri/Cargo.toml` (`core-pack`)
- Modify: `apps/base/ui/src/api.ts`, `i18n/de.ts`

**Interfaces:**
- Consumes: Aufgabe 4.
- Produces (Rust, alle `async` über `blocking(handle, …)` wie `stats.rs`):
  `pack_overview() -> PackOverview`, `add_gear(input: GearInput) -> Uuid`, `update_gear(id: Uuid, input: GearInput)`, `delete_gear(id: Uuid)`, `add_module(input: ModuleInput) -> Uuid`, `update_module(id: Uuid, input: ModuleInput)`, `delete_module(id: Uuid)`.
- Fehlercodes in `code_of`: `PackError::NameEmpty` → `pack_name_empty`, `NameTooLong` → `pack_name_long`, `Weight` → `pack_weight`, `Count` → `pack_count`, `Elevation` → `pack_elevation`, `TooManyItems` → `pack_too_many`.
- Produces (`api.ts`, Abschnitt `// --- gear and modules (mirrors core-pack and core-app::pack) ---`):

```ts
export type GearCategory = "clothing" | "shoes" | "safety" | "sport_gear" | "tools" | "tech" | "overnight" | "food" | "other";
export const GEAR_CATEGORIES: GearCategory[];           // in dieser Reihenfolge
export type PackSport = "road_bike" | "trekking" | "mtb" | "longboard" | "hike" | "ski_tour";
export const PACK_SPORTS: PackSport[];
export type DurationCondition = "any" | "multi_day" | "tent";
export interface GearInput { name: string; category: GearCategory; weight_g: number | null; worn: boolean }
export interface GearView extends GearInput { id: string; modules: number }
export interface ModuleItem { gear: string; count: number }
export interface Conditions { sports: PackSport[]; duration: DurationCondition; min_ele_m: number | null; manual_only: boolean }
export interface ModuleInput { name: string; conditions: Conditions; items: ModuleItem[] }
export interface WeightSum { total_g: number; pack_g: number; missing: string[]; pieces: number }
export interface ModuleView extends ModuleInput { id: string; weight: WeightSum }
export interface PackOverview { gear: GearView[]; modules: ModuleView[] }
export const pack: { overview(): Promise<PackOverview>; addGear(input: GearInput): Promise<string>;
  updateGear(id: string, input: GearInput): Promise<void>; deleteGear(id: string): Promise<void>;
  addModule(input: ModuleInput): Promise<string>; updateModule(id: string, input: ModuleInput): Promise<void>;
  deleteModule(id: string): Promise<void> };
```

- Texte in `de.ts`: `error.pack_name_empty` „Bitte einen Namen eingeben.“, `error.pack_name_long` „Der Name ist zu lang (höchstens 80 Zeichen).“, `error.pack_weight` „Das Gewicht muss zwischen 1 g und 100 kg liegen.“, `error.pack_count` „Die Anzahl muss zwischen 1 und 99 liegen.“, `error.pack_elevation` „Die Höhe muss zwischen 1 m und 9000 m liegen.“, `error.pack_too_many` „Ein Modul fasst höchstens 1000 Gegenstände.“ (Schlüsselform an die vorhandenen Fehlertexte anpassen.)

- [ ] **Step 1: Test schreiben** in `apps/base/src-tauri/src/error.rs` (bei den vorhandenen Tests zu `code_of`): `pack_errors_have_their_own_codes` für alle sechs Varianten.
- [ ] **Step 2:** `cargo test -p zerogrid-base` → schlägt fehl.
- [ ] **Step 3:** implementieren (Rust und `api.ts`).
- [ ] **Step 4:** `cargo test -p zerogrid-base` grün; `pnpm typecheck` in `apps/base/ui` grün.
- [ ] **Step 5: Commit** `Expose gear and modules to Base's page`.

---

### Task 6: Reine UI-Logik – Eingabe lesen, Gewicht zeigen

**Files:**
- Create: `apps/base/ui/src/gear-logic.ts`
- Modify: `apps/base/ui/src/format.ts`
- Test: `apps/base/ui/tests/gear-logic.test.mjs`

**Interfaces:**
- Produces:

```ts
// format.ts
/** "310 g" below 1 kg, else "7,4 kg" with one decimal. */
export function weight(grams: number): string;

// gear-logic.ts — no DOM, no i18n lookup
/** Grams typed by hand: "" → null (no weight); digits → that number; anything else → "invalid". */
export function parseGrams(text: string): number | null | "invalid";
/** Whole number typed by hand, for count and elevation: "" → null; digits → number; else "invalid". */
export function parseWhole(text: string): number | null | "invalid";
/** Gear grouped by category in the order of GEAR_CATEGORIES; empty categories left out. */
export function byCategory<T extends { category: GearCategory }>(gear: T[]): { category: GearCategory; gear: T[] }[];
/** What a module's conditions say, as message keys with values, in fixed order: sports, duration, elevation; manual-only alone; none → "always". */
export function conditionParts(c: Conditions): { key: MessageKey; value?: string }[];
/** The "ohne: a, b und 5 weitere" names: at most `limit` names and the count of the rest. */
export function missingShown(missing: string[], limit: number): { names: string[]; more: number };
```

`parseGrams` nimmt nur Ziffern mit Leerzeichen am Rand. „1,2“, „1.2“, „1,2 kg“, „-5“, „12g“ sind `"invalid"`; ob 0 oder 100 001 zulässig ist, entscheidet der Kern.

- [ ] **Step 1: Tests schreiben** (Import wie `tests/stats-periods.test.mjs`):
  - `weight`: `0` → „0 g“, `310` → „310 g“, `999` → „999 g“, `1000` → „1,0 kg“, `7449` → „7,4 kg“, `7450` → „7,5 kg“ (auf 100 g kaufmännisch runden, vor dem Formatieren in ganzen Gramm rechnen).
  - `parseGrams`: `""` und `"  "` → `null`; `" 310 "` → `310`; `"0"` → `0`; `"1,2"`, `"1.2"`, `"1,2 kg"`, `"-5"`, `"12g"`, `"1e3"` → `"invalid"`.
  - `byCategory`: gemischte Eingabe → Gruppen in der Reihenfolge von `GEAR_CATEGORIES`, Reihenfolge innerhalb unverändert, leere Kategorien fehlen.
  - `conditionParts`: Vorgabe → genau `[{key: "gear.condition.always"}]`; `manual_only` → genau `[{key: "gear.condition.manual"}]`; Sport MTB + Tent + 2000 → drei Teile in dieser Reihenfolge, der letzte mit `value: "2000"`.
  - `missingShown(["a","b","c","d","e"], 3)` → `{names: ["a","b","c"], more: 2}`; mit zwei Namen → `more: 0`.
- [ ] **Step 2:** `node --test apps/base/ui/tests/gear-logic.test.mjs` → schlägt fehl.
- [ ] **Step 3:** implementieren.
- [ ] **Step 4:** `node --test apps/base/ui/tests/*.test.mjs` und `pnpm typecheck` → grün.
- [ ] **Step 5: Commit** `Add the page logic of gear input and weights`.

---

### Task 7: Bereich „Ausrüstung“ in Base

**Files:**
- Create: `apps/base/ui/src/gear-view.ts`, `gear-items.ts`, `gear-modules.ts`
- Modify: `apps/base/ui/src/shell.ts` (`ViewName`, `VIEWS`, `PARENTS`: `"gear"` nach `"stats"`), `design/icons.ts` und `icons.ts` (Symbol `gear`: ein Rucksack, im Strich der vorhandenen Symbole), `index.html` (Knopf `rail-gear`, `<div class="view" id="view-gear" hidden>`), `main.ts`, `i18n/de.ts`, `design/components.css`

**Interfaces:**
- Consumes: `pack` aus `api.ts` (Aufgabe 5), `gear-logic.ts` und `weight` (Aufgabe 6).
- Produces:

```ts
export class GearView {
  constructor(deps: { showError(error: unknown): void; confirm(text: string): Promise<boolean> });
  setActive(active: boolean): void;   // lädt beim Öffnen
  refresh(): Promise<void>;           // liest pack.overview() und zeichnet beide Reiter
  reset(): void;                      // Kontowechsel: leeren, offenes Formular schließen
}
```

`main.ts` bindet sie wie `StatsView` ein: `gear.setActive(area === "gear")`, `gear.reset()` und `gear.refresh()` an denselben Stellen des Kontowechsels wie `stats`. `confirm` ist die Rückfrage, die Base schon für das Löschen von Touren und Routen benutzt.

**Aufbau der Seite** (Kennungen sind fest, der Selbsttest in Aufgabe 8 benutzt sie):

- Reiter `#gear-tab-items` „Gegenstände“ und `#gear-tab-modules` „Module“ (`.tabs` wie auf der Statistikseite); „Gegenstände“ ist beim Öffnen gewählt.
- **Gegenstände** (`#gear-items`): Knopf `#gear-add` „Gegenstand hinzufügen“. Darunter je Kategorie eine Überschrift und eine `.zg-list`; Zeile `.zg-list-row[data-gear="<id>"]` mit Name, rechts Gewicht (`weight()` oder „–“), darunter als Fakten „am Körper“ (falls gesetzt) und „in 2 Modulen“ (falls > 0). Klick auf die Zeile öffnet das Formular an ihrer Stelle.
- **Formular Gegenstand** (`#gear-form`): `#gear-name` (Text), `#gear-category` (`select` mit den neun Kategorien), `#gear-weight` (Text, Einheit „g“ daneben), `#gear-worn` (Kästchen „trage ich am Körper“), `#gear-save`, `#gear-cancel`, beim Bearbeiten `#gear-delete`. Fehler des Kerns stehen in `#gear-form-error` unter dem betroffenen Feld; `parseGrams` → `"invalid"` zeigt `error.pack_weight`, ohne den Kern zu rufen. Neu angelegt merkt sich das Formular die zuletzt gewählte Kategorie (nur für die Sitzung).
- **Löschen eines Gegenstands:** Rückfrage „‚Regenjacke‘ löschen?“; steckt er in Modulen, zusätzlich „Er steht in 2 Modulen und verschwindet dort.“
- **Module** (`#gear-modules`): Knopf `#module-add` „Modul hinzufügen“; hat das Konto keinen Gegenstand, ist er gesperrt und daneben steht `gear.modules.needGear`. Zeile `.zg-list-row[data-module="<id>"]`: Name; Fakten: Bedingungen aus `conditionParts` mit „ · “ verbunden, „12 Gegenstände“, Gewicht `weight(total_g)`; hat `missing` Einträge, darunter „ohne: a, b, c und 2 weitere“ (`missingShown(…, 3)`).
- **Formular Modul** (`#module-form`): `#module-name`; Bedingungen: sechs Kästchen `#module-sport-<sport>`, Auswahl `#module-duration` (egal / Mehrtagestour / Mehrtagestour mit Zelt), `#module-ele` (Text, „ab … m“, leer = egal), `#module-manual` (Kästchen „nur von Hand anhaken“; angehakt sperrt die anderen drei). Darunter die Ausrüstung nach Kategorie, je Gegenstand ein Kästchen `[data-pick="<id>"]` und, wenn angehakt, ein Zahlfeld `[data-count="<id>"]` (Vorgabe 1). `#module-save`, `#module-cancel`, beim Bearbeiten `#module-delete` (Rückfrage „Modul ‚MTB‘ löschen? Die Gegenstände bleiben in der Ausrüstung.“).
- **Leere Seite:** ohne Gegenstände `#gear-empty` mit `gear.empty` (unten); ohne Module im Reiter „Module“ `gear.modules.empty`.
- Nach jedem Speichern und Löschen `refresh()`; die Seite hält keine eigene Kopie, die sie selbst fortschreibt.

**Texte** (`de.ts`): `nav.gear` „Ausrüstung“, `title.gear` „Ausrüstung“, `gear.tab.items` „Gegenstände“, `gear.tab.modules` „Module“, `gear.category.<c>` mit den neun Namen der Spec, `gear.sport.<s>` „Rennrad“, „Trekkingrad“, „MTB“, „Longboard“, „Wandern“, „Skitour“, `gear.condition.always` „immer“, `gear.condition.manual` „nur von Hand“, `gear.condition.multi_day` „Mehrtagestour“, `gear.condition.tent` „mit Zelt“, `gear.condition.elevation` „ab {value} m“, `gear.empty` „Noch keine Ausrüstung. Lege hier deine Gegenstände an, mit Kategorie und – wenn du magst – Gewicht. Aus ihnen stellst du danach Module zusammen, zum Beispiel ‚MTB‘ oder ‚Zelt‘.“, `gear.modules.empty` „Noch keine Module. Ein Modul ist eine Auswahl deiner Gegenstände mit der Angabe, wann sie mitkommt.“, `gear.modules.needGear` „Lege zuerst Gegenstände an.“ Übrige Beschriftungen nach Bedarf im selben Namensraum.

- [ ] **Step 1:** `shell.ts`, Symbol, `index.html`, `nav.gear`/`title.gear` – der Bereich öffnet sich leer. `pnpm typecheck` grün.
- [ ] **Step 2:** `gear-items.ts` mit Liste und Formular; `gear-view.ts` mit Reitern, `refresh`, `reset`; Einbindung in `main.ts`.
- [ ] **Step 3:** `gear-modules.ts` mit Liste und Formular.
- [ ] **Step 4:** `pnpm build` in `apps/base/ui` und `cargo build -p zerogrid-base` grün; Base starten und von Hand: Gegenstand anlegen, ändern, Modul anlegen, Gegenstand löschen – die Modulzeile ändert sich mit. Hell und dunkel ansehen.
- [ ] **Step 5: Commit** `Add the gear area with items and modules to Base`.

---

### Task 8: Selbsttest, Doku, Abschluss von Meilenstein 1

**Files:**
- Create: `apps/base/ui/src/gear-selftest.ts`
- Modify: `apps/base/src-tauri/src/commands.rs` (`SELFTEST_GEAR_ENV = "OUTDOOR_SELFTEST_GEAR"`, Befehl `selftest_gear`), `selftest.rs`, `main.rs`, `apps/base/ui/src/diagnostics.ts`, `README.md`, `PLAN.md` (Stand)

**Interfaces:**
- Consumes: die Kennungen aus Aufgabe 7.
- Produces: `OUTDOOR_SELFTEST_GEAR=1` startet Base mit frischem Datenordner, fährt die Schritte unten mit echten Mausereignissen und Tastatureingaben (Helfer wie in `stats-selftest.ts`), schreibt den Bericht und beendet Base; Einbindung und Bericht nach dem Muster von `OUTDOOR_SELFTEST_STATS`.

Schritte und was der Bericht festhält (`report.gear_*`):

1. Bereich über `#rail-gear` öffnen → `#gear-empty` sichtbar, `#module-add` im Reiter „Module“ gesperrt.
2. „Regenjacke“, Bekleidung, „310“ anlegen → eine Zeile unter „Bekleidung“ mit „310 g“.
3. „Helm“, Schutz & Sicherheit, „300“, am Körper; „Schlauch“, Werkzeug & Ersatzteile, ohne Gewicht → drei Zeilen in drei Kategorien in der Reihenfolge der Spec; Schlauch zeigt „–“.
4. Gewicht „1,2 kg“ eintippen und speichern → `#gear-form-error` zeigt den Text von `error.pack_weight`, die Liste hat weiter drei Zeilen (Review Focus 3).
5. Leerer Name → Text von `error.pack_name_empty`.
6. Modul „MTB“: Sport MTB, Regenjacke, Helm, Schlauch mit Anzahl 2 → Zeile mit „MTB“, „3 Gegenstände“, „610 g“, „ohne: Schlauch“.
7. Modul „Kälte“ nur von Hand, Regenjacke → Zeile zeigt „nur von Hand“; im Formular sind Sport, Dauer und Höhe gesperrt. Reiter „Gegenstände“: Regenjacke zeigt „in 2 Modulen“.
8. Regenjacke löschen → die Rückfrage nennt „2 Modulen“; danach zeigt „MTB“ „2 Gegenstände“ und „300 g“, „Kälte“ „0 Gegenstände“ (Review Focus 4).
9. Modul „Kälte“ löschen → eine Modulzeile; die Ausrüstung hat weiter zwei Zeilen.
10. Wenn sich der Selbsttest mit dem der Konten kombinieren lässt (`OUTDOOR_SELFTEST_ACCOUNTS`): Konto wechseln → der Bereich ist leer (Review Focus 5). Sonst im Bericht vermerken, dass der Test in Aufgabe 4 das abdeckt.

- [ ] **Step 1:** Selbsttest schreiben und einbinden.
- [ ] **Step 2:** Selbsttest laufen lassen (Aufruf wie für `OUTDOOR_SELFTEST_STATS` im README) → alle Schritte grün; Fehler in Aufgabe 7 beheben, nicht im Test umgehen.
- [ ] **Step 3:** README: Abschnitt „Ausrüstung“ in der Bedienung von Base (Gegenstände, Module, Bedingungen, Gewicht mit „ohne …“), Selbsttest in der Liste der Schalter. `PLAN.md`: Stand der Packlisten (Meilenstein 1 fertig, 2–4 offen).
- [ ] **Step 4: Gesamtprüfung:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo check -p core-ffi`; `node --test apps/base/ui/tests/*.test.mjs`; `pnpm build` in `apps/base/ui`; Selbsttests `OUTDOOR_SELFTEST_GEAR` und `OUTDOOR_SELFTEST_STATS` grün.
- [ ] **Step 5: Commit** `Self-test and document the gear area of Base`.
- [ ] **Step 6:** Anhalten und dem Nutzer zeigen: was er in Base ausprobieren kann (eigene Ausrüstung und Module anlegen – die bleiben für Meilenstein 2 erhalten), und dass vor dem ersten Start mit echten Daten die Datenbank auf Schema 14 geht (nur neue Tabellen; Sicherung der Datenbank wie bei den früheren Schema-Schritten empfehlen).
