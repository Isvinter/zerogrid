# Übergabe Nachrichten, Meilenstein 3b (Anhänge in Trail) an den Mac

Stand: 2026-12-13 · Branch `feature/messages-attachments-trail` (von `main`) · Plan
`docs/superpowers/plans/2026-12-13-nachrichten-meilenstein-3b-anhaenge-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` · Mockup
`design/mockups/trail-attachments.html`

Meilenstein 3b ist erst fertig, wenn Trail auf dem Mac gebaut ist, seine Tests laufen und die
Prüfliste unten durch ist. Gemerged wird erst danach.

**Wichtig: Der neue Swift-Code wurde unter Linux geschrieben und nie für iOS gebaut.** Kein Test
lief in Xcode, keine Seite wurde je angesehen, nur das Mockup. Übersetzungsfehler sind zu erwarten:
beheben und jede Korrektur notieren (Datei, Zeile, was geändert wurde). **Der Rust-Kern und seine
Schnittstelle zu Swift haben sich geändert.** Deshalb zuerst `apps/trail/scripts/build-core.sh`,
dann das Projekt erzeugen, dann die Tests, **`PictureFileTests` als erste**.

In dieser Datei stehen absichtlich keine echten Adressen, Namen oder Schlüssel. `alex` steht für
dein eigenes Konto, `kim` für das Testkonto, `<server>` für den Rechner zu Hause (SSH), `<adresse>`
für die Adresse des Servers über das VPN (wie in Trail unter „Verbindungen → Server“, z. B.
`192.0.2.45:8770`).

## Vorbereitung

- **Zuerst muss der Branch auf GitHub sein.** Er wird vom Linux-Rechner aus gepusht; vorher findet
  `git fetch` ihn weder am Mac noch an einem anderen Rechner.
- **Schema 16.** Beim ersten Start hebt Trail die Datenbank des iPhones von Schema 15 auf 16 (neue
  Tabellen für Anhänge; Meilenstein 3a hat es in Base eingeführt). **Ein älteres Trail kann sie
  danach nicht mehr öffnen.** Ein Zurück auf einen Build von vor diesem Branch geht also nicht.
- **Abgleich-Stufe 6** (aus Meilenstein 3a): In der ersten Runde nach dem Update holt Trail einmal
  alles vom Server neu, auch die Nachrichten mit Anhang, die es bisher übersprungen hat. Die erste
  Runde kann deshalb etwas länger dauern.
- **Der Server ändert sich nicht.** Er muss aber die Anhänge kennen. Am Mac, mit eingeschaltetem
  VPN:

  ```sh
  curl http://<adresse>/api/v1/status
  ```

  Die Antwort muss `"messages":true` und `"attachments":true` enthalten. Fehlt `attachments`, bleibt
  jede Nachricht mit Anhang „Wartet auf den Server“.
- **Base neu bauen.** Was einer übernommenen Tour fehlt, sagt jetzt der Kern (siehe „Was neu ist“).
  Das Schema von Base bleibt 16. Am Rechner mit Base, im Ordner des Repositorys, Base vorher
  beenden:

  ```sh
  git checkout feature/messages-attachments-trail
  (cd apps/base/ui && pnpm install && pnpm build)
  cargo run --release -p zerogrid-base
  ```

- **Sky hat nur neue Farben.** Am Programm von Sky ist nichts geändert, aber seine erzeugte
  Farbdatei `apps/sky/ui/design/tokens.css` ist neu: Das helle Aussehen hat kräftigere Ränder. Zum
  Ansehen (Schritt 33) muss Sky neu gebaut werden. Base sieht aus wie vorher, weil es nur sein
  dunkles Aussehen benutzt.
