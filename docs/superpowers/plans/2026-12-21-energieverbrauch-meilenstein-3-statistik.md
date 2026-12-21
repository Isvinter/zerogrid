# Energieverbrauch, Meilenstein 3: Statistik (Base und Trail) – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Die Statistik der Touren zeigt in Base und Trail die Energie: als fünfte Kachel, als vierte Messgröße im Balkendiagramm (auch für die Reihenfolge der Sportarten) und je Sportart.

**Architecture:** `core-stats` bleibt rein: Es bekommt je Abschnitt die fertige Netto-Energie in kcal von `core-app` und summiert sie wie Distanz und Aufstieg. `core-app` setzt die Zahl aus den gespeicherten Bausteinen, den Körperdaten (einmal je Aufruf gelesen) und dem Zusatzgewicht der Tour mit `core_track::tour_energy` zusammen – dieselbe Funktion wie an der Tour, ohne Punkte. `core-ffi` und Base reichen die neuen Felder durch; die Oberflächen formatieren nur.

**Tech Stack:** Rust (`core-stats`, `core-app`, `core-ffi`, UniFFI, Tauri), TypeScript (Base, `node --test`, Selbsttest im Fenster), Swift / SwiftUI (iOS 16.4, XCTest, XCUITest).

**Spec:** `docs/superpowers/specs/2026-12-20-energieverbrauch-design.md` (Abschnitte „Statistik (Trail und Base, Reiter ‚Touren‘)“, „Vom Baustein zur Zahl“, „Was auf keinen Fall passieren darf“, Entscheidungen 10 und 16)

## Global Constraints

- Branch `feature/energieverbrauch-statistik` ab `main` (50a356fe). Pushen, PR und Merge erst nach Mac-Bau und Gerätetest und nach Rückfrage beim Nutzer.
- Datenbankschema (17), `SYNC_LEVEL` (7), Abschnittsregeln (Version 2), Formeln, Server und Abgleich bleiben unverändert. Keine Zahl wird gespeichert oder abgeglichen.
- „Die Statistikseite liest beim Öffnen Trackpunkte“ darf nicht passieren: nur `readable_tracks`, `segment_counts` und `body` lesen, nie Punkte oder Segmente.
- Energie zählt nicht in Rekorden und Meilensteinen (Entscheidung 10). Übernommene Touren zählen nur mit `counts` (Entscheidung 16, schon so in `counted_tours`) und dann mit den eigenen Körperdaten.
- Hauptzahl ist netto (ohne Grundumsatz). Jede angezeigte Zahl trägt „ca.“ und ist vom Kern mit `core_track::round_kcal` gerundet; unter 10 kcal heißt „unter 10 kcal“, nie „ca. 0 kcal“. Keine Angabe ist „–“, nie 0.
- kcal-Werte erscheinen in keinem Protokoll und keiner `Debug`-Ausgabe: Typen mit Energiefeldern (`Sums`, `SportRow`, `Bar`, `StatsSums`, `StatsSport`, `StatsBar`) bekommen ein von Hand geschriebenes `Debug`, das die Energiefelder auslässt (`finish_non_exhaustive`).
- Texte Deutsch, wörtlich wie unten; vorhandene Schlüssel `energy.*` in `apps/base/ui/src/i18n/de.ts` wiederverwenden. Code, Kommentare und Commits Englisch. Trail: Bausteine aus `Design/`, jedes neue Element mit `accessibilityIdentifier`, keiner davon enthält einen Wert.
- Kein `unwrap`, `expect`, `panic` außerhalb von Tests. Vor jedem Commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` grün.
- Unter Linux ist für Swift nur Parse möglich: `find apps/trail -name '*.swift' -not -path '*/build/*' -print0 | xargs -0 swiftc -parse`, erwartet: keine Ausgabe. Nie behaupten, ein XCTest sei gelaufen.
- Base nie ohne eigene Datenordner starten (`OUTDOOR_DATA_DIR`, `OUTDOOR_DATA` auf ein `mktemp -d`); ein laufendes Base des Nutzers nicht anfassen.
- Die unversionierte Datei `zerogrid-server` nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen.
- Commits enden mit `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. Keine Körperdaten (oder unlesbare, oder unvollständige) → Kachel „–“ mit „Körperdaten fehlen“, Balken der Energie alle 0, keine kcal in den Sportart-Zeilen; nie „ca. 0 kcal“ (Task 2, 4, 5).
2. Zeitraum mit einer Longboard-Tour, einer Radtour ohne Zeiten (keine Bausteine) und einer Wanderung → Kachel zeigt die Wanderung und „ohne 2 Touren“; eine gemischte Tour (Wandern + Longboard) zählt ihren Wander-Anteil und als „ohne“ (Task 1, 2).
3. Eine einzelne Tour: die Kachel bei „Gesamt“ zeigt dieselbe Zahl wie „Energie“ an der Tour selbst (gleiche Funktion, gleiche Rundung) – auch mit Zusatzgewicht und nach einer Gewichtsänderung, die die alte Tour nicht verändert (Task 2).
4. Übernommene Tour, die nicht zählt → weder in der Summe noch in „ohne N Touren“; schaltet man „zählt“ ein, zählt sie mit den eigenen Körperdaten (Task 2).
5. Messgröße „Energie“ gewählt, dann Wechsel auf „Flüge“ und zurück, Abmelden oder Kontowechsel → keine Energie eines anderen Kontos bleibt stehen, die Messgröße der Touren bleibt gültig (Task 4, Selbsttest; Trail Task 5 über `StatsController`-Test).

