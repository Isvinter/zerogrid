# Thermikassistent für Sky (Schritt 1) – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Beim Kreisen zeigt Sky ein Bild des letzten Kreises mit einer Empfehlung, wohin der Kreis zu verlagern ist; die Bärte des Flugs werden gemerkt („Zurück zum Bart“, Punkte auf der Karte); drei Einstellungen.

**Architecture:** Gerechnet wird in Rust: zwei neue reine Module in `flight-core` (`thermal`: Kreiszustand, Kreisbild, Empfehlung; `thermal_memory`: Bärte des Flugs), aufgerufen vom `Processor` in `vario-engine` je GPS-Fix, Ergebnis als neues Feld `thermal` in `Status`. Die Oberfläche zeichnet nur: Geometrie und Texte in `ui/logic.js` (mit `node --test`), SVG und Karte in `app.js`/`map.js`. Der Simulator bekommt einen Bart als Steigfeld, damit die Empfehlung gegen eine bekannte Wahrheit geprüft wird.

**Tech Stack:** Rust (Workspace `flight-core`, `sensor-sim`, `vario-engine`, `vario-app`/Tauri), JavaScript ohne Framework, MapLibre, `node --test`.

**Spec:** `docs/superpowers/specs/2026-12-18-thermikassistent-design.md`

## Global Constraints

- Arbeitskopie: `/home/stephan-zeibig/Coding/zerogrid-sky-thermik`, Zweig `feature/sky-thermikassistent`. Nie in `/home/stephan-zeibig/Coding/zerogrid` arbeiten (dort liegt `feature/trail-android`). `target` ist hier ein Symlink auf einen eigenen Ordner auf der SSD; nicht ändern, kein gemeinsames `CARGO_TARGET_DIR`.
- Code, Kommentare, Commits auf Englisch; sichtbare Texte auf Deutsch, genau wie unten angegeben.
- Keine neuen Abhängigkeiten. `flight-core` bleibt ohne JSON, ohne Systemuhr: Zeit kommt nur aus den Messwerten.
- Feste Werte aus der Spec: Kreisen ab **270°** Kursänderung in eine Richtung; Drehrate ab **4°/s** zählt als Drehen; Pausen bis **8 s** beenden das Kreisen nicht; GPS-Lücke **> 3 s** → keine Empfehlung; Fenster = letzte **360°**, höchstens **60 s**; „Zentriert“ bei Steigunterschied **< 0,5 m/s** oder Versatz **< 15 %** des Radius; Bart ab **0,5 m/s** Mittel eines ganzen Kreises; neuer Bart nach **120 s** Pause; „Zurück zum Bart“ erst ab **50 m**; Kartenpunkte verschwinden nach **30 min**.
- Einstellungen: Ein/Aus (Vorgabe Ein); „Kreisansicht bleibt“ 10/20/30/60 s (Vorgabe 20); „Zurück zum Bart“ Aus/2/5/10 min (Vorgabe 5).
- Keine Meterzahl bei „Verlagern“. Keine Farben im Kreisbild (`--ink` auf `--paper`). `#assist` bleibt 56 px hoch.
- Nichts am Boden: Der Assistent arbeitet nur in der Phase „in der Luft“.
- Vor jedem Commit müssen sauber durchlaufen (Exit-Status nicht durch Pipes verdecken):
  ```
  cargo fmt --all -- --check
  cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings
  cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors
  cargo test -p vario-app
  node --test apps/sky/ui/tests/*.test.js
  ```
- Kommentare im Stil des Bestehenden: Rust-Begriffe kurz erklären (der Nutzer lernt Rust), Konstanten mit Einheit und Begründung.
- Nicht pushen, kein PR: Das entscheidet der Nutzer nach dem Meilenstein.

## Review Focus

1. **Fix ohne Kurs oder Tempo** (Stillstand über Grund im starken Gegenwind, `course_deg == None`): kein Absturz, keine Empfehlung; hält das länger als 3 s an, zählt es als Lücke. → Test in Aufgabe 2.
2. **Wind stärker als die Fahrt** (Kurs dreht nie einen ganzen Kreis, schwingt nur): kein Kreisbild, das an- und ausgeht; nie eine Empfehlung ohne ganzen Kreis. → Test in Aufgabe 2.
3. **Zeit steht oder läuft zurück** (zwei Fixe mit derselben oder älterer Zeit): der Fix wird übergangen, keine Division durch null, kein NaN im `Status`. → Test in Aufgabe 2.
4. **Assistent wird im Flug ab- und wieder eingeschaltet, während das Kreisbild steht:** Bild, Zeile und Kartenpunkte verschwinden sofort; nach dem Einschalten beginnt die Erkennung neu, ohne alte Punkte. → Test in Aufgabe 5.
5. **Zweiter Flug in derselben Sitzung** (Toplandung und Neustart): Bärte und Kreisbild des ersten Flugs sind weg. → Test in Aufgabe 5.

