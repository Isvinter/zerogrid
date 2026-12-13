# Nachrichten, Meilenstein 3b: Anhänge in Trail – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Trail lassen sich Bilder, Kartenpunkte, Routen und Touren senden, ansehen und übernehmen, mit denselben Regeln und Wörtern wie in Base; übernommene Touren zeigen ihre Herkunft und zählen erst nach dem Einschalten.

**Architecture:** Server und Kern können seit 3a fast alles; `core-ffi` reicht es als Records an Swift. Im Kern kommen nur drei Auskünfte dazu: was einer übernommenen Tour fehlt, welche eigenen Dateien noch nicht am Server sind, und die Herkunft im direkten Tourpaket. In Trail trägt der `MessagesController` das Gespräch samt Anhängen, ein kleiner `SendToController` das Blatt „Senden an …“. „Ansehen“ und „Punkt wählen“ laufen auf einer **eigenen Kartenseite** mit eigener Kartenansicht; die Hauptkarte mit Aufzeichnung, Führung und geplanter Route bleibt unberührt. Gebaut und angesehen wird Trail erst am Mac: der Meilenstein endet mit einer Übergabe.

**Tech Stack:** Rust (UniFFI-Proc-Makros), Swift 5.9 / SwiftUI (iOS 16.4), MapLibre, ImageIO, PhotosUI, XCTest; TypeScript in Base für eine kleine Änderung.

**Spec:** `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` (Abschnitte „Neue Eintragsarten“, „In den Apps“, „Übernehmen“, „Oberfläche“, „Was auf keinen Fall passieren darf“, „Beim Bauen von Meilenstein 2/3a ergänzt“). Vorbild für Verhalten und Wörter: Base (`apps/base/ui/src/message-attachment.ts`, `message-preview.ts`, `send-to.ts`, `messages-logic.ts`, `i18n/de.ts`). Vorbild für den Aufbau: Plan und Übergabe von Meilenstein 2 (`2026-12-12-nachrichten-meilenstein-2-trail.md`, `2026-12-12-uebergabe-nachrichten-trail-mac.md`).

## Global Constraints

- Branch `feature/messages-attachments-trail` (von `main`). Nach dem Meilenstein anhalten und dem Nutzer zeigen; nicht pushen ohne Nachfrage. Ein weiterer Halt liegt in Aufgabe 5 (Mockup).
- Nicht Teil: Live-Standort, Weckruf, Gruppen, Flüge, Packlisten, Bilder aus einem Gespräch in „Fotos“ sichern, Fotos und Sprachnotizen einer Tour vor dem Übernehmen einzeln öffnen. Server und Sky ändern sich nicht; `SYNC_LEVEL` (6), Schema 16 und die Formate bleiben.
- Feste Werte: Bild höchstens 2048 px an der langen Kante (JPEG, Qualität 0,85), Text höchstens 4000 Zeichen, höchstens 10 Bilder auf einmal.
- Ein verkleinertes Bild geht **ohne Metadaten** hinaus, also ohne Aufnahmeort. Mit „Bilder in voller Auflösung senden“ geht die Datei unverändert.
- Trail enthält keine Fachlogik: Zustände, „übernommen“, „was fehlt“ und die Regel für gültigen Text kommen aus dem Kern. Nach jedem Schreibschritt wird neu gelesen.
- Übernehmen, Ansehen und Löschen ändern nichts beim Absender und nichts an geplanter Route, Aufzeichnung oder Führung.
- Texte fest auf Deutsch im Swift-Code, gesammelt in `MessageTexts`, wörtlich wie `messages.*`, `sendTo.*`, `origin.*` und `settings.fullPictures*` in Bases `de.ts`; statt „Rechner“ steht „iPhone“. Es heißt „Senden an …“ und „Nachrichten“, nie „Teilen“ oder „Chat“. Code und Kommentare Englisch.
- Namen, Adressen und Texte aus Nachrichten nur mit `Text(verbatim:)`.
- FFI wie sonst: Kennungen als `String`, Fehler als `CoreError::Failed { code, message }` mit den Codes des Kerns; jede exportierte Funktion sagt, dass sie nicht auf dem Hauptthread gerufen wird.
- Farben, Abstände, Bausteine aus `Design/`; keine neuen Farben. Jedes bedienbare Element hat eine `accessibilityIdentifier`.
- Je Konto: nach einem Kontowechsel zeigt keine Seite etwas vom alten Konto; späte Antworten werden verworfen.
- Lints: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` grün.
- Unter Linux wird nichts für iOS gebaut. Im Bericht und in der Übergabe steht getrennt: gelaufen, typgeprüft, nur geparst. Nie behaupten, eine Seite sei angesehen oder ein XCTest sei unter Xcode gelaufen.
- Die unversionierte Datei `zerogrid-server` im Wurzelverzeichnis nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen. Temporäre Worktrees brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Bild senden und das iPhone gleich sperren → die Übertragung läuft in der Zeit weiter, die iOS gewährt; reicht sie nicht, steht am Bild „Wird übertragen …“ und es geht beim nächsten Öffnen weiter (Aufgabe 4).
2. Tour unterwegs über Mobilfunk gesendet oder übernommen → Fotos warten auf WLAN, beide Seiten sagen das, „Jetzt laden“ holt sie trotzdem, „Ergänzen“ bringt nur die fehlenden (Aufgaben 1, 4, 5).
3. „Ansehen“ oder „Übernehmen“, obwohl die Punkte noch am Server liegen; währenddessen das Gespräch geschlossen, die Nachricht gelöscht oder das Konto gewechselt → genau eine Ausführung nach dem Laden, oder gar keine (Aufgabe 4).
4. HEIC mit Aufnahmeort, Hochformat, PNG mit Transparenz, sehr großes Panorama, kaputte Datei → aufrecht, ohne Ort, ohne Absturz wegen Speicher; die kaputte sendet nichts und sagt es (Aufgabe 3).
5. Ansehen, Punkt wählen oder Übernehmen **während einer Aufzeichnung oder Führung** → beides läuft weiter, die Hauptkarte sieht danach aus wie vorher (Aufgaben 5, 6, Prüfliste).
6. Mehrere Bilder, das zweite scheitert → das erste ist gesendet, das zweite und die folgenden stehen noch da, nichts geht doppelt (Aufgabe 4).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-app/src/{attachments,messages,takeover,package,tour_import}.rs`, Tests daneben | Auskünfte, Herkunft im Paket (1) |
| `apps/base/ui/src/{api,messages-logic,messages-view}.ts`, `takeovers.ts` (entfällt) | Base nutzt die Auskunft des Kerns (1) |
| `crates/core-ffi/src/messages.rs`, neu `attachments.rs`, `track.rs`, `plan.rs`, `lib.rs` | Schnittstelle (2) |
| `Messages/MessageTexts.swift`, neu `Messages/AttachmentTexts.swift`, neu `Messages/PictureFile.swift` | Wörter, Maße, Bilder vorbereiten (3) |
| `Messages/MessagesController.swift`, `MessageFakes.swift`, neu `SendToController.swift`, neu `Sync/SyncGrace.swift`, `Sync/SyncController.swift` | Stand und Abläufe (4) |
| neu `Messages/AttachmentViews.swift`, neu `MessageMapPage.swift`, neu `PicturePages.swift`, neu `ChoicePage.swift`, `ChatPage.swift` | Gespräch (5) |
| neu `Messages/SendToSheet.swift`, `Sheet/*`, `Recording/TrackDetailView.swift`, `Plan/RoutesList.swift`, `Search/ResultCard.swift`, `Media/PhotoViewer.swift`, `Plan/RouteLayers.swift`, `Account/AccountView.swift`, `ZeroGridTrailApp.swift` | Einstiege, Herkunft, Schalter (6) |