## File Structure

- `crates/core-stats/src/tours.rs`, `query.rs`: Energie in `TourInput`, `Sums`, `SportRow`, `Bar`; `Metric::Energy`.
- `crates/core-app/src/statistics.rs`, `energy.rs`: Zusammensetzen der Zahl je Abschnitt; `TourStatisticsView.body`.
- `crates/core-ffi/src/stats.rs`: neue Felder, Messgröße „energy“.
- `apps/base/src-tauri/src/stats.rs`: Formtest der Antwort.
- `apps/base/ui/src/api.ts`, `body-logic.ts`, `stats-view.ts`, `i18n/de.ts`, `stats-selftest.ts`; `apps/base/ui/tests/body-logic.test.mjs`.
- `apps/trail/ZeroGridTrail/Stats/StatsPeriods.swift`, `StatsTexts.swift`, `StatsView.swift`, `StatsChart.swift` (falls die Achse es braucht); Tests `ZeroGridTrailTests/StatsTextsTests.swift`, `StatsControllerTests.swift`, `ZeroGridTrailUITests/StatsUITests.swift`.
- `docs/BASE.md`, `docs/TRAIL-IOS.md`, `docs/ENTWICKELN.md`, `docs/ALGORITHMEN.md` (Abschnitt 14, ein Absatz).

---

### Task 1: `core-stats` – Energie summieren

**Files:**
- Modify: `crates/core-stats/src/tours.rs`, `crates/core-stats/src/query.rs`
- Test: `crates/core-stats/tests/tours.rs`

**Interfaces:**
- Produces:
  - `TourInput { …, pub energy_kcal: Vec<Option<f64>> }` – netto, ungerundet, je Abschnitt in der Reihenfolge von `sections`; ein fehlender Eintrag (Vektor kürzer) zählt als `None`. Rasten werden für Energie nicht gelesen.
  - `Sums { …, pub energy_kcal: Option<f64>, pub energy_missing: u32 }` – `energy_kcal` gerundet mit `round_kcal`, `None`, wenn kein gezählter Abschnitt einen Wert hat; `energy_missing` = Touren, die in `sums.tours` dieses Zeitraums zählen und einen gesunden Nicht-Rast-Abschnitt ohne Wert haben.
  - `SportRow { …, pub energy_kcal: Option<f64> }` (gerundet, `None` ohne Wert), `Bar { …, pub energy_kcal: f64 }` (ungerundet, 0 ohne Wert).
  - `Metric::Energy` (serde `"energy"`): Reihenfolge der Sportarten nach ungerundeter Energie, `None` wie 0; gerundet wird erst nach dem Sortieren.
  - Von Hand geschriebenes `Debug` für `Sums`, `SportRow`, `Bar` ohne die Energiefelder.