Dazu in der Oberfläche: `status.thermal` ist `null`, das Kreisbild hat keine Punkte oder Radius 0 → keine `NaN` im SVG (Test in Aufgabe 6).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/sensor-sim/src/synthetic.rs` (ändern) | Bart als Steigfeld im synthetischen Flug |
| `crates/flight-core/src/thermal.rs` (neu) | Kreiszustand, Kreisbild, Empfehlung |
| `crates/flight-core/src/thermal_memory.rs` (neu) | Bärte des Flugs, Versatz mit dem Wind |
| `crates/flight-core/src/lib.rs`, `settings.rs` (ändern) | Module anmelden; drei Einstellungen |
| `crates/vario-engine/src/processor.rs` (ändern) | Assistent füttern, `Status.thermal` |
| `apps/sky/src-tauri/src/settings.rs` (ändern) | drei Felder in `SettingsDto` |
| `apps/sky/ui/logic.js`, `ui/tests/logic.test.js` (ändern) | Assistenzzeile, Bildgeometrie, Zeilenwert, Standardwerte |
| `apps/sky/ui/index.html`, `style.css`, `app.js` (ändern) | Kreisbild, Unterseite „Thermikassistent“ |
| `apps/sky/ui/map.js` (ändern) | Bärte als Punkte |
| `apps/sky/src-tauri/src/sim.rs`, `smoke.rs` (ändern) | Bart im Desktop-Flug, Selbsttest |
| `docs/ALGORITHMEN.md`, `apps/sky/CLAUDE.md` (ändern), `docs/superpowers/plans/2026-12-18-uebergabe-thermikassistent-mac.md` (neu) | Doku, Übergabe |

---

### Task 1: Bart als Steigfeld im Simulator

**Files:**
- Modify: `crates/sensor-sim/src/synthetic.rs`

**Interfaces:**
- Produces:
  ```rust
  /// A thermal as a field of lift in the air mass (it drifts with the wind).
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Thermal {
      /// Core position relative to the start of the flight, in the air-mass frame, metres.
      pub north_m: f64,
      pub east_m: f64,
      /// Lift in the core in m/s, added to the segment's climb rate.
      pub peak_mps: f64,
      /// Distance from the core at which the lift has dropped to exp(-1/2) of the peak.
      pub radius_m: f64,
  }
  impl SyntheticFlightBuilder { pub fn thermal(mut self, thermal: Thermal) -> Self }
  ```
  Steigen an einem Ort = Steigen des Segments + `peak · exp(−d² / (2·radius²))`, `d` = Abstand zum Kern im Luftmassen-System (`local.north_m/east_m` der Legs). Nur in der Luft, nicht in `on_ground`-Segmenten. Höchstens ein Bart je Flug.

- [ ] **Step 1: Failing tests** in `synthetic.rs` (`mod tests`). Geometrie: Start Kurs 0, `Segment::circling(120.0, -1.0, 20.0)` dreht rechts mit Radius `8·20/2π ≈ 25,46 m`, die Kreismitte liegt 25,46 m östlich des Starts. Der Schirm ist bei 0, 20, 40 … s am westlichsten Punkt (Start) und bei 10, 30, 50 … s am östlichsten (5,46 m vom Kern).

  ```rust
  const R: f64 = 8.0 * 20.0 / std::f64::consts::TAU; // circle radius

  fn offset_thermal_flight(wind: f64) -> SyntheticFlight {
      // The core lies 20 m east of the circle's centre.
      SyntheticFlight::builder()
          .wind(270.0, wind)
          .segment(Segment::circling(120.0, -1.0, 20.0))
          .thermal(Thermal { north_m: 0.0, east_m: R + 20.0, peak_mps: 3.0, radius_m: 50.0 })
          .build()
  }

  #[test]
  fn a_thermal_lifts_most_on_the_side_of_its_core() {
      let flight = offset_thermal_flight(0.0);
      // Half a circle after each start (10 s into every 20 s) the glider is at the east
      // side, a whole circle after it at the west side.
      let east = flight.state_at(50.0).vertical_speed_mps;
      let west = flight.state_at(60.0).vertical_speed_mps;
      assert!(east > west + 0.5, "{east} {west}");
      assert!((east - (-1.0 + 3.0 * (-(5.46f64 * 5.46) / 5000.0).exp())).abs() < 0.01, "{east}");
  }

  #[test]
  fn altitude_is_the_integral_of_the_climb_rate_in_a_thermal() {
      let flight = offset_thermal_flight(4.0);
      let mut altitude = flight.state_at(0.0).altitude_m;
      let dt = 0.01;
      for step in 0..12_000 {
          altitude += flight.state_at((step as f64 + 0.5) * dt).vertical_speed_mps * dt;
      }
      assert!((altitude - flight.state_at(120.0).altitude_m).abs() < 0.1);
  }

  #[test]
  fn the_thermal_drifts_with_the_wind() {
      // Same lift with and without wind: the field moves along with the glider.
      let calm = offset_thermal_flight(0.0).state_at(50.0).vertical_speed_mps;
      let windy = offset_thermal_flight(4.0).state_at(50.0).vertical_speed_mps;
      assert!((calm - windy).abs() < 1e-9);
  }

  #[test]
  fn no_lift_on_the_ground() {
      let flight = SyntheticFlight::builder()
          .segment(Segment::on_ground(30.0, 0.0))
          .thermal(Thermal { north_m: 0.0, east_m: 0.0, peak_mps: 3.0, radius_m: 50.0 })
          .build();
      assert_eq!(flight.state_at(20.0).vertical_speed_mps, 0.0);
      assert_eq!(flight.state_at(30.0).altitude_m, flight.state_at(0.0).altitude_m);
  }
  ```

- [ ] **Step 2:** `cargo test -p sensor-sim thermal` → schlägt fehl (kein `Thermal`).
- [ ] **Step 3: Umsetzen.** Die Höhe ist mit Steigfeld nicht mehr geschlossen lösbar: In `build()` den zusätzlichen Höhengewinn in einer Tabelle mit Schritt 0,05 s vorab aufsummieren (Trapezregel) und in `state_at` linear dazwischen lesen; `vertical_speed_mps` bekommt das Feld direkt dazu, `vertical_accel_mps2` dessen zentrale Differenz über ±0,05 s. Ohne Bart bleibt jeder Wert bitgleich wie heute (keine Tabelle). Modulkommentar oben anpassen („closed formulas“ gilt ohne Bart).
- [ ] **Step 4:** `cargo test -p sensor-sim` → alles grün, auch die alten Tests unverändert.
- [ ] **Step 5: Commit** `Add a thermal as a field of lift to the synthetic flights`

---

### Task 2: `flight_core::thermal` – Kreiszustand, Kreisbild, Empfehlung

**Files:**
- Create: `crates/flight-core/src/thermal.rs`
- Modify: `crates/flight-core/src/lib.rs` (`pub mod thermal;`)
- `sensor-sim` hängt von `flight-core` ab und ist hier deshalb keine dev-dependency: Die Tests dieser Aufgabe bauen ihre Messreihen selbst (Hilfsfunktion unten); gegen den Simulator wird in Aufgabe 5 geprüft.

**Interfaces:**
- Produces:
  ```rust
  /// One GPS fix with the vario's climb rate at that moment.
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct ThermalSample {
      pub time_s: f64,
      pub latitude_deg: f64,
      pub longitude_deg: f64,
      pub altitude_m: f64,
      pub climb_rate_mps: f64,
      /// `None` if the fix has no speed or course; such a fix only marks time.
      pub ground_speed_mps: Option<f64>,
      pub course_deg: Option<f64>,
  }

  /// Where the air moves to, in m/s.
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Drift { pub east_mps: f64, pub north_mps: f64 }
  impl From<crate::wind::WindEstimate> for Drift   // from_deg/speed → towards vector

  #[derive(Debug, Clone, Copy, PartialEq)]
  pub enum Advice { None, Centred, Shift { east_m: f64, north_m: f64 } }

  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Dot { pub east_m: f64, pub north_m: f64, pub climb_rate_mps: f64 }

  /// The picture of the last circle. All metres are relative to the circle's centre
  /// (mean of the dots), in the air-mass frame of the newest sample.
  #[derive(Debug, Clone, PartialEq)]
  pub struct CircleView {
      /// `false` during the hold time after circling: frozen dots, no advice.
      pub circling: bool,
      /// Direction of flight through the air (ground velocity minus drift; the course
      /// over ground without a drift), degrees. "Up" in the picture.
      pub heading_deg: f64,
      /// Mean distance of the dots from the centre; 0 with fewer than 2 dots.
      pub radius_m: f64,
      pub dots: Vec<Dot>,
      pub own_east_m: f64,
      pub own_north_m: f64,
      pub advice: Advice,
      /// Mean climb of the last full circle; `None` without one.
      pub mean_climb_mps: Option<f64>,
  }

  /// A full circle that has just been completed, for the memory of thermals.
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct CircleSummary {
      pub time_s: f64,
      /// Climb-weighted centre of the circle at `time_s`.
      pub latitude_deg: f64,
      pub longitude_deg: f64,
      pub altitude_m: f64,
      pub mean_climb_mps: f64,
  }

  pub struct ThermalAssistant { /* private */ }
  impl ThermalAssistant {
      /// `view_hold_s`: how long the picture stays after circling ended.
      pub fn new(view_hold_s: f64) -> Self;
      pub fn set_view_hold(&mut self, view_hold_s: f64);
      /// Delay of the climb rate behind the position in seconds (filter and damping).
      pub fn set_climb_lag(&mut self, lag_s: f64);
      /// Feeds one fix. Returns a summary each time the turn passes another 360°.
      pub fn push(&mut self, sample: ThermalSample, drift: Option<Drift>) -> Option<CircleSummary>;
      /// `true` while circling (not during the hold time).
      pub fn is_circling(&self) -> bool;
      /// The picture, or `None` while it is not shown.
      pub fn view(&self) -> Option<CircleView>;
      /// Forgets everything (takeoff, landing, switched off).
      pub fn reset(&mut self);
  }
  ```

**Regeln (aus der Spec, hier verbindlich):**
- Drehrate je Fix = Kursänderung (in −180..180) / dt; „stark“ ab 4°/s. Fix mit `dt <= 0` wird übergangen. `dt > 3 s` oder mehr als 3 s ohne Kurs: Lücke – das Fenster merkt sie sich, solange sie in den letzten 360° liegt, ist `advice == Advice::None`.
- Gezählt wird die Kursänderung der starken Fixe in einer Richtung. Schwache Fixe (Pause) zählen nicht mit, beenden aber nichts, solange die Pause höchstens 8 s dauert. `is_circling()` wird wahr bei 270°.
- Kreisen endet bei Pause > 8 s oder bei 60° starker Drehung in die Gegenrichtung (weniger ist Zappeln). Dann Haltezeit `view_hold_s`: `view()` liefert `circling: false`, eingefrorene Punkte, `Advice::None`, `own_*` läuft weiter. Nach der Haltezeit `None`.
- In der Haltezeit gilt ab 60° Drehung in eine Richtung (egal welche) sofort wieder Kreisen (Auslegung von „dreht der Pilot wieder“; 60° wie `TURNING_DEG` in `wind.rs`). Die Empfehlung kommt erst wieder mit einem ganzen Kreis.
- Fenster: rückwärts ab dem neuesten Fix, bis die Kursänderung (alle Fixe, Betrag in Kreisrichtung) 360° erreicht, höchstens 60 s. Ohne volle 360°: Punkte ja, `Advice::None`, `mean_climb_mps: None`.
- Versatz mit dem Wind: jeder Punkt wird um `drift · (jetzt − t)` verschoben. Verzug: Der Steigwert des Fixes zur Zeit `t` gehört an den (zwischen den Fixen linear gelesenen) Ort zur Zeit `t − lag`.
- Empfehlung: Gewicht = Steigen − kleinstes Steigen im Fenster; Mitte = Mittel der Orte; Versatz = gewichteter Schwerpunkt − Mitte; Radius = mittlerer Abstand zur Mitte. `Centred`, wenn (größtes − kleinstes Steigen) < 0,5 m/s **oder** |Versatz| < 0,15 · Radius; sonst `Shift`.
- Konstanten mit Namen und Kommentar am Dateianfang wie in `wind.rs` (`MIN_TURN_RATE_DEG_S`, `CIRCLING_DEG = 270.0`, `MAX_PAUSE_S = 8.0`, `MAX_GAP_S = 3.0`, `RETURN_DEG = 60.0`, `MAX_CIRCLE_S = 60.0`, `MIN_CLIMB_SPREAD_MPS = 0.5`, `MIN_SHIFT_RATIO = 0.15`).

- [ ] **Step 1: Test-Hilfe und failing tests** in `thermal.rs` (`mod tests`). Die Hilfe erzeugt Fixe im 1-s-Takt aus einer Bahn im Luftmassen-System plus Wind und einem Gauß-Bart (wie Aufgabe 1, aber hier unabhängig gerechnet):

  ```rust
  struct Path { time_s: f64, north_m: f64, east_m: f64, heading_deg: f64, altitude_m: f64, out: Vec<ThermalSample> }
  /// Core of the test thermal in the air-mass frame, peak 3 m/s, radius 50 m, on top of -1 m/s.
  const CORE: (f64, f64) = (0.0, 45.46); // (north, east): 20 m east of the first circle's centre
  impl Path {
      fn new(wind_from_deg: f64, wind_mps: f64) -> Self;
      /// Flies `seconds` at 8 m/s turning `rate_deg_s` (positive right), one fix per second.
      /// The climb rate handed out is the true one of `lag_s` seconds ago.
      fn fly(&mut self, seconds: f64, rate_deg_s: f64) -> &mut Self;
      /// Skips `seconds` without fixes.
      fn gap(&mut self, seconds: f64) -> &mut Self;
  }
  fn feed(assistant: &mut ThermalAssistant, samples: &[ThermalSample], drift: Option<Drift>) -> Vec<CircleSummary>;
  fn shift_bearing_deg(view: &CircleView) -> f64; // panics unless Advice::Shift
  ```

  Tests (Namen und Kernaussagen):
  ```rust
  #[test] fn no_view_before_270_degrees_and_a_view_from_there()
      // turning 18°/s: view() None after every fix before 270° are turned; from the fix
      // that reaches 270° Some, circling, Advice::None, mean_climb None
  #[test] fn a_full_circle_beside_the_core_points_at_the_core()
      // fly(40, 18), no wind: Advice::Shift with bearing 90° ± 20°, |shift| <= radius,
      // radius 25.46 ± 2, mean_climb Some
  #[test] fn a_circle_around_the_core_is_centred()
      // same path with the core moved onto the circle's centre → Advice::Centred
  #[test] fn weak_lift_differences_are_centred()
      // peak 0.3 m/s → Advice::Centred
  #[test] fn the_advice_holds_in_wind_when_the_drift_is_known()
      // wind 270°/4 m/s, drift Some((4, 0)): bearing 90° ± 20°
  #[test] fn the_heading_is_the_direction_through_the_air()
      // wind 270°/4 m/s: |view.heading_deg − path.heading_deg| < 2° with drift,
      // and it equals the course over ground without drift
  #[test] fn the_climb_lag_is_taken_out()
      // samples with lag_s = 2.0: set_climb_lag(2.0) → bearing 90° ± 20°;
      // set_climb_lag(0.0) → the bearing is off by more than 20° (turned back along the circle)
  #[test] fn straightening_for_a_few_seconds_keeps_the_circling()
      // fly(40, 18), fly(6, 0), fly(10, 18): is_circling() true after every sample
  #[test] fn circling_ends_after_the_pause_and_the_view_holds()
      // fly(40, 18), fly(9, 0): !is_circling(), view Some { circling: false, advice None };
      // new(20.0): still Some 25 s after the last turning fix, None 31 s after it;
      // own position moves away from the centre meanwhile
  #[test] fn turning_again_during_the_hold_resumes_at_once()
      // ... fly(12, 0), fly(4, -18) (72° left): is_circling() true, Advice::None until 360°
  #[test] fn a_gap_in_the_circle_gives_no_advice()
      // fly(30, 18), gap(5), fly(10, 18): Advice::None; after another fly(20, 18): Shift again
  #[test] fn fixes_without_course_do_not_panic_and_count_as_a_gap()      // Review Focus 1
      // 5 samples with course_deg None inside a circle → Advice::None, no panic
  #[test] fn a_course_that_only_swings_never_shows_a_view()              // Review Focus 2
      // course +50°, −50° alternating every 5 s for 120 s (wind stronger than the airspeed):
      // view() None after every sample
  #[test] fn repeated_and_older_timestamps_are_skipped()                 // Review Focus 3
      // every sample pushed twice and one with an older time: same view as without,
      // all numbers finite
  #[test] fn a_summary_comes_with_every_further_full_circle()
      // fly(60, 18) (three circles): feed() returns 3 summaries, mean_climb > 0,
      // position within 15 m of the weighted centre between circle centre and core
  #[test] fn reset_forgets_the_circle()
  ```

- [ ] **Step 2:** `cargo test -p flight-core thermal::` → schlägt fehl.
- [ ] **Step 3: Umsetzen** nach den Regeln oben. Orte in lokalen Metern um den neuesten Fix (`geo::distance_m`/`bearing_deg` oder flache Näherung wie `offset_position`); `CircleSummary`-Ort mit `geo::offset_position` zurück in Grad. Fensterpuffer begrenzen (höchstens 60 s + Verzug), damit nichts unbegrenzt wächst.
- [ ] **Step 4:** `cargo test -p flight-core` → grün; `cargo clippy -p flight-core --all-targets -- -D warnings`.
- [ ] **Step 5: Commit** `Add the circling state, the circle picture and the shift advice`

---

### Task 3: `flight_core::thermal_memory` – Bärte des Flugs

**Files:**
- Create: `crates/flight-core/src/thermal_memory.rs`
- Modify: `crates/flight-core/src/lib.rs` (`pub mod thermal_memory;`)

**Interfaces:**
- Consumes: `thermal::{CircleSummary, Drift}`
- Produces:
  ```rust
  /// A thermal of this flight, at its position drifted to the time asked for.
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct RememberedThermal {
      pub latitude_deg: f64,
      pub longitude_deg: f64,
      pub altitude_m: f64,
      /// Height gained divided by the time from its first to its last counted circle;
      /// the mean climb of the circle if there is only one.
      pub mean_climb_mps: f64,
      /// Seconds since its last counted circle.
      pub age_s: f64,
  }
  #[derive(Debug, Clone, Default)]
  pub struct ThermalMemory { /* private */ }
  impl ThermalMemory {
      pub fn new() -> Self;
      /// A completed circle; counted if its mean climb is at least 0.5 m/s.
      pub fn note_circle(&mut self, circle: CircleSummary);
      /// Moves the remembered positions with the wind up to `now_s` and drops thermals
      /// older than 30 minutes. Call once per fix.
      pub fn advance(&mut self, now_s: f64, drift: Option<Drift>);
      /// All thermals, newest first.
      pub fn thermals(&self) -> Vec<RememberedThermal>;
      /// The thermal circled last, if any.
      pub fn latest(&self) -> Option<RememberedThermal>;
      pub fn reset(&mut self);
  }
  ```
  Konstanten: `MIN_MEAN_CLIMB_MPS = 0.5`, `NEW_THERMAL_S = 120.0`, `MAX_AGE_S = 1800.0`, `MAX_THERMALS = 20` (ältester fällt heraus).

- [ ] **Step 1: Failing tests**
  ```rust
  #[test] fn a_sinking_circle_is_not_a_thermal()                 // mean 0.4 → thermals() empty
  #[test] fn circles_within_120_s_are_one_thermal()
      // circles at t=20,40,60 (mean 1.5, altitudes 1000,1030,1060) → one thermal,
      // position of the last circle, mean_climb (1060−1000)/40 = 1.5, altitude 1060
  #[test] fn a_circle_after_more_than_120_s_opens_a_new_thermal() // t=60 and t=181 → two, newest first
  #[test] fn a_single_circle_keeps_its_own_mean_climb()
  #[test] fn remembered_thermals_drift_with_the_wind()
      // circle at t=0; advance(100.0, Some(Drift{east_mps:4.0,north_mps:0.0})) →
      // 400 m ± 1 m east of the circle, age_s 100
  #[test] fn without_a_drift_they_stay()
  #[test] fn thermals_older_than_30_minutes_are_dropped()         // advance(1801.0, None) → empty
  #[test] fn only_the_newest_20_are_kept()
  #[test] fn reset_forgets_all()
  ```
- [ ] **Step 2:** `cargo test -p flight-core thermal_memory::` → schlägt fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p flight-core` → grün.
- [ ] **Step 5: Commit** `Remember the thermals of a flight and let them drift with the wind`

