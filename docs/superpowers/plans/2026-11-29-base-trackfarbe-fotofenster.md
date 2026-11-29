# Base: Trackfarbe und Fotofenster – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In „Touren“ ist die ausgewählte Tour violett mit weißem Rand und überall gut zu sehen, und die Größe der großen Fotoansicht lässt sich mit der Maus einstellen.

**Architecture:** `tour-colors.ts` enthält das Violett, die übrigen Farben und deren Vergabe; `tours.ts`, `map.ts` und `legend.ts` benutzen es. `photo-size.ts` enthält die Rechenregeln als reine Funktionen und die Klasse für die Griffe; `photos.ts` benutzt es. Die Karte bekommt unter der Tourlinie eine zweite Ebene für den Rand.

**Tech Stack:** TypeScript/Vite, MapLibre GL, Tauri 2 (unverändert).

**Spec:** `docs/superpowers/specs/2026-11-29-base-trackfarbe-fotofenster-design.md`

## Global Constraints

- Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch (`i18n/de.ts`). Commits enden mit der im Projekt üblichen `Co-Authored-By`-Zeile.
- Kein Rust, keine Datenbankänderung, keine neue Abhängigkeit, keine Änderung an Kartenstilen, Trail oder Sky.
- Fotofenster: mindestens 280 × 240 px, links mindestens 200 px Karte frei, unten über dem Filmstreifen. Schlüssel in `localStorage`: `zerogrid.base.photo-size`.
- Pins, hervorgehobener Abschnitt, geplante Route und Aufzeichnung bleiben über den Tourlinien.
- **Nie echte Daten:** Base startet für Tests nur mit frischem `OUTDOOR_DATA_DIR` und `OUTDOOR_DATA`, immer über den absoluten Pfad `$PWD/target/debug/zerogrid-base`. Nie eine Datei aus `target/debug/deps` starten. `~/zerogrid-test` nicht lesen. `set -e` stoppt Skripte im Bash-Werkzeug nicht, Schritte deshalb mit `&&` verketten.
- **Selbsttest**, im Plan „Touren-Selbsttest“ genannt, aus dem Repo-Ordner:

  ```sh
  (cd apps/base/ui && pnpm build) && cargo build -p zerogrid-base && T=$(mktemp -d) \
    && mkdir -p "$T/models" && : > "$T/models/ggml-large-v3-turbo.bin" \
    && OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" \
       OUTDOOR_WHISPER=$PWD/apps/base/src-tauri/tests/fixtures/fake-whisper.sh \
       OUTDOOR_SELFTEST_TOURS=$PWD/fixtures/tours/zugspitze-mini.zip \
       timeout 240 "$PWD/target/debug/zerogrid-base"; rm -rf "$T"
  ```

  Das JSON muss `"ok": true` enthalten, der Exit-Code allein sagt nichts aus. Um einen neuen Test fehlschlagen zu sehen, dürfen neue Module Platzhalter mit den richtigen Signaturen haben, damit `pnpm build` durchläuft.
- **Ablauf:** Branch `feature/base-track-photo-window` von `main`. Am Ende anhalten und zeigen. Push, PR und Merge nur nach Rückfrage.

## Review Focus

1. **Klick oder Doppelklick auf einen Griff ohne Ziehen:** Es wird keine Größe gespeichert; der Doppelklick auf die Ecke setzt nur zurück. (Task 2)
2. **In einem kleinen Base-Fenster nur die Höhe ziehen:** Die gemerkte größere Breite bleibt erhalten. (Task 2)
3. **Maustaste außerhalb von Base losgelassen, sodass `mouseup` fehlt:** Die nächste Mausbewegung ohne Taste beendet das Ziehen. (Task 2)
4. **Escape während des Ziehens:** Das Foto schließt, das Ziehen endet, und die Karte reagiert wieder auf die Maus. (Task 2)
5. **Viele Touren nur nacheinander auswählen, ohne sie anzuhaken:** Sie belegen keine Farbe. Beim Löschen einer angehakten Tour wird ihre Farbe frei. (Task 1)

