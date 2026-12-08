# UI-Runde, Meilenstein 3 (Base): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base bekommt den Aufbau aus dem Entwurf: eine beschriftete Leiste mit Konto, eine in der Breite verstellbare Seitenleiste, „Karten“ und „Einstellungen“ als Übersichten mit Unterseiten, Listen nach „erst auswählen, dann handeln“ und eine Tour-Ansicht mit Kacheln und einem Reiter „Fotos“.

**Architecture:** Base bleibt eine Seite (Vite, TypeScript ohne Framework). Vorhandene Bedienelemente ziehen mit unveränderter `id` in neue Unterseiten (`<div class="view" id="view-…">`); `Shell` kennt neben den vier Bereichen der Leiste ihre Unterseiten und schaltet genau eine sichtbar. Zwei neue Bausteine tragen die Listen: eine Aktionsleiste unten in der Seitenleiste und ein kleines „⋯“-Menü. Was sich rechnen lässt (Breite der Seitenleiste, Marke und Aktionen einer Region), steht als reine Funktionen in `ui-logic.ts` und wird von Node ohne Browser getestet; alles andere prüfen die vorhandenen Selbsttests mit echten Mausereignissen. Rust wird nicht geändert.

**Tech Stack:** TypeScript 7, Vite 8, MapLibre GL JS 6, Tauri 2; Node 22 (`node --test`, liest `.ts` direkt) für `ui-logic.ts`; Python 3 für `scripts/make-tokens.py`.

**Spec:** `docs/superpowers/specs/2026-12-07-ui-runde-design.md` – vor jeder Aufgabe Abschnitt 3 („Base“), 1.2 („Bausteine“), 1.3 (Base-Teile), 1.5 („Listen“), „Was nicht passieren darf“ und die Abschnitte „Beim Planen von Meilenstein 1/2 ergänzt“ lesen. Bildentwurf: `.superpowers/brainstorm/107911-1796645785/content/base.html` und `listen-aktionen.html`.

## Global Constraints

