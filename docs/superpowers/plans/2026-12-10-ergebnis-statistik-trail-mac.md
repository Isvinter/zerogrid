# Ergebnis des Gerätetests: Statistik, Meilenstein 2 (Trail)

Stand: 2026-12-10 · Branch `feature/statistik-trail`, geprüft ab `1a15776` · Übergabe
`docs/superpowers/plans/2026-12-10-uebergabe-statistik-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 und iPhone SE (3rd generation) mit
iOS 27.2) und dem iPhone 13 Pro Max. Trail als Build dieses Branchs über die installierte App
gespielt (Daten blieben). Server, Base und Sky unverändert (`main`).

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch ohne
einen Übersetzungsfehler; keine der Stellen aus „Worauf der erste Build am ehesten stößt“
brauchte eine Änderung, auch nicht die nie typgeprüften Dateien (`StatsView`, `StatsChart`,
`TrailSheet`, `StatsUITests` …). Alle Unit-Tests und beide neuen UI-Tests bestanden im ersten
Lauf. Am Gerät bestanden 14 von 15 Prüfungen; Prüfung 14 blieb ungeprüft, weil keine Tour mit
Rekord ohne geholte Punkte vorlag. Am Code wurde nichts geändert.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden; `tourStatistics(query:)` und `refreshTourValues()` stehen in `apps/trail/Generated/`. |
| `xcodegen generate`, Build | Bestanden, ohne Änderung am Code. Nur Warnungen, die es schon auf `main` gab (`SearchController.limit` in einer `Sendable`-Schließung, `SystemSpeaker.synthesizer`); keine in den neuen Dateien. |
| Unit-Tests (`ZeroGridTrailTests`) | 268 von 268 bestanden, darunter `StatsControllerTests`, `StatsPeriodsTests`, `StatsTextsTests` und `FormatTests` (`testTotalKilometres`, `testWhole` auch mit Apples `NumberFormatter`). |
| `StatsUITests` | `testEmptyStatistics` und `testStatisticsOfARecordedTour` bestanden; das Muster der Kachel „Touren“ passt zu Apples Beschriftung („Touren, 1, 2025: 0“). |
| Alle UI-Tests (`ZeroGridTrailUITests`) | 117 von 118 bestanden. `MapUITests.testSlopeOpacityDrag` scheiterte einmal (Regler bei 0,09 statt 0,2 ± 0,1) und war danach zweimal einzeln grün; der Branch berührt weder Test noch Regler, also ein wackelnder Test. |
| Build für das iPhone, `devicectl device install app` | Bestanden, als Update über die vorhandene App installiert. |

## Korrekturen

Keine.

## Prüfliste am Gerät

1. **Update und Schema.** Bestanden.
2. **Seite öffnen.** Bestanden.
3. **Zahlen mit Base vergleichen.** Bestanden.
4. **Umschalten.** Bestanden.
5. **Rekord tippen.** Bestanden.
6. **Hell und dunkel.** Bestanden.
7. **Konto wechseln.** Bestanden.
8. **Flugmodus.** Bestanden.
9. **Flüssigkeit.** Bestanden.
10. **Ruhe nach dem Start.** Bestanden.
11. **Werteachse.** Bestanden.
12. **Abblenden.** Bestanden.
13. **Leeres Konto.** Bestanden.
14. **Tour ohne Punkte.** Nicht geprüft: Es gab keine Tour mit Rekord, deren Punkte noch nicht
    vom Server geholt waren.
15. **Kacheln und Monate.** Bestanden, im Simulator iPhone SE (3rd generation, 375 pt breit) mit
    einer aufgezeichneten Tour: Alle vier Kacheln sind 86,5 pt hoch (beim Jahr und bei
    „4 Wochen“), und beim Jahr stehen alle 12 Monatsnamen („Jan“ … „Dez“) lesbar und ohne
    Überlappung unter den Balken, bei Zeit, Distanz und Aufstieg. Ohne Aufstieg im Jahr hat die
    Werteachse keine Beschriftung (wie in Prüfung 11 verlangt).

## Offen

- Prüfung 14 bei Gelegenheit nachholen (Rekord einer Tour, deren Punkte noch auf dem Server
  liegen, etwa nach einer Neuinstallation mit Abgleich).
- `MapUITests.testSlopeOpacityDrag` wackelt gelegentlich (Ziehen am Regler landet zu kurz).