- **Die Geräte** wie in Meilenstein 2: **iPhone** mit `alex`, **Simulator** mit dem Testkonto `kim`,
  **Base** daneben mit `alex`. Alles gegen den echten Server.
  - Ist `kim` im Simulator nicht mehr angemeldet oder sein Code abgelaufen, auf `<server>` einen
    neuen Code holen:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite kim
    ```

    Dann im Simulator **Einstellungen → Verbindungen → Server → „Adresse eingeben“** mit
    `<adresse>`, danach **Konto** → „Einladungscode eingeben“.
  - **`apps/trail/scripts/test.sh` setzt die App im Simulator zurück.** Erst alle Tests laufen
    lassen, dann `kim` anmelden.
  - Beim letzten Mal gab es auf dem Mac keine Simulator-App mit Oberfläche. Dann kann `kim` auch in
    einer **zweiten Base** mit eigenem Datenordner laufen. Am Rechner mit Base:

    ```sh
    cd ~/Coding/zerogrid
    OUTDOOR_DATA_DIR="$HOME/zerogrid-kim" target/release/zerogrid-base
    ```

    Schritte, die ausdrücklich zwei Trails brauchen, dann als nicht geprüft notieren.
- **Kein Testkonto auf dem iPhone.** Alles mit `kim`, auch der Kontowechsel, läuft im Simulator.
- **Am iPhone läuft dein echtes Konto.** Für die Prüfungen eigene kleine Touren und Routen nehmen
  und sie danach löschen. Was gesendet ist, lässt sich beim anderen nicht zurückholen.
- Das Repository ist öffentlich: in Fehlerberichten und Bildschirmfotos keine echten Namen,
  Adressen, Orte oder Schlüssel; als Beispielnamen `alex` und `kim`.

## Was unter Linux geprüft wurde und was nicht

Die Linux-Prüfungen von Swift liefen in Wegwerf-Ordnern außerhalb des Repositorys. Sie gehören
nicht zum Branch und sind später nicht mehr da; hier steht, was dort lief.

**Gelaufen (Linux):**

- **Kern, Schnittstelle, Server und Base:** `cargo fmt --check` und `cargo clippy --workspace --all-targets
  -- -D warnings` ohne Befund; `cargo test --workspace` 2896 bestanden, 0 gescheitert, 4
  übersprungen. Darin: was einer übernommenen Tour fehlt, die Herkunft im Tourpaket, und in
  `crates/core-ffi/src/attachments.rs` jeder Anhang über die Schnittstelle zwischen zwei Kernen an
  einem Testserver. Oberfläche von Base 65 von 65, Sky 30 von 30, `pnpm typecheck` und `pnpm build`
  ohne Fehler. Bases Selbsttests für Nachrichten, Abgleich und Statistik: alle `"ok":true`. Die
  Farben: `make-tokens.py --check` ohne Befund, 20 Tests (darunter die Kontraste).
- **Reine Swift-Dateien und Controller**, mit Swift 6.4.2 im Sprachmodus Swift 5 gegen die echte
  erzeugte Anbindung übersetzt und gegen die echte Linux-Bibliothek des Kerns gelinkt: 175 von 175
  Fällen mit XCTest von Linux.
  - `AttachmentRulesTests` (36), `AttachmentTextsTests` (13), `MessageTextsTests` (15),
    `JPEGMetadataTests` (3), `HeldFingerTests` (2), `SyncGraceTests` (13): reine Regeln.
  - `MessagesControllerTests` (56), `SendToControllerTests` (10), `RouteHereFlowTests` (11),
    `SheetLayoutTests` (14), `FullPicturesTests` (2, mit dem echten Kern).
  - **Ersatz dabei:** `Combine`, `Network`, `SwiftUI`, `CoreGraphics` und `CoreLocation` sind
    kleine Attrappen. Ob SwiftUI neu zeichnet, ist damit nicht geprüft. `PictureFile` ist dort eine
    Attrappe, die die Datei nur kopiert. Dass ein Bild **erfolgreich** vorbereitet und gesendet
    wird, lief in Swift also nie.

**Nur typgeprüft, gegen Attrappen:**

- `Messages/PictureFile.swift` und `PictureFileTests.swift`: gegen von Hand geschriebene Signaturen
  von ImageIO, CoreGraphics und UIKit. Das zeigt, dass der Swift-Code in sich stimmt, nicht, dass
  Apples Signaturen so sind. **Die 10 Fälle liefen nie.**
- `Sync/SyncController.swift`: übersetzt; seine Verbindung zu `SyncGrace` und die Wartezeit von
  2 Sekunden haben keinen Test.

**Nur die Schreibweise** (`swiftc -parse` über alle 184 Swift-Dateien: 115 App, 48 Unit-Tests, 21
UI-Tests; ohne Fehler). Er findet keine Typfehler und keine falschen Namen aus SwiftUI, UIKit oder
MapLibre:

- **Die Seiten:** `Messages/ChatPage.swift`, `AttachmentViews.swift`, `PicturePages.swift`,
  `MessageMapPage.swift`, `ChoicePage.swift`, `SendToSheet.swift`, `MessagesEntry.swift`,
  `MessagesPages.swift`.
- **Die Einstiege und die Karte:** `Map/MapScreen.swift`, `Map/MapView.swift`,
  `Map/PanelBackground.swift`, `Plan/RouteLayers.swift` (langer Druck), `Plan/PlanController.swift`,
  `Plan/RoutesList.swift`, `Search/ResultCard.swift`, `Search/SearchBar.swift`,
  `Search/SearchController.swift`, `Recording/TrackDetailView.swift`, `Recording/TracksList.swift`,
  `Media/PhotoViewer.swift`, `Media/MediaController.swift`, `Media/LibraryImport.swift`.
- **Die Verdrahtung:** `ZeroGridTrailApp.swift`, `AppStart.swift`, `Sheet/TrailSheet.swift`,
  `Sheet/SheetTabs.swift`, `Design/Components.swift`, `Location/LocationService.swift`,
  `Account/AccountController.swift`, `Account/AccountView.swift`,
  `Transfer/LocalNetworkCheck.swift`.
- **Tests:** `TrackCountsTests` (2), `TransferControllerTests`, der neue Fall
  `testAPlaceNeedsTheGPSOnlyWhileItIsChosen` in `LocationServiceTests` und alle UI-Tests, darunter
  die neuen `AttachmentsUITests` (13).

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:** alles, was für iOS gebaut wird; alles
Sichtbare; Kamera, Fotoauswahl, Ortung und die Gesten der Karte; die Zeit, die iOS nach dem
Verlassen der App gewährt; das Zusammenspiel mit dem echten Server.

## Was neu ist

- **Im Gespräch** stehen Bilder (antippen öffnet sie groß) und Karten für Punkt, Route und Tour:
  „Auf Karte“ und „Route hierher“ beim Punkt, „Ansehen“ und „Übernehmen“ bei Route und Tour, danach
  „Übernommen“, „Öffnen“ und, wenn inzwischen mehr da ist, „Ergänzen“. Fehlt die Datei noch, lädt
  Trail sie bei „Ansehen“ oder „Übernehmen“ und macht dann von selbst weiter. Fotos einer Tour
  warten auf WLAN; „Jetzt laden“ holt sie trotzdem. Unter eigenen Nachrichten steht „Wird
  übertragen …“ oder „Noch 3 Dateien zu übertragen“.
- **„+“ neben dem Feld:** „Kamera“, „Bilder …“, „Mein Standort“, „Punkt von der Karte“, „Tour …“,
  „Route …“. Bilder zeigt Trail vor dem Senden noch einmal, jedes mit ✕ zum Herausnehmen, höchstens
  10 auf einmal. Der Text im Feld geht mit dem ersten mit.
- **Eine eigene Kartenseite** zum Ansehen und zum Wählen eines Punkts. Die Hauptkarte, die geplante
  Route, eine Aufzeichnung und die Führung bleiben dabei, wie sie sind.
- **„Senden an …“** an der Tour, in der aufgeklappten Zeile einer Route (als zweite Zeile), am
  Suchtreffer, an der Karte eines Punkts („Punkt senden an …“) und am großen Foto.
- **Langer Druck auf die Karte** (0,5 s, mit kurzem Vibrieren) öffnet die Karte „Punkt auf der
  Karte“. Das gilt in „Wegpunkte“ und in „Abschnitte“, nicht auf einem Wegpunkt und nicht, solange
  die Suche benutzt wird.
- **Übernommene Touren** zeigen „Übernommen von …“ und den Schalter „Zählt in meiner Statistik“
  (zuerst aus). Übernommene Routen nennen die Herkunft in ihrer Zeile.
- **Einstellungen → Konto:** „Bilder in voller Auflösung senden“ (zuerst aus). Ohne den Schalter geht
  ein Bild mit höchstens 2048 Pixeln und ohne Metadaten hinaus, also ohne Aufnahmeort.
- **Nach dem Verlassen der App** sendet Trail eigene Nachrichten und ihre Dateien in der Zeit
  weiter, die iOS gewährt (etwa eine halbe Minute). Etwa 2 Sekunden nach der letzten Runde macht der
  Abgleich Pause.
- **Helles Aussehen in ganz Trail und Sky** (`design/tokens.json`, deine Wahl B): kräftigere Ränder,
  dunklere Kacheln, dunkleres Grau, etwas dunkleres Grün. Die Felder über der Karte haben in Trail
  jetzt auch hell einen dünnen Rand. Dunkel ist alles wie vorher.
- **Im Kern und in Base:** Was einer übernommenen Tour fehlt, rechnet der Kern, auf jedem Gerät
  gleich. Bisher merkte es sich nur der Rechner, auf dem übernommen wurde. Das Tourpaket, das Trail
  direkt an Base sendet, nennt jetzt die Herkunft.
- **Für die UI-Tests** zwei neue Startschalter, nur mit `-selftest` im Debug-Build:
  `-messageAttachmentFakes` (wie `-messageFakes`, dazu ein Gespräch mit Lea mit Bild, Punkt, Route
  und Tour) und `-accountFake` (die Seite „Konto“ zeigt ein angemeldetes Konto ohne Server).

**Entscheidungen auf dem Weg, die du kennen solltest:**

- **Das Zeichen von „Senden an …“ ist eine einfache Sprechblase** (`bubble.left`, wie am Knopf der
  Nachrichten), nicht die Sprechblase mit Pfeil aus dem Mockup. Apples Zeichen mit Pfeil ist
  vermutlich seiner eigenen Nachrichten-App vorbehalten; nachgeschlagen ist das nicht.
- „Route hierher“ im Gespräch plant nicht sofort. Es zeigt den Punkt auf der Hauptkarte mit seiner
  Karte und allen Möglichkeiten.
- Wer länger als 0,5 s auf die Karte drückt, setzt keinen Wegpunkt mehr, sondern bekommt die Karte
  des Punkts.
- Auch eine exportierte Tourdatei nennt die Herkunft einer übernommenen Tour, wie das Paket direkt an
  Base: Wer sie bekommt, sieht, von wem du die Tour hast.
- „mit Fotos und Notizen“ steht bei „Tour …“ fest unter der Liste, nicht an ihrem Ende. Die Liste
  nennt keine Zahl der Fotos.

## Bekannt und hingenommen

Das brauchst du nicht zu melden, außer es stört mehr als beschrieben:

1. **ProRAW (DNG), TIFF und GIF in voller Auflösung** gehen unverändert hinaus. Base kann sie nicht
   zeigen. Ohne den Schalter gehen sie als JPEG, das jeder zeigt.
2. Große Bilder und Touren brauchen die geöffnete App. Reicht die Zeit von iOS nicht, geht es beim
   nächsten Öffnen weiter.
3. War der Server über Mobilfunk gerade nicht erreichbar, kann Trail beim Verlassen der App gleich
   Pause machen. Der Rest geht dann beim nächsten Öffnen hinaus.
4. „Mein Standort“ nimmt die erste Position, die höchstens 60 Sekunden alt ist, und springt nicht auf
   eine spätere, genauere.
5. Auf einem kleinen iPhone kann das untere Feld beim Tippen des Namens die Nadel verdecken.
6. Ist die Karte eines Suchtreffers offen, kann ein langer Druck daneben einen Wegpunkt setzen, wie
   ein kurzer Tipp.
7. Steht im Gespräch gerade eine Rückfrage („Bei mir löschen“), wenn etwas fertig geladen ist, öffnet
   es sich nicht. Noch einmal tippen.
8. Ist die Datei eines Fotos kaputt, kann „Ergänzen“ stehen bleiben, ohne etwas zu bringen („Es war
   nichts Neues dabei.“).
9. Hat ein Gerät nie erfahren, dass du ein Foto aus der übernommenen Tour gelöscht hast, kann es
   „Ergänzen“ anbieten und das Foto zurückholen.
10. Nicht vorgesehen: ein Bild aus dem Gespräch in „Fotos“ sichern; Fotos einer Tour einzeln ansehen,
    bevor man sie übernimmt; Flüge senden.

## Schritte auf dem Mac

1. **Branch holen.** `git fetch`, `git checkout feature/messages-attachments-trail`. Kennt Git den
   Branch nicht, fehlt er noch auf GitHub (siehe „Vorbereitung“).
2. **Den Kern bauen:** `apps/trail/scripts/build-core.sh`. Ohne diesen Schritt passt nichts zusammen.
   Danach stehen in `apps/trail/Generated/outdoor_core.swift` unter anderem `AttachmentInfo`,
   `PointInput`, `SentMessageTourInfo`, `TourPreviewInfo`, `TakenOverInfo`, die Methoden
   `messageSendPicture(…)`, `messageSendPoint(…)`, `messageSendRoute(…)`, `messageSendTour(…)`,
   `messageTakeOver(id:)`, `setTrackCounts(id:counts:)` und `messageTextOk(text:hasAttachment:)`.
   Fehlt etwas davon, ist das der erste Fehler, den es zu melden gilt.
3. **Projekt erzeugen:** `(cd apps/trail && xcodegen generate)`. Neue Swift-Dateien müssen nirgends
   eingetragen werden.
4. **Bauen und testen,** in dieser Reihenfolge, damit ein Fehler klein bleibt. Schon der erste
   Befehl baut die ganze App; die Übersetzungsfehler kommen also dort.

   ```sh
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/PictureFileTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/JPEGMetadataTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/AttachmentTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/AttachmentRulesTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/MessageTextsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/MessagesControllerTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/SendToControllerTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/SyncGraceTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/FullPicturesTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/TrackCountsTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/HeldFingerTests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/AttachmentsUITests
   apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/MessagesUITests
   apps/trail/scripts/test.sh
   ```

   Der letzte Befehl fährt alles; die übrigen Tests sollen grün bleiben.

   **Das Ergebnis von `testATruncatedJPEG` aufschreiben.** Der Test ist in beiden Fällen grün. In der
   Ausgabe (sonst im Testbericht von Xcode) steht `testATruncatedJPEG: refused, …` (das halbe Bild
   wird abgelehnt) oder `testATruncatedJPEG: read, …` (iOS liest einen Teil, und der ginge hinaus).
5. **Als Update auf das iPhone installieren,** über die vorhandene App (nicht vorher löschen).
6. **`kim` im Simulator anmelden,** erst nach den Tests.
7. **Sky bauen** (nur für die Farben), über die vorhandene App:

   ```sh
   (cd apps/sky/src-tauri && cargo tauri ios build --debug --target aarch64 --ci)
   ```

   Das Installieren steht in `docs/sky/ios-test.md`, Abschnitt 3.

## Worauf der erste Build am ehesten stößt

In Klammern steht, was zu versuchen ist.

- **`Messages/PictureFile.swift`:** die Aufrufe von ImageIO (`CGImageSourceCreateThumbnailAtIndex`,
  `CGImageSourceGetPrimaryImageIndex`, `CGImageDestinationAddImage`, `CGContext` mit
  `noneSkipLast`) und die Umwandlungen `as CFDictionary`, `as? [CFString: Any]`, `as Data`. Danach
  zählen die Tests: aufrecht, HEIC ohne Ort, Transparenz wird weiß. `JPEGMetadata` entfernt die
  Metadaten, die ImageIO selbst in jedes JPEG schreibt. Scheitert `testJPEGLosesItsPlace` oder
  `testHEICLosesItsPlace`, **nicht weitermachen**: Dann ginge ein Ort mit hinaus.
- **Die zweite `MLNMapView`** (`MessageMap`, `MessageMapContainer` in `MessageMapPage.swift`): Der
  Ausschnitt wird erst gesetzt, wenn die Karte ihre Größe kennt (`layoutIfNeeded()`), und danach um
  die halbe Differenz der Ränder verschoben. Das beruht auf dem Lesen des Quelltexts von MapLibre.
  (Liegt die Linie unter einem Feld: zuerst `safeAreaInsets` in `fit()` ausgeben; ist es 0, vom
  Fenster nehmen.) `@preconcurrency MLNMapViewDelegate` wie bei der Hauptkarte.
- **`regionDidChangeWith` nach `setCenter(animated: false)`** setzt den Namen „Mein Standort“.
  `located` setzt ihn auch; kommt der Aufruf nicht, schadet es nicht.
- **`.sheet(item:)` und `.fullScreenCover(item:)` an derselben Ansicht** (`ChatPage`): Nach Auswahl
  oder Kamera öffnet sich die Bestätigung erst in `onDismiss`. (Öffnet sie sich nicht, den Aufruf in
  `DispatchQueue.main.async { … }` legen.)
- **Ein Blatt über dem `fullScreenCover`:** „Senden an …“ am großen Foto (`SendToPresenter` in
  `Media/MediaController.swift`).
- **Der lange Druck** (`Plan/RouteLayers.swift`, `gestureRecognizerShouldBegin`): neben Verschieben,
  Aufziehen, Doppeltipp und dem Ziehen eines Wegpunkts. (Löst er beim Verschieben der Karte aus oder
  nie, dort die Zustände der anderen Gesten ausgeben.)
- **`contextMenu` an einer Blase, in der Knöpfe stehen** (`MessageBubble`): Der lange Druck soll „Bei
  mir löschen“ bieten, ein Tipp den Knopf treffen.
- **`SendToSheet`:** zwei `.task` am `NavigationStack`, einer mit `id: controller.closesItself`.
  Schließt sich das Blatt nach dem Senden nicht, hier zuerst schauen.
- **`ScrollViewReader.scrollTo` mit der Kennung der Route** in `RoutesList`, während das Blatt noch
  hochfährt.
- **`ExpandableRow` mit drei Typen** und einem zweiten `init` für `Below == EmptyView`
  (`Design/Components.swift`).
- **Große Körper** (`ChatPage`, `MessageMapPage`) können „unable to type-check this expression in
  reasonable time“ auslösen. (Teile in eigene Ansichten ziehen.)
- **Main-Actor:** Ansichten, die nur `@State` haben, und `Task.detached` in `MessageImagePage`,
  `MessagePicture` und `ChosenPicture`. Nur so viel ändern, wie nötig ist.

## Beim ersten Lauf der UI-Tests im Blick behalten

- **Menüpunkte von „+“** (`messages-plus-camera` und die anderen fünf): Findet der Test sie nicht
  über die Kennung, über den Titel suchen („Kamera“, „Bilder …“).
- **`testTakesAPictureOut`** prüft das ✕ bei drei Bildern. Die Testbilder sind kaum breiter als hoch.
  Ob ein breites Nachbarbild das ✕ verdeckt, zeigt erst Schritt 6 der Prüfliste.
- **`testHoldingTheMapDuringTheSearch`** drückt in die Mitte des Bildschirms. Sie muss frei von
  Tastatur und Auswahl sein.
- **`flip`** tippt bei 93 % der Breite auf einen Schalter. Verfehlt es
  `messages-full-pictures`, den Helfer in `SheetHelpers.swift` anpassen, nicht die App.
- **„An Kim gesendet“** bleibt unter `-selftest` 4 Sekunden stehen, sonst 1,2.
- **Kein Test öffnet eine übernommene Tour oder Route** (der Ersatz legt keine echten an): Schritte
  15 und 16.

## Prüfliste am Gerät

Aufbau: **iPhone** mit Trail und `alex`, **Simulator** mit Trail und `kim`, **Base** mit `alex`, neu
gebaut. Vorher `"attachments":true` geprüft. Nach jedem Schritt das Ergebnis eintragen (bestanden /
nicht bestanden / nicht geprüft und was zu sehen war), in
`docs/superpowers/plans/2026-12-13-ergebnis-nachrichten-anhaenge-trail-mac.md` (Muster:
`2026-12-12-ergebnis-nachrichten-trail-mac.md`).

### Update

1. **Update und Schema.** Trail über die vorhandene App spielen. Sie startet; Konto, Regionen,
   Routen, Touren, Packlisten und Gespräche sind noch da.
   - Ergebnis:
2. **Alte Anhänge erscheinen.** Nach der ersten Runde („✓ abgeglichen …“ unter **Einstellungen →
   Konto**) stehen in den Gesprächen auch die Nachrichten mit Anhang, die es bisher nur in Base gab,
   an der richtigen Stelle. Eine Tour, die du früher in Base übernommen hast, zeigt in Trail
   „Übernommen von …“ und zählt nicht mehr in der Statistik, solange der Schalter aus ist.
   (Ausnahme: Du hast sie inzwischen in einem alten Trail umbenannt. Dann kann die Herkunft fehlen.)
   - Ergebnis:

### Bilder

3. **Ein Bild quer, eines hoch, eines aus der Kamera.** Vom iPhone an `kim`: „+“ → „Bilder …“, je ein
   Foto quer und hoch (iPhone-Fotos sind meist HEIC), dann „+“ → „Kamera“. Vor dem Senden zeigt Trail
   das Bild noch einmal; ein getippter Text steht dort als „Dein Text geht mit: …“ und danach unter
   dem ersten Bild. Bei `kim` und in Base stehen alle aufrecht. Antippen öffnet groß, zwei Finger
   vergrößern, „Schließen“ führt an dieselbe Stelle zurück.
   - Ergebnis:
4. **Zurück.** `kim` sendet ein Bild an `alex` (im Simulator „Bilder …“; „Kamera“ sagt dort „Dieses
   Gerät hat keine Kamera.“). Es kommt auf dem iPhone und in Base an. Ebenso ein Bild aus Base.
   - Ergebnis:
5. **Das Kamerabild bleibt im Gespräch.** Das Bild aus Schritt 3 steht nicht in „Fotos“. Einmal auch
   während einer laufenden Aufzeichnung: Es gehört nicht zu ihren Fotos.
   - Ergebnis:
6. **Mehrere Bilder.** „Bilder …“, drei oder mehr **Querformate** wählen: Jedes ✕ lässt sich treffen
   und nimmt genau sein Bild heraus, auch das links neben einem breiten Bild. Senden: Jedes wird eine
   eigene Nachricht. Mehr als 10 wählen: „Höchstens 10 auf einmal: hier sind die ersten 10.“
   - Ergebnis:
7. **Kein Aufnahmeort im verkleinerten Bild.** **Einstellungen → Konto → „Bilder in voller Auflösung
   senden“** ist aus. Ein Foto senden, in dem ein Ort steht (in „Fotos“ nach oben wischen zeigt die
   Karte). Der Befehl unten nimmt die neueste Datei. Deshalb gleich nach dem Senden, sobald das Bild
   in Base steht, und dazwischen nichts anderes senden oder empfangen. Am Rechner mit Base, im
   Terminal (die erste Zeile schon vor dem Senden):

   ```sh
   sudo apt install libimage-exiftool-perl
   exiftool -a -G1 -FileType -ImageSize -EXIF:all -GPS:all -XMP:all "$(find ~/.local/share/de.zeibig.zerogrid.base/chat -type f -printf '%T@ %p\n' | sort -n | tail -1 | cut -d' ' -f2-)"
   ```

   Der zweite Befehl liest die zuletzt angekommene Datei. Er gibt nur zwei Zeilen aus: `File Type`
   mit `JPEG` und die Größe, höchstens 2048 an der langen Kante. **Keine Zeile mit `GPS`, `IFD0`,
   `ExifIFD` oder `XMP`.** Steht bei `File Type` etwas anderes als `JPEG`, war es vermutlich eine
   andere Datei: den Typ notieren, das Foto noch einmal senden und den Befehl gleich wiederholen.
   Bleibt es dabei, als nicht bestanden notieren.
   - Ergebnis:
8. **In voller Auflösung.** Den Schalter einschalten, dasselbe Foto senden, warten, bis es in Base
   steht, und den zweiten Befehl noch einmal ausführen: Jetzt stehen dort Zeilen mit `GPS`. `kim` und
   Base zeigen das Bild. Den Schalter wieder ausschalten. (Die Ausgabe nicht weitergeben, darin steht
   der Ort.)
   - Ergebnis:
9. **ProRAW**, nur wenn dein iPhone es kann: ein DNG einmal ohne und einmal mit voller Auflösung. Ohne
   kommt es als Bild an. Mit kann Base es nicht zeigen; das ist bekannt. Stürzt etwas ab, notieren.
   - Ergebnis:
10. **Panorama.** Ein großes Panorama senden, groß öffnen, vergrößern. Nichts stürzt ab. Läuft Trail
    aus Xcode, den höchsten Wert bei „Memory“ notieren. In einer Reihe mit anderen Bildern bleibt das
    Gespräch beim Rollen flüssig. Ein sehr schmales Bild ist als kleiner Streifen noch zu treffen.
    - Ergebnis:

### App verlassen und ohne Netz

11. **Senden und sofort sperren.** Ein Bild senden und das iPhone gleich sperren. Es kommt trotzdem
    bei `kim` an, ohne dass du Trail öffnest. Notieren, wie lange es etwa dauerte.
    - Ergebnis:
12. **Mehrere Bilder und die App verlassen.** Fünf oder mehr Bilder senden (gern in voller Auflösung)
    und sofort zum Home-Bildschirm wechseln. Kommen alle an, ohne dass du Trail öffnest? Wenn nicht:
    wie viele kamen, und wie lange dauerte es? (iOS gewährt etwa eine halbe Minute; nach der letzten
    Runde wartet Trail etwa 2 Sekunden, bevor es Pause macht. Hört es nach dem ersten Bild auf, sind
    diese 2 Sekunden zu kurz.) Trail wieder öffnen: Der Rest geht von selbst hinaus, nichts doppelt.
    - Ergebnis:
13. **Eine abgelehnte Nachricht hält nichts wach.** Auf `<server>`:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user disable kim
    ```

    Vom iPhone einen Punkt an `kim` senden → „Nicht gesendet – Empfänger nicht erreichbar“. Trail
    dabei aus Xcode starten, mit einem Haltepunkt in `end(pausing:)` in `Sync/SyncGrace.swift`. Die
    App verlassen: Der Haltepunkt kommt sofort oder nach wenigen Sekunden, nicht erst nach einer
    halben Minute. Geht das mit dem Haltepunkt nicht, dafür „nicht geprüft“ notieren und
    weitermachen. Dann den Haltepunkt wegnehmen, weiterlaufen lassen und

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user enable kim
    ```

    und „Erneut versuchen“: Der Punkt kommt an.
    - Ergebnis:
14. **Flugmodus.** An, dann ein Bild, einen Punkt und eine kleine Tour senden: Alle „Wartet auf den
    Server“, kein Fehler. Flugmodus aus: Alles geht hinaus, der Reihe nach, nichts doppelt.
    - Ergebnis:

### Route, Tour, übernehmen

15. **Route hin und zurück.** iPhone → `kim`: „+“ → „Route …“, suchen, wählen, senden. `kim`:
    „Ansehen“ (lädt erst, öffnet dann von selbst), zurück an dieselbe Stelle, „Übernehmen“, „Öffnen“:
    Der Reiter „Routen“ ist offen, die Zeile aufgeklappt und im Bild, mit „Übernommen von …“. Eine
    vorher geplante Route ist unverändert. Dann sendet `kim` eine Route an `alex`, und du machst
    dasselbe auf dem iPhone.
    - Ergebnis:
16. **Tour hin und zurück.** Eine Tour mit Fotos und Notizen senden, dieselbe noch einmal ohne
    („mit Fotos und Notizen“ aus). `kim` übernimmt beide und tippt „Öffnen“: Die Tour öffnet sich auf
    der Karte, die Fotos liegen richtig. `kim` sendet eine zurück, du übernimmst und öffnest sie auf
    dem iPhone. Einmal „Öffnen“, wenn genau diese Tour schon gewählt ist: Das Blatt zeigt sie auch
    dann.
    - Ergebnis:
17. **Tour über Mobilfunk.** iPhone ohne WLAN, mit VPN, „Fotos und Sprachnotizen auch über Mobilfunk
    übertragen“ aus (**Einstellungen → Konto**). `kim` sendet eine Tour mit mehreren Fotos.
    „Übernehmen“: „Übernommen – … Fotos oder Notizen fehlen noch“ und „… der Rest kommt im WLAN“.
    „Jetzt laden“ holt sie trotzdem, danach bringt „Ergänzen“ nur die fehlenden, keines doppelt.
    Umgekehrt eine Tour vom iPhone senden: Unter ihr steht „Noch … Dateien zu übertragen – geht im
    WLAN weiter“. Im WLAN verschwindet das.
    - Ergebnis:
18. **Eine Tour mit vielen Fotos.** Während ihre Fotos noch unterwegs sind, schreibt ihr euch: Text
    kommt in beide Richtungen an, spätestens nach der Datei, die gerade läuft.
    - Ergebnis:
19. **Gleiche Herkunft überall.** Die übernommene Tour in Trail umbenennen. In Base steht danach der
    neue Name und weiter „Übernommen von …“. In Base umbenennen: Trail ebenso. Fehlen noch Fotos,
    nennen Base und Trail dieselbe Zahl.
    - Ergebnis:
20. **Statistik.** Die Zahlen notieren, eine Tour übernehmen: Sie ändern sich nicht. „Zählt in meiner
    Statistik“ ein: Die Tour zählt dazu, in Trail und nach dem Abgleich in Base. Aus: wie vorher.
    - Ergebnis:
21. **Ein gelöschtes Foto bleibt weg.** In der übernommenen Tour ein Foto löschen, dann „Ergänzen“,
    falls es angeboten wird: Das gelöschte kommt nicht wieder.
    - Ergebnis:
22. **Der Absender löscht gleich.** Eine Tour mit Fotos senden und die Nachricht sofort „Bei mir
    löschen“. `kim` bekommt trotzdem alles.
    - Ergebnis:
23. **Direkt an ein Base ohne Konto.** Dein Base beenden und am selben Rechner ein leeres starten:

    ```sh
    cd ~/Coding/zerogrid
    OUTDOOR_DATA_DIR="$(mktemp -d)" target/release/zerogrid-base
    ```

    Trail damit koppeln und in der übernommenen Tour „Direkt an Base senden“. Dort steht die Tour mit
    „Übernommen von …“. Danach dieses Base beenden, dein eigenes starten und **Trail wieder mit ihm
    koppeln**.
    - Ergebnis:

### Karte und Punkte

24. **Punkt von der Karte.** „+“ → „Punkt von der Karte“, die Karte unter der Nadel verschieben, einen
    Namen tippen, senden. `kim`: „Auf Karte“ zeigt die Nadel an genau dieser Stelle. „Route hierher“
    schließt die Nachrichten und zeigt die Karte „Punkt auf der Karte“ auf der Hauptkarte.
    - Ergebnis:
25. **Mein Standort.** Die Karte springt zu dir, das Feld sagt „Mein Standort“. Die Karte ein Stück
    verschieben: Das Feld sagt „Kartenpunkt“. Einen eigenen Namen tippen und wieder verschieben: Der
    Name bleibt. Einmal die Ortung für Trail in iOS verbieten: „Dein Standort ist nicht bekannt.“,
    senden geht weiter. Das Zeichen der Ortung in der Statusleiste verschwindet, kurz nachdem der
    Standort gefunden ist, spätestens nach dem Schließen der Seite (außer bei laufender Aufzeichnung
    oder Führung oder wenn die Hauptkarte den Standort zeigt). Der Punkt am eigenen Ort bleibt auf
    der Karte stehen.
    - Ergebnis:
26. **Der Ausschnitt beim Ansehen.** Eine lange Tour und eine Route ansehen, hochkant und quer: Die
    ganze Linie steht frei zwischen den Feldern, nichts liegt darunter, auch nicht unter der Insel
    oben. Beim Drehen passt sie sich neu ein, solange man die Karte nicht selbst verschoben hat.
    - Ergebnis:
27. **Langer Druck auf die Hauptkarte.** Etwa 0,6 s auf eine freie Stelle: kurzes Vibrieren, „Punkt
    auf der Karte“ mit „Punkt senden an …“, kein Wegpunkt. In „Wegpunkte“ und in „Abschnitte“. Daneben
    geht alles wie bisher: Wegpunkt ziehen (auch nach kurzem Halten), Karte verschieben, aufziehen,
    Doppeltipp, Tipp und gleich darauf halten und ziehen (zoomt).
    - Ergebnis:
28. **Langer Druck während der Suche.** Mit offener Suche und Treffern auf der Karte etwa 0,6 s auf
    einen Trefferpunkt drücken: Der Treffer wird gewählt, wie bei einem kurzen Tipp, ohne Vibrieren.
    Dasselbe, während die Karte eines Treffers offen ist.
    - Ergebnis:
29. **„Senden an …“ überall.** An der Tour, in der Zeile einer Route, am Suchtreffer, am Punkt der
    Karte und am großen Foto: Das Blatt zeigt, was gesendet wird, die Kontakte und das Textfeld. Nach
    „Senden“ steht „An … gesendet“, und es schließt von selbst. Am großen Foto liegt das Blatt über
    dem Foto, und danach ist das Foto noch offen. Ist die Sprechblase als Zeichen in Ordnung?
    - Ergebnis:

### Daneben

30. **Während einer Aufzeichnung und einer Führung.** Beides starten. Dann im Gespräch ansehen, einen
    Punkt wählen, eine Route und eine Tour übernehmen: Aufzeichnung und Führung laufen weiter, die
    geplante Route bleibt, die Hauptkarte steht danach da wie vorher. Das gespeicherte Stück hat keine
    Lücke.
    - Ergebnis:
31. **Konto weg bei offener Kartenseite** (Simulator, nur `kim`). In `kim` einen Anhang auf der
    Karte ansehen und die Seite offen lassen. In einer zweiten Base als `kim` unter **Einstellungen
    → Konto** das Gerät des Simulators abmelden. Nach der nächsten Runde im Simulator: Nichts stürzt
    ab, und alles schließt sich von selbst, die Kartenseite, das Gespräch und die Liste.
    „Nachrichten“ noch einmal öffnen: Dort steht „Melde dich an einem Server an, …“, und die Seite
    bleibt offen. Danach in **Einstellungen → Konto** abmelden und wieder als `kim` anmelden: Kein
    Entwurf, kein Bild und keine Seite von vorher ist zu sehen, auch nicht kurz. Dann dasselbe noch
    einmal mit einem offenen Blatt „Senden an …“: Auch das schließt sich. Danach `kim` wieder
    anmelden.
    - Ergebnis:
32. **Kleines iPhone** (sonst ein iPhone SE im Simulator): Im Feld des Gesprächs passen „+“, Text und
    „Senden“ nebeneinander; die Knöpfe der Karten sind lesbar; beim Wählen eines Punkts ist die Nadel
    zu sehen (außer beim Tippen des Namens, siehe „Bekannt“).
    - Ergebnis:
33. **Hell und dunkel, in ganz Trail und in Sky.** Das helle Aussehen hat sich überall geändert.
    - **Trail hell** (Einstellungen → Kartendarstellung): Karte mit Suche und Knöpfen, Blatt in allen
      Stufen, alle fünf Reiter, Statistik, Packliste, Gespräch mit allen Arten von Anhängen, „Senden
      an …“. Ränder und Kacheln heben sich ab, nichts ist zu hart oder doppelt umrandet, graue Schrift
      ist lesbar. Am besten einmal in der Sonne.
    - **Sky hell** (Einstellungen → Karten und Darstellung → „Hell“): Start, Instrumente, Flüge,
      Statistik, Einstellungen. Dasselbe prüfen.
    - **Dunkel** in beiden: wie vorher. Base: wie vorher.
    - Ergebnis:

## Was bei einem Fehler zurückmelden

- **Beim Bauen:** die Meldung des Übersetzers mit Datei und Zeile, und was du geändert hast, damit es
  baut (oder dass du nicht weiterkamst).
- **Bei einem Test:** den Namen des Tests, die Zeile der gescheiterten Prüfung und ihre Meldung; bei
  UI-Tests, wenn möglich, das Bild aus dem Testbericht von Xcode.
- **Am Gerät:** den Schritt der Prüfliste, welches Gerät, was zu sehen war und was erwartet war, mit
  Uhrzeit. Ein Bildschirmfoto hilft (ohne echte Namen, Orte oder Adressen). Bilder und Nachrichten
  selbst nicht weitergeben.
- **Bei Bildern:** Format (HEIC, JPEG, DNG), ungefähre Größe, ob „in voller Auflösung“ an war.
- **Bei der Übertragung:** ob WLAN oder Mobilfunk, ob das VPN an war, ob die App vorn war, und was
  unter der Nachricht und unter **Einstellungen → Konto** stand.

## Danach

Funde und Korrekturen in
`docs/superpowers/plans/2026-12-13-ergebnis-nachrichten-anhaenge-trail-mac.md` schreiben, committen und
pushen. Gemerged wird auf dem Linux-Rechner, nachdem die Prüfliste durch ist.
