# Übergabe Statistik, Meilenstein 3 (Sky) an den Mac

Stand: 2026-12-10 · Branch `feature/statistik-sky` (von `main`) · Plan
`docs/superpowers/plans/2026-12-10-statistik-meilenstein-3-sky.md` · Entwurf
`docs/superpowers/specs/2026-12-10-statistik-design.md`

Meilenstein 3 ist erst fertig, wenn Sky auf dem Mac gebaut ist und die Prüfliste unten am iPhone
durch ist. Gemerged wird erst danach.

## Vorbereitung

- **Nur Sky ändert sich** (Rust der App, Oberfläche). Server, Base und Trail bleiben, wie sie auf
  `main` sind; nichts davon muss neu gebaut werden. Am Swift-Teil von Sky ändert sich nichts.
- **Keine Migration.** Kein neues Dateiformat, nichts Neues auf der Platte: die Statistik liest die
  vorhandenen IGC-Dateien und merkt sich ihre Werte nur im Speicher. Einstellungen, Kopplung,
  Konto, Regionen und Flüge bleiben; ein Zurück auf `main` geht jederzeit.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):**

- `cargo fmt`, `cargo clippy` und `cargo test` für den Workspace ohne `vario-app` und
  `tauri-plugin-vario-sensors`; dazu `cargo test -p vario-app` (die Tests von `stats.rs`: Fakten
  je Datei, Überlappungen, geänderte und verschwundene Dateien, Merken) und
  `node --test apps/sky/ui/tests/*.test.js` (Zeiträume, Balken, Texte, mit `Europe/Berlin`).
- **Desktop-Selbsttest** nur auf Linux (WebKitGTK), in Wegwerf-Ordnern. Neu im Bericht:
  `stats page`, `stats year`, `stats late answer`, `stats failure`, `stats empty state`,
  `stats metric`, `stats step`, `stats record`, `stats missing flight`, `stats errors`. Späte
  Antwort, Fehler und leerer Zustand werden über eine Prüfstelle (`statsCall` in `app.js`)
  erzwungen, nicht von echten Daten ausgelöst.
- Mit `VARIO_SMOKE_RUN_S=30` sinkt der simulierte Flug nur: 4 Rekorde, kein „Bestes Steigen“. Mit
  `VARIO_SMOKE_RUN_S=200` erscheinen alle 5.
- Das Aussehen nur als Bild, teils aus Chromium mit Platzhalterdaten bei 390 px Breite, hell und
  dunkel.

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:**

- **Der iOS-Build**, macOS, WKWebView und das Gerät. Am ehesten weicht ab: Abstände und Höhen
  der Tippflächen, der Umbruch der Kacheln und Chips, der Rand zur Notch und zum unteren Rand.
- **Ein echter Flug** und die Zahlen echter Flüge, auch der Vergleich mit Base.
- **Tipp auf einen Rekord, wenn die Flugliste nicht gelesen werden kann:** der Weg wurde nur im Code
  gelesen, nie ausgeführt.
- **Der Schritt zu einem früheren Jahr mit Daten aus zwei Jahren:** keine Testdaten mit zwei
  Jahren.

## Was neu ist

- **Seite „Statistik“:** Auf „Flüge“ steht neben der Überschrift der Knopf „Statistik“. Die Seite hat
  oben „Eigene Auswertung, kein amtlicher Flugnachweis“, die Zeiträume „4 Wochen“, Jahr (mit
  Schritt zurück und vor) und „Gesamt“, Kacheln, die Aktivität (Flugzeit oder Zahl der Flüge),
  „Rekorde“ und „Meilensteine“ (beide „immer gesamt“) und unter den Kacheln „Nur aufgezeichnete
  Flüge. Das vollständige Flugbuch mit Startwert steht in Base.“
- **Was zählt:** Die Statistik gilt für das Gerät: alle lesbaren IGC-Dateien im Flugordner, gleich von
  welchem Konto. Es zählen nur Aufzeichnungen mit erkanntem Start; überlappen sich zwei zeitlich,
  zählt nur die längere. Es gibt keinen Startwert, keine von Hand eingetragenen Flüge und keine
  Startplätze.
- **Flugzeit:** Start und Landung erkennt Sky je Datei ohne Gelände. Die Flugzeit kann deshalb
  leicht von der in Base abweichen.
- **Merken:** Die Fakten je Datei bleiben nur im Speicher, solange Name, Größe und Änderungszeit
  gleich sind. Das erste Öffnen nach einem Start der App liest alle Dateien einmal; auf der Platte
  wird nichts abgelegt.
- **Laufende Aufzeichnung:** Sie zählt mit dem Stand ihrer Datei.
- **Fremde Aufzeichnung ohne Start:** Eine Datei, die über das Konto kam und nicht von Sky
  geschrieben wurde, zählt mit ihrer ganzen Länge, wenn in ihr kein Start erkannt wird; nur Skys
  eigener Vermerk „ohne erkannten Start“ nimmt eine Datei heraus.
- **Rekord tippen:** führt zurück zur Flugliste und klappt diesen Flug auf.

## Schritte am Mac

```sh
git fetch && git checkout feature/statistik-sky
cargo test -p vario-app
node --test apps/sky/ui/tests/*.test.js
# Desktop-Selbsttest (Fenster nicht anklicken)
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=30 target/debug/vario-app
# Zeilen aus dem Flug (siehe unten), gut 8 min
HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=450 target/debug/vario-app
# iOS (Einzelheiten und das Installieren am Gerät: docs/sky/ios-test.md, Abschnitt 5)
(cd apps/sky/src-tauri && cargo tauri ios build --debug --target aarch64 --ci)
# als Update über die installierte App von main installieren (Daten bleiben)
```