---

### Task 4: Drei Einstellungen

**Files:**
- Modify: `crates/flight-core/src/settings.rs`
- Modify: `apps/sky/src-tauri/src/settings.rs` (`SettingsDto` und beide `From`)

**Interfaces:**
- Produces, in `VarioSettings` (mit Vorgaben in `Default`):
  ```rust
  /// The thermal assistant: circle picture, "back to the thermal", thermals on the map.
  pub assistant_enabled: bool,          // true
  /// Seconds the circle picture stays after circling ended. One of CIRCLE_VIEW_HOLDS_S.
  pub circle_view_hold_s: f64,          // 20.0
  /// Minutes "back to the thermal" is shown after its last circle; 0 turns it off.
  /// One of THERMAL_RETURNS_MIN.
  pub thermal_return_min: f64,          // 5.0

  pub const CIRCLE_VIEW_HOLDS_S: [f64; 4] = [10.0, 20.0, 30.0, 60.0];
  pub const THERMAL_RETURNS_MIN: [f64; 4] = [0.0, 2.0, 5.0, 10.0];
  ```
  Neue Fehler `SettingsError::CircleViewHoldInvalid`, `ThermalReturnInvalid` (Texte im Stil der vorhandenen). Schlüssel der Datei: `assistant_enabled`, `circle_view_hold_s`, `thermal_return_min`. `SettingsDto`: `assistant_enabled`, `circle_view_hold_s`, `thermal_return_min` (JavaScript: `assistantEnabled`, `circleViewHoldS`, `thermalReturnMin`).

