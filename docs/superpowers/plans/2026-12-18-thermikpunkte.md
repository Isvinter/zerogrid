# Thermikpunkte von kk7 für Sky (Thermikassistent, Schritt 2) – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Im Gleitflug zeigt die Assistenzzeile den nächsten erreichbaren Thermikpunkt von kk7 mit Pfeil und Entfernung; Tippen wechselt reihum zwischen „Bart“, „Thermik“ und Landepunkt; die Punkte kommen am Boden von selbst aufs Gerät und liegen auf der Karte.

**Architecture:** Gerechnet wird in Rust: ein neues reines Modul `hotspots` in `flight-core` (Gleitzahl in eine Richtung, Ankunftshöhe über Gelände, Auswahl mit Ruhe-Regeln). Die Engine rechnet die Auswahl auf einem eigenen Faden (wie den Landepunkt) und legt das Ergebnis als `thermal.next` in den `Status`. Abruf und Bestand der Punkte liegen in der App (`apps/sky/src-tauri/src/hotspot_store.rs`, gleicher HTTP-Weg wie die Thermikkacheln); die App gibt der Engine die Punkte je Layer, die Engine hält den Layer beim Start fest. Die Oberfläche zeichnet nur: Zeile, Wechsel und Texte in `ui/logic.js` (mit `node --test`), Karte in `map.js`.

**Tech Stack:** Rust (Workspace `flight-core`, `vario-engine`, `vario-app`/Tauri, `ureq`), JavaScript ohne Framework, MapLibre, `node --test`.

**Spec:** `docs/superpowers/specs/2026-12-18-thermikpunkte-design.md` (bindend; bei Widerspruch gilt die Spec). Schritt 1: `docs/superpowers/specs/2026-12-18-thermikassistent-design.md`.

## Global Constraints

- Arbeitskopie: `/home/stephan-zeibig/Coding/zerogrid-sky-thermikpunkte`, Zweig `feature/sky-thermikpunkte`. Nie in `/home/stephan-zeibig/Coding/zerogrid` arbeiten. Kein gemeinsames `CARGO_TARGET_DIR`: `target` ist hier ein Symlink auf einen eigenen Ordner; nicht ändern.
- Code, Kommentare, Commits auf Englisch; sichtbare Texte auf Deutsch, genau wie unten angegeben.
- Keine neuen Abhängigkeiten. `flight-core` bleibt ohne JSON, ohne Systemuhr, ohne Netz: Zeit kommt nur aus den Messwerten.
- **Nie eine echte Anfrage an kk7** in Tests oder im Selbsttest (nur mit `VARIO_SMOKE_KK7=1`, und das führt in diesem Vorhaben niemand aus). Tests benutzen einen falschen `Fetch`.
- Feste Werte aus der Spec, als benannte Konstanten mit Einheit und Begründung: Wahrscheinlichkeit ab **0,15**; Entfernung **300 m bis 15 km**; eigener Bart **500 m**; Reserve **100/150/200/300 m**, Vorgabe **150**; Gleitbahn überall **≥ 50 m** über Gelände, Schritt **50 m**; Gleitzahl höchstens **9**; Schulschirm **10 m/s** (36 km/h) durch die Luft, **1,2 m/s** Sinken; ohne Wind nur **± 30°** um den Kurs; gemerkte Gleitleistung gilt **30 min**; Wechsel erst bei **20 %** näher und frühestens nach **10 s**; herausgefallener Punkt bleibt **30 s** draußen; abgehakt bei **150 m** Vorbeiflug oder Kreisen näher als **300 m**, für **10 min**; Rechnung höchstens **1 × je Sekunde**.
- Anfragen: nur mit „Thermikpunkte“ an, am Boden (Phase bereit oder gelandet **und** seit **10 s** unter **2 m/s**), höchstens eine alle **2 s**; Standort-Rechteck **± 30 km**, `limit=250`; frisch = jünger als **30 Tage**; neuer Standort-Abruf erst ab **10 km** Abstand vom Mittelpunkt des letzten; Karten-Abruf nur ab Zoom **9**; Pausen **30 s** (kein Netz) und **10 min** (HTTP-Fehler). Die Schnittstelle der Punkte bekommt **kein** `?src=` (sie lehnt es mit 400 ab), nur den User-Agent des bestehenden `UreqFetch`.
- Lieber kein Punkt als ein falscher: fehlt Gelände, Höhe, 3D-Fix oder die Gleitrechnung, gibt es keinen Punkt.
- `#assist` bleibt 56 px hoch. Reihenfolge der Zeile: Berechtigung, Unterbrechung, Hinweis, Zentrierhilfe, **Bart, Thermik, Landepunkt**.
- Thermikassistent aus → keine Thermikpunkte (kein `thermal` im `Status`).
- Vor jedem Commit müssen sauber durchlaufen (Exit-Status nicht durch Pipes verdecken):
  ```
  cargo fmt --all -- --check
  cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings
  cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors
  cargo test -p vario-app
  node --test apps/sky/ui/tests/*.test.js
  ```
- Desktop-Selbsttest (ab Aufgabe 8): `cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=300 target/debug/vario-app`. Nie Prozesse nach Namen beenden (`pkill`, `killall`), nur eigene nach Prozessnummer.
- Kommentare im Stil des Bestehenden: Rust-Begriffe kurz erklären (der Nutzer lernt Rust), Konstanten mit Einheit und Begründung.
- Commit-Nachrichten enden mit einer Zeile `Co-Authored-By:`, die das Modell nennt, das den Commit geschrieben hat.
- Nicht pushen, kein PR: Das entscheidet der Nutzer nach dem Meilenstein.

## Review Focus

