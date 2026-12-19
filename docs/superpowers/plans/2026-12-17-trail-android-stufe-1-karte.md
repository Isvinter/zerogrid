# Trail für Android, Stufe 1: Karte – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eine installierbare Android-App, die Kartenpakete lädt und offline Karte, eigene Position und Suche zeigt.

**Architecture:** Eine Compose-App in `apps/trail-android/` mit einem Gradle-Modul. Der Rust-Kern kommt über UniFFI/JNA als `liboutdoor_core.so` hinein; MapLibre holt Kacheln und Schriften über einen OkHttp-Interceptor aus dem Kern, Valhalla hängt sich als Router ein. Je Bereich gibt es eine Steuerungsklasse mit `StateFlow`, übertragen aus dem gleichnamigen Swift-Controller.

**Tech Stack:** Kotlin, Jetpack Compose (Material 3), UniFFI 0.32.2 mit JNA, MapLibre Native Android 13.8.0, `io.github.rallista:valhalla-mobile:0.6.4`, CameraX mit ZXing, JUnit 4 und kotlinx-coroutines-test, Compose-UI-Tests im Emulator.

**Spec:** `docs/superpowers/specs/2026-12-17-trail-android-design.md`

## Global Constraints

- `minSdk` 33, `targetSdk` und `compileSdk` die neueste stabile API. ABIs nur `arm64-v8a` und `x86_64`. Native Bibliotheken mit 16-KB-Ausrichtung.
- App-Kennung `de.zeibig.zerogrid.trail`, Name „ZeroGrid Trail“; Debug-Bauten mit `applicationIdSuffix ".debug"`. Kotlin-Paket `de.zeibig.zerogrid.trail`, Bindung `de.zeibig.zerogrid.core`.
- `valhalla-mobile` genau 0.6.4 (Valhalla 3.9.1). Nie 0.6.5 oder neuer: die Routingdaten passen dann nicht.
- Keine Google-Dienste: keine Abhängigkeit aus `com.google.android.gms`, `com.google.firebase`, `com.google.mlkit`.
- Nur Hochformat. Texte deutsch, wörtlich wie in Swift; „iPhone“ wird „Handy“. Kommentare und Commits englisch wie im Repo.
- Die iPhone-App, Base, Sky, der Server und das Datenbankschema bleiben unverändert. Am Kern ist nur Ergänzendes erlaubt; `crate-type` in `crates/core-ffi/Cargo.toml` bleibt, wie es ist.
- Erzeugtes (`apps/trail-android/**/build`, `jniLibs`, Bindung) wird nicht eingecheckt, ebenso `local.properties`, `*.jks`, `keystore.properties`.
- Kein R8/Minify (`isMinifyEnabled = false`), denn JNA greift über Namen zu.
- Android SDK, AVDs und Gradle-Cache liegen unter `/mnt/data_ssd/Coding/zerogrid/android/` (`sdk`, `avd`, `gradle`), nicht auf der Systemplatte.
- Blockierende Kernaufrufe nie auf dem Hauptthread. Ereignisse des Kerns kommen immer verzögert auf dem Hauptthread an, nie aus dem Rückruf heraus.
- Jeder Commit endet mit `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`. Push nur nach Rückfrage.
- `R` steht unten für `apps/trail-android/app/src/main/kotlin/de/zeibig/zerogrid/trail`, `T` für den gleichen Pfad unter `src/test`, `A` für den unter `src/androidTest`, `SW` für `apps/trail/ZeroGridTrail`.

## Review Focus

1. Flugmodus: MapLibre für Android hält Anfragen ohne Netz zurück. Die Karte muss trotzdem zeichnen, auch beim Kaltstart. → Aufgabe 2
2. Verbindung bricht mitten im Laden ab oder das System beendet die App: Der nächste Versuch geht dort weiter, und die App zeigt keinen ewig laufenden Balken. → Aufgabe 9
3. Speicher voll während eines großen Downloads: verständliche Meldung, die alte Version der Region bleibt benutzbar. → Aufgabe 9
4. Standort nur „ungefähr“ erlaubt: Trail sagt, dass es den genauen Standort braucht, statt einen Punkt kilometerweit daneben zu zeigen. → Aufgabe 7
5. Die App wird bei offener Suche oder offenem Blatt in den Hintergrund geschickt und vom System neu erzeugt: kein Absturz, die Karte steht wieder da, wo sie war. → Aufgabe 6

## Dateien

```
apps/trail-android/
  settings.gradle.kts, build.gradle.kts, gradle.properties, gradle/libs.versions.toml, gradlew…
  scripts/env.sh            Pfade zu SDK, NDK, AVD, Gradle-Cache
  scripts/build-core.sh     Kern für Android und den Rechner, Kotlin-Bindung
  scripts/test.sh           Testserver, Emulator, connectedAndroidTest
  scripts/install-phone.sh  signierter Bau aufs angeschlossene Handy
  app/build.gradle.kts
  app/src/main/AndroidManifest.xml, res/xml/data_extraction_rules.xml
  R/TrailApp.kt, MainActivity.kt, AppStart.kt
  R/core/      CoreHost.kt, CoreErrors.kt, ValhallaMobileEngine.kt
  R/design/    Tokens.kt (erzeugt, eingecheckt), Theme.kt, Components.kt
  R/map/       TileInterceptor.kt, MapStyle.kt, MapController.kt, MapLook.kt, MapView.kt, MapScreen.kt, Icons.kt
  R/location/  LocationService.kt, SystemLocationSource.kt, Heading.kt, PositionDot.kt, LocationButton.kt
  R/sheet/     SheetModel.kt, TrailSheet.kt
  R/settings/  SettingsTab.kt, MapLookPage.kt, AboutPage.kt, ConnectionsPage.kt, ScannedCodes.kt, ScanPage.kt
  R/regions/   RegionTexts.kt, RegionRow.kt, RegionsController.kt, DownloadService.kt, MapsTab.kt
  R/search/    SearchController.kt, SearchFit.kt, SearchTexts.kt, SearchBar.kt, ResultCard.kt, SearchOverlay.kt
  R/Format.kt
crates/core-ffi/uniffi.kotlin.toml, src/transfer.rs (eine Funktion), tests/transfer.rs
scripts/make-tokens.py, scripts/test_make_tokens.py, .github/workflows/ci.yml, README.md, PLAN.md
```

Die Aufgaben 1–3 gehen ohne Handy. **Aufgabe 4 ist ein Halt:** Ohne bestandenen Versuch auf dem S23 wird ab Aufgabe 5 nichts gebaut.

