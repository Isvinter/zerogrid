# 3D-Replay von Flügen, Etappe 1 (Base) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Base lässt sich ein Flug mit Aufzeichnung in 3D über dem Gelände abspielen, mit den Kamera-Arten „Verfolgen“ und „Frei“.

**Architecture:** Ein gemeinsamer Kern in schlichtem JavaScript (`ui-shared/replay/`) rechnet (Punkte, Höhenabgleich, Steigen, Dreiecke) und zeichnet als MapLibre-Custom-Layer über dem MapLibre-Gelände; er bekommt Karte und `MercatorCoordinate` übergeben und hat keine Knöpfe. Base liefert die Daten (Profil plus Bodenhöhen aus `core-maps`) und die Bedienung (Knopf, Leiste, Profil-Marke, Tasten). Sky nutzt in Etappe 2 dieselben zwei Dateien.

**Tech Stack:** JavaScript-ES-Module mit JSDoc-Typen (Kern), TypeScript + Vite (Base-Oberfläche), MapLibre GL JS 6.18, WebGL2, Rust (`core-app`, Tauri-Befehl), Node-Tests (`node --test`).

**Spec:** `docs/superpowers/specs/2026-12-19-flug-replay-3d-design.md`. Anschauung, kein Ausgangscode: `apps/base/ui/src/replay-spike.ts` auf dem Branch `spike/flug-replay-3d` (`git show spike/flug-replay-3d:apps/base/ui/src/replay-spike.ts`); Shader, Rechnung relativ zum ersten Punkt und Gelände-Einbau dort haben funktioniert.

## Global Constraints

- Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch (über `apps/base/ui/src/i18n/de.ts`).
- Der Kern (`ui-shared/replay/*.js`) importiert nichts außer sich selbst, nutzt kein TypeScript, kein `maplibre-gl`-Import, keinen Bundler-Sonderweg: Sky lädt ihn ohne Build-Schritt.
- Der Kern nutzt von MapLibre nur: `setTerrain`, `setSky`, `addSource`/`removeSource`, `addLayer`/`removeLayer`, `getStyle`, `jumpTo` (mit `elevation`), `setCenterClampedToGround`, `transformCameraUpdate`, `getPitch`/`setMaxPitch`/`getMaxPitch`, `triggerRepaint`, `on`/`off`, im Layer `defaultProjectionData.mainMatrix`, dazu `MercatorCoordinate.fromLngLat`. Kommt etwas hinzu, im Pull Request nennen (Etappe 2 prüft die Liste gegen MapLibre 5.24).
- Feste Werte aus dem Entwurf: Tempo 1×, 5×, 10×, 30×, 60×, 120×, Vorgabe 10×; Steigen über 4 s; Farbgrenze ±3 m/s; Lücke ab mehr als 30 s; Höhenabgleich höchstens 150 m; Startneigung 70°, höchste Neigung 85°; Überhöhung 1.
- Kein Zeichnen im Stand: eine Bildschleife (`requestAnimationFrame`) läuft nur beim Abspielen.
- Nach dem Schließen ist die Karte wie vorher: kein Gelände, kein Himmel, keine Replay-Quelle, alte Neigung und alte Höchstneigung, Bildmitte wieder am Boden.
- Selbsttests bedienen die Oberfläche mit echten Maus- und Tastatureingaben.
- Vor jedem Commit: `cargo fmt`, `cargo clippy --all-targets`, `cargo test`, `node --test apps/base/ui/tests/*.test.mjs`, `(cd apps/base/ui && pnpm build)`.

## Review Focus

1. **Zeiten, die nicht steigen** (doppelte oder rückwärts laufende Zeitstempel in der IGC-Datei): Der Flug spielt trotzdem ab; solche Punkte fallen weg, nichts teilt durch null. → Test in Task 1.
2. **Sehr langer Flug** (8 h bei 1 Hz, 28 800 Punkte): Aufbereiten und Dreiecke bauen ohne Fehler (kein „zu viele Argumente“ durch `...`-Spread) und zügig. → Test in Task 1.
3. **Stil-Wechsel bei offenem Replay** (Nutzer schaltet die Karte um, oder die automatische Flugkarte greift): Replay bleibt offen und sichtbar, Gelände und Ebene sind wieder da. → Test in Task 3 (falsche Karte) und Selbsttest in Task 5.
4. **Flug verlassen, während es läuft** (anderer Flug, anderer Bereich, Flug gelöscht): Replay schließt, Karte ist wiederhergestellt, keine Bildschleife läuft weiter. → Tests in Task 3 und Selbsttest in Task 5.
5. **Springen außerhalb des Flugs** (Schieber ganz am Ende, Pfeiltaste über den Rand, `NaN`): Stelle wird auf Anfang oder Ende begrenzt, Abspielen am Ende hält an. → Tests in Task 1 und 3.