1. **Gegenwind stärker als die Fahrt** in Richtung eines Punkts: nicht erreichbar, keine Division durch null, kein NaN. → Test in Aufgabe 1.
2. **Gelände fehlt** am Standort, am Punkt oder an einer Stelle dazwischen (Regionsgrenze): nicht erreichbar. → Tests in Aufgabe 1.
3. **Zwei etwa gleich nahe Punkte** links und rechts des Kurses: die Anzeige wechselt nicht hin und her. → Test in Aufgabe 2.
4. **Antwort von kk7 ist kein GeoJSON, leer, oder hat Punkte ohne/mit unsinniger Wahrscheinlichkeit oder Koordinate:** der Bestand bleibt, wie er war; unsinnige Punkte werden übergangen; kein Absturz. → Tests in Aufgabe 5.
5. **„Thermikpunkte“ wird ausgeschaltet, während eine Anfrage läuft oder ein Punkt gezeigt wird:** Zeile und Markierungen verschwinden sofort, es folgt keine weitere Anfrage; der Bestand bleibt. → Tests in Aufgabe 4 und 5.

Dazu: zweiter Flug in derselben Sitzung (abgehakte Punkte, Kreisorte und festgehaltener Layer des ersten Flugs sind weg, Test in Aufgabe 4); `status.thermal.next` ist `null` oder hat keine endliche Entfernung → kein `NaN` in der Zeile (Test in Aufgabe 6).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/flight-core/src/glide.rs` (ändern) | Sinken im `Glide` |
| `crates/flight-core/src/hotspots.rs` (neu), `lib.rs` (ändern) | Gleitzahl in eine Richtung, Ankunftshöhe, Auswahl |
| `crates/flight-core/src/settings.rs`, `apps/sky/src-tauri/src/settings.rs` (ändern) | zwei Einstellungen |
| `crates/vario-engine/src/hotspot_worker.rs` (neu), `lib.rs`, `processor.rs` (ändern) | Auswahl auf eigenem Faden, `thermal.next`, `groundStill`, Layer festhalten |
| `apps/sky/src-tauri/src/hotspot_store.rs` (neu), `thermal_cache.rs`, `lib.rs` (ändern) | Abruf, Bestand, Befehle |
| `apps/sky/ui/logic.js`, `ui/tests/logic.test.js` (ändern) | Zeile „Thermik“, Wechsel reihum |
| `apps/sky/ui/index.html`, `style.css`, `app.js` (ändern) | Tippen, „⇄“, Einstellungen, Auslöser |
| `apps/sky/ui/map.js` (ändern) | Markierungen |
| `apps/sky/src-tauri/src/sim.rs`, `smoke.rs` (ändern) | Testpunkte, Selbsttest |
| `docs/ALGORITHMEN.md`, `docs/DATENQUELLEN.md`, `apps/sky/CLAUDE.md` (ändern), `docs/superpowers/plans/2026-12-18-uebergabe-thermikpunkte-mac.md` (neu) | Doku, Übergabe |

---

### Task 1: Gleitzahl in eine Richtung und Ankunftshöhe

**Files:**
- Modify: `crates/flight-core/src/glide.rs`, `crates/flight-core/src/lib.rs`
- Create: `crates/flight-core/src/hotspots.rs`

**Interfaces:**
- Consumes: `terrain::Terrain`, `geo::{distance_m, bearing_deg, destination}`, `thermal::Drift { east_mps, north_mps }` (wohin die Luft zieht).
- Produces:
  ```rust
  // glide.rs: new field of `Glide`
  /// Height lost per second over the window in m/s (positive = sinking), measured from
  /// the altitudes, not derived from the capped ratio.
  pub sink_mps: f64,

  // hotspots.rs
  pub const MAX_REACH_RATIO: f64 = 9.0;
  pub const PATH_CLEARANCE_M: f64 = 50.0;
  pub const PATH_STEP_M: f64 = 50.0;
  pub const DEFAULT_AIRSPEED_MPS: f64 = 10.0;
  pub const DEFAULT_SINK_MPS: f64 = 1.2;
  pub const NO_WIND_CONE_DEG: f64 = 30.0;

  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Hotspot { pub latitude_deg: f64, pub longitude_deg: f64, pub probability: f64 }

  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Performance { pub airspeed_mps: f64, pub sink_mps: f64 }

  /// How far the glider gets per metre of height, depending on the direction.
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub enum GlideModel {
      /// Wind known: speed through the air, sink, and where the air moves.
      Wind { performance: Performance, drift: Drift },
      /// No wind estimate: only the glide just measured, valid near its course.
      Measured { ratio: f64, course_deg: f64 },
  }

  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Position { pub latitude_deg: f64, pub longitude_deg: f64, pub altitude_m: f64 }

  /// Glide ratio over ground towards `bearing_deg`, capped at MAX_REACH_RATIO.
  /// None: no progress against the wind, outside the cone, or values that are not finite.
  pub fn ratio_towards(model: &GlideModel, bearing_deg: f64) -> Option<f64>;

  /// Height above the ground at `to` when gliding there from `from`. None if the glide
  /// path comes closer than PATH_CLEARANCE_M to the ground before the point, the ground
  /// is unknown anywhere on the way, or there is no ratio towards the point.
  pub fn arrival_height_m(from: &Position, to: &Hotspot, model: &GlideModel, terrain: &dyn Terrain) -> Option<f64>;
  ```

- [ ] **Step 1: `sink_mps` in `Glide`.** Test in `glide.rs`: Proben über 20 s, die 30 m verlieren → `sink_mps` 1,5 ± 0,01; ein Fenster mit Gleitzahl über der Kappe 40 hat trotzdem das gemessene Sinken (z. B. 0,2 m/s). Alle Stellen, die `Glide { .. }` bauen, anpassen.
- [ ] **Step 2: Failing tests für `ratio_towards`** (Luft 10 m/s, Sinken 1,25 m/s):
  - Windstille (`drift` 0/0), jede Richtung → 8,0.
  - Luft zieht mit 4 m/s nach Osten, Richtung 270° (gegen den Wind) → 4,8; Richtung 90° → 9,0 (gekappt, wäre 11,2).
  - Luft zieht mit 6 m/s nach Osten, Richtung 0° → 6,4 (über Grund √(100 − 36) = 8 m/s).
  - Luft zieht mit 10 m/s und mit 12 m/s nach Osten, Richtung 270° → `None`.
  - Sinken 0, negativ oder NaN; Luft NaN → `None`.
  - `Measured { ratio: 7.0, course_deg: 350.0 }`: Richtung 15° → 7,0; Richtung 25° → `None` (35° daneben); `ratio: 14.0` → 9,0; `ratio` 0 oder NaN → `None`.
- [ ] **Step 3: `ratio_towards` umsetzen.** Über Grund in Richtung u: `g = w·u + √(a² − (w×u)²)`; kein reeller Wert oder `g ≤ 0` → `None`.
- [ ] **Step 4: Failing tests für `arrival_height_m`** mit einem Test-Gelände (Closure-Struct, das `Terrain` umsetzt), Windstille, Gleitzahl 8, Start in 2000 m, Punkt 4000 m nördlich:
  - flaches Gelände 1000 m → 500 m ± 1.
  - Punkt auf einem Hügel von 1400 m, sonst 1000 m → 100 m ± 1.
  - Rücken von 1790 m bei 1500 m Entfernung (Gleitbahn dort 1812,5 m, Abstand 22,5 m) → `None`; Rücken von 1750 m (Abstand 62,5 m) → 500 m.
  - Gelände an einer Stelle des Wegs unbekannt → `None`; am Punkt unbekannt → `None`; am Start unbekannt → `None`.
  - Punkt am Start (Entfernung 0) → Höhe über Grund am Start.
  - Der Abstand von 50 m gilt **vor** dem Punkt; am Punkt selbst darf die Ankunftshöhe kleiner sein (die Reserve prüft der Aufrufer): Punkt-Gelände 1480 m → 20 m ± 1.
- [ ] **Step 5: `arrival_height_m` umsetzen** (Schritte von `PATH_STEP_M` entlang der Richtung zum Punkt; der letzte Schritt ist der Punkt selbst).
- [ ] **Step 6: Prüfbefehle, Commit** („Add glide ratio towards a bearing and the arrival height at a thermal point“).

---

### Task 2: Auswahl des gezeigten Punkts

**Files:**
- Modify: `crates/flight-core/src/hotspots.rs`

**Interfaces:**
- Consumes: Aufgabe 1.
- Produces:
  ```rust
  pub const MIN_PROBABILITY: f64 = 0.15;
  pub const MIN_DISTANCE_M: f64 = 300.0;
  pub const MAX_DISTANCE_M: f64 = 15_000.0;
  pub const OWN_THERMAL_RADIUS_M: f64 = 500.0;
  pub const PASSED_RADIUS_M: f64 = 150.0;
  pub const CIRCLED_RADIUS_M: f64 = 300.0;
  pub const TICKED_OFF_S: f64 = 600.0;
  pub const SWITCH_CLOSER_FACTOR: f64 = 0.8;
  pub const SWITCH_MIN_S: f64 = 10.0;
  pub const DROPPED_OUT_S: f64 = 30.0;

  pub struct ChooserInput<'a> {
      pub now_s: f64,
      pub position: Position,
      /// None: no glide model right now (then nothing is shown).
      pub model: Option<GlideModel>,
      pub reserve_m: f64,
      pub hotspots: &'a [Hotspot],
  }

  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Chosen { pub hotspot: Hotspot, pub distance_m: f64, pub arrival_height_m: f64 }

  #[derive(Debug, Clone, Default)]
  pub struct HotspotChooser { /* private */ }
  impl HotspotChooser {
      pub fn new() -> Self;
      /// A thermal of this flight was noted here (ground position of the circle). Kept for the flight.
      pub fn note_own_thermal(&mut self, latitude_deg: f64, longitude_deg: f64);
      /// The glider is circling here now (any circling, also in weak lift).
      pub fn note_circling(&mut self, now_s: f64, latitude_deg: f64, longitude_deg: f64);
      pub fn choose(&mut self, input: &ChooserInput, terrain: &dyn Terrain) -> Option<Chosen>;
      /// Forgets everything (takeoff, landing, switched off).
      pub fn reset(&mut self);
  }
  ```
  Punkte gelten als derselbe, wenn Breite und Länge gleich sind.

- [ ] **Step 1: Failing tests** (flaches Gelände 1000 m, Windstille, Gleitzahl 8, Reserve 150, Start 2000 m, wenn nicht anders gesagt):
  - `the_nearest_reachable_point_is_chosen`: Punkte in 2 km, 4 km, 7 km → der in 2 km; `distance_m` und `arrival_height_m` (750 m) stimmen ± 1.
  - `weak_far_near_and_unreachable_points_are_no_candidates`: Wahrscheinlichkeit 0,14; Entfernung 250 m; 15,5 km; Ankunft 149 m → jeweils `None`; mit 0,15 / 300 m / 15 km / 150 m → gewählt.
  - `without_a_model_nothing_is_chosen`.
  - `a_point_at_an_own_thermal_is_no_candidate`: `note_own_thermal` 400 m neben dem Punkt → `None`; 600 m daneben → gewählt.
  - `the_shown_point_stays_until_another_is_20_percent_closer`: gezeigt A in 2000 m; B in 1700 m → bleibt A; B in 1590 m, aber erst 5 s nach dem letzten Wechsel → bleibt A; nach 10 s → B.
  - `two_points_at_about_the_same_distance_do_not_alternate`: A und B links und rechts, Entfernungen schwanken je Aufruf um ± 3 % gegeneinander, 60 Aufrufe im Sekundentakt → höchstens ein Wechsel.
  - `a_point_below_the_reserve_goes_at_once_and_stays_out_for_30_s`: Höhe sinkt, bis die Ankunft 149 m ist → `None` (oder der nächste Kandidat); 20 s später wieder 200 m → noch nicht dieser Punkt; nach 30 s → wieder.
  - `passing_a_point_within_150_m_ticks_it_off_for_10_minutes`; `circling_within_300_m_ticks_it_off` (`note_circling` 250 m neben dem Punkt; 350 m daneben nicht); nach 600 s wieder Kandidat.
  - `reset_forgets_ticked_off_points_and_own_thermals`.
  - `non_finite_points_are_skipped` (NaN in Koordinate oder Wahrscheinlichkeit; kein Absturz).
- [ ] **Step 2: Umsetzen.** Kandidaten nach Entfernung ordnen und von nah nach fern prüfen; die Geländeprüfung (teuer) nur, bis der erste erreichbare gefunden ist, dazu der bisher gezeigte.
- [ ] **Step 3: Prüfbefehle, Commit** („Choose the nearest reachable thermal point, calmly“).

---

### Task 3: Einstellungen

**Files:**
- Modify: `crates/flight-core/src/settings.rs`, `apps/sky/src-tauri/src/settings.rs`

**Interfaces:**
- Produces: in `VarioSettings` `hotspots_enabled: bool` (Vorgabe `false`), `hotspot_reserve_m: f64` (Vorgabe 150.0), `pub const HOTSPOT_RESERVES_M: [f64; 4] = [100.0, 150.0, 200.0, 300.0]`; ein Fehler für einen Wert außerhalb der Liste, nach dem Muster von `circle_view_hold_s`/`CIRCLE_VIEW_HOLDS_S`. In `SettingsDto` (camelCase): `hotspotsEnabled`, `hotspotReserveM`, **mit** `#[serde(default)]`-Werten, damit eine ältere gespeicherte Datei ohne die Felder weiter lädt.

