# Energieverbrauch, Meilenstein 1 (Rechenkern, Körperdaten, Base) – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base zeigt an jeder Tour mit Rad, MTB, Wandern oder Skitour den Energieverbrauch in kcal und kJ, gerechnet aus zwei gespeicherten Bausteinen je Abschnitt, den Körperdaten des Kontos und einem Zusatzgewicht; die Körperdaten liegen auf dem Server nur verschlüsselt.

**Architecture:** `core-track` rechnet die Bausteine Punkt für Punkt und setzt sie mit Körperdaten zur Zahl zusammen (reine Funktionen). `core-storage` hält Körperdaten, Schlüssel und Zusatzgewicht; `core-app` ergänzt alte Touren, verschlüsselt die Körperdaten und gleicht sie als neue Art `profile` ab. Base bekommt Eingabe und Anzeige. Die fertige Zahl wird nie gespeichert.

**Tech Stack:** Rust (Workspace, rusqlite, serde, argon2 0.6, sha2, hmac 0.13, base64 0.23, neu `chacha20poly1305`), Tauri, TypeScript.

**Spec:** `docs/superpowers/specs/2026-12-20-energieverbrauch-design.md` – vor jeder Aufgabe den zugehörigen Abschnitt lesen. Formeln und Beiwerte stehen dort unter „Die Rechnung“ und werden hier nicht wiederholt.

## Global Constraints

- Zweig `feature/energieverbrauch`. Kein Push, kein Merge ohne den Nutzer.
- Commit-Nachrichten englisch, ein Satz im Imperativ, mit der Zeile `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- Vor jedem Commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` grün. Für Tests in einem eigenen Worktree ein eigenes `CARGO_TARGET_DIR`.
- Körperdaten, Schlüssel und Passwort erscheinen in keinem Protokoll und keiner `Debug`-Ausgabe (Muster: `redacted` in `crates/core-storage/src/accounts.rs`).
- Die fertige Energiezahl (J, kcal) wird nicht in die Datenbank geschrieben und nicht abgeglichen.
- Das Nachrechnen ändert an einer Tour nur: `v` auf 2 und die neuen Bausteine. Alle bisherigen Werte bleiben bitgleich.
- Regelversion 2, `SYNC_LEVEL` 7, Schema 17, Abgleichsart `profile` mit Format 1.
- Grenzen der Eingaben (Entscheidung des Plans): Geburtsjahr 1900 bis laufendes Jahr, Größe 80–250 cm, Gewicht 20–300 kg, Radgewicht 0–50 kg, Zusatzgewicht 0–100 kg.
- Texte der Oberfläche deutsch, in `apps/base/ui/src/i18n/de.ts`. Jede Energiezahl trägt „ca.“.
- Nicht Teil dieses Meilensteins: Trail, FFI-Exporte über das hinaus, was zum Übersetzen nötig ist, Statistik, Packliste, Android.

## Review Focus

1. **Tour ohne Zeitstempel (GPX-Import):** Wandern rechnet aus Weg und Steigung; Rad, MTB und Skitour haben dann keine Bausteine und zeigen keine Zahl statt 0. → Aufgabe 1.
2. **Altes Gerät nach Passwortwechsel:** Es darf den Eintrag des Servers nicht mit dem alten Schlüssel überschreiben, auch wenn es vor dem Holen etwas zu senden hat. → Aufgabe 6.
3. **Tour mit Geländewerten, nachgerechnet auf einem Gerät ohne die Karte:** `dem_ascent_m` und `dem_descent_m` bleiben stehen. → Aufgabe 3.
4. **Unsinnige Punkte (GPS-Sprung, Zeit rückwärts, Höhe NaN):** Bausteine bleiben endlich und nicht negativ, sonst gibt es keine. → Aufgabe 1.
5. **Zweites Konto in derselben Base:** Es sieht weder die Körperdaten noch die Energiezahlen des ersten; „ohne Konto“ hat eigene. → Aufgaben 4 und 7.

---

### Task 1: Bausteine aus den Punkten (`core-track`)

**Files:**
- Create: `crates/core-track/src/energy.rs`
- Modify: `crates/core-track/src/stats.rs` (Hilfsfunktionen `pub(crate)` machen, nichts an ihrem Verhalten ändern), `crates/core-track/src/sections.rs`, `crates/core-track/src/lib.rs`
- Modify: `docs/ALGORITHMEN.md` (neuer Abschnitt „Energieverbrauch“: Formeln, Beiwerte, Quellen, bekannte Grenzen)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
  pub struct EnergyBlocks { pub per_kg_j: f64, pub fixed_j: f64 }
  impl EnergyBlocks { pub fn is_sound(&self) -> bool }          // beide endlich, fixed_j >= 0 und per_kg_j·110 + fixed_j >= 0 (per_kg_j darf auf sanfter Rad-Abfahrt negativ sein; korrigiert nach dem Abschluss-Review, C1)
  pub fn has_model(activity: Activity) -> bool;                  // Bike, Mtb, Hike, SkiTour
  /// Ein Eintrag je Segment. None: Rast, kein Modell, oder (außer Hike) keine Zeiten.
  pub fn section_blocks(track: &Track, params_of: impl Fn(Activity) -> StatsParams) -> Vec<Option<EnergyBlocks>>;
  ```
- In `SectionValues` zwei neue Felder, beide `#[serde(default, skip_serializing_if = "Option::is_none")]`: `energy: Option<EnergyBlocks>` (GPS-Höhen) und `dem_energy: Option<EnergyBlocks>` (Geländehöhen). Neu: `SectionValues::blocks(&self) -> Option<EnergyBlocks>` = `dem_energy.or(energy)`. `is_sound` prüft beide mit.
- `SECTION_RULES_VERSION = 2`. `tour_values` füllt `energy`.
- `TourSections`:
  ```rust
  pub fn set_terrain(&mut self, dem: &[TrackStats], energy: &[Option<EnergyBlocks>]) -> bool; // setzt auch dem_energy
  pub fn needs_upgrade(&self, segments: usize) -> bool;   // v < VERSION && sections.len() == segments
  pub fn upgrade(&mut self, energy: &[Option<EnergyBlocks>]) -> bool; // setzt nur energy und v, false bei anderer Länge
  pub fn lacks_terrain_energy(&self) -> bool; // ein Abschnitt mit Modell hat dem_ascent_m, aber kein dem_energy
  pub fn add_terrain_energy(&mut self, energy: &[Option<EnergyBlocks>]) -> bool; // füllt nur fehlende dem_energy
  ```