---

### Task 1: Rechnung des Kerns

**Files:**
- Create: `ui-shared/replay/replay-core.js`
- Create: `apps/base/ui/tests/replay-core.test.mjs`
- Modify: `apps/base/ui/tsconfig.json` (`"allowJs": true, "checkJs": true`, `include` um `"../../../ui-shared"` erweitern)
- Modify: `docs/ENTWICKELN.md` (bei den Node-Tests ein Satz: der Kern des Replays liegt in `ui-shared/replay/` und wird über die Tests von Base geprüft)

**Interfaces:**
- Produces (alles `export`, Typen als JSDoc-`@typedef` in der Datei):
  - `SPEEDS = [1, 5, 10, 30, 60, 120]`, `DEFAULT_SPEED = 10`
  - `RawPoint = { t: number, lon: number, lat: number, ele: number | null, ground: number | null }` (`t` in ms seit 1970)
  - `Ends = { startMs: number, endMs: number, startGrounded: boolean, endGrounded: boolean }`
  - `Fix = { t, lon, lat, ele, shown, ground, climb, gap }`: `ele` aufgezeichnete Höhe (Lücken gefüllt), `shown` Höhe fürs Bild (angeglichen, nie unter `ground + 2`), `ground: number | null`, `climb` in m/s, `gap: boolean` (das Stück vom Punkt davor ist eine Lücke)
  - `Flight = { fixes: Fix[], durationMs: number, aligned: boolean }`
  - `prepare(points: RawPoint[], ends: Ends): Flight | null`
  - `Moment = { t, lon, lat, ele, shown, agl: number | null, climb, speedMps }`
  - `momentAt(flight: Flight, ms: number): Moment` (`ms` seit dem ersten Fix)
  - `climbColor(climb: number): [number, number, number]`
  - `STRIDE = 12`; `ribbon(fixes: Fix[], project: (fix: Fix) => [number, number, number]): Float32Array`

- [ ] **Step 1: Write the failing tests** in `apps/base/ui/tests/replay-core.test.mjs` (Import: `await import("../../../../ui-shared/replay/replay-core.js")`). Hilfsfunktion `line(n, stepMs, make)` für Punktreihen. Tests und ihre Aussagen:
  - `prepare needs two timed points with an altitude`: `[]`, ein Punkt, und zwei Punkte mit `ele: null` ergeben `null`.
  - `a missing altitude takes the one before, a leading one the first known`: `ele` `[null, 1000, null, 1010]` → `fixes.map(f => f.ele)` gleich `[1000, 1000, 1000, 1010]`.
  - `points whose time does not rise are dropped`: Zeiten `[0, 1000, 1000, 500, 2000]` → 3 Fixes mit `t` `[0, 1000, 2000]`.
  - `both ends on the ground: the offset is mixed over time`: 11 Punkte alle 60 s, `ele` überall 1040, `ground` am Start 1000, am Ende 1020, dazwischen `null`, beide Enden `Grounded` → `aligned === true`, `shown` am ersten Fix 1000, am letzten 1020, am mittleren 1010; `ele` bleibt 1040.
  - `one end on the ground: its offset holds for the whole flight`: nur `startGrounded` → `shown` überall `ele - 40`.
  - `no end on the ground, or more than 150 m off: nothing is aligned`: beide `false` → `aligned === false`, `shown === ele`; Versatz 151 m an einem Ende mit `Grounded` → dieses Ende zählt nicht.
  - `the measuring times are clamped into the recording`: `startMs` vor dem ersten und `endMs` nach dem letzten Punkt wirken wie erster und letzter Punkt.
  - `a point below the ground is lifted to 2 m above it`: nicht angeglichen, `ele` 990, `ground` 1000 → `shown === 1002`; `momentAt(...).agl === 0`.
  - `unknown ground gives no height above ground`: `ground: null` → `agl === null`, `shown === ele`.
  - `a gap is a step of more than 30 s`: Abstände 30 000 ms → `gap === false`, 30 001 ms → `true`; der erste Fix hat `false`.
  - `climb is the change of altitude over 4 s`: gleichmäßig +2 m je Sekunde → `climb` rund 2 (±1e-9) ab der 4. Sekunde; am Anfang über die vorhandene Spanne; erster Fix 0.
  - `momentAt mixes between two fixes and clamps`: halbe Strecke zwischen zwei Fixes → Mittelwerte von `lon`, `lat`, `ele`, `shown`; `ms` gleich `-5`, `durationMs + 5` und `NaN` → erster, letzter, erster Fix.
  - `speed over ground over 4 s`: Punkte je Sekunde 10 m weiter nach Norden (10 m ≙ `10 / 111_320` Grad Breite) → `speedMps` zwischen 9,9 und 10,1.
  - `climbColor runs from blue over neutral to red and is clamped`: `climbColor(-3)` gleich `[0.13, 0.4, 0.85]`, `climbColor(0)` gleich `[0.95, 0.95, 0.92]`, `climbColor(3)` gleich `[0.86, 0.15, 0.12]`, `climbColor(-9)` gleich `climbColor(-3)`, `climbColor(1.5)` komponentenweise die Mitte aus neutral und rot.
  - `ribbon has six vertices of 12 numbers per segment`: 3 Fixes → Länge `2 * 6 * 12`; je Vertex: Position (3), anderes Ende (3), Seite (±1), Zeit in s seit dem ersten Fix, Farbe (3, `climbColor` des Fix am Vertex), Lücke (0/1, vom Segment). Ein Fix → Länge 0.
  - `a long flight is prepared without an error` (Review Focus 2): 28 800 Punkte je Sekunde → `prepare` und `ribbon` laufen durch, `ribbon(...).length === 28_799 * 72`, zusammen unter 2 s.