---

### Task 1: Violette Auswahl, freie Farben und weißer Rand

**Files:**
- Create: `apps/base/ui/src/tour-colors.ts`
- Modify: `apps/base/ui/src/tours.ts`, `map.ts`, `legend.ts`, `README.md`
- Test: `apps/base/ui/src/diagnostics.ts`

**Interfaces:**
- Produces, `tour-colors.ts`:
  - `export const SELECTED_TOUR_COLOR = "#733bd9"` (Violett aus Trail)
  - `export const TICKED_TOUR_COLORS: readonly string[] = ["#1c7ed6", "#f08c00", "#2f9e44", "#0c8599", "#343a40"]`. Beides sind Startwerte für Task 4.
  - `export class TickedColors { add(id: string): void; remove(id: string): void; get(id: string): string | undefined }`. `add` einer bekannten ID ändert nichts. Sonst nimmt `add` die am seltensten benutzte Farbe, bei Gleichstand die erste.
- Produces, `map.ts`:
  - `TourLine` bekommt `selected: boolean`.
  - `export const TOUR_WIDTHS = { selected: { line: 5, casing: 9 }, other: { line: 4, casing: 7 } }`
  - Ebene `tours-casing` (`#ffffff`, Deckkraft 1) aus derselben Quelle direkt unter der Ebene `tours`, auch in `TOUR_LAYERS`. Die Ebene `tours` bekommt Deckkraft 1, damit die Farbe der Legende entspricht.
  - `tourData` legt die ausgewählte Tour ans Ende, so wird sie zuletzt gezeichnet.