- [ ] **Step 1: Failing tests** in `crates/core-stats/tests/tours.rs` (Hilfen des Files erweitern: Abschnitt mit Energie):
  - `energy_sums_sections_in_the_period`: zwei Wanderungen im Zeitraum mit 123,4 und 456,7 kcal, eine davor mit 1000 → `sums.energy_kcal == Some(580.0)`, `previous.energy_kcal == Some(1000.0)`, `energy_missing == 0`.
  - `energy_none_when_no_section_has_a_value`: Tour mit `energy_kcal: vec![]` → `sums.energy_kcal == None`, `energy_missing == 1`, `sports[0].energy_kcal == None`, `bars[i].energy_kcal == 0.0`.
  - `energy_missing_counts_tours_not_sections`: Tour A Wandern (300) + Longboard (None), Tour B Longboard (None), Tour C Wandern (200) → `energy_kcal == Some(500.0)`, `energy_missing == 2`.
  - `rest_without_energy_is_not_missing`: Wandern (100), Rast (None) → `energy_missing == 0`.
  - `energy_metric_orders_sports`: Rad 50 km / 400 kcal, Wandern 10 km / 900 kcal, `Metric::Energy` → Wandern zuerst; `Metric::Distance` → Rad zuerst.
  - `energy_rounds_after_summing`: drei Abschnitte je 3,4 kcal → `Some(10.0)`; 1234 → `Some(1250.0)` (ab 1000 auf 50).
  - `energy_is_not_in_records_or_milestones`: Ergebnis von `records`/`milestones` gleich mit und ohne Energie in den Eingaben.
  - `debug_shows_no_energy`: `format!("{:?}", sums)` enthält weder „energy“ noch „580“.
- [ ] **Step 2:** `cargo test -p core-stats` – schlägt fehl (Felder fehlen).
- [ ] **Step 3:** Felder, `Metric::Energy`, Summen in `sums`, `bar`, `sports` und `Debug` einbauen. Ein Abschnitt trägt seinen Wert über den Index in `input.sections` (nicht über die gefilterten gesunden Abschnitte) – `Section` bekommt dazu `energy: Option<f64>`. Bestehende Tests nur um `energy_kcal: vec![]` ergänzen.
- [ ] **Step 4:** `cargo test --workspace` grün (`core-app`/`core-ffi` übersetzen mit `vec![]` bzw. den neuen Feldern; dort noch keine Logik).
- [ ] **Step 5: Commit** „Sum the energy of tour sections in the statistics and order sports by it“.

### Task 2: `core-app` – Energie je Abschnitt aus Bausteinen, Körperdaten und Zusatzgewicht

**Files:**
- Modify: `crates/core-app/src/statistics.rs`, `crates/core-app/src/energy.rs` (`complete_body` wird `pub(crate)`)
- Test: `crates/core-app/tests/statistics.rs` (Hilfen aus `crates/core-app/tests/energy.rs` – `fields`, `import`, `DAY_ONE` – übernehmen oder in ein gemeinsames Testmodul legen)

**Interfaces:**
- Consumes: Task 1; `core_track::{tour_energy, kcal}`; `energy::complete_body(&Storage) -> Result<Option<BodyProfile>, StorageError>`.
- Produces: `TourStatisticsView { statistics, waiting, pub body: bool }` – `body` = vollständige, lesbare Körperdaten liegen vor. `counted_tours` füllt `energy_kcal` mit `kcal(e.net_j)` aus `tour_energy(&sections, &profile, extra_load_g.unwrap_or(0)).sections`; ohne Körperdaten `vec![]`. Körperdaten einmal je Aufruf lesen.