- [ ] **Step 1: Failing tests** nach dem Muster der Tests von `circle_view_hold_s`: Vorgaben; 100/150/200/300 gültig; 120 und NaN abgelehnt; Hin und Zurück über `SettingsDto`; eine gespeicherte Datei ohne die neuen Felder lädt mit den Vorgaben.
- [ ] **Step 2: Umsetzen, Prüfbefehle, Commit** („Add the settings of the thermal points“).

---

### Task 4: Engine – Auswahl auf eigenem Faden, `thermal.next`, `groundStill`

**Files:**
- Create: `crates/vario-engine/src/hotspot_worker.rs`
- Modify: `crates/vario-engine/src/lib.rs`, `crates/vario-engine/src/processor.rs`

**Interfaces:**
- Consumes: Aufgaben 1–3; `landing_worker.rs` als Vorbild (Faden, `submit`, `result`, `clear`, `set_terrain`); `Processor::take_landing_query` als Vorbild für die Abfrage.
- Produces:
  ```rust
  // vario-engine lib.rs
  /// The thermal points of one layer.
  #[derive(Debug, Clone)]
  pub struct HotspotLayer { pub key: String, pub points: Arc<Vec<Hotspot>> }
  impl Engine {
      /// The layers to use, best first (the chosen layer, then its fallbacks).
      pub fn set_hotspot_layers(&self, layers: Vec<HotspotLayer>);
  }

  // processor.rs, serde camelCase
  pub struct NextInfo { pub latitude_deg: f64, pub longitude_deg: f64, pub distance_m: f64 }
  // ThermalInfo gets:
  pub next: Option<NextInfo>,
  /// Key of the layer the points of this flight come from; None on the ground.
  pub hotspot_layer: Option<String>,
  // Status gets:
  /// Phase ready or landed, and slower than 2 m/s over ground for the last 10 s.
  pub ground_still: bool,
  ```

