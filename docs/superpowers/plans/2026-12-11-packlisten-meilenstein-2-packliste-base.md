# Packlisten, Meilenstein 2: Packliste an der Route in Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Zu jeder gespeicherten Route zeigt Base eine Packliste, die aus den Sportarten der Route, den Angaben des Nutzers (Dauer, Zelt), der höchsten Höhe und den Modulen des Kontos frisch berechnet wird; der Nutzer schaltet Sportarten und Module um, streicht und ergänzt Gegenstände, hakt ab und sieht das Gewicht.

**Architecture:** Das Zusammenstellen ist eine reine Funktion in `core-pack` (Route-Fakten, gespeicherte Angaben, Module, Ausrüstung → fertige Liste). `core-storage` hält je Route höchstens eine Zeile in `pack_lists` (Tabelle seit Schema 14 vorhanden, keine Migration) mit den Angaben als JSON. `core-app` liest die Fakten der Route aus ihrem gespeicherten Plan, bietet je Bedienschritt eine Schreibfunktion und gibt nach jedem Schritt die neu berechnete Liste zurück. Base zeigt sie als Unterseite von „Planen“; die Oberfläche rechnet nichts.

**Tech Stack:** Rust (Workspace, rusqlite, serde, uuid mit `v5`), Tauri 2, TypeScript ohne Framework, `node --test` für reine UI-Logik.

**Spec:** `docs/superpowers/specs/2026-12-11-packlisten-design.md` – vor jeder Aufgabe lesen, besonders „Packliste“, „Zusammenstellen“ und „Was auf keinen Fall passieren darf“. Meilenstein 1 (Ausrüstung und Module) ist in `main`; Abgleich (3) und Trail (4) bekommen eigene Pläne.

## Global Constraints

- Branch `feature/packlisten-2`; nach diesem Meilenstein anhalten und dem Nutzer zeigen, nicht pushen ohne Nachfrage.
- Lints des Workspace gelten: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Code und Kommentare Englisch; UI-Texte Deutsch und nur in `apps/base/ui/src/i18n/de.ts`.
- Die Oberfläche rechnet nichts (PLAN.md 2.2): Reihenfolge, Zähler, Gewicht, „ohne …“ und der Zustand jedes Kästchens kommen aus dem Kern. Sie hält keine eigene Kopie, die sie fortschreibt: jede Schreibfunktion liefert die neue Liste.
- Ein Gegenstand steht in einer Liste genau einmal, auch wenn gespeicherte Moduldaten ihn doppelt nennen. Bei mehreren Quellen gilt die größte Anzahl.
- Eine Änderung an Modul, Gegenstand oder Route schreibt nie in `pack_lists`; ein Schritt in der Packliste ändert nie die Route (`routes.rev` bleibt).
- Gelöschte oder unbekannte Gegenstände und Module in den gespeicherten Angaben werden übersprungen, nie entfernt und nie ein Fehler.
- Eine Handangabe ist nur gespeichert, solange sie vom Automatischen abweicht.
- Die Packliste entsteht mit der ersten Änderung, nicht beim Öffnen. Ein Schritt, der nichts ändert, schreibt nichts (kein `rev`).
- Die Kennung einer Packliste ist `Uuid::new_v5(&PACK_LIST_NAMESPACE, route_id.as_bytes())` mit `PACK_LIST_NAMESPACE = 6f0c1b9e-5d0a-4c7e-9a41-70a3c1e5b2d4`.
- Je Konto: alle Wege gehen über `Scope`; Schreibbefehle in Base laufen über `blocking_job`.
- Ein Modul mit der Bedingung „Mehrtagestour“ greift auch bei „Mehrtagestour mit Zelt“; eines mit „mit Zelt“ nur dort.
- Kein Abgleich in diesem Meilenstein; `SYNC_LEVEL` bleibt 3. Jede Änderung zählt trotzdem `rev` hoch, Löschen setzt `deleted_at`.
- Farben und Abstände nur aus `design/tokens.css`, Bausteine aus `design/components.css`. Selbsttests fahren echte Mausereignisse.
- Temporäre Worktrees für Probe-Merges brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Die Route ändert sich, nachdem die Liste Handangaben hat (Teilstück von MTB auf Wandern) → die Liste folgt der Route, die Handangaben bleiben, `pack_lists.rev` bleibt (Test in Aufgabe 3).
2. Ein Gegenstand wird gelöscht, der gestrichen, hinzugenommen oder abgehakt ist; ein Modul wird gelöscht, das von Hand an ist → die Liste öffnet, zeigt sie nicht, zählt sie nicht (Tests in Aufgabe 1 und 3).
3. Route ohne Höhen (kein Geländemodell) und ein Modul „ab 2000 m“ → greift nicht von selbst, lässt sich von Hand anhaken (Test in Aufgabe 1).
4. Alte gespeicherte Route, deren Plan keine Teilstücke kennt → Sportarten aus der Spalte `profile` der Route („mtb+hike“), Liste öffnet (Test in Aufgabe 3).
5. Die Packliste ist offen und die Route verschwindet (gelöscht, Kontowechsel, abgemeldet) → die Unterseite schließt sich zur Planung, kein Fehlerdialog in Schleife (Test in Aufgabe 3 für `not_found`, Schritt im Selbsttest Aufgabe 7).
6. Gespeicherte Angaben unlesbar oder neueres Format → die Seite sagt es, jeder Schreibschritt wird abgelehnt, die Zeile bleibt unverändert (Test in Aufgabe 3).
7. Sehr schnelles Abhaken vieler Gegenstände → kein Haken geht verloren, die Anzeige springt nicht auf einen älteren Stand zurück (Test der Reihenfolge in Aufgabe 5, Schritt im Selbsttest).

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-pack/src/list.rs` (neu), `lib.rs`, `tests/list.rs` | Angaben, Zusammenstellen, Normalisieren |
| `Cargo.toml` (Workspace: `uuid` mit `v5`), `crates/core-storage/src/pack.rs`, `storage.rs` (`delete_route`), `tests/pack.rs` | Zeile der Packliste |
| `crates/core-app/src/pack_list.rs` (neu), `error.rs`, `lib.rs`, `tests/pack_list.rs` | Fakten der Route, Ansicht, Schritte |
| `apps/base/src-tauri/src/pack.rs`, `main.rs`, `error.rs`; `apps/base/ui/src/api.ts`, `i18n/de.ts` | Befehle, Codes, Typen |
| `apps/base/ui/src/gear-form.ts` (neu, aus `gear-items.ts` gelöst), `pack-list.ts`, `pack-list-items.ts` (neu), `route.ts`, `shell.ts`, `main.ts`, `index.html`, `style.css` | Unterseite |
| `apps/base/ui/src/pack-selftest.ts` (neu), `commands.rs`, `selftest.rs`, `diagnostics.ts`, `README.md`, `PLAN.md` | Selbsttest, Doku |

---

### Task 1: Zusammenstellen in `core-pack`

**Files:**
- Create: `crates/core-pack/src/list.rs`
- Modify: `crates/core-pack/src/lib.rs`
- Test: `crates/core-pack/tests/list.rs`

**Interfaces:**
- Consumes: `Gear`, `Module`, `ModuleItem`, `Conditions`, `DurationCondition`, `PackSport`, `Category`, `WeightSum`, `weight_of`, `sort_key`.
- Produces (re-exportiert; Typen `Debug, Clone, PartialEq`, gespeicherte zusätzlich `Serialize, Deserialize`, Ansichten `Serialize`; Aufzählungen `Copy, Eq`, `snake_case`):

```rust
pub enum TourLength { Day, MultiDay, MultiDayTent }        // Default: Day

