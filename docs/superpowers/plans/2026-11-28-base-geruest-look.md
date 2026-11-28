# Base Meilenstein 1: Gerüst und Look – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base bekommt links eine Symbolleiste mit vier Bereichen (Planen, Touren, Karten, Einstellungen) und den Look „dunkle Bedienung, helle Karte“. Danach kann es genau so viel wie vorher.

**Architecture:** Reines TypeScript wie bisher. Ein neues Modul `shell.ts` schaltet die Bereiche um. Die vorhandenen Panels wandern in ihren Bereich, ihre IDs bleiben gleich. Eine einzige `MapView` gehört allen Bereichen. Beim Wechsel sagt `main.ts` den Panels, ob sie aktiv sind. Die Panels blenden dann ihre Kartenebenen ein oder aus und beenden ihre Klick-Modi. Kartenstil, Hangneigung und Legende ziehen in ein kleines schwebendes Kartenmenü über der Karte, das in jedem Bereich da ist.

**Tech Stack:** Tauri 2, TypeScript, Vite, MapLibre GL. Selbsttests in `apps/base/ui/src/diagnostics.ts` mit echten Mausereignissen.

**Spec:** `docs/superpowers/specs/2026-11-28-base-ui-touren-design.md` (Abschnitte „Gerüst“, „Look“, „Meilensteine“ 1). Meilenstein 2 (Touren) bekommt einen eigenen Plan, sobald dieser Meilenstein gezeigt wurde.

## Global Constraints

- Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch (über `i18n/de.ts`).
- Keine neue npm-Abhängigkeit. Keine Emojis in der App. Symbole sind Inline-SVG, abgezeichnet von Lucide (ISC-Lizenz). Die Lizenz wird in `about.software` genannt.
- Alle vorhandenen Element-IDs bleiben, damit `main.ts`, die Panels und die Selbsttests sie weiter finden.
- Farben nur als CSS-Variablen in `:root`. Richtwerte aus der Spec: Leiste `#0b1113`, Panel `#141d20`, Fläche/Eintrag `#1b2629`, gewählt `#21423a` mit Text `#9fe6bf`, Akzent `#7fd1a6` mit Text darauf `#0b1113`, Text `#e8ecea`. Die Karte bleibt hell.
- Selbsttests fassen keine echten Daten an: immer `T=$(mktemp -d)` mit `OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data"`.
- Nach jeder Änderung am Frontend `(cd apps/base/ui && pnpm build)`, bevor die App läuft.
- Branch `feature/base-shell` von `main`. Nach dem Meilenstein anhalten und dem Nutzer zeigen. Push nur nach Rückfrage.

## Review Focus

1. **„Route hierher“ wartet auf einen Tipp in die Karte, und der Nutzer wechselt den Bereich.** Erwartet: Das Warten endet. Die Karte setzt im anderen Bereich keinen Startpunkt, und beim Zurückkommen steht keine alte Aufforderung mehr da. (Test in Task 2.)
2. **Gebietswahl zum Kartenbauen läuft, und der Nutzer verlässt „Karten“.** Erwartet: Die Wahl endet, und der vorher gewählte Kartenstil kommt zurück. (Test in Task 2.)
3. **Eine Aufzeichnung läuft, und der Nutzer ist nicht in „Einstellungen“.** Erwartet: Ein Punkt am Einstellungssymbol zeigt das an. Der Hinweis auf eine unterbrochene Aufzeichnung ist in jedem Bereich sichtbar. (Test in Task 4, im Aufzeichnungs-Selbsttest.)
4. **Im `localStorage` steht ein unbekannter Bereich**, zum Beispiel von einer späteren Version. Erwartet: Base startet in „Planen“. (Test in Task 1.)
5. **Das Kartenmenü ist offen**, und die Bedienknöpfe von MapLibre liegen oben rechts. Erwartet: Beides überdeckt sich nicht. Das Menü sitzt oben links, nichts ragt aus dem Panel. (Test in Task 3.)

---

### Task 1: Symbolleiste und Bereiche