Verhalten:
- **Abfrage:** höchstens einmal je Sekunde, nur in der Luft, nicht beim Kreisen (`thermal.is_circling()`), mit frischem 3D-Fix (wie `shown_glide`), Assistent und `hotspots_enabled` an. Sonst wird das Ergebnis gelöscht (`next: None`).
- **Gleitmodell:** Gibt es eine Windschätzung → `GlideModel::Wind` mit der gemerkten Gleitleistung, sonst den Vorgaben des Schulschirms. Die Gleitleistung wird gemerkt, wenn `shown_glide()` **und** eine Windschätzung da sind: `sink_mps` des Gleitens; Luftgeschwindigkeit = Betrag (Geschwindigkeit über Grund entlang des Gleitkurses − Drift). Sie gilt 1800 s und wird nur mit Sinken ≥ 0,5 m/s und Luftgeschwindigkeit 5–20 m/s gemerkt. Ohne Windschätzung → `GlideModel::Measured` aus `shown_glide()`, ohne dieses kein Modell.
- **Layer festhalten:** Beim erkannten Start wählt die Engine den ersten Layer der Liste, der einen Punkt im Umkreis von 15 km um den Startort hat, und behält ihn bis zur Landung; `set_hotspot_layers` während des Flugs wird erst nach der Landung wirksam. Hat beim Start kein Layer Punkte, gibt es in diesem Flug keine.
- **Kreisen:** `CircleSummary` mit gemerktem Bart → `note_own_thermal` mit der Position über Grund des Kreises (nicht der gedrifteten); während `is_circling()` → `note_circling` mit der Position des Fixes.
- **Zurücksetzen** (`HotspotChooser::reset`, Layer, Ergebnis, gemerkte Gleitleistung): Start, Landung, Assistent aus, `hotspots_enabled` aus.
- `distance_m` in `NextInfo` rechnet der Prozessor bei jedem `status()` aus dem letzten Fix neu (der Faden liefert nur den Punkt).
- **`ground_still`:** aus den Fixen; ohne frischen Fix `false`.

- [ ] **Step 1: Failing engine tests** (Muster der Tests von Schritt 1 in `processor.rs`; Gelände als Test-`Terrain`; Punkte über `set_hotspot_layers` bzw. dessen Entsprechung am `Processor`; wo der Faden stört, die Abfrage direkt auswerten wie in den Tests des Landepunkts):
  - `a_reachable_point_is_shown_in_the_glide`: Flug mit Gleitabschnitt, Punkt 2 km voraus → `thermal.next` mit Entfernung ± 50 m.
  - `no_point_on_the_ground_while_circling_or_with_the_setting_off`.
  - `without_a_wind_estimate_only_points_near_the_course_are_shown`: Punkt 2 km voraus → gezeigt; nur ein Punkt 2 km querab → `None`.
  - `with_a_wind_estimate_a_point_against_strong_wind_is_not_shown` (Wind aus dem Simulator so stark, dass die Ankunft unter der Reserve liegt; derselbe Punkt bei Windstille ist erreichbar).
  - `switching_the_points_off_in_flight_removes_the_point_at_once` und wieder an → wieder da.
  - `the_layer_is_fixed_at_takeoff`: Layer A ohne Punkte am Ort, Layer B mit → `hotspot_layer` ist B; ein `set_hotspot_layers` im Flug ändert `hotspot_layer` und `next` nicht; nach der Landung gilt die neue Liste.
  - `a_second_flight_starts_without_ticked_off_points`.
  - `a_point_at_a_thermal_of_this_flight_is_not_shown` (nach Kreisen im Bart des Simulators).
  - `ground_still_needs_ten_slow_seconds_and_is_false_in_flight`.
  - `the_gps_lost_or_2d_removes_the_point` (Muster des Tests für das Gleiten bei GPS-Ausfall).