Swift-Pfade ohne Vorsatz liegen unter `apps/trail/ZeroGridTrail/`, Tests unter `apps/trail/ZeroGridTrailTests/` und `…UITests/`.

---

### Task 1: Kern und Base – was fehlt, was noch hinaus muss, Herkunft im Tourpaket

**Files:**
- Modify: `crates/core-app/src/attachments.rs`, `messages.rs`, `takeover.rs`, `package.rs`, `tour_import.rs`; `apps/base/ui/src/api.ts`, `messages-logic.ts`, `messages-view.ts`
- Delete: `apps/base/ui/src/takeovers.ts`
- Test: `crates/core-app/tests/takeover.rs`, `sync_attachments.rs`, `package.rs`, `tour_import.rs`; `apps/base/ui/tests/messages-logic.test.mjs`

**Interfaces – Produces:**
- `AttachmentView::Tour` bekommt `missing: u32` und `can_add: u32`, beide 0, solange `taken` leer ist. `missing` = gesendete Teile, die hier noch nicht bekannt sind, plus Teile, deren eigenes Medium (`medium_id`) `media_known` nicht kennt. `can_add` = die davon, die lesbar sind und deren Datei hier ist. Vom Nutzer gelöschte Fotos zählen also in keinem von beiden.
- `MessageView` bekommt `files_waiting: u32`: bei eigenen Nachrichten die Dateien (der Nachricht und ihrer Teile), die der Server noch nicht hat; sonst 0.
- `TourInfo` (`tour.json`) bekommt `#[serde(default, skip_serializing_if = "Option::is_none")] taken: Option<TakenData>`; `PACKAGE_VERSION` bleibt 1, ein Paket einer eigenen Tour bleibt Byte für Byte gleich. `import_tour` setzt Herkunft und `counts` nur, wenn es die Tour **neu** anlegt; eine vorhandene behält ihre Angaben.
- Base: `takenState` liest `{ missing: view.missing, more: view.can_add > 0 }`; `afterTakeOver`, `PartlyTaken` und der Eintrag `outdoor.takeovers` im `localStorage` entfallen. Wörter und Verhalten bleiben.

- [ ] **Step 1: Tests schreiben:**
  - `the_tour_says_what_it_lacks`: zwei Fotos, eins hier → nach dem Übernehmen `missing == 1, can_add == 0`; zweites geladen → `1, 1`; noch einmal übernommen → `0, 0`.
  - `a_photo_deleted_from_the_copy_is_not_missing`; `the_second_device_says_the_same` (Bs zweites Gerät nach den Runden: gleiche Werte, ohne dort übernommen zu haben).
  - `nothing_is_missing_before_taking_over`.
  - `own_files_wait_until_the_server_has_them`: Bild gesendet, vor der Runde `files_waiting == 1`, danach 0; Tour mit zwei Fotos unter `MOBILE` → nach der Runde 2, nach `WIFI` 0; beim Empfänger immer 0.
  - `a_package_names_the_origin`: Export einer übernommenen Tour, Import in eine leere App → `taken_from` und `counts` gleich; Import über eine vorhandene mit `counts == true` → bleibt `true`; `a_package_of_an_own_tour_is_unchanged` (kein `taken` in `tour.json`); ein Paket ohne das Feld liest sich wie bisher.
  - `messages-logic.test.mjs`: die Fälle zu `takenState` auf die neuen Felder umstellen.