Regeln, die Signatur und Tests nicht festlegen:
- Wegstücke, Tempo und „in Bewegung“ kommen aus denselben Funktionen wie `segments_stats` (`cumulative_distance`, `point_speeds`, die Entscheidung von `moving_time`). Keine zweite Bewegungs­erkennung.
- Steigung: aus dem mit `params.ele_smooth_m` geglätteten Profil, als Höhenunterschied über ein Fenster von mindestens 30 m Weg um das Wegstück.
- Wandern ohne Zeiten: alle Wegstücke zählen.
- Die Summen eines Abschnitts, die nicht `is_sound` sind, ergeben `None`.

- [ ] **Step 1: Tests schreiben** (in `energy.rs`, mit kleinen Helfern, die einen geraden Track aus Länge, Tempo, Steigung und Punktabstand bauen). Namen und Aussagen:
  - `flat_walk_matches_minetti`: 5 km eben, Wandern → `per_kg_j` in 5000 · 2,5 ± 3 %, `fixed_j == 0`.
  - `steep_walk_costs_at_least_2_5_times_flat`: 5 km mit 1000 m Aufstieg gegen 5 km eben.
  - `walk_without_times_still_counts`, `bike_without_times_has_none`.
  - `flat_ride_18_kmh`: 10 km, Rad, 5 m/s; mit 89 kg: `(per_kg_j*89.0 + fixed_j) / 4184.0` in 180..=250.
  - `long_descent_costs_nothing`: Rad, −8 % bei 30 km/h → beide 0.
  - `faster_ride_costs_more_per_km`: 30 km/h gegen 15 km/h, gleiche Strecke → `fixed_j` größer.
  - `mtb_rolls_harder_than_bike`: gleicher Track → `per_kg_j` größer.
  - `ski_tour_descent_counts_by_time`: 600 s Abfahrt mit −20 % → `per_kg_j` in 600 · 4,65 ± 5 %.
  - `rest_and_longboard_have_none`.
  - `section_without_elevation_counts_as_flat`.
  - `wild_points_stay_sound`: ein Sprung um 5 km, eine Zeit rückwärts, eine Höhe NaN → jedes Ergebnis `None` oder `is_sound()`.
  - in `sections.rs`: `upgrade_keeps_every_old_value` (v1-Werte mit `dem_ascent_m` → nach `upgrade` gleich bis auf `v` und `energy`), `add_terrain_energy_fills_only_gaps`, `values_of_rules_1_read_without_blocks` (JSON ohne die neuen Felder).
- [ ] **Step 2:** `cargo test -p core-track energy` – schlägt fehl (Modul fehlt).
- [ ] **Step 3:** `energy.rs` und die Änderungen in `sections.rs` umsetzen. Aufrufer von `set_terrain` in `core-app` vorerst mit `&vec![None; n]` versorgen (Aufgabe 3 ersetzt das).
- [ ] **Step 4:** `cargo test --workspace` grün. Bestehende Tests, die `v == 1` oder exakte `SectionValues` erwarten, an Version 2 anpassen, ohne ihre Aussage zu ändern.
- [ ] **Step 5:** `docs/ALGORITHMEN.md` ergänzen. Commit.

### Task 2: Von den Bausteinen zur Zahl, Körperdaten als Typ (`core-track`)

**Files:**
- Create: `crates/core-track/src/body.rs`
- Modify: `crates/core-track/src/energy.rs`, `crates/core-track/src/lib.rs`, `docs/ALGORITHMEN.md`

**Interfaces:**
- Produces (`body.rs`; `Debug` von Hand, ohne Werte):
  ```rust
  #[serde(rename_all = "snake_case")] pub enum Sex { Female, Male, Unspecified }
  pub struct WeightEntry { pub from_ms: i64, pub kg: f64, pub changed_ms: i64 }   // from_ms: Ortszeit-Mitternacht des Tages
  pub struct BodyProfile {
      pub sex: Sex, pub birth_year: Option<i32>, pub height_cm: Option<f64>,
      pub bike_kg: f64,                  // Vorgabe 14.0
      pub fields_changed_ms: i64,        // Zeit der letzten Änderung der vier Felder oben
      pub weights: Vec<WeightEntry>,     // nach from_ms sortiert, je from_ms einer
  }
  pub struct BodyFields { pub sex: Sex, pub birth_year: Option<i32>, pub height_cm: Option<f64>, pub bike_kg: f64, pub weight_kg: Option<f64> }
  pub enum BodyError { BirthYear, Height, Weight, Bike }
  impl BodyProfile {
      pub fn new() -> Self;
      pub fn is_complete(&self) -> bool;                       // birth_year, height_cm und ein Gewicht
      pub fn weight_at(&self, start_ms: Option<i64>) -> Option<f64>;
      /// Übernimmt die Felder; ein Gewicht, das vom heute gültigen abweicht, wird Eintrag für `today_start_ms`.
      pub fn apply(&mut self, fields: &BodyFields, today_start_ms: i64, now_ms: i64, this_year: i32) -> Result<(), BodyError>;
      pub fn merged(&self, other: &BodyProfile) -> BodyProfile;
      pub fn fields(&self) -> BodyFields;                      // weight_kg = heute gültiges
  }
  ```