/// What the user set on a packing list; everything else is computed.
#[derive(Default)]
pub struct ListData {                                      // alle Felder #[serde(default)]
    pub format: u32,
    pub length: TourLength,
    pub sports_on: Vec<PackSport>,  pub sports_off: Vec<PackSport>,
    pub modules_on: Vec<Uuid>,      pub modules_off: Vec<Uuid>,
    pub removed: Vec<Uuid>,         // gear struck from this list
    pub added: Vec<ModuleItem>,     // gear taken along by hand
    pub checked: Vec<Uuid>,
}
pub const LIST_FORMAT: u32 = 1;

/// What a packing list takes from its route.
pub struct RouteFacts { pub sports: Vec<PackSport>, pub max_ele_m: Option<f64> }

pub struct SportState  { pub sport: PackSport, pub on: bool, pub from_route: bool }
pub struct ModuleState { pub id: Uuid, pub name: String, pub on: bool,
                         pub automatic: bool,        // was die Bedingungen ergeben
                         pub manual_only: bool }
pub struct ListItem { pub id: Uuid, pub name: String, pub weight_g: Option<u32>, pub worn: bool,
                      pub count: u32, pub checked: bool,
                      pub sources: Vec<String>,      // Modulnamen, sortiert wie sort_key
                      pub by_hand: bool }            // auch von Hand hinzugenommen
pub struct ListGroup { pub category: Category, pub items: Vec<ListItem> }
pub struct RemovedItem { pub id: Uuid, pub name: String }
pub struct PackList {
    pub length: TourLength,
    pub sports: Vec<SportState>,        // alle sechs, Reihenfolge PackSport::ALL
    pub modules: Vec<ModuleState>,      // alle übergebenen, Reihenfolge sort_key(name)
    pub groups: Vec<ListGroup>,         // Category::ALL, leere fehlen; darin sort_key(name)
    pub removed: Vec<RemovedItem>,      // gestrichen UND sonst in der Liste; sort_key
    pub weight: WeightSum,
    pub packed: u32, pub total: u32,    // Gegenstände, nicht Stücke
}

pub fn assemble(facts: &RouteFacts, data: &ListData, modules: &[Module], gear: &[Gear]) -> PackList;

/// Drops what says nothing: overrides equal to the automatic value, duplicates,
/// and nothing else. Unknown gear and module ids stay.
pub fn normalize(data: ListData, facts: &RouteFacts, modules: &[Module]) -> ListData;