- [ ] **Step 2:** `cargo test -p core-app --test takeover --test sync_attachments --test package --test tour_import` → die neuen schlagen fehl. **Step 3: Umsetzen.** Die Kennungen rechnet `takeover::medium_id`; keine neue Tabelle.
- [ ] **Step 4:** `cargo test -p core-app -p zerogrid-base`, `node --test apps/base/ui/tests/*.test.mjs`, `pnpm typecheck`, `OUTDOOR_SELFTEST_MESSAGES=1` wie in der README, clippy, fmt grün.
- [ ] **Step 5: Commit** „Let the core say what a tour taken over lacks and what still has to go up“.

### Task 2: Anhänge über die FFI-Grenze

**Files:**
- Create: `crates/core-ffi/src/attachments.rs`
- Modify: `crates/core-ffi/src/messages.rs` (Platzhalter `ATTACHMENT_TEXT` entfällt), `track.rs`, `plan.rs`, `lib.rs`

**Interfaces:**
- Consumes: Aufgabe 1; `App::{send_picture, send_point, send_route, send_tour, message_file, fetch_message_files, message_tour, message_route, take_over, set_track_counts, full_pictures, set_full_pictures}`.
- Produces (Swift sieht camelCase):
  - `enum AttachmentInfo { Image { width: u32, height: u32, file: String }, Point { lat: f64, lon: f64, name: String, address: Option<String> }, Route { name: String, profile: String, distance_m: f64, ascent_m: Option<f64>, file: String, taken: Option<String> }, Tour { name: Option<String>, activity: String, started_ms: Option<i64>, distance_m: Option<f64>, ascent_m: Option<f64>, photos: u32, notes: u32, parts: u32, parts_here: u32, missing: u32, can_add: u32, file: String, taken: Option<String> }, Unknown }`. `file` ist `here`, `waiting`, `loading`, `not_fetched` oder `failed`.
  - `MessageInfo` bekommt `attachment: Option<AttachmentInfo>`, `files_waiting: u32`; `ChatInfo` bekommt `last_attachment: Option<String>`. Texte bleiben leer, wenn sie leer sind.
  - `message_text_ok(text: String, has_attachment: bool) -> bool`.
  - An `CoreApp`: `message_send_picture(peer, path, width: u32, height: u32, text) -> String`, `message_send_point(peer, point: PointInput, text) -> String` mit `PointInput { lat, lon, name, address: Option<String> }`, `message_send_route(peer, route, text) -> String`, `message_send_tour(peer, track, with_media: bool, text) -> SentTourInfo { id: String, left_out: u32 }`; `message_file(id) -> Option<String>` (absoluter Pfad); `message_fetch(id, force: bool)`; `message_tour(id) -> TourPreviewInfo { name: Option<String>, activity: String, segments: Vec<Vec<LatLon>>, media: Vec<PreviewMediaInfo { id, kind, lat: Option<f64>, lon: Option<f64> }> }`; `message_route(id) -> PlanResult` (gekürzt wie `load_route`); `message_take_over(id) -> TakenOverInfo { item: String, kind: String, added: u32, missing: u32, existed: bool }`; `message_full_pictures() -> bool`, `message_set_full_pictures(on)`; `set_track_counts(id, counts)`.
  - `TrackSummary` bekommt `taken_from: Option<String>`, `counts: bool`; `SavedRoute` `taken_from: Option<String>`.
  - Codes mit Namen statt Sammelcode, falls nicht schon so: `attachment_too_large`, `attachment_not_here`, `attachment_damaged`, `not_a_takeover`.

- [ ] **Step 1: Tests** (`attachments.rs`, zwei Kerne an einem Testserver, Helfer aus `messages.rs`):
  - `each_attachment_crosses_the_boundary`: Bild, Punkt, Route, Tour → bei `kim` die richtige Variante mit allen Werten; `last_attachment` in `message_chats`; Text leer.
  - `points_are_fetched_when_asked`: Tour → `file == "not_fetched"`, `message_tour` → `attachment_not_here`; nach `message_fetch` und Runde `here`, `message_tour` liefert die Linie; `planned_route()` bleibt nach `message_route` unverändert.
  - `taking_over_and_counting`: `message_take_over` → `list_tracks` mit `taken_from == "Alex"`, `counts == false`, nicht in `tour_statistics`; nach `set_track_counts(true)` darin.
  - `a_picture_file_has_a_path`; `errors_keep_their_codes` (alle vier Codes, ungültige Kennung → `message_id`); `the_switch_is_kept` (neu geöffnet: noch an).
  - Die zwei Tests zum Platzhalter entfallen mit ihm.
- [ ] **Step 2:** `cargo test -p core-ffi` → schlägt fehl. **Step 3: Umsetzen**, ohne Logik außer dem Umsetzen der Typen.
- [ ] **Step 4:** `cargo test -p core-ffi` dreimal grün; clippy, fmt; Swift-Anbindung unter Linux erzeugen (Vorgehen der Übergabe von Meilenstein 2) und den Pfad im Bericht nennen (Aufgaben 3–6 prüfen dagegen).
- [ ] **Step 5: Commit** „Expose attachments to the mobile apps“.

### Task 3: Wörter, Maße und Bilder in Swift

**Files:**
- Create: `Messages/AttachmentTexts.swift`, `Messages/PictureFile.swift`
- Modify: `Messages/MessageTexts.swift` (Vorschau)
- Test: `AttachmentTextsTests.swift`, `PictureFileTests.swift`, `MessageTextsTests.swift`