- Code, Kommentare, Commit-Messages englisch; Texte der Oberfläche deutsch, alle in `apps/base/ui/src/i18n/de.ts` (im HTML nur `data-i18n`).
- Vor jedem Commit, Exit-Status nicht durch Pipes verdecken: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm --dir apps/base/ui typecheck`, `pnpm --dir apps/base/ui build`, `node --test apps/base/ui/tests/*.test.mjs`, `node --test apps/sky/ui/tests/*.test.js`, `python3 scripts/make-tokens.py --check`. Commit-Trailer: `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- **Keine Funktion geht verloren.** Jedes Bedienelement, das bleibt, behält seine `id`. Die Listen „heute → neu“ in den Aufgaben 3, 5, 6, 7 und 8 werden abgehakt; was gestrichen wird, steht dort ausdrücklich.
- **Gespeicherte Werte behalten ihre Schlüssel** (`outdoor.map-style`, `outdoor.airspace`, `outdoor.auto-flying`, `outdoor.flight-pane`, Größe des Fotofensters, alles im Datenordner). Kein Tauri-Kommando ändert Namen oder Parameter; `apps/base/src-tauri` wird nicht angefasst.
- Base bleibt nur dunkel. Farben nur über die Variablen in `style.css` (`:root`) bzw. `--zg-*`; neue feste Farbwerte nur dort.
- Formen: Radius `--zg-radius-tile` (12) für Kacheln und Knöpfe, `--zg-radius-group` (14) für Gruppen. Zahlen in Tabellenziffern. Je sichtbarer Ansicht höchstens eine Hauptaktion in Akzent; Löschen in `--zg-danger` und nie Hauptaktion.
- Die festen Texte aus Meilenstein 1 bleiben wörtlich („● verbunden · … frei“, „○ nicht verbunden“, „○ Freigabe aus“, „● Freigabe an · n Geräte“, „Gerät verbinden“, „‹ Einstellungen“, „Schlüssel falsch“, „Server nicht erreichbar“).
- Selbsttests treiben echte Mausereignisse (`clickElement`, `drag`, `doubleClick` in `diagnostics.ts`), keine direkten Methodenaufrufe für das, was geprüft wird.
- Selbsttests laufen nur mit eigenen Wegwerf-Ordnern: `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_…=… target/debug/zerogrid-base`. Erst bauen (`pnpm --dir apps/base/ui build && cargo build -p zerogrid-base`), dann die fertige Datei starten; das Fenster dabei nicht anklicken. Die laufende Base und der laufende Server des Nutzers werden nicht angehalten.
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel (Beispiele `alex`, `kim`, `192.0.2.0/24`).
- Branch `feature/ui-base` von `main`, PR; pushen nur nach Rückfrage. Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.
- Klar benennen, was nicht mit eigenen Augen gesehen wurde. iOS lässt sich auf diesem Rechner nicht bauen: Die Symbole in Sky (Aufgabe 2) sind nur im Desktop-Selbsttest geprüft.

## Review Focus

1. **Fenster wird schmaler als die doppelte gespeicherte Breite der Seitenleiste, oder im Speicher steht Unsinn** (`"abc"`, `-5`, `99999`). Erwartet: Die Seitenleiste ist nie schmaler als 280 px und nie breiter als das halbe Fenster, die Karte nie 0 breit; die gespeicherte Wunschbreite bleibt und gilt wieder, wenn das Fenster wächst. → Tests in Aufgabe 1 und 4.
2. **Eine Liste wird neu gezeichnet, während eine Zeile gewählt oder ihr „⋯“-Menü offen ist** (Fortschritt beim Bauen/Laden/Hochladen, `publish.refresh()` nach jedem Abgleich, Abgleich der Routen). Erwartet: Auswahl und Aktionsleiste bleiben und zeigen die Aktionen des neuen Zustands; verschwindet die gewählte Zeile, verschwindet die Leiste; kein Knopf wirkt auf eine andere Zeile als die genannte. → Tests in Aufgabe 6 und 7.
3. **Die offene Tour verschwindet oder ändert sich von außen** (Abgleich löscht oder benennt um, Konto wechselt, „Abmelden“, ein Foto kommt nach). Erwartet: Base steht wieder auf der Liste ohne offenes „⋯“-Menü; Name, Kacheln, Anzahl im Reiter „Fotos“ und das Raster folgen ohne Neuladen; ein gerade getippter Name oder Notiztext bleibt. → Tests in Aufgabe 8.
4. **Eine Unterseite wird mitten in einem Vorgang verlassen** (Gebietswahl läuft und man klickt „‹ Karten“ oder einen anderen Eintrag der Leiste; ein Bau startet). Erwartet: Die Gebietswahl endet und der Kartenstil kommt zurück; nach „Bauen“ steht Base auf „Meine Karten“ mit dem Fortschritt in der Zeile. → Tests in Aufgabe 6.
5. **Niemand angemeldet oder Base gesperrt.** Erwartet: Der Konto-Eintrag der Leiste fehlt, „Konto“ in den Einstellungen führt zu „Verbindungen“; „Abmelden“ auf der Seite „Konto“ speichert wie bisher erst, was getippt wurde, und hinter der Anmeldeseite ist kein Menü und keine Aktionsleiste offen. → Tests in Aufgabe 3.
6. **Ziehen am Rand endet außerhalb des Fensters oder über der Karte.** Erwartet: Das Ziehen endet mit dem Loslassen, die Karte fängt währenddessen keine Mausereignisse, kein Text wird markiert. → Test in Aufgabe 4.

## File Structure

| Datei | Verantwortung |
|---|---|
| `apps/base/ui/src/ui-logic.ts` (neu) | Reine Funktionen ohne DOM und ohne Importe zur Laufzeit: `clampSidebar`, `regionRow`. |
| `apps/base/ui/tests/ui-logic.test.mjs` (neu) | `node --test` für `ui-logic.ts`. |
| `design/icons.json` (neu) | Der gemeinsame Symbolsatz (Name → SVG-Inhalt, 24 × 24, nach Lucide). |
| `scripts/make-tokens.py`, `scripts/test_make_tokens.py` | Erzeugen/prüfen zusätzlich `apps/base/ui/src/design/icons.ts` und `apps/sky/ui/design/icons.js`. |
| `apps/base/ui/src/icons.ts` | Bleibt für `svg()`, Foto-, Notiz- und Abgleich-Zeichen; Leiste und Zeilen nehmen den gemeinsamen Satz. |
| `apps/base/ui/src/shell.ts` | Leiste mit Beschriftung und Konto-Eintrag, Bereiche und Unterseiten, Start mit „Touren“. |
| `apps/base/ui/src/sidebar-size.ts` (neu) | Griff am rechten Rand der Seitenleiste: Ziehen, Doppelklick, Speichern. Muster: `photo-size.ts`. |
| `apps/base/ui/src/action-bar.ts` (neu) | Aktionsleiste unten in der Seitenleiste und das „⋯“-Menü. |
| `apps/base/ui/src/settings.ts` | Übersicht „Einstellungen“ (fünf Zeilen) und Übersicht „Karten“ (drei Zeilen) mit ihren Werten. |
| `apps/base/ui/src/regions.ts`, `publish.ts` | „Meine Karten“ und „Nur auf dem Server“ als Listen mit Auswahl; liefern Aktionen statt Knöpfe in der Zeile. |
| `apps/base/ui/src/route.ts` | Routenliste mit Auswahl. |
| `apps/base/ui/src/tours.ts`, `photos.ts` | Tour-Ansicht (Kopf, Kacheln, Reiter, Fuß), Raster im Reiter „Fotos“. |
| `apps/base/ui/src/account.ts` | Kontomenü entfällt; „Abmelden“ auf der Seite „Konto“; Sätze zu den beiden Codes. |
| `apps/base/ui/index.html`, `src/style.css`, `src/i18n/de.ts`, `src/main.ts` | Aufbau, Aussehen, Texte, Verdrahtung. |
| `design/components.css` | Neu: `.zg-list-row[data-selected]`, `.zg-action-bar`, `.zg-menu`, `.zg-tiles`, `.zg-seg`. Kopien über `python3 scripts/make-tokens.py`. |
| `apps/base/ui/src/diagnostics.ts` und `*-selftest.ts` | Selbsttests auf die neuen Orte umstellen, neue Prüfungen. |
| `apps/sky/ui/index.html`, `app.js`, `src-tauri/src/smoke.rs` | Symbole in den Einstellungszeilen (aus Meilenstein 2 verschoben). |
| `.github/workflows/ci.yml`, `README.md`, `PLAN.md`, Spec | Test in der CI, Stand, Bedienung, „Beim Planen von Meilenstein 3 ergänzt“. |

---

### Task 1: Reine Logik (`ui-logic.ts`) mit Node-Tests

**Files:**
- Create: `apps/base/ui/src/ui-logic.ts`, `apps/base/ui/tests/ui-logic.test.mjs`
- Modify: `.github/workflows/ci.yml`

**Interfaces:**
- Produces:
  - `SIDEBAR_DEFAULT = 340`, `SIDEBAR_MIN = 280`.
  - `clampSidebar(wanted: number, windowWidth: number): number` – auf ganze Pixel, mindestens 280, höchstens `Math.floor(windowWidth / 2)`; ist das halbe Fenster schmaler als 280, gilt 280. `NaN`/nicht endlich → wie `SIDEBAR_DEFAULT`.
  - `parseSidebar(saved: string | null): number` – die gespeicherte Wunschbreite; `null`, leer, keine Zahl, ≤ 0 → `SIDEBAR_DEFAULT`.
  - `type RegionAction = "show" | "download" | "update" | "build" | "rebuild" | "publish" | "publish_update" | "hide" | "unhide" | "unpublish" | "delete" | "cancel_build" | "cancel_download" | "cancel_publish"`
  - `type RegionMark = "update_available" | "hidden" | "server_older" | "server_newer" | "on_server" | "only_here" | "not_built" | "available"`
  - `type ServerState = "none" | "unknown" | "not_published" | "current" | "server_older" | "server_newer" | "busy"` (`none`: keine Serveradresse; `unknown`: Server antwortet nicht; `busy`: wird hochgeladen oder wartet).
  - `interface RegionRowInput { state: "not_built" | "available" | "downloading" | "installed" | "update_available"; enabled: boolean; buildable: boolean; hasFiles: boolean; building: boolean; server: ServerState }`
  - `interface RegionRowView { mark: RegionMark | null; inRow: RegionAction | null; primary: RegionAction | null; actions: RegionAction[]; menu: RegionAction[] }`
  - `regionRow(input: RegionRowInput): RegionRowView`

Regeln für `regionRow` (Spec 1.5 und 3.2):

| Lage | `inRow` | `primary` | weitere (in dieser Reihenfolge) | `menu` |
|---|---|---|---|---|
| `building` | `cancel_build` | – | – | – |
| `downloading` | `cancel_download` | – | – | – |
| `not_built` | – | `build` | – | `delete` |
| `available` | – | `download` | – | – |
| installiert, `server: "busy"` | `cancel_publish` | `show` | – | `hide`/`unhide` |
| `installed` | – | `show` | Server-Aktion, `rebuild` | `hide`/`unhide`, `unpublish`, `delete` |
| `update_available` | – | `update` | `show`, Server-Aktion, `rebuild` | wie `installed` |

- Server-Aktion: `publish` bei `not_published`, `unknown`, `server_newer`; `publish_update` bei `server_older`; keine bei `none`, `current` oder `hasFiles === false`. `rebuild` nur bei `buildable`. `unpublish` nur bei `current`.
- Höchstens zwei weitere Aktionen neben der Hauptaktion; was darüber hinausgeht, steht am Anfang von `menu`.
- Marke, die erste zutreffende: `not_built` → `available` → `update_available` → `hidden` (installiert und `!enabled`) → `server_older` → `server_newer` → `on_server` (`current`) → `only_here` (`not_published`) → keine. Während `building`/`downloading` keine Marke (die Zeile zeigt den Fortschritt), außer `hidden`.

- [ ] **Step 1: Tests schreiben** in `apps/base/ui/tests/ui-logic.test.mjs` (`node:test`, `node:assert/strict`, `import { … } from "../src/ui-logic.ts"`):
  - `clampSidebar(340, 1600) === 340`, `clampSidebar(100, 1600) === 280`, `clampSidebar(900, 1600) === 800`, `clampSidebar(400, 500) === 280`, `clampSidebar(NaN, 1600) === 340`, `clampSidebar(412.6, 1600) === 413`.
  - `parseSidebar(null) === 340`, `parseSidebar("abc") === 340`, `parseSidebar("-5") === 340`, `parseSidebar("99999") === 99999` (das Begrenzen macht `clampSidebar`), `parseSidebar("412") === 412`.
  - `regionRow`: jede Zeile der Tabelle mit `deepEqual` auf die ganze Ansicht; dazu: `update_available` + `not_published` + `buildable` → `primary: "update"`, `actions: ["show", "publish"]`, `menu` beginnt mit `"rebuild"`; `installed` + `current` → `mark: "on_server"`, `menu` enthält `"unpublish"`; `installed` + `!enabled` + `server_older` → `mark: "hidden"`, `menu[0] === "unhide"`; `installed` + `hasFiles: false` + `not_published` → keine Server-Aktion; `building` + `!enabled` → `mark: "hidden"`, `inRow: "cancel_build"`, `primary: null`; für alle Kombinationen der Eingabe (drei Schleifen) gilt `actions.length <= 2`, `delete` nie in `actions` und nie `primary`, keine Aktion doppelt.

- [ ] **Step 2: Rot sehen.** Run: `node --test apps/base/ui/tests/*.test.mjs` · Expected: FAIL, „Cannot find module … ui-logic.ts“.

- [ ] **Step 3: `ui-logic.ts` schreiben.** Nur `export function`/`export const`/`export type`/`export interface`, keine Importe außer `import type`, keine `enum`s (Node entfernt die Typen nur).

- [ ] **Step 4: Grün sehen.** Run: `node --test apps/base/ui/tests/*.test.mjs && pnpm --dir apps/base/ui typecheck` · Expected: `fail 0`, Exit 0.

- [ ] **Step 5: CI.** In `ci.yml` nach „Display logic of Sky“ den Schritt „Display logic of Base“: `node --test apps/base/ui/tests/*.test.mjs`.

- [ ] **Step 6: Commit** – „Add tested display logic for Base's new views“.

---

### Task 2: Gemeinsamer Symbolsatz für Base und Sky

**Files:**
- Create: `design/icons.json`; erzeugt: `apps/base/ui/src/design/icons.ts`, `apps/sky/ui/design/icons.js`
- Modify: `scripts/make-tokens.py`, `scripts/test_make_tokens.py`, `design/README.md`, `apps/base/ui/src/icons.ts`, `apps/sky/ui/index.html`, `apps/sky/ui/app.js`, `apps/sky/ui/style.css`, `apps/sky/src-tauri/src/smoke.rs`

**Interfaces:**
- Produces:
  - `design/icons.json`: `{ "<name>": "<SVG-Inhalt für viewBox 0 0 24 24>" }` mit den Namen `account`, `connections`, `server`, `base`, `map`, `tour`, `route`, `flight`, `photo`, `voice`, `text`, `settings`, `speech`, `advanced`, `about`, `build`, `airspace`, `vario`, `warning`, `takeoff`, `thermal`, `sensors`, `more`. Formen nach Lucide (ISC), Strich 2, rund; `account`, `connections`, `map` (heute `ICONS.plan`), `tour`, `settings`, `voice`, `text` sind die heutigen aus `icons.ts`.
  - Base: `export const ZG_ICONS: Record<ZgIcon, string>` und `export type ZgIcon` in `src/design/icons.ts`; in `icons.ts` `export function icon(name: ZgIcon, size = 22): string` (umschließt mit dem vorhandenen `svg()`).
  - Sky: `const ZgIcons = { svg(name, size = 20) -> string, names: [...] }` in `design/icons.js` (als Skript geladen, kein Modul).

- [ ] **Step 1: Test schreiben (rot).** In `scripts/test_make_tokens.py`: Die Ausgaben enthalten beide Symboldateien; jeder der 23 Namen kommt in beiden vor; kein Symbol enthält `<script`, `<svg` oder `"` außerhalb von Attributwerten, die die Ausgabe nicht maskiert. Run: `python3 -m unittest scripts/test_make_tokens.py` · Expected: FAIL (Dateien fehlen in `outputs()`).

- [ ] **Step 2: `design/icons.json` anlegen, `make-tokens.py` erweitern** (`render_icons_ts`, `render_icons_js`, beide in `outputs()`), `python3 scripts/make-tokens.py` laufen lassen, `design/README.md` um zwei Sätze ergänzen. Run: `python3 -m unittest scripts/test_make_tokens.py && python3 scripts/make-tokens.py --check` · Expected: OK, Exit 0.

- [ ] **Step 3: Base umstellen.** `ICONS` (Leiste) und `SETTINGS_ICONS` in `icons.ts` nehmen ihre Formen aus `ZG_ICONS` (`plan` → `route`, `tours` → `tour`, `maps` → `map`, `settings` → `settings`); `NOTE_PATHS` bleibt, weil die Karte die Pfade einzeln braucht. Run: `pnpm --dir apps/base/ui typecheck && pnpm --dir apps/base/ui build` · Expected: Exit 0.

- [ ] **Step 4: Sky, Selbsttest (rot).** In `smoke.rs`, `check_settings`: `row icons: <Anzahl der .zg-row mit einem svg>`. Run: `cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 target/debug/vario-app` · Expected: `row icons: 0`.

- [ ] **Step 5: Sky, Symbole einbauen.** In `index.html` `<script src="design/icons.js"></script>` vor `logic.js`; jede der neun Zeilen bekommt vor `.zg-row-text` `<span class="zg-row-icon" data-icon="…"></span>` (`account`, `connections`, `vario`, `warning`, `takeoff`, `map`, `thermal`, `airspace`, `sensors`); `app.js` füllt beim Start alle `[data-icon]`. Run wie Step 4 · Expected: `row icons: 9`, alle übrigen Zeilen des Berichts wie vorher, `script errors: []`. Dazu `VARIO_SMOKE_DARK=1` einmal.

- [ ] **Step 6: Commit** – „Share one icon set between Base and Sky“.

---

### Task 3: Leiste, Konto-Eintrag, Bereiche mit Unterseiten

**Files:**
- Modify: `apps/base/ui/index.html` (`#rail`, Kopf der Seitenleiste, `#view-account`), `src/shell.ts`, `src/account.ts`, `src/main.ts`, `src/settings.ts`, `src/style.css`, `src/i18n/de.ts`, `src/diagnostics.ts` (`shellSelfTest`, `openView`), `src/account-selftest.ts`, `src/sync-selftest.ts`

**Interfaces:**
- Produces (`shell.ts`):
  - `type ViewName = "plan" | "tours" | "maps" | "settings"` (bleibt), `const START_VIEW: ViewName = "tours"`.
  - `type Section = ViewName | "account" | "connections" | "speech" | "advanced" | "about" | "maps-regions" | "maps-build" | "maps-airspace"`.
  - `parentOf(section: Section): ViewName` – `settings` für die fünf Unterseiten der Einstellungen, `maps` für die drei von „Karten“, sonst der Bereich selbst.
  - `Shell.show(section)`, `Shell.current()`, `Shell.setBadge(view, on)` wie heute; neu `Shell.setAccount(name: string | null)` (Konto-Eintrag der Leiste; `null` blendet ihn aus) und im Konstruktor ein zweites Argument `onAccount: () => void` (Klick auf den Eintrag).
  - Jede Unterseite ist `<div class="view" id="view-<section>" hidden>` und beginnt mit `<button class="zg-back" data-back type="button">`; `Shell` verdrahtet alle `[data-back]` auf `show(parentOf(...))` und beschriftet sie mit „‹ Einstellungen“ bzw. „‹ Karten“. Die Titel (`#view-title`) kommen aus `title.<section>` in `de.ts`.
  - `initialView`, `Shell.saved()` und das Schreiben von `zerogrid.base.view` entfallen.

Leiste (Spec 3.1), 64 px breit:

```html
<nav id="rail">
  <button id="rail-plan" class="rail-button" data-view="plan" type="button"></button>
  <button id="rail-tours" class="rail-button" data-view="tours" type="button"></button>
  <button id="rail-maps" class="rail-button" data-view="maps" type="button"></button>
  <button id="rail-settings" class="rail-button bottom" data-view="settings" type="button"></button>
  <button id="rail-account" class="rail-button" type="button" hidden></button>
</nav>
```

- Jeder Eintrag: Symbol (20 px) über der Beschriftung (10 px, eine Zeile, Auslassungspunkte); „Einstellungen“ ungekürzt, wenn es bei 64 px passt, sonst `nav.settings.short` „Einstell.“. Aktiv: Grund `--selected`, Schrift `--accent` (wie im Bildentwurf, nicht mehr voll in Akzent). Der Punkt für eine laufende Aufzeichnung (`.badge`) bleibt an „Einstellungen“.
- `rail-account`: Symbol `account`, darunter der Anzeigename; `title` und `aria-label` „Konto: {name}“ (`account.menu`). Nie `aria-pressed="true"`; in „Konto“ bleibt „Einstellungen“ gedrückt wie heute.
- `rail-settings` ist gedrückt, wenn `parentOf(current) === "settings"`, `rail-maps` entsprechend.
- Base startet immer mit `START_VIEW`; wo `main.ts` heute `Shell.saved()` benutzt (Konto geht weg, während „Konto“ offen ist), gilt `"settings"`.

**Heute → neu** (abhaken):
- [ ] `account-menu-box`, `account-menu`, `account-menu-list`, `account-open`: **gestrichen** (Spec 3.1); ihr Code in `AccountPanel` (`toggleMenu`, die Hörer auf `document`) und ihr CSS entfallen. Ersatz: `rail-account`.
- [ ] `account-lock` („Abmelden“): zieht als eigener Knopf in `#account-panel`, in die Zeile mit `account-change-password` und `account-remove`, als letzter; `id` und Verhalten (`host.lock`) bleiben.
- [ ] `view-title`, `recovery`, `message`: bleiben, wo sie sind.
- [ ] `rail-plan`, `rail-tours`, `rail-maps`, `rail-settings`: bleiben, mit Beschriftung.
- [ ] `connections-back`, `account-section-back`: bleiben mit ihrer `id`, bekommen `data-back`; `SettingsOverview` verdrahtet sie nicht mehr selbst.

- [ ] **Step 1: Selbsttest umstellen (rot).** `shellSelfTest` meldet zusätzlich bzw. statt `initial_view_fallback`/`remembered`:
  - `start_view`: der vor dem ersten Klick sichtbare Bereich (erwartet `"tours"`), auch wenn vorher `localStorage["zerogrid.base.view"] = "maps"` gesetzt war (der Test setzt es und lädt die Seite einmal neu, Muster `reloadWith` in `diagnostics.ts`),
  - `rail_labels`: die Texte der vier Einträge (`["Planen", "Touren", "Karten", "Einstellungen"]` oder mit „Einstell.“), `rail_width` (64), `rail_account_hidden` (ohne Konto `true`),
  - `account_menu_gone`: `document.getElementById("account-menu") === null`,
  - `pressed_colour_ok`: Kontrast der Schrift des aktiven Eintrags gegen seinen Grund ≥ 4,5.
  
  In `account-selftest.ts` und `sync-selftest.ts`: jeder Weg über `account-menu`/`account-open` geht über `rail-account` (echter Klick), jeder über `account-lock` öffnet erst „Konto“ und klickt dort; neu im Bericht von `OUTDOOR_SELFTEST_ACCOUNTS`: `rail_account` (der Name nach dem Anmelden), `rail_account_after_lock` (`hidden`), `lock_in_panel` (`#account-panel` enthält `account-lock`), `nothing_open_behind_gate` (keine sichtbare `.zg-menu`, keine `.zg-action-bar`).

  Run: `pnpm --dir apps/base/ui build && cargo build -p zerogrid-base && T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_SHELL=1 target/debug/zerogrid-base` · Expected: `ok: false`, `start_view: "plan"`.

- [ ] **Step 2: Leiste, `Shell` und Konto umbauen.** `main.ts`: `shell.setAccount(...)` in `showAccountRow`; der Rückruf der `Shell` nimmt `parentOf(section)` für alles, was heute den Bereich prüft (`route.setActive`, `search.setActive`, `view.setTrackVisible`, `photos`, `notes`, `flightLog`, `flightPane`, `applyAutoStyle`, `speech.refresh`, `publish.refresh`); `regions.setActive(section === "maps-build")`.

- [ ] **Step 3: Grün sehen.** Derselbe Lauf · Expected: `ok: true`, `start_view: "tours"`, `rail_width: 64`, `account_menu_gone: true`, je Bereich `layout_problems: []`. Dann `OUTDOOR_SELFTEST_CONNECTIONS=1` (unverändert `ok: true`) und `OUTDOOR_SELFTEST_ACCOUNTS`/`OUTDOOR_SELFTEST_SYNC` gegen einen Wegwerf-Server (Befehle in `README.md`, Abschnitte „Konten“ und „Abgleich“) · Expected: `ok: true` mit den neuen Feldern.

- [ ] **Step 4: Commit** – „Label Base's rail, move the account into it and start with tours“.

---

### Task 4: Seitenleiste in der Breite verstellbar

**Files:**
- Create: `apps/base/ui/src/sidebar-size.ts`
- Modify: `apps/base/ui/index.html` (ein `<div id="sidebar-grip">` zwischen `#sidebar` und `#main-column`), `src/main.ts`, `src/style.css`, `src/diagnostics.ts` (`shellSelfTest`)

**Interfaces:**
- Consumes: `clampSidebar`, `parseSidebar`, `SIDEBAR_DEFAULT` (Aufgabe 1).
- Produces: `class SidebarSize { constructor(sidebar: HTMLElement, grip: HTMLElement, onResize: () => void) }`; Schlüssel `zerogrid.base.sidebar-width` (die Wunschbreite in Pixeln).

Regeln (Spec 3.1):
- Der Griff ist 8 px breit, liegt über der Kante (halb über der Karte), Zeiger `col-resize`; beim Überfahren und beim Ziehen ein 4 px breiter Strich in Akzent.
- Ziehen setzt die Breite auf `clampSidebar(Zeiger − linke Kante der Seitenleiste, innerWidth)`; `mousemove`/`mouseup` hängen am `window`, während des Ziehens trägt `body` die Klasse `resizing` (kein Markieren, `#map` ohne Zeigerereignisse, wie `#map-wrap.resizing`). Gespeichert wird beim Loslassen.
- Doppelklick setzt auf `SIDEBAR_DEFAULT` und speichert.
- Bei `resize` des Fensters gilt `clampSidebar(Wunschbreite, innerWidth)`; die Wunschbreite im Speicher ändert sich dadurch nicht.
- Nach jeder Änderung `onResize()` (→ `view.resize()`); das Fotofenster und die Flugleiste folgen der Karte von selbst.
- Tastatur: Der Griff ist `role="separator"`, `aria-orientation="vertical"`, `tabindex="0"`; Pfeil links/rechts ändert um 16 px, `Home` stellt die Standardbreite her.

- [ ] **Step 1: Selbsttest erweitern (rot).** In `shellSelfTest`, mit `drag` und `doubleClick` aus `diagnostics.ts`:
  - `sidebar_default` (340), nach `drag(grip, +120, 0)` `sidebar_dragged` (460) und `sidebar_saved` (`"460"`), `map_follows` (linke Kante von `#map` = rechte Kante der Seitenleiste, vor und nach dem Ziehen),
  - `sidebar_min` nach `drag(grip, −2000, 0)` (280), `sidebar_max` nach `drag(grip, +5000, 0)` (`Math.floor(innerWidth / 2)`),
  - `drag_released_over_map`: Ziehen mit `release: false`, dann `mouseup` auf `#map` → `body` hat `resizing` nicht mehr, ein folgendes `mousemove` ändert die Breite nicht,
  - `sidebar_reset` nach `doubleClick(grip)` (340),
  - `sidebar_bad_value`: `localStorage` auf `"abc"`, Seite neu laden → 340.
  
  Run wie in Aufgabe 3 · Expected: Fehler „sidebar-grip“ nicht gefunden.

- [ ] **Step 2: `SidebarSize` bauen und in `main.ts` anlegen.**

- [ ] **Step 3: Grün sehen.** Expected: die Werte oben, `ok: true`. Dann `OUTDOOR_SELFTEST_TOURS=fixtures/tours/zugspitze-mini.zip` (mit `OUTDOOR_WHISPER=apps/base/src-tauri/tests/fixtures/fake-whisper.sh` und der leeren Modelldatei, siehe `README.md`) · Expected: `ok: true` (das Fotofenster rechnet weiter richtig).

- [ ] **Step 4: Commit** – „Let Base's sidebar be resized at its edge“.

---

### Task 5: Einstellungen: Spracherkennung, Erweitert, Über; die zwei Codes erklären

**Files:**
- Modify: `apps/base/ui/index.html` (`#view-settings`, neue `#view-speech`, `#view-advanced`, `#view-about`, `#pair-dialog`, `#account-device-code`), `src/settings.ts`, `src/speech.ts`, `src/main.ts`, `src/i18n/de.ts`, `src/style.css`, `src/diagnostics.ts` (`connectionsSelfTest`)

**Interfaces:**
- Consumes: `Section`, `[data-back]` (Aufgabe 3), `icon()` (Aufgabe 2).
- Produces: `SettingsOverview.setSpeech(text: string)`, `SettingsOverview.setAdvanced(text: string)`; `SettingsHost.open(section: "account" | "connections" | "speech" | "advanced" | "about")`; `SpeechSettings` meldet seinen Kurzstand über einen neuen Host-Rückruf `stateChanged(text: string)`.

Übersicht `#view-settings` (nur noch Zeilen):

| Gruppe | Zeile (`id`) | Wert | Unterseite |
|---|---|---|---|
| 1 | `settings-account`, `settings-connections` | wie heute | `view-account`, `view-connections` |
| 2 | `settings-speech` „Spracherkennung“ | „bereit“ / „Modell fehlt“ / „whisper-cli fehlt“ / „wird geladen … n %“ | `view-speech` |
| 2 | `settings-advanced` „Erweitert“ | „Aufzeichnung läuft“ bzw. „Aufzeichnung unterbrochen“, sonst „GPS-Wiedergabe, Aufzeichnung“ | `view-advanced` |
| 2 | `settings-about` „Über ZeroGrid“ | – | `view-about` |

**Heute → neu** (alle `id`s bleiben; abhaken):
- [ ] `view-speech`: der Block `#speech` ganz (`speech-status`, `speech-help`, `whisper-download`, `whisper-cancel`, `whisper-progress`, `whisper-language`).
- [ ] `view-advanced`: der Block `#tools` ganz (`activity`, `rec-start`, `rec-pause`, `rec-resume`, `rec-stop`, `rec-phase`, `live-stats`, `loc-replay`, `loc-speed`, `loc-gpsd`, `loc-stop`, `follow`, `loc-status`); die Überschrift „Werkzeuge“ entfällt (der Titel der Seite ist „Erweitert“).
- [ ] `view-about`: der Inhalt von `#about` (`about-attribution`, die drei Sätze), nicht mehr als `<details>`.
- [ ] `tours.gpxActivity` liest weiter `#activity`.
- [ ] `view-connections` (Server: `publish-status`, `publish-address`, `publish-key`, `publish-check`, `account-first-login`, `account-first-invite`; Heimnetz: `share-state`, `pair-open`, `share-on`, `share-autostart`, `share-port`, `share-none`, `share-address`, `share-url`, `share-url-copy`, `share-firewall`, `share-firewall-copy`, `device-list`) und `view-account` (`account-notice`, `account-line`, `account-sync`, `account-devices`, `account-add-device`, `account-device-code`, `account-change-password`, `account-remove`, `account-password-form`, `account-panel-message`) bleiben, wie sie sind; dazu kommen nur die Sätze unten und `account-lock` (Aufgabe 3).
- [ ] Die Anmeldeseite (`account-gate`) und die Dialoge `account-confirm`, `account-remove-dialog` bleiben unverändert.

**Die zwei Codes** (Entscheidung des Nutzers vom 2026-12-07: in jedem Dialog sagen, wofür der Code ist). Feste Texte:
- `pair.title`: „Gerät verbinden · Heimnetz“. Neu `pair.purpose`, erste Zeile im Dialog, vor `pair-steps`: „Dieser Code verbindet Trail oder Sky mit dieser Base im selben WLAN: Karten und Routen laden, Touren und Flüge herschicken – ohne Server.“ Neu `pair.other`, letzte Zeile vor den Knöpfen, als Hinweis: „Für das Konto unterwegs: Einstellungen → Konto → „Gerät hinzufügen“.“
- `#account-device-code` bekommt eine Überschrift `account.device_code.title` „Gerät am Konto anmelden · Server“, darunter `account.device_code.purpose`: „Dieser Code meldet Trail oder Sky an deinem Konto am Server an, für den Abgleich unterwegs. Am Gerät: Einstellungen → Konto → „Code scannen“.“ und am Ende `account.device_code.other`: „Zum Senden im Heimnetz ohne Server: Einstellungen → Verbindungen → „Gerät verbinden“.“
- Die Knöpfe heißen weiter „Gerät verbinden“ und „Gerät hinzufügen“ (Spec 1.3); unter jedem steht in Nebentext ein halber Satz: `pair.open.hint` „im Heimnetz, ohne Server“ und `account.add_device.hint` „am Konto, über den Server“.

- [ ] **Step 1: Selbsttest umstellen (rot).** `connectionsSelfTest`:
  - `first_rows` wird zu `rows` (alle fünf Titel in Reihenfolge), `only_rows` (`#view-settings` enthält kein `input`, `select`, `section`),
  - `subpages`: für `speech`, `advanced`, `about` die Zeile klicken → genau eine `.view` sichtbar, Titel, „‹ Einstellungen“ führt zurück,
  - `moved`: je Unterseite, ob sie alle ihre `id`s aus den Listen oben enthält,
  - `pair_purpose`, `pair_other` (Texte im offenen Dialog), `pair_hint`,
  - `advanced_value` (ohne Aufzeichnung „GPS-Wiedergabe, Aufzeichnung“).
  
  In `OUTDOOR_SELFTEST_ACCOUNTS` nach „Gerät hinzufügen“: `device_code_title`, `device_code_purpose`. Der Lauf `OUTDOOR_SELFTEST=<gpx>` (Aufzeichnung über die Oberfläche) öffnet „Erweitert“ über Leiste und Zeile, bevor er `rec-start` klickt, und meldet `advanced_value_while_recording` („Aufzeichnung läuft“).
  
  Run: `… OUTDOOR_SELFTEST_CONNECTIONS=1 target/debug/zerogrid-base` · Expected: `ok: false`, `rows` hat zwei Einträge.

- [ ] **Step 2: Umbauen.** `main.ts`: `markTools()` setzt zusätzlich `settings.setAdvanced(...)`; `speech.refresh()` läuft bei `tours`, `settings` und `speech`.

- [ ] **Step 3: Grün sehen.** `OUTDOOR_SELFTEST_CONNECTIONS=1` · Expected: `ok: true`, `rows: ["Konto","Verbindungen","Spracherkennung","Erweitert","Über ZeroGrid"]`, `only_rows: true`, `moved` nur `true`. `OUTDOOR_SELFTEST=testdata/<eine .gpx>` (Datei wie in `README.md`) · Expected: `ok: true`. `OUTDOOR_SELFTEST_TOURS=…` mit `OUTDOOR_WHISPER=/nonexistent` · Expected: `ok: true` (die Einstellungen nennen den Grund auf der Unterseite).

- [ ] **Step 4: Commit** – „Split Base's settings into pages and say what each code is for“.

---

### Task 6: Aktionsleiste, „⋯“-Menü und „Karten“

**Files:**
- Create: `apps/base/ui/src/action-bar.ts`
- Modify: `design/components.css` (+ Kopien über `python3 scripts/make-tokens.py`), `apps/base/ui/index.html` (`#view-maps`, neue `#view-maps-regions`, `#view-maps-build`, `#view-maps-airspace`, `#action-bar` vor `#message`), `src/regions.ts`, `src/publish.ts`, `src/airspace.ts`, `src/settings.ts`, `src/main.ts`, `src/i18n/de.ts`, `src/style.css`, `src/diagnostics.ts` (`regionsSelfTest`, `buildSelfTest`, `publishSelfTest`, `shellSelfTest`, `flightmap-selftest.ts`)

**Interfaces:**
- Consumes: `regionRow`, `RegionAction`, `RegionMark` (Aufgabe 1); `Section` (Aufgabe 3).
- Produces (`action-bar.ts`):
  - `interface BarAction { id: string; label: string; run: () => void; disabled?: string /* der Grund, als title */; danger?: boolean }`
  - `interface BarContent { owner: string; key: string; title: string; note?: string; error?: string; log?: string; primary?: BarAction; actions: BarAction[]; menu: BarAction[] }`
  - `class ActionBar { show(content: BarContent): void; hide(owner?: string): void; shown(): { owner: string; key: string } | null }` – `show` mit demselben `owner` und `key` ersetzt den Inhalt, ohne ein offenes Menü zu schließen, wenn dessen Einträge gleich geblieben sind; `hide(owner)` blendet nur aus, wenn die Leiste diesem Besitzer gehört.
  - `function openMenu(anchor: HTMLElement, items: BarAction[]): void`, `function closeMenu(): void` – ein Menü zur Zeit; schließt bei Klick daneben, `Escape`, Wahl eines Eintrags, Wechsel des Bereichs (`main.ts` ruft `closeMenu()` und `actionBar.hide()` im Rückruf der `Shell` und in `accountChanged`).
  - Jeder Knopf der Leiste trägt `data-action="<id>"`, „⋯“ die `id` `action-more`; Einträge des Menüs `role="menuitem"` und `data-action`.
- Produces (`regions.ts`): `RegionsPanel.select(id: string | null)`, `RegionsPanel.summary(): string` („4 Regionen · 5,7 GB“, „1 Region · …“, „Keine Region“; gezählt werden installierte), Host neu `showBar(content: BarContent | null)`, `opened(section: "maps-regions")`.
- Produces (`publish.ts`): `PublishPanel.serverState(id: string): ServerState`, `PublishPanel.run(action: "publish" | "publish_update" | "unpublish" | "cancel_publish", region: RegionInfo): void`, `PublishPanel.note(id): { text: string; percent: number | null; error: string | null; blocked: string | null }`; `stateOf` und `element` entfallen. „Nur auf dem Server“ wird eine Liste mit Auswahl (`owner: "server-only"`), Aktion „Vom Server entfernen“.

Aufbau (Spec 3.2, Unterseiten wie im Bildentwurf):

| Zeile in `#view-maps` (`id`) | Wert | Unterseite |
|---|---|---|
| `maps-row-regions` „Meine Karten“ | `regions.summary()` | `view-maps-regions` |
| `maps-row-build` „Neue Karte bauen“ | „Vorlage und Gebiet wählen“ bzw. „wird gebaut: {name}“ | `view-maps-build` |
| `maps-row-airspace` „Lufträume“ | „Stand {Datum}“ bzw. „Noch nicht geladen“ (aus `AirspacePanel`, neu `summary()`) | `view-maps-airspace` |