- Produces (`energy.rs`):
  ```rust
  pub struct Energy { pub net_j: f64, pub gross_j: f64 }
  pub fn basal_w(profile: &BodyProfile, weight_kg: f64, year: i32) -> Option<f64>;   // Mifflin-St Jeor, in Watt, nicht unter 0 (Review M8)
  /// None ohne vollständige Körperdaten, ohne Bausteine oder ohne Modell. Rast: net 0, gross Grundumsatz. net wird bei 0 abgeschnitten (über 110 kg auf sanfter Abfahrt; Review C1).
  pub fn section_energy(section: &SectionValues, profile: &BodyProfile, extra_load_g: u32) -> Option<Energy>;
  pub struct TourEnergy { pub total: Option<Energy>, pub sections: Vec<Option<Energy>>, pub partial: bool }
  pub fn tour_energy(sections: &[SectionValues], profile: &BodyProfile, extra_load_g: u32) -> TourEnergy;
  pub fn kcal(j: f64) -> f64;                 // j / 4184
  pub fn round_kcal(kcal: f64) -> f64;        // auf 10, ab 1000 auf 50
  pub fn round_kj(kj: f64) -> f64;            // auf 10, ab 5000 auf 100
  ```
  - Bewegte Masse: Körper + Zusatzgewicht, bei Bike und Mtb zusätzlich `bike_kg`.
  - Das Jahr für das Alter kommt aus `start_ms` des Abschnitts (UTC genügt); ohne `start_ms` aus dem ersten Gewichtseintrag.
  - `total` ist `None`, wenn kein Abschnitt, der keine Rast ist, einen Wert hat. `partial`: ein solcher Abschnitt hat keinen, ein anderer schon.
  - `merged`: Gewichte als Vereinigung, je `from_ms` gewinnt das größere `changed_ms`; die vier Felder vom Stand mit dem größeren `fields_changed_ms`. Kommutativ und idempotent.

- [ ] **Step 1: Tests schreiben:**
  - `walk_5_km_70_kg_is_about_210_kcal`: `per_kg_j = 12500`, Wandern, 70 kg → `kcal(net_j)` in 180..=240.
  - `load_scales_with_mass`: 10 kg Zusatz → Faktor 80/70 ± 1e-9.
  - `bike_adds_bike_weight`, `hike_ignores_bike_weight`.
  - `basal_female_64_kg_168_cm_41_years`: 10·64 + 6,25·168 − 5·41 − 161 = 1324 kcal/Tag → `basal_w` = 1324·4184/86400 ± 0,01.
  - `gross_adds_basal_over_total_time`, `rest_has_no_net_but_gross`.
  - `incomplete_profile_gives_none`, `longboard_gives_none`.
  - `weight_before_first_entry_is_first`, `weight_follows_the_day`, `second_entry_on_a_day_replaces`, `same_weight_adds_no_entry`.
  - `apply_refuses_out_of_range` (je Grenze aus den Global Constraints).
  - `merge_is_commutative_and_idempotent`, `merge_keeps_both_weight_histories`.
  - `partial_tour_is_marked`, `tour_without_model_has_no_total`.
  - `rounding`: 414→410, 1 024→1 000, 1 030→1 050 (kcal); 4 996→5 000, 5 040→5 000, 5 060→5 100 (kJ).
  - `debug_shows_no_values`: `format!("{:?}", profile)` enthält weder „64“ noch „168“.
- [ ] **Step 2:** `cargo test -p core-track` – schlägt fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5:** `ALGORITHMEN.md` um „Vom Baustein zur Zahl“ ergänzen. Commit.

### Task 3: Alte Touren ergänzen (`core-storage`, `core-app`)

**Files:**
- Modify: `crates/core-storage/src/storage.rs` (`tours_to_check`), `crates/core-app/src/tour_values.rs`

**Interfaces:**
- Consumes: Aufgabe 1 (`section_blocks`, `needs_upgrade`, `upgrade`, `lacks_terrain_energy`, `add_terrain_energy`, `set_terrain`).
- Produces:
  - `Storage::tours_to_check(&self, stamp: i64, rules: u32)`: zusätzlich jede Tour, deren `sections_json` ein `v` kleiner als `rules` trägt (`json_extract`), auch wenn ihr Stempel passt.
  - `App::dem_stats` liefert zusätzlich die Bausteine des korrigierten Tracks: `Result<Option<(TrackStats, Vec<TrackStats>, Vec<Option<EnergyBlocks>>)>, AppError>`.
  - `ValuesRefresh` bekommt `pub upgraded: u32` (Touren, die nur ergänzt wurden).
- Ablauf in `current_values`: passende Werte der Version 1 → `upgrade` mit `section_blocks(track, StatsParams::for_activity)`, sonst wie heute. Danach: fehlen Geländewerte ganz → wie heute `dem_stats` + `set_terrain`; sind sie da, aber `lacks_terrain_energy()` → `dem_stats` + `add_terrain_energy` (Geländewerte nicht anfassen).

