# Ergebnis Trail: Packlistengewicht im Speichern-Dialog (Meilenstein 4), Mac und iPhone

Stand: 2026-12-21 · Branch `feature/energieverbrauch-packliste` (ab `df8fd1bf`) · Übergabe
`docs/superpowers/plans/2026-12-21-uebergabe-energieverbrauch-packliste-mac.md`

**Kurz:** Der Branch baut ohne eine Korrektur am Swift-Code. Auf dem iPhone fiel ein Fehler auf, der schon vor
diesem Branch bestand: ↶ bis zum letzten Punkt ließ die gespeicherte Route geladen. Ihr Haken blieb in der Liste,
und ihre Packliste zählte beim Speichern einer Aufzeichnung. Der Fehler ist auf dem Mac behoben (siehe unten). Die
Prüfliste ist grün. Offen ist nur VoiceOver (Punkt 9): VoiceOver ist auf dem iPhone nicht eingerichtet, die Prüfung
wird nachgeliefert. Aus Sicht der Prüfung kann der Branch gemergt werden.

| Prüfung | Ergebnis |
|---|---|
| Übersetzung (Korrekturen: Datei, Zeile) | **keine Korrektur nötig** |
| `test.sh -only-testing:ZeroGridTrailTests` | grün (darin `PackLoadTests`, `RecordingControllerTests`, `RoutePresetsTests`) |
| UI: `EnergyUITests`, `RecordingUITests` | 14 von 15 grün; `testSwitchActivityInBar` ist der bekannte Wackler (Tipp ins offene Menü kommt im Simulator unter iOS 27 manchmal nicht an, scheitert auch auf `main`) |
| UI: `RoutesUITests`, `PlanUITests`, `MapModeUITests` (nach dem Fix) | 38 von 38 grün, darin der neue Test |
| Installation als Update | installiert auf dem iPhone 13 Pro Max |

Die volle UI-Suite lief für diesen Branch nicht, nur die betroffenen Klassen.

## Fix: ↶ bis zum Ende lässt die Route los

- `apps/trail/ZeroGridTrail/Plan/PlanController.swift`, `removeWaypoint`: Bleibt kein Wegpunkt übrig, ruft die
  Funktion `clear()` auf, wie „Leeren“. Damit ist keine Route mehr geladen, im Controller (`loaded = nil`) und im
  Kern (`startNewRoute()`), und das Formular folgt wieder der Voreinstellung. Ohne Wegpunkte bietet die Leiste
  „Leeren“ nicht an, deshalb gab es vorher keinen Weg, die Route ohne neue Punkte loszulassen.
- `apps/trail/ZeroGridTrailTests/RoutePresetsTests.swift`: Der Helfer `emptiedLoadedRoute` prüft jetzt, dass nach
  ↶ bis zum Ende nichts geladen ist (auch nicht im Kern) und die Optionen der Voreinstellung gelten;
  `testAnEmptiedLoadedRouteTakesThePresetForARouteHere` erwartet die Voreinstellung.
- `apps/trail/ZeroGridTrailUITests/RoutesUITests.swift`: neuer Test `testUndoToNothingLetsGoOfTheRoute`. Die
  gespeicherte Route bleibt in der Liste, ist aber nicht mehr geladen.

Auf dem iPhone geprüft: Nach ↶ bis zum Ende ist der Haken weg, die Route bleibt in der Liste.

## Prüfliste

| Nr. | Ergebnis |
|---|---|
| 1 | grün |
| 2 | grün |
| 3 | grün |
| 4 | grün |
| 5 | grün |
| 6 | grün |
| 7 | grün, nach „Leeren“ (⌫) und nach dem Fix auch nach ↶ bis zum Ende |
| 8 | grün |
| 9 | **nicht geprüft**: VoiceOver ist auf dem iPhone nicht eingerichtet, wird nachgeliefert |
| 10 | grün, siehe Tabelle oben |