**Heute → neu** (alle `id`s bleiben, wo nicht „gestrichen“ steht; abhaken):
- [ ] `view-maps-regions`: `region-list`, darunter `publish-server-only` mit `publish-server-only-list`, am Ende ein `<details id="catalog">` „Katalog“ mit `catalog-source`, `catalog-choose`, `catalog-apply`, `catalog-hint` (offen, solange kein Katalog eingestellt ist oder er einen Fehler meldet).
- [ ] `view-maps-build`: der Block `#build` (`build-pick`, `build-name`, `build-template`, `build-template-hint`, `build-estimate`, `build-start`, `build-hint`); die Überschrift heißt „Neue Karte“ statt „Neue Region“ nur im Titel der Seite, die Texte im Block bleiben.
- [ ] `view-maps-airspace`: der Block `#airspace-section` ganz (`airspace-countries`, `airspace-update`, `airspace-loaded`, `airspace-results`, beide Hinweise).
- [ ] `airspace-load` (Verweis im Kartenmenü) öffnet `maps-airspace` statt zu scrollen.
- [ ] Zeile einer Region: Name, Fakten (`<Vorlage> · <Größe>`), eine Marke nach `regionRow`; Texte der Marken: „neuere Version verfügbar“, „ausgeblendet“, „Server hat ältere Version“, „Server hat neuere Version“, „auf dem Server“, „nur hier“, „nicht gebaut“, „nicht geladen“. Ausgeblendete Zeilen gedämpft (`data-dimmed`).
- [ ] Schalter „Anzeigen“ (`.region-enabled`): **gestrichen**, wird „Ausblenden“ / „Einblenden“ im „⋯“-Menü.
- [ ] „Hinzoomen“ → „Anzeigen“ (Hauptaktion). „Herunterladen“, „Aktualisieren“, „Bauen“, „Neu bauen“, „Veröffentlichen“, „Auf Server aktualisieren“ (heute „Aktualisieren“ im Server-Teil), „Vom Server entfernen“, „Löschen“: Aktionen nach `regionRow`; gesperrte Aktionen (kein Bau möglich, Server meldet ein Problem, wird gerade entfernt) sind grau mit dem Grund als `title`, wie heute.
- [ ] „Abbrechen“ (Bau, Laden, Hochladen) und der Fortschritt stehen in der Zeile, auch ohne Auswahl (`inRow`); `onProgress` und `PublishPanel.onProgress` ändern weiter nur Balken und Text, ohne die Liste neu zu bauen.
- [ ] Der Text des Servers (`publish-text`, z. B. „Wartet …“, „Wird geprüft …“), ein Fehler (`publish-error`) und das Protokoll eines gescheiterten Baus (`details`/`pre`) stehen in der Aktionsleiste über den Knöpfen (`note`, `error`, `log`); die Zeile zeigt bei Fehler die Marke „Fehler“ in Gefahrfarbe statt ihrer Marke.
- [ ] „Löschen“ einer Region fragt neu nach (`maps.delete.confirm` „{name} von diesem Rechner löschen?“), weil der Knopf nicht mehr neben dem Namen steht.