**Interfaces – Produces:**
- `MessageTexts.preview` und `hint`: ohne Text das Wort des Anhangs („📷 Bild“, „📍 Kartenpunkt“, „Route“, „Tour“, „Anhang“).
- `extension MessageTexts` in `AttachmentTexts.swift`: die Wörter aus Base und
  - `title(_ a: AttachmentInfo) -> String` (ohne Namen „Kartenpunkt“, „Route“, „Tour“), `facts(_ a: AttachmentInfo) -> String` (Route: `profileNames`, Strecke, Höhenmeter; Tour: `Activity.name`, „12,4 km“, „980 hm“, „6 Fotos“, „1 Notiz“; Nullen fehlen; Punkt: Adresse, sonst Koordinaten mit fünf Stellen; Trenner „ · “).
  - `fileState(_ file: String, image: Bool) -> String?` (nil bei `here` und `not_fetched`).
  - `takenState(missing: UInt32) -> String` („Übernommen“, „Übernommen – 1 Foto oder Notiz fehlt noch“, „… 2 Fotos oder Notizen fehlen noch“).
  - `partsState(here: UInt32, parts: UInt32, waitsForWifi: Bool) -> String?` → nil, wenn alles da ist; „3 von 6 Fotos und Notizen sind da“, mit `waitsForWifi` dahinter „ – der Rest kommt im WLAN“.
  - `uploading(_ message: MessageInfo, waitsForWifi: Bool) -> String?` → nil bei `filesWaiting == 0` oder nicht `sent`; beim Bild „Wird übertragen …“; bei Tour und Route „Noch 3 Dateien zu übertragen“ (Einzahl „Noch 1 Datei …“), mit `waitsForWifi` dahinter „ – geht im WLAN weiter“.
  - `leftOut(_ count: UInt32) -> String?`, `sentTo(_ name: String) -> String` („An Anna gesendet“), `takenFrom(_ name: String) -> String` („Übernommen von Anna“, ohne Namen „Übernommen von Unbekannt“), `previewTitle(_ a: AttachmentInfo, name: String, fromMe: Bool) -> String` („Tour von Anna: Risserkogel“, „Deine Tour: …“); `error` kennt die vier neuen Codes und `not_a_picture` („Das ist kein Bild, das Trail lesen kann.“).
  - `imageBox(width: UInt32, height: UInt32) -> CGSize`: in 260 × 260 pt eingepasst, nie vergrößert, mindestens 48 breit; ohne Maße 260 × 195.
- `enum PictureFile`:
  - `struct Prepared: Equatable { let url: URL; let width: UInt32; let height: UInt32; let temporary: Bool }`
  - `static func prepare(_ source: URL, full: Bool) throws -> Prepared`. `full == false`: über `CGImageSourceCreateThumbnailAtIndex` mit `kCGImageSourceCreateThumbnailWithTransform` auf höchstens 2048 px (nie größer als das Original; das Bild wird nie ganz entpackt), auf weißen Grund gezeichnet, als JPEG 0,85 ohne jede Metadaten in eine Datei im temporären Ordner. `full == true`: dieselbe Datei, Maße nach der Drehung. Kein Bild → `CoreError.Failed(code: "not_a_picture", …)`.
  - `static func image(at url: URL, maxPixel: Int) -> UIImage?` mit ImageIO: Dateien von Nachrichten heißen wie ihr SHA-256 und haben **keine Endung**, `UIImage(contentsOfFile:)` ist darum nicht zu benutzen.

- [ ] **Step 1: Tests schreiben.** `AttachmentTextsTests`: jede Funktion mit den Werten oben, dazu Name mit nur Leerzeichen, Tour ohne Statistik, Punkt ohne Adresse, `imageBox` für 4000 × 3000, 3000 × 4000, 100 × 80, 10 × 4000, 0 × 0. `PictureFileTests` (Bilder im Test mit ImageIO erzeugt, für HEIC wird übersprungen, wenn der Simulator keines schreiben kann): `testScalesDownNeverUp` (4000 × 3000 → 2048 × 1536; 800 × 600 bleibt), `testTurnsUpright` (Drehung 6 → Hochformat, keine Drehung mehr in der Datei), `testHEICLosesItsPlace` und `testJPEGLosesItsPlace` (`PhotoMetadata.read` findet im Original Ort und Zeit, im Ergebnis beides nicht), `testFullIsTheSameFile` (Bytes gleich, Maße nach der Drehung), `testTransparencyBecomesWhite`, `testATextFileIsNoPicture`, `testReadsAFileWithoutExtension`.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux:** Texte und Tests wie in Meilenstein 2 in einer Wegwerf-Umgebung laufen lassen; `PictureFile` (ImageIO, UIKit) nur parsen, im Bericht so benennen.
- [ ] **Step 4: Commit** „Words, sizes and picture files for attachments in Trail“.

### Task 4: Controller – senden, laden, ansehen, übernehmen

**Files:**
- Create: `Messages/SendToController.swift`, `Sync/SyncGrace.swift`
- Modify: `Messages/MessagesController.swift`, `Messages/MessageFakes.swift`, `Sync/SyncController.swift`, `AppStart.swift`
- Test: `MessagesControllerTests.swift`, `SendToControllerTests.swift`, `SyncGraceTests.swift`