- [ ] **Step 2: Umsetzen.** `hotspot_worker.rs` nach `landing_worker.rs`: der Faden hält `HotspotChooser`, Gelände und Punkte; `submit(query)`, `result()`, `clear()`, `reset()`, `note_*`.
- [ ] **Step 3: Prüfbefehle, Commit** („Compute the next thermal point in the engine“).

---

### Task 5: Bestand und Abruf der Punkte

**Files:**
- Create: `apps/sky/src-tauri/src/hotspot_store.rs`
- Modify: `apps/sky/src-tauri/src/thermal_cache.rs` (nur: `Fetch`, `FetchError`, `UreqFetch` für das neue Modul sichtbar machen), `apps/sky/src-tauri/src/lib.rs` (`mod`)

**Interfaces:**
- Consumes: `thermal_cache::{Fetch, FetchError, UreqFetch}`, `thermal_layer::LayerKey` (`as_string`, `parse`), `flight_core::hotspots::Hotspot`.
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Bounds { pub south: f64, pub west: f64, pub north: f64, pub east: f64 }
  impl Bounds { pub fn around(latitude_deg: f64, longitude_deg: f64, half_side_m: f64) -> Bounds; pub fn contains(&self, other: &Bounds) -> bool; }

  /// "https://thermal.kk7.ch/api/hotspots/geojson/<key>/<south>,<west>,<north>,<east>?limit=250", five decimals, no `src`.
  pub fn hotspots_url(key: LayerKey, bounds: &Bounds) -> String;
  /// The points of a kk7 answer; Err if it is not a GeoJSON feature collection. Points
  /// without finite coordinates or with a probability outside 0..=1 are skipped.
  pub fn parse_hotspots(body: &[u8]) -> Result<Vec<Hotspot>, String>;

  /// What must hold before any request.
  #[derive(Debug, Clone, Copy)]
  pub struct Gate { pub enabled: bool, pub ground_still: bool }

  #[derive(Debug, Clone, PartialEq, serde::Serialize)]
  #[serde(rename_all = "camelCase")]
  pub struct StoreInfo { pub points: usize, pub position_fetched_unix_s: Option<i64> }

  #[derive(Debug, PartialEq)]
  pub enum Outcome { Fetched { new_points: usize }, NotNeeded, NotAllowed, Waiting, Failed(FetchError) }

  pub struct HotspotStore { /* private; interior Mutex, shared as Arc */ }
  impl HotspotStore {
      pub fn new(dir: PathBuf, fetch: Box<dyn Fetch>) -> Self;   // loads what is stored
      /// One request for ±30 km around the position, if allowed and needed.
      pub fn fetch_around(&self, key: LayerKey, latitude_deg: f64, longitude_deg: f64, gate: Gate, now: SystemTime) -> Outcome;
      /// One request for the viewed section, if allowed and not covered by a fresh stored rectangle of the layer.
      pub fn fetch_view(&self, key: LayerKey, view: &Bounds, zoom: f64, gate: Gate, now: SystemTime) -> Outcome;
      pub fn points(&self, key: LayerKey) -> Arc<Vec<Hotspot>>;
      pub fn points_in(&self, key: LayerKey, bounds: &Bounds, limit: usize) -> Vec<Hotspot>;  // strongest first
      pub fn info(&self) -> StoreInfo;
      pub fn clear(&self) -> Result<(), String>;
      pub fn requests(&self) -> u64;   // requests really sent, for the self-test
  }
  ```
  Dateiformat und Aufbau wählt der Umsetzer (JSON über `serde_json` ist da); geschrieben wird über eine Zwischendatei und Umbenennen. Eine unlesbare Datei eines Layers zählt als leer und wird beim nächsten Abruf ersetzt.

- [ ] **Step 1: Failing tests** mit falschem `Fetch` (zählt Aufrufe, merkt URLs, liefert vorgegebene Antworten):
  - `the_url_has_key_bounds_and_limit_but_no_src` (genauer Text für `jul_10` und ein Rechteck).
  - `parse_reads_points_and_skips_broken_ones`: zwei gute, einer ohne `probability`, einer mit 1,7, einer mit Länge NaN/Text → zwei Punkte; kein JSON, ein JSON-Objekt ohne `features`, leerer Text → `Err`; leere `features` → `Ok(vec![])`.
  - `no_request_unless_enabled_and_standing` (`NotAllowed`, Zähler 0) für beide Auslöser.
  - `around_fetches_once_and_then_not_again`: zweiter Aufruf am selben Ort → `NotNeeded`; 9 km daneben → `NotNeeded`; 11 km daneben → `Fetched`; 31 Tage später → `Fetched`; anderer Layer → `Fetched`.
  - `the_rectangle_around_is_30_km_each_way` (aus der gemerkten URL, ± 1 %).
  - `a_view_inside_a_fresh_rectangle_needs_no_request`; teils außerhalb → `Fetched`; Zoom 8,9 → `NotNeeded`.
  - `two_requests_keep_2_s_apart` (`Waiting`); `offline_pauses_30_s`, `an_http_error_pauses_10_minutes`; danach wieder möglich.
  - `a_failed_or_broken_answer_leaves_the_stock_as_it_was`.
  - `the_same_point_from_two_rectangles_counts_once`; `points_in` liefert die stärksten zuerst und höchstens `limit`.
  - `the_stock_survives_a_restart` (neuer Store auf demselben Ordner); `an_old_stock_is_still_used` (40 Tage alt, kein Netz → Punkte noch da); `a_broken_file_counts_as_empty`.
  - `clear_empties_everything`; `info` nennt Zahl und Zeitpunkt des letzten Standort-Abrufs.
- [ ] **Step 2: Umsetzen.** Der Abruf läuft im aufrufenden Faden (die Befehle in Aufgabe 7 rufen aus einem eigenen Faden); die Sperre wird während des Netzaufrufs nicht gehalten.
- [ ] **Step 3: Prüfbefehle, Commit** („Store and fetch the kk7 thermal points“).

---

### Task 6: Assistenzzeile – „Thermik“ und Wechsel reihum (Logik)

**Files:**
- Modify: `apps/sky/ui/logic.js`, `apps/sky/ui/tests/logic.test.js`

**Interfaces:**
- Consumes: `status.thermal.next` (`{ latitudeDeg, longitudeDeg, distanceM }` oder `null`), bestehende `assistLine`, `thermalLine`, `arrowToward`, `distanceText`.
- Produces:
  ```js
  // assistLine(state): state gets `pick` (null | "back" | "next" | "landing").
  // The result gets `cycle` (boolean): more than one of back/next/landing is available.
  // New kind "next": text "Thermik " + distance, arrow towards the point.
  SkyLogic.assistKinds(state)            // -> array out of ["back", "next", "landing"], in this order, those available now
  SkyLogic.nextAssistPick(kinds, shown)  // -> the kind after `shown` in `kinds`, wrapping; null if fewer than two
  SkyLogic.keepAssistPick(pick, kinds, thermalsKey, pickedAtKey) // -> pick, or null if its kind is gone or a new thermal was noted
  ```
  Entfernung: unter 1 km in Metern auf 10 m („Thermik 840 m“), darüber km mit einer Nachkommastelle und Komma („Thermik 1,2 km“). Liefert `distanceText` genau das, wird es benutzt, sonst eine eigene Funktion.

- [ ] **Step 1: Failing tests:**
  - Reihenfolge ohne `pick`: mit `back`, `next`, `landing` → `back`; ohne `back` → `next` („Thermik 1,2 km“, Pfeil wie `arrowToward`); ohne `next` → `landing`; beim Kreisen (Zentrierhilfe) → wie bisher, `cycle` falsch.
  - `pick: "landing"` mit allen dreien → `landing`; `pick: "next"` → `next`; `pick` auf eine fehlende Anzeige → die vorderste vorhandene.
  - `cycle` ist wahr bei zwei oder drei vorhandenen, falsch bei einer und bei Berechtigung/Unterbrechung/Hinweis/Zentrierhilfe.
  - `nextAssistPick(["back","next","landing"], "back")` → `"next"`; von `"landing"` → `"back"`; `(["next","landing"], "landing")` → `"next"`; eine oder keine → `null`.
  - `keepAssistPick`: Art fehlt → `null`; `thermalsKey` anders als beim Wählen → `null`; sonst unverändert.
  - `next` mit `distanceM` `null`/NaN oder ohne Koordinaten → keine Zeile „Thermik“, kein `NaN` im Text; ohne Fix-Kurs kein Pfeil (`arrowDeg` `null`), Text bleibt.
  - 840 → „Thermik 840 m“; 844 → „Thermik 840 m“; 999 → „Thermik 1,0 km“ oder „Thermik 1000 m“ – wie `distanceText` es beim Landepunkt hält, im Test festgeschrieben; 1234 → „Thermik 1,2 km“.
  - Alle bestehenden Tests von `assistLine` bleiben grün (Ergebnis nur um `cycle` erweitert).
- [ ] **Step 2: Umsetzen, Prüfbefehle, Commit** („Show the next thermal point in the assist row and cycle through its lines“).

---

### Task 7: App – Befehle, Auslöser, Punkte an die Engine

**Files:**
- Modify: `apps/sky/src-tauri/src/lib.rs`, `apps/sky/src-tauri/src/hotspot_store.rs` (Tauri-Zustand)

**Interfaces:**
- Consumes: Aufgaben 4 und 5; `thermal_layer::{load, choose, fallbacks}`; `ThermalState` als Vorbild für den Zustand (Ordner `app_data_dir()/thermals/hotspots`; im Selbsttest ohne `VARIO_SMOKE_KK7` ein eigener, vorher geleerter Ordner und der Test-`Fetch` aus Aufgabe 9 – bis dahin ein `Fetch`, der immer `Offline` meldet).
- Produces (Tauri-Befehle, in `invoke_handler` angemeldet):
  ```rust
  /// Called by the UI every 10 s while the status says groundStill. Hands the layers
  /// to the engine and fetches around the position if allowed and needed.
  #[tauri::command] async fn hotspots_tick(app, state, latitude: f64, longitude: f64) -> Result<(), String>;
  /// The stored points of the layer shown now inside the view (strongest 300), and a
  /// request for the view if allowed and needed. `map_on`: the "Thermik" button is on.
  #[tauri::command] async fn hotspots_in_view(app, state, south: f64, west: f64, north: f64, east: f64, zoom: f64, map_on: bool, layer: Option<String>) -> Result<Vec<HotspotDto>, String>;
  #[tauri::command] fn hotspots_info(app) -> StoreInfo;
  // HotspotDto (camelCase): latitudeDeg, longitudeDeg, probability
  // Event to the UI after the stock changed: "hotspots-changed" (no payload)
  ```
- Verhalten:
  - `Gate.enabled` = Assistent an und `hotspots_enabled`; `Gate.ground_still` aus dem Status der Engine (ohne laufende Engine `false`). Für `hotspots_in_view` gilt zusätzlich `map_on`.
  - Layer-Liste für die Engine: `choose(...)` für Ort und Uhrzeit, dann `fallbacks(...)`, je mit `store.points(key)`. Sie geht an die Engine bei jedem `hotspots_tick`, wenn sich Liste oder Bestand seit dem letzten Mal geändert haben, und nach jedem erfolgreichen Abruf.
  - `hotspots_in_view`: `layer` ist `status.thermal.hotspotLayer` im Flug (die Karte zeigt denselben Layer wie die Zeile), sonst `None` → der aktuell gewählte Layer.
  - Abrufe blockieren den Befehl nicht länger als nötig (eigener Faden oder `spawn_blocking`); nach `Fetched` das Ereignis `hotspots-changed`.
  - `clear_thermal_cache` leert auch den Bestand der Punkte.
  - Wird der Assistent oder „Thermikpunkte“ ausgeschaltet (`set_settings`), bekommt die Engine das über die Einstellungen mit (Aufgabe 4); weitere Anfragen verhindert das `Gate`.

- [ ] **Step 1: Tests** in `vario-app` für das, was ohne Fenster prüfbar ist: die Funktion, die die Layer-Liste baut (Reihenfolge gewählter Layer, dann Ersatz-Layer; leere Layer bleiben in der Liste), und die Funktion, die das `Gate` aus Einstellungen und Status bildet (vier Fälle).
- [ ] **Step 2: Umsetzen, Prüfbefehle, Commit** („Wire the thermal points into the app“).

---

### Task 8: Oberfläche – Tippen, „⇄“, Einstellungen, Auslöser, Karte

**Files:**
- Modify: `apps/sky/ui/index.html`, `apps/sky/ui/style.css`, `apps/sky/ui/app.js`, `apps/sky/ui/map.js`, `apps/sky/ui/logic.js` (+ Tests, nur für reine Helfer)

**Interfaces:**
- Consumes: Aufgaben 6 und 7; `showAssist`/`lastThermal` in `app.js`; `FlightMap.setThermals` und die Quelle `flight-thermals` in `map.js` als Vorbild; Unterseite `sub-assistant`.
- Produces: `FlightMap.setHotspots(points, chosen)` und `FlightMap.hotspotCount()`; Elemente `#assist-cycle` (das Zeichen „⇄“), `#set-hotspots`, `#set-hotspot-reserve`, `#hotspot-info`.