- [ ] **Step 1: Failing tests** in `flight-core/src/settings.rs`: `text_round_trip_keeps_all_values` um die drei Felder erweitern (`false`, `60.0`, `0.0`); neu:
  ```rust
  #[test] fn a_file_without_the_assistant_values_loads_with_their_defaults()
      // text written by the old to_text (7 keys) → assistant_enabled true, 20.0, 5.0
  #[test] fn other_hold_and_return_times_are_rejected()
      // circle_view_hold_s 25.0 → Err(CircleViewHoldInvalid); thermal_return_min 3.0 → Err(ThermalReturnInvalid)
  ```
- [ ] **Step 2:** `cargo test -p flight-core settings::` → schlägt fehl.
- [ ] **Step 3: Umsetzen**, alle Stellen nachziehen, die `VarioSettings { .. }` vollständig aufzählen (Compiler zeigt sie).
- [ ] **Step 4:** `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors` und `cargo test -p vario-app` → grün.
- [ ] **Step 5: Commit** `Add the settings of the thermal assistant`

---

### Task 5: Der Assistent in der Engine, `Status.thermal`

**Files:**
- Modify: `crates/vario-engine/src/processor.rs`
- Modify: `crates/vario-engine/src/lib.rs` nur, falls `Status` dort nachbearbeitet wird (Landepunkt): `thermal` unverändert durchreichen.

