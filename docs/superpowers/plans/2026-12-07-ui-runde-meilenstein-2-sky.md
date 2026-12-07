# UI-Runde, Meilenstein 2 (Sky): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sky bekommt das gemeinsame Aussehen: eine Flugansicht mit fester Assistenzzeile, Einstellungen als Übersicht mit neun Unterseiten, aufklappbare Listen für Flüge und Regionen und einen Standortpunkt mit Richtungskegel.

**Architecture:** Sky bleibt eine HTML-Seite ohne Bündler. Vorhandene Bedienelemente ziehen mit unveränderter `id` in neue Unterseiten (`<div class="subpage" id="sub-…">`), sodass `app.js` sie weiter findet; `showSettings(sub)` schaltet zwischen Übersicht und Unterseiten. Alles, was sich rechnen lässt (Text der Assistenzzeile, Werte der Übersichtszeilen, Peilung zum Landepunkt), steht als reine Funktionen in einer neuen Datei `ui/logic.js`, die Node ohne Browser testet. Rust wird nur im Selbsttest (`smoke.rs`) geändert.

**Tech Stack:** HTML/CSS/JavaScript ohne Bündler, MapLibre GL JS 5, Tauri 2, Rust 1.90 (nur `smoke.rs`), Node 22 (`node --test`) für die Tests von `logic.js`.

**Spec:** `docs/superpowers/specs/2026-12-07-ui-runde-design.md` – vor jeder Aufgabe Abschnitt 2 („Sky“), 1.2 („Bausteine“), 1.5 („Listen“), „Was nicht passieren darf“ und die Festlegungen lesen. Bildentwurf: `.superpowers/brainstorm/107911-1796645785/content/sky.html`.

## Global Constraints

- Code, Kommentare, Commit-Messages englisch; Texte der Oberfläche deutsch im Stil der vorhandenen (`ui/index.html`, `ui/app.js`).
- Vor jedem Commit, Exit-Status nicht durch Pipes verdecken: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `node --test apps/sky/ui/tests/*.test.js`, `python3 scripts/make-tokens.py --check`. Commit-Trailer: `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- **Keine Funktion geht verloren.** Jedes Bedienelement, das bleibt, behält seine `id`. Die Tabelle „heute → neu“ in Aufgabe 3, 4 und 5 wird abgehakt.
- **Gespeicherte Werte behalten Schlüssel und Dateien** (`settings.txt`, `airspace-warning.txt`, `map-look.json`, `map-style.txt`, `map-source.txt`, `map-server.txt`, Thermik-Einstellungen, `transfer`, `sync`). Kein Tauri-Kommando ändert Namen oder Parameter.
- **Flugansicht bleibt ablesbar:** Alles, was im Flug gelesen wird (Zahlen, Beschriftungen und Assistenzzeile auf „Instrumente“, Überlagerungen der Karte, Luftraumwarnung), benutzt weiter Skys eigene Farben `--ink`, `--paper`, `--muted`, `--climb`, `--sink` (alle ≥ 7:1). Die gemeinsamen `--zg-*`-Werte gelten für Einstellungen, Flüge, Reiter und Knöpfe. Keine Animation auf „Instrumente“.
- iPhone dunkel bleibt reines Schwarz (`#000`); Flächen nur mit dünnem Rand. Die Luftraumwarnung (`#warning`) wird nicht angefasst.
- Formen aus den Werten: Radius `--zg-radius-tile` (12) für Kacheln, Knöpfe, Überlagerungen; `--zg-radius-group` (14) für Gruppen. Zahlen in Tabellenziffern. Eine Hauptaktion je Ansicht in Akzent (`.zg-btn.primary`), Löschen in `--zg-danger` und nie Hauptaktion.
- Die festen Texte aus Meilenstein 1 bleiben wörtlich („● verbunden“, „○ nicht verbunden“, „◐ nur Karten – zum Senden den QR-Code in Base scannen“, „QR-Code in Base scannen“, „Adresse eingeben“, „Adresse ändern“, „Verbindung aufheben“).
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel (Beispiele `alex`, `kim`, `192.0.2.0/24`).
- Der Selbsttest läuft nur mit `HOME` und `TMPDIR` auf leeren Wegwerf-Ordnern; erst bauen, dann die fertige Datei starten. Das Fenster dabei nicht anklicken. Der laufende Server und die laufende Base des Nutzers werden nicht angehalten.
- Branch `feature/ui-sky` von `main`, PR; pushen nur nach Rückfrage. Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.
- iOS lässt sich auf diesem Rechner nicht bauen: klar benennen, was nur im Desktop-Selbsttest unter Linux geprüft ist. Größen und Rangfolge der Flugansicht gelten als Vorschlag bis zum nächsten Flug (Spec 2.1).

## Review Focus

1. **Berechtigung fehlt oder Aufzeichnung wurde unterbrochen, während das Vario läuft.** Erwartet: Die Assistenzzeile zeigt eine kurze Zeile mit Knopf, die Kacheln bleiben an ihrem Platz, der ausführliche Kasten erscheint erst nach „Stopp“ wieder. → Tests in Aufgabe 1 und 2.
2. **Kein Kurs oder kein Landepunkt** (am Boden, im Kreisen, ohne Region). Erwartet: kein Kegel am Standortpunkt, leere Assistenzzeile in voller Höhe, kein „NaN“ und kein Pfeil ohne Ziel. → Tests in Aufgabe 1, 2 und 6.
3. **Eine Liste wird neu gezeichnet, während eine Zeile aufgeklappt ist** (alle 5 s fragt Sky Base, alle 10 s der Abgleich, Fortschritt beim Laden). Erwartet: Die Zeile bleibt aufgeklappt, ein scharfer „Wirklich löschen?“-Knopf löscht nicht die falsche Zeile. → Tests in Aufgabe 5.
4. **„Standardwerte“ auf einer Unterseite.** Erwartet: Nur die Werte dieser Unterseite springen zurück; „Vario und Ton“ lässt „Ton erst ab Start“, Startgeschwindigkeit und Gleitzahl-Zeitraum stehen und umgekehrt. → Tests in Aufgabe 1 und 4.
5. **Scan oder Rückfrage führt auf eine Unterseite, während eine andere offen ist** (Kontocode unter „Verbindungen“, Rückfrage zu den Flügen nach dem Anmelden, „Verbindungen öffnen“ von „Flüge“). Erwartet: Genau eine Unterseite ist sichtbar, „‹ Einstellungen“ führt zur Übersicht. → Tests in Aufgabe 3 und 5.