- [ ] **Step 1: Tests schreiben** (neben den vorhandenen Tests von `tour_values.rs`, mit deren Helfern):
  - `rules_1_tour_is_upgraded_not_recomputed`: gespeicherte v1-Werte mit absichtlich abweichender `distance_m` und gesetztem `dem_ascent_m`, Gerät ohne Karte → danach `v == 2`, `energy` gesetzt, `distance_m` und `dem_ascent_m` unverändert, `upgraded == 1`.
  - `checked_tour_of_rules_1_is_taken_again`: Stempel passt, `v == 1` → in `tours_to_check`.
  - `second_run_writes_nothing`.
  - `terrain_blocks_are_added_where_terrain_values_exist` (Gerät mit Karte, Werte mit `dem_ascent_m`, ohne `dem_energy`): `dem_energy` gesetzt, `dem_ascent_m` bitgleich.
  - `tour_of_newer_rules_stays` (v3) – bestehendes Verhalten, als Test für Version 2 nachziehen.
  - `tour_arriving_by_sync_without_terrain_blocks_gets_them`: prüfen, dass eine vom Abgleich geschriebene Tour ihren Stempel verliert; wenn nicht, dort beheben.
- [ ] **Step 2:** `cargo test -p core-app tour_values` – schlägt fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5:** Commit.

### Task 4: Schema 17 – Körperdaten, Schlüssel, Zusatzgewicht (`core-storage`)

**Files:**
- Modify: `crates/core-storage/src/migrations.rs`, `crates/core-storage/src/storage.rs`, `crates/core-storage/src/accounts.rs`, `crates/core-storage/src/sync.rs`, `crates/core-storage/src/lib.rs`
- Create: `crates/core-storage/src/body.rs`

**Interfaces:**
- Migration 17 (nur Ergänzungen):
  - `tracks.extra_load_g INTEGER` (NULL = keins).
  - `accounts.profile_key BLOB`, `accounts.profile_key_fresh INTEGER NOT NULL DEFAULT 0`.
  - Tabelle `body_profiles(id BLOB PRIMARY KEY, owner BLOB, json TEXT NOT NULL, updated_at INTEGER NOT NULL, rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0, server_mark TEXT, held_json TEXT)` mit eindeutigem Index auf `ifnull(owner, x'')`. `id` ist die Nutzer-ID des Besitzers, ohne Besitzer `Uuid::nil()`.
- Produces:
  ```rust
  // body.rs, alles im Scope des geöffneten Kontos
  pub struct BodyRow { pub profile: BodyProfile, pub updated_at_ms: i64, pub changed: bool /* rev > server_rev */, pub server_mark: Option<String>, pub held_json: Option<String> }
  impl Storage {
      pub fn body(&self) -> Result<Option<BodyRow>, StorageError>;
      pub fn save_body(&mut self, profile: &BodyProfile, now_ms: i64) -> Result<(), StorageError>;        // lokale Änderung
      pub fn put_server_body(&mut self, profile: &BodyProfile, updated_at_ms: i64, mark: &str, keep_changed: bool) -> Result<(), StorageError>;
      pub fn hold_server_body(&mut self, item_json: &str, mark: &str) -> Result<(), StorageError>;         // nicht lesbarer Eintrag
      pub fn mark_body_sent(&mut self, rev: i64, mark: &str) -> Result<(), StorageError>;
      pub fn set_extra_load(&mut self, track: Uuid, grams: Option<u32>, now_ms: i64) -> Result<(), StorageError>; // lokale Änderung der Tour
      pub fn profile_key(&self, user: Uuid) -> Result<Option<(Vec<u8>, bool)>, StorageError>;             // (Schlüssel, frisch)
      pub fn set_profile_key(&mut self, user: Uuid, key: &[u8], fresh: bool) -> Result<(), StorageError>;
      pub fn settle_profile_key(&mut self, user: Uuid) -> Result<(), StorageError>;                       // frisch = false
  }
  ```
- `TrackRecord.extra_load_g: Option<u32>` (`#[serde(default)]`).
- `SyncKind::Profile` in `sync.rs` (Tabelle `body_profiles`, Spalte `server_rev`), in `changed_entries` aufgenommen.
- `AccountRow`: `profile_key` nie in `Debug`.
- Beim Übernehmen vorhandener Daten in ein Konto (die Funktion, die `owner` von NULL auf das Konto setzt; siehe `OwnedCounts`): der Eintrag ohne Besitzer geht mit `id = user`, wenn das Konto noch keinen hat, sonst bleibt er.

- [ ] **Step 1: Tests schreiben:**
  - `migration_17_only_adds` (Muster der früheren `migration_N_only_adds`).
  - `body_is_per_account`: zwei Konten und „ohne Konto“ sehen je nur ihren Eintrag.
  - `save_body_counts_as_change`, `put_server_body_does_not`.
  - `extra_load_is_a_change_of_the_tour` (`rev` steigt), `extra_load_of_another_account_is_not_found`.
  - `adoption_moves_the_unowned_body_once`.
  - `account_row_debug_hides_the_key`.
- [ ] **Step 2:** `cargo test -p core-storage` – schlägt fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5:** Commit.

### Task 5: Schlüssel und Verschlüsselung (`core-sync`, `core-app`)

**Files:**
- Modify: `Cargo.toml` (Workspace: `chacha20poly1305`), `crates/core-app/Cargo.toml`, `crates/core-sync/src/items.rs`, `crates/core-sync/src/content.rs`
- Create: `crates/core-app/src/body/mod.rs`, `crates/core-app/src/body/crypt.rs`

**Interfaces:**
- `core-sync`: `pub const KIND_PROFILE: &str = "profile"; pub const PROFILE_FORMAT: u32 = 1;`
  ```rust
  pub struct ProfileData { pub v: u32, pub key: String, pub nonce: String, pub ct: String }  // v = 1; nonce und ct Base64 (Standard, mit Padding)
  ```
