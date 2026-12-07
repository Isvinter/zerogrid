# Übergabe UI-Runde, Meilenstein 2 (Sky) an den Mac

Stand: 2026-12-07 · Branch `feature/ui-sky` (von `main`) · Plan
`docs/superpowers/plans/2026-12-07-ui-runde-meilenstein-2-sky.md` · Entwurf
`docs/superpowers/specs/2026-12-07-ui-runde-design.md` (Abschnitt 2 und „Beim Planen von
Meilenstein 2 ergänzt“)

Meilenstein 2 ist erst fertig, wenn Sky auf dem Mac gebaut ist und die Prüfliste unten am iPhone
durch ist. Gemerged wird erst danach.

## Vorbereitung

- **Nur Sky ändert sich.** Server, Base und Trail bleiben, wie sie auf `main` sind; nichts davon
  muss neu gebaut oder neu gestartet werden. (`design/components.css` hat eine neue Klasse, die
  Base noch nicht benutzt.)
- **Keine Migration.** Kein Kommando, keine Datei und kein Protokoll ändert sich. Einstellungen,
  Kopplung, Adressen, Konto, Regionen und Flüge bleiben; ein Zurück auf `main` geht jederzeit.
- Am Swift-Teil von Sky ändert sich nichts.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):**

- `cargo fmt`, `cargo clippy`, `cargo test` für den ganzen Workspace, `cargo test -p vario-app`.
- **Neu:** `node --test apps/sky/ui/tests/*.test.js` (9 Tests für `ui/logic.js`: Assistenzzeile,
  Peilung zum Landepunkt, Werte der Übersichtszeilen, Zurücksetzen je Unterseite).
- **Desktop-Selbsttest** in Wegwerf-Ordnern, jeweils ohne Skriptfehler: ohne alles, mit
  `VARIO_SMOKE_DARK=1`, mit `VARIO_SMOKE_PAIR` gegen `share-serve --pair` (koppeln, ein Flug
  gesendet, aufheben), mit `VARIO_SMOKE_ACCOUNT` gegen einen Wegwerf-Server (anmelden, Rückfrage,
  abgleichen, löschen überall) und mit `VARIO_SMOKE_SERVER` gegen einen Wegwerf-Server mit der
  Testregion (laden, ausblenden, einblenden). Neu im Bericht: `assist: …`, `settings rows: …`,
  `subpages: …`, `moved: …`, `reset vario: …`, `flight row: …`, `marker: …`.

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:**

- **Der iOS-Build** und alles in WebKit. Das Aussehen wurde hier nur als Bild aus Chromium mit
  Platzhalterdaten bei 390 px Breite angesehen, hell und dunkel. Am ehesten weicht ab: die Höhe
  der Regler und Auswahlfelder, der Abstand zur Notch und zum unteren Rand, die Reiterleiste.
- **Der Landepunkt in der Assistenzzeile** mit echten Daten: Ohne Region mit Gelände gibt es
  keinen; der Selbsttest setzt einen Wert von Hand. Am Mac lässt er sich mit einer Region im
  Ordner `maps` und `VARIO_SMOKE_RUN_S=450` prüfen (der Bericht nennt dann
  `assist: landing | Landepunkt …`).
- **Die Assistenzzeile bei echter fehlender Berechtigung** und nach einem echten Abbruch.
- **Ablesbarkeit in der Sonne** und im Flug. Größen und Rangfolge gelten als Vorschlag bis zum
  nächsten Flug.

## Was neu ist

- **Instrumente:** zwischen Vario und Kacheln steht eine feste Zeile. Sie zeigt eine fehlende
  Berechtigung (mit „Einstellungen“), eine unterbrochene Aufzeichnung (mit „OK“) oder Richtung
  und Entfernung zum Landepunkt; sonst ist sie leer und gleich hoch. Die ausführlichen Kästen
  dazu stehen nur noch bei gestopptem Vario unter den Kacheln. „Start“ ist grün, „Stopp“ neutral.
  „GZ“ heißt „Gleitzahl“.
- **Einstellungen:** eine Übersicht aus neun Zeilen mit ihrem aktuellen Wert; jede öffnet eine
  Unterseite: Konto, Verbindungen, Vario und Ton, Luftraumwarnung, Start und Landung, Karten und
  Darstellung (mit den Regionen), Thermikkarte, Luftraumdaten, Sensoren und Protokoll.
  „Standardwerte“ setzt nur die Werte der eigenen Unterseite zurück; „Start und Landung“ hat
  einen eigenen Knopf.