Regeln:
- Klick auf eine Zeile wählt sie (`data-selected`, `aria-selected`), ein zweiter Klick oder `Escape` hebt die Auswahl auf; eine andere Unterseite oder ein anderer Bereich ebenfalls. Ohne Auswahl ist `#action-bar` versteckt.
- `#action-bar` klebt unten in der Seitenleiste (`position: sticky; bottom: 0`), über `#message`; Titel einzeilig mit Auslassungspunkten.
- Nach jedem Neuzeichnen der Liste ruft das Panel `showBar` für die gewählte Zeile neu; gibt es sie nicht mehr, `showBar(null)`.
- „Bauen“ auf `view-maps-build` (`build-start`) wechselt nach dem Start zu `maps-regions` und wählt die neue Region, sobald sie in der Liste steht.

- [ ] **Step 1: Selbsttests umstellen (rot).**
  - Hilfen in `diagnostics.ts`: `openSection(section: Section)` (Leiste, dann Zeile, echte Klicks), `selectRow(listId, key)`, `barAction(id)` (klickt den Knopf der Leiste bzw. öffnet „⋯“ und klickt den Eintrag), `barState()` (`{ title, primary, actions, menu, note, error }`).
  - `shellSelfTest`: `maps_rows` (drei Titel), `maps_subpages` (je Unterseite genau eine sichtbar, Titel, „‹ Karten“ zurück), `maps_moved` (die `id`s der Listen oben), `area_selection_stopped_by_back` (Gebietswahl an, „‹ Karten“ → `!view.isDrawingArea()`, Kartenstil zurück) zusätzlich zum vorhandenen `area_selection_stopped`; `build-pick` wird über `openSection("maps-build")` erreicht.
  - `regionsSelfTest`: Zeile wählen → `bar_available` (`primary: "Herunterladen"`), laden (Fortschritt und „Abbrechen“ in der Zeile: `row_buttons_while_loading` = 1, sonst 0), danach `bar_installed` (`primary: "Anzeigen"`, Menü mit „Ausblenden“, „Löschen“), „Ausblenden“ über das Menü → Marke „ausgeblendet“, Menü „Einblenden“; `selection_survives_redraw` (nach `regions.redraw()` dieselbe Zeile gewählt, Leiste gleich); `menu_survives_redraw` (Menü offen, `regions.redraw()`, Menü noch offen); „Löschen“ mit Rückfrage → `bar_after_delete: null`.
  - `buildSelfTest`: `lands_on_regions` (nach „Bauen“ ist `view-maps-regions` sichtbar, die neue Zeile gewählt, „Abbrechen“ in der Zeile).
  - `publishSelfTest`: alle Schritte über Auswahl und Leiste; Marken „nur hier“ → „auf dem Server“ → „Server hat ältere Version“ → „auf dem Server“ → „nur hier“; `note_while_waiting` („Wartet …“ in der Leiste, „Löschen“ fehlt im Menü); falscher Schlüssel → Aktion grau mit `title` „Schlüssel falsch“.
  - `flightmap-selftest.ts`: `airspace-load` → `view-maps-airspace` sichtbar.
  
  Run: `… OUTDOOR_SELFTEST_REGIONS=<katalog> target/debug/zerogrid-base` (Katalog wie in `README.md`) · Expected: Fehler, `maps-row-regions` nicht gefunden.