**Interfaces:**
- Consumes: Aufgaben 1–4.
- Produces, in `processor.rs` (alle `Serialize`, `rename_all = "camelCase"`):
  ```rust
  pub struct DotInfo { pub east_m: f64, pub north_m: f64, pub climb_rate_mps: f64 }
  pub struct CircleViewInfo {
      pub circling: bool,
      pub heading_deg: f64,
      pub radius_m: f64,
      pub dots: Vec<DotInfo>,
      pub own_east_m: f64,
      pub own_north_m: f64,
      /// "none", "centred" or "shift".
      pub advice: &'static str,
      /// The shift, for "shift" only.
      pub shift_east_m: Option<f64>,
      pub shift_north_m: Option<f64>,
      pub mean_climb_mps: Option<f64>,
  }
  pub struct ThermalPointInfo { pub latitude_deg: f64, pub longitude_deg: f64, pub mean_climb_mps: f64, pub age_s: f64 }
  /// "Back to the thermal": the thermal circled last.
  pub struct BackInfo { pub latitude_deg: f64, pub longitude_deg: f64, pub distance_m: f64, pub mean_climb_mps: f64 }
  pub struct ThermalInfo {
      pub view: Option<CircleViewInfo>,
      pub back: Option<BackInfo>,
      pub thermals: Vec<ThermalPointInfo>,
  }
  // in Status:
  /// The thermal assistant; `None` while it is switched off or not in the air.
  pub thermal: Option<ThermalInfo>,
  ```

**Regeln:**
- `Processor` hält `ThermalAssistant` und `ThermalMemory`. Gefüttert wird je Fix **nach** `update_phase`, nur in `Phase::Airborne`, nur mit `assistant_enabled`, nur mit `fix_3d` und vorhandenem `filter.reading()`. Drift = `self.wind.estimate(now)` (jede Sternzahl) → `Drift`.
- Start eines Flugs (`PhaseEvent::Takeoff`), Landung, und Ausschalten in `set_settings`: `reset()` für beide. `set_settings` reicht `circle_view_hold_s` und den Verzug weiter.
- Verzug: `fn climb_lag_s(damping_s: f64) -> f64` in `processor.rs`. Startwert `0.5 + damping_s`; so festlegen, dass der Test unten für Dämpfung 0, 0,5 und 2,0 s besteht, und im Kommentar begründen (was der Filter verzögert, was die Dämpfung).
- `back`: `memory.latest()`, wenn `thermal_return_min > 0`, nicht `is_circling()`, `age_s <= thermal_return_min · 60` und Entfernung zum letzten Fix ≥ 50 m.
- `thermals`: `memory.thermals()`.