- `crypt.rs`:
  ```rust
  pub struct ProfileKey([u8; 32]);                       // Debug: "ProfileKey(..)"
  impl ProfileKey {
      pub fn derive(user: Uuid, password: &str) -> Result<ProfileKey, AppError>;
      pub fn from_bytes(bytes: &[u8]) -> Option<ProfileKey>;
      pub fn bytes(&self) -> &[u8; 32];
      pub fn mark(&self) -> String;                      // 16 Hex-Zeichen
  }
  pub enum OpenError { OtherKey, Damaged }
  pub fn seal(key: &ProfileKey, user: Uuid, profile: &BodyProfile) -> Result<ProfileData, AppError>;
  pub fn open(key: &ProfileKey, user: Uuid, data: &ProfileData) -> Result<BodyProfile, OpenError>;
  ```
  Festlegungen:
  - `derive`: Argon2id mit den Konstanten aus `accounts.rs` (19456 KiB, 2, 1), Ausgabe 32 Byte, über `normalize_password`; Salz = erste 16 Byte von SHA-256(`"zerogrid.profile.salt.v1"` ‖ 16 Byte der Nutzer-ID).
  - `mark`: erste 8 Byte von HMAC-SHA-256(Schlüssel, `"zerogrid.profile.mark.v1"`), hex.
  - `seal`: XChaCha20-Poly1305, 24 Byte Nonce aus `getrandom`, Klartext = JSON des `BodyProfile`, Zusatzdaten = `"profile"` ‖ Nutzer-ID ‖ `v` als u32 LE.
  - `open`: andere `key`-Kennung → `OtherKey`, ohne zu entschlüsseln; alles andere, was scheitert → `Damaged`.

- [ ] **Step 1: Tests schreiben:**
  - `same_password_same_key`, `other_user_other_key`, `other_password_other_key`.
  - `password_is_normalized_like_the_login` (zwei Schreibweisen, die `normalize_password` gleich macht).
  - `seal_then_open_round_trips`, `two_seals_differ` (Nonce).
  - `open_with_other_key_says_other_key`, `open_for_other_user_is_damaged`, `changed_ciphertext_is_damaged`.
  - `sealed_data_shows_nothing`: das JSON von `ProfileData` enthält weder das Gewicht noch das Geburtsjahr als Text.
  - `key_debug_is_redacted`.
- [ ] **Step 2:** `cargo test -p core-app body::crypt` – schlägt fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5:** Commit.

### Task 6: Körperdaten im Kern – Speichern, Schlüssel-Lebenslauf, Abgleich (`core-app`)

**Files:**
- Modify: `crates/core-app/src/body/mod.rs`, `crates/core-app/src/accounts.rs`, `crates/core-app/src/sync/mod.rs` (`SYNC_LEVEL = 7`), `crates/core-app/src/sync/store.rs`, `crates/core-app/src/sync/entry.rs`, `crates/core-app/src/lib.rs`
- Create: `crates/core-app/src/sync/profile.rs`
- Modify: `docs/SERVER.md` (Absatz „Körperdaten“: was der Server sieht, Grenzen von Weg 1, was bei „Passwort vergessen“ geschieht)

**Interfaces:**
- Consumes: Aufgaben 2, 4, 5.
- Produces:
  ```rust
  #[serde(rename_all = "snake_case")]
  pub enum BodySync { DeviceOnly, Ready, NeedsPassword, Unreadable }
  pub struct BodyState { pub fields: Option<BodyFields>, pub complete: bool, pub sync: BodySync }
  impl App {
      pub fn body_state(&self) -> Result<BodyState, AppError>;
      pub fn save_body(&self, fields: &BodyFields, today_start_ms: i64) -> Result<BodyState, AppError>;
      /// Prüft das Passwort am Server (ohne Verbindung: am lokalen Prüfwert), bildet den Schlüssel, öffnet einen gehaltenen Eintrag.
      pub fn give_body_password(&self, password: &str) -> Result<BodyState, AppError>;
  }
  ```
- Reine Entscheidungsfunktion in `sync/profile.rs`, auf der alles Weitere ruht:
  ```rust
  pub(super) enum Step { Send, Wait, AskPassword, Unreadable }
  /// local: gibt es lokale Körperdaten; own: Kennung des eigenen Schlüssels; fresh: siehe unten; server: Kennung
  /// des zuletzt in DIESER Runde geholten Eintrags (Some(None) = geholt, keiner da; None = noch nicht geholt).
  pub(super) fn step(local: bool, changed: bool, own: Option<&str>, fresh: bool, server: Option<Option<&str>>) -> Step;
  ```
  | own | server | fresh | local | Ergebnis |
  |---|---|---|---|---|
  | None | egal | – | egal | `AskPassword` |
  | Some | None (noch nicht geholt) | egal | egal | `Wait` |
  | Some(m) | Some(None) oder Some(Some(m)) | egal | changed | `Send`, sonst `Wait` |
  | Some(m) | Some(Some(anderes)) | false | egal | `AskPassword` |
  | Some(m) | Some(Some(anderes)) | true | true | `Send` (ersetzt den Eintrag) |
  | Some(m) | Some(Some(anderes)) | true | false | `Unreadable` |