- **Listen** (Flüge, Regionen, Luftraumdateien): Zeilen ohne Knöpfe. Antippen klappt auf und
  zeigt die Aktionen („Ansehen“, „An Base senden“, „Löschen“; „Laden“ / „Aktualisieren“,
  „Ausblenden“ / „Einblenden“, „Löschen“). Löschen braucht weiter zwei Tipps.
- **Flüge:** oben steht „Neue an Base senden (n)“, wenn Sky gekoppelt ist, „Server: <Stand>“,
  wenn ein Konto angemeldet ist, und ohne beides ein Satz mit „Verbindungen öffnen“.
- **Karte:** Die eigene Position ist ein Punkt mit einem Kegel in Flugrichtung; ohne Kurs kein
  Kegel. Die Überlagerungen haben das neue Aussehen, ihre Orte sind gleich.
- **Reiterleiste:** der offene Reiter in Grün mit Strich oben.

## Schritte am Mac

```sh
git fetch && git checkout feature/ui-sky
cargo test -p vario-app
node --test apps/sky/ui/tests/*.test.js
# Desktop-Selbsttest (Fenster nicht anklicken)
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 target/debug/vario-app
# iOS (Einzelheiten und das Installieren am Gerät: docs/sky/ios-test.md, Abschnitt 5)
(cd apps/sky/src-tauri && cargo tauri ios build --debug --target aarch64 --ci)
# als Update über die installierte App von main installieren (Daten bleiben)
```

Erwartet im Selbsttest: `assist: permission | Kein Standortzugriff | height 56 …`,
`settings rows:` mit neun Titeln, `subpages:` neunmal `…:true:…`, `moved:` nur `true`,
`reset vario: climb 0.2 takeoff speed 30…`, `flight row: … expanded true actions [Ansehen, Löschen]`,
`marker: {"cone":true,…} without course: {"cone":false,…}`, überall `script errors: []`.

## Prüfliste am Gerät

Ergebnisse nach `docs/superpowers/plans/2026-12-07-ergebnis-ui-sky-mac.md`.

1. **Update über `main`: alles ist noch da.** Alle Werte der Einstellungen, Kopplung mit Base,
   Serveradresse, Konto, Regionen (auch eine ausgeblendete), Lufträume, Flüge.
2. **Instrumente.** Hell und dunkel, draußen ablesbar. Die Zeile unter dem Vario ist leer und die
   Kacheln stehen am selben Platz wie mit Inhalt. Standort in den iOS-Einstellungen auf „Nie“:
   die Zeile zeigt „Kein Standortzugriff“ mit „Einstellungen“, am Boden steht darunter der
   ausführliche Kasten, nach „Start“ nicht mehr. Aufzeichnung starten, App hart beenden, neu
   öffnen: „Letzte Aufzeichnung wurde unerwartet beendet“ mit „OK“.
3. **Jede der neun Unterseiten.** Jeder Regler wirkt und bleibt nach einem Neustart der App;
   Testtöne und Test der Warnung bei laufendem Vario; „Standardwerte“ auf „Vario und Ton“ lässt
   „Start und Landung“ in Ruhe und umgekehrt; die Zeilen der Übersicht zeigen danach die neuen
   Werte.
4. **Flüge.** Aufklappen, „Ansehen“, „An Base senden“, „Löschen“ (mit Konto: der Satz zum
   Löschen überall erscheint beim ersten Tipp). Die aufgeklappte Zeile bleibt offen, während
   Sky im Hintergrund Base und den Server fragt. Die Statuszeile oben in allen vier Lagen:
   nur Base, nur Konto, beides, keines („Verbindungen öffnen“ führt zu „Verbindungen“).
5. **Regionen** unter „Karten und Darstellung“. Laden mit Fortschritt und „Abbrechen“ in der
   Zeile, „Aktualisieren“, „Ausblenden“ / „Einblenden“ (Marke „ausgeblendet“, die Karte zeigt
   die Region nicht), „Löschen“.
6. **Karte.** Der Kegel zeigt beim Gehen oder Fahren in Bewegungsrichtung, im Stand gibt es
   keinen. Alle Überlagerungen sind da und lesbar (Ablesung, Folgen, Thermik, Wind, Landepunkt,
   gespeicherter Flug). Antippen der Karte trifft weiter die Karte, auch direkt neben dem Punkt,
   und listet die Lufträume.
7. **Luftraumwarnung** mit einem Testluftraum: Das Banner liegt über allem wie vorher,
   „Quittieren“ geht.
8. **Bedienung** mit einer Hand und mit Handschuh: Reiter, „Start“ / „Stopp“, „Quittieren“,
   Aufklappen einer Zeile.

Im nächsten Flug zusätzlich: die Assistenzzeile mit dem Landepunkt (Pfeil und Entfernung
stimmen mit der Karte überein) und die Lesbarkeit der Kacheln.
