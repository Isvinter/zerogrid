# Übergabe Trail: Energie in der Statistik (Meilenstein 3), an den Mac

Stand: 2026-12-21 · Branch `feature/energieverbrauch-statistik` (von `main` ab `50a356fe`, Meilenstein 1 und 2 sind
darin) · Plan `docs/superpowers/plans/2026-12-21-energieverbrauch-meilenstein-3-statistik.md` · Entwurf
`docs/superpowers/specs/2026-12-20-energieverbrauch-design.md`

**Reihenfolge:** Jetzt folgen Mac-Bau und Gerätetest, erst danach der Merge. Der Branch ist nicht gepusht; das
geschieht erst mit dem Okay des Nutzers.

**Wichtig: Der Swift-Code wurde unter Linux geschrieben und nie gebaut.** Kein XCTest und kein UI-Test lief, keine
Seite wurde angesehen. Unter Linux gab es nur `swiftc -parse` und einen Wegwerf-Lauf der reinen Textfunktionen
(`StatsTexts`, `EnergyTexts`) gegen Attrappen der Typen des Kerns. Übersetzungsfehler beheben und jede Korrektur
notieren (Datei, Zeile, was geändert wurde).

**Der Kern und seine Schnittstelle zu Swift haben sich geändert.** Deshalb zuerst `apps/trail/scripts/build-core.sh`,
dann `apps/trail/scripts/test.sh`.

**Kein neues Schema, kein Server.** Schema (17), `SYNC_LEVEL` (7) und Abschnittsregeln (Version 2) bleiben;
`git diff --stat 7c831c85..HEAD -- crates/core-storage crates/core-track apps/server` ist leer. Keine Zahl wird
gespeichert oder abgeglichen. Base und Sky: Base muss neu gebaut werden (Statistik), Sky nicht.