## File Structure

| Datei | Verantwortung |
|---|---|
| `apps/sky/ui/logic.js` (neu) | Reine Funktionen ohne DOM: Assistenzzeile, Peilung, Werte der Übersichtszeilen, Zurücksetzen je Unterseite. Im Browser als globales `SkyLogic`, in Node per `module.exports`. |
| `apps/sky/ui/tests/logic.test.js` (neu) | `node --test` für `logic.js`. |
| `apps/sky/ui/index.html` | Aufbau: Assistenzzeile, Übersicht, Unterseiten, Statuszeile in „Flüge“. |
| `apps/sky/ui/app.js` | Verdrahtung: `showSettings`, Zeilenwerte, Assistenzzeile, aufklappbare Listen. |
| `apps/sky/ui/map.js` | Standortpunkt mit Richtungskegel. |
| `apps/sky/ui/style.css` | Aussehen; Skys eigene Farben bleiben für die Flugansicht. |
| `design/components.css` | Neu: `.zg-list-row` (aufklappbare Listenzeile). Wird wie bisher nach `apps/sky/ui/design/` und `apps/base/ui/src/design/` erzeugt/kopiert (`scripts/make-tokens.py`). |
| `apps/sky/src-tauri/src/smoke.rs` | Selbsttest auf die neuen Orte umstellen, neue Prüfungen. |
| `.github/workflows/ci.yml` | `node --test apps/sky/ui/tests/*.test.js` im vorhandenen Schritt mit Node. |
| `apps/sky/CLAUDE.md`, `README.md`, `PLAN.md` | Stand und Bedienung. |

---

### Task 1: Reine Logik (`logic.js`) mit Node-Tests

**Files:**
- Create: `apps/sky/ui/logic.js`, `apps/sky/ui/tests/logic.test.js`
- Modify: `apps/sky/ui/index.html` (Skript vor `map.js` laden), `.github/workflows/ci.yml`

**Interfaces:**
- Produces (alle unter `SkyLogic`):
  - `bearingDeg(from, to) -> number` – Anfangskurs 0–360 von `{latitude, longitude}` nach `{latitude, longitude}`.
  - `relativeDeg(bearing, course) -> number` – `bearing − course`, auf 0–360 gebracht.
  - `distanceText(metres) -> string` – unter 1000 m auf 10 m gerundet („850 m“), darüber eine Nachkommastelle mit Komma („1,2 km“).
  - `permissionShort(permissions) -> { text, hint } | null` – kurze Form des dringendsten Problems; Reihenfolge und Texte: Standort `denied`/`restricted` → „Kein Standortzugriff“; `preciseLocation` aus → „Genauer Standort ist aus“; Bewegung `denied`/`restricted` → „Bewegung & Fitness nicht erlaubt“; Standort `whenInUse` → „Standort nur beim Verwenden“ mit `hint: true`. Bei mehreren Problemen hängt „ (+n)“ an.
  - `assistLine(state) -> { kind, text, button, arrowDeg }` mit `state = { permission, interrupted, landing, fix }`; `kind` ist `"permission" | "interrupted" | "hint" | "landing" | "empty"`. Rangfolge: Problem ohne `hint` → `{kind:"permission", text, button:"Einstellungen"}`; `interrupted` → `{kind:"interrupted", text:"Letzte Aufzeichnung wurde unerwartet beendet", button:"OK"}`; Problem mit `hint` → `{kind:"hint", text, button:"Einstellungen"}`; `landing` und `fix` mit Kurs → `{kind:"landing", text:"Landepunkt " + distanceText(landing.distanceM), arrowDeg: relativeDeg(...)}`; `landing` ohne Kurs → dasselbe mit `arrowDeg: null`; sonst `{kind:"empty", text:"", button:null, arrowDeg:null}`.
  - `rowValues(state) -> { vario, warning, takeoff, maps, thermal, airspace }` mit `state = { settings, warning, mapStyle, mapLook, regions, thermal, airspaceFiles }`:
    - `vario`: „Steigen ab +0,2 · Sinken ab −2,5“ (eine Nachkommastelle, Komma, echtes Minuszeichen).
    - `warning`: „an · 1000 m / 100 m“ (waagerecht / senkrecht) oder „aus“.
    - `takeoff`: „Ton erst ab Start“ oder „Ton sofort“.
    - `maps`: „Flugkarte · Dunkel · 3 Regionen“ (Topo/Hell; „1 Region“, „keine Region“; gezählt werden installierte Regionen).
    - `thermal`: Jahreszeit · Tageszeit in Kurzform („Automatisch“, „Ganzes Jahr“, „Winter“, „Frühling“, „Sommer“, „Herbst“ · „Automatisch“, „Ganzer Tag“, „Morgens“, „Mittags“, „Abends“).
    - `airspace`: „2 Dateien · 412 Lufträume“ („1 Datei“) oder „Keine Daten“; unlesbare Dateien zählen als Datei mit 0 Lufträumen.
  - `resetPage(page, current, defaults) -> settings` – Kopie von `current`, in der nur die Felder der Seite aus `defaults` stammen: `"vario"` → `climbThresholdMps`, `sinkThresholdMps`, `volume`, `dampingS`; `"takeoff"` → `toneAfterTakeoff`, `takeoffSpeedKmh`, `glideWindowS`.