- [ ] **Step 2: `.zg-action-bar`, `.zg-menu`, `.zg-list-row[data-selected]` in `design/components.css`**, `python3 scripts/make-tokens.py`; `action-bar.ts` schreiben.

- [ ] **Step 3: „Karten“ umbauen** (`index.html`, `regions.ts`, `publish.ts`, `airspace.ts`, Übersicht in `settings.ts` als `MapsOverview`, Verdrahtung in `main.ts`). CSS zu `#region-list li …`, `.publish-row`, `#publish-server-only-list …` entfällt.

- [ ] **Step 4: Grün sehen.** `OUTDOOR_SELFTEST_SHELL=1`, `OUTDOOR_SELFTEST_REGIONS=…`, `OUTDOOR_SELFTEST_BUILD=…` mit `OUTDOOR_BUILD_SCRIPT=crates/region-builder/tests/fixtures/fake-build.sh`, `OUTDOOR_SELFTEST_PUBLISH=…` gegen einen Wegwerf-Server, `OUTDOOR_SELFTEST_FLIGHTMAP=fixtures` · Expected: je `ok: true` mit den Feldern oben. `node --test apps/sky/ui/tests/*.test.js` und der Sky-Selbsttest einmal (Sky bekommt die neuen Klassen, benutzt sie nicht) · Expected: wie vorher.