- [ ] **Step 1: Failing tests:**
  - `statistics_energy_matches_the_tour`: Körperdaten 70 kg, eine Wanderung importiert, nachgerechnet; `tour_statistics` bei „Gesamt“ → `sums.energy_kcal == tour_energy(id).net_kcal`, `body == true`; mit Zusatzgewicht 8000 g gesetzt erneut gleich (und höher als vorher).
  - `statistics_without_body`: ohne Körperdaten → `sums.energy_kcal == None`, `energy_missing == 1`, `body == false`; mit unlesbaren Körperdaten (`UPDATE body_profiles SET json = 'not json'`) ebenso, kein Fehler.
  - `later_weight_does_not_change_old_tours`: Gewicht 70 ab `DAY_ONE`, Tour von `DAY_ONE`, dann Gewicht 90 ab einem späteren Tag → Summe unverändert.
  - `taken_over_tour_counts_only_when_counted`: übernommene Tour mit `counts == false` → weder Summe noch `energy_missing`; nach `set_track_counts(id, true)` Summe mit den eigenen Körperdaten.
  - `statistics_read_no_points`: nach dem Nachrechnen die Tabelle der Punkte leeren (`DELETE FROM track_points`) → `tour_statistics` liefert dieselbe Energie.
- [ ] **Step 2:** `cargo test -p core-app statistics` – schlägt fehl.
- [ ] **Step 3:** Umsetzen wie unter Interfaces.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5: Commit** „Give the statistics the energy of each section from its blocks, the body data and the extra load“.

### Task 3: Schnittstellen – `core-ffi` und die Antwort an Base

**Files:**
- Modify: `crates/core-ffi/src/stats.rs`, `apps/base/src-tauri/src/stats.rs` (nur Test)
- Test: `crates/core-ffi/tests/stats.rs`

**Interfaces:**
- Consumes: Task 1, 2.
- Produces (Swift sieht sie in camelCase):
  - `StatsSums { …, energy_kcal: Option<f64>, energy_missing: u32 }`, `StatsSport { …, energy_kcal: Option<f64> }`, `StatsBar { …, energy_kcal: f64 }`, `TourStats { …, body: bool }`; Messgröße `"energy"` in `metric()`.
  - Diese drei Records verlieren `Debug` aus dem `derive` und bekommen es von Hand ohne Energiefelder.
  - Base-JSON (aus `TourStatisticsView`, `flatten`): `sums.energy_kcal` (Zahl oder `null`), `sums.energy_missing`, `sports[].energy_kcal`, `bars[].energy_kcal`, `body`.

- [ ] **Step 1: Failing tests:** in `crates/core-ffi/tests/stats.rs` `energy_metric_is_known` (`metric: "energy"` → kein Fehler) und `tour_stats_carry_energy` (Tour ohne Körperdaten → `sums.energy_kcal == None`, `energy_missing == 1`, `body == false`); in `apps/base/src-tauri/src/stats.rs` den Formtest um `"metric": "energy"` → `Metric::Energy` und um einen `TourStatisticsView`, dessen JSON die Schlüssel oben hat, erweitern.
- [ ] **Step 2:** `cargo test -p core-ffi stats` und `cargo test -p zerogrid-base` – schlagen fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `cargo test --workspace` grün.
- [ ] **Step 5: Commit** „Pass the energy of the statistics to Base and Trail“.

### Task 4: Base – Kachel, Messgröße, Sportarten

**Files:**
- Modify: `apps/base/ui/src/api.ts`, `apps/base/ui/src/body-logic.ts`, `apps/base/ui/src/stats-view.ts`, `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/stats-selftest.ts`, `docs/BASE.md`, `docs/ENTWICKELN.md`
- Test: `apps/base/ui/tests/body-logic.test.mjs`

