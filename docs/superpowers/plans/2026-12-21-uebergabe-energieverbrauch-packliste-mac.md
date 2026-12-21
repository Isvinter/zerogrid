# Übergabe Trail: Packlistengewicht im Speichern-Dialog (Meilenstein 4), an den Mac

Stand: 2026-12-21 · Branch `feature/energieverbrauch-packliste` (von `main` ab `df8fd1bf`) · Plan
`docs/superpowers/plans/2026-12-21-energieverbrauch-meilenstein-4-packliste.md` · Entwurf
`docs/superpowers/specs/2026-12-21-energieverbrauch-meilenstein-4-packliste-design.md`

**Reihenfolge:** Jetzt folgen Mac-Bau und Gerätetest, erst danach der Merge. Gepusht wird der Branch erst mit
dem Okay des Nutzers.

**Wichtig: Der Swift-Code wurde unter Linux geschrieben und nie gebaut.** Kein XCTest und kein UI-Test lief, keine
Seite wurde angesehen. Unter Linux gab es nur `swiftc -parse` und einen Wegwerf-Lauf von `PackLoad` (mit
`BodyInput` und `PackTexts.missing`) gegen Attrappen der Typen des Kerns. Übersetzungsfehler beheben und jede
Korrektur notieren (Datei, Zeile, was geändert wurde).

**Nur Trail, kein Kern.** `git diff --stat df8fd1bf..HEAD -- crates apps/base apps/server apps/sky apps/trail-android`
ist leer. Schema (17), `SYNC_LEVEL` (7), Abgleich und Schnittstelle zum Kern bleiben. `build-core.sh` ist nicht
nötig (schadet nicht); `apps/trail/scripts/test.sh` genügt. Neue Dateien nimmt XcodeGen über `project.yml` auf.

## Geprüft unter Linux

| Prüfung | Ergebnis |
|---|---|
| `swiftc -parse` über alle Swift-Dateien von Trail | ohne Ausgabe |
| Wegwerf-Lauf der fünf `PackLoadTests` gegen Attrappen | 5 von 5 bestanden |
| `RecordingControllerTests` (9 neue Tests) | nicht gelaufen (brauchen Combine und den Kern) |
| Diff außerhalb `apps/trail` und `docs` | leer |

## Was neu ist

- `Energy/PackLoad.swift`: Name und Gewicht der Packliste der geladenen Route (`loadedRouteId()` +
  `packList(route:)`, keine Liste ohne Gegenstände, jeder Lesefehler → keine), Summe und Texte.
- `RecordingController`: `packLoad` (gelesen beim Beenden, nur wenn nach dem Zusatzgewicht gefragt wird),
  `save(name:load:countPack:)` speichert `packG` + Eingabe, merkt nur die Eingabe; über 100 kg zusammen →
  `loadError = "Zusammen höchstens 100 kg."`, nichts gespeichert, auch der Name nicht. Neuer Init-Parameter
  `packLoad:` nur für Tests.
- `SaveTrackPanel`: Zeile „Packliste „Name““ mit Gewicht und Schalter (`save-track-pack`, `-weight`, `-toggle`,
  `-missing`), Feld mit Untertitel „zusätzlich zur Packliste“, „Zusammen“ (`save-track-total`), Fehler unter
  „Zusammen“ (`save-track-total-error`). Ohne Packliste wie bisher.
- `LoadField`: Untertitel als Parameter `hint`.

## Zusätzlich beim Mac-Bau prüfen (Swift nie gebaut)

- `PackWeight`/`PackListInfo`-Initialisierer in `PackLoadTests` und `RecordingControllerTests` (Reihenfolge der
  Felder wie im Rust-Record angenommen).
- `PackLoad: Equatable` setzt voraus, dass `PackWeight` `Equatable` ist (UniFFI-Standard).
- Lange Routennamen in der Packlistenzeile (`lineLimit(2)`), Schalter rechts daneben, kleinstes iPhone, große Schrift.
- Bestehende `EnergyUITests` (Feld `save-track-load` ohne geladene Route) bleiben grün.

## Prüfliste auf dem iPhone

Vorher: Körperdaten sind eingetragen; eine gespeicherte Route hat eine Packliste mit Gewichten (einige Teile
gern ohne Gewicht, einige „am Körper“). Nach jedem Punkt „grün“ oder den Befund notieren.

1. Route mit Packliste laden, Rad aufzeichnen (kurz), beenden → Zeile mit Routenname und dem Rucksackgewicht wie
   auf der Packlistenseite (ohne „am Körper“), Schalter an, Feld mit der letzten Vorgabe. Achtung beim ersten Mal:
   War die alte Vorgabe schon das ganze Rucksackgewicht, zählt es jetzt doppelt; das Feld auf den Rest korrigieren.
2. „14,8“ tippen → „Zusammen“ läuft beim Tippen mit; speichern → an der Tour steht die Summe als Zusatzgewicht,
   die Energie ist plausibel höher.
3. Nächste Aufzeichnung → das Feld zeigt „14,8“, nicht die Summe.
4. Schalter aus, speichern → an der Tour steht nur das Getippte.
5. Summe über 100 kg (z. B. „90“ bei schwerer Liste) → „Zusammen höchstens 100 kg.“ unter „Zusammen“, Dialog
   bleibt, nichts gespeichert; Schalter aus → geht durch.
6. Liste mit Teilen ohne Gewicht → „ohne: …“ unter der Zeile.
7. Ohne geladene Route → Dialog wie vorher, Untertitel „Rucksack, Taschen, Einkauf“.
8. Longboard mit geladener Route → keine Frage, keine Zeile.
9. VoiceOver auf dem Schalter liest „Packliste mitzählen“ (wenn VoiceOver eingerichtet ist).
10. `EnergyUITests` und die übrigen Tests grün.

Ergebnis in `docs/superpowers/plans/2026-12-21-ergebnis-energieverbrauch-packliste-mac.md`. Danach: pushen, PR,
Merge nur mit dem Okay des Nutzers.