- [ ] **Step 5: Commit** – „Give Base's maps an overview, pages and select-then-act lists“.

---

### Task 7: Routenliste in „Planen“

**Files:**
- Modify: `apps/base/ui/src/route.ts` (`renderList`, `load`), `src/main.ts`, `src/i18n/de.ts`, `src/style.css`, `src/diagnostics.ts` (`routeSelfTest`), `src/sync-selftest.ts`

**Interfaces:**
- Consumes: `ActionBar`, `BarContent` (Aufgabe 6). `RoutePanel`-Host neu: `showBar(content: BarContent | null)`.

**Heute → neu** (abhaken):
- [ ] Klick auf eine Route lädt sie heute sofort → neu: Klick wählt; Leiste mit Name, Hauptaktion „Laden“ (`route.load`), im „⋯“-Menü „Löschen“ (heute „✕“ in der Zeile, ohne Rückfrage; mit Konto neu mit Rückfrage `route.delete.confirm` „{name} löschen? Mit Konto wird sie auf allen Geräten gelöscht.“, ohne Konto ohne Rückfrage wie heute). Doppelklick auf die Zeile lädt direkt.
- [ ] „✕“ in der Zeile: **gestrichen**.
- [ ] Zeile: Name, Fakten (Profile · Strecke · ↑ Aufstieg), das Zeichen des Abgleichs als die eine Marke.
- [ ] Die geladene Route bleibt nach „Laden“ gewählt; `route-save`, `route-save-new`, `route-export`, `route-name` bleiben im Block darüber.
- [ ] Alles andere in „Planen“ bleibt an seinem Ort: die Suche (`search-input`, `search-categories`, `search-results`, `search-notes`, `search-card` mit `search-back` und `search-route`, `route-here`, `route-straight`), `route-profile`, `route-options`, `route-edit`, `route-undo`, `route-clear`, `route-hint`, `route-result` mit Zahlen, Etappen, Profil und Legende.
- [ ] Über der Karte bleibt alles an seinem Ort: `map-menu` (`map-style`, `airspace-toggle`, `airspace-none`, `auto-flying`, `slope-controls`, `legend`), `photo-viewer`, `photo-hover`, `filmstrip`, `flight-pane`.

- [ ] **Step 1: Selbsttest umstellen (rot).** `routeSelfTest`: nach dem Speichern `route_row_buttons` (0), Zeile klicken → `route_bar` (`title`, `primary: "Laden"`, `menu: ["Löschen"]`), `not_loaded_by_one_click` (die Karte zeigt nach „Leeren“ und einem Klick keine Route), „Laden“ → Route auf der Karte; `selection_survives_refresh` (nach `route.refreshStates()`); „Löschen“ über das Menü → Liste leer, Leiste weg. `sync-selftest.ts`: Wege über die Routenliste entsprechend. Run: `… OUTDOOR_SELFTEST_ROUTE="<lat>,<lon>;<lat>,<lon>" target/debug/zerogrid-base` (zwei Punkte in einer installierten Region mit Routing, Aufruf wie in `README.md`) · Expected: `ok: false`, `route_row_buttons: 1`.

- [ ] **Step 2: Umbauen.**

- [ ] **Step 3: Grün sehen.** Derselbe Lauf und `OUTDOOR_SELFTEST_SEARCH=…` · Expected: `ok: true`.

- [ ] **Step 4: Commit** – „Select a saved route before acting on it“.

---

### Task 8: Tour-Ansicht

**Files:**
- Modify: `apps/base/ui/index.html` (`#view-tours`), `src/tours.ts`, `src/photos.ts`, `src/flight-pane.ts` (nur ein Export), `src/main.ts`, `src/i18n/de.ts`, `src/style.css`, `design/components.css` (`.zg-tiles`, `.zg-seg`), `src/diagnostics.ts` (`toursSelfTest`, `photosSelfTest`, `tourChecks`, `transfer*`, `closeSelfTest`), `src/flight-selftest.ts`, `src/flightmap-selftest.ts`, `src/sync-selftest.ts`, `src/account-selftest.ts`

**Interfaces:**
- Consumes: `openMenu` (Aufgabe 6), `icon()` (Aufgabe 2).
- Produces:
  - `type TourTab = "logbook" | "photos" | "notes" | "sections"`; erster Reiter: Flug `logbook`, Tour `photos`.
  - `ToursPanel.close(): Promise<void>` – zurück zur Liste (`select(null)` nach `commitName()`; scheitert das Speichern des Namens, bleibt die Tour offen wie heute bei „Anzeigen“).
  - `ToursPanel.setPerson(name: string | null)` (der Anzeigename des angemeldeten Kontos, von `main.ts` in `showAccountRow` gesetzt).
  - `PhotoStrip.thumb(media: MediaDetail): HTMLButtonElement` – die eine Kachel eines Fotos (Bild oder Platzhalter, Titel, Markierung der offenen), benutzt vom Filmstreifen **und** vom Raster; `PhotoStrip.renderGrid(target: HTMLElement): void`; `PhotoStrip.count(): number`.
  - `flightTiles(detail: TrackDetail): [MessageKey, string][]` in `flight-pane.ts` (vier Paare aus denselben `FlightData` und Formatierungen wie `dataRows`).

Aufbau von `#view-tours` (Spec 3.3): Die Liste (`#tours`) und die Tour (`#track-detail`) sind nie zugleich sichtbar; ein Klick in der Liste öffnet die Tour, „‹“ führt zurück. Die Tour:

```html
<section id="track-detail" hidden>
  <header class="tour-head">
    <button id="track-back" class="zg-back" type="button"></button>   <!-- „‹“, aria-label „Zurück zu den Touren“ -->
    <input id="track-name" type="text" />
    <button id="track-more" type="button" class="icon"></button>      <!-- „⋯“ -->
  </header>
  <p id="track-subtitle"></p>                                         <!-- Art · Datum · Person -->
  <div id="track-tiles" class="zg-tiles"></div>                        <!-- vier .zg-tile -->
  <details id="track-all"><summary data-i18n="tours.all_values"></summary>
    <dl id="track-stats" class="stats"></dl><p id="track-dem-hint" class="hint"></p>
  </details>
  <div class="tabs zg-seg" role="tablist"> … logbook · photos · notes · sections … </div>
  <div id="tab-logbook" …> <div id="tab-photos" class="tab photo-grid" role="tabpanel" hidden></div> <div id="tab-notes" …> <ul id="tab-sections" …>
  <footer class="tour-foot"><button id="track-export"></button></footer>
</section>
```

Regeln:
- `track-name` bleibt das Feld zum Umbenennen, sieht aber aus wie eine Überschrift (17 px, fett, Rand nur bei Fokus/Überfahren); für einen unbestätigten Flug gesperrt wie heute.
- `track-subtitle`: `<Art> · <Datum> · <Person>`; Art aus `activity.<…>`, Datum `day(beginOf(item))`; Person: bei Flügen der Pilot aus dem Flugbuch, sonst der Name aus `setPerson`; fehlt er, entfällt der Teil.
- Kacheln einer Tour: Strecke (`km`), Aufstieg (`m ↑`), Dauer (`h`, Gesamtzeit), Tempo (`km/h`, Ø in Bewegung); eines Flugs: Flugzeit, Höchster Punkt, Höhenunterschied, Strecke. Was fehlt (keine Statistik, Flug von Hand, Aufzeichnung wird noch geholt), zeigt „–“; die Kachel bleibt.
- `track-all` „Alle Werte“ enthält die heutigen acht Zeilen und die drei aus dem Höhenmodell samt Hinweis; bei Flügen versteckt wie heute `track-stats` (ihre Werte stehen in der Flugleiste).
- Reiter als Segment (`.zg-seg`): gewählt in `--selected` mit Schrift in Akzent. „Fotos (n)“ zeigt die Anzahl der Fotos der Tour, ohne Fotos „Fotos“.
- `#tab-photos`: Raster in drei Spalten (ab 420 px Breite der Seitenleiste vier, ab 560 px fünf: `repeat(auto-fill, minmax(96px, 1fr))`), quadratische Kacheln aus `thumb()`; die letzte Kachel `#photo-add-tile` „+ Foto hinzufügen“ (gestrichelter Rand in Akzent) ruft `photos.add()`. Klick auf ein Foto öffnet das Fotofenster über der Karte wie ein Klick im Filmstreifen; das offene Foto ist in Raster und Streifen gleich markiert.
- Der Filmstreifen über der Karte, das Fotofenster, die Pins und die Flugleiste mit ihrem Reiter „Fotos“ und „Fotos hinzufügen …“ bleiben unverändert.
- `track-more` öffnet ein Menü mit „Löschen“ (Gefahrfarbe; `deleteShown()` mit der heutigen Rückfrage). Der Fuß hat „Exportieren“ (`track-export`, Text und Sichtbarkeit wie heute). Einen Knopf „Farbe“ gibt es nicht (siehe Festlegung 4).
- Liste: Zeilen im Aussehen von `.zg-list-row` (Name, Fakten, das Zeichen des Abgleichs als Marke); das Häkchen „Auf der Karte zeigen“ bleibt vorn in der Zeile (es ist die einzige Stelle dafür). Die Liste füllt die Höhe der Seitenleiste (`max-height: 260px` entfällt). Beim Zurückkehren steht sie an derselben Stelle wie vor dem Öffnen.
- Verschwindet die offene Tour (Abgleich, Konto, Löschen), zeigt Base die Liste; `closeMenu()` wird gerufen.
- Dateien, die auf das Fenster fallen, gehören weiter der offenen Tour (Fotos) bzw. der Liste.

**Heute → neu** (alle `id`s bleiben; abhaken):
- [ ] Liste: `flight-add`, `track-import`, `flight-new` (mit seinen Feldern), `tour-kind`, `tour-period`, `tour-range`, `tour-from`, `tour-to`, `flight-total` (mit `flight-start-edit`, `flight-start`, seinen Feldern), `flight-questions`, `transfer-questions`, `track-list`: unverändert in `#tours`.
- [ ] `track-delete`: als Knopf **gestrichen**, wird der Eintrag „Löschen“ (`data-action="delete"`) im Menü von `track-more`.
- [ ] `track-export`: im Fuß.
- [ ] `tab-button-logbook`, `tab-button-notes`, `tab-button-sections`, neu `tab-button-photos`; `tab-logbook` mit allen Feldern des Flugbuchs, `tab-notes` (`note-list`, `note-none`, `note-editor`, `note-text`, `note-audio`, `note-transcribe`, `note-delete-audio`, `note-delete`, `note-new`), `tab-sections`: unverändert.
- [ ] Rückfragen (`flight-questions`, `transfer-questions`) stehen über der Liste; „Anzeigen“ in einer Meldung und `revealFlightQuestion` schließen eine offene Tour zuerst (`close()`), damit die Frage zu sehen ist.

- [ ] **Step 1: Selbsttests umstellen (rot).**
  - Hilfen in `diagnostics.ts`: `openTour(id)` (ist eine Tour offen, erst `track-back` klicken; dann die Zeile klicken und auf `#track-detail` warten), `backToList()`; jeder Klick auf `#track-list li` in allen Selbsttest-Dateien geht darüber, jeder Klick auf `track-delete` über `track-more` und den Menüeintrag.
  - `toursSelfTest` meldet neu: `list_hidden_while_open`, `back_shows_list` und `list_scroll_kept`; `subtitle` („Wandern · 12.10.2026“ für das Paket, ohne Konto ohne Person); `tiles` (vier Beschriftungen und Werte, keines leer, kein „NaN“); `all_values_rows` (8 oder 11); `first_tab` (`photos`); `photos_tab_label` („Fotos (n)“ mit n = Anzahl im Filmstreifen ohne „＋“); `grid_tiles` (n + 1), `grid_columns` (3 bei 340 px); `grid_opens_viewer` (Klick auf die erste Kachel → `#photo-viewer` sichtbar, dieselbe `data-id` in Raster und Streifen `selected`); `same_look` (für jedes Foto: `src`, `title` und Platzhaltertext in Raster und Streifen gleich); `add_tile` (die letzte Kachel ist `#photo-add-tile` mit dem Text „Foto hinzufügen“; geklickt wird sie im Test nicht, weil sie den Dateidialog des Systems öffnet: Das bleibt in der Prüfliste des Nutzers); nach dem Löschen eines Fotos `photos_tab_label` und `grid_tiles` um eins kleiner; `delete_in_menu` (Menü von `track-more` enthält „Löschen“, `track-delete` gibt es nicht); nach dem Löschen der Tour `back_on_list_after_delete`, `menu_closed`.
  - `photoSizeSelfTest`: nach `drag(sidebar-grip, +200, 0)` `grid_columns` (≥ 4) und die Größe des Fotofensters innerhalb der Karte.
  - `OUTDOOR_SELFTEST_FLIGHTS`: `first_tab` (`logbook`), `flight_tiles` (vier, für den Flug von Hand drei davon „–“), Reihenfolge der Reiter „Flugbuch, Fotos, Notizen“.
  - `OUTDOOR_SELFTEST_SYNC`: Das zweite Gerät benennt die offene Tour um → `name_follows`, schickt ein Foto → `photos_tab_label_follows`, löscht sie → `back_on_list_after_remote_delete` mit dem Hinweis wie heute; der getippte Notiztext bleibt (vorhandene Prüfung).
  - `OUTDOOR_SELFTEST_ACCOUNTS`: `subtitle_has_person` (endet auf „· alex“ nach dem Anmelden).
  - `OUTDOOR_SELFTEST_TRANSFER`: „Anzeigen“ aus der Meldung öffnet die neue Tour, auch wenn eine andere offen ist; die Rückfrage ist nach „Anzeigen“ sichtbar (`question_visible`).
  
  Run: `… OUTDOOR_SELFTEST_TOURS=fixtures/tours/zugspitze-mini.zip target/debug/zerogrid-base` (mit `OUTDOOR_WHISPER` und Modelldatei wie in `README.md`) · Expected: `ok: false`, `track-back` nicht gefunden.

- [ ] **Step 2: `thumb()` und `renderGrid()` in `photos.ts`**, der Filmstreifen baut seine Knöpfe über `thumb()`. Run: derselbe Lauf · Expected: die vorhandenen Prüfungen des Filmstreifens weiter grün (die neuen noch rot).

- [ ] **Step 3: Tour-Ansicht umbauen** (`index.html`, `tours.ts`, `flightTiles`, CSS, Texte).