- [ ] **Step 2: Run tests to verify they fail**

Run: `node --test apps/base/ui/tests/replay-core.test.mjs`
Expected: FAIL (Modul nicht gefunden).

- [ ] **Step 3: Implement `ui-shared/replay/replay-core.js`** mit den Signaturen oben. Was Tests und Signaturen nicht festlegen:
  - Höhenabgleich: Versatz an einem Ende = gefüllte Höhe minus `ground` des Fix, der der Messzeit am nächsten liegt; ein Ende zählt nur mit `Grounded === true`, bekanntem `ground` und `|Versatz| <= 150`. Zwischen zwei gültigen Enden linear über die Zeit, vor dem ersten und nach dem zweiten Messpunkt konstant.
  - `climb` und `speedMps` schauen vom Punkt aus 4000 ms zurück (Stelle per Mischen zwischen Fixes), nie über eine Lücke hinweg weiter als bis zu deren Ende.
  - `ribbon`: Reihenfolge der sechs Vertices wie im Versuch (`segments` in `replay-spike.ts`).
  - Die Datei beginnt mit `// @ts-check`.

- [ ] **Step 4: Run tests and typecheck**

Run: `node --test apps/base/ui/tests/replay-core.test.mjs && (cd apps/base/ui && pnpm typecheck)`
Expected: alle Tests PASS, keine Typfehler.

- [ ] **Step 5: Commit** (`git add ui-shared apps/base/ui/tests/replay-core.test.mjs apps/base/ui/tsconfig.json docs/ENTWICKELN.md`; Nachricht: `Add the calculation of the 3D flight replay`)

---

### Task 2: Bodenhöhen unter dem Flug

**Files:**
- Modify: `crates/core-app/src/flights/mod.rs` (gemeinsame Auswahl der Profilpunkte)
- Modify: `crates/core-app/src/app.rs` oder `crates/core-app/src/flights/import.rs` (dort liegt `RegionTerrain`)
- Create: `crates/core-app/tests/flights_ground.rs`
- Modify: `apps/base/src-tauri/src/commands.rs`, `apps/base/src-tauri/src/main.rs` (Befehl anmelden)
- Modify: `apps/base/ui/src/api.ts`

**Interfaces:**
- Produces:
  - Rust: `impl App { pub fn flight_ground(&self, id: Uuid) -> Result<Vec<Option<f64>>, AppError> }`: je Punkt von `FlightDetail::profile` (gleiche Auswahl, gleiche Reihenfolge, gleiche Länge) die Bodenhöhe aus den eingeschalteten Regionen, `None` ohne Daten. Ein Track ohne Flug oder ohne Punkte gibt einen leeren Vektor.
  - Tauri: `flight_ground(id: Uuid) -> CommandResult<Vec<Option<f64>>>`
  - TypeScript: `api.flightGround(id: string): Promise<(number | null)[]>`

- [ ] **Step 1: Write the failing test** `crates/core-app/tests/flights_ground.rs`. Aufbau wie `crates/core-app/tests/regions_offline.rs` und `flights_import.rs` (Hilfen in `tests/common`): Region `fixtures/regions/mini` installieren, `fixtures/flights-map/sylvenstein.igc` importieren.
  - `ground_follows_the_profile`: `flight_ground(id)?.len() == track_detail(id)?.flight.unwrap().profile.len()`, mindestens ein Wert ist `Some`, und jeder `Some`-Wert gleicht `RegionStore::elevation(lat, lon)` des Profilpunkts am selben Index.
  - `no_region_no_ground`: ohne installierte Region sind alle Werte `None`, die Länge stimmt weiter.
  - `a_tour_has_no_ground`: für eine Tour (kein Flug) ein leerer Vektor.