- **„Frisch“** heißt: Der Schlüssel stammt aus einem Passwort, das der Server eben geprüft hat, und dieses Gerät hat seither noch keinen Stand des Servers gesehen, der zu ihm passt. Nur ein frischer Schlüssel darf einen fremd verschlüsselten Eintrag ersetzen. Er hört auf, frisch zu sein (`settle_profile_key`), sobald eine Runde am Server keinen Eintrag oder einen mit der eigenen Kennung gesehen hat oder der eigene Eintrag angenommen wurde. Ein Gerät, das lange mit dem alten Schlüssel abgeglichen hat, ist also nicht frisch und fragt nach dem Passwort, statt zu überschreiben.
- Schlüssel-Lebenslauf in `accounts.rs`:
  - `sign_in` mit `Password` oder `Invite`: Schlüssel bilden, frisch.
  - `sign_in` mit `DeviceCode`: kein Schlüssel.
  - `unlock`: fehlt der Schlüssel, bilden; frisch nur, wenn der Server das Passwort geprüft hat (nicht beim lokalen Prüfwert).
  - `change_account_password` nach Erfolg am Server: neuer Schlüssel, frisch, Körperdaten als geändert markieren.
  - `give_body_password`: wie `unlock`; danach einen gehaltenen Eintrag (`held_json`) öffnen und mit den lokalen Daten `merged`.
- Abgleich: `draft` für `SyncKind::Profile` nur bei `Step::Send`; `take`: Eintrag öffnen → `merged` mit lokal, `put_server_body` (bleibt „geändert“, wenn das Ergebnis vom Eintrag abweicht); `OtherKey` → `hold_server_body` (was dann geschieht, sagt die Tabelle); `Damaged` → Problem melden wie bei anderen unlesbaren Einträgen, lokale Daten bleiben.
- Ein gelöschter Eintrag vom Server (`deleted`) löscht lokale Körperdaten nicht.
- `BodySync` für die Anzeige: ohne Konto `DeviceOnly`; sonst aus `step` (`Send`/`Wait` → `Ready`).
- Prüfen, in welcher Reihenfolge eine Runde holt und sendet (`crates/core-sync/src/store.rs`). Sendet sie vor dem Holen, muss `server` für die Entscheidung trotzdem aus dieser Runde stammen: dann Körperdaten erst in der Runde nach einem Holen senden.

- [ ] **Step 1: Tests schreiben:**
  - `step_table`: jede Zeile der Tabelle oben.
  - Mit dem vorhandenen Testserver-Aufbau der Abgleichstests (`crates/core-app/src/sync/`), zwei Geräte eines Kontos:
    - `body_travels_to_the_second_device`.
    - `server_holds_no_readable_body`: `data` des Eintrags am Server enthält weder Gewicht noch Geburtsjahr als Text.
    - `device_added_by_code_asks_for_the_password`, danach `give_body_password` → `Ready`, Daten da.
    - `a_settled_key_is_no_longer_fresh` (nach der ersten Runde mit passendem Stand).
    - `changing_the_password_reencrypts`: Gerät A ändert, B bekommt `NeedsPassword`, behält und nutzt seine Daten, sendet nichts; nach `give_body_password` `Ready`.
    - `stale_device_with_a_change_does_not_overwrite`: B ändert das Gewicht, bevor es den neuen Eintrag geholt hat → der Eintrag am Server trägt weiter die Kennung von A; nach der Passwortabfrage stehen beide Gewichte im Verlauf.
    - `after_a_reset_a_fresh_device_says_unreadable`, `after_a_reset_the_old_device_keeps_its_history` (neues Gerät trägt neu ein, altes bekommt das Passwort → Verlauf ist die Vereinigung).
    - `wrong_password_is_refused_and_keeps_the_old_key`.
    - `without_an_account_body_is_device_only`.
    - `second_account_in_base_sees_no_body`.
    - `older_sync_level_fetches_anew` (Muster der früheren Stufen).
- [ ] **Step 2:** `cargo test -p core-app body` und `sync::profile` – schlagen fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5:** `docs/SERVER.md` ergänzen. Commit.

### Task 7: Zusatzgewicht und Energie an der Tour (`core-sync`, `core-app`)

**Files:**
- Modify: `crates/core-sync/src/content.rs` (`TrackData`), die Stellen in `crates/core-app/src/sync/` und `crates/core-storage/src/sync.rs`, die `TrackData` schreiben und lesen, `crates/core-app/src/app.rs` oder das Modul von `track_detail`
- Create: `crates/core-app/src/energy.rs`

**Interfaces:**
- Consumes: Aufgaben 2, 4, 6.
- `TrackData.extra_load_g: Option<u32>` mit `#[serde(default, skip_serializing_if = "Option::is_none")]`; `TRACK_FORMAT` bleibt.
- Produces:
  ```rust
  #[serde(rename_all = "snake_case")]
  pub enum EnergyStatus { Value, NoBody, NoModel, Waiting /* Bausteine fehlen noch */, NotCounted /* übernommene Tour, die nicht zählt */ }
  pub struct TourEnergyView {
      pub status: EnergyStatus,
      pub net_kcal: Option<f64>, pub net_kj: Option<f64>, pub gross_kcal: Option<f64>,   // gerundet (round_kcal / round_kj)
      pub sections: Vec<Option<f64>>,   // netto kcal je Abschnitt, gerundet; None für Rast und ohne Wert
      pub partial: bool,
      pub extra_load_g: Option<u32>,
      pub asks_load: bool,              // ein Abschnitt hat ein Modell
  }
  impl App {
      pub fn tour_energy(&self, track: Uuid) -> Result<TourEnergyView, AppError>;
      pub fn set_tour_extra_load(&self, track: Uuid, grams: Option<u32>) -> Result<TourEnergyView, AppError>;  // > 100_000 wird abgelehnt
  }
  ```
- `TrackDetail` bekommt `energy: TourEnergyView`.
- Eine Tour, die an jemanden gesendet oder als Paket/GPX exportiert wird, trägt kein Zusatzgewicht und keine Energie.