Erwartet im Selbsttest (mit `VARIO_SMOKE_RUN_S=30`): `stats page: vario=stopped open=true …` mit
beiden Pflichtzeilen (die Statistik stoppt das Vario nicht; gestoppt hat es schon die Prüfung der
Flugliste davor), `stats year: … records=4 …`, `stats late answer: period=all bars=1`,
`stats failure: message=Statistik konnte nicht geladen werden: Testfehler body=hidden …`,
`stats empty state: empty=visible text=Noch keine Flüge mit erkanntem Start. body=hidden`,
`stats metric: …`, `stats step: back=true next=true`, `stats record: page=true open row=…`,
`stats missing flight: Dieser Flug ist nicht mehr da. (result false)`, `stats errors: 0` und
überall `script errors: []`. Mit `VARIO_SMOKE_RUN_S=200` steht `records=5`.

**Zeilen aus dem Flug im Schlussbericht:** Bisher (auch auf `main`) beschrieben `airspace warning`,
`warned on map`, `glide/wind/landing`, `marker`, `assist`, `flight phase` und der Text der Seite
„Instrumente“ das schon gestoppte Vario (z. B. `glide/wind/landing: ||0`, `flight phase: none`).
Jetzt nimmt der Selbsttest sie auf, bevor die Prüfung der Flugliste (oder Koppeln, Konto) „Stopp“
drückt; die Seite „Instrumente“ steht zweimal im Bericht, „(instruments page in flight, before the
stop)“ und „(instruments page at the end)“. Unter Linux mit leerem HOME gesehen:

- `VARIO_SMOKE_RUN_S=450`: `glide/wind/landing: 8,6|14 km/h ★★★|0`, `flight phase: airborne · 451 s`,
  `assist: empty |  | arrow none`, `takeoff detected: yes` (Landepunkt 0: ohne Region gibt es keinen).
- `VARIO_SMOKE_RUN_S=30`: `glide/wind/landing: 11,4||0` (noch kein Wind), `flight phase: airborne · 31 s`.
- Mit den Testlufträumen (`brauneck-test.txt` im Ordner `airspace`, ohne `VARIO_SMOKE_RUN_S`):
  `airspace warning: TEST CTR Brauneck | 760 m entfernt · GND bis 7000 ft | `, `warned on map: 1`.

Bitte am Mac einmal `VARIO_SMOKE_RUN_S=450` laufen lassen (dauert gut 8 min) und bestätigen, dass
`glide/wind/landing` eine Gleitzahl und Wind zeigt und `flight phase: airborne · …` steht.

## Prüfliste am Gerät

Ergebnisse nach `docs/superpowers/plans/2026-12-10-ergebnis-statistik-sky-mac.md`.

1. **„Flüge“ → „Statistik“** öffnet die Seite; „‹ Flüge“ und der Reiter „Flüge“ führen zur Liste
   zurück.
2. **Zahlen gegen die Flugliste:** Zahl der Flüge und Flugzeit bei „Gesamt“ mit der Flugliste
   vergleichen (nur Flüge mit erkanntem Start; doppelte Aufzeichnungen zählen einmal). Kleine
   Abweichungen der Flugzeit zur Liste sind zu erwarten: Die Liste zeigt den ersten bis letzten Fix,
   die Statistik den erkannten Start bis zur Landung (der Rest am Ende fällt weg).
3. **Mit Base vergleichen:** Flüge und Flugzeit des laufenden Jahres ohne Startwert und ohne von
   Hand eingetragene Flüge; kleine Abweichungen der Flugzeit sind möglich (Base kennt das Gelände
   und von Hand geänderte Zeiten).
4. **Bedienelemente:** Zeitraum umschalten, Jahr zurück und vor, Messgröße umschalten.
5. **Rekord tippen:** die Liste zeigt den Flug aufgeklappt.
6. **Aussehen:** hell und dunkel lesbar; Tippflächen mit Handschuh treffbar.
7. **Während das Vario läuft:** die Seite öffnet sich, der laufende Flug zählt mit dem Stand beim
   Öffnen der Seite (sie zieht während des Flugs nicht von selbst nach; erneut öffnen oder den
   Zeitraum wechseln liest den neuen Stand), der Ton setzt nicht aus.
8. **Nach einem Abgleich**, der einen Flug bringt oder löscht: die Statistik zieht nach.
9. **Alle echten Flüge:** Öffnen der Seite beim ersten Mal nach dem Start kurz, danach ohne
   spürbare Wartezeit.
10. **Pflichtzeilen:** die beiden stehen da; nichts sieht nach amtlichem Nachweis aus.
11. **Leerer Zustand:** auf einem Gerät ohne einen gezählten Flug steht „Noch keine Flüge mit
    erkanntem Start.“ und keine Kachel.
12. **Früheres Jahr:** sobald es Flüge aus zwei Jahren gibt, mit „‹“ zum früheren Jahr gehen (Balken,
    Zahlen, Vorjahr unter den Kacheln). Gibt es noch keine, hier vermerken, dass es sich noch nicht
    prüfen lässt.
13. **Tipp auf einen Balken:** zeigt auf dem iPhone keinen Wert (der Wert steht nur als Titel beim
    Überfahren mit der Maus). Vermerken, was man sieht und ob der Wert fehlt.