- [ ] **Step 4: Grün sehen.** `OUTDOOR_SELFTEST_TOURS` (mit Whisper-Attrappe, mit `/nonexistent`), `OUTDOOR_SELFTEST_FLIGHTS=fixtures/flights`, `OUTDOOR_SELFTEST_FLIGHTMAP=fixtures`, `OUTDOOR_SELFTEST_TRANSFER=fixtures/tours/zugspitze-mini.zip` (auch `prepare`/`verify`), `OUTDOOR_SELFTEST_CLOSE=…` in allen Modi, `OUTDOOR_SELFTEST_ACCOUNTS`, `OUTDOOR_SELFTEST_SYNC` · Expected: je `ok: true`.

- [ ] **Step 5: Commit** – „Open a tour as its own view with tiles and a photos tab“.

---

### Task 9: Rest des Aussehens, Doku, Prüfliste für den Nutzer

**Files:**
- Modify: `apps/base/ui/src/style.css`, `apps/base/ui/index.html` (Klassen), `README.md`, `PLAN.md`, `docs/superpowers/specs/2026-12-07-ui-runde-design.md` (Abschnitt „Beim Planen von Meilenstein 3 ergänzt“)
- Create: `docs/superpowers/plans/2026-12-08-pruefliste-ui-base.md`

Regeln:
- Knöpfe, Auswahlfelder, Textfelder: Radius 12, Höhe ≥ 32 px (Maus, kein Finger); `button.primary` wie `.zg-btn.primary`. `section`: Radius 14. `.stats`, `.questions li`, `#flight-total`, `#flight-new`, Dialoge: Radius 12.
- Je Ansicht höchstens ein `.primary`: „Planen“ `route-edit`; Liste „Touren“ `track-import`; Tour: keiner (im Flugbuch keiner); „Neue Karte bauen“ `build-start`; „Lufträume“ `airspace-update`; „Erweitert“ `rec-start`/`rec-resume` (nie beide sichtbar); „Verbindungen“ `pair-open`; Dialoge je einer. `search-route` ist nur sichtbar, wenn die Trefferkarte offen ist, und dann die Hauptaktion; `route-edit` verliert `.primary`, solange sie offen ist.
- In `style.css` steht danach keine Regel mehr, die nichts trifft: je Selektor `grep` gegen `index.html` und `src/*.ts`.
- `layoutProblems()` meldet in keinem Bereich und keiner Unterseite etwas, bei 280 px, 340 px und der halben Fensterbreite.

- [ ] **Step 1: Selbsttest erweitern (rot).** `shellSelfTest`: `primary_per_view` (für jeden Bereich und jede Unterseite die Anzahl sichtbarer `.primary`/`.zg-btn.primary` in der Seitenleiste, je ≤ 1), `layout_at_widths` (für 280, 340, halbe Breite je Bereich `layoutProblems()`, alle leer; die Breite über echtes Ziehen am Griff). Run: `OUTDOOR_SELFTEST_SHELL=1` · Expected: `ok: false` (mindestens „Touren“ hat zwei).

- [ ] **Step 2: Aussehen fertigstellen**, tote Regeln entfernen. Bilder zum Ansehen: mit `OUTDOOR_SNAPSHOT=<datei.png>` je ein Bild von „Touren“ (Liste), einer offenen Tour mit Fotos, „Karten → Meine Karten“ mit Auswahl, „Einstellungen“ (Schalter und Befehle in `README.md`); die Bilder ansehen und sagen, welche Ansichten nicht im Bild geprüft sind.

- [ ] **Step 3: Volle Prüfung.** Alle Befehle aus „Global Constraints“ und jeder Selbsttest aus den Aufgaben 3 bis 8 noch einmal · Expected: Exit 0 bzw. `ok: true`.

- [ ] **Step 4: Doku.** `README.md`: die Tabelle der Selbsttests (neue Felder, neue Wege), „Bauen und starten“ um `node --test apps/base/ui/tests/*.test.mjs`, die Abschnitte „Touren“, „Offline-Karten“ (Orte: „Karten → Meine Karten“, „→ Neue Karte bauen“, „→ Lufträume“), „Im Heimnetz freigeben“; jeder Verweis auf „Werkzeuge“ wird „Einstellungen → Erweitert“. `PLAN.md`: Stand. Spec: die „Festlegungen dieses Plans“ unten als Abschnitt „Beim Planen von Meilenstein 3 ergänzt“, um das ergänzt, was beim Bauen entschieden wurde.

- [ ] **Step 5: Prüfliste schreiben** (`2026-12-08-pruefliste-ui-base.md`), zum Abhaken am Rechner des Nutzers mit den echten Daten (vorher Sicherung des Datenordners, Weg wie in `README.md`):
  1. Start über die installierte Base: Touren, Flüge, Routen, Regionen, Konto, Kopplungen, Serveradresse sind da; Base startet mit „Touren“.
  2. Leiste: jeder Eintrag, der Name unten öffnet „Konto“, dort „Abmelden“ und wieder anmelden.
  3. Seitenleiste ziehen (schmal, breit, Doppelklick), Fenster verkleinern, neu starten: Breite bleibt.
  4. Eine Tour öffnen: Kacheln, „Alle Werte“, „Fotos (n)“, ein Foto öffnen, „+ Foto hinzufügen“, ein Foto löschen, Notiz, Abschnitt, „‹“ zurück; umbenennen; „⋯ → Löschen“ an einer Testtour.
  5. Ein Flug: Flugbuch zuerst, Kacheln, Flugleiste mit Fotos.
  6. „Karten“: „Meine Karten“ (Anzeigen, Ausblenden/Einblenden, Veröffentlichen an einer kleinen Region, Vom Server entfernen), „Neue Karte bauen“ bis vor „Bauen“, „Lufträume“.
  7. „Planen“: eine gespeicherte Route wählen, laden, eine Testroute löschen.
  8. „Einstellungen“: alle fünf Zeilen; „Gerät verbinden“ und „Gerät hinzufügen“: Sagt jeder Dialog klar, wofür der Code ist? Mit Trail oder Sky je einmal scannen.
  9. Die Frau des Nutzers: eine Tour ansehen, ein Foto hinzufügen und löschen, ohne Erklärung.
  
  Ergebnisse trägt der Nutzer in dieselbe Datei ein.

- [ ] **Step 6: Commit** – „Finish Base's new look and write the checklist“. Danach anhalten, zeigen (die Bilder aus Step 2) und fragen, ob der Branch gepusht und der PR geöffnet werden soll.

---

## Festlegungen dieses Plans (Claude), zum Gegenlesen

1. **Base startet immer mit „Touren“** und merkt sich den zuletzt offenen Bereich nicht mehr (bisher: der letzte Bereich). So lese ich „Base startet mit Touren“.
2. **„Karten“ und „Einstellungen“ sind Übersichten mit Unterseiten**, wie im Bildentwurf. Der Katalog (Adresse oder Ordner, aus dem Regionen geladen werden) steht eingeklappt am Ende von „Meine Karten“.
3. **Tour-Ansicht ersetzt die Liste** in der Seitenleiste; „‹“ führt zurück. Die acht Werte von heute stehen eingeklappt unter „Alle Werte“. Das Häkchen „Auf der Karte zeigen“ bleibt in der Liste.
4. **Kein Knopf „Farbe“.** Der Bildentwurf zeigt ihn, aber es gibt heute keine Farbwahl je Tour, und deine Entscheidung vom 29.11. gilt: Die gewählte Tour ist immer violett, angehakte bekommen feste andere Farben. Eine Farbwahl wäre eine neue Funktion mit eigener Speicherung; sie ist nicht in diesem Meilenstein.
5. **Fotos:** Der neue Reiter „Fotos“ ist ein Raster derselben Kacheln wie im Filmstreifen; ein Klick öffnet dasselbe Fotofenster über der Karte. Der Filmstreifen über der Karte bleibt vorerst zusätzlich. Ob er weg kann, entscheidest du am fertigen Stand.
6. **Die zwei Codes:** Die Knöpfe heißen weiter „Gerät verbinden“ und „Gerät hinzufügen“, bekommen aber je einen halben Satz darunter („im Heimnetz, ohne Server“ / „am Konto, über den Server“); jeder Dialog sagt im ersten Satz, wofür der Code ist, und nennt am Ende den anderen.
7. **Listen:** Regionen und Routen nach „erst auswählen, dann handeln“; eine Route lädt nicht mehr beim ersten Klick, sondern über „Laden“ oder Doppelklick. „Löschen“ einer Region fragt neu nach; „Löschen“ einer Route fragt nur mit Konto nach (dort gilt es für alle Geräte).
8. **„Person“ in der Tour-Ansicht** ist bei Flügen der Pilot, sonst der Name des angemeldeten Kontos; ohne Konto entfällt sie.
9. **Kacheln eines Flugs:** Flugzeit, Höchster Punkt, Höhenunterschied, Strecke.
10. **Symbole:** ein gemeinsamer Satz in `design/icons.json` für Base und Sky; Sky bekommt damit die Symbole in den Einstellungszeilen. Aufs iPhone kommen sie mit dem nächsten Sky-Build am Mac (spätestens mit Meilenstein 4), nur im Desktop-Selbsttest geprüft.
11. **Tests:** rechenbare Teile in `ui-logic.ts` mit `node --test` (neu in der CI), alles andere in den vorhandenen Selbsttests mit echten Mausereignissen. Base wird auf Linux gebaut und vom Nutzer hier geprüft; eine Übergabe an den Mac braucht dieser Meilenstein nicht.