- [ ] **Step 1: Tests schreiben.** Neue Funktion `tourColorsSelfTest(view, panel, zip, report): Promise<boolean>`, in `toursSelfTest` zwischen `notesSelfTest` und `tourChecks` aufgerufen; ihr Ergebnis gehört zu `report.ok`. Sie räumt ihre zusätzliche Tour wieder weg und wählt am Ende die Zugspitz-Tour aus.
  - `colors_rules` (reine Regeln, mit `C = TICKED_TOUR_COLORS`):

    ```ts
    const colors = new TickedColors();
    const ids = C.map((_, i) => `t${i}`);
    ids.forEach((id) => colors.add(id));
    ids.every((id, i) => colors.get(id) === C[i]);
    colors.add("t0");                // unchanged
    colors.add("extra");             // all taken: the first again
    colors.get("t0") === C[0] && colors.get("extra") === C[0];
    colors.add("more");              // now C[1] is the first of the least used
    colors.get("more") === C[1];
    colors.remove("t2"); colors.get("t2") === undefined;
    colors.add("again");             // only C[2] is free
    colors.get("again") === C[2];
    C.length >= 5 && new Set(C).size === C.length && !C.includes(SELECTED_TOUR_COLOR);
    ```
  - `colors_in_list`: Als zweite Tour `gpx/synthetic_two_segments.gpx` importieren, mit demselben Pfadersatz wie in `photosSelfTest`. Farben als `getComputedStyle(tick).accentColor` lesen und als RGB vergleichen. Den Anfangszustand durch echte Klicks herstellen: Beide Touren sind ohne Häkchen, solange sie nicht ausgewählt sind.
    1. Die zweite Tour auswählen, dann die Zugspitz-Tour, dann wieder die zweite: Die jeweils ausgewählte ist violett. Die Zugspitz-Tour anhaken: Sie bekommt `C[0]`, denn bloßes Auswählen belegt keine Farbe.
    2. Die Zugspitz-Tour auswählen: violett. Wieder die zweite auswählen: Die Zugspitz-Tour hat wieder `C[0]`.
    3. Das Häkchen der Zugspitz-Tour entfernen, sie dann auswählen und die zweite anhaken: Die zweite bekommt `C[0]`.
    4. Die angehakte zweite Tour mit `api.trackDelete` löschen und `panel.refresh()` aufrufen. Eine neu importierte GPX-Tour mit neuer ID, angehakt neben der ausgewählten Zugspitz-Tour, bekommt wieder `C[0]`. Danach auch sie löschen.
  - `colors_on_map`: `view.setTours` mit zwei Touren auf **derselben** Linie (die Linie der Zugspitz-Tour), die ausgewählte absichtlich zuerst. Helfer `mapPixel(view, at, dx)`: zeichnet das Kartenbild während `render` in ein 2D-Canvas und liest den Punkt `dx` CSS-Pixel rechts von `at`; die Auflösung von `view.map.getCanvas()` beachten. Messpunkt ist die Mitte eines senkrechten Linienstücks, ohne Pins (vorher mit `setPhotoPins([])` und `setNotePins([])` leeren) und ohne hervorgehobenen Abschnitt.
    - Bei `dx = 0`: jeder Farbkanal höchstens 6 neben `SELECTED_TOUR_COLOR`.
    - Bei `dx = (TOUR_WIDTHS.selected.line + TOUR_WIDTHS.selected.casing) / 4`: alle drei Kanäle ≥ 245.
    - Danach nur die andere Tour zeichnen, in `C[0]`: bei `dx = 0` ebenso `C[0]`.
    - `TOUR_WIDTHS`: Beide Ränder sind breiter als ihre Linie, `(casing - line)` ist bei `selected` größer als bei `other`.
    - Am Ende Touren und Pins mit `await panel.reload()` wiederherstellen.
  - `casing_layers`: In `view.map.getStyle().layers` gilt `tours-casing` < `tours` < `tour-highlight-line` < `note-stems` < `photo-pins` < `note-pins` und `tours` < `planned-route-casing` und `tours` < `live-track`. In „Planen“ ist `tours-casing` unsichtbar, in „Touren“ wieder sichtbar. Nach `view.setBaseStyle("winter", null)` gelten Reihenfolge und Sichtbarkeit weiter. Danach wieder zu `"topo"` wechseln; jedes Mal auf den geladenen Stil warten wie in `photosSelfTest`.
  - `legend_color`: In `#legend-list` hat die Zeile mit dem Text `t("legend.track")` am `<i>` die CSS-Variable `--c` gleich `SELECTED_TOUR_COLOR`.
- [ ] **Step 2: Fehlschlagen sehen.** `tour-colors.ts` erst mit den Konstanten und leeren Methoden anlegen, `TOUR_WIDTHS` mit den Werten von oben. Touren-Selbsttest. Expected: `ok: false`; `colors_rules`, `colors_in_list`, `colors_on_map`, `casing_layers` und `legend_color` schlagen fehl, die übrigen Prüfungen bleiben wie vorher.
- [ ] **Step 3: Umsetzen.**
  - `ToursPanel.colorOf(id): string | null`: ausgewählt → `SELECTED_TOUR_COLOR`, sonst `TickedColors.get(id) ?? null`. `null` heißt beim Häkchen `accentColor = ""`. `TOUR_COLORS` entfällt.
  - `add` und `remove` werden im `change`-Handler neben `ticked` aufgerufen, vor `showOnMap()`. Das Häkchen bekommt seine Farbe sofort, ohne die Liste neu aufzubauen. `refresh()` ruft für verschwundene Touren auch `remove` auf.
  - `showOnMap` übergibt `selected`. Da nur die ausgewählte und angehakte Touren gezeichnet werden, hat jede eine Farbe.
  - `legend.ts` nimmt für `legend.track` `SELECTED_TOUR_COLOR`.