**Files:**
- Create: `apps/base/ui/src/shell.ts`, `apps/base/ui/src/icons.ts`
- Modify: `apps/base/ui/index.html` (umbauen), `apps/base/ui/src/main.ts` (Shell anlegen), `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/style.css` (nur das Nötigste für das Layout, der Look kommt in Task 3)
- Modify: `apps/base/src-tauri/src/commands.rs`, `apps/base/src-tauri/src/main.rs` (Command `selftest_shell`)
- Test: `apps/base/ui/src/diagnostics.ts` (neuer Selbsttest `shellSelfTest`)

**Interfaces:**
- Produces (`shell.ts`):
  - `export type ViewName = "plan" | "tours" | "maps" | "settings";`
  - `export const VIEWS: ViewName[]` in dieser Reihenfolge
  - `export function initialView(saved: string | null): ViewName`: ein unbekannter Wert und `null` ergeben `"plan"`
  - `export class Shell { constructor(onChange: (view: ViewName) => void); show(view: ViewName): void; current(): ViewName; setBadge(view: ViewName, on: boolean): void }`. Der zuletzt gewählte Bereich steht im `localStorage` unter `zerogrid.base.view`. `show` setzt `hidden` auf die Container, `aria-pressed` auf die Knöpfe und ruft `onChange` auf.
- Produces (DOM): `<nav id="rail">` mit Knöpfen `#rail-plan`, `#rail-tours`, `#rail-maps`, `#rail-settings` (der letzte unten). Jeder Knopf hat `data-view` und `title`. `<aside id="sidebar">` enthält:
  - `#recovery`, immer sichtbar, wenn gesetzt
  - `<h1 id="view-title">`
  - je einen Bereich `<div class="view" id="view-<name>">`
  - `#message` am Ende
- Produces (`icons.ts`): `export const ICONS: Record<ViewName, string>`, je ein SVG-String mit `stroke="currentColor"` (Lucide: `map`, `footprints`, `layers`, `settings`).
- Produces (diagnostics): `async function openView(view: ViewName): Promise<void>`. Klickt den Knopf mit `clickElement` und wartet, bis `#view-<name>` sichtbar ist. Alle späteren Selbsttests nutzen sie.

Zuordnung der vorhandenen Teile, die IDs bleiben:
- **`view-plan`:** `#search`, die Routen-Section (`route.title`)
- **`view-tours`:** die Tracks-Section (`tracks.title`)
- **`view-maps`:** `#build`, Katalog (`#catalog-source` …), `#region-list`, `#share`. Die Überschrift `maps.title` bleibt.
- **`view-settings`:** Gruppe „Werkzeuge“ (`settings.tools`) mit Aufzeichnung (`recording.title`) und Standort (`location.title`), dazu `#about`
- Kartenstil (`#map-style`), `#slope-controls` und `#legend` wandern in Task 3 ins Kartenmenü. In diesem Task stehen sie vorläufig oben in `view-plan`.

Neue Texte in `de.ts`: `"nav.plan": "Planen"`, `"nav.tours": "Touren"`, `"nav.maps": "Karten"`, `"nav.settings": "Einstellungen"`, `"settings.tools": "Werkzeuge"`.

- [ ] **Step 1: Selbsttest schreiben.** Er läuft unter `OUTDOOR_SELFTEST_SHELL=1`, wird in `runDiagnostics` vor den anderen geprüft und meldet sich mit `api.probeReport`. Der Bericht:
  ```ts
  report.initial_view_fallback = initialView("foo") === "plan" && initialView(null) === "plan" && initialView("maps") === "maps";
  // for each view in VIEWS: await openView(view); then
  report.views[view] = {
    shown: !$(`view-${view}`).hidden && VIEWS.filter((v) => v !== view).every((v) => $(`view-${v}`).hidden),
    title: $("view-title").textContent,          // "Planen" | "Touren" | "Karten" | "Einstellungen"
    pressed: $(`rail-${view}`).getAttribute("aria-pressed"),   // "true"
    layout_problems: layoutProblems(),           // []
  };
  report.remembered = localStorage.getItem("zerogrid.base.view");  // "settings" after the loop
  report.ok = every view shown && pressed === "true" && layout_problems empty && initial_view_fallback;
  ```
  `layoutProblems()` prüft nur noch die sichtbaren Blöcke: `#sidebar > *` und `#sidebar .view:not([hidden]) > *`, jeweils mit `offsetParent !== null`.