- [ ] **Step 2: Run** `cargo test -p core-app --test flights_ground` → FAIL (`flight_ground` fehlt).

- [ ] **Step 3: Implement.** Die Auswahl „Punkte mit Zeit“ aus `flight_detail` in eine Funktion `profile_points(track: &Track) -> impl Iterator<Item = &TrackPoint>` in `flights/mod.rs` ziehen und in beiden Stellen nutzen, damit die Indizes nie auseinanderlaufen. Höhen über `RegionStore::elevation`; ein Lesefehler einer Kachel gibt `None` für den Punkt (wie `RegionTerrain`). Der Tauri-Befehl folgt dem Muster von `track_detail` (`commands.rs:357`).

- [ ] **Step 4: Run** `cargo test -p core-app && cargo clippy --all-targets` → PASS, keine Warnungen.

- [ ] **Step 5: Commit** (`Add the ground elevation below a flight`)

---

### Task 3: Ebene und Steuerung des Kerns

**Files:**
- Create: `ui-shared/replay/replay-view.js`
- Create: `apps/base/ui/tests/replay-view.test.mjs`

**Interfaces:**
- Consumes: aus Task 1 `Flight`, `momentAt`, `ribbon`, `STRIDE`, `SPEEDS`, `DEFAULT_SPEED`.
- Produces:
  - `ReplayState = { ms: number, durationMs: number, playing: boolean, speed: number, camera: "follow" | "free", aligned: boolean, moment: Moment }`
  - `class Replay`
    - `constructor(map, MercatorCoordinate, flight: Flight, onState: (state: ReplayState) => void, env = { requestFrame: requestAnimationFrame, cancelFrame: cancelAnimationFrame, now: () => performance.now() })`: baut Gelände, Himmel und Ebene ein, stellt die Kamera (Verfolgen, Neigung 70°, Zoom 14,5, Höchstneigung 85°), meldet den ersten Zustand; spielt nicht von selbst.
    - `play(): void`, `pause(): void`, `toggle(): void`
    - `seek(ms: number): void` (begrenzt auf `0..durationMs`, `NaN` → 0)
    - `step(seconds: number): void` (springt relativ, für die Pfeiltasten)
    - `setSpeed(speed: number): void` (nur Werte aus `SPEEDS`, sonst unverändert)
    - `setCamera(camera: "follow" | "free"): void`
    - `get state(): ReplayState`
    - `close(): void` (zweimal aufrufbar)
  - Namen im Stil: Quelle `replay-dem`, Ebene `replay-flight`.