- [ ] **Step 1: Failing tests** in `processor.rs` (`mod tests`), mit dem Simulator wie die vorhandenen Tests (`simulate`, `processor()`; ohne Gelände löst das Tempo den Start aus). Gemeinsamer Flug:
  ```rust
  /// 30 s glide north, 100 s of right circles whose centre lies 20 m west of the core
  /// of a thermal (peak 3 m/s on -1 m/s, radius 50 m), 120 s glide. Wind from the west.
  fn thermal_flight(wind_mps: f64) -> SyntheticFlight   // core: north 300, east R + 20
  fn run_until(processor: &mut Processor, flight: SyntheticFlight, seconds: f64) -> Status
  ```
  ```rust
  #[test] fn no_thermal_info_on_the_ground()
      // Segment::on_ground(60, 0) → status.thermal None; and None again after the landing
      // of a flight that circled (pattern of launch_and_landing)
  #[test] fn the_circle_view_appears_while_circling_and_advises_towards_the_core()
      // at 100 s: thermal.view Some, circling, advice "shift", shift bearing 90° ± 25°,
      // dots between 15 and 25, all finite; the same with wind 4 m/s
  #[test] fn the_advice_holds_for_every_damping()
      // damping_s 0.0, 0.5, 2.0 → shift bearing 90° ± 25° at 100 s
  #[test] fn the_view_holds_and_then_the_tiles_come_back()
      // circling ends at 130 s: at 145 s view Some { circling: false, advice "none" };
      // at 165 s view None
  #[test] fn back_to_the_thermal_shows_after_leaving_and_ends_after_the_set_time()
      // at 145 s: back Some, distance_m > 50, mean_climb_mps > 0.5, thermals.len() == 1;
      // with thermal_return_min 2.0 and a 200 s glide after the thermal: back None at 130+125 s,
      // thermals still has the point; with thermal_return_min 0.0: back always None
  #[test] fn the_thermal_point_drifts_with_the_wind()
      // wind 4 m/s: thermals[0] moves east by 4 m/s ± 0.5 between 150 s and 200 s
  #[test] fn switching_the_assistant_off_and_on_starts_from_nothing()      // Review Focus 4
      // at 100 s set_settings(assistant_enabled false) → thermal None;
      // on again → Some with view None, thermals empty, no dots from before
  #[test] fn a_second_flight_starts_without_the_thermals_of_the_first()    // Review Focus 5
      // thermal flight, landing, on_ground 60 s, takeoff again (pattern of
      // top_landing_and_relaunch_give_two_flights) → thermals empty, back None
  #[test] fn the_wind_estimate_is_unchanged_by_the_assistant()
      // status.wind of thermal_flight(4.0) at 120 s equals the one with assistant_enabled false
  ```
- [ ] **Step 2:** `cargo test -p vario-engine thermal` → schlägt fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** alle fünf Prüfbefehle aus „Global Constraints“ → grün.
- [ ] **Step 5: Commit** `Feed the thermal assistant in the engine and report it in the status`

---

### Task 6: Rechenbares der Oberfläche (`logic.js`)

**Files:**
- Modify: `apps/sky/ui/logic.js`
- Test: `apps/sky/ui/tests/logic.test.js`

**Interfaces:**
- Consumes: `status.thermal` (Form aus Aufgabe 5, camelCase).
- Produces (alle in `SkyLogic`):
  - `assistLine(state)` nimmt zusätzlich `state.thermal`. Neue Ränge nach „hint“, vor „landing“:
    - `thermal.view?.circling` und `advice === "shift"` → `{ kind: "thermal", text: "Verlagern", button: null, arrowDeg }`, `arrowDeg` = Richtung des Versatzes (aus `shiftEastM`, `shiftNorthM`) relativ zu `view.headingDeg`, gerundet.
    - … `advice === "centred"` → `text: "Zentriert · Ø +1,4"` (`meanClimbMps`, eine Nachkommastelle, Komma, Vorzeichen `+`/`−`), kein Pfeil.
    - … `advice === "none"` → `{ kind: "thermal", text: "", arrowDeg: null }`.
    - sonst `thermal.back` → `{ kind: "back", text: "Bart +1,8 · 240 m", arrowDeg }`, Pfeil relativ zu `fix.courseDeg` wie beim Landepunkt (ohne Kurs kein Pfeil), Entfernung mit `distanceText`.
  - `circlePicture(view, size, shownRadiusM)` → `{ dots: [{ x, y, r, hollow }], arrow: { x1, y1, x2, y2 } | null, own: { x, y, } | null }` in Pixeln eines Quadrats `size`: Mitte = Kreismitte, gedreht, so dass `headingDeg` nach oben zeigt; Maßstab `(size/2 − 0.09·size) / max(shownRadiusM, 10)`; Punktradius `size · (0.015 + 0.0125 · clamp(climb, 0, 4))`, bei `climb <= 0` hohl mit `size · 0.015`; `arrow` nur bei `advice === "shift"` (von der Mitte zum Versatz); `own` `null`, wenn außerhalb des Quadrats. Nie `NaN`: leere Punkte oder Radius 0 geben `dots: []`, `arrow: null`.
  - `smoothRadius(previous, next)` → `next`, wenn `previous` `null` ist, sonst `previous + 0.1 · (next − previous)`.
  - `rowValues` liefert zusätzlich `assistant`: `"Ein"` oder `"Aus"`.
  - `resetPage("assistant", settings, defaults)` setzt nur `assistantEnabled`, `circleViewHoldS`, `thermalReturnMin` zurück; `resetPage("vario" | "takeoff", …)` lässt die drei unberührt.

- [ ] **Step 1: Failing tests** in `logic.test.js`:
  ```js
  test("the assist line advises a shift relative to the heading", () => {
    const view = { circling: true, headingDeg: 0, advice: "shift", shiftEastM: 10, shiftNorthM: 10, meanClimbMps: 1.4 };
    assert.deepEqual(L.assistLine({ thermal: { view, back: null } }),
      { kind: "thermal", text: "Verlagern", button: null, arrowDeg: 45 });
    assert.equal(L.assistLine({ thermal: { view: { ...view, headingDeg: 90 }, back: null } }).arrowDeg, 315);
  });
  test("centred shows the mean climb, no advice shows nothing", () => {
    // advice "centred", meanClimbMps 1.44 → "Zentriert · Ø +1,4", arrowDeg null
    // meanClimbMps -0.26 → "Zentriert · Ø −0,3"
    // advice "none" → kind "thermal", text ""
  });
  test("during the hold time the line goes back to the thermal, then the landing point", () => {
    // view { circling: false }, back { latitudeDeg: 47.002, longitudeDeg: 11, distanceM: 238, meanClimbMps: 1.84 },
    // fix { latitudeDeg: 47, longitudeDeg: 11, courseDeg: 90 } →
    //   { kind: "back", text: "Bart +1,8 · 240 m", button: null, arrowDeg: 270 }
    // without back but with landing → kind "landing"
  });
  test("permission, interruption and the location hint still come first", () => { /* each beats a circling view */ });
  test("a missing thermal changes nothing", () => { /* thermal null and undefined: the existing expectations */ });
  test("the picture turns the heading up and scales to the radius", () => {
    // size 200, radius 25, heading 90: a dot 25 m east of the centre lies straight above
    // the middle: x 100 ± 0.01, y 100 − 25·(82/25) = 18 ± 0.01
    // climb 2 → r 8; climb 9 → r 13; climb −1 → hollow, r 3
    // (still heading 90) shift 10 m east → arrow from (100,100) to (100, 67.2)
  });
  test("own position outside the picture is left out", () => { /* ownEastM 500 → own null */ });
  test("an empty or degenerate view draws nothing and no NaN", () => {
    // dots [], radiusM 0 → { dots: [], arrow: null, own: … }; every number Number.isFinite
  });
  test("the radius follows gently", () => { /* smoothRadius(null, 30) 30; smoothRadius(20, 30) 21 */ });
  test("the overview row and the defaults of the assistant page", () => { /* rowValues, resetPage as above */ });
  ```
  Jede Kommentarzeile wird zu `assert`-Zeilen mit genau diesen Werten.