- [ ] **Step 4: Bestehen sehen.** Touren-Selbsttest. Expected: `ok: true`.
- [ ] **Step 5: README.** In „Touren“ ersetzen: Die ausgewählte Tour ist violett, angehakte haben andere Farben, alle mit weißem Rand. `OUTDOOR_SELFTEST_TOURS` um „Farben und Rand der Touren, Legende“ ergänzen.
- [ ] **Step 6: Commit.** `git commit -m "Draw the selected tour in violet and all tours with a white casing"`

### Task 2: Fotofenster mit Griffen und gemerkter Größe

**Files:**
- Create: `apps/base/ui/src/photo-size.ts`
- Modify: `apps/base/ui/src/photos.ts`, `apps/base/ui/index.html`, `apps/base/ui/src/style.css`, `apps/base/ui/src/i18n/de.ts`, `README.md`
- Test: `apps/base/ui/src/diagnostics.ts`

**Interfaces:**
- Produces, `photo-size.ts`:
  - `export const PHOTO_SIZE_KEY = "zerogrid.base.photo-size"`
  - `export interface Size { width: number; height: number }`
  - `export interface WantedSize { width: number | null; height: number | null }`. `null` ist das Standardmaß. Wer nur die Breite zieht, behält so die volle Höhe, auch nach dem Maximieren.
  - `export function parseWanted(stored: string | null): WantedSize`. Erwartet wird `WantedSize` als JSON, mit endlichen Zahlen > 0 oder `null`. Bei allem anderen sind beide Maße `null`.
  - `export function fitPhotoSize(wanted: WantedSize, map: Size): Size`, gerundet auf ganze Pixel:
    - `maxWidth = max(map.width - 252, min(120, map.width - 64))` (52 px rechts, 200 px Karte frei). Erst bei weniger als 372 px Kartenbreite wird der freie Streifen schmaler als 200 px, damit die Griffe erreichbar bleiben. Das legt der Plan fest, die Spec lässt es offen.
    - `maxHeight = max(map.height - 136, 0)` (12 px oben, 124 px unten)
    - Breite: `min(wanted.width === null ? 0.46 * map.width : max(wanted.width, 280), maxWidth)`
    - Höhe: `min(wanted.height === null ? maxHeight : max(wanted.height, 240), maxHeight)`
  - `export class PhotoSize { constructor(viewer: HTMLElement, wrap: HTMLElement); stop(): void }`. Der Konstruktor liest den gespeicherten Wert, setzt die Größe und verbindet die Griffe. Ein `ResizeObserver` auf `wrap` (`#map-wrap`) setzt die Größe neu. `stop()` beendet ein laufendes Ziehen und speichert wie beim Loslassen.
- HTML: in `#photo-viewer` drei `<div class="photo-resize" data-edge="left|bottom|corner"></div>`. Die Ecke bekommt in `PhotoStrip` den `title` `t("photos.resize")`: „Ziehen ändert die Größe, Doppelklick setzt sie zurück“.