- [ ] **Step 1: Tests schreiben:**
  - `energy_of_a_hike` (Fixture-Tour, vollständige Körperdaten): `status == Value`, `net_kcal` ist ein Vielfaches von 10.
  - `no_body_says_so`, `longboard_tour_has_no_model`, `tour_without_blocks_waits`, `taken_tour_that_does_not_count_has_none`.
  - `extra_load_raises_the_number_without_points`: Punkte der Tour nicht auf dem Gerät (Helfer der vorhandenen `points_not_here`-Tests) → `set_tour_extra_load` wirkt trotzdem.
  - `extra_load_travels_by_sync`, `track_data_without_the_field_reads` (altes JSON).
  - `a_new_weight_leaves_old_tours`: Gewicht heute ändern → `net_kcal` einer Tour von gestern gleich.
  - `sent_and_exported_tours_carry_no_load` (Nachricht mit Tour, Tourpaket, GPX).
  - `other_account_sees_no_energy`.
- [ ] **Step 2:** `cargo test -p core-app energy` – schlägt fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün (auch `core-ffi` übersetzt; neue Felder dort nur so weit, wie zum Übersetzen nötig).
- [ ] **Step 5:** Commit.

### Task 8: Base – Befehle (`apps/base/src-tauri`)

**Files:**
- Create: `apps/base/src-tauri/src/body.rs`
- Modify: `apps/base/src-tauri/src/tours.rs`, `apps/base/src-tauri/src/main.rs` (Befehle anmelden), `apps/base/ui/src/api.ts`

**Interfaces:**
- Consumes: `App::body_state`, `save_body`, `give_body_password`, `set_tour_extra_load`, `TrackDetail.energy`.
- Produces (Tauri-Befehle, Fehler über das vorhandene `error.rs`):
  - `body_state() -> BodyState`
  - `body_save(fields: BodyFields, today_start_ms: i64) -> BodyState`
  - `body_give_password(password: String) -> BodyState`
  - `track_set_extra_load(id: Uuid, grams: Option<u32>) -> TrackDetail`
- `api.ts`: die Typen `BodyFields`, `BodyState`, `BodySync`, `TourEnergyView` und je eine Funktion `bodyState()`, `bodySave(fields, todayStartMs)`, `bodyGivePassword(password)`, `trackSetExtraLoad(id, grams)`.
- Nach `body_save` und `body_give_password` das vorhandene Ereignis senden, das offene Touren neu lesen lässt (siehe `events.rs`), damit die Zahl einer offenen Tour stimmt.

- [ ] **Step 1: Tests schreiben** (Muster der Tests in `tours.rs`): `set_extra_load_returns_the_detail_with_energy`, `set_extra_load_of_a_flight_refuses`, `body_save_refuses_a_height_of_30` (Fehlertext nennt das Feld, nicht den Wert).
- [ ] **Step 2:** `cargo test -p zerogrid-base` – schlägt fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5:** Commit.

### Task 9: Base – Oberfläche

**Files:**
- Create: `apps/base/ui/src/body-form.ts`, `apps/base/ui/src/body-logic.ts`, `apps/base/ui/src/body-selftest.ts`, `apps/base/ui/tests/body-logic.test.mjs`
- Modify: `apps/base/ui/src/account.ts`, `apps/base/ui/src/settings.ts`, `apps/base/ui/src/tours.ts`, `apps/base/ui/src/format.ts`, `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/style.css`, `apps/base/ui/src/main.ts` (Selbsttest anmelden), `apps/base/src-tauri/src/selftest.rs`
- Modify: `docs/BASE.md` (Körperdaten, Energie an der Tour, Zusatzgewicht), `docs/ENTWICKELN.md` (Zeile für den Selbsttest)

**Interfaces:**
- Consumes: `api.ts` aus Aufgabe 8.
- `body-logic.ts` (rechenbar, mit den vorhandenen Frontend-Tests geprüft):
  ```ts
  export function parseKg(text: string): number | null          // "64,5" und "64.5"; leer → null
  export function todayStartMs(now: Date): number               // Ortszeit-Mitternacht
  export function energyLine(e: TourEnergyView): { main: string; sub: string | null } | null
  export function loadGrams(text: string): number | null | "invalid"   // leer → null, sonst kg → g, 0–100 kg
  ```
  `energyLine`: `Value` → „ca. 410 kcal · 1 720 kJ“ und „zusätzlich zum Grundumsatz · gesamt ca. 540 kcal“; bei `partial` mit dem Zusatz „ohne Abschnitte ohne Angabe“; `NoBody` → „Körperdaten fehlen“; `Waiting` → „wird berechnet“; `NoModel` und `NotCounted` → `null` (Zeile fehlt).
- Körperdaten-Block (`body-form.ts`), Felder und Beschriftung wie in der Skizze der Spec:
  - mit Konto auf der Seite **Einstellungen → Konto**, ohne Konto als eigene Zeile „Körperdaten“ in den Einstellungen;
  - „Speichern“ ist keine zweite Hauptaktion der Seite, wenn es dort schon eine gibt (Regel `primary_per_view` des Shell-Selbsttests);
  - Zustandszeile nach `BodySync`: `ready` „Verschlüsselt auf dem Server · auf diesem Gerät lesbar“; `device_only` „Nur auf diesem Gerät“; `needs_password` „Passwort nötig, um mit dem Server abzugleichen“ mit Knopf „Passwort eingeben“ (Passwortfeld, Fehler bleibt im Formular); `unreadable` „Die Körperdaten auf dem Server sind mit einem früheren Passwort verschlüsselt. Öffne ein Gerät, das sie noch hat, oder trage sie hier neu ein.“
  - Ein Kontowechsel schließt das Formular und liest neu (wie die Ausrüstung).