- [ ] **Step 1: Tests schreiben** in `apps/sky/ui/tests/logic.test.js` (`node:test`, `node:assert/strict`, `require("../logic.js")`). Je Funktion mindestens die Fälle:
  - `bearingDeg`: nach Norden 0, nach Osten 90 (±0,5), über 180° Länge hinweg kein Sprung.
  - `relativeDeg(10, 350) === 20`, `relativeDeg(350, 10) === 340`.
  - `distanceText(849) === "850 m"`, `distanceText(999) === "1,0 km"`, `distanceText(1249) === "1,2 km"`.
  - `permissionShort`: alles erlaubt → `null`; Standort verweigert und Bewegung verweigert → „Kein Standortzugriff (+1)“; nur `whenInUse` → `hint: true`.
  - `assistLine`: Rangfolge mit allen fünf Zuständen gleichzeitig gesetzt und einzeln entfernt; Landepunkt ohne Kurs → `arrowDeg === null`; `landing: null`, `fix: null` → `kind === "empty"`; kein Text enthält „NaN“ oder „undefined“.
  - `rowValues`: die Beispiele oben wörtlich; Warnung aus → „aus“; `regions: []` → „keine Region“; `airspaceFiles: []` → „Keine Daten“; `settings: null` (vor dem ersten Laden) → alle Werte `""`.
  - `resetPage`: `"vario"` lässt `toneAfterTakeoff`, `takeoffSpeedKmh`, `glideWindowS` stehen; `"takeoff"` lässt die vier Vario-Werte stehen; `current` wird nicht verändert; unbekannte Seite → unveränderte Kopie.

- [ ] **Step 2: Rot sehen.** Run: `node --test apps/sky/ui/tests/*.test.js` · Expected: FAIL, „Cannot find module '../logic.js'“.

- [ ] **Step 3: `logic.js` schreiben.** Eine Datei, `"use strict"`, `const SkyLogic = (() => { … return { … }; })();` und am Ende `if (typeof module !== "undefined") module.exports = SkyLogic;`. Kein Zugriff auf `document` oder `window`.

- [ ] **Step 4: Grün sehen.** Run: `node --test apps/sky/ui/tests/*.test.js` · Expected: alle Tests `pass`, `fail 0`.

- [ ] **Step 5: Einbinden.** In `index.html` `<script src="logic.js"></script>` vor `map.js`. In `ci.yml` im Job, der Node einrichtet, den Schritt `node --test apps/sky/ui/tests/*.test.js` ergänzen.

- [ ] **Step 6: Commit** – `git add apps/sky/ui/logic.js apps/sky/ui/tests apps/sky/ui/index.html .github/workflows/ci.yml` · „Add tested display logic for Sky's new views“.

---

### Task 2: Instrumente mit Assistenzzeile

**Files:**
- Modify: `apps/sky/ui/index.html` (`#page-instruments`), `apps/sky/ui/app.js` (`render`, `checkPermissions`, `checkInterrupted`, `hideInterrupted`, `setRunning`), `apps/sky/ui/style.css`, `apps/sky/src-tauri/src/smoke.rs`

**Interfaces:**
- Consumes: `SkyLogic.assistLine`, `SkyLogic.permissionShort`.
- Produces: `showAssist()` in `app.js` (liest die Modulvariablen `lastPermissions`, `interruptedShown`, `lastLanding`, `lastCourseFix` und zeichnet `#assist`); Elemente `#assist`, `#assist-arrow`, `#assist-text`, `#assist-button`.

Aufbau von `#page-instruments`, von oben: `.vario` · `#assist` · `.tiles` · `#interrupted` · `#permissions` · `#toggle` · `#recording` · `#info`.

```html
<div id="assist" data-kind="empty">
  <span id="assist-arrow" hidden>▲</span>
  <span id="assist-text"></span>
  <button id="assist-button" class="zg-btn" type="button" hidden></button>
</div>
```

Regeln:
- `#assist` hat immer dieselbe Höhe (56 px, `flex: none`), auch leer. Text einzeilig mit Auslassungspunkten, 17 px, fett, `--ink`; bei `kind` `permission` Rand links in `--sink`.
- `#assist-button`: bei `permission`/`hint` ruft er `open_settings`, bei `interrupted` `hideInterrupted()`.
- Die Kästen `#interrupted` und `#permissions` behalten Inhalt und `id`s, sind aber nur sichtbar, solange das Vario **nicht** läuft (`running === false`); im Flug steht nur die Zeile.
- `#assist-arrow` zeigt bei `kind === "landing"` mit `arrowDeg !== null` nach `rotate(<arrowDeg>deg)`.
- Kacheln: Rand 1,5 px `--line`, Radius `--zg-radius-tile`, Zahl wie heute (800, `min(10vw, 44px)`), Beschriftung 11 px, Großbuchstaben, `letter-spacing: 0.04em`, `--muted`. Die fünf Kacheln und ihre `id`s (`altitude`, `speed`, `course`, `course-label`, `glide`, `wind`, `wind-label`) bleiben; „GZ“ heißt neu „Gleitzahl“.
- `#toggle`: „Start“ in Akzent (`--zg-accent`/`--zg-on-accent`), „Stopp“ neutral mit Rand in `--ink`. Höhe 60 px bleibt.
- Vario-Balken und `#climb` bleiben in Größe und Farben.

- [ ] **Step 1: Selbsttest erweitern (rot).** In `smoke.rs` eine Prüfung `check_instruments(window)`, aufgerufen direkt nach dem ersten Druck auf „Start“ und der halben Laufzeit (vor dem Wechsel zur Karte). Sie meldet per `smoke_note`:
  - `assist: <kind> | <text> | height <px>` und `assist height while empty: <px>` (beide gleich, 56),
  - `order: ` die `id`s/Klassen der Kinder von `#page-instruments` in Reihenfolge,
  - `tile labels: ` die fünf Beschriftungen,
  - `boxes while running: interrupted <hidden> permissions <hidden>` nach einem von Hand gesetzten Zustand: `lastPermissions = { location: "denied", preciseLocation: true, motion: "authorized" }; showAssist();` → erwartet `assist: permission | Kein Standortzugriff`, beide Kästen versteckt; danach den echten Zustand wiederherstellen (`checkPermissions()`).

  Run: `cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 target/debug/vario-app` · Expected: Bericht enthält `script errors` mit `showAssist is not defined` oder die Zeile `assist:` fehlt.

