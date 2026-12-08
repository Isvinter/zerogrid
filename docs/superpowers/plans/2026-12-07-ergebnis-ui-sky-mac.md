# Ergebnis des Gerätetests: UI-Runde, Meilenstein 2 (Sky)

Stand: 2026-12-07 · Branch `feature/ui-sky`, geprüft ab `3b4fb14` · Übergabe
`docs/superpowers/plans/2026-12-07-uebergabe-ui-sky-mac.md`

Getestet auf dem Mac (Xcode 27.2) und dem iPhone 13 Pro Max. Sky als Build dieses Branchs über die
installierte App von `main` gespielt (Daten blieben). Server, Base und Trail unverändert (`main`).

**Zusammenfassung:** Alle acht Prüfungen am Gerät bestanden (2026-12-07 und 2026-12-08), ohne
eine Änderung am Code. Nicht geprüft: Wind und Landepunkt auf der Karte und in der
Assistenzzeile (nur in der Luft), die Luftraumwarnung mit einem echten Testluftraum (nur über die
Testknöpfe), Ablesbarkeit in der Sonne und im Flug. Für den nächsten Flug: die Assistenzzeile mit
dem Landepunkt (Pfeil und Entfernung wie auf der Karte) und die Lesbarkeit der Kacheln.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p vario-app` | Bestanden (75 Tests). |
| `node --test apps/sky/ui/tests/*.test.js` | Bestanden (9 Tests). |
| Desktop-Selbsttest (`VARIO_SMOKE_TEST=1`, Wegwerf-Ordner) | Bestanden, wie erwartet: `assist: permission \| Kein Standortzugriff \| height 56 \| button Einstellungen`, leer ebenfalls 56 hoch, mit Landepunkt `Landepunkt 2,0 km`; `settings rows:` mit den neun Titeln; `subpages:` neunmal `true`; `moved:` nur `true`; `reset vario: climb 0.2 takeoff speed 30.000000000000004` (Rohwert der Umrechnung, die App zeigt gerundet „30 km/h“); `flight row: … expanded true actions [Ansehen, Löschen]`; `marker: {"cone":true,"rotation":90} without course: {"cone":false,"rotation":0}`; überall `script errors: []`. |
| iOS-Build (`cargo tauri ios build --debug --target aarch64 --ci`) | Bestanden, ohne Änderung; mit `devicectl device install app` als Update installiert. |

## Prüfliste am Gerät

| Prüfung | Ergebnis |
|---|---|
| 1 Update über `main`: alles ist noch da | **Bestanden.** Alle Einstellungen (auch vom Standard abweichende Werte), Kopplung mit Base, Serveradresse, Konto, Regionen (auch die ausgeblendete), Lufträume und Flüge sind erhalten. |
| 2 Instrumente | **Bestanden:** hell und dunkel, leere Zeile gleich hoch, Kacheln am selben Platz; Standort „Nie“: „Kein Standortzugriff“ mit „Einstellungen“, Kasten am Boden, nach „Start“ nicht mehr. Abbruch: mit Wegwischen im App-Umschalter keine Meldung, so gewollt (iOS beendet die App geordnet, Sky speichert und löscht die Markierung `recording-session.txt`); hart beendet am Kabel (`devicectl device process terminate --kill`) während „Start“: nach dem Öffnen „Letzte Aufzeichnung wurde unerwartet beendet“ mit „OK“. |
| 3 Jede der neun Unterseiten | **Bestanden** (2026-12-08). Jeder Regler wirkt und bleibt nach einem Neustart; Testtöne und Test der Warnung gehen bei laufendem Vario (vorher gesperrt, so gewollt); „Standardwerte“ setzt nur die eigene Unterseite zurück, „Vario und Ton“ und „Start und Landung“ lassen sich gegenseitig in Ruhe; die Übersicht zeigt die neuen Werte. |
| 4 Flüge | **Bestanden.** Aufklappen, „Ansehen“, „An Base senden“, „Löschen“ (mit Konto der Satz zum Löschen überall beim ersten Tipp); die aufgeklappte Zeile bleibt offen, während Sky Base und den Server fragt; Statuszeile in allen vier Lagen (nur Base, nur Konto, beides, keines mit „Verbindungen öffnen“). |
| 5 Regionen | **Bestanden.** Laden mit Fortschritt und „Abbrechen“ in der Zeile, „Aktualisieren“, „Ausblenden“ / „Einblenden“ (Marke „ausgeblendet“, Karte ohne die Region), „Löschen“. |
| 6 Karte | **Bestanden.** Kegel in Bewegungsrichtung, im Stand keiner; Ablesung, Folgen, Thermik und gespeicherter Flug da und lesbar; Antippen trifft die Karte, auch neben dem Punkt, und listet die Lufträume. **Nicht geprüft:** Wind und Landepunkt auf der Karte (nur in der Luft). |
| 7 Luftraumwarnung | **Bestanden** über „Test Vorwarnung“ und „Test Alarm“: Banner über allem wie vorher, „Quittieren“ geht. **Nicht geprüft:** mit einem echten Testluftraum am Standort. |
| 8 Bedienung | **Bestanden.** Reiter, „Start“ / „Stopp“, „Quittieren“ und Aufklappen einer Zeile mit einer Hand und mit Handschuh. |