**Interfaces:**
- Consumes: Aufgaben 2 und 3, `BackgroundTime` aus `Transfer/LocalNetworkCheck.swift`.
- Produces:
  - `enum MessageAttachment: Equatable { case picture(URL); case point(PointInput); case route(String); case tour(String, withMedia: Bool) }`.
  - `MessageCalls` bekommt `attach: (String, MessageAttachment, String) throws -> UInt32` (Empfänger, Anhang, Text; zurück `left_out`; ein Bild wird hier mit dem Schalter vorbereitet und die Arbeitsdatei danach gelöscht, auch bei einem Fehler), `file: (String) -> URL?`, `fetch: (String, Bool) throws -> Void`, `tour: (String) throws -> TourPreviewInfo`, `route: (String) throws -> PlanResult`, `takeOver: (String) throws -> TakenOverInfo`; `textOk: (String, Bool) -> Bool`.
  - `MessagesController`:
    - `attach(_ list: [MessageAttachment], done: @escaping (_ notSent: [MessageAttachment]) -> Void)`: der Reihe nach, der Entwurf geht mit dem **ersten** und ist danach leer; beim ersten Fehler hört es auf, `message` nennt ihn, `notSent` enthält den gescheiterten und alle folgenden; scheitert schon der erste, steht der Entwurf wieder da. `@Published private(set) var attaching: Bool`; währenddessen tut ein zweiter Aufruf nichts. `left_out > 0` → `message = MessageTexts.leftOut(…)`.
    - `enum Wish { case look, take }`, `look(_ id: String)`, `take(_ id: String)`: Datei `here` → gleich; `not_fetched` oder bei fremden `failed` → `fetch(id, false)`, Wunsch merken, und nach dem Lesen, das `here` zeigt, genau einmal ausführen. `@Published private(set) var wishes: [String: Wish]` (die Karte zeigt dafür „Wird geladen …“). Ein Wunsch endet ohne Wirkung, wenn die Datei scheitert (Text an der Karte), die Nachricht weg ist, das Gespräch geschlossen wird oder das Konto wechselt.
    - `@Published var showing: MessageLook?`, `struct MessageLook: Identifiable { let message: MessageInfo; let content: Content }`, `enum Content { case point, route(PlanResult), tour(TourPreviewInfo) }`.
    - `take` ruft nach Erfolg `onTaken: ((TakenOverInfo) -> Void)?`; bei `existed && added == 0 && missing > 0` `message` = „Es war nichts Neues dabei.“.
    - `loadNow(_ id: String)` = `fetch(id, true)`, danach neu lesen; `fetchImage(_ id: String)` = `fetch(id, false)`.
    - `settled()` liest auch neu, wenn eine eigene Nachricht `filesWaiting > 0` hat.
  - `SendToController` (`@MainActor`, `ObservableObject`, eines je Blatt): `struct SendWhat: Identifiable { let id: UUID; let attachment: MessageAttachment; let title: String; let facts: String }`; `init(what: SendWhat, calls: MessageCalls)`; `@Published` `contacts` (nur gelistete; einer allein ist schon gewählt), `signedIn`, `peer: String?`, `text`, `withMedia = true`, `phase: Phase` (`.editing`, `.sending`, `.sent(name: String, leftOut: UInt32)`, `.failed(String)`); `canSend: Bool`, `load()`, `send()`. Nach einem Fehler stehen Person und Text noch da.
  - `SyncGrace` (`@MainActor`, rein über Closures): `init(background: BackgroundTime, pending: @escaping () -> Bool, pause: @escaping () -> Void)`, `entered()`, `settled()`, `left()`. Beim Wechsel in den Hintergrund: Ist nichts offen, sofort `pause()`. Sonst Hintergrundzeit nehmen und erst pausieren, wenn bei `settled()` nichts mehr offen ist oder iOS die Zeit beendet; jede Zeit wird genau einmal zurückgegeben. `left()` (App wieder vorn) beendet sie ohne Pause. `SyncController` nutzt es mit `pending = { (try? core.accountUnsynced().messages) ?? 0 > 0 }`; `settled()` wird aus `told` gerufen.
  - `MessageFakes`: Startschalter `-messageAttachmentFakes` (schließt `-messageFakes` ein) mit einem zweiten Gespräch mit `lea`: Bild (hoch, Datei aus `MediaFakes.jpeg`), Punkt „Hütte“, Route `not_fetched`, die nach einem `fetch` beim übernächsten Lesen `here` ist, Tour mit 6 Teilen, davon 3 hier. Das Gespräch mit `kim` und die vorhandenen Tests bleiben, wie sie sind.

- [ ] **Step 1: Tests schreiben:**
  - Senden: `testAttachSendsTextWithTheFirst`, `testAttachStopsAtTheFirstFailure` (drei Bilder, das zweite scheitert → gesendet 1, `notSent.count == 2`), `testAttachRestoresTheDraft`, `testASecondAttachWhileSendingDoesNothing`, `testLeftOutIsSaid`.
  - Laden: `testLookFetchesFirstAndOpensOnce` (auch nach zwei weiteren Lesungen nur einmal), `testAWishEndsWithTheChat`, `…WithTheMessage`, `…WithTheAccount`, `…WhenTheFileFails`; `testTakeFetchesFirst`; `testNothingNewIsSaid`; `testLoadNowForces`.
  - `testSettledReadsWhileFilesWait`.
  - `SendToControllerTests`: `testOneContactIsChosen`, `testUnlistedContactsAreLeftOut`, `testSignedOut`, `testSendsOnceWithTextAndMedia`, `testAFailureKeepsPersonAndText`, `testTooLongATextLocksSending`.
  - `SyncGraceTests`: `testPausesAtOnceWithNothingPending`, `testWaitsUntilTheFilesAreUp`, `testPausesWhenTheTimeIsUp`, `testComingBackEndsTheTimeWithoutAPause`, `testTheTimeIsGivenBackOnce`.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux** wie in Meilenstein 2 (gegen die echte Anbindung, XCTest von Linux; `PictureFile` und `MediaFakes` als Attrappe), dazu die Probe, dass jeder Test scheitert, wenn seine Regel ausgebaut wird.