- [ ] **Step 1: Tests schreiben.** Neue Funktion `photoSizeSelfTest(view, panel, report): Promise<boolean>`, nach `tourColorsSelfTest` aufgerufen und Teil von `report.ok`. Helfer `drag(el, dx, dy, { release = true } = {})`: `mousedown` (`buttons: 1`) in der Mitte von `el`, zwei `mousemove` (`buttons: 1`) und, wenn `release` gesetzt ist, `mouseup`. Die Ereignisse nach dem `mousedown` gehen mit `bubbles: true` an `document.elementFromPoint(x, y)`, außerhalb der Seite an `document.body`. So laufen sie durch dieselben Elemente wie bei einer echten Maus.
  - `size_rules`:

    ```ts
    const none = { width: null, height: null };
    const big = { width: 2000, height: 1200 };
    fitPhotoSize(none, big)                                             // { width: 920, height: 1064 }
    fitPhotoSize({ width: 100, height: 100 }, big)                      // { width: 280, height: 240 }
    fitPhotoSize({ width: 5000, height: 5000 }, big)                    // { width: 1748, height: 1064 }
    fitPhotoSize({ width: 500, height: null }, big)                     // { width: 500, height: 1064 }
    fitPhotoSize({ width: 500, height: 500 }, { width: 400, height: 300 }) // { width: 148, height: 164 }
    fitPhotoSize({ width: 500, height: 500 }, { width: 300, height: 300 }) // { width: 120, height: 164 }
    parseWanted('{"width":500,"height":null}')                          // { width: 500, height: null }
    // all of these give `none`:
    [null, "", "x", "null", "[]", "5", '{"width":500}', '{"width":-1,"height":300}',
     '{"width":"500","height":300}', '{"width":1e999,"height":300}']
    ```
  - Für die übrigen Tests zuerst ein Foto über den Filmstreifen öffnen und mit einem Doppelklick auf die Ecke zurücksetzen. „Gespeichert“ meint `localStorage.getItem(PHOTO_SIZE_KEY)`. Vor jedem Test ist die Größe so weit von den Grenzen entfernt, dass der ganze Weg möglich ist; alle Maße ±1 px.
  - `size_default`: entspricht `fitPhotoSize(none, <Größe von #map-wrap>)`, nichts gespeichert. Die rechte obere Ecke bleibt in allen folgenden Tests an derselben Stelle.
  - `size_click_saves_nothing` (Fokus 1): ein Klick ohne Bewegung auf jeden der drei Griffe. Größe unverändert, nichts gespeichert.
  - `size_drag`: linker Griff um `dx = +80` → 80 px schmaler, Höhe gleich, gespeicherte Höhe `null`. Unterer Griff um `dy = -120` → 120 px niedriger, Breite gleich. Ecke um `(-40, +30)` → 40 px breiter und 30 px höher. Gespeichert ist immer die gezeigte Größe, außer bei der noch nicht gezogenen Höhe. Kartenmitte und Zoom sind dabei unverändert. Währenddessen (`release: false`) hat `#map` `pointer-events: none`, der `localStorage`-Wert ist noch der alte, und `#photo-hover` ist versteckt. Nach dem Loslassen gilt wieder der normale `pointer-events`-Wert. `#photo-image` liegt immer ganz in `#photo-viewer` und hat `object-fit: contain`.
  - `size_limits`: Ecke um `(+5000, -5000)` → 280 × 240. Ecke um `(-5000, +5000)` → größtmöglich, links bleiben 200 px, unten liegt das Fenster über `#filmstrip`. Gespeichert sind die begrenzten Werte. Jeder Griff ist in beiden Fällen mit `document.elementFromPoint` in seiner sichtbaren Mitte zu treffen.
  - `size_small_window` (Fokus 2): mit gespeicherten 600 × 500 px (durch Ziehen) `#map-wrap` über `style.flex = "0 0 600px"` verschmälern und auf den `ResizeObserver` warten. Die Breite ist 348, gespeichert bleibt 600. Den unteren Griff um `dy = -50` ziehen: Gespeichert sind 600 × 450. Nach `style.flex = ""` ist das Fenster 600 × 450 groß.
  - `size_lost_mouseup` (Fokus 3): mit `release: false` ziehen, dann eine Bewegung mit `buttons: 0` an anderer Stelle. Das Ziehen ist beendet, gespeichert ist die zuletzt mit gedrückter Taste gezeigte Größe. Weitere Bewegungen ändern nichts.
  - `size_escape_while_dragging` (Fokus 4): mit `release: false` ziehen, dann Escape. Das Foto ist zu, `#map` reagiert wieder, und spätere Bewegungen ändern die gespeicherte Größe nicht.
  - `size_reset`: Foto wieder öffnen, Größe ändern, dann echter Doppelklick auf die Ecke (zweimal `mousedown`/`mouseup`/`click`, dann `dblclick`). Standardgröße, nichts gespeichert.
  - `size_after_reload`, ganz am Ende von `toursSelfTest` nach der Berechnung von `report.ok`:
    1. Foto der neu angelegten Tour öffnen und die Ecke um `(+100, -100)` ziehen. Dann `{ report, shown, saved }` als JSON in `sessionStorage` unter `zerogrid.selftest.photo-size` ablegen, `location.reload()` aufrufen und ohne `probeReport` zurückkehren.
    2. `toursSelfTest` prüft diesen Eintrag zuallererst. Ist er da, löscht es ihn, importiert nichts und arbeitet mit dem alten `report` weiter. Stufe 1: „Touren“ öffnen, warten, bis die Liste da ist, die Tour auswählen und ein Foto öffnen. Das Fenster muss `shown` groß sein. Dann `localStorage` auf `"x"` setzen, Stufe 2 mit dem bisherigen Ergebnis eintragen und noch einmal neu laden.
    3. Stufe 2: Foto wieder öffnen. Jetzt gilt die Standardgröße. Beide Ergebnisse stehen im `report` und in `ok`, danach folgt einmal `api.probeReport(report)`. Fehler in jeder Stufe werden wie bisher als `ok: false` mit `error` gemeldet.