- [ ] **Step 2: Rust-Command `selftest_shell() -> bool`** in `commands.rs` mit `SELFTEST_SHELL_ENV = "OUTDOOR_SELFTEST_SHELL"` anlegen, so wie `probe_enabled`, und in `main.rs` registrieren.
- [ ] **Step 3: Selbsttest laufen lassen. Er muss fehlschlagen.**
  Run: `(cd apps/base/ui && pnpm build) ; T=$(mktemp -d) && OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_SHELL=1 cargo run -p zerogrid-base`
  Expected: Der Build scheitert an `shell.ts`, oder der Bericht hat `ok: false`.
- [ ] **Step 4: `shell.ts`, `icons.ts`, den Umbau von `index.html` und die Verdrahtung in `main.ts` umsetzen.** `main.ts` legt die `Shell` vor `start()` an und ruft `shell.show(initialView(localStorage.getItem(...)))` am Ende von `start()` auf, vor `runDiagnostics`. `#view-title` zeigt `t("nav.<view>")`. Das Layout in `style.css`: `body` als Zeile aus `#rail` (48 px), `#sidebar` (340 px, scrollt) und `#map`.
- [ ] **Step 5: Selbsttest laufen lassen. Er muss bestehen.**
  Expected: `"ok": true`, jede `layout_problems: []`, `remembered: "settings"`.
- [ ] **Step 6: Prüfen.** `(cd apps/base/ui && pnpm typecheck)` ohne Fehler, `cargo clippy -p zerogrid-base` ohne Warnungen.
- [ ] **Step 7: Commit.** `git commit -m "Split the Base sidebar into sections behind an icon rail"`

### Task 2: Die Karte gehört dem aktiven Bereich

**Files:**
- Modify: `apps/base/ui/src/map.ts`, `apps/base/ui/src/route.ts`, `apps/base/ui/src/search.ts`, `apps/base/ui/src/regions.ts`, `apps/base/ui/src/main.ts`
- Test: `apps/base/ui/src/diagnostics.ts` (`shellSelfTest` erweitern)

**Interfaces:**
- Consumes: `Shell`, `ViewName`, `openView` (Task 1)
- Produces:
  - `MapView.setSearchVisible(visible: boolean): void` setzt die Sichtbarkeit der Ebene `SEARCH_HITS` und des Suchpins. `MapView.setTrackVisible(visible: boolean): void` macht dasselbe für die Ebene des gezeigten Tracks. Beide merken sich den Wert und wenden ihn in den `style.load`-Handlern wieder an. Sonst kommen ausgeblendete Ebenen nach einem Stilwechsel zurück.
  - `MapView.isLayerVisible(id: "search" | "track"): boolean` für die Selbsttests.
  - `RoutePanel.setActive(active: boolean): void`. Bei `false`: `setPicking(false)` und `cancelRouteHere()`.
  - `SearchPanel.setActive(active: boolean): void` ruft `view.setSearchVisible(active)` auf. Treffer und gewählter Treffer bleiben erhalten und sind beim Zurückkommen wieder sichtbar.
  - `RegionsPanel.setActive(active: boolean): void`. Bei `false` und laufender Gebietswahl: `stopSelection()`.
- In `main.ts` ruft `onChange` der Shell Folgendes auf: `route.setActive(v === "plan")`, `search.setActive(v === "plan")`, `regions.setActive(v === "maps")` und `view.setTrackVisible(v === "tours")`. Geplante Route und Live-Linie bleiben überall sichtbar.