- Tour-Ansicht (`tours.ts`): unter „Alle Werte“ die Zeile „Energie“ nach `energyLine`; bei `NoBody` ein Verweis, der die Körperdaten öffnet; bei `asks_load` die Zeile „Zusatzgewicht“ mit Feld in kg (Speichern bei Enter und beim Verlassen, wie die anderen Felder der Tour; ungültig bleibt mit Fehlertext stehen). Im Reiter „Abschnitte“ je Abschnitt der Wert aus `energy.sections`, wenn vorhanden.

- [ ] **Step 1: Tests für `body-logic.ts` schreiben** (`apps/base/ui/tests/body-logic.test.mjs`, Stil von `gear-logic.test.mjs`): `parseKg` („64,5“ → 64.5, „abc“ → null), `loadGrams` („“ → null, „3“ → 3000, „101“ → "invalid", „-1“ → "invalid"), `energyLine` für jeden Status, `todayStartMs` für 23:59 und 00:01 Ortszeit.
- [ ] **Step 2:** `node --test apps/base/ui/tests/*.test.mjs` – schlägt fehl.
- [ ] **Step 3:** `body-logic.ts`, `body-form.ts`, die Einbindung und die Zeilen der Tour umsetzen.
- [ ] **Step 4:** Selbsttest `OUTDOOR_SELFTEST_BODY=<tourpaket.zip>` schreiben (Muster `stats-selftest.ts`, echte Maus- und Tastaturereignisse, eigene Datenordner wie `OUTDOOR_SELFTEST_TOURS`). Er prüft, ohne Konto:
  - die Tour aus `fixtures/tours/zugspitze-mini.zip` zeigt „Körperdaten fehlen“; der Verweis öffnet die Körperdaten;
  - Größe „30“ bleibt mit Fehlertext im Formular;
  - nach Geburtsjahr 1985, Größe 168, Gewicht „64,5“ steht „Nur auf diesem Gerät“, und die Tour zeigt „ca. … kcal · … kJ“ mit einer durch 10 teilbaren kcal-Zahl;
  - Zusatzgewicht „10“ erhöht die Zahl, „“ stellt die alte wieder her, „101“ bleibt mit Fehlertext;
  - ein neues Gewicht „70“ ändert die Zahl der Tour nicht (die Tour ist älter als heute);
  - nach dem Neuladen der Seite stehen Körperdaten und Zusatzgewicht noch da.
- [ ] **Step 5:** `pnpm build`, dann `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_WHISPER=/nonexistent OUTDOOR_SELFTEST_BODY=fixtures/tours/zugspitze-mini.zip cargo run --release -p zerogrid-base` → JSON mit `"ok": true`. Danach `OUTDOOR_SELFTEST_SHELL=1`, `OUTDOOR_SELFTEST_TOURS=fixtures/tours/zugspitze-mini.zip` und `OUTDOOR_SELFTEST_CONNECTIONS=1` laufen lassen: weiter `ok`.
- [ ] **Step 6:** `docs/BASE.md` und `docs/ENTWICKELN.md` ergänzen. Commit.

### Task 10: Abschluss des Meilensteins

- [ ] **Step 1:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `node --test apps/base/ui/tests/*.test.mjs` und `pnpm build` in `apps/base/ui`: alles grün.
- [ ] **Step 2:** Den Abgleich-Selbsttest von Base (`OUTDOOR_SELFTEST_SYNC`, siehe `docs/ENTWICKELN.md`) gegen einen frisch gebauten Testserver laufen lassen: weiter `ok`.
- [ ] **Step 3:** Die Spec gegenlesen: jede Zeile von „Was auf keinen Fall passieren darf“ einem Test dieses Plans zuordnen; fehlt einer, ergänzen.
- [ ] **Step 4:** Anhalten und dem Nutzer zeigen (Base mit einer Kopie der echten Daten: Körperdaten eintragen, eine Radtour und eine Wanderung ansehen, Zusatzgewicht ändern). Vor dem Versuch mit echten Daten: Sicherung des Base-Datenordners (Schema 17). Kein Merge, kein Push ohne seine Freigabe.

## Entscheidungen des Plans, zum Gegenlesen

1. Gewichtseinträge tragen die Ortszeit-Mitternacht des Geräts, das sie anlegt (`from_ms`), keinen Tagestext.
2. Grenzen der Eingaben wie unter „Global Constraints“.
3. Zwei Spalten am Konto: Schlüssel und „frisch“ (aus einem eben vom Server geprüften Passwort, noch kein passender Stand gesehen). Nur ein frischer Schlüssel darf einen fremd verschlüsselten Eintrag ersetzen. Bekannte Lücke: Meldet sich ein Gerät mit dem alten Passwort an, kurz bevor ein anderes das Passwort ändert, und gleicht erst danach zum ersten Mal ab, ersetzt es den neuen Eintrag; die nächste Passwortabfrage auf dem anderen Gerät führt die Stände wieder zusammen.
4. Ein vom Server gelöschter Körperdaten-Eintrag löscht lokale Körperdaten nicht.
5. Touren ohne Zeitstempel: Wandern rechnet, Rad, MTB und Skitour zeigen keine Zahl.
6. Tour mit einem Abschnitt ohne Modell (etwa Longboard): die Zahl gilt für die übrigen und sagt das („ohne Abschnitte ohne Angabe“).
7. In Base wird das Zusatzgewicht an der offenen Tour eingegeben; eine Vorbelegung gibt es dort nicht (sie gehört zum Speichern-Dialog von Trail, Meilenstein 2).
8. Ohne Konto stehen die Körperdaten als eigene Zeile in den Einstellungen.
9. Exportierte und gesendete Touren tragen kein Zusatzgewicht.