Verhalten:
- **Zeile:** `#assist-cycle` rechts in `#assist`, sichtbar bei `line.cycle`. Ein Tippen irgendwo auf `#assist` (außer auf `#assist-button`) setzt `pick = SkyLogic.nextAssistPick(kinds, gezeigte Art)` und zeichnet sofort neu. `pick` wird bei jedem Status durch `SkyLogic.keepAssistPick` geführt (Schlüssel der Bärte: `SkyLogic.thermalPointsKey` reicht nicht, weil er das Alter enthält – ein eigener Schlüssel aus Zahl und Ort des neuesten Barts, als reiner Helfer in `logic.js` mit Test). `#assist` bleibt 56 px hoch; mit „⇄“ darf der Text nicht umbrechen (bei 320 px Breite „Landepunkt 12,3 km“ mit Pfeil und „⇄“ prüfen).
- **Einstellungen** auf `sub-assistant`, unter den bestehenden Zeilen:
  - Knopf `#set-hotspots`: „Thermikpunkte: an“ / „Thermikpunkte: aus“; darunter der Satz „Sky holt dafür am Boden Punkte von thermal.kk7.ch für die Umgebung und die angesehene Karte.“
  - Auswahl `#set-hotspot-reserve` „Reserve am Thermikpunkt“: 100 m / 150 m / 200 m / 300 m.
  - Zeile `#hotspot-info`: „412 Punkte · Umgebung zuletzt heute 9:40“ (anderer Tag: Datum wie an anderer Stelle der App); ohne Punkte „Noch keine Punkte. Braucht Netz am Boden.“ Aktualisiert beim Öffnen der Unterseite und bei `hotspots-changed`.
  - „Standardwerte“ setzt beide Werte zurück (`resetPage("assistant", …)` erweitern, Test); `rowValues().assistant` bleibt, wie es ist.
  - Die Oberfläche schickt weiter immer das ganze Einstellungsobjekt.