- [ ] **Step 1: Write the failing tests** `apps/base/ui/tests/replay-view.test.mjs` gegen eine falsche Karte: ein Objekt, das jeden Aufruf mit Argumenten in eine Liste schreibt, `getStyle()` mit `sources: { dem: { type: "raster-dem", tiles: ["x"], encoding: "terrarium", tileSize: 512, maxzoom: 13 } }` beantwortet, `getSource`/`getLayer` aus dem Hinzugefügten, `getPitch() → 0`, `getMaxPitch() → 60`, und `on`/`off` mit auslösbaren Ereignissen (`fire(name)`). `env` mit einer von Hand gestellten Uhr und einer Liste wartender Bilder (`runFrame()`); `MercatorCoordinate` als `{ fromLngLat: ([lon, lat], alt) => ({ x: lon, y: lat, z: alt }) }`. Der Flug kommt aus `prepare` mit 10 Punkten je 10 s.
  - `opening adds terrain from a source of its own and the layer`: `addSource("replay-dem", …)` mit den Kacheln von `dem`, `setTerrain({ source: "replay-dem", exaggeration: 1 })`, `addLayer` mit `id: "replay-flight"`, `type: "custom"`, `renderingMode: "3d"`, `setMaxPitch(85)`, `setCenterClampedToGround(false)`; `state.playing === false`, `state.camera === "follow"`, `state.speed === 10`.
  - `nothing is drawn at rest`: nach dem Öffnen und nach `pause()` wartet kein Bild in `env`.
  - `playing advances by the elapsed time times the speed`: `play()`, Uhr +100 ms, `runFrame()` → `state.ms === 1000`; `setSpeed(60)`, Uhr +100 ms, `runFrame()` → `state.ms === 7000`.
  - `the end stops the replay, playing again starts at the front` (Review Focus 5): bis über `durationMs` laufen lassen → `playing === false`, `ms === durationMs`, kein wartendes Bild; `play()` → `ms === 0`.
  - `seek and step are clamped` (Review Focus 5): `seek(-1)`, `seek(1e12)`, `seek(NaN)`, `step(-9999)` → 0, `durationMs`, 0, 0.
  - `setSpeed ignores other values`: `setSpeed(7)` lässt 10.
  - `following keeps the glider in the centre without stopping gestures`: im Modus Verfolgen ist `map.transformCameraUpdate` eine Funktion, deren Ergebnis `center` und `elevation` des aktuellen Moments (`lon`, `lat`, `shown`) trägt; beim Abspielen ruft das Replay weder `jumpTo` noch `easeTo` noch `stop` auf (nur `triggerRepaint`).
  - `panning switches to free`: `fire("dragstart")` → `state.camera === "free"`, `transformCameraUpdate` ist `null`, `setCenterClampedToGround(true)` wurde gerufen; `fire("rotatestart")` und `fire("zoomstart")` ändern die Kamera-Art nicht.
  - `back to follow keeps bearing, pitch and zoom`: `setCamera("follow")` setzt nur Mitte und Höhe (der `jumpTo`-Aufruf enthält weder `zoom` noch `pitch` noch `bearing`).
  - `a new style keeps the replay` (Review Focus 3): hinzugefügte Quellen und Ebenen der falschen Karte leeren, `fire("style.load")` → Quelle, Gelände, Himmel und Ebene sind wieder da, `state.ms` unverändert.
  - `closing restores the map and stops the loop` (Review Focus 4): während des Abspielens `close()` → `removeLayer("replay-flight")`, `setTerrain(null)`, `removeSource("replay-dem")`, `setSky` zurück auf den Wert von vorher (`undefined` hier), `setCenterClampedToGround(true)`, `transformCameraUpdate === null`, Neigung zurück auf 0 und `setMaxPitch(60)`, alle `on` haben ihr `off`, kein wartendes Bild; ein zweites `close()` ruft nichts mehr auf.
  - `every change reports the state`: `onState` kam nach `seek`, `play`, `pause`, `setSpeed`, `setCamera` und je abgespieltem Bild.

- [ ] **Step 2: Run** `node --test apps/base/ui/tests/replay-view.test.mjs` → FAIL (Modul fehlt).

- [ ] **Step 3: Implement `ui-shared/replay/replay-view.js`** (`// @ts-check`). Was die Tests nicht festlegen:
  - WebGL-Ebene wie im Versuch, mit diesen Änderungen: Farbe je Vertex aus dem Puffer (geflogener Teil kräftig in Steigfarbe, kommender Teil einfarbig hellgrau mit Deckkraft 0,25); Lücken-Segmente halbe Breite, hellgrau, Deckkraft 0,4; Breite der Linie 3 px, des Lots 1,5 px, Zeichen des Schirms 16 px (Kreis, weißer Rand), alles mal `devicePixelRatio`; Positionen relativ zum ersten Fix; Höhe für das Bild ist `shown`. Das Lot reicht bis zur Höhe 0; das Gelände verdeckt den Rest.
  - Uniform-Orte einmal in `onAdd` holen, in `render` keine neuen Arrays außer der Matrix; `onRemove` gibt Programme, Puffer und VAOs frei.
  - Himmel: `sky-color #6fa8dc`, `horizon-color #dfeaf5`, `fog-color #dfeaf5`, `sky-horizon-blend 0.6`, `horizon-fog-blend 0.6`, `fog-ground-blend 0.85`. Der Himmel von vorher wird gemerkt (`map.getSky?.()`).
  - Verfolgen über `map.transformCameraUpdate`; es gibt beim Abspielen nur `triggerRepaint()`.
  - Wechsel auf „Frei“ beim Ereignis `dragstart`.
  - Fehlt die Quelle `dem` im Stil: kein Gelände und keine eigene Quelle, alles andere läuft (flache Karte).

- [ ] **Step 4: Run** `node --test apps/base/ui/tests/*.test.mjs && (cd apps/base/ui && pnpm typecheck)` → PASS.

- [ ] **Step 5: Commit** (`Add the map layer and the controller of the 3D flight replay`)

---

### Task 4: Bedienung in Base

**Files:**
- Create: `apps/base/ui/src/replay-bar.ts` (Leiste, Tasten, Zusammenbau aus Profil und Bodenhöhen)
- Create: `apps/base/ui/tests/replay-bar.test.mjs` (nur die rechenbaren Teile)
- Modify: `apps/base/ui/src/flight-pane.ts`, `apps/base/ui/src/profile-chart.ts`, `apps/base/ui/src/main.ts`
- Modify: `apps/base/ui/index.html`, `apps/base/ui/src/style.css`, `apps/base/ui/src/i18n/de.ts`