---

### Task 1: Werkzeuge, Gerüst und Kern

**Files:**
- Create: alles unter `apps/trail-android/` bis `app/build.gradle.kts`, `scripts/env.sh`, `scripts/build-core.sh`, `AndroidManifest.xml`, `MainActivity.kt`, `R/core/CoreHost.kt`, `R/core/CoreErrors.kt`, `crates/core-ffi/uniffi.kotlin.toml`
- Modify: `.gitignore`
- Test: `T/core/CoreHostTest.kt`

**Interfaces:**
- Produces:
  - `class CoreHost(dataDir: File, main: CoroutineDispatcher)` mit `val core: CoreApp`, `val regionsDir: File`, `fun routingTiles(region: String): String`, `val regionProgress: SharedFlow<RegionProgress>`; `data class RegionProgress(val region: String, val done: ULong, val total: ULong)`
  - `fun describe(error: Throwable): String`: für `CoreException.Failed` deren `reason`, sonst `localizedMessage`
  - Gradle: `./gradlew testDebugUnitTest` läuft gegen den echten Kern für Linux

- [ ] **Step 1: Werkzeuge installieren.** Den Nutzer vorher die Lizenzen von Google bestätigen lassen (`! sdkmanager --licenses`). Command-line tools von `developer.android.com` nach `/mnt/data_ssd/Coding/zerogrid/android/sdk`, dann Platform-Tools, neueste stabile Platform und Build-Tools, NDK (LTS), Emulator, Systemabbild `google_apis;x86_64` der API 34 oder neuer. Ein AVD `trail` mit 1080 × 2340 anlegen. `env.sh` exportiert `ANDROID_HOME`, `ANDROID_NDK_HOME`, `ANDROID_AVD_HOME`, `GRADLE_USER_HOME`; jedes Skript liest es ein.
  Run: `source apps/trail-android/scripts/env.sh && adb version && emulator -accel-check` · Expected: Version, „KVM … is installed and usable“.

- [ ] **Step 2: `crates/core-ffi/uniffi.kotlin.toml`.** Ohne die Umbenennung kompiliert die Bindung nicht: Das Feld `message` der Fehler stößt mit `Throwable.message` zusammen. Geprüft am 2026-12-17:

```toml
# Passed to uniffi-bindgen with --config; only the Kotlin bindings read it.
[crates.outdoor_core.bindings.kotlin]
package_name = "de.zeibig.zerogrid.core"
cdylib_name = "outdoor_core"

# `message` is taken by Throwable.
[crates.outdoor_core.bindings.kotlin.rename]
"CoreError.Failed.message" = "reason"
"EngineFailure.Failed.message" = "reason"
```

- [ ] **Step 3: `build-core.sh`.** Für jedes Ziel `cargo rustc --release -p core-ffi --target <ziel> --crate-type cdylib` mit Linker und `CC_`/`AR_` des NDK (API 33) und `-C link-arg=-Wl,-z,max-page-size=16384`; Ziele `aarch64-linux-android` → `jniLibs/arm64-v8a`, `x86_64-linux-android` → `jniLibs/x86_64`, dazu der Rechner selbst (Debug-Bau) → `app/build/host/`. `--crate-type` auf der Kommandozeile statt in `Cargo.toml`, damit der iOS-Bau bleibt, wie er ist. Danach die Bindung: `cargo run -p core-ffi --features bindgen --bin uniffi-bindgen -- generate --library <host.so> --language kotlin --no-format --config crates/core-ffi/uniffi.kotlin.toml --out-dir app/build/generated/uniffi`. `--host-only` überspringt die Android-Ziele.
  Run: `apps/trail-android/scripts/build-core.sh && readelf -lW apps/trail-android/app/src/main/jniLibs/arm64-v8a/liboutdoor_core.so | grep LOAD` · Expected: jede Zeile endet mit `0x4000`.

- [ ] **Step 4: Gradle-Gerüst.** Neueste stabile AGP-, Gradle-, Kotlin- und Compose-Versionen, die zusammenpassen, in `libs.versions.toml`. Läuft Gradle nicht mit dem installierten JDK 25, ein JDK 21 als Toolchain nehmen. JNA als `net.java.dev.jna:jna:<v>@aar` in `implementation` und als gewöhnliches Jar in `testImplementation`. Unit-Tests bekommen `jna.library.path=app/build/host`. `MainActivity` zeigt vorerst nur „ZeroGrid Trail“.

- [ ] **Step 5: Test schreiben.**

```kotlin
class CoreHostTest {
    @get:Rule val folder = TemporaryFolder()
    private fun host() = CoreHost(folder.newFolder("outdoor"), UnconfinedTestDispatcher())

    @Test fun opensAnEmptyCore() {
        assertEquals(emptyList<RegionSummary>(), host().core.overview().regions)
    }
    @Test fun installsTheFixtureRegion() {
        val pkg = folder.newFolder("pkg")
        File("../../../fixtures/regions/mini").copyRecursively(pkg, overwrite = true)
        val host = host()
        assertEquals("mini", host.core.installLocalRegion(pkg.path).id)
        assertTrue(host.routingTiles("mini").endsWith("/regions/mini/routing.tar"))
    }
    @Test fun describesACoreErrorByItsReason() {
        val error = assertThrows(CoreException.Failed::class.java) { host().core.tile("nonsense") }
        assertEquals("tile_path", error.code)
        assertEquals("not a tile path: nonsense", describe(error))
    }
}
```

- [ ] **Step 6: Fehlschlag sehen.** Run: `cd apps/trail-android && ./gradlew testDebugUnitTest` · Expected: Kompilierfehler, `CoreHost` fehlt.
- [ ] **Step 7: `CoreHost` und `describe` schreiben.** Vorlage `SW/Core/CoreHost.swift`, ohne Import-Ordner. Der Listener setzt alle Rückrufe von `CoreListener` um; Stufe 1 nutzt `onError` (Logcat, Tag `core`) und `onRegionProgress`, die übrigen sind leer mit Kommentar, welche Stufe sie braucht.
- [ ] **Step 8: Grün sehen.** Run: `./gradlew testDebugUnitTest assembleDebug` · Expected: `BUILD SUCCESSFUL`, 3 Tests.
- [ ] **Step 9: Im Emulator starten.** Run: `./gradlew installDebug && adb shell am start -n de.zeibig.zerogrid.trail.debug/de.zeibig.zerogrid.trail.MainActivity` · Expected: Text sichtbar, kein `UnsatisfiedLinkError` in Logcat.
- [ ] **Step 10: Commit** `Add the Android app with the Rust core`