**Interfaces:**
- Consumes: Base-JSON aus Task 3.
- Produces in `body-logic.ts` (rein, `Words` wie dort):
  - `statsEnergyValue(kcal: number | null, words: Words): { value: string; unit: string }` – `null` → `{ value: "–", unit: "" }`; `< 10` → `{ value: "unter 10", unit: "kcal" }`; sonst `{ value: "ca. 12.400", unit: "kcal" }`.
  - `statsEnergyText(kcal: number | null, words: Words): string | null` – für Vorzeitraum, Sportart-Zeile und Balken: „ca. 1.200 kcal“, „unter 10 kcal“ (Schlüssel `energy.section`, `energy.below`); `null` ohne Wert.
  - `statsEnergyNotes(sums: TourSums, body: boolean, words: Words): string[]` – immer zuerst `energy.net` („zusätzlich zum Grundumsatz“); dann ohne Körperdaten `energy.no_body`, sonst bei `energy_missing > 0` „ohne 1 Tour“ / „ohne {count} Touren“.

- [ ] **Step 1: Failing tests** in `body-logic.test.mjs`: `statsEnergyValue(null)` → „–“/„“; `(4)` → „unter 10“/„kcal“; `(12400)` → „ca. 12.400“/„kcal“. `statsEnergyText(null) === null`, `(1200) === "ca. 1.200 kcal"`. `statsEnergyNotes`: `body=false` → `["zusätzlich zum Grundumsatz", "Körperdaten fehlen"]`; missing 1 → `[…, "ohne 1 Tour"]`; missing 3 → `[…, "ohne 3 Touren"]`; missing 0 → nur die erste Zeile.
- [ ] **Step 2:** `node --test apps/base/ui/tests/body-logic.test.mjs` – schlägt fehl.
- [ ] **Step 3:** Typen in `api.ts` (`StatsMetric` um `"energy"`, Felder aus Task 3), Funktionen in `body-logic.ts`, neue Schlüssel in `de.ts`: `statistics.metric.energy: "Energie"`, `statistics.tile.energy: "Energie"`, `statistics.energy.missing.one: "ohne 1 Tour"`, `statistics.energy.missing.many: "ohne {count} Touren"`. In `stats-view.ts`: `TOUR_METRICS` um `["energy", "statistics.metric.energy"]`; fünfte Kachel nach „Touren“ mit `statsEnergyValue`, Notizen `statsEnergyNotes` plus `previousNote` mit `statsEnergyText(...) ?? "–"`; `TOUR_BAR_VALUES.energy` (Wert `bar.energy_kcal`, Text `statsEnergyText` oder „–“); `SPORT_VALUES.energy` (`energy_kcal ?? 0`); Sportart-Zeile hängt „ · ca. 1.200 kcal“ an `statistics.sport.facts`, nur mit Wert. Prüfen, dass fünf Kacheln im Raster gut umbrechen (`style.css` nur, falls nötig).
- [ ] **Step 4:** `node --test apps/base/ui/tests/*.test.mjs` grün; `(cd apps/base/ui && pnpm build)` grün.
- [ ] **Step 5: Selbsttest erweitern** (`stats-selftest.ts`, echte Mausereignisse): die bestehenden Erwartungen auf vier Messgrößen der Touren anpassen (`meanwhile.metrics === 4`); neue Schritte:
  - `energy_without_body`: vor dem Eintragen Kachel „Energie“ = „–“ mit „Körperdaten fehlen“.
  - `energy_with_body`: Körperdaten über `api` speichern (Werte wie im Körperdaten-Selbsttest), `stats:changed` bzw. erneutes Laden abwarten → Kachel beginnt mit „ca.“ und hat Einheit „kcal“; bei „Gesamt“ gleich der Summe der „Energie“-Zeilen der Touren, wie die offene Ansicht sie zeigt (wie `listedDistances`).
  - `metric_energy`: Klick auf „Energie“ → mindestens ein gefüllter Balken, erste Sportart die mit der höchsten Energie.
  - `account_change_resets` bleibt grün und prüft zusätzlich, dass nach dem Zurücksetzen keine Kachel „Energie“ mit Zahl stehen bleibt.
  Lauf: `pnpm build` in `apps/base/ui`, dann `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_WHISPER=/nonexistent OUTDOOR_SELFTEST_STATS='fixtures/tours/zugspitze-mini.zip;fixtures/flights' cargo run --release -p zerogrid-base` → JSON mit `"ok": true`. Danach ebenso `OUTDOOR_SELFTEST_BODY=fixtures/tours/zugspitze-mini.zip` → weiter `ok`.