- [ ] **Step 2: Aufbau, `showAssist()` und Aussehen bauen.** `checkPermissions` merkt sich die rohe Antwort in `lastPermissions`, `checkInterrupted`/`hideInterrupted` setzen `interruptedShown`, `render` merkt sich `status?.landing` und den Fix; alle drei rufen `showAssist()`. `setRunning` blendet die Kästen aus bzw. wieder ein.

- [ ] **Step 3: Grün sehen.** Derselbe Lauf · Expected: `assist: permission | Kein Standortzugriff | height 56`, `assist height while empty: 56`, `order:` wie oben, `tile labels: Höhe m, km/h, Kurs…, Gleitzahl, Wind…`, `boxes while running: interrupted true permissions true`, `script errors: []`, Exit 0.

- [ ] **Step 4: Landepunkt in der Zeile.** Run mit `VARIO_SMOKE_RUN_S=450` · Expected: Der Bericht nennt `assist: landing | Landepunkt … km` oder `… m`.

- [ ] **Step 5: Commit** – „Give Sky's instruments an assist row and the shared look“.

---

### Task 3: Einstellungen als Übersicht mit Unterseiten (Aufbau)

**Files:**
- Modify: `apps/sky/ui/index.html` (`#page-settings`), `apps/sky/ui/app.js` (`showSettings`, `showPage`, Zeilenwerte), `apps/sky/ui/style.css`, `apps/sky/src-tauri/src/smoke.rs`

**Interfaces:**
- Consumes: `SkyLogic.rowValues`.
- Produces: `showSettings(sub)` nimmt `null` oder einen der Namen `account`, `connections`, `vario`, `warning`, `takeoff`, `maps`, `thermal`, `airspace`, `sensors`; `showRowValues()` schreibt die Werte in `#settings-<name>-value`. Unterseiten `#sub-<name>`, Zeilen `#settings-<name>`.

Übersicht `#settings-home` (nur noch Zeilen; jede `<button class="zg-row" id="settings-…">` mit Titel und Wert):

| Gruppe (`.zg-group-title`) | Zeile | Unterseite |
|---|---|---|
| – | Konto, Verbindungen (wie heute) | `sub-account`, `sub-connections` |
| Fliegen | Vario und Ton · Luftraumwarnung · Start und Landung | `sub-vario`, `sub-warning`, `sub-takeoff` |
| Karte | Karten und Darstellung · Thermikkarte · Luftraumdaten | `sub-maps`, `sub-thermal`, `sub-airspace` |
| – | Sensoren und Protokoll (ohne Wert) | `sub-sensors` |

Jede Unterseite beginnt mit `<button class="zg-back" type="button">‹ Einstellungen</button>` und `<h2>` mit dem Titel der Zeile.

**Heute → neu** (alle `id`s bleiben; abhaken):

- [ ] `sub-vario`: `set-climb`, `set-sink`, `set-volume`, `set-damping` (mit Erklärsatz), `settings-message`, `tone-climb`, `tone-sink` mit Hinweis, `reset-settings`.
- [ ] `sub-warning`: `warning-enabled`, `warning-categories` mit Hinweis, `set-warn-horizontal`, `set-warn-vertical`, `set-warn-lookahead`, `set-warn-volume`, `warning-message`, `alert-near`, `alert-alarm` mit Hinweis, `reset-warning`.
- [ ] `sub-takeoff`: `set-tone-after-takeoff`, `set-takeoff-speed`, `set-glide-window` (je mit Erklärsatz), neu `takeoff-message` und `reset-takeoff` („Standardwerte“).
- [ ] `sub-maps`: `offline-style`, `map-look`, `map-relief` mit Hinweis; `regions`, `regions-none`, `regions-message`; `set-map-style`, `save-map-style`. Neu `maps-message` für Fehler von Hell/Dunkel (bisher `settings-message`).
- [ ] `sub-thermal`: `set-thermal-season`, `set-thermal-daytime`, `set-thermal-opacity`, `thermal-size`, `clear-thermal`, Hinweis mit Quellenangabe.
- [ ] `sub-airspace`: `airspace-files`, `airspace-countries`, `update-airspaces`, `airspace-update-message`, Hinweis mit Quellenangabe, `airspace-none`, `airspace-categories` mit Hinweis („Angetippte Arten zeigt die Karte“).
- [ ] `sub-sensors`: Tabelle mit `sensors`, Überschrift „Protokoll (alle 10 s, Zeiten in UTC)“, `log`.
- [ ] `sub-account`, `sub-connections`: unverändert.
- [ ] Im Text von `regions-none` heißt „(unten)“ neu „(Einstellungen → Verbindungen)“.

Regeln:
- Genau eine von Übersicht und Unterseiten ist sichtbar. Ein Tipp auf den Reiter „Einstellungen“ zeigt die Übersicht (wie heute `showSettings(null)`); die offene Unterseite wird nicht gespeichert.
- `showRowValues()` läuft beim Öffnen der Übersicht und nach jeder Änderung, die eine Zeile betrifft (`applySettings`, `applyWarningSettings`, `saveMapLook`, `showOfflineStyle`, `showRegionList`, `saveThermalSettings`, `showAirspaceFiles`).
- `renderSensors` läuft nur, solange `sub-sensors` sichtbar ist.
- Was `showPage("settings")` heute lädt (`loadAccount`, `updateMapStyle`, `refreshRegions`, `loadAirspaces`, `showThermalSize`), bleibt dort: Die Zeilenwerte brauchen es.