- [ ] **Step 2:** `node --test apps/sky/ui/tests/*.test.js` → die neuen schlagen fehl.
- [ ] **Step 3: Umsetzen**; neue Namen in die Rückgabe von `SkyLogic` aufnehmen.
- [ ] **Step 4:** `node --test apps/sky/ui/tests/*.test.js` → grün.
- [ ] **Step 5: Commit** `Work out the assist line and the circle picture of the thermal assistant`

---

### Task 7: Kreisbild und Unterseite „Thermikassistent“

**Files:**
- Modify: `apps/sky/ui/index.html`, `apps/sky/ui/style.css`, `apps/sky/ui/app.js`

**Interfaces:**
- Consumes: Aufgabe 6; Einstellungen `assistantEnabled`, `circleViewHoldS`, `thermalReturnMin` über das vorhandene `applySettings`.
- Produces: Elemente `#circle-view` (SVG), `.tiles.circling`, Unterseite `sub-assistant`, Zeile `settings-assistant` mit `settings-assistant-value`; `renderThermal(thermal)` in `app.js`; globale `lastThermal` (für `showAssist` und den Selbsttest).

**Festlegungen:**
- `index.html`: `<svg id="circle-view" hidden>` zwischen `#assist` und `.tiles`. Den Kommentar über `#assist` anpassen (der Assistent ist da).
- Sichtbar, wenn `thermal?.view` nicht `null` ist: `#circle-view` ohne `hidden`, `.tiles` bekommt die Klasse `circling`. `.tiles.circling` zeigt nur Höhe und Wind in zwei Spalten; Tempo, Kurs und Gleitzahl sind ausgeblendet (ihre Elemente bleiben im DOM, `render` schreibt weiter hinein).
- Das Bild ist quadratisch, so breit wie die Seite, und füllt den Platz zwischen Assistenzzeile und den zwei Kacheln; bei 375 × 667 px bleiben Steigwert, Zeile, Bild und beide Kacheln ohne Scrollen sichtbar (das Bild wird dann durch die Höhe begrenzt und mittig gesetzt).
- Gezeichnet aus `SkyLogic.circlePicture(view, 200, shownRadius)` in `viewBox="0 0 200 200"`: gefüllte Kreise `fill: var(--ink)`, hohle mit `stroke: var(--ink)` und `fill: var(--paper)`, Pfeil als Linie mit Spitze (Strichstärke 5), eigener Ort als nach oben zeigendes Dreieck (`fill: var(--paper)`, `stroke: var(--ink)`), Punkt in der Mitte. `shownRadius` über `SkyLogic.smoothRadius`, zurück auf `null`, wenn das Bild verschwindet. Nur neu zeichnen, wenn sich der Inhalt geändert hat (Muster von `showAssist`: `dataset.shown`).
- `showAssist` gibt `thermal: lastThermal` an `assistLine` weiter. `#assist-arrow` zeigt bei `kind` `thermal` und `back` wie beim Landepunkt.
- Einstellungen: Der Assistent gehört zum Fliegen, nicht zur Karte. Die Zeile steht in der Gruppe mit „Vario“, „Luftraumwarnung“, „Start und Landung“ als letzte, Titel **„Thermikassistent“**, Wert aus `rowValues`; `SETTINGS_PAGES` bekommt `"assistant"` nach `"takeoff"`. Unterseite `sub-assistant` im Aufbau von `sub-takeoff`:
  - Knopf `set-assistant`: „Thermikassistent: an“ / „Thermikassistent: aus“ (Muster `set-tone-after-takeoff`)
  - `label` „Kreisansicht bleibt“ + `select#set-circle-hold`: „10 s“, „20 s“, „30 s“, „60 s“
  - `label` „Zurück zum Bart“ + `select#set-thermal-return`: „Aus“, „2 min“, „5 min“, „10 min“
  - Erklärung darunter: „Beim Kreisen zeigt Sky den letzten Kreis: große Punkte sind starkes Steigen, der Pfeil zeigt, wohin der Kreis verlagert werden sollte. Nur eine Hilfe neben dem, was du spürst und hörst.“
  - `reset-assistant` „Standardwerte“ (`SkyLogic.resetPage("assistant", …)`), Meldungen in `assistant-message`.
- Icon der Zeile: ein vorhandenes `data-icon` wiederverwenden, das passt (z. B. das der Thermikkarte), kein neues Bild.

- [ ] **Step 1:** HTML, CSS und `app.js` nach den Festlegungen ändern.
- [ ] **Step 2: Im laufenden Programm ansehen.** `cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=150 target/debug/vario-app` läuft durch (Exit 0, `script errors: []`). Der Bart im Desktop-Flug kommt erst in Aufgabe 9; hier genügt, dass beim Kreisen des vorhandenen Flugs das Bild erscheint (gleichmäßiges Steigen → „Zentriert“). Zusätzlich ein Bild der Seite mit Platzhalterdaten in Chromium (hell und dunkel, 375 × 667) ansehen, wie in Meilenstein 2 der UI-Runde beschrieben (`apps/sky/CLAUDE.md`).
- [ ] **Step 3:** `node --test apps/sky/ui/tests/*.test.js` und `cargo test -p vario-app` → grün.
- [ ] **Step 4: Commit** `Show the circle picture and the settings page of the thermal assistant`

---

### Task 8: Bärte auf der Karte

**Files:**
- Modify: `apps/sky/ui/map.js`, `apps/sky/ui/app.js`

**Interfaces:**
- Consumes: `status.thermal.thermals` (`[{ latitudeDeg, longitudeDeg, meanClimbMps, ageS }]`).
- Produces: `FlightMap.setThermals(points)` (leeres Feld oder `null` leert), `FlightMap.thermalPointCount()`.