### Task 2: Kacheln aus dem Kern, Karte offline

**Files:**
- Create: `R/map/TileInterceptor.kt`, `R/map/MapStyle.kt`, `R/map/MapView.kt`, `R/map/Icons.kt`
- Modify: `app/build.gradle.kts` (Assets), `MainActivity.kt`
- Test: `T/map/TileInterceptorTest.kt`, `A/MapOfflineTest.kt`

**Interfaces:**
- Consumes: `CoreHost`
- Produces:
  - `class TileInterceptor(tile: (String) -> TileData?, font: (String) -> ByteArray?) : okhttp3.Interceptor`, `companion { const val BASE = "http://tiles.invalid/" }`
  - `fun installMapNetwork(context: Context, core: CoreApp)`, vor der ersten Karte aufzurufen
  - `enum class MapBase(val file: String) { SUMMER("topo-summer"), WINTER("topo-winter") }`, `class MapStyle(assets: AssetManager, core: CoreApp) { fun json(base: MapBase, dark: Boolean): String }`
  - `Icons.bitmap(name: String, density: Float): Bitmap?` für `peak, saddle, hut, shelter, viewpoint, spring`
  - `@Composable fun TrailMapView(onMap: (MapLibreMap, MapView) -> Unit)`, reicht den Lebenszyklus an MapLibre weiter

- [ ] **Step 1: Tests schreiben**, übertragen aus `TileURLProtocolTests.swift`. Der Interceptor wird über einen `OkHttpClient` ohne Netz gefragt, mit der Region `mini`:

| Test | Anfrage | Erwartet |
|---|---|---|
| `tileInsideRegionIs200` | Kachel wie im Swift-Test | 200, Inhalt nicht leer, MIME des Kerns |
| `tileOutsideRegionIs204` | wie im Swift-Test | 204, leer |
| `unknownLayerIs400` | `/nonsense/1/2/3` | 400 |
| `fontFromAssets` | `/fonts/Noto%20Sans%20Regular/0-255.pbf` | 200, nicht leer |
| `missingFontRangeIsEmpty200` | `/fonts/Noto%20Sans%20Regular/1024-1279.pbf` | 200, leer |
| `fontPathCannotLeaveTheFonts` | `/fonts/%2E%2E/styles/topo-summer.json` | 200, leer |
| `otherHostsAreRefused` | `http://example.org/x` | 403, ohne Netzzugriff |

- [ ] **Step 2: Fehlschlag sehen.** Run: `./gradlew testDebugUnitTest --tests '*TileInterceptorTest'` · Expected: Kompilierfehler.
- [ ] **Step 3: Interceptor schreiben.** Antworten mit `Cache-Control: no-store`. `installMapNetwork` setzt den Client über `HttpRequestUtil.setOkHttpClient`, schaltet mit `MapLibre.setConnected(true)` das Zurückhalten ohne Netz ab und setzt den Umgebungscache über `OfflineManager.setMaximumAmbientCacheSize(0)`. Stile und Schriften kommen per `sourceSets`/Copy-Task aus `styles/` und `assets/map/fonts` in die Assets, keine Kopie im Repo.
- [ ] **Step 4: Icons und Stil.** `Icons` nach `SW/Map/Icons.swift` (Formen, Farben, 16 dp, weißer Rand). Fehlende Bilder liefert die Karte über `addOnStyleImageMissingListener`.
- [ ] **Step 5: Grün sehen.** Run: wie Step 2 · Expected: 7 Tests grün.
- [ ] **Step 6: Gerätetest `MapOfflineTest` schreiben:** `mapRendersInAirplaneMode`: `cmd connectivity airplane-mode enable`, App mit der Region `mini` **kalt** starten, warten bis `OnDidFinishRenderingMapListener` `fully = true` meldet (höchstens 20 s), `queryRenderedFeatures` über den ganzen Bildschirm ist nicht leer; danach Flugmodus aus. Region und Startpunkt kommen über Intent-Extras, die nur Debug-Bauten lesen: `importFixture`, `startCenter`, `startZoom`, `resetData` (Bedeutung wie in `SW/AppStart.swift`).
- [ ] **Step 7: Laufen lassen.** Run: `./gradlew connectedDebugAndroidTest` · Expected: grün. Zeichnet der Emulator mit dem Standardpaket von MapLibre nicht, `org.maplibre.gl:android-sdk-opengl` derselben Version nehmen und den Grund im Versionskatalog vermerken.
- [ ] **Step 8: Commit** `Draw the Android map offline from the core's tiles`

### Task 3: Valhalla als Router

**Files:**
- Create: `R/core/ValhallaMobileEngine.kt`
- Test: `A/ValhallaEngineTest.kt`, `T/core/EngineFailureTest.kt`

**Interfaces:**
- Produces: `class ValhallaMobileEngine(context: Context) : ValhallaEngine` mit `version()`, `route(tilesPath, requestJson)`, `forget(tilesPath)`, `val opened: Int`; `const val VALHALLA_VERSION = "3.9.1"`

- [ ] **Step 1: Gerätetests schreiben**, übertragen aus `ValhallaEngineTests.swift`. Das Paket `data/regions/isarwinkel-achensee` schiebt `scripts/test.sh` nach `/data/local/tmp/isarwinkel-achensee`; fehlt es, überspringt der Test mit `assumeTrue`.

```kotlin
@Test fun routesReferenceHike() {
    val plan = core.planRoute(referenceHike())        // 47.6803,11.5741 → 47.6625,11.5233 → 47.645,11.556
    assertEquals(0u, plan.total.failedLegs)           // profile "hike", use_hills 0.8, max_hiking_difficulty 3
    assertEquals(12353.0, plan.total.distanceM, 124.0)
}
@Test fun concurrentRoutesShareOneInstance() { /* 4 Threads, je eine Route */ assertEquals(1, engine.opened) }
@Test fun missingTilesFailTheLeg()            /* EngineFailure, reason enthält "routing tiles are missing" */
@Test fun versionMatchesThePackage()          { assertEquals("3.9.1", engine.version()) }
@Test fun noRouteKeepsValhallasWords() {
    // Second point far outside the region's routing data.
    val plan = core.planRoute(hike(47.6803 to 11.5741, 48.9 to 13.4))
    assertEquals(1u, plan.total.failedLegs)
    assertEquals("route_not_found", plan.legs[0].errorCode)   // not the general "routing"
}
```