- [ ] **Step 1: Selbsttest umstellen (rot).** In `check_connections` (umbenennen in `check_settings`) zusätzlich melden:
  - `settings groups: ` die Gruppentitel, `settings rows: ` alle neun Zeilentitel in Reihenfolge,
  - `subpages: ` für jeden der neun Namen: Zeile drücken, 150 ms warten, `<name>:<genau eine Unterseite sichtbar>:<Titel der h2>`, dann `.zg-back` drücken und prüfen, dass die Übersicht da ist,
  - `moved: ` für die Listen oben je Unterseite, ob sie alle ihre `id`s enthält (ein Wahrheitswert je Unterseite),
  - `home has only rows: ` ob `#settings-home` kein `input`, `select` und keinen `.button` mehr enthält,
  - `row values: ` alle acht Werte, mit „ | “ getrennt.

  Die vorhandenen Zeilen des Berichts (`connection cards`, `base state`, `account code passed on`, …) bleiben. Die Hilfsfunktionen `download_region`, `away_from_home`, `report_regions`, `check_look`, `check_thermal`, `update_from_openaip` öffnen ihre Unterseite, bevor sie ein Element drücken (`showSettings("maps")` usw. über einen Druck auf die Zeile).

  Run wie in Aufgabe 2 · Expected: `settings rows:` nennt nur „Konto, Verbindungen“, `subpages:` fehlt oder meldet Fehler.

- [ ] **Step 2: `index.html` umbauen, `showSettings` verallgemeinern** (eine Liste der Namen; `hidden` je Unterseite), Klicks auf Zeilen und `.zg-back` über die Liste verdrahten, `showRowValues()` schreiben. Abstände: Übersicht und Unterseiten auf `--zg-ground`, Gruppen wie in Meilenstein 1.

- [ ] **Step 3: Grün sehen.** Derselbe Lauf · Expected: `settings groups: Fliegen, Karte`, neun Zeilen in der Reihenfolge der Tabelle, jede Unterseite `…:true:<Titel>`, `moved:` nur `true`, `home has only rows: true`, `row values:` z. B. `Nicht angemeldet | ○ Server  ○ Base | Steigen ab +0,2 · Sinken ab −2,5 | an · … | Ton erst ab Start | Flugkarte · Hell · keine Region | Automatisch · Automatisch | Keine Daten`, `script errors: []`.

- [ ] **Step 4: Die übrigen Selbsttest-Wege laufen lassen**, je mit eigenem `HOME`/`TMPDIR`: `VARIO_SMOKE_DARK=1`; `VARIO_SMOKE_SERVER` gegen einen Wegwerf-Server mit Region (Befehle in `apps/sky/CLAUDE.md`); `VARIO_SMOKE_PAIR` gegen `share-serve --pair`; `VARIO_SMOKE_ACCOUNT`. Expected: je der Bericht wie vor dem Umbau (Region geladen, `map source: … -> …`, `sent: 1`, Anmeldung mit Rückfrage), `script errors: []`.

- [ ] **Step 5: Commit** – „Turn Sky's settings into an overview with subpages“.

---

### Task 4: Unterseiten: Regler, Standardwerte, Aussehen

**Files:**
- Modify: `apps/sky/ui/index.html`, `apps/sky/ui/app.js`, `apps/sky/ui/style.css`, `apps/sky/src-tauri/src/smoke.rs`

**Interfaces:**
- Consumes: `SkyLogic.resetPage`, Unterseiten aus Aufgabe 3.

Regeln:
- `reset-settings` setzt nur die Werte von „Vario und Ton“ zurück (`resetPage("vario", settings, await invoke("default_settings"))`), `reset-takeoff` nur die von „Start und Landung“. `reset-warning` bleibt (setzt heute schon nur die Warnung zurück). Fehler von „Start und Landung“ stehen in `takeoff-message`.
- Jede `.setting`: Titel links, Wert (`<output>`) rechts in Tabellenziffern, Regler darunter über die volle Breite, Erklärsatz in `--zg-muted`. Auswahlfelder und Textfelder mit Rand `--zg-line`, Radius 12, Höhe ≥ 44 px.
- Zweier-Schalter (`offline-style`, `map-look`, `map-relief`) als zusammenhängendes Segment: gewählte Hälfte in `--zg-selected` mit Rand in Akzent. An/Aus-Knöpfe (`warning-enabled`, `set-tone-after-takeoff`) behalten Text und Verhalten.
- Knöpfe der Unterseiten sind `.zg-btn`; je Unterseite höchstens ein `.primary` (`update-airspaces`, `save-map-style` nicht: keine Hauptaktion auf „Karten und Darstellung“). `clear-thermal` und Löschen in `--zg-danger`.
- Die Klasse `.button` bleibt für Elemente, die `app.js` damit anlegt, und bekommt dasselbe Aussehen wie `.zg-btn` (Radius, Rand `--zg-line`, Höhe 44 px; auf „Instrumente“ und der Karte weiter Rand in `--ink`).
- Tabelle der Sensoren und Protokoll unverändert im Inhalt, Schrift und Linien aus den Werten.

- [ ] **Step 1: Selbsttest erweitern (rot).** In `check_settings`: auf `sub-vario` `set-climb` auf 1,0 setzen (`value` setzen, `change` auslösen), auf `sub-takeoff` `set-takeoff-speed` auf 30; `reset-settings` drücken → melden `reset vario: climb <Wert> takeoff speed <Wert>`; dann `reset-takeoff` drücken → `reset takeoff: takeoff speed <Wert>`. Werte aus `invoke("get_settings")` lesen. Dazu `primary buttons per subpage: ` die Anzahl je Unterseite.

  Run · Expected: `reset vario: climb 0.2 takeoff speed 15` (heute setzt der Knopf alles zurück) und `reset-takeoff` fehlt → Fehler im Bericht.

