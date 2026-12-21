# Ergebnis Trail: Energie in der Statistik (Meilenstein 3), Mac und iPhone

Stand: 2026-12-21 · Branch `feature/energieverbrauch-statistik` (ab `71a9a68b`) · Übergabe
`docs/superpowers/plans/2026-12-21-uebergabe-energieverbrauch-statistik-mac.md`

**Kurz:** Der Branch baut ohne eine Korrektur am Swift-Code, die Tests sind grün, die Prüfliste ist
grün. Offen ist nur der VoiceOver-Wert eines Balkens (Teil von Punkt 7): VoiceOver ist auf dem iPhone
nicht eingerichtet, die Prüfung wird nachgeliefert. Aus Sicht der Prüfung kann der Branch gemergt werden.

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | gebaut |
| Übersetzung (Korrekturen: Datei, Zeile) | **keine Korrektur nötig** |
| `test.sh -only-testing:ZeroGridTrailTests` | grün (darin `StatsPeriodsTests` mit vier Messgrößen) |
| UI: `StatsUITests`, `EnergyUITests` | 5 von 5 grün |
| Installation als Update | installiert auf dem iPhone 13 Pro Max |
| Base | auf dem Linux-Rechner neu gebaut (Base läuft nur dort) |
| Prüfliste 1 bis 11 | grün, nur der VoiceOver-Wert in 7 ist nicht geprüft |

Die volle UI-Suite lief für diesen Branch nicht, nur die betroffenen Klassen. Der Branch ändert in Trail
nur die Statistik und die Energietexte.

## Prüfliste

| Nr. | Ergebnis |
|---|---|
| 1 | grün |
| 2 | grün |
| 3 | grün |
| 4 | grün |
| 5 | grün |
| 6 | grün |
| 7 | grün (Messgröße „Energie“, Achse in kcal); **VoiceOver-Wert eines Balkens nicht geprüft**: VoiceOver ist auf dem iPhone nicht eingerichtet, wird nachgeliefert |
| 8 | grün |
| 9 | grün |
| 10 | grün |
| 11 | grün |