- [ ] **Step 2: Fehlschlag sehen.** Run: `./gradlew connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=de.zeibig.zerogrid.trail.ValhallaEngineTest` · Expected: Kompilierfehler.
- [ ] **Step 3: Engine schreiben.** Vorlage `SW/Core/ValhallaEngine.swift`: eine Instanz je `routing.tar`, beim ersten Aufruf geöffnet, je Instanz eine Sperre und eine eigene Konfigurationsdatei; `trafficExtract` weglassen. Valhallas eigener Fehlertext muss in `EngineFailure.Failed.reason` landen, weil der Kern „keine Route“ daran erkennt. Dafür `com.valhalla.valhalla.ValhallaActor(configPath, null)` nehmen, nicht die Klasse `Valhalla`: `route(json: String): String` reicht das JSON unverändert durch. Der Actor hält nativen Speicher; `forget` schließt ihn unter der Sperre der Instanz, also nach einer laufenden Anfrage. Meldet der Actor Fehler als JSON statt als Ausnahme, den Text daraus nehmen.
- [ ] **Step 4: Grün sehen.** Run: wie Step 2 · Expected: 5 Tests grün, die Route bei rund 12,35 km.
- [ ] **Step 5: Commit** `Route on Android with valhalla-mobile`

### Task 4: Signieren und Versuch auf dem S23 — HALT

**Files:**
- Create: `scripts/install-phone.sh`, Prüfseite `R/TrialScreen.kt` (wird in Aufgabe 6 gelöscht)
- Modify: `app/build.gradle.kts` (Signatur), `README.md` (Abschnitt „Android“: Werkzeuge, Bauen, Schlüssel, Installieren)

**Interfaces:**
- Produces: Release-Bau, signiert mit dem Schlüssel aus `~/.config/zerogrid/android/` (`trail.jks`, `keystore.properties`); ohne diese Dateien baut Release unsigniert und `install-phone.sh` bricht mit dem Pfad in der Meldung ab.

- [ ] **Step 1: Schlüssel.** Der Nutzer erzeugt ihn selbst, damit kein Passwort durch den Chat läuft; den vollständigen `keytool`-Befehl (RSA 4096, 10000 Tage, Alias `trail`) im Chat nennen. Danach sichert er den Ordner an einem zweiten Ort. Erst weiter, wenn er das bestätigt.
- [ ] **Step 2: `versionCode`** aus der Zahl der Commits (`git rev-list --count HEAD`), `versionName` `0.1`, damit jedes Update über das vorige geht.
- [ ] **Step 3: Prüfseite.** Zeigt die Karte mit Isarwinkel, darunter: Android-Version und Modell, „Kern: ok“, „Karte: gezeichnet nach x,x s“, „Route: 12,35 km in xx ms“, „Seitengröße: 4/16 KB“.
- [ ] **Step 4: Im Emulator prüfen.** Run: `./gradlew assembleRelease && apksigner verify --print-certs app/build/outputs/apk/release/app-release.apk` · Expected: ein Zertifikat, alle Zeilen der Prüfseite gefüllt.
- [ ] **Step 5: Commit** `Sign the Android app and add a trial page`
- [ ] **Step 6: Auf dem S23, mit dem Nutzer.** Anleitung im Chat, Schritt für Schritt: Entwickleroptionen, USB-Debugging, „Automatische Sperre“ aus, Kabel, `install-phone.sh`. Prüfen:
  - [ ] Installation gelingt, Android-Version notiert
  - [ ] Karte zeichnet, auch im Flugmodus nach Kaltstart
  - [ ] Route rund 12,35 km
  - [ ] Verschieben und Zoomen flüssig (Urteil des Nutzers)
  - [ ] WireGuard auf dem Handy einrichten (`zerogrid-vpn-peer add`), „Durchgehend aktives VPN“ an, „Verbindungen ohne VPN blockieren“ aus; im Browser `http://<server>:8770/api/v1/status` im **Mobilfunk** und im **Heim-WLAN**
  - [ ] Internet geht mit aktivem VPN in beiden Netzen
  - [ ] Automatische Sperre wieder an
- [ ] **Step 7: Entscheiden.** Scheitert Kern, Karte oder Route: anhalten und mit dem Nutzer reden. Scheitert nur das VPN im Heim-WLAN: notieren, weiterbauen. Ergebnis in diesen Plan unter „Stand nach Aufgabe 4“.

### Task 5: Gestaltung und CI

**Files:**
- Create: `R/design/Tokens.kt` (erzeugt), `R/design/Theme.kt`, `R/design/Components.kt`
- Modify: `scripts/make-tokens.py`, `scripts/test_make_tokens.py`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces: `object ZG { val light: ZGColors; val dark: ZGColors; object Radius; object Space; object FontSize }`; `@Composable fun ZGTheme(dark: Boolean, content)`, darin `LocalZG.current: ZGColors`; Bausteine `ZGButton(kind: PRIMARY|PLAIN|DANGER, compact)`, `SegmentedBar`, `ExpandableRow`, `MarkLabel`, `SettingsRow`, `Modifier.panelBackground(shape)`

- [ ] **Step 1: Test in `test_make_tokens.py`:** `test_kotlin_has_every_role_in_both_themes`: für jede Rolle aus `ROLES` steht in `render_kotlin(TOKENS)` `Color(0xFF……)` mit dem Wert aus `light` und `oled`; Radius, Space und FontSize vollständig; die Ausgabe steht in `outputs()`.
- [ ] **Step 2:** Run: `python3 -m unittest scripts/test_make_tokens.py` · Expected: FAIL, `render_kotlin` fehlt.
- [ ] **Step 3: `render_kotlin(tokens: dict) -> str`** schreiben, Docstring des Skripts ergänzen, `python3 scripts/make-tokens.py`. Run: Step 2 und `python3 scripts/make-tokens.py --check` · Expected: OK, Exit 0.
- [ ] **Step 4: Theme und Bausteine** nach `SW/Design/Components.swift`; jede Tippfläche mindestens 48 dp. „Dunkel“ ist die Wahl des Nutzers in Trail, nicht die des Systems, wie auf dem iPhone.
- [ ] **Step 5: CI-Job `android-app`** auf `ubuntu-latest`: JDK, Rust mit `x86_64-linux-android` und `aarch64-linux-android`, `build-core.sh`, `./gradlew testDebugUnitTest assembleDebug lintDebug`. NDK des Runners über `ANDROID_NDK_LATEST_HOME`; `env.sh` überschreibt gesetzte Variablen nicht. Die vorhandenen Jobs bleiben.
- [ ] **Step 6: Commit** `Give the Android app the shared design tokens and a CI job`

### Task 6: Kartensteuerung, Blatt und Optionen