- [ ] **Step 6: Doku:** `docs/BASE.md` (Statistik: Kachel, Messgröße, Sportarten, was „ohne N Touren“ heißt, netto), `docs/ENTWICKELN.md` (Zeile `OUTDOOR_SELFTEST_STATS` um die neuen Schritte).
- [ ] **Step 7: Commit** „Show the energy in the statistics of Base“.

### Task 5: Trail – Kachel, Messgröße, Sportarten

**Files:**
- Modify: `apps/trail/ZeroGridTrail/Stats/StatsPeriods.swift`, `StatsTexts.swift`, `StatsView.swift`, `StatsChart.swift` (nur falls nötig), `docs/TRAIL-IOS.md`
- Test: `apps/trail/ZeroGridTrailTests/StatsTextsTests.swift`, `StatsControllerTests.swift` (Konstruktoren um die neuen Felder), `apps/trail/ZeroGridTrailUITests/StatsUITests.swift`

**Interfaces:**
- Consumes: FFI aus Task 3 (`energyKcal`, `energyMissing`, `body`); `EnergyTexts.number` und „unter 10 kcal“-Regel aus `Energy/EnergyTexts.swift`.
- Produces: `StatsMetric.energy` (Titel „Energie“, raw value `"energy"`); in `StatsTexts`: `energyValue(_ kcal: Double?) -> (String, String)`, `energyText(_ kcal: Double?) -> String?`, `energyNotes(_ sums: StatsSums, body: Bool) -> [String]` – gleiche Ergebnisse wie die Base-Funktionen aus Task 4; `barValue`/`chartValue`/`axisText`/`barText`/`sportValue` um `.energy` (Wert und Achse in kcal, Achse „1.200 kcal“); `sportFacts` hängt „ · ca. 1.200 kcal“ an, nur mit Wert.

- [ ] **Step 1: Tests schreiben** in `StatsTextsTests.swift`, dieselben Fälle wie Task 4 Step 1 plus: `sportFacts` mit und ohne Energie; `sportShare` bei `.energy`; `barText(.energy)` bei 0 → „–“. In `StatsControllerTests.swift` einen Fall: Messgröße `.energy` wählen, Konto wechseln (`reset`) → Messgröße zurück auf `.time`, `shown == nil`. In `StatsUITests.testStatisticsOfARecordedTour`: Kachel `stats-tile-energy` existiert; Segment `stats-metric-energy` antippbar.
- [ ] **Step 2:** Parse – schlägt fehl (Typen fehlen) bzw. Tests verweisen auf Fehlendes.
- [ ] **Step 3:** Umsetzen. Fünfte Kachel `StatsTile(label: "Energie", value: StatsTexts.energyValue(sums.energyKcal), notes: StatsTexts.energyNotes(sums, body: shown.body) + before { StatsTexts.energyText($0.energyKcal) ?? "–" }, identifier: "stats-tile-energy")` in einer dritten `GridRow` (allein, linke Spalte). Der Ausdruck `StatsMetric.allCases` nimmt `.energy` von selbst auf.
- [ ] **Step 4:** Parse ohne Ausgabe. Reine Funktionen von `StatsTexts`, die nur `Foundation` brauchen, in einem Wegwerf-Ordner mit `swiftc` übersetzen und mit einem kleinen `main.swift` gegen die Fälle aus Step 1 laufen lassen (nur, wenn ohne Umbau möglich; sonst in der Übergabe vermerken).
- [ ] **Step 5: Doku:** `docs/TRAIL-IOS.md`, Abschnitt „Energie“: Satz „Statistik folgt“ ersetzen durch Kachel, Messgröße, Sportarten, „ohne N Touren“.
- [ ] **Step 6: Commit** „Show the energy in the statistics of Trail“.

### Task 6: Gesamtprüfung und Übergabe an den Mac

**Files:**
- Create: `docs/superpowers/plans/<Datum>-uebergabe-energieverbrauch-statistik-mac.md`
- Modify: `docs/ALGORITHMEN.md` (Abschnitt 14: ein Absatz „In der Statistik“ – gleiche Funktion, Summe ungerundet, gerundet wird die Summe; „ohne N Touren“)