/// Whether a module's conditions hold for these sports, this length and this height.
pub fn applies(conditions: &Conditions, sports: &[PackSport], length: TourLength, max_ele_m: Option<f64>) -> bool;
```

**Regeln von `assemble`** (Spec „Zusammenstellen“):
1. Sport an = in `sports_on`, sonst nicht in `sports_off` und in `facts.sports`. Steht einer in beiden Listen, gilt `sports_on`.
2. `applies`: `manual_only` → nie; `sports` nicht leer → einer davon an; `MultiDay` → Länge ≠ `Day`; `Tent` → Länge = `MultiDayTent`; `min_ele_m` → `max_ele_m` vorhanden und ≥. Keine Bedingung → immer.
3. Modul an = in `modules_on`, sonst nicht in `modules_off` und `applies`. Steht eines in beiden, gilt `modules_on`.
4. Gegenstände = Vereinigung der Items aller Module, die an sind, je Gegenstand die größte Anzahl – auch wenn ein einzelnes Modul ihn mehrfach nennt. Gegenstände, die nicht in `gear` sind, fallen weg.
5. `removed` weg; danach `added` dazu (größte Anzahl; `by_hand = true`; ein nur von Hand hinzugenommener Gegenstand hat leere `sources`). `added` gewinnt gegen `removed`.
6. `checked` gilt nur für Gegenstände der Liste. `packed`/`total` zählen Gegenstände.
7. `weight = weight_of(endgültige Items, gear)`.
8. `PackList.removed` nennt nur Gestrichene, die ohne das Streichen in der Liste stünden.

**Regeln von `normalize`:** `format = LIST_FORMAT`; aus `sports_on` fällt, was die Route ohnehin liefert, aus `sports_off`, was sie nicht liefert; aus `modules_on`/`modules_off` fällt, was für ein *bekanntes* Modul dem Automatischen (nach den dann geltenden Sportarten) gleicht; in `added` je Gegenstand ein Eintrag mit größter Anzahl, Anzahl 0 → 1; `removed`, `checked` ohne Doppelte; ein Gegenstand in `added` steht nicht in `removed`. Reihenfolgen bleiben, wie sie sind.

- [ ] **Step 1: Tests schreiben** (`tests/list.rs`; Helfer für Gegenstand/Modul wie in `tests/weight.rs`). Je Regel mindestens einer, benannt nach dem Verhalten:
  - `sports_come_from_the_route_and_can_be_overridden_both_ways`.
  - `each_condition_alone`: Sport, `MultiDay` (greift bei `MultiDay` und `MultiDayTent`, nicht bei `Day`), `Tent` (nur `MultiDayTent`), Höhe 2000 gegen `Some(1999.9)`, `Some(2000.0)`, `None`; `manual_only`; ohne Bedingung.
  - `conditions_combine_with_and`: MTB + `MultiDay` greift nur, wenn beides stimmt.
  - `a_module_can_be_forced_on_and_off`; `manual_only_module_is_off_until_ticked`; `height_module_without_elevation_can_be_ticked` (Review Focus 3).
  - `gear_in_two_modules_appears_once_with_the_largest_count`: Schlauch 1 in „Basis“, 2 in „MTB“ → ein Eintrag, `count == 2`, `sources == ["Basis", "MTB"]`.
  - `gear_twice_in_one_module_appears_once` (ungeprüfte Moduldaten: `[(a,1),(a,3)]` → einmal, 3).
  - `removed_gear_is_gone_and_listed_as_removed`; `removed_gear_no_module_brings_is_not_listed`.
  - `added_gear_joins_with_by_hand_and_no_sources`; `added_gear_already_in_a_module_keeps_sources_and_the_larger_count`; `added_wins_over_removed`.
  - `checked_counts_only_what_is_in_the_list`: Haken auf einem Gegenstand, dessen Modul aus ist → `packed` zählt ihn nicht; Modul wieder an → `checked == true`.
  - `deleted_gear_and_modules_are_skipped` (Review Focus 2): Kennungen in `removed`, `added`, `checked`, `modules_on`, die es nicht gibt → kein Eintrag, kein Fehler, `total` stimmt.
  - `groups_follow_category_order_then_name`; `empty_inputs_give_an_empty_list_with_six_sports`.
  - `weight_separates_worn_and_names_missing`: Helm 300 g am Körper, Jacke 310 g, 2 × Schlauch ohne Gewicht → `total_g == 610`, `pack_g == 310`, `missing == ["Schlauch"]`, `gear_count == 3`.
  - `normalize_drops_overrides_that_equal_the_route`: Route liefert MTB; `sports_on: [Mtb, SkiTour]` → `[SkiTour]`; `sports_off: [Hike]` → leer.
  - `normalize_drops_module_overrides_that_equal_the_conditions_but_keeps_unknown_modules`.
  - `normalize_merges_added_and_clears_removed_of_added_gear`.
  - `list_data_reads_from_empty_json`: `serde_json::from_str::<ListData>("{}")` == `ListData::default()`.
- [ ] **Step 2:** `cargo test -p core-pack --test list` → schlägt fehl.
- [ ] **Step 3:** implementieren.
- [ ] **Step 4:** `cargo test -p core-pack`, `cargo clippy -p core-pack --all-targets -- -D warnings` → grün.
- [ ] **Step 5: Commit** `Assemble a packing list from route, choices, modules and gear`.

---

### Task 2: Zeile der Packliste in `core-storage`

**Files:**
- Modify: `Cargo.toml` (Workspace: `uuid` Features um `"v5"`), `crates/core-storage/src/pack.rs`, `storage.rs` (`delete_route`), `lib.rs`
- Test: `crates/core-storage/tests/pack.rs`

**Interfaces:**
- Produces:

```rust
pub struct PackListRow { pub id: Uuid, pub route_id: Uuid, pub data_json: String,
                         pub updated_at_ms: i64, pub rev: i64 }
pub const PACK_LIST_NAMESPACE: Uuid;               // 6f0c1b9e-5d0a-4c7e-9a41-70a3c1e5b2d4
pub fn pack_list_id(route: Uuid) -> Uuid;          // new_v5(&PACK_LIST_NAMESPACE, route.as_bytes())