**Files:**
- Create: `R/TrailApp.kt`, `R/AppStart.kt`, `R/map/MapController.kt`, `R/map/MapLook.kt`, `R/map/MapScreen.kt`, `R/sheet/SheetModel.kt`, `R/sheet/TrailSheet.kt`, `R/settings/SettingsTab.kt`, `MapLookPage.kt`, `AboutPage.kt`, `R/Format.kt`, `res/xml/data_extraction_rules.xml`
- Modify: `AndroidManifest.xml`, `MainActivity.kt`; Delete: `TrialScreen.kt`
- Test: `T/sheet/SheetModelTest.kt`, `T/map/MapLookTest.kt`, `T/FormatTest.kt`, `A/MapScreenTest.kt`

**Interfaces:**
- Produces:
  - `class MapController` mit `base: StateFlow<MapBase>`, `dark: StateFlow<Boolean>`, `slopeOpacity`, `reliefStrength: MutableStateFlow<Double>`, `message: MutableStateFlow<String?>`, `fun show(base)`, `fun setDark(Boolean)`, `fun reloadRegions(bounds: List<Double>?)`, `fun attach(map: MapLibreMap)`, `fun moveTo(LatLng, zoom: Double, animated: Boolean)`, `var onUserMove: (() -> Unit)?`
  - `class SheetModel` mit `step: StateFlow<SheetStep>` (`COLLAPSED, HALF, FULL`), `tab: StateFlow<SheetTab>` (Stufe 1 nur `MAPS` „Karten“, `SETTINGS` „Optionen“), `settingsPath: StateFlow<List<SettingsPage>>` (`CONNECTIONS, MAP_LOOK, ABOUT`), `open(tab)`, `openSettings(page?)`, `collapse()`, `back(): Boolean`
  - `Format.number/distance/hours/bytes/regionVersion` mit den Ergebnissen von `SW/Plan/Format.swift`

- [ ] **Step 1: Tests schreiben.**
  - `SheetModelTest`: `halfHeight(844) == 380`; eingeklappt 132 dp; `openSettings(CONNECTIONS)` → `FULL`, `SETTINGS`, Pfad `[CONNECTIONS]`; `back()` nacheinander: Unterseite → Übersicht, `FULL`/`HALF` → `COLLAPSED`, `COLLAPSED` → `false` (System schließt die App).
  - `MapLookTest`: Relief 0 → Ebene `hillshade` unsichtbar; sonst `0.15 + 0.65 * r`; nur bei „Dunkel“; Hangneigung 0,6 voreingestellt und nach Stilwechsel wieder gesetzt; „Dunkel“ und Relief überleben einen Neustart, Hangneigung nicht.
  - `FormatTest`: Fälle aus `FormatTests.swift`, dazu `bytes(1_200_000_000u) == "1,2 GB"` (dezimal) und `regionVersion("202611130000") == "13.11.2026"`.
- [ ] **Step 2:** Run: `./gradlew testDebugUnitTest` · Expected: Kompilierfehler.
- [ ] **Step 3: Logik schreiben**, Vorlagen `SW/Map/MapView.swift`, `SW/Sheet/SheetModel.swift`. Zoom höchstens 19, Start 11 über der Mitte der Regionen, sonst 47.68, 11.57; `reloadRegions` springt nur, wenn vorher keine Region da war und die Karte sie nicht schon zeigt.
- [ ] **Step 4: Oberfläche.** Karte bis unter die Systemleisten; darüber das Blatt mit drei Stufen, das die Karte bedienbar lässt. Eingeklappt: Griff und die Knöpfe „Karten“ und „Optionen“, beide öffnen ganz. Halb: Umschalter Sommer/Winter und Hell/Dunkel mit den passenden Reglern „Hangneigung“ (Winter) und „Relief“ (Dunkel). Ganz: die Reiter. Optionen: „Verbindungen“, „Darstellung“ („Sommer · Hell“), „Über ZeroGrid“ mit Version und „Kartendaten“ (ohne Region „© OpenStreetMap-Mitwirkende (ODbL)“). Die Zurück-Geste ruft `back()`.
- [ ] **Step 5: Manifest.** Hochformat, `allowBackup="false"`, `dataExtractionRules`, die in `cloud-backup` **und** `device-transfer` alle Bereiche (`root, file, database, sharedpref, external`) ausschließen. Der Kern hält Daten in `filesDir/outdoor`.
- [ ] **Step 6: Gerätetests `MapScreenTest`:** `summerToWinterShowsSlope`; `darkKeepsTheCamera`; `contoursShowWithFixture` (`mini-contours`, mehr als 0 Linien); `stateSurvivesRecreation`: Karte verschieben, Blatt ganz auf „Optionen“, `activityScenario.recreate()` → Kameramitte auf 0,0001° gleich, Blatt unverändert; `processDeathKeepsCamera` über `am kill` nach Home-Taste.
- [ ] **Step 7: Grün sehen.** Run: `./gradlew testDebugUnitTest connectedDebugAndroidTest` · Expected: `BUILD SUCCESSFUL`.
- [ ] **Step 8: Commit** `Add map look, sheet and options to the Android app`

### Task 7: Eigene Position und Blickrichtung

**Files:**
- Create: alles unter `R/location/`
- Modify: `MapController.kt`, `MapScreen.kt`, `AndroidManifest.xml`
- Test: `T/location/LocationServiceTest.kt`, `T/location/HeadingConeTest.kt`, `T/location/FixTest.kt`, `A/LocationTest.kt`

**Interfaces:**
- Produces:
  - `enum class LocationDemand { MAP, RECORDING, GUIDANCE, PLACE, LIVE }`; Stufe 1 nutzt `MAP`
  - `interface LocationSource { var sink: LocationSink?; val permission: LocationPermission; fun start(profile: LocationProfile); fun stop() }`, `enum class LocationPermission { NOT_ASKED, PRECISE, APPROXIMATE, DENIED }`
  - `class LocationService(core, source, scope, now: () -> Long)` mit `last: StateFlow<Location?>`, `running`, `require(demand)`, `release(demand)`, `permissionChanged()`, `knowsPosition: Boolean` (höchstens 120 s alt)
  - `fun fixOf(location: Location, mslAltitude: Double?): FixInput`
  - `HeadingCone.degrees(trueHeading, accuracyDeg)`, `HeadingCone.rotation(heading, mapDirection)`, `HeadingCone.wanted(mapVisible, locating)`