- [ ] **Step 2: Fehlschlagen sehen.** `photo-size.ts` mit Konstanten und Platzhaltern anlegen, die leere Werte zurückgeben. Fehlende Griffe müssen als fehlgeschlagene Prüfung gemeldet werden, nicht als Abbruch des ganzen Tests. Touren-Selbsttest. Expected: `ok: false`; `size_rules` und die Prüfungen mit Griffen schlagen fehl, alle Tests aus Task 1 bestehen.
- [ ] **Step 3: Umsetzen.**
  - **Ziehen:** `mousedown` (nur linke Taste, `preventDefault`) merkt sich Mausposition und **gezeigte** Größe. `mousemove` und `mouseup` hängen nur während des Ziehens an `window`. Neues Maß = Startmaß minus `dx` (Breite) oder plus `dy` (Höhe), durch `fitPhotoSize` begrenzt. Nur die Maße, die der Griff ändert, kommen in die gewünschte Größe. Ohne Bewegung wird nichts geändert oder gespeichert. Ein `mousemove` ohne gedrückte linke Taste beendet das Ziehen, ohne seine Position noch anzuwenden.
  - Beim Ziehen hat `#map-wrap` die Klasse `resizing`. Sie setzt `pointer-events: none` auf `#map` und `#photo-hover`, `user-select: none` und den Mauszeiger des Griffs. Wer einen Griff drückt, schließt ein offenes Vorschaufenster.
  - **Zurücksetzen:** `dblclick` auf die Ecke setzt beide Maße auf `null` und entfernt den Eintrag.
  - **CSS:** Bei `#photo-viewer` entfallen `bottom` und `width` (`box-sizing: border-box` gilt schon überall), Breite und Höhe setzt `PhotoSize` direkt am Element. Die Griffe liegen über dem Inhalt: Rand 10 px breit, zur Hälfte außerhalb des Fensters, Ecke 18 × 18 px mit einer sichtbaren Markierung. Mauszeiger: `ew-resize`, `ns-resize`, `nesw-resize`. Das Fenster darf keinen Teil der Griffe abschneiden. Bei 280 × 240 px bleiben alle Knöpfe bedienbar.
  - `PhotoStrip` erzeugt `PhotoSize` im Konstruktor und ruft in `close()` `stop()` auf.
- [ ] **Step 4: Bestehen sehen.** Touren-Selbsttest. Expected: `ok: true`, das JSON erscheint genau einmal.
- [ ] **Step 5: README.** In „Touren“ bei den Fotos: Größe am linken und unteren Rand oder an der Ecke ziehen, Base merkt sie sich, Doppelklick auf die Ecke setzt sie zurück. `OUTDOOR_SELFTEST_TOURS` um „Größe der Fotoansicht, auch nach dem Neuladen“ ergänzen.
- [ ] **Step 6: Commit.** `git commit -m "Let the photo view be resized and remember its size"`