- [ ] **Step 2: Zurücksetzen je Unterseite und Aussehen bauen.**

- [ ] **Step 3: Grün sehen.** Expected: `reset vario: climb 0.2 takeoff speed 30`, `reset takeoff: takeoff speed 15`, `primary buttons per subpage:` höchstens 1 je Seite, `script errors: []`.

- [ ] **Step 4: Ansehen.** Mit `VARIO_SMOKE_DARK=1` und ohne je einen Lauf; wenn der Selbsttest Bilder schreiben kann, je Unterseite eines, sonst die Unterseiten in `cargo run -p vario-app` mit `HOME=$(mktemp -d)` von Hand durchgehen. Nichts überlappt, kein Text läuft aus seiner Zeile, bei 390 px Breite.

- [ ] **Step 5: Commit** – „Style Sky's settings pages and reset values per page“.

---

### Task 5: Listen (Flüge, Regionen) und die Seite „Flüge“

**Files:**
- Modify: `design/components.css` (+ erzeugte Kopien über `python3 scripts/make-tokens.py`), `apps/sky/ui/index.html` (`#page-flights`), `apps/sky/ui/app.js` (`flightElement`, `regionElement`, `showAirspaceFiles`, `showSendState`, `loadFlights`, `showRegionList`), `apps/sky/ui/style.css`, `apps/sky/src-tauri/src/smoke.rs`

**Interfaces:**
- Produces: `listRow({ key, title, facts, mark, actions, progress }) -> HTMLElement` in `app.js` und `openRows` (`Map` Listenname → aufgeklappter Schlüssel). CSS `.zg-list-row`, `.zg-list-row[aria-expanded="true"]`, `.zg-list-mark`, `.zg-list-actions`.

Baustein `.zg-list-row` (Spec 1.5):
- Kopf als `<button>` über die ganze Zeile: Titel, eine Zeile Fakten, höchstens **eine** Marke rechts. Keine Knöpfe im Kopf.
- Tippen klappt auf (`aria-expanded`), darunter `.zg-list-actions` mit zwei bis drei `.zg-btn`. Ein Tipp auf eine andere Zeile derselben Liste oder noch einmal auf dieselbe klappt zu.
- Läuft ein Vorgang, zeigt die Zeile Fortschritt und „Abbrechen“ auch zugeklappt.
- Wird die Liste neu gezeichnet, bleibt die Zeile mit dem Schlüssel aus `openRows` aufgeklappt.

**Flüge, heute → neu** (abhaken):
- [ ] „Auf Karte“ → Aktion „Ansehen“ (erste Aktion, Akzent).
- [ ] „An Base senden“ → Aktion (nur gekoppelt und sendbar; gesperrt im Flug und beim Senden wie heute, `data-while-sending`, `data-while-running`).
- [ ] „Löschen“ → Aktion in Gefahrfarbe mit zweitem Tipp („Wirklich löschen?“, 3 s) und dem Satz „…löscht den Flug überall…“ bei Konto; gesperrt beim laufenden Flug und beim Senden.
- [ ] Fakten wie heute (Dauer · max. Höhe · km · „ohne erkannten Start“, „läuft · “).
- [ ] Eine Marke: der Stand bei Base, wenn gekoppelt (`SEND_STATUS`, „kann nicht gesendet werden“), sonst das Zeichen des Abgleichs (`syncMark`). Sind beide da, steht das zweite aufgeklappt über den Aktionen, zusammen mit dem Grund (`why`).
- [ ] Der Schlüssel ist der Dateiname; `element.dataset.fileName` bleibt.

**Regionen, heute → neu** (abhaken):
- [ ] „Laden“ / „Aktualisieren“ → erste Aktion (Akzent).
- [ ] Schalter „Anzeigen“ → Aktion „Ausblenden“ / „Einblenden“ (ruft `set_region_enabled` wie heute), Marke „ausgeblendet“.
- [ ] „Löschen“ → Aktion in Gefahrfarbe mit zweitem Tipp.
- [ ] „Abbrechen“ beim Laden → in der Zeile, mit Fortschrittsbalken und Text (`progressViews`).
- [ ] Marke nach Rang: „wird geladen“, „Update verfügbar“, „ausgeblendet“, „verfügbar“; installiert und aktuell: keine Marke. Fakten: Größe · „Stand <Datum>“ (· „neu: <Datum>“).

**Luftraumdateien** (`showAirspaceFiles`): dieselbe Zeile; Aktion „Löschen“; „Meldungen“ (`details`) steht aufgeklappt unter den Aktionen.

**Seite „Flüge“**, `#send-box` wird zur Statuszeile:
- [ ] Gekoppelt: `send-new` „Neue an Base senden (n)“ (Akzent, gesperrt wie heute), `cancel-send`, `send-progress`, `send-message` wie heute.
- [ ] Nicht gekoppelt, mit Konto: `send-new` versteckt; neu `#flights-sync` mit dem Stand des Abgleichs (`syncStatusText(syncInfo)`, derselbe Text wie unter „Konto“).
- [ ] Gekoppelt und Konto: beides.
- [ ] Weder Base noch Konto: neu `#flights-setup`: „Zum Senden an Base oder zum Abgleich mit dem Server eine Verbindung einrichten.“ mit Knopf `#flights-open-connections` „Verbindungen öffnen“ (`showPage("settings")`, dann `showSettings("connections")`). Den Text „Mit Base koppeln“ gibt es nicht mehr.
- [ ] Der Hinweis zu den IGC-Dateien am Ende bleibt.