- [ ] **Step 1: Tests schreiben.** `HeadingConeTest` nach `HeadingConeTests.swift` (Grenze 30°). Aus `LocationServiceTests.swift` die Fälle zu Anfordern, Freigeben, Erlaubnis und `knowsPosition`. Dazu:
  - `approximatePermissionIsNotEnough`: Erlaubnis `APPROXIMATE` → `running == false`, Hinweis „Trail braucht den genauen Standort – in den Einstellungen unter Standort „Genauer Standort“ einschalten.“
  - `FixTest.altitudeIsAboveSeaLevel`: `fixOf(location mit altitude 748.0, mslAltitude = 700.0).ele == 700.0`; `mslAltitude == null` → `ele == null`. Androids `altitude` zählt ab dem Ellipsoid und liegt in den Alpen rund 45–50 m zu hoch; das iPhone liefert Meereshöhe.
  - Ohne Wert für Tempo, Richtung, Genauigkeit sind die Felder `null`.
- [ ] **Step 2:** Run: `./gradlew testDebugUnitTest --tests '*location*'` · Expected: Kompilierfehler.
- [ ] **Step 3: Schreiben.** `SystemLocationSource` über `LocationManager`: `FUSED_PROVIDER`, wenn vorhanden, sonst `GPS_PROVIDER`, `QUALITY_HIGH_ACCURACY`, 1 s. Meereshöhe aus `mslAltitudeMeters`, sonst ab API 34 über `AltitudeConverter` (nicht auf dem Hauptthread), sonst `null`. Fixes gehen der Reihe nach auf einem eigenen Thread an `core.handleFix`. Kompass: `TYPE_ROTATION_VECTOR` mit `GeomagneticField` für geografisch Nord, nur bei sichtbarer Karte und laufendem Punkt. Punkt und Kegel mit den Maßen aus `SW/Map/HeadingDot.swift`, als eigene MapLibre-Quelle. Geht die App in den Hintergrund, stoppt das GPS in Stufe 1.
- [ ] **Step 4: Knopf** nach `SW/Map/LocationButton.swift`: „± 12 m“, ab 1000 m „± 1,2 km“; Zoom mindestens 14; nach 10 s ohne Position „Position noch nicht verfügbar.“; ohne Erlaubnis „Position nicht verfügbar – Standortzugriff in den Einstellungen erlauben.“ mit Knopf in die App-Einstellungen.
- [ ] **Step 5: Gerätetest `LocationTest`** mit `adb emu geo fix 11.555 47.578`: Knopf → Punkt da, Kamera höchstens 50 m daneben; nochmal → Punkt weg, GPS aus (`dumpsys location` ohne Anfrage von Trail).
- [ ] **Step 6:** Run: `./gradlew testDebugUnitTest connectedDebugAndroidTest` · Expected: grün.
- [ ] **Step 7: Commit** `Show the own position and heading on Android`

### Task 8: Adressen und QR-Code

**Files:**
- Create: `R/settings/ConnectionsPage.kt`, `ScannedCodes.kt`, `ScanPage.kt`
- Modify: `crates/core-ffi/src/transfer.rs`, `AndroidManifest.xml` (Kamera, `required="false"`)
- Test: `crates/core-ffi/tests/transfer.rs`, `T/settings/ScannedCodesTest.kt`

**Interfaces:**
- Produces:
  - Rust: `#[uniffi::export] pub fn pair_code_address(text: String) -> Option<String>`: Adresse aus dem Kopplungscode von Base, ohne Netz, ohne zu koppeln; Kotlin `pairCodeAddress(text)`
  - `sealed interface FoundAddress { data class Base(val address: String); data class Server(val address: String) }`, `fun foundAddress(text: String, pairAddress: (String) -> String?, account: (String) -> ScannedCode): FoundAddress?`

Base zeigt nur noch den Kopplungscode als QR-Code. Trail auf Android koppelt nicht, braucht daraus aber die Adresse für die Karten. Der Code bleibt dabei unbenutzt, und sein Schlüssel wird weder gespeichert noch angezeigt.

- [ ] **Step 1: Rust-Test** `pair_code_address_reads_only_the_address`: gültiger Code aus den Testhelfern der Datei → `Some("http://192.0.2.1:8080/")`; `"zerogrid://pair"`, `v=2` und `"http://192.0.2.1/"` → `None`; danach `paired_base()` → `None`.
- [ ] **Step 2:** Run: `cargo test -p core-ffi --test transfer pair_code_address` · Expected: Kompilierfehler. Funktion über `PairCode::parse` schreiben. Run: derselbe Befehl und `cargo clippy -p core-ffi --all-targets -- -D warnings` · Expected: grün.
- [ ] **Step 3: Kotlin-Tests `ScannedCodesTest`:** Kopplungscode → `Base(adresse)`; `http://192.0.2.20:8765/` → `Base`; Konto-Code `Login`/`Invite` mit Server → `Server(server)`, der Code selbst wird verworfen; `Invite` ohne Server, WLAN-Code, leerer Text → `null`. Dazu die Fälle aus `ShareAddressTests.swift`.
- [ ] **Step 4: Seite „Verbindungen“** nach `SW/Settings/ConnectionsView.swift`, ohne Kopplung: Karte „Server“ („Bietet Karten zum Laden an, auch unterwegs.“) und „Base zu Hause“ („Im selben WLAN: lädt Karten direkt vom Rechner, ohne Server.“), je mit Zustand („● verbunden“, „○ nicht verbunden“, „○ gerade nicht erreichbar“), Adresse und „Adresse eingeben“/„Adresse ändern“. „QR-Code in Base scannen“ oben gilt für beide.
- [ ] **Step 5: Scanner** mit CameraX und ZXing, Texte aus `SW/Regions/ScanSheet.swift`; fremder Code: „Das ist kein Code von ZeroGrid. …“, der Scanner bleibt offen. Ohne Kamera-Erlaubnis Hinweis und Weg über „Adresse eingeben“.
- [ ] **Step 6:** Run: `apps/trail-android/scripts/build-core.sh && ./gradlew testDebugUnitTest` · Expected: grün. Scannen von Hand kommt auf die Prüfliste.
- [ ] **Step 7: Commit** `Take map addresses from typed text and QR codes on Android`

### Task 9: Kartenpakete laden und verwalten

**Files:**
- Create: alles unter `R/regions/`, `scripts/test.sh`
- Modify: `AndroidManifest.xml`, `TrailSheet.kt`, `AppStart.kt`
- Test: `T/regions/RegionRowTest.kt`, `T/regions/RegionsControllerTest.kt`, `A/RegionsTest.kt`