### Task 3: Ort des Fotos in der größeren freien Fläche

**Files:**
- Modify: `apps/base/ui/src/photo-size.ts`, `apps/base/ui/src/photos.ts`
- Test: `apps/base/ui/src/diagnostics.ts`

**Interfaces:**
- Consumes: aus Task 2 die Griffe, `fitPhotoSize` und den Testhelfer `drag`.
- Produces, `photo-size.ts`:
  - `export interface Box { left: number; top: number; right: number; bottom: number }`
  - `export function freeMiddleOffset(map: Box, viewer: Box, strip: Box): [number, number]`: Abstand der Mitte der größeren freien Fläche von der Kartenmitte. Links: `map.left` bis `viewer.left`, `map.top` bis `strip.top`. Darunter: volle Kartenbreite, `viewer.bottom` bis `strip.top`. Negative Breiten und Höhen zählen als 0, bei Gleichstand gilt links.

- [ ] **Step 1: Tests schreiben**, in `photoSizeSelfTest` vor dem Zurücksetzen:
  - `free_middle_rules`, mit `map = { left: 0, top: 0, right: 2000, bottom: 1200 }` und `strip = { left: 12, top: 1088, right: 1988, bottom: 1166 }`:

    ```ts
    freeMiddleOffset(map, { left: 1028, top: 12, right: 1948, bottom: 1076 }, strip) // [-486, -56], left
    freeMiddleOffset(map, { left: 200, top: 12, right: 1948, bottom: 312 }, strip)   // [0, 100], below
    // moving all three boxes by (300, 50) changes neither result
    ```
  - `photo_place`: nacheinander ein schmales, volles Fenster (Standardgröße) und ein breites, niedriges (Ecke um `(-5000, -5000)`). Jeweils ein Foto mit Ort über den Filmstreifen öffnen, dann mit `#photo-next` zu einem anderen mit Ort blättern. Jedes Mal auf `moveend` und `idle` warten. `view.map.project` des Fotoorts liegt höchstens 2 px neben Kartenmitte plus `freeMiddleOffset(...)` aus den aktuellen Rechtecken. Er liegt innerhalb von `#map` und außerhalb von `#photo-viewer` und `#filmstrip`. Beim breiten, niedrigen Fenster liegt er darunter, sonst links.
- [ ] **Step 2: Fehlschlagen sehen.** `freeMiddleOffset` zuerst als Platzhalter `return [0, 0]`. Touren-Selbsttest. Expected: `free_middle_rules` und `photo_place` schlagen fehl.
- [ ] **Step 3: Umsetzen.** `freeMiddleOffset` schreiben. `visibleMiddleOffset()` in `photos.ts` ruft es nur noch mit den drei Rechtecken auf.
- [ ] **Step 4: Bestehen sehen.** Touren-Selbsttest. Expected: `ok: true`.
- [ ] **Step 5: Commit.** `git commit -m "Centre a photo's place in the larger free part of the map"`

### Task 4: Farben auf der echten Karte auswählen und alles prüfen

**Files:**
- Modify: `apps/base/ui/src/tour-colors.ts` und `map.ts` (`TOUR_WIDTHS`), nur Werte und nur, wenn die Bilder es nahelegen
- Vorübergehend, wird nicht committet: `apps/base/ui/src/diagnostics.ts`

**Interfaces:**
- Consumes: `SELECTED_TOUR_COLOR`, `TICKED_TOUR_COLORS`, `TOUR_WIDTHS`, `MapView.setTours`
- Produces: die endgültigen Werte und Bilder für den Nutzer. Namen und Signaturen bleiben gleich.