- [ ] **Step 4: Commit** „Send, fetch and take over attachments in Trail's controllers“.

### Task 5: Anhänge im Gespräch, Kartenseite

**Files:**
- Create: `design/mockups/trail-attachments.html`; `Messages/AttachmentViews.swift`, `MessageMapPage.swift`, `PicturePages.swift`, `ChoicePage.swift`; `AttachmentsUITests.swift`
- Modify: `Messages/ChatPage.swift`, `MessagesPages.swift`, `MessagesEntry.swift`, `Location/LocationService.swift` (neuer `LocationDemand.place`), `AppStart.swift`

**Interfaces:**
- Consumes: Aufgaben 3 und 4; `MapStyle.url`, `CameraSource`, `ImagePicking`, `PermissionAsking`, `LocationService`.
- Produces (Kennungen fest):
  - **Bild:** Vorschaubild im Rahmen von `imageBox`, der vor dem Laden feststeht (`message-image-N`); über einen `NSCache` und `PictureFile.image(at:maxPixel: 800)`, nie auf dem Hauptthread. Antippen öffnet es groß (`message-image-full`, schwarzer Grund, Aufziehen zum Vergrößern, „Schließen“). Sonst die Worte von `fileState`, bei fremden `failed` und `not_fetched` „Laden“ (`message-fetch-N`).
  - **Karte** für Punkt, Route, Tour (`message-attachment-N`): Zeichen, Titel, Angaben, Zustand; darunter Knöpfe. Punkt: „Auf Karte“ (`message-look-N`), „Route hierher“ (`message-route-here-N`). Route und Tour: „Ansehen“ (`message-look-N`), bei fremden „Übernehmen“ (`message-take-N`). Übernommen: `takenState`, „Öffnen“ (`message-reveal-N`), bei `canAdd > 0` „Ergänzen“ (`message-take-N`). Bei `partsHere < parts` eines fremden Anhangs `partsState`, und wenn Fotos auf WLAN warten „Jetzt laden“ (`message-load-N`). Unbekannt: „Anhang“ mit „Diese Version von Trail kann ihn nicht zeigen.“. Unter eigenen Nachrichten `uploading`. Text steht unter dem Anhang in derselben Blase. Langes Drücken bleibt „Bei mir löschen“.
  - **„+“** links neben dem Feld (`messages-plus`): „Kamera“, „Bilder …“, „Mein Standort“, „Punkt von der Karte“, „Tour …“, „Route …“ (`messages-plus-camera|images|here|point|tour|route`). Gesperrt, solange `attaching`.
  - **`PictureConfirm`**: nach Kamera (schließt nach dem ersten Bild) und Auswahl (höchstens 10; mehr → die ersten 10 und ein Hinweis) zeigt sie die Bilder, „Dein Text geht mit: „…““, „Senden“ (`picture-send`) und „Abbrechen“. Sie schließt erst, wenn alles gesendet ist; was scheiterte, bleibt stehen. Kamerabilder bekommen **keinen** Ort und gehen weder in „Fotos“ noch in eine laufende Aufzeichnung.
  - **`MessageMapPage`** als `fullScreenCover` (im Blatt würde das Ziehen der Karte das Blatt schließen) mit einer eigenen `MLNMapView`, demselben Stil wie die Hauptkarte und dem eigenen Standort als Punkt, wenn er bekannt ist:
    - *Ansehen:* Linie bzw. Beine in ihren Farben, Fotos und Notizen als kleine Punkte, Nadel beim Kartenpunkt, Ausschnitt passend; oben „‹ Anna“ (`message-map-back`) und `previewTitle`, unten „Übernehmen“/„Öffnen“ bzw. „Route hierher“. Zurück steht das Gespräch an derselben Stelle.
    - *Wählen:* feste Nadel in der Mitte (`point-pin`), die Karte wird darunter verschoben; unten „Name des Punkts“ (`point-name`, voreingestellt „Kartenpunkt“, bei „Mein Standort“ „Mein Standort“) und „Senden“ (`point-send`). Beginn: Mitte der Hauptkarte bzw. eigener Standort. „Mein Standort“ fordert die Ortung an (`LocationDemand.place`), wartet bis zu 15 s auf eine höchstens 60 s alte Position, sonst „Dein Standort ist nicht bekannt.“; beim Schließen wird die Ortung wieder freigegeben. Gesendet wird immer, was unter der Nadel steht.
  - **`ChoicePage`** für „Tour …“/„Route …“: eigene Einträge mit Suchfeld (`choice-search`, `choice-N`), leere Texte wie Base; bei Touren Schalter „mit Fotos und Notizen“ (`choice-media`, an); „Senden“ (`choice-send`). Eine Tour, deren Punkte nicht hier sind, meldet „Dazu fehlt noch eine Datei auf diesem iPhone.“.
  - Nach außen: `MessagesPresenter` bekommt `openTour: (String) -> Void`, `openRoute: (String) -> Void`, `routeHere: (CLLocationCoordinate2D) -> Void`; die Seiten schließen zuerst, dann wird gerufen (wie bei „Zum Konto“). Verdrahtet in Aufgabe 6.