**Interfaces:**
- Consumes: `CoreHost.regionProgress`, `MapController.reloadRegions`, `ValhallaMobileEngine.forget`
- Produces: `class RegionsController` mit `installed`, `offered`, `list`, `downloads: StateFlow<Map<String, Download>>`, `error: MutableStateFlow<String?>`, `refresh()`, `install(id)`, `cancel(id)`, `delete(id)`, `setEnabled(id, on)`, `setSource(text)`, `setServerSource(text)`; `RegionTexts.error(Throwable): String`

- [ ] **Step 1: Tests schreiben.** `RegionRowTest` nach `RegionRowTests.swift`. `RegionsControllerTest` gegen den echten Kern und `share-serve` auf dem Rechner (`--seed-region fixtures/regions/mini`, freier Port; der Test startet und beendet ihn):
  - `installsFromTheShare`; `hiddenRegionStaysInstalled`; `deleteForgetsTheEngine`
  - `cancelledDownloadGoesOn`: zweiter Server mit `--throttle 200`; abbrechen nach dem ersten Fortschritt, neu laden → erster gemeldeter `done` größer 0; kein Fehlertext nach dem Abbruch
  - `lostConnectionSaysSoAndGoesOn`: Server mitten im Laden beenden → Text beginnt mit „Laden fehlgeschlagen – Verbindung unterbrochen“, `downloads` leer; Server neu, `install` → fertig
  - `slowCatalogDoesNotReplaceNewer`
  - `fullDiskKeepsTheOldVersion`: Fehler `region_io` aus einem Ersatz für den Kernaufruf → Text „Kartendaten können nicht gelesen oder geschrieben werden (…)“, `installed` unverändert
- [ ] **Step 2:** Run: `cargo build -p core-share --bin share-serve && ./gradlew testDebugUnitTest --tests '*regions*'` · Expected: Kompilierfehler.
- [ ] **Step 3: Controller und Texte schreiben**, Vorlagen `SW/Regions/RegionsController.swift` und `RegionTexts` (alle Codes daraus).
- [ ] **Step 4: `DownloadService`:** Vordergrunddienst mit der Art `dataSync`, läuft genau, solange `downloads` nicht leer ist; gestartet vom Tippen auf „Laden“. Mitteilung „Karte wird geladen“, Name, Balken, „412 MB von 1,2 GB“, Knopf „Abbrechen“; je Sekunde höchstens eine Änderung. Meldet Android das Zeitlimit (`onTimeout`), bricht er wie von Hand ab und sagt: „Das Laden wurde von Android angehalten. Tippe auf „Laden“, es geht dort weiter.“ Ohne Erlaubnis für Mitteilungen wird trotzdem geladen; gefragt wird beim ersten „Laden“. Beendet das System den Prozess, zeigt der nächste Start die Region ohne Balken und mit „Laden“.
- [ ] **Step 5: Reiter „Karten“** nach `SW/Regions/MapsTab.swift`: „Auf dem Handy“, „Karte laden“, Ziehen zum Neuladen, Rückfrage vor dem Löschen, Hinweise und Knöpfe wörtlich von dort. Ohne Region zeigt die Karte selbst einen Knopf „Karten laden“, der den Reiter öffnet.
- [ ] **Step 6: `scripts/test.sh`:** startet den Emulator `trail`, falls keiner läuft, `share-serve` schnell (8766) und gedrosselt (8767, `--throttle 200`, dazu `mini-contours`), schiebt das Isarwinkel-Paket hinüber, ruft `connectedDebugAndroidTest` und beendet nur, was es selbst gestartet hat. Der Emulator erreicht den Rechner unter `10.0.2.2`.
- [ ] **Step 7: Gerätetests `RegionsTest`:** `loadShowsTheMap`; `downloadGoesOnInTheBackground`: gedrosselt laden, Home-Taste, 10 s warten, zurück → installiert oder weiter fortgeschritten, Mitteilung war da (`dumpsys notification`); `killedDownloadCanGoOn`: `am force-stop` mitten im Laden, Start → kein Balken, „Laden“ → fertig.
- [ ] **Step 8:** Run: `./gradlew testDebugUnitTest && scripts/test.sh` · Expected: grün.
- [ ] **Step 9: Commit** `Load and manage map packages on Android`

### Task 10: Suche

**Files:**
- Create: alles unter `R/search/`
- Modify: `MapScreen.kt`, `MapController.kt`, `R/sheet/SheetModel.kt`
- Test: `T/search/SearchControllerTest.kt`, `T/search/SearchFitTest.kt`, `T/search/SearchTextsTest.kt`, `A/SearchTest.kt`

**Interfaces:**
- Consumes: `MapController`, `LocationService.knowsPosition`
- Produces: `class SearchController(backend: SearchBackend, map: SearchMap, scope, typingDelayMs = 200)` mit `text`, `results`, `selected`, `category`, `open` als `StateFlow`, `setText`, `chooseCategory`, `select`, `back`, `mapMoved`, `close`, `notes`; `interface SearchMap` und `SearchFit.camera(...)` wie in Swift

- [ ] **Step 1: Tests übertragen** aus `SearchControllerTests.swift`, gleiche Namen und Erwartungen, **ohne** die fünf Fälle zu „Weg“ (`testRoutesOn…`, `testToggle…`, `testSlowRouted…`) und `testRouteDoneRemovesTheDots`; sie kommen mit Stufe 2. `testTypingAndTogglingKeepTheSearchArea` ohne den dritten Schritt (Umschalten), `testChoosingTheShownMeasure…` und `testAscentNote` ebenfalls erst mit Stufe 2. Der Umschalter „Luft | Weg“ fehlt in Stufe 1, `from` ist immer `null`.
- [ ] **Step 2:** Run: `./gradlew testDebugUnitTest --tests '*search*'` · Expected: Kompilierfehler.
- [ ] **Step 3: Logik schreiben** nach `SW/Search/SearchController.swift`: ab 2 Zeichen, höchstens 30 Treffer, Suchen nacheinander auf einem eigenen Thread, ein älteres Ergebnis ersetzt nie ein neueres. Texte und Kategorien wörtlich aus `SearchTexts`.
- [ ] **Step 4: Oberfläche** nach `SearchBar.swift`, `ResultCard.swift`, `SearchOverlay.swift`: Feld oben „Ort, Straße, PLZ oder Name“, Kategorien, Liste höchstens 220 dp, „Außerhalb des Bereichs“, Punkte auf der Karte. Die Karte eines Treffers zeigt Name, Einzelheiten und „Zurück“; Planungs- und Sendeknöpfe fehlen bis zu ihrer Stufe. Zurück-Geste: Treffer → Liste → Suche zu → erst dann das Blatt. Die Tastatur verdeckt weder Liste noch Karte.
- [ ] **Step 5: Gerätetest `SearchTest`** mit Isarwinkel (übersprungen, wenn das Paket fehlt): „Lenggries“ findet einen Ort, Antippen zeigt ihn im freien Teil des Bildschirms, „Zurück“ stellt Ausschnitt und Liste her; Kategorie „Unterkunft“ zeigt Punkte; `recreate()` bei offener Suche stürzt nicht ab.
- [ ] **Step 6:** Run: `./gradlew testDebugUnitTest && scripts/test.sh` · Expected: grün.
- [ ] **Step 7: Commit** `Add the offline search to the Android app`