**Interfaces:**
- Consumes: `Replay`, `ReplayState` (Task 3); `prepare`, `SPEEDS` (Task 1); `api.flightGround` (Task 2); `FlightDetail`, `RecordingInfo`, `RegionsOverview` (`installed_bounds`, `dem_regions`) aus `api.ts`.
- Produces:
  - `replay-bar.ts`:
    - `endsOf(flight: FlightDetail): Ends`: `startMs`/`endMs` aus `flight.data`; mit der aktiven Aufzeichnung `r`: `startGrounded = r.note === "detected" || r.corrected`, `endGrounded = r.corrected || r.end_ms < r.last_ms - 5000`. Ohne aktive Aufzeichnung beide `false`.
    - `blocked(profile: FlightProfilePoint[], regions: { bounds: [number, number, number, number] | null; hasDem: boolean }): "no_altitude" | "no_terrain" | null`: `no_altitude`, wenn kein Punkt eine Höhe hat; `no_terrain`, wenn `hasDem` falsch ist oder kein Punkt in `bounds` liegt (`bounds` ist `[west, south, east, north]` wie `installed_bounds`). Das ist die billige Vorprüfung für den Knopf; ob wirklich Bodenhöhe da ist, zeigt erst `open`.
    - `valueLine(state: ReplayState): string`, z. B. `11:01:59 · 1.085 m · ca. 312 m über Grund · −1,6 m/s · 28 km/h` (Formatierer aus `format.ts` und `clock` aus `tours.ts`; „ca.“ nur mit `state.aligned`; ohne Bodenhöhe „– über Grund“).
    - `class ReplayBar { constructor(view: MapView); open(detail: TrackDetail): Promise<boolean>; close(): void; get isOpen(): boolean; onState(listener: (state: ReplayState | null) => void): void }`. `open` lädt die Bodenhöhen, baut `prepare(...)` und `new Replay(view.map, MercatorCoordinate, …)`; gibt `false` und macht den Knopf grau mit dem Grund, wenn `prepare` `null` liefert (`replay.no_altitude`) oder keine einzige Bodenhöhe bekannt ist (`replay.no_terrain`).
  - `profile-chart.ts`: `renderProfileChart(...)` gibt `{ mark(point: P | null): void }` zurück (eine zweite senkrechte Linie der Klasse `mark`, unabhängig von der Maus-Linie) und nimmt in `axis` das optionale `onPick?(point: P): void` (Klick auf das Profil, nächster Punkt wie bei `pointermove`). Bestehende Aufrufer bleiben gültig.
  - HTML: Knopf `#flight-replay` in der Kopfzeile von `#flight-pane` vor `#flight-photos-add`; Leiste `#replay-bar` in `#map-wrap` mit `#replay-play`, `#replay-speed` (`select`), `#replay-time` (`input type=range`, Schritt 1000 ms), `#replay-camera` (zwei Knöpfe `#replay-follow`, `#replay-free` mit `aria-pressed`), `#replay-values`, `#replay-close`.
  - Texte (`de.ts`): `replay.open` „3D-Replay“, `replay.no_altitude` „Kein 3D-Replay: Für diesen Flug ist keine Höhe aufgezeichnet.“, `replay.no_terrain` „Kein 3D-Replay: Unter diesem Flug liegt keine Karte mit Höhendaten.“, `replay.label` „3D-Replay“, `replay.play` „Abspielen“, `replay.pause` „Pause“, `replay.speed` „Tempo“, `replay.time` „Stelle im Flug“, `replay.follow` „Verfolgen“, `replay.free` „Frei“, `replay.close` „3D-Replay schließen“, `replay.agl` „{value} über Grund“, `replay.agl_about` „ca. {value} über Grund“, `replay.agl_none` „– über Grund“.

- [ ] **Step 1: Write the failing tests** `apps/base/ui/tests/replay-bar.test.mjs` (Import von `../src/replay-bar.ts`; die Datei darf dafür beim Laden kein DOM anfassen):
  - `endsOf`: `note: "detected"` → `startGrounded`; `"no_takeoff"` ohne `corrected` → nicht; `corrected` → beide; `end_ms` 5001 ms vor `last_ms` → `endGrounded`, 5000 ms → nicht; keine aktive Aufzeichnung → beide `false`.
  - `blocked`: alle `ele` `null` → `"no_altitude"`; `hasDem: false`, `bounds: null` oder kein Punkt in `bounds` → `"no_terrain"`; ein Punkt innen mit `hasDem: true` → `null`.
  - `valueLine`: mit `aligned` enthält sie „ca. “, ohne nicht; `agl: null` → „– über Grund“; Sinken trägt das echte Minuszeichen „−“.