## Geprüft unter Linux

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all --check` | ohne Befund |
| `cargo clippy --workspace --all-targets -- -D warnings` | ohne Befund |
| `cargo test --workspace` | Workspace-Lauf: 3428 bestanden, 0 gescheitert, 4 übersprungen; der neue Test `debug_shows_no_energy` (`crates/core-ffi/tests/stats.rs`) lief danach einzeln und bestand (9 von 9 in dieser Datei) |
| `node --test apps/base/ui/tests/*.test.mjs` | 158 bestanden, 0 gescheitert |
| `(cd apps/base/ui && pnpm build)` | gebaut (nur die Warnung zur Größe des Pakets) |
| Selbsttest `OUTDOOR_SELFTEST_STATS='fixtures/tours/zugspitze-mini.zip;fixtures/flights'` (frischer `mktemp -d`) | `"ok": true`, alle 20 Bedingungen wahr, u. a. `energy_with_body`, `energy_without_body`, `metric_energy`, `account_change_resets` |
| Selbsttest `OUTDOOR_SELFTEST_BODY=fixtures/tours/zugspitze-mini.zip` (frischer `mktemp -d`) | `"ok": true`, alle 15 Bedingungen wahr, u. a. `stats_changed_rereads`, `later_weight_leaves_tour` |
| `swiftc -parse` über alle Swift-Dateien von Trail | ohne Ausgabe |
| Android | nicht berührt (Meilenstein 5, nur auf Wunsch) |

`swiftc -parse` findet Syntaxfehler, aber keine Typfehler und keine falschen Namen; das ersetzt Xcode nicht. Der
Selbsttest „ohne N Touren“ ist nur als Einheitstest abgedeckt (im Fixture fehlt kein Wert).

## Was neu ist

- **Kern:** `core-stats` summiert die Energie je Zeitraum, Sportart und Balken (ungerundet, gerundet wird die Summe;
  `Metric::Energy` ordnet auch die Sportarten); `core-app` liefert den Wert je Abschnitt aus Bausteinen,
  Körperdaten und Zusatzgewicht (nur `readable_tracks`, `segment_counts`, `body`, nie Punkte) und `body` (gibt es
  vollständige Körperdaten) in `TourStatisticsView`. Energie zählt nicht in Rekorden und Meilensteinen. Die Typen mit
  Energiefeldern haben ein eigenes `Debug` ohne kcal.
- **Schnittstelle (Swift):** `StatsSums.energyKcal: Double?`, `StatsSums.energyMissing: UInt32`,
  `StatsSport.energyKcal: Double?`, `StatsBar.energyKcal: Double` (0 = nichts), `TourStats.body: Bool`; Messgröße
  `"energy"`.
- **Base:** Kachel „Energie“ bei den Summen, Messgröße „Energie“, kcal je Sportart-Zeile, Statistik liest bei
  `body:changed` neu.
- **Trail:** `StatsMetric.energy` (vier Segmente), `StatsTexts` für Kachel, Hinweise, Balken- und Sprechtext,
  fünfte Kachel in der dritten Zeile, kcal in den Sportart-Zeilen; `EnergyTexts.leastKcal` ist jetzt `internal`.
  Bezeichner mit `accessibilityIdentifier`, keiner trägt einen Wert.

## Zusätzlich beim Mac-Bau prüfen (Swift nie gebaut)

- Die Kachel „Energie“ ist halb breit; ihre Zeile „zusätzlich zum Grundumsatz“ hat `lineLimit(1)` und kann
  abgeschnitten werden (auch bei großer Schrift). Dann Zeilenumbruch erlauben oder kürzen.
- Die vier Segmente der Messgröße müssen in die Breite passen (kleinstes iPhone, große Schrift).
- `StatsUITests`: Der Tipp auf das Segment der Messgröße liegt jetzt eine Kachelzeile tiefer (kleines Gerät,
  Simulator); Koordinaten bzw. Suche prüfen.
- `StatsPeriodsTests`: Liste der Messgrößen ist auf vier erweitert.

## Prüfliste auf dem Gerät und in Base

Vorher: Körperdaten sind eingetragen und abgeglichen (Meilenstein 1 und 2). Nach jedem Punkt „grün“ oder den
Befund notieren.

1. Base, Statistik, „Gesamt“: Kachel „Energie“ mit „ca. … kcal“ und „zusätzlich zum Grundumsatz“; die Zahl ist
   plausibel zur Summe einiger Touren (ihre „Energie“ an der Tour addieren).
2. Base: Jahr wählen, Vorjahreszeile unter der Kachel; „ohne N Touren“, wenn Longboard-Touren darin liegen.
3. Base: Messgröße „Energie“: Balken und Reihenfolge der Sportarten folgen der Energie; kcal in jeder
   Sportart-Zeile mit Wert.
4. Base: Zusatzgewicht an einer Tour ändern → die Statistik ändert sich nach erneutem Öffnen der Seite.
5. iPhone, Statistik: dieselben Zahlen wie in Base (gleicher Zeitraum).
6. iPhone: fünfte Kachel allein in der dritten Zeile, nichts abgeschnitten; vier Segmente der Messgröße passen in
   die Breite.
7. iPhone: Messgröße „Energie“, Achse in kcal, VoiceOver-Wert eines Balkens „ca. … kcal“.
8. Abgemeldet bzw. mit einem Konto ohne Körperdaten: „–“ und „Körperdaten fehlen“.
9. `Console.app` beim Öffnen der Statistik: kein Eintrag nennt kcal.
10. Messgröße „Energie“ wählen, auf „Flüge“ und zurück wechseln, danach abmelden und mit einem anderen Konto
    anmelden: keine Energie des alten Kontos bleibt stehen, die Messgröße der Touren bleibt gültig.
11. Statistikseite auf dem iPhone offen, in Base Körperdaten speichern, abgleichen → die Kachel zeigt kcal, ohne die Seite zu verlassen.

Nach dem Gerätetest: pushen, PR, Merge nur mit dem Okay des Nutzers.