### Task 11: Abschluss und Gerätetest

**Files:**
- Modify: `README.md`, `PLAN.md`, dieser Plan
- Create: `docs/superpowers/plans/<datum>-uebergabe-trail-android-1.md`

- [ ] **Step 1: Alles prüfen.** Run: `cargo fmt --all --check && cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings && cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors && python3 -m unittest scripts/test_make_tokens.py && python3 scripts/make-tokens.py --check && cd apps/trail-android && ./gradlew testDebugUnitTest lintDebug assembleRelease && scripts/test.sh` · Expected: alles Exit 0.
- [ ] **Step 2: Keine Google-Dienste.** Run: `./gradlew app:dependencies --configuration releaseRuntimeClasspath | grep -E 'com\.google\.(android\.gms|firebase|mlkit)'` · Expected: keine Zeile.
- [ ] **Step 3: README** Abschnitt „Android“ (Bedienung, Bauen, Testen, WireGuard auf Android) und `PLAN.md` 8.1 mit dem Stand.
- [ ] **Step 4: Prüfliste für das S23** in der Übergabe:
  1. Update über den Versuch aus Aufgabe 4, ohne Löschen
  2. Server per QR-Code oder Adresse, Karte im Heim-WLAN laden; dabei Trail verlassen und den Bildschirm sperren, sie wird fertig
  3. Laden abbrechen und fortsetzen; Flugmodus mitten im Laden
  4. Karte vom Server im Mobilfunk durch das VPN (kleines Paket)
  5. Flugmodus, Neustart der App: Karte, Suche, Position
  6. Sommer, Winter, Dunkel, Relief, Hangneigung, Höhenlinien
  7. Position draußen, Kegel zeigt in die richtige Richtung; nur „ungefährer Standort“ gibt den Hinweis
  8. QR-Code in Base scannen: Adresse steht da, in Base ist **kein** neues Gerät gekoppelt
  9. Zurück-Geste aus Suche, Seiten und Blatt
  10. Region ausblenden, einblenden, löschen
  11. Urteil der Nutzerin: Was ist unklar, was fehlt für den Alltag?
- [ ] **Step 5: Commit, PR nach Rückfrage, Gerätetest, Ergebnisse eintragen, Merge `--no-ff` nach Freigabe.**

## Stand nach Aufgabe 4

Versuch am 2026-12-18 auf dem Handy der Nutzerin. Es ist ein Galaxy S23+ (SM-S916B) mit Android 17 (API 37), Bedienung mit drei Tasten.

Geräteprüfung: Kern ok (Valhalla 3.9.1), Karte gezeichnet nach 0,5 s, Route 12,35 km (erster Lauf rund 1,4 s, Wiederholung 1 ms), Seitengröße 4/16 KB, Version 0.1 (1160).

Prüfliste der Übergabe:

- Bestanden: 1 (Update ohne Löschen), 2 (Laden aus Base per QR-Code, im Hintergrund und bei gesperrtem Bildschirm, Mitteilung bleibt), 3 (Abbrechen, Fortsetzen, Flugmodus), 5 (ohne Netz: Karte, Suche, Position), 6 (Aussehen in allen Einstellungen), 9 (mit der Zurück-Taste, in allen vier Fällen), 10 (Ausblenden, Einblenden, Löschen).
- 7 bestanden: Punkt und Kegel gehen, draußen auch bei gedrehter Karte und in jeder Lage des Handys (2026-12-19); der Hinweis zum ungefähren Standort kommt, führt in die Einstellungen und verschwindet wieder. Akku: eine Stunde mit Standort kostete 4 Prozentpunkte (70 % → 66 %).
- 8: Code aus Base gescannt; ein fremder QR-Code gibt einen Hinweis und ändert nichts; die Kamera-App geht danach. Offen: Anmeldecode eines Server-Kontos. Rechteckige Codes (DataMatrix) liest die App nicht, die Kamera sucht dann weiter; das ist so gewollt.
- 4 und 4a bestanden (nach dem Einrichten von WireGuard am selben Abend): Laden vom Server über Mobilfunk durch den Tunnel geht, und im Heim-WLAN mit eingeschaltetem Tunnel ebenso. Der Tunnel steht auf „Durchgehend aktives VPN“.
- 11, Urteil der Nutzerin (2026-12-19): zufrieden; die App reagiert flott und tut, was sie soll.

Beobachtungen:

- Zoomen und Drehen der Karte haben leichte Mikroruckler (unregelmäßige Bildabstände, keine niedrige Bildrate); auf dem iPhone läuft es weicher. Ursache nicht untersucht.
- Der Streifen ohne Schummerung am rechten Rand aus dem Emulator ist die Grenze der Region, kein Fehler.
- Die Wischgeste für Zurück ist auf dem echten Gerät ungeprüft (das Handy hat sie nicht eingeschaltet); im Emulator geht sie.
- Die Pakete aus Base haben einen Suchindex; nur `data/regions/isarwinkel-achensee` auf dem Rechner hat keinen.
- Der Samsung-Schalter aus Teil 1 der Übergabe heißt je nach Version „Auto Blocker“ oder „Automatische Sperre“.

Urteil: Kern, Karte und Route laufen auf dem echten Gerät; nichts hält die weiteren Stufen auf.

## Entscheidungen im Plan, die der Entwurf offen lässt

- Die Karte darf über MapLibre keine fremde Adresse erreichen (403), damit sie nie ins Netz geht.
- Halb hochgezogen zeigt das Blatt in Stufe 1 die Kartenansicht, weil es noch keine Route gibt.
- Ein Konto-Code setzt in Stufe 1 nur die Adresse des Servers; angemeldet wird erst mit Stufe 3.
- Langes Drücken auf die Karte kommt mit Stufe 2, weil es ohne Planung nichts anzubieten hat.