- [ ] **Step 2: Run** `node --test apps/base/ui/tests/replay-bar.test.mjs` → FAIL.

- [ ] **Step 3: Implement** `replay-bar.ts`, die Erweiterung von `profile-chart.ts` und den Einbau:
  - `FlightPane` bekommt die `ReplayBar` und eine Funktion `regions: () => { bounds, hasDem }` aus dem `RegionsOverview`, den `main.ts` schon für die automatische Flugkarte hält (`bounds = installed_bounds`, `hasDem = dem_regions.length > 0`). Der Knopf ist nur bei einem Flug mit Profil zu sehen; bei `blocked(...) !== null` ist er `disabled` mit dem Grund als `title` und als `aria-describedby`-Text. Ein Klick öffnet, ein zweiter schließt (`aria-pressed`).
  - Solange das Replay offen ist: Die Marke im Profil folgt `state.moment` (nächster Profilpunkt zur Zeit), ein Klick ins Profil ruft `seek`. Die Maus-Linie und der Punkt auf der Karte (`showProfileCursor`) bleiben wie bisher.
  - Das Replay schließt in `FlightPane.update`, wenn sich die Flug-ID ändert oder der Flug kein Profil mehr hat, und in `setActive(false)`.
  - Tasten, nur solange die Leiste offen ist und kein Eingabefeld, `select` oder Dialog den Fokus hat: Leertaste `toggle()`, Pfeil links/rechts `step(∓10)`, mit Umschalt `step(∓60)`, `Escape` schließt (erst nachdem offene Menüs und die Fotoansicht ihr `Escape` hatten; Reihenfolge wie in `main.ts` üblich).
  - Die Leiste nutzt die Design-Tokens (`design/`), keine festen Farben; sie liegt über der Karte am unteren Rand oberhalb der Quellenzeile und verdeckt den Maßstab nicht dauerhaft (Maßstab während des Replays ausblenden, er stimmt in 3D ohnehin nicht).
  - `#replay-time` hat `max = durationMs`; der Wert folgt dem Zustand, außer während der Nutzer zieht.

- [ ] **Step 4: Run** `node --test apps/base/ui/tests/*.test.mjs && (cd apps/base/ui && pnpm build)` → PASS, Build ohne Fehler.

- [ ] **Step 5: Von Hand ansehen** mit Testdaten, nicht den echten: `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_WHISPER=/nonexistent OUTDOOR_SELFTEST_FLIGHTMAP=fixtures cargo run --release -p zerogrid-base` (füllt den Ordner), dann dasselbe ohne `OUTDOOR_SELFTEST_FLIGHTMAP`: Flug öffnen, „3D-Replay“, alle Knöpfe und Tasten einmal. Erwartet: Linie in Steigfarben, Zoom mit dem Rad funktioniert beim Abspielen im Modus Verfolgen.

- [ ] **Step 6: Commit** (`Add the 3D replay of a flight to Base`)

---

### Task 5: Selbsttest, Bildmodus, Dokumentation

**Files:**
- Create: `apps/base/ui/src/replay-selftest.ts`
- Modify: `apps/base/ui/src/flightmap-selftest.ts` (ruft den neuen Teil am Ende auf, Ergebnisse im selben Bericht)
- Modify: `apps/base/ui/src/diagnostics.ts` (`showForSnapshot`: `flight-3d`)
- Modify: `docs/BASE.md`, und die Beschreibung von `OUTDOOR_SELFTEST_FLIGHTMAP` und `OUTDOOR_SNAPSHOT_STYLE` dort, wo sie heute steht (`grep -rn OUTDOOR_SELFTEST_FLIGHTMAP docs README.md`)

**Interfaces:**
- Consumes: die IDs aus Task 4, `ReplayBar.onState`.
- Produces: Berichtsschlüssel `replay_*` (unten), Bildmodus `OUTDOOR_SNAPSHOT_STYLE=window:flight-3d`.