- [ ] **Step 1:** `cargo fmt --all --check`, Clippy, `cargo test --workspace`, `node --test apps/base/ui/tests/*.test.mjs`, `(cd apps/base/ui && pnpm build)`, beide Selbsttests aus Task 4, Parse; Ergebnisse mit Zahlen in die Übergabe.
- [ ] **Step 2:** `grep` über alle geänderten Dateien nach `eprintln!`, `println!`, `dbg!`, `console.log`, `print(`, `Logger`: kein Treffer gibt eine Energie aus. Jede Zeile von Review Focus einem Test zuordnen; Lücken schließen.
- [ ] **Step 3: Übergabe schreiben** nach dem Vorbild `docs/superpowers/plans/2026-12-21-uebergabe-energieverbrauch-trail-mac.md`: zuerst `apps/trail/scripts/build-core.sh`, dann `apps/trail/scripts/test.sh`; Swift nur unter Linux geschrieben; Schnittstellenänderungen (Felder aus Task 3); kein Schema, kein Server. Prüfliste:
  1. Base, Statistik, „Gesamt“: Kachel „Energie“ mit „ca. … kcal“ und „zusätzlich zum Grundumsatz“; Zahl plausibel zur Summe einiger Touren.
  2. Base: Jahr wählen, Vorjahreszeile unter der Kachel; „ohne N Touren“, wenn Longboard-Touren darin liegen.
  3. Base: Messgröße „Energie“: Balken und Reihenfolge der Sportarten folgen der Energie; kcal in jeder Sportart-Zeile mit Wert.
  4. Base: Zusatzgewicht an einer Tour ändern → Statistik ändert sich nach erneutem Öffnen der Seite.
  5. iPhone, Statistik: dieselben Zahlen wie in Base (gleicher Zeitraum).
  6. iPhone: fünfte Kachel allein in der dritten Zeile, nichts abgeschnitten; vier Segmente der Messgröße passen in die Breite.
  7. iPhone: Messgröße „Energie“, Achse in kcal, VoiceOver-Wert eines Balkens „ca. … kcal“.
  8. Abgemeldet bzw. mit einem Konto ohne Körperdaten: „–“ und „Körperdaten fehlen“.
  9. Console.app beim Öffnen der Statistik: kein Eintrag nennt kcal.
- [ ] **Step 4:** Anhalten und dem Nutzer zeigen. Kein Push, kein PR, kein Merge ohne seine Freigabe.

## Entscheidungen in diesem Plan, zum Gegenlesen

1. Die Kachel zeigt „ca. 12.400 kcal“ (ohne kJ, wie die Kacheln sonst eine Einheit haben) und darunter immer „zusätzlich zum Grundumsatz“, damit die Zahl in einer Bilanz nicht doppelt zählt.
2. Ohne Körperdaten steht „Körperdaten fehlen“ statt „ohne 37 Touren“ – reiner Text, kein Sprung zur Eingabe (in Base steht die Eingabe auf der Kontoseite bzw. in den Einstellungen).
3. „ohne N Touren“ zählt Touren (nicht Abschnitte) des Zeitraums, die einen Abschnitt ohne Wert haben – laut Entwurf auch Longboard und „Keine Angabe“. Wer viel Longboard fährt, sieht den Hinweis also oft; das ist ehrlich, aber im Gebrauch zu prüfen.
4. Touren, die noch berechnet werden („N Touren werden noch berechnet“), zählen nicht in „ohne N Touren“: Der vorhandene Hinweis darüber nennt sie schon.
5. Eine Sportart erscheint weiterhin nur mit Zeit, Distanz oder Höhenmetern; Energie allein schafft keine Zeile.
6. Die Statistik summiert ungerundete Abschnittswerte und rundet die Summe; für eine einzelne Tour ist das dieselbe Zahl wie an der Tour.
7. Nicht in diesem Meilenstein: Packlistengewicht (4), Android (5).