**Festlegungen:** eigene GeoJSON-Quelle `flight-thermals` nach dem Muster des Landepunkts (`LANDING_SOURCE`, `addLandingLayer`, Wiederanlegen nach Stilwechsel). Je Bart ein Kreis (Radius 9 px, `--ink`-Farbe der Karte wie das Landekreuz, weißer Rand) und darüber die Zahl „+1,8“ (Komma, Vorzeichen). Deckkraft `max(0.25, 1 − ageS / 1800)` als Eigenschaft je Punkt. Unabhängig vom Knopf „Thermik“. Die Ebene liegt unter Track und Landekreuz. `app.js` ruft `setThermals` in `render` mit `status?.thermal?.thermals ?? []`; nur setzen, wenn sich etwas geändert hat (Alter auf 10 s gerundet vergleichen, sonst wird fünfmal je Sekunde neu gesetzt).

- [ ] **Step 1:** Umsetzen.
- [ ] **Step 2:** Selbsttest wie in Aufgabe 7, Step 2 → Exit 0, `script errors: []`.
- [ ] **Step 3: Commit** `Show the thermals of the flight on the map`

---

### Task 9: Bart im Desktop-Flug, Selbsttest, Doku, Übergabe

**Files:**
- Modify: `apps/sky/src-tauri/src/sim.rs`, `apps/sky/src-tauri/src/smoke.rs`, `apps/sky/ui/app.js` (Sammelstelle für den Selbsttest, oben bei „Collected for the smoke test“)
- Modify: `docs/ALGORITHMEN.md`, `apps/sky/CLAUDE.md`
- Create: `docs/superpowers/plans/2026-12-18-uebergabe-thermikassistent-mac.md`

**Festlegungen:**
- `long_flight()`: Der erste Bart (`Segment::circling(200.0, 2.5, 20.0)`, beginnt nach 20 s am Boden und 30 s Gleiten nach Osten) bekommt ein Steigfeld, dessen Kern 20 m östlich der Kreismitte liegt (Luftmassen-System: Kreismitte Nord −25,46 m, Ost 300 m → Kern Nord −25,46, Ost 320), `peak_mps: 2.0`, `radius_m: 50.0`. Das Grundsteigen dieses Segments so senken, dass die Höhe am Ende des Segments dieselbe ist wie heute; alles danach bleibt unverändert, damit der Flug weiter dort aufsetzt, wo das Gelände ist.
- Neuer Test in `sim.rs`:
  ```rust
  #[test]
  fn the_long_flight_still_ends_on_the_ground_it_was_made_for() {
      let flight = long_flight();
      // 1 m above the ground of 719.6 m at the touchdown (see long_flight).
      assert!((flight.state_at(flight.duration_s()).altitude_m - 720.6).abs() < 0.3);
  }
  ```
  Erst gegen den heutigen `long_flight()` laufen lassen. Weicht die heutige Endhöhe von 720,6 m ab, gilt der gemessene heutige Wert als Erwartung (im Kommentar begründen). Dann den Bart einbauen.
- Selbsttest: `app.js` sammelt während des Flugs, was gesehen wurde (`thermalSeen = { view, shift, centred, hold, back, tilesHidden, mapPoints }`, je `true`/Zahl, gesetzt in `renderThermal`/`render`). Der Bericht bekommt die Zeile
  `thermal: view <ja/nein> | shift <ja/nein> | hold <ja/nein> | back <ja/nein> | tiles hidden <ja/nein> | map points <n> | circle svg dots <n>`
  und der Lauf schlägt fehl (Exit 1), wenn bei `VARIO_SMOKE_RUN_S >= 150` `view`, `shift` oder `tiles hidden` fehlen, und bei `>= 300` zusätzlich `hold`, `back` oder `map points >= 1`. `check_instruments` prüft zusätzlich mit gesetztem `lastThermal` die Zeilen „Verlagern“, „Zentriert · Ø +1,4“ und „Bart +1,8 · 240 m“ und dass `#assist` dabei 56 px hoch bleibt; `check_settings` öffnet „Thermikassistent“, schaltet aus und ein und stellt die Vorgaben wieder her.
- `docs/ALGORITHMEN.md`: neuer Abschnitt „12. Thermikassistent (`flight-core`, Module `thermal`, `thermal_memory`)“: Kreiszustand mit Pausen, Fenster, Windversatz, Verzug, Schwerpunkt, „Zentriert“, Bärte und ihr Versatz, alle Konstanten mit Wert und Grund, und was nur im Simulator geprüft ist.
- `apps/sky/CLAUDE.md`: neue Zeile in der Stand-Tabelle; der Absatz zur Assistenzzeile (um Zeile 249) mit der neuen Rangfolge und dem Kreisbild; Selbsttest-Aufrufe mit `VARIO_SMOKE_RUN_S=150` und `=300`.
- Übergabe (Deutsch, im Aufbau der vorhandenen Übergaben, z. B. `docs/superpowers/plans/2026-12-07-uebergabe-ui-sky-mac.md`): Build auf dem Mac, Selbsttest dort, Prüfliste am iPhone (Unterseite, Kreisbild im simulierten Flug hell/dunkel, Ablesbarkeit im Cockpit und auf dem Oberschenkel, Karte), Prüfliste für den ersten Thermikflug (stimmt die Richtung, springt etwas, sind 20 s und 5 min passend, stört der Wechsel der Kacheln).

- [ ] **Step 1:** Test für `long_flight` schreiben, gegen den heutigen Flug grün sehen (`cargo test -p vario-app long_flight`).
- [ ] **Step 2:** Bart einbauen, Grundsteigen abstimmen, Test wieder grün.
- [ ] **Step 3:** Sammelstelle und Selbsttest-Prüfungen einbauen.
- [ ] **Step 4:** Läufe:
  ```
  cargo build -p vario-app
  HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=150 target/debug/vario-app
  HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=300 target/debug/vario-app
  HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_DARK=1 VARIO_SMOKE_RUN_S=150 target/debug/vario-app
  HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=450 target/debug/vario-app
  ```
  Erwartet: jeweils Exit 0; bei 150 `view ja | shift ja | … | tiles hidden ja`; bei 300 zusätzlich `hold ja | back ja | map points 1` oder mehr; bei 450 sind Start und Landung wie vorher erkannt (`takeoff detected: yes`, Flugphase gelandet) und `glide/wind/landing` unverändert plausibel.
- [ ] **Step 5:** Doku und Übergabe schreiben; alle fünf Prüfbefehle aus „Global Constraints“ → grün.
- [ ] **Step 6: Commit** `Put a thermal into the desktop flight, check the assistant in the smoke test, document it`