- [ ] **Step 1: Selbsttest erweitern.** Das kommt nach der Schleife aus Task 1 in `shellSelfTest`:
  ```ts
  await openView("plan");
  clickElement($("route-edit"));                       // start picking waypoints
  await openView("tours");
  report.picking_stopped = $("route-edit").textContent === t("route.edit.start");
  report.search_hidden_outside_plan = !view.isLayerVisible("search");
  report.track_visible_in_tours = view.isLayerVisible("track");
  await openView("maps");
  report.track_hidden_outside_tours = !view.isLayerVisible("track");
  clickElement($("build-pick"));                       // start choosing an area
  const styleDuringPick = ($("map-style") as HTMLSelectElement).value;   // "online"
  await openView("plan");
  report.area_selection_stopped = !view.isDrawingArea() && styleDuringPick === "online"
    && ($("map-style") as HTMLSelectElement).value !== "online";
  report.search_visible_in_plan = view.isLayerVisible("search");
  ```
  Alle fünf Werte gehen in `report.ok` ein. Den Fall „Route hierher wartet auf einen Tipp“ (Review Focus 1) deckt der Such-Selbsttest in Task 4 ab, denn er braucht einen Suchindex.
- [ ] **Step 2: Laufen lassen. Er muss fehlschlagen.** Expected: Der Build scheitert an `isLayerVisible`.
- [ ] **Step 3: Umsetzen** wie unter Interfaces beschrieben.
- [ ] **Step 4: Laufen lassen. Er muss bestehen.** Expected: `"ok": true`.
- [ ] **Step 5: Commit.** `git commit -m "Give the shared map to the active Base section"`

### Task 3: Look „dunkle Bedienung, helle Karte“ und Kartenmenü

**Files:**
- Modify: `apps/base/ui/src/style.css` (neu schreiben), `apps/base/ui/index.html` (Kartenmenü), `apps/base/ui/src/main.ts` (nur falls das Menü verdrahtet werden muss), `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/profile-colors.ts` sowie `profile-chart.ts` (nur falls Achsen oder Texte auf Dunkel unlesbar werden)
- Test: `apps/base/ui/src/diagnostics.ts` (`shellSelfTest` erweitern)

**Interfaces:**
- Produces (DOM): `<details id="map-menu">` liegt absolut oben links über `#map`. `<summary>` trägt `"maps.menu": "Kartenansicht"`. Im Menü stehen `#map-style`, `#slope-controls` und `#legend`, die IDs bleiben.
- Look laut Global Constraints:
  - Leiste: Symbole in `--muted`, das aktive Symbol auf Akzent-Fläche.
  - Sections: keine Rahmen mehr, sondern Flächen `--surface` mit `border-radius: 10px`.
  - Listeneinträge sind Karten, der gewählte Eintrag in `--selected`.
  - `button.primary` auf Akzent, `button.danger` in einem Rot, das auf dem Panel lesbar ist (Vorschlag `#ff8a80`).
  - Eingabefelder auf `--surface`.
  - `#recovery` in gedämpftem Bernstein auf Dunkel.
  - Badge (`.badge` am Rail-Knopf) als 8-px-Punkt in Akzent.
  - Die Popups von MapLibre (Wegpunktmenü) bleiben hell, weil sie auf der hellen Karte liegen.

- [ ] **Step 1: Selbsttest erweitern.**
  ```ts
  clickElement($("map-menu").querySelector("summary")!);
  const menu = $("map-menu").getBoundingClientRect();
  const nav = document.querySelector(".maplibregl-ctrl-top-right")!.getBoundingClientRect();
  report.map_menu_clear = menu.right < nav.left || menu.bottom < nav.top;   // true
  report.map_menu_has_style = $("map-menu").contains($("map-style"));      // true
  report.contrast_ok = contrast(getComputedStyle($("view-title")).color, getComputedStyle($("sidebar")).backgroundColor) >= 7;
  ```
  `contrast(a, b)` ist eine kleine Hilfsfunktion in `diagnostics.ts`, die den Kontrast nach WCAG aus zwei `rgb(...)`-Strings berechnet. Pro Bereich bleibt `layout_problems: []`, jetzt mit dem neuen Look.