- [ ] **Step 1: Kartenkopie anlegen.** Frisches `T=$(mktemp -d)` mit Ordner `$T/regions`. Dorthin **kopieren**, nicht verlinken: `cp -a ~/.local/share/de.zeibig.zerogrid.base/regions/isarwinkel-achensee "$T/regions/"` (103 MB). Sonst nichts aus dem echten Datenordner lesen. Expected: Base mit `OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SNAPSHOT="$T/plain.png" OUTDOOR_SNAPSHOT_VIEW=11.52,47.66,14 OUTDOOR_SNAPSHOT_STYLE=topo` zeigt im Bild die Offline-Topokarte mit Wegen.
- [ ] **Step 2: Bilder machen.** In `snapshot()` vorübergehend, jede Zeile mit `// TEMP-SHOT`: Vor dem Bild `setTrackVisible(true)` aufrufen. Dann mit `queryRenderedFeatures` sichtbare Linien der Kartenebenen nehmen, nach Ebene verteilt, und als Touren genau auf diese Linien legen. Jede Linie kommt einmal als ausgewählte und einmal als andere Tour dran. Alle Werte aus `TICKED_TOUR_COLORS` müssen vorkommen, dafür darf es mehrere Bilder geben. Neben den belegten Stücken muss der Weg ohne Tour zu sehen sein, zum Vergleich.
  - Sommer (`topo`): `trail-path`, `trail-path-mountain`, `trail-path-alpine`, `trail-mtb`, `route-hiking`, `route-bicycle`, `route-mtb`
  - Winter (`winter`): `trail-path-mountain`, `trail-path-alpine`, `piste-downhill`, `piste-nordic`, `piste-sled`, `piste-skitour`
  - Zoom 12, 14 und 16. Fehlt eine Ebene im Ausschnitt, einen anderen Ausschnitt der Region nehmen. Gibt es sie in der Region nicht, im Bericht nennen.
  - Ein Bild mit allen Farben nebeneinander und eins, in dem die ausgewählte Tour andere Touren kreuzt.
- [ ] **Step 3: Werte festlegen.** Die Bilder ansehen. Violett und Ränder müssen sich bei jedem Zoom von jeder Linie abheben, die Farben auch voneinander. Sonst Werte ändern und die Bilder neu machen. Mindestens fünf Farben, kein Violett darunter. `SELECTED_TOUR_COLOR` bleibt erkennbar violett. Der Rand der ausgewählten Tour bleibt breiter als der anderer Touren.
- [ ] **Step 4: Aufräumen.** Alle `TEMP-SHOT`-Zeilen und `"$T"` löschen, die Bilder vorher in den Scratchpad-Ordner kopieren. Run: `! grep -rn 'TEMP-SHOT' apps/base/ui/src && git diff --stat`. Expected: keine Treffer, geändert sind höchstens `tour-colors.ts` und `map.ts`.
- [ ] **Step 5: Alles prüfen.** Run, nacheinander und jeweils ohne Fehler:
  - Touren-Selbsttest mit simuliertem Whisper und einmal mit `OUTDOOR_WHISPER=/nonexistent`: beide Male `ok: true`
  - `OUTDOOR_SELFTEST_SHELL=1`, ebenfalls mit frischem Datenordner: `ok: true`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings`
  - `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors`
- [ ] **Step 6: Commit**, nur wenn sich Werte geändert haben. `git commit -m "Choose the tour colours on the real maps"`

**Ende:** Anhalten. Der Nutzer bekommt die Bilder mit ihren vollständigen Pfaden und einen Befehl für den Handtest. Er prüft das Fotofenster selbst maximiert auf dem 32-Zoll-Bildschirm: alle drei Griffe, Neustart, kleineres Fenster und zurück, Doppelklick, breites und niedriges Fenster. Für den Handtest startet Base mit `OUTDOOR_DATA_DIR="$HOME/zerogrid-test"`. Erst danach nach Push, PR und Merge fragen.