- **Auslöser:** Solange `status.groundStill` und die Einstellungen an sind, alle 10 s `invoke("hotspots_tick", { latitude, longitude })` mit dem Fix des Status. Auf der Karte nach `moveend` (entprellt 500 ms) und bei `hotspots-changed`: `invoke("hotspots_in_view", …)`; das Ergebnis geht an `FlightMap.setHotspots`. Ist „Thermikpunkte“ oder der Assistent aus: keine Aufrufe, `setHotspots([], null)`.
- **Karte:** Quelle `kk7-hotspots`. Markierungen: Kreis Radius 4 px, weiß gefüllt, dunkler Rand 1,5 px; Deckkraft nach Wahrscheinlichkeit (0,15 → 0,45; ab 0,40 → 1,0; dazwischen linear). Sichtbar, wenn „Thermik“ an ist. Der gezeigte Punkt (`status.thermal.next`): Ring Radius 9 px, Rand 2,5 px, immer sichtbar, auch bei „Thermik“ aus. Beide Ebenen unter Track, Landekreuz und `flight-thermals`, über Lufträumen und Thermikkacheln; nach einem Stilwechsel wieder da (`addOwnLayers`). Die Namensnennung „Thermik © thermal.kk7.ch (CC BY-NC-SA 4.0)“ steht auch dann, wenn nur Punkte zu sehen sind.

- [ ] **Step 1: Reine Helfer mit Tests** (`logic.js`): Schlüssel des neuesten Barts; Text der Bestandszeile (`hotspotInfoText(info, now)`: 0 Punkte; 412 Punkte heute; 412 Punkte an einem anderen Tag; Punkte ohne Standort-Abruf → „412 Punkte“); Deckkraft der Markierung (0,15 / 0,275 / 0,40 / 0,9 / NaN → 0,45).
- [ ] **Step 2: Umsetzen** (HTML, CSS, `app.js`, `map.js`).
- [ ] **Step 3: Ansehen:** Desktop-Selbsttest einmal laufen lassen (`script errors: []`), und die Zeile mit „⇄“ sowie die Unterseite in einem Bild festhalten (Weg wie in Schritt 1: Chromium-Bildschirmfoto der Seite mit gesetztem Zustand, hell und dunkel, 375 × 667 und 320 × 568); die Bilder nennen, nicht committen.
- [ ] **Step 4: Prüfbefehle, Commit** („Tap through the assist row, show the thermal points on the map, add their settings“).

---