- [ ] **Step 2: Laufen lassen. Er muss fehlschlagen.** Expected: `map_menu_has_style: false`.
- [ ] **Step 3: `style.css` neu schreiben und das Kartenmenü einbauen.**
- [ ] **Step 4: Laufen lassen. Er muss bestehen.** Expected: `"ok": true`. Dazu `OUTDOOR_SNAPSHOT="$T/map.png"` laufen lassen und das Bild ansehen: Die Karte ist hell, und das Menü ist zu sehen, wenn es geöffnet ist.
- [ ] **Step 5: Commit.** `git commit -m "Restyle Base with a dark interface around a light map"`

### Task 4: Vorhandene Selbsttests umziehen, Aufzeichnungs-Badge, README

**Files:**
- Modify: `apps/base/ui/src/diagnostics.ts`, `apps/base/ui/src/main.ts` (Badge), `README.md` (Bedienung und Tabelle der Umgebungsvariablen)

**Interfaces:**
- Consumes: `openView`, `Shell.setBadge` (Task 1)
- `main.ts` ruft `shell.setBadge("settings", phase !== "idle" || interrupted !== null)` in `renderRecording` und `renderRecovery` auf.
- Jeder vorhandene Selbsttest öffnet am Anfang seinen Bereich:
  - Route und Suche: `plan`
  - Regionen, Bauen und Teilen: `maps`
  - Aufzeichnung (`OUTDOOR_SELFTEST`): `settings`

- [ ] **Step 1: Aufzeichnungs-Selbsttest erweitern.** Nach `until("recording phase", …)`:
  ```ts
  await openView("plan");
  report.badge_while_recording = $("rail-settings").classList.contains("badge");   // true
  await openView("settings");
  ```
  Nach dem Stopp: `report.badge_after_stop = $("rail-settings").classList.contains("badge")` muss `false` sein.
- [ ] **Step 2: Such-Selbsttest erweitern (Review Focus 1).** An der Stelle, an der „Route hierher“ auf den Tipp für den Start wartet:
  ```ts
  await openView("tours"); await openView("plan");
  report.route_here_cancelled_on_leave = $("route-here").hidden;   // true
  ```
  Danach startet „Route hierher“ neu über `search-route`, und der Test läuft wie bisher weiter.
- [ ] **Step 3: Alle Selbsttests laufen lassen**, jeden in einem frischen `T`. Expected: jeweils `"ok": true` und `layout_problems: []`.
  - `OUTDOOR_SELFTEST_SHELL=1`
  - `OUTDOOR_SELFTEST=fixtures/gpx/replay/sylvenstein.gpx`
  - `OUTDOOR_SELFTEST_REGIONS=fixtures/regions`
  - `OUTDOOR_SELFTEST_SHARE=1` mit `mini` in `$T/regions`
  - `OUTDOOR_SELFTEST_SEARCH="Hostel;-13.5170,-71.9785"` und `OUTDOOR_SELFTEST_ROUTE=<zwei Punkte in Cusco>`, beide mit `cp -r data/template-test/cusco-urlaub "$T/regions/"`
  - `OUTDOOR_SELFTEST_BUILD` mit `OUTDOOR_BUILD_SCRIPT=crates/region-builder/tests/fixtures/fake-build.sh`
- [ ] **Step 4: README anpassen.** Die Bedienungsliste beschreibt die vier Bereiche und das Kartenmenü. In der Tabelle kommt eine Zeile für `OUTDOOR_SELFTEST_SHELL` dazu.
- [ ] **Step 5: Gesamtprüfung.** `(cd apps/base/ui && pnpm typecheck)`, `cargo test --workspace`, `cargo clippy --workspace`. Expected: alles grün. Bekannte Ausnahme: `failure_carries_the_tail_of_the_output` in `region-builder` schlägt auch auf `main` zufällig fehl.
- [ ] **Step 6: Commit.** `git commit -m "Move the Base self-tests into the new sections and mark a running recording"`

**Meilenstein-Ende:** Anhalten. Der Nutzer prüft Base von Hand mit `cargo run --release -p zerogrid-base`. Erst danach geht es um Merge und Push und um den Plan für Meilenstein 2.