- [ ] **Step 1: Mockup und Halt.** `design/mockups/trail-attachments.html` wie `trail-messages.html` (Tokens, hell und dunkel): (a) Gespräch mit Bild hoch und quer, Punkt, Route, Tour neu, Tour halb geladen, Tour übernommen, eigenes Bild beim Übertragen; (b) „+“-Menü; (c) Bilder bestätigen; (d) Karte beim Ansehen; (e) Karte beim Wählen; (f) Auswahl einer Tour; (g) Blatt „Senden an …“ und (h) seine Einstiege an Tour, Route, Suchtreffer, Karte nach langem Druck, großem Foto; (i) Herkunft und Schalter in der Tour (g–i gehören zu Aufgabe 6). Bilder erzeugen (headless Chromium). **Anhalten und dem Nutzer zeigen**; erst nach seinem Okay weiter. Änderungswünsche zuerst im Mockup.
- [ ] **Step 2: UI-Tests schreiben** (`AttachmentsUITests`, `-messageAttachmentFakes -media-fakes`): `testLooksAtWhatCame` (Bild groß und zu; Punkt auf der Karte und zurück; Route: „Ansehen“ lädt erst und öffnet dann), `testTakesATourOver` (danach „Übernommen – 3 Fotos oder Notizen fehlen noch“), `testSendsPictures` (Auswahl → bestätigen → Blase mit Bild), `testSendsACameraPicture`, `testSendsAPoint`, `testChoosesATour` (leere App → „Du hast noch keine Touren.“).
- [ ] **Step 3: Umsetzen.** Die Attrappen für „Übernehmen“ ändern nur das Gespräch, keine echten Touren.
- [ ] **Step 4: Prüfen unter Linux:** `swiftc -parse` über alle Swift-Dateien; jede Kennung der UI-Tests und dieses Plans kommt im Code vor; reine Teile herausgelöst typgeprüft.
- [ ] **Step 5: Commit** „Show and send attachments in Trail“.

### Task 6: „Senden an …“, Öffnen, Herkunft, Schalter

**Files:**
- Create: `Messages/SendToSheet.swift`
- Modify: `Sheet/SheetModel.swift`, `Sheet/TrailSheet.swift`, `Sheet/SheetTabs.swift`, `Recording/TrackDetailView.swift`, `Recording/TracksList.swift`, `Plan/RoutesList.swift`, `Plan/RouteLayers.swift`, `Plan/PlanController.swift`, `Search/ResultCard.swift`, `Map/MapScreen.swift`, `Media/PhotoViewer.swift`, `Media/MediaController.swift`, `Account/AccountView.swift`, `Sync/SyncController.swift`, `ZeroGridTrailApp.swift`
- Test: `SheetLayoutTests.swift`, `RouteHereFlowTests.swift`, `AttachmentsUITests.swift`

**Interfaces:**
- Consumes: Aufgaben 2, 4, 5.
- Produces:
  - `SendToSheet(what: SendWhat, calls: MessageCalls)` (`send-to`): was gesendet wird, Kontakte (`send-to-contact-N`), Text (`send-to-text`), bei Touren „mit Fotos und Notizen“ (`send-to-media`), „Senden“ (`send-to-go`). Nach Erfolg steht dort „An Anna gesendet“ und das Blatt schließt nach 1,2 s; mit ausgelassenen Fotos bleibt es bis „Fertig“ stehen. Abgemeldet oder ohne Kontakte die Texte aus „Nachrichten“.
  - `SheetModel.sendTo: SendWhat?`, gezeigt von `TrailSheet` (die Karte zeigt selbst nie ein zweites Blatt); `PhotoViewer` zeigt sein eigenes. Ein Kontowechsel setzt `sendTo = nil`.
  - Einstiege: Tour-Ansicht unter „An Base senden“ (`track-send-to`, gesperrt, solange die Punkte fehlen); Zeile einer Route (`route-send-to-N`, immer der gespeicherte Stand); Suchtreffer (`search-send-to`, Name und Ort des Treffers); Karte eines Kartenpunkts (`point-send-to`); großes Foto einer Tour (`photo-send-to`).
  - **Langer Druck auf die Karte** (0,5 s, Erschütterung): `RouteOverlay.onLongPress: ((CLLocationCoordinate2D) -> Void)?` → `RouteHereFlow.offer(at)`; also die vorhandene Karte „Punkt auf der Karte“ mit „Route hierher“, „Hierher führen“ und neu „Punkt senden an …“. Gilt in beiden Kartenarten, nicht auf einem Wegpunkt (dort zieht man ihn), nicht bei offener Suche; der Finger setzt danach keinen Wegpunkt.
  - Öffnen aus dem Gespräch: `openTour` → `tracks.open(id:)`; `openRoute` → `sheet.open(.routes)` mit aufgeklappter Zeile (`SheetModel.revealRoute: String?`, einmal verbraucht) – die geplante Route bleibt; `routeHere` → Suche schließen, Blatt nach unten, Karte auf den Punkt, `offer(at)`.
  - Nach dem Übernehmen (`onTaken`): Touren, Routen und Statistik neu lesen.
  - Tour-Ansicht: „Übernommen von Anna“ (`track-origin`) und Schalter „Zählt in meiner Statistik“ (`track-counts`), nur bei übernommenen; danach `stats.toursChanged()`. Route: „Übernommen von Anna“ in der Zeile mit Profil und Strecke.
  - „Konto“: Schalter „Bilder in voller Auflösung senden“ (`messages-full-pictures`) mit Bases Hinweis darunter.

- [ ] **Step 1: Tests schreiben:** `RouteHereFlowTests.testALongPressOffersThePlace` (`placed == false`, kein Wegpunkt); `SheetLayoutTests.testRevealRouteIsUsedOnce`; UI: `testSendsAPlaceFromTheMap` (langer Druck → „Punkt senden an …“ → Kim → „An Kim gesendet“), `testSendsARoute`, `testFullPicturesSwitchIsKept`.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux** wie in Aufgabe 5.
- [ ] **Step 4: Commit** „Send tours, routes, places and photos from where they are in Trail“.