impl Storage {
    /// The live packing list of a route of this scope.
    pub fn pack_list(&self, route: Uuid) -> Result<Option<PackListRow>, StorageError>;
    /// Creates the list, or changes it, or brings a deleted one back; one local change.
    pub fn put_pack_list(&mut self, route: Uuid, data_json: &str, now_ms: i64) -> Result<(), StorageError>;
    /// Marks it deleted; `NotFound(pack_list_id(route))` if there is no live one.
    pub fn delete_pack_list(&mut self, route: Uuid, now_ms: i64) -> Result<(), StorageError>;
}
```

`put_pack_list` verlangt eine lebende Route des Scopes (sonst `NotFound(route)`), legt mit `pack_list_id(route)`, `rev = 1` und dem Besitzer der Route an; eine vorhandene Zeile (auch gelöscht) bekommt die Daten, `deleted_at = NULL` und `local_change`. Trifft es auf eine Zeile eines anderen Besitzers, `OtherOwner`. `delete_route` markiert in derselben Transaktion auch die lebende Packliste der Route als gelöscht (mit `local_change`).

- [ ] **Step 1: Tests schreiben** (Routen anlegen wie in `tests/storage.rs`):
  - `pack_list_id_is_stable_and_differs_from_the_route`: zweimal gleich, ≠ `route`, Version 5; fester Erwartungswert für eine feste Route (einmal ausrechnen und als Literal eintragen).
  - `a_route_has_no_list_until_one_is_put`; `put_then_read_round_trips` (`rev == 1`).
  - `second_put_raises_rev_and_keeps_the_id`.
  - `put_for_an_unknown_or_deleted_route_is_not_found`.
  - `delete_leaves_a_tombstone_and_put_revives_it_with_the_same_id` (`rev` steigt bei beidem).
  - `deleting_the_route_deletes_its_list`: danach `pack_list` → `None`, Zeile mit `deleted_at` (zweite Verbindung wie im Grabstein-Test von Meilenstein 1).
  - `lists_are_per_owner`: unter anderem Scope `None`, `put` → `NotFound(route)`.
  - `putting_a_list_does_not_touch_the_route`: `routes.rev` vorher = nachher.
- [ ] **Step 2–4:** fehlschlagen lassen, implementieren, `cargo test -p core-storage -p core-app` grün.
- [ ] **Step 5: Commit** `Store one packing list per route`.

---

### Task 3: Fakten der Route und Schritte in `core-app`

**Files:**
- Create: `crates/core-app/src/pack_list.rs`
- Modify: `crates/core-app/src/lib.rs`, `error.rs`, `pack.rs` (falls Lesefunktionen geteilt werden: `read_gear`, `read_modules` auf `pub(crate)`)
- Test: `crates/core-app/tests/pack_list.rs`

**Interfaces:**
- Consumes: Aufgabe 1 und 2; `Storage::route_plan`, `list_routes`.
- Produces:

```rust
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PackListView {
    pub route_id: Uuid, pub route_name: String,
    pub exists: bool,            // ob eine Zeile gespeichert ist
    pub has_modules: bool,       // ob das Konto Module hat
    pub list: PackList,
}
impl App {
    pub fn pack_list(&self, route: Uuid) -> Result<PackListView, AppError>;
    pub fn set_pack_length(&self, route: Uuid, length: TourLength) -> Result<PackListView, AppError>;
    pub fn set_pack_sport(&self, route: Uuid, sport: PackSport, on: bool) -> Result<PackListView, AppError>;
    pub fn set_pack_module(&self, route: Uuid, module: Uuid, on: bool) -> Result<PackListView, AppError>;
    pub fn set_pack_checked(&self, route: Uuid, gear: Uuid, checked: bool) -> Result<PackListView, AppError>;
    pub fn reset_pack_checks(&self, route: Uuid) -> Result<PackListView, AppError>;
    pub fn remove_pack_item(&self, route: Uuid, gear: Uuid) -> Result<PackListView, AppError>;
    pub fn restore_pack_item(&self, route: Uuid, gear: Uuid) -> Result<PackListView, AppError>;
    pub fn add_pack_item(&self, route: Uuid, gear: Uuid, count: u32) -> Result<PackListView, AppError>;
    pub fn delete_pack_list(&self, route: Uuid) -> Result<PackListView, AppError>;
}
```

- Neuer Fehler `AppError::PackListUnreadable` (Code `pack_list_unreadable`, Text „the packing list was written by a newer version or is damaged“).

**Fakten der Route:** Der Plan wird nachsichtig gelesen, nicht über `saved_route` (das lädt die Route in den Planer): aus `plan_json` nur `legs[].profile` und `total.max_ele_m`, alles mit Vorgaben. Profile → Sportarten: `road_bike`, `trekking`, `mtb`, `longboard`, `hike` gleichnamig; `car`, `manual` und Unbekanntes liefern keine. Hat der Plan keine Teilstücke, gelten die Namen aus der Spalte `profile` der Route, an `+` getrennt. Reihenfolge der Sportarten: `PackSport::ALL`. Eine Route, die es im Scope nicht (mehr) gibt oder deren Plan noch nicht da ist → `StorageError::NotFound(route)`.

**Jeder Schritt** läuft unter einem `inner()`-Schloss: Route-Fakten, Ausrüstung, Module und Zeile lesen; unlesbares `data_json` oder `format > LIST_FORMAT` → `PackListUnreadable` (auch beim reinen Lesen und beim Schreiben; nur `delete_pack_list` geht trotzdem); Angaben ändern; `normalize`; gleicht das Ergebnis dem Gespeicherten – oder gibt es keine Zeile und das Ergebnis gleicht `normalize(ListData::default())` – wird nichts geschrieben; sonst `put_pack_list` und `changed_locally()`. Rückgabe ist die neu berechnete Ansicht.

- `set_pack_sport`/`set_pack_module`: `on` gleich dem Automatischen entfernt die Handangabe, sonst setzt es sie (und nimmt sie aus der Gegenliste). Unbekanntes Modul → `NotFound(module)`.
- `set_pack_checked`: unbekannter Gegenstand → `NotFound(gear)`.
- `remove_pack_item`: nimmt den Gegenstand aus `added`; bringen ihn dann noch Module, kommt er in `removed`.
- `restore_pack_item`: nimmt ihn aus `removed`.
- `add_pack_item`: Anzahl über `core_pack::COUNT_MAX` oder 0 → `PackError::Count`; unbekannter Gegenstand → `NotFound(gear)`; nimmt ihn aus `removed`.
- `reset_pack_checks`: leert `checked`.
- `delete_pack_list`: markiert die Zeile gelöscht, wenn es eine gibt; Rückgabe die Ansicht ohne Zeile.

- [ ] **Step 1: Tests schreiben** (`tests/pack_list.rs`; gespeicherte Routen mit eigenem `plan_json` wie in `tests/routes.rs`/`tests/sync_routes.rs`; Ausrüstung und Module über die Fassade):
  - `list_of_a_route_takes_its_sports_and_height`: Plan mit Teilstücken `mtb`, `hike`, `manual`, `max_ele_m: 2140.0`; Modul „Hoch“ ab 2000 → MTB und Wandern an und `from_route`, „Hoch“ an und `automatic`.
  - `opening_writes_nothing`: `pack_list` → `exists == false`, keine Zeile.
  - `first_change_creates_the_list_with_the_derived_id`.
  - `a_step_that_changes_nothing_writes_nothing`: `set_pack_sport(mtb, true)` bei MTB-Route ohne Zeile → keine Zeile; mit Zeile → `rev` unverändert.
  - `ticking_back_to_automatic_drops_the_override`: Skitour an, dann aus → gespeicherte `sports_on` leer.
  - `checks_and_hand_changes_survive_module_edits`: abhaken, streichen; danach Modul umbenennen und einen Gegenstand ergänzen → Haken und Streichung stehen, neuer Gegenstand ohne Haken, `pack_lists.rev` unverändert.
  - `the_list_follows_a_changed_route_and_keeps_overrides` (Review Focus 1): Skitour von Hand an; Route mit neuem Plan (`hike` statt `mtb`) ersetzen → MTB aus, Wandern an, Skitour an; `rev` der Liste unverändert.
  - `a_step_does_not_touch_the_route`: `routes.rev` vorher = nachher.
  - `deleted_gear_and_modules_leave_the_list_readable` (Review Focus 2).
  - `old_plan_without_legs_uses_the_profile_column` (Review Focus 4): `plan_json` ohne `legs`, Spalte `mtb+hike`.
  - `unknown_route_is_not_found` und `deleting_the_route_makes_its_list_not_found` (Review Focus 5).
  - `unreadable_or_newer_list_refuses_reads_and_writes_and_stays_as_it_is` (Review Focus 6): Zeile mit `{` und eine mit `{"format":2}` direkt über den Speicher; `pack_list` und `set_pack_checked` → `PackListUnreadable`, `data_json` unverändert; `delete_pack_list` geht.
  - `remove_restore_and_add`: hinzugenommenen Gegenstand entfernen → nicht in `removed`; Modul-Gegenstand entfernen → in `removed`; `restore` → wieder da; `add` mit Anzahl 0 und 100 → `PackError::Count`.
  - `reset_clears_all_checks`; `delete_then_change_revives_the_same_id`.
  - `lists_are_per_account`: Konto B sieht die Route von A nicht → `NotFound`.
- [ ] **Step 2:** `cargo test -p core-app --test pack_list` → schlägt fehl.
- [ ] **Step 3:** implementieren.
- [ ] **Step 4:** `cargo test -p core-app`, `cargo check -p core-ffi`, `cargo build -p zerogrid-base` → grün (neue Fehlervariante in den vollständigen `match` von Base und FFI mit ihrem Code aus `AppError::code()`).
- [ ] **Step 5: Commit** `Add the packing list of a route to the app facade`.

---

### Task 4: Tauri-Befehle, API und Texte

**Files:**
- Modify: `apps/base/src-tauri/src/pack.rs`, `main.rs`, `error.rs`; `apps/base/ui/src/api.ts`, `i18n/de.ts`

**Interfaces:**
- Produces (Rust): `pack_list(route)` über `blocking`; über `blocking_job`: `pack_set_length(route, length)`, `pack_set_sport(route, sport, on)`, `pack_set_module(route, module, on)`, `pack_set_checked(route, gear, checked)`, `pack_reset_checks(route)`, `pack_remove_item(route, gear)`, `pack_restore_item(route, gear)`, `pack_add_item(route, gear, count)`, `pack_delete_list(route)`. Alle liefern `PackListView`.
- Produces (`api.ts`, im Abschnitt der Ausrüstung): `TourLength = "day" | "multi_day" | "multi_day_tent"`, `SportState`, `ModuleState`, `ListItem`, `ListGroup`, `RemovedItem`, `PackList`, `PackListView` feldgleich mit Rust (snake_case), und `packList: { get(route), setLength(route, length), setSport(route, sport, on), setModule(route, module, on), setChecked(route, gear, checked), resetChecks(route), removeItem(route, gear), restoreItem(route, gear), addItem(route, gear, count), deleteList(route) }`, jede `Promise<PackListView>`.
- Text `error.pack_list_unreadable`: „Diese Packliste wurde mit einer neueren Version angelegt oder ist beschädigt. Sie lässt sich hier nur entfernen.“

- [ ] **Step 1: Test schreiben** in `apps/base/src-tauri/src/error.rs`: `pack_list_unreadable_has_its_code`.
- [ ] **Step 2–4:** fehlschlagen lassen, implementieren, `cargo test -p zerogrid-base` und `pnpm typecheck` grün.
- [ ] **Step 5: Commit** `Expose the packing list of a route to Base's page`.

---

### Task 5: Unterseite „Packliste“ – anzeigen, umschalten, abhaken

**Files:**
- Create: `apps/base/ui/src/gear-form.ts` (die geteilten Formularhelfer `make`, `field`, `check`, `textInput`, `button`, `FormError` aus `gear-items.ts` hierher; `gear-items.ts` und `gear-modules.ts` importieren von dort), `apps/base/ui/src/pack-list.ts`
- Modify: `apps/base/ui/src/shell.ts` (`PARENTS`: `"plan-pack": "plan"`; Text des Zurück-Knopfs für „plan“: `plan.back`), `route.ts` (Aktion in der Leiste der gewählten Route), `main.ts`, `index.html` (`<div class="view" id="view-plan-pack" hidden>` mit `[data-back]`), `i18n/de.ts`, `style.css`, `gear-logic.ts` + `tests/gear-logic.test.mjs`

**Interfaces:**
- Consumes: `packList` (Aufgabe 4), `weight`, `missingShown`.
- Produces:

```ts
export class PackListPage {
  constructor(deps: { showError(e: unknown): void; confirm(text: string): Promise<boolean>;
                      leave(): void;                 // zurück zu „Planen“
                      openGear(): void });           // zum Bereich „Ausrüstung“
  autoConfirm: ((question: string) => boolean) | null;
  open(route: string): Promise<void>;                // liest und zeigt; main.ts schaltet die Unterseite
  setActive(active: boolean): void;                  // beim Wiederbetreten neu lesen
  reset(): void;                                     // Kontowechsel: leeren und leave()
}
// gear-logic.ts
/** Runs writes one after another and shows only the answer of the last one asked. */
export class Steps<T> { constructor(show: (value: T) => void, fail: (e: unknown) => void);
                        run(step: () => Promise<T>): Promise<void>; }
```

`RoutePanel` bekommt in `showBar` für die gewählte Route die Aktion `{ id: "pack", label: t("route.pack"), run }`, die `main.ts` auf `shell.show("plan-pack")` und `page.open(record.id)` legt.

**Aufbau der Unterseite** (Kennungen fest für den Selbsttest):
- Kopf: `#pack-route` (Name der Route).
- `#pack-sports`: sechs Kästchen `#pack-sport-<sport>`; Zustand `on`; eines, das die Route liefert, trägt `data-route`.
- `#pack-length`: drei Wahlknöpfe `#pack-length-day|multi_day|multi_day_tent` („Tagestour“, „Mehrtagestour“, „Mehrtagestour mit Zelt“).
- `#pack-modules`: je Modul ein Kästchen `[data-module="<id>"]` mit Namen; `manual_only` und automatisch greifende sind am Text nicht unterschieden, aber `data-automatic` ist gesetzt, wenn `automatic`.
- `#pack-items`: je Kategorie Überschrift und Liste; Zeile `[data-item="<id>"]` mit Kästchen (abgehakt), „2 × “ vor dem Namen bei Anzahl > 1, Gewicht (`weight(weight_g * count)` oder „–“), Quellen („Basis, MTB“; bei `by_hand` zusätzlich „von Hand“).
- `#pack-weight`: „Rucksack 7,4 kg · gesamt 9,1 kg“; sind beide gleich, nur „7,4 kg“. `#pack-missing`: „ohne: a, b, c und 5 weitere“ (`missingShown(…, 3)`), ein Klick zeigt alle Namen.
- `#pack-progress`: „3 von 28 gepackt“.
- Ohne Module (`has_modules == false`): statt der Liste `#pack-intro` mit `pack.intro` und Knopf `#pack-to-gear` (→ `deps.openGear()`).
- Leere Liste trotz Modulen: `#pack-empty` mit `pack.empty`.

**Verhalten:**
- Jeder Klick ruft genau eine Schreibfunktion; ihre Antwort wird gezeichnet. Schritte laufen über `Steps` nacheinander; gezeichnet wird nur die Antwort des zuletzt angestoßenen Schritts (Review Focus 7). Kästchen sind währenddessen nicht gesperrt.
- Fehler `not_found` beim Lesen oder Schreiben → `deps.leave()` ohne Dialog (Review Focus 5). `pack_list_unreadable` → `#pack-unreadable` mit dem Fehlertext; alles außer „Packliste entfernen“ (Aufgabe 6) ist ausgeblendet. Andere Fehler → `deps.showError`.
- Zeichnen ersetzt die Zeilen so, dass Rollposition und Tastaturfokus des angeklickten Kästchens bleiben (Kennung merken, nach dem Zeichnen wieder fokussieren).

**Texte:** `route.pack` „Packliste“, `title.plan-pack` „Packliste“, `plan.back` „Planen“, `pack.sports` „Sport“, `pack.length` „Dauer“, `pack.length.day|multi_day|multi_day_tent`, `pack.modules` „Module“, `pack.by_hand` „von Hand“, `pack.weight.pack` „Rucksack {value}“, `pack.weight.total` „gesamt {value}“, `pack.missing` „ohne: {names}“, `pack.missing.more` „ und {n} weitere“, `pack.progress` „{packed} von {total} gepackt“, `pack.intro` „Für eine Packliste brauchst du Ausrüstung und Module. Lege zuerst deine Gegenstände an und stelle daraus Module zusammen, zum Beispiel ‚MTB‘ oder ‚Zelt‘.“, `pack.intro.button` „Zur Ausrüstung“, `pack.empty` „Für diese Angaben greift kein Modul. Hake oben ein Modul an oder nimm unten Gegenstände dazu.“

- [ ] **Step 1: Tests schreiben** (`tests/gear-logic.test.mjs`) für `Steps`: zwei Schritte, der erste antwortet später als angestoßen → `show` sieht nur die Antwort des zweiten, und der zweite begann erst nach dem Ende des ersten; ein fehlschlagender Schritt ruft `fail` und hält die folgenden nicht auf.
- [ ] **Step 2:** fehlschlagen lassen; `Steps` implementieren; Tests grün.
- [ ] **Step 3:** `gear-form.ts` herauslösen (reine Verschiebung, `pnpm typecheck` und Selbsttest `OUTDOOR_SELFTEST_GEAR` grün).
- [ ] **Step 4:** Unterseite, Aktion in der Leiste, Einbindung in `main.ts` (auch `reset()` beim Kontowechsel neben `gear.reset()`).
- [ ] **Step 5:** `node --test apps/base/ui/tests/*.test.mjs`, `pnpm build`, `cargo build -p zerogrid-base` grün.
- [ ] **Step 6: Commit** `Show the packing list of a route in Base`.

---

### Task 6: Unterseite „Packliste“ – streichen, hinzunehmen, zurücksetzen, entfernen

**Files:**
- Create: `apps/base/ui/src/pack-list-items.ts` (Hinzunehmen und Gestrichene)
- Modify: `apps/base/ui/src/pack-list.ts`, `gear-items.ts` (das Formular „Gegenstand“ als wiederverwendbare Funktion exportieren, falls noch nicht), `i18n/de.ts`, `style.css`

**Interfaces:**
- Consumes: `packList.removeItem|restoreItem|addItem|resetChecks|deleteList`, `pack.overview()` und `pack.addGear()` aus Meilenstein 1.

**Aufbau:**
- An jeder Zeile ein Knopf `[data-remove="<id>"]` (Symbol, `aria-label` „Aus dieser Liste streichen“); kein Dialog, das Streichen ist unten rückholbar.
- `#pack-add` „Gegenstand hinzufügen“ öffnet `#pack-add-panel`: die Ausrüstung des Kontos nach Kategorie, ohne die Gegenstände, die schon in der Liste stehen; je Gegenstand ein Knopf `[data-add="<id>"]`; Anzahlfeld `#pack-add-count` (Vorgabe 1, gelesen mit `parseWhole`; leer oder ungültig → `error.pack_count` am Feld, kein Aufruf). Darunter `#pack-add-new` „Neuen Gegenstand anlegen“: zeigt das Formular „Gegenstand“ aus dem Bereich „Ausrüstung“; nach dem Speichern wird der neue Gegenstand mit der Anzahl hinzugenommen. `#pack-add-close` schließt.
- `#pack-removed-toggle` „Gestrichene zeigen (2)“ – nur sichtbar, wenn `list.removed` nicht leer ist; klappt `#pack-removed` auf: je Eintrag Name und `[data-restore="<id>"]` „Zurückholen“.
- `#pack-reset` „Haken zurücksetzen“ – gesperrt bei `packed == 0`; Rückfrage `pack.reset.ask` „Alle 12 Haken entfernen?“ über `deps.confirm`.
- `#pack-delete` „Packliste entfernen“ – nur sichtbar, wenn `exists`; Rückfrage `pack.delete.ask` „Die Packliste von ‚{name}‘ entfernen? Deine Angaben und Haken gehen verloren, die Route bleibt.“; danach zeigt die Seite die Liste ohne Angaben. Auch bei `pack_list_unreadable` sichtbar.

- [ ] **Step 1:** Streichen, Gestrichene, Zurückholen.
- [ ] **Step 2:** Hinzunehmen aus der Ausrüstung und neu anlegen.
- [ ] **Step 3:** Zurücksetzen und Entfernen mit Rückfragen über `autoConfirm`/`deps.confirm`.
- [ ] **Step 4:** `pnpm build`, `cargo build -p zerogrid-base`, `node --test apps/base/ui/tests/*.test.mjs` grün.
- [ ] **Step 5: Commit** `Strike, add and reset on the packing list in Base`.

---

### Task 7: Selbsttest, Doku, Abschluss von Meilenstein 2

**Files:**
- Create: `apps/base/ui/src/pack-selftest.ts`
- Modify: `apps/base/src-tauri/src/commands.rs` (`SELFTEST_PACK_ENV = "OUTDOOR_SELFTEST_PACK"`, `selftest_pack`), `selftest.rs`, `main.rs`, `apps/base/ui/src/diagnostics.ts`, `README.md`, `PLAN.md`

`OUTDOOR_SELFTEST_PACK=1` startet Base mit frischem Datenordner, nach dem Muster von `OUTDOOR_SELFTEST_GEAR`. Der Test braucht eine gespeicherte Route: Er plant sie über die Oberfläche, wie es der vorhandene Selbsttest der Routenplanung tut. Gibt es in der Testumgebung keine Region zum Rechnen, plant er eine Route mit dem Profil „Manuell“ (gerade Linien, braucht keine Region); dann liefert die Route keine Sportart und keine Höhe – die Sportarten hakt der Test von Hand an, und dass sie aus der Route kommen, belegen die Tests aus Aufgabe 3. Im Bericht steht, welcher der beiden Wege lief.

Schritte (`report.pack_*`, jeder mit festen Erwartungen; Ausrüstung und Module legt der Test über die Oberfläche des Bereichs „Ausrüstung“ oder über `pack.addGear`/`pack.addModule` an – letzteres ist hier erlaubt, weil Meilenstein 1 die Formulare schon prüft):

1. Route wählen, „Packliste“ in der Leiste klicken, ohne Module → `#pack-intro` sichtbar; `#pack-to-gear` führt in den Bereich „Ausrüstung“.
2. Ausrüstung: Regenjacke 310 g (Bekleidung), Helm 300 g am Körper (Schutz), Schlauch ohne Gewicht (Werkzeug), Daunenjacke 420 g (Bekleidung), Zelt 1500 g (Übernachtung). Module: „Basis“ ohne Bedingung (Regenjacke, Schlauch × 1), „MTB“ Sport MTB (Helm, Schlauch × 2), „Kälte“ nur von Hand (Daunenjacke), „Zelt“ mit Zelt (Zelt).
3. Packliste öffnen → nur „Basis“ an (bzw. auch „MTB“, wenn die Route MTB liefert); keine Zeile gespeichert (`exists` über `packList.get`).
4. MTB anhaken (falls nicht von der Route) → Zeilen Regenjacke, Helm, „2 × Schlauch“; Schlauch genau einmal; Quellen am Schlauch „Basis, MTB“; `#pack-weight` „Rucksack 310 g · gesamt 610 g“; `#pack-missing` „ohne: Schlauch“; `#pack-progress` „0 von 3 gepackt“.
5. „Mehrtagestour mit Zelt“ → Zelt erscheint, Modul „Zelt“ ist an mit `data-automatic`; zurück auf „Tagestour“ → weg.
6. „Kälte“ anhaken → Daunenjacke mit Quelle „Kälte“.
7. Regenjacke und Helm abhaken → „2 von 4 gepackt“; zehn schnelle Klicks hintereinander auf dasselbe Kästchen enden im erwarteten Zustand und der Zähler stimmt mit `packList.get` (Review Focus 7).
8. Schlauch streichen → Zeile weg, „Gestrichene zeigen (1)“; aufklappen, zurückholen → wieder da, weiter „2 ×“.
9. Hinzufügen: Zelt mit Anzahl 1 aus der Ausrüstung → Zeile mit „von Hand“; neu anlegen „Stirnlampe“ ohne Gewicht → Zeile da, `#pack-missing` nennt Schlauch und Stirnlampe.
10. Im Bereich „Ausrüstung“ das Modul „MTB“ um die Stirnlampe ergänzen, zurück zur Packliste → Haken von Regenjacke und Helm stehen noch, Stirnlampe hat Quelle „MTB“ und „von Hand“ (Spec: Moduländerung behält Haken).
11. „Haken zurücksetzen“ → Rückfrage nennt die Zahl, danach „0 von … gepackt“.
12. „Packliste entfernen“ → Rückfrage nennt den Routennamen; danach `exists == false`, Dauer „Tagestour“, „Kälte“ aus.
13. Route löschen, während die Packliste offen ist (über `api`), dann ein Kästchen klicken → die Unterseite schließt sich zu „Planen“, kein Fehlerdialog (Review Focus 5).

- [ ] **Step 1:** Selbsttest schreiben und einbinden; je ein Bildschirmfoto der Packliste (nach Schritt 9) und des Hinzufügen-Felds, wie es die anderen Selbsttests ablegen.
- [ ] **Step 2:** laufen lassen, bis alle Schritte grün sind; Fehler in den Aufgaben 5/6 beheben, nicht im Test umgehen.
- [ ] **Step 3:** README (Bedienung „Packliste“, Schalter des Selbsttests), `PLAN.md` (Meilenstein 2 fertig, 3–4 offen).
- [ ] **Step 4: Gesamtprüfung:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo check -p core-ffi`; `node --test apps/base/ui/tests/*.test.mjs`; `pnpm build`; Selbsttests `OUTDOOR_SELFTEST_PACK`, `OUTDOOR_SELFTEST_GEAR` und der der Routenplanung grün.
- [ ] **Step 5: Commit** `Self-test and document the packing list in Base`.
- [ ] **Step 6:** Anhalten und dem Nutzer zeigen (Aufgabe der Steuerung).
