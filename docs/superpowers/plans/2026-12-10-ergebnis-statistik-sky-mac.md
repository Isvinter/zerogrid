# Ergebnis des Gerätetests: Statistik, Meilenstein 3 (Sky)

Stand: 2026-12-11 · Branch `feature/statistik-sky`, geprüft ab `a8d199e` · Übergabe
`docs/superpowers/plans/2026-12-10-uebergabe-statistik-sky-mac.md`

Getestet auf dem Mac (Xcode 27.2, Desktop-Selbsttest unter macOS) und dem iPhone 13 Pro Max.
Sky als Build dieses Branchs über die installierte App gespielt (Daten blieben). Server, Base
und Trail unverändert (`main`).

**Zusammenfassung:** Tests, Selbsttest und iOS-Build liefen ohne Änderung am Code. Am Gerät
bestanden 10 von 13 Prüfungen; Prüfung 7 nur teilweise (kein Flug mit erkanntem Start), Prüfung 8
und 11 blieben ungeprüft. Am Code wurde nichts geändert.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p vario-app` | 88 von 88 bestanden. |
| `node --test apps/sky/ui/tests/*.test.js` | 30 von 30 bestanden. |
| Selbsttest, `VARIO_SMOKE_RUN_S=30` | Bestanden, wie erwartet: `stats page: vario=stopped open=true` mit beiden Pflichtzeilen, `stats year: … records=4 (longest,path,altitude,sink)`, `stats late answer: period=all bars=1`, `stats failure: message=Statistik konnte nicht geladen werden: Testfehler body=hidden …`, `stats empty state: empty=visible text=Noch keine Flüge mit erkanntem Start. body=hidden`, `stats metric`, `stats step: back=true next=true`, `stats record: page=true open row=…`, `stats missing flight: Dieser Flug ist nicht mehr da. (result false)`, `stats errors: 0`, überall `script errors: []`. Aus dem Flug: `glide/wind/landing: 11,4\|\|0`, `flight phase: airborne · 31 s`. |
| Selbsttest, `VARIO_SMOKE_RUN_S=450` | Bestanden: `glide/wind/landing: 8,6\|14 km/h ★★★\|0` (Gleitzahl und Wind), `flight phase: airborne · 452 s`, `takeoff detected: yes`, `stats year: … records=5 (longest,path,altitude,climb,sink)`, `script errors: []`. |
| `cargo tauri ios build --debug --target aarch64 --ci` | Bestanden. |
| `devicectl device install app` | Bestanden, als Update über die vorhandene App installiert. |

## Korrekturen

Keine.

## Prüfliste am Gerät

1. **„Flüge“ → „Statistik“.** Bestanden.
2. **Zahlen gegen die Flugliste.** Bestanden.
3. **Mit Base vergleichen.** Bestanden.
4. **Bedienelemente.** Bestanden.
5. **Rekord tippen.** Bestanden.
6. **Aussehen.** Bestanden.
7. **Während das Vario läuft.** Teilweise geprüft: Nur ohne erkannten Start möglich (am Boden).
   Die Seite öffnet sich, der laufende Flug zählt nicht mit; das ist so gewollt, es zählen nur
   Aufzeichnungen mit erkanntem Start. Das Mitzählen eines laufenden Flugs mit Start ist noch
   offen.
8. **Nach einem Abgleich.** Nicht geprüft: Es gab keinen Flug, den ein Abgleich hätte bringen
   oder löschen können.
9. **Alle echten Flüge.** Bestanden.
10. **Pflichtzeilen.** Bestanden.
11. **Leerer Zustand.** Nicht geprüft: kein Gerät ohne gezählten Flug vorhanden. Im
    Desktop-Selbsttest bestanden (`stats empty state`).
12. **Früheres Jahr.** Bestanden.
13. **Tipp auf einen Balken.** Bestanden (wie in der Übergabe beschrieben).

## Offen

- Prüfung 7 mit einem echten Flug (erkannter Start): Der laufende Flug zählt mit dem Stand beim
  Öffnen, der Ton setzt nicht aus.
- Prüfung 8 nach dem nächsten Abgleich, der einen Flug bringt oder löscht.