- [ ] **Step 1: Selbsttest umstellen (rot).** 
  - Der Weg „erster Flug auf die Karte“ in `maybe_run`: erste Zeile aufklappen (`.zg-list-row > button`), dann die erste Aktion drücken.
  - Neue Prüfung `check_lists(window)` nach dem Stopp des Flugs (im Lauf ohne Kopplung und Konto): meldet `flights setup: <Text> | button <sichtbar>`, `flight row: buttons in head <n> marks <n> expanded <true/false>` vor und nach dem Tipp, `actions: ` die Texte der Aktionen; dann `loadFlights()` aufrufen und `still expanded: <true/false>`; „Löschen“ einmal drücken, `loadFlights()`, und melden `armed after redraw: <Text des Knopfs>` (erwartet „Löschen“: Ein neu gezeichneter Knopf ist nie scharf); dann `flights-open-connections` drücken → `opens connections: <sub-connections sichtbar und sonst keine>`.
  - Im Lauf mit `VARIO_SMOKE_PAIR`: `pair_and_send` klappt die Zeile auf, bevor es Elemente der Zeile liest; es meldet zusätzlich `send box: <Text von send-new>`.
  - Im Lauf mit `VARIO_SMOKE_SERVER` (Region): `report_regions` meldet je Region `mark` und `actions`; nach dem Laden die Aktion „Ausblenden“ drücken → Marke „ausgeblendet“, Aktion „Einblenden“.

  Run ohne alles · Expected: `flight row:`-Zeile fehlt bzw. Fehler „Cannot read properties of null“.

- [ ] **Step 2: `.zg-list-row` in `design/components.css`**, `python3 scripts/make-tokens.py` (schreibt die Kopien), dann `listRow` und die drei Listen umbauen, `#send-box` wie oben. `refreshFlightsIfChanged` und der 5-s-Takt zeichnen wie heute neu; `openRows` hält die aufgeklappte Zeile.

- [ ] **Step 3: Grün sehen.** Run ohne alles · Expected: `flights setup: Zum Senden an Base … | button true`, `flight row: buttons in head 0 marks 0 expanded false` → `expanded true`, `actions: Ansehen, Löschen`, `still expanded: true`, `armed after redraw: Löschen`, `opens connections: true`, `script errors: []`.

- [ ] **Step 4: Die Wege mit Base, Server und Konto.** `VARIO_SMOKE_PAIR`: `send box: Neue an Base senden (1)`, `sent: 1`, Marke „gesendet“. `VARIO_SMOKE_SERVER` mit Region: Marke „verfügbar“ → nach dem Laden keine → „ausgeblendet“. `VARIO_SMOKE_ACCOUNT` (`VARIO_SMOKE_RUN_S=30`): Zeichen des Abgleichs als Marke, Löschen über die aufgeklappte Zeile löscht am Server, `#flights-sync` zeigt den Stand.

- [ ] **Step 5: Base läuft weiter.** `pnpm --dir apps/base/ui typecheck && pnpm --dir apps/base/ui build` und `python3 scripts/make-tokens.py --check` · Expected: Exit 0 (Base bekommt die neue Klasse, benutzt sie noch nicht).

- [ ] **Step 6: Commit** – „Make Sky's lists expand on tap and tidy the flights page“.

---

### Task 6: Karte: Überlagerungen und Richtungskegel

**Files:**
- Modify: `apps/sky/ui/map.js` (`markerElement`, die Stelle mit `marker.setRotation`), `apps/sky/ui/style.css` (`.map-overlay`, `#follow`, `#thermal`, `#wind-box`, `#landing-hint`, `#saved-flight`, `#map-message`, `#airspace-info`, `.position-marker`), `apps/sky/src-tauri/src/smoke.rs`

**Interfaces:**
- Produces: `FlightMap.markerState() -> { cone: boolean, rotation: number | null }` für den Selbsttest. `FlightMap.setPosition(latitude, longitude, course)` bleibt.

Regeln:
- Standortpunkt: runder Punkt (14 px, Füllung `--ink`, Rand 2,5 px `--paper`, dünner Außenrand `--ink`), davor ein Kegel (Fächer von 60°, 34 px lang, Füllung `--ink` mit 30 % Deckkraft, von der Mitte des Punkts aus). Der Marker dreht sich wie heute auf den Kurs über Grund.
- Ohne Kurs (`course === null`) ist der Kegel versteckt und der Punkt bleibt ungedreht; der letzte Kurs wird nicht weiter gezeigt.
- Überlagerungen: Orte und Inhalte unverändert; Radius `--zg-radius-tile`, Rand 1,5 px `--ink`, Grund `--paper`; „Folgen“ und „Thermik“ an: Grund `--ink`, Schrift `--paper` wie heute. Mindesthöhe der Knöpfe 44 px bleibt.
- Der gespeicherte Flug, Lufträume, Landekreuz, Thermik: unverändert.

- [ ] **Step 1: Selbsttest erweitern (rot).** Im Abschlussbericht `marker: cone <true/false> rotation <Grad>`; dazu vor dem Stopp einmal `FlightMap.setPosition(lat, lon, null)` mit der letzten Position und `marker without course: cone <…>`, danach die echte Position zurück. Run · Expected: Fehler „FlightMap.markerState is not a function“.

- [ ] **Step 2: Marker und Aussehen der Überlagerungen bauen.**

- [ ] **Step 3: Grün sehen.** Expected: `marker: cone true rotation <Zahl>`, `marker without course: cone false`, `tapped airspaces:` und `glide/wind/landing:` wie vorher, `script errors: []`. Mit `VARIO_SMOKE_DARK=1` noch einmal.

- [ ] **Step 4: Commit** – „Show the course as a cone at Sky's position dot“.

---

### Task 7: Reiterleiste, Rest des Aussehens, Doku, Übergabe an den Mac

**Files:**
- Modify: `apps/sky/ui/style.css` (`#tabs`, `h2`, `h3`, `.hint`, Seiten-Grund), `apps/sky/CLAUDE.md`, `README.md`, `PLAN.md`, `docs/superpowers/specs/2026-12-07-ui-runde-design.md` (Abschnitt „Beim Planen von Meilenstein 2 ergänzt“)
- Create: `docs/superpowers/plans/2026-12-07-uebergabe-ui-sky-mac.md`