### Task 9: Simulator und Selbsttest

**Files:**
- Modify: `apps/sky/src-tauri/src/hotspot_store.rs` (Test-`Fetch`), `apps/sky/src-tauri/src/sim.rs` (nur falls nötig), `apps/sky/src-tauri/src/smoke.rs`, `apps/sky/ui/app.js` (Sammler)

**Interfaces:**
- Consumes: alles Vorige; `SmokeTiles`, `thermalSeen`, `thermal_missing` und die Zeile `thermal:` des Selbsttests als Vorbild.
- Produces: `pub struct SmokeHotspots` (ein `Fetch`): Antwort für jedes Rechteck mit festen Punkten relativ zum Mittelpunkt des Rechtecks; neue Berichtszeile des Selbsttests:
  `hotspots: stock <n> | requests <n> | next <ja/nein> | cycle <ja/nein> | picked landing <ja/nein> | map markers <n> | chosen ring <ja/nein> | off clears <ja/nein>`

Verhalten:
- Die Testpunkte liegen so, dass im `long_flight()` des Desktops (unverändert, wenn möglich) nach dem ersten Bart im Gleitflug mindestens einer erreichbar ist (Wahrscheinlichkeit ≥ 0,3), einer zu schwach ist (0,10) und einer näher als 500 m am Bart des Simulators liegt (darf nie gezeigt werden). Lage aus dem Flug bestimmen und im Kommentar begründen. Steht der Simulator vor dem Start nicht lange genug still, damit `groundStill` und der Abruf vor dem Start geschehen, die Standzeit am Anfang von `long_flight()` verlängern und den Test der Endhöhe anpassen (Begründung in den Bericht).
- Der Selbsttest schaltet „Thermikpunkte“ zu Beginn ein (die Vorgabe ist aus) und prüft in der echten Web-Ansicht:
  - bis 300 s: `stock ≥ 3`, `requests ≥ 1` und `≤ 3`, „Thermik …“ wurde in `#assist` gezeigt (`dataset.kind === "next"`), „⇄“ war sichtbar, ein echtes Klick-Ereignis auf `#assist` wechselte bis zum Landepunkt und wieder zurück, die Karte hatte Markierungen und den Ring;
  - nie wurde der Punkt am eigenen Bart oder der schwache gezeigt;
  - „Thermikpunkte“ aus → Zeile „Thermik“ und Markierungen weg, `requests` steigt danach nicht mehr; wieder an.
  - Fehlt etwas davon, endet der Lauf mit 1 (ab 300 s Laufzeit; kürzere Läufe prüfen nur, was sie erreichen können, nach dem Muster von `thermal_missing`, mit Unit-Tests).
- Die bestehenden Zeilen des Selbsttests (`thermal:`, `banner with circle:`, `assist thermal as expected:` …) bleiben grün; wo die neue Reihenfolge der Zeile eine bestehende Prüfung berührt (Landepunkt), wird die Prüfung angepasst und im Bericht genannt.

- [ ] **Step 1: Unit-Tests** für `SmokeHotspots` (liefert parsebare Punkte um den Mittelpunkt) und für die Funktion, die die fehlenden Posten bestimmt.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Läufe** mit `VARIO_SMOKE_RUN_S=150`, `300`, `450` und einmal 300 dunkel (wie in Schritt 1 dokumentiert), jeder mit Ende 0; die Zeilen `hotspots:` und `thermal:` in den Bericht.
- [ ] **Step 4: Prüfbefehle, Commit** („Check the thermal points in the desktop self-test“).

---

### Task 10: Doku und Übergabe

**Files:**
- Modify: `docs/ALGORITHMEN.md` (neuer Abschnitt nach dem des Thermikassistenten), `docs/DATENQUELLEN.md`, `apps/sky/CLAUDE.md`
- Create: `docs/superpowers/plans/2026-12-18-uebergabe-thermikpunkte-mac.md`

- [ ] **Step 1: `docs/ALGORITHMEN.md`:** Gleitzahl in eine Richtung (Formel, Kappe 9, Fall ohne Wind mit Kegel), Ankunftshöhe und Gleitbahn (50 m, Schritte), Kandidaten und alle Konstanten mit Begründung, Ruhe-Regeln, Abhaken, Layer festhalten, wann die Gleitleistung gemerkt wird, was nur im Simulator geprüft ist. Jede Zahl gegen den Code prüfen.
- [ ] **Step 2: `docs/DATENQUELLEN.md`:** eigene Zeile für die Thermikpunkte (Quelle, Lizenz, Namensnennung); bei den Regeln von kk7: die Anfragen der Punkte (wann, wie viele, kein `src`, die eine Anfrage am Standort als Auslegung dieses Projekts, und was entfällt, falls kk7 widerspricht).
- [ ] **Step 3: `apps/sky/CLAUDE.md`:** Funktionstabelle, Aufbau (neue Module, Befehle, Ereignis), Selbsttest (neue Zeile, Testpunkte, nie echtes kk7), Reihenfolge der Assistenzzeile.
- [ ] **Step 4: Übergabe** nach dem Aufbau von `docs/superpowers/plans/2026-12-18-uebergabe-thermikassistent-mac.md`: was gebaut ist, was geprüft ist und was nicht; Befehle für den Mac vollständig mit echten Werten und der Angabe des Rechners; der Desktop-Lauf mit Wegwerf-`HOME`. Prüfliste iPhone: Einstellungen, Einschalten mit Netz am Boden nach „Start“ → Bestandszeile füllt sich, Karte mit „Thermik“ zeigt Markierungen, hell und dunkel, Tippen auf die Zeile mit Handschuh. **Echte Anfragen an kk7 gehen erst hier, auf dem iPhone des Nutzers.** Prüfliste erster Flug: zeigt die Zeile einen Punkt, der einleuchtet; springt sie; ist die Reserve 150 m richtig; Verhalten vor dem ersten Bart (ohne Wind); Wechsel reihum im Flug; Punkte nach dem Verlassen eines Barts; die Werte 0,15 / 15 km / Schulschirm.
- [ ] **Step 5: Prüfbefehle, Commit** („Document the thermal points and add the hand-over checklist“).