### Task 7: Doku, Übergabe an den Mac, Gesamtprüfung

**Files:**
- Create: `docs/superpowers/plans/2026-12-13-uebergabe-nachrichten-anhaenge-trail-mac.md`
- Modify: `README.md`, `PLAN.md`, die Spec (Abschnitt „Beim Bauen von Meilenstein 3b ergänzt“; Punkte 8 und 9 von 3a sind damit überholt)

- [ ] **Step 1: Übergabe schreiben**, Aufbau wie die von Meilenstein 2:
  - Vorbereitung: Die Datenbank des iPhones geht von Schema 15 auf **16** (kein Zurück auf einen älteren Build), Abgleich-Stufe **6** (die erste Runde holt einmal alles neu, auch die bisher übersprungenen Nachrichten mit Anhang). Der Server muss `"attachments":true` melden; er und Sky ändern sich nicht. **Base neu bauen** (Aufgabe 1). Zuerst `build-core.sh`, dann `xcodegen generate`, die neuen Tests einzeln, dann alle.
  - Was unter Linux geprüft wurde und was nicht, nach Dateien; worauf der erste Build am ehesten stößt (`PictureFile`, die zweite `MLNMapView`, Blatt im `fullScreenCover`, der lange Druck neben dem Ziehen der Wegpunkte).
  - Prüfliste (iPhone mit `alex`, Simulator mit `kim`, Base daneben), Ergebnis in `2026-12-13-ergebnis-nachrichten-anhaenge-trail-mac.md`: Update, alte Anhänge erscheinen; Bild quer, hoch, HEIC, aus der Kamera, mehrere, in voller Auflösung, in beide Richtungen und nach Base; am Rechner prüfen, dass ein verkleinertes Bild keinen Ort trägt und eines in voller Auflösung schon; **Bild senden und sofort sperren**; Flugmodus; Punkt, „Mein Standort“, „Route hierher“; Route und Tour hin und zurück, mit und ohne Fotos; Tour über Mobilfunk mit „Jetzt laden“ und „Ergänzen“; eine Tour mit vielen Fotos, währenddessen kommt Text weiter an; übernehmen, umbenennen, in Base und Trail gleiche Herkunft; Statistik vor und nach dem Schalter; ein gelöschtes Foto kommt durch „Ergänzen“ nicht zurück; übernommene Tour mit „An Base senden“ an ein Base ohne Konto → Herkunft steht dort; Absender löscht gleich nach dem Senden; **Aufzeichnung und Führung laufen**, während man ansieht, wählt und übernimmt; langer Druck gegen Ziehen eines Wegpunkts und Doppeltipp; Kontowechsel bei offener Kartenseite; hell, dunkel, kleines iPhone; Speicher bei einem Panorama.
  - Keine echten Namen, Adressen oder Schlüssel.
- [ ] **Step 2: README, PLAN.md und Spec** nachziehen.
- [ ] **Step 3: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `node --test apps/base/ui/tests/*.test.mjs`; `pnpm typecheck`, `pnpm build`; Selbsttests `OUTDOOR_SELFTEST_MESSAGES`, `…_SYNC`, `…_STATS` je mit `=1`; `swiftc -parse` über alle Swift-Dateien; die Linux-Läufe der Swift-Tests.
- [ ] **Step 4: Commit** „Document attachments in Trail and hand them over to the Mac“. Danach anhalten und dem Nutzer zeigen.

## Festlegungen von Claude zum Gegenlesen

Über die Spec hinaus beim Planen entschieden:

1. „Ansehen“ und „Punkt wählen“ bekommen eine eigene Kartenseite statt der Hauptkarte. So bleiben Aufzeichnung, Führung und geplante Route unberührt.
2. Kamera- und ausgewählte Bilder zeigt Trail vor dem Senden noch einmal, weil sich Gesendetes beim anderen nicht zurückholen lässt. Höchstens 10 auf einmal, jedes wird eine eigene Nachricht.
3. Bilder, die man im Gespräch aufnimmt, landen nicht in „Fotos“ und nicht in einer laufenden Aufzeichnung und tragen keinen Ort.
4. „Mein Standort“ öffnet die Karte mit der Nadel am eigenen Ort; gesendet wird erst mit „Senden“.
5. „Route hierher“ im Gespräch öffnet die vorhandene Karte des Punkts mit allen Möglichkeiten, statt sofort zu planen.
6. Langer Druck auf die Karte ist in Trail neu und bietet neben „Punkt senden an …“ auch „Route hierher“ und „Hierher führen“.
7. Punkte und Pläne lädt Trail erst bei „Ansehen“ oder „Übernehmen“ und macht danach von selbst weiter.
8. Nach dem Verlassen der App sendet Trail in der kurzen Zeit weiter, die iOS gewährt (etwa eine halbe Minute). Große Bilder und Touren brauchen die geöffnete App.
9. Base ändert sich mit: Was einer übernommenen Tour fehlt, sagt der Kern, also jedes Gerät gleich. Bisher merkte es sich nur der Rechner, auf dem übernommen wurde. Ein Gerät, das von einem früher gelöschten Foto nie erfahren hat, kann dafür „Ergänzen“ anbieten und es zurückholen.
10. Das direkte Tourpaket von Trail an Base nennt jetzt die Herkunft. Hat Base die Tour schon, bleibt dort alles, wie es ist.