Regeln:
- Reiterleiste: dünne Linie oben in `--zg-line` statt 2 px `--ink`; aktiver Reiter in Akzent mit 3 px Strich oben, die anderen in `--zg-muted`; Grund `--paper`. Höhe und sichere Ränder bleiben.
- Seiten „Flüge“ und „Einstellungen“: Grund `--zg-ground`, Überschriften `--zg-font-title`. „Instrumente“ und „Karte“: Grund `--paper`.
- In `style.css` steht danach keine Regel mehr, die nichts trifft (entfernte Klassen `.flight …`, `#send-box …` usw. aufräumen): `grep` je Selektor gegen `index.html` und `app.js`.

- [ ] **Step 1: Aussehen fertigstellen**, alle Selbsttest-Wege aus Aufgabe 3, Schritt 4 und der Lauf ohne alles noch einmal, hell und dunkel · Expected: Berichte wie zuvor, `script errors: []`.

- [ ] **Step 2: Volle Prüfung.** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo test -p vario-app && node --test apps/sky/ui/tests/*.test.js && python3 scripts/make-tokens.py --check` · Expected: Exit 0.

- [ ] **Step 3: Doku.** `apps/sky/CLAUDE.md`: neue Statuszeile „UI-Runde, Meilenstein 2“ (was gebaut ist, was nur unter Linux im Selbsttest geprüft ist), Absätze zu Einstellungen (neun Unterseiten, `showSettings`), Listen (aufklappen), Assistenzzeile, `logic.js` und `node --test`; der Befehl in „Arbeitsweise“. `README.md` und `PLAN.md`: Stand. Spec: die Entscheidungen aus „Festlegungen dieses Plans“ unten als Abschnitt „Beim Planen von Meilenstein 2 ergänzt“.

- [ ] **Step 4: Übergabe schreiben** (`…-uebergabe-ui-sky-mac.md`), nach dem Muster von `2026-12-07-uebergabe-ui-grundlage-mac.md`: Schritte am Mac (`cargo test -p vario-app`, `node --test`, Desktop-Selbsttest, `cargo tauri ios build`, Installieren als Update) und die Prüfliste am Gerät:
  1. Update über `main`: Einstellungen, Kopplung, Konto, Regionen, Flüge sind noch da.
  2. Instrumente hell und dunkel in der Sonne lesbar; Assistenzzeile leer, mit fehlender Berechtigung (Standort auf „Nie“ stellen), nach hartem Beenden während einer Aufzeichnung.
  3. Jede der neun Unterseiten: jeder Regler wirkt und bleibt nach Neustart; „Standardwerte“ je Seite; Testtöne.
  4. Flüge: aufklappen, Ansehen, Senden, Löschen (mit Konto: überall); Statuszeile in allen vier Lagen.
  5. Regionen: Laden mit Fortschritt und Abbrechen, Ausblenden/Einblenden, Löschen.
  6. Karte: Kegel in Bewegung, kein Kegel im Stand; alle Überlagerungen; Luftraum antippen.
  7. Luftraumwarnung mit Testluftraum: Banner über allem wie vorher.
  8. Bedienung mit einer Hand und Handschuh: Reiter, Start/Stopp, Quittieren.
  Ergebnisse nach `docs/superpowers/plans/2026-12-07-ergebnis-ui-sky-mac.md`.

- [ ] **Step 5: Commit** – „Finish Sky's new look and hand it over to the Mac“. Danach anhalten, zeigen und fragen, ob der Branch für den Mac gepusht werden soll.

---

## Festlegungen dieses Plans (Claude), zum Gegenlesen

1. **Assistenzzeile:** 56 px hoch, eine Zeile. Rangfolge: fehlende Berechtigung → unterbrochene Aufzeichnung → Hinweis „Standort nur beim Verwenden“ → Landepunkt („Landepunkt ▲ 1,2 km“, Pfeil relativ zum Kurs) → leer. Die ausführlichen Kästen bleiben, stehen aber nur noch am Boden (Vario gestoppt) unter den Kacheln; im Flug zeigt nur die Zeile das Problem.
2. **Farben der Flugansicht:** „Instrumente“ und die Karte behalten Skys kontraststarke Farben (Schwarz/Weiß, 7:1). Die gemeinsamen Farben (Akzent Grün) gelten für „Start“, die Reiter, „Flüge“ und „Einstellungen“.
3. **„Standardwerte“ je Unterseite:** „Vario und Ton“ setzt Steigen, Sinken, Lautstärke, Dämpfung zurück; „Start und Landung“ bekommt einen eigenen Knopf für Ton erst ab Start, Startgeschwindigkeit und Gleitzahl-Zeitraum.
4. **Wo die Luftraum-Teile landen:** „Luftraumdaten“ enthält Dateien, Länder, „Lufträume aktualisieren“ und welche Arten die Karte zeigt; „Luftraumwarnung“ enthält, welche Arten warnen, und die Abstände. Der Wert der Zeile „Luftraumdaten“ ist „2 Dateien · 412 Lufträume“ statt eines Datums (ein Datum kennt Sky heute nicht).
5. **Marken in Listen:** Ein Flug zeigt eine Marke – gekoppelt den Stand bei Base, sonst das Zeichen des Abgleichs; das andere steht aufgeklappt. Eine installierte, aktuelle Region zeigt keine Marke.
6. **Seite „Flüge“ ohne Base und Konto:** ein Satz mit „Verbindungen öffnen“ statt des Knopfs „Mit Base koppeln“.
7. **Standortpunkt:** runder Punkt mit Kegel statt des heutigen Pfeils; ohne Kurs kein Kegel.
8. **Tests:** rechenbare Teile in `ui/logic.js` mit `node --test` (neu in der CI), alles andere wie bisher im Desktop-Selbsttest.
9. **Nicht in diesem Meilenstein:** Symbole in den Einstellungszeilen von Sky (kommen mit dem gemeinsamen Symbolsatz in Meilenstein 3), der Thermikassistent selbst.