- [ ] **Step 1: Write the self-test** `replaySelfTest(tools)` in `replay-selftest.ts`, mit den Hilfen des Projekts (`until`, `clickElement`, `checksInto`, echte Maus-, Rad- und Tastaturereignisse auf der Karte wie in `flightmap-selftest.ts`). Es nutzt den Flug `sylvenstein.igc`, den der Flugkarten-Test schon importiert hat. Prüfungen (je ein Schlüssel, `true` bei Erfolg):
  - `replay_button`: Knopf sichtbar und aktiv beim Flug; nach dem Ausblenden der Region `mini` grau mit dem Text von `replay.no_terrain`; nach dem Einblenden wieder aktiv.
  - `replay_opens`: Klick → Leiste sichtbar, `map.getTerrain()` gesetzt, Ebene `replay-flight` da, Neigung über 60°.
  - `replay_plays`: Klick auf `#replay-play` → nach 1 s ist der Wert von `#replay-time` gestiegen und `#replay-values` hat sich geändert; Leertaste hält an.
  - `replay_follow_zoom`: beim Abspielen im Modus Verfolgen fünf Rad-Ereignisse auf der Karte → der Zoom ist danach größer als vorher (die Geste wird nicht abgebrochen), und die Bildmitte liegt weiter am Schirm (Abstand `map.getCenter()` zur Stelle aus dem Zustand unter 5 m).
  - `replay_follow_rotate`: Ziehen mit der rechten Maustaste ändert `map.getBearing()`, die Kamera-Art bleibt „Verfolgen“.
  - `replay_pan_frees`: Ziehen mit der linken Maustaste → `#replay-free` hat `aria-pressed="true"`; Klick auf `#replay-follow` holt den Schirm zurück in die Mitte, Richtung und Zoom wie davor.
  - `replay_slider`: Schieber per Tastatur (`End`) → Abspielen hält am Ende; `#replay-play` beginnt wieder vorn.
  - `replay_profile`: Klick in die Mitte von `#flight-chart svg` → der Wert von `#replay-time` liegt in der Mitte (±5 %), die Marke `.mark` ist sichtbar.
  - `replay_style_change` (Review Focus 3): `#map-style` auf einen anderen Stil → nach dem Laden ist `map.getTerrain()` gesetzt und die Ebene da.
  - `replay_leaves` (Review Focus 4): beim Abspielen einen anderen Bereich öffnen → Leiste weg, `map.getTerrain()` leer, Neigung und Höchstneigung wie vor dem Öffnen, keine Quelle `replay-dem`; zurück in „Touren“ und `Escape` nach erneutem Öffnen schließt ebenfalls.
  - `replay_idle`: im Stand (Replay offen, angehalten, 1 s gewartet) feuert die Karte kein `render`-Ereignis.

- [ ] **Step 2: Run the self-test**

Run: `(cd apps/base/ui && pnpm build) && cargo build --release -p zerogrid-base && T=$(mktemp -d) && OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_WHISPER=/nonexistent OUTDOOR_SELFTEST_FLIGHTMAP=fixtures target/release/zerogrid-base`
Expected: JSON mit `"ok":true` und allen `replay_*` gleich `true`; die bisherigen Schlüssel des Flugkarten-Tests bleiben `true`. Schlägt eine Prüfung fehl, die Ursache im Code aus Task 3 oder 4 beheben, nicht die Prüfung lockern.

- [ ] **Step 3: Bildmodus.** In `showForSnapshot`: `flight-3d` öffnet den ersten Flug, klickt `#flight-replay`, spielt 10 s und hält an. Im selben Datenordner wie Step 2 ausführen: `OUTDOOR_SNAPSHOT=/tmp/replay.png OUTDOOR_SNAPSHOT_STYLE=window:flight-3d target/release/zerogrid-base`, das Bild ansehen: Linie über dem Gelände in Steigfarben, Schirm, Lot, Leiste lesbar, nichts überlappt.

- [ ] **Step 4: Dokumentation.** `docs/BASE.md`: Abschnitt „3D-Replay“ (wo der Knopf ist, wann er grau ist, Leiste, die zwei Kamera-Arten mit Maus, Tasten, was „ca. … über Grund“ bedeutet: Höhen an Start und Landung an das Gelände angeglichen, kein Messwert; Linie blau = Sinken, rot = Steigen; blasse gerade Stücke = Lücke der Aufzeichnung). Die Beschreibungen der beiden Umgebungsvariablen um die neuen Prüfungen und `window:flight-3d` ergänzen. Das README bleibt kurz.

- [ ] **Step 5: Alles zusammen prüfen**

Run: `cargo fmt --check && cargo clippy --all-targets && cargo test && node --test apps/base/ui/tests/*.test.mjs`
Expected: alles PASS.

- [ ] **Step 6: Commit** (`Test the 3D flight replay in Base with real input, document it`)

---

## Danach

Etappe 1 endet hier: anhalten, dem Nutzer zeigen (er sieht es sich mit echten Flügen an), dann Pull Request von `feature/flug-replay-3d`, lokal `--no-ff` mergen; vor dem Push einmal fragen. Etappe 2 (Sky) bekommt einen eigenen Plan; ihr erster Schritt ist die Prüfung der MapLibre-Liste aus „Global Constraints“ gegen 5.24.
