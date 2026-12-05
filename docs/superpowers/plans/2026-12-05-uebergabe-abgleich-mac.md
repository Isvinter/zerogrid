# Übergabe Abgleich der Touren in Trail an den Mac (Task 13, Ende Meilenstein 2)

Stand: 2026-12-05 · Branch `feature/tour-sync` (von `main`) · Plan
`docs/superpowers/plans/2026-12-05-touren-abgleich-meilenstein-2.md` · Entwurf
`docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md`

Meilenstein 2 ist erst fertig, wenn ein echtes iPhone mit Base über den Server abgeglichen hat
und die Prüfliste unten durch ist. Gemerged wird erst danach.

## Vor dem ersten Abgleich lesen

- **Offen, vor dem ersten Abgleich echter Daten zu entscheiden:** Eine direkt an Base gesendete Tour liegt dort als Kopie mit gerundeten Punkten (ohne Genauigkeit und Tempo je Punkt) und gilt als später; beim ersten Abgleich ersetzt sie die Originalpunkte auf dem iPhone. Bis das entschieden und gebaut ist, nur mit Wegwerf-Daten abgleichen.
- **Erst mit Wegwerf-Daten testen.** Den ganzen Gerätetest mit einer Kopie des Datenordners von
  Base, einem iPhone oder Simulator, dessen Daten sich ändern dürfen, und einem Testserver mit
  einem Wegwerf-Ordner `data` machen. Erst danach mit den echten Daten anmelden.
- **Der erste Abgleich lädt alle Touren und Fotos des Kontos hoch.** Sobald ein Gerät mit diesem
  Build angemeldet ist, gehen alle Touren des Kontos mit allen Fotos und Sprachnotizen auf den
  Server (vom iPhone nur im WLAN, solange der Schalter für Mobilfunk aus ist). Vorher prüfen, ob
  auf dem Laufwerk des Servers genug Platz frei ist.
- **Der Ordner `data` des Testservers wird auf Schema 2 gehoben.** Das neue Serverprogramm hebt
  einen Ordner `data` aus Meilenstein 1 beim ersten Start auf Schema 2 (Nutzer, Geräte und Codes
  bleiben). Ein älteres Serverprogramm startet danach auf diesem Ordner nicht mehr („database
  schema 2 is newer than this program knows“). **Vorher den Ordner `data` sichern.**
- **„Vom iPhone löschen“ löscht wirklich.** Beim Abmelden mit „Vom iPhone löschen“ gehen alle
  Touren, Fotos, Notizen und Routen des Kontos vom iPhone; was am Server liegt, bleibt dort und
  kommt nach der nächsten Anmeldung wieder. Routen werden noch nicht abgeglichen und sind dann weg.

### Erster Abgleich vorhandener Daten

Touren, die schon vor der Anmeldung auf iPhone und Base lagen (direkt gesendet):

- Löschungen von vor dem ersten Abgleich werden nicht übertragen; was auf einem anderen Gerät noch liegt, kommt zurück.
- Fotos, die schon auf beiden Geräten liegen, werden nicht neu übertragen.
- **Offen, vor dem ersten Abgleich echter Daten zu entscheiden:** Eine direkt an Base gesendete Tour liegt dort als Kopie mit gerundeten Punkten (ohne Genauigkeit und Tempo je Punkt) und gilt als später; beim ersten Abgleich ersetzt sie die Originalpunkte auf dem iPhone. Bis das entschieden und gebaut ist, nur mit Wegwerf-Daten abgleichen.

## Was unter Linux nicht geprüft werden konnte

- **Swift wurde nie für iOS kompiliert.** Unter Linux gab es nur Ersatzprüfungen (Swift 6.4.2 für
  Linux, ohne SwiftUI, UIKit, Combine und Network):
  - Die Bindings wurden mit `uniffi-bindgen` aus dem Debug-Build von `core-ffi` für Linux erzeugt
    (`cargo build -p core-ffi`, dann `cargo run -p core-ffi --features bindgen --bin
    uniffi-bindgen -- generate --library target/debug/liboutdoor_core.a --language swift`, gleiche
    uniffi-Version wie am Mac). Die Bindings selbst bestehen `swiftc -typecheck` (mit einer
    Modul-Datei für den C-Teil ohne `use "Darwin"`). Die Namen in der Tabelle unten stammen daraus.
  - `Core/CoreHost.swift`, `Sync/SyncController.swift` und `Account/AccountController.swift`
    wurden zusammen mit den Bindings mit `swiftc -typecheck -swift-version 5
    -strict-concurrency=complete` geprüft: ohne Fehler und ohne Warnungen. Dafür standen kleine
    Ersatz-Module bereit: `Combine` (`ObservableObject`, `@Published`, `AnyPublisher`,
    `PassthroughSubject`, `AnyCancellable`), `Network` (`NWPathMonitor`, `NWPath` mit `status` und
    `isExpensive`, `pathUpdateHandler` als `@Sendable`-Closure wie im SDK) und `os` (`Logger`).
  - Der Teil `TracksController` aus `Recording/TracksList.swift` (ohne die Ansicht darunter) wurde
    ebenso geprüft, mit Ersatz für `TrackOverlay`, `SectionRef`, `MediaController.newFileURL`,
    `LibraryImport`, Spracherkennung und Berechtigungen: ohne Fehler; die einzige Warnung („immutable
    value 'section' was never used“ in `select`) steht in einer Zeile, die dieser Task nicht
    geändert hat.
  - Die deutschen Texte (`SyncTexts`: Stand, was noch zu tun ist, „warten auf WLAN“, Warnung vor
    dem Löschen, „vor 5 Minuten“ usw.) wurden unter Linux übersetzt und mit 22 Beispielen
    ausgeführt, Einzahl und Mehrzahl, Teile mit 0: alle wie erwartet.
  - Alle geänderten Dateien, auch `AccountView.swift`, `TracksList.swift` (Ansicht),
    `TrackDetailView.swift`, `MediaList.swift`, `PhotoViewer.swift`, `TransferViews.swift`,
    `PlanSheet.swift`, `MapScreen.swift`, `ZeroGridTrailApp.swift` und die zwei Testdateien,
    brauchen SwiftUI/UIKit/XCTest-Fakes und wurden nur mit `swiftc -parse` auf Syntax geprüft.

  **Ein Compilerfehler ist trotzdem wahrscheinlich, in dieser Reihenfolge:**
  1. **`Core/CoreHost.swift`, die zwei neuen Methoden von `CoreListener`** (`onSync(status:)`,
     `onToursChanged(tracks:)`): geprüft gegen die unter Linux erzeugten Bindings; weichen die
     Bindings vom Mac ab, zuerst hier. Ebenso die zwei neuen Felder aus der letzten Korrekturrunde:
     `SyncInfo.problems` (in `SyncTexts.backlog`) und `TrackView.pointsHere` (in
     `TracksController.pointsMissing`).
  2. **`Sync/SyncController.swift`, `NWPathMonitor`:** `pathUpdateHandler` mit `[weak self]`, darin
     `DispatchQueue.main.async { [weak self] in MainActor.assumeIsolated { … } }`, jetzt mit zwei
     Werten (`networkChanged(unmetered:connected:)`). Nur gegen den Ersatz geprüft, nicht gegen
     das echte `Network`.
  3. `Account/AccountView.swift`: `.confirmationDialog(_:isPresented:titleVisibility:presenting:)`
     (der `message`-Teil gibt jetzt immer `Text(question.warning)` zurück), `.alert(_:isPresented:presenting:)`,
     `.onDisappear`, `TimelineView(.periodic(…))` und `Toggle` in `SyncSection`.
     `Account/AccountController.swift`: `Task { @MainActor [weak self] in … }` in `answerSignOut`.
  4. `Media/MediaList.swift`: die neue Ansicht `PendingFile` (ein `switch` in `body`) und
     `.background(Color(.secondarySystemFill), in: RoundedRectangle(…))` an ihr.
  5. `ZeroGridTrailApp.swift`: das Tupel in `Phase.ready` hat jetzt 12 Teile;
     `MapScreen`, `PlanSheet`, `TrackDetailView`, `MediaList` und `RecordingSectionCard` bekommen
     den neuen Parameter `sync`.
- **`cargo check` für die iOS-Ziele lief in diesem ganzen Meilenstein nicht** (kein C-Cross-Compiler
  für `ring` unter Linux). Die Änderungen in `core-app`, `core-storage`, `core-sync` und `core-ffi`
  werden mit `scripts/build-core.sh` am Mac zum ersten Mal für iOS übersetzt.
- **Laufzeit:** Ob der zweite Dialog vor „Vom iPhone löschen“ zuverlässig erscheint, nachdem sich
  der erste geschlossen hat, zeigt erst das Gerät (Prüfliste, Schritt 10). Er wird jetzt eine
  Runde der Hauptschleife später gesetzt, nicht im selben Schritt, in dem sich der erste schließt;
  eine unbeantwortete zweite Frage wird beim Verlassen der Seite und beim Wechsel des Kontos
  verworfen.

## Was neu ist

### Swift (neu und geändert)

- **Neu `Sync/SyncController.swift`:** `SyncController` hält den Stand des Abgleichs (`SyncInfo`)
  und den Schalter für Mobilfunk, beobachtet das Netz mit `NWPathMonitor` (`unmetered =
  path.status == .satisfied && !path.isExpensive`) und meldet jede Änderung mit
  `syncSetUnmetered`. **Kein Abgleich, bevor das Netz bekannt ist:** `syncResume(unmetered:)` wird
  erst gerufen, wenn die App im Vordergrund ist und das Netz einmal gemeldet wurde;
  `scenePhase == .background` ruft `syncPause()`. Die Meldungen des Kerns (`onSync`,
  `onToursChanged`) kommen über `CoreHost` auf dem Hauptthread an, nie im Aufruf des Kerns selbst.
  `SyncTexts`: alle deutschen Texte wie in Base, „iPhone“ statt „Rechner“, Einzahl bei 1.
- **`Core/CoreHost.swift`:** die zwei neuen Methoden des Listeners; beide reichen nur mit
  `DispatchQueue.main.async` weiter.
- **`Account/AccountController.swift`, `AccountView.swift`:** Angemeldet zeigt „Konto“ unter Name
  und Server den Stand („✓ abgeglichen vor 5 Minuten“, „Abgleich läuft …“, „Server nicht
  erreichbar – nächster Versuch von selbst“ …), darunter was noch zu tun ist und „… warten auf
  WLAN“, „Jetzt abgleichen“, den Schalter „Fotos und Sprachnotizen auch über Mobilfunk übertragen“
  (aus) und „Abmelden“. „Abmelden“ liest zuerst, was noch nicht am Server ist, und fragt „Sollen
  deine Touren auf diesem iPhone bleiben?“ mit „Behalten“, „Vom iPhone löschen“, „Abbrechen“.
  Fehlt etwas am Server, steht der Satz „Noch nicht am Server: … Das geht dabei verloren.“ im
  Dialog, und „Vom iPhone löschen“ fragt ein zweites Mal („Wirklich vom iPhone löschen?“). Der
  Hinweis bei einem anderen Konto lautet jetzt „… Um ein anderes Konto anzumelden, zuerst dieses
  abmelden und die Touren vom iPhone löschen.“; deshalb gibt es „Abmelden“ auch bei „Nicht mehr
  mit dem Server verbunden“.
- **`Recording/TracksList.swift`:** In der Liste je Tour das Zeichen (`checkmark.icloud` „Am
  Server“, `arrow.up.circle` „Wird hochgeladen“, `icloud.and.arrow.down` „Dateien noch nicht
  vollständig“, `exclamationmark.icloud` „Abgleich fehlgeschlagen – siehe Konto“) neben dem
  Zeichen für Base; ohne Konto und bei Flügen keines. Die Liste liest sich nach jeder Runde neu.
  Öffnen einer Tour ruft `syncFetchTrack(id:)`. Fehlt noch der Track, gibt es keine GPX-Datei zum
  Teilen.
- **Neu lesen nach `onToursChanged`, ohne Getipptes zu verlieren:** wie nach einer eigenen
  Änderung (`mediaChanged`) wird nur `selected` neu gelesen. Der Name im Dialog „Track umbenennen“
  steht im `@State` der Ansicht, der Text einer Notiz im Blatt „Notiz“ (`NoteEditor`, eigener
  `@State`); beide bleiben, weil die Ansicht dieselbe bleibt. Die Karte wird nur neu eingepasst,
  wenn sich die Punkte geändert haben (der Track ist angekommen); sonst bleiben Ausschnitt und
  gewählter Abschnitt. Wurde die offene Tour anderswo gelöscht, schließt sie sich mit „Diese Tour
  wurde auf einem anderen Gerät gelöscht.“
- **`Recording/TrackDetailView.swift`, `Transfer/TransferViews.swift`:** Eine Tour des Kontos ohne
  Punkte zeigt „Track wird geholt …“ (statt einer Linie auf der Karte); „Tour exportieren“ und
  „An Base senden“ sind so lange ausgegraut.
- **`Media/MediaList.swift`:** Ein Foto, dessen Datei nicht hier ist, zeigt statt des Bilds einen
  Fortschrittskreis (wird geholt), „Jetzt laden“ (im Mobilfunk mit Schalter aus; holt es sofort
  über `syncFetchMedia`), „Foto noch nicht hochgeladen“ oder „Datei fehlt auf diesem iPhone“; die
  große Ansicht öffnet für sie nicht. Bei Sprachnotizen steht dasselbe unter dem Text („Sprachnotiz
  noch nicht hochgeladen“); der Text ist immer lesbar, Abspielen und „In Text umwandeln“ gibt es
  erst mit der Datei.
- **`Media/PhotoViewer.swift`:** Ein Foto, dessen Datei sich nicht lesen lässt, zeigt „Datei fehlt
  auf diesem iPhone“ statt eines endlosen Fortschrittskreises.
- **Letzte Korrekturrunde:** „Konto“ nennt unter dem Stand auch „1 Eintrag mit Problem – „Jetzt
  abgleichen“ versucht es erneut“ (bzw. „3 Einträge …“, aus `SyncInfo.problems`). „Jetzt laden“
  erscheint nur, wenn überhaupt ein Netz da ist; nach dem Ende einer Runde ist es wieder
  antippbar, falls das Holen fehlschlug. Ob der Track einer Tour fehlt, sagt der Kern
  (`TrackView.pointsHere`); eine abgeglichene Tour ganz ohne Punkte zeigt nicht mehr für immer
  „Track wird geholt …“. Öffnen einer Tour (`syncFetchTrack`) versucht fehlgeschlagene Dateien
  der Tour erneut.
- **`ZeroGridTrailApp.swift`, `Map/MapScreen.swift`, `Plan/PlanSheet.swift`:** legen den
  `SyncController` an und reichen ihn durch.
- **Tests:** `MediaControllerTests.swift` (`fileState: "here"`) und `TransferControllerTests.swift`
  (`sync: ""`) an die neuen Felder angepasst. Neue Swift-Tests gibt es nicht.

### Kern, Server, Base (unter Linux getestet)

Aufgaben 1 bis 12 dieses Meilensteins: Server mit Einträgen und Dateien (Schema 2), `core-sync`
(Client, Runde), `core-storage` (Migration 10), `core-app` (Läufer, Stand, Konto entfernen), Base
(Stand, Zeichen, „Dieses Konto von diesem Rechner entfernen“), `core-ffi` (Aufrufe für Trail).
`cargo test` für den ganzen Workspace besteht unter Linux.

### Namen in den Bindings

Nach `scripts/build-core.sh` muss `apps/trail/Generated/outdoor_core.swift` enthalten (so aus dem
Linux-Build erzeugt):

| Rust | Swift |
|---|---|
| `sync_status()` | `syncStatus() throws -> SyncInfo` |
| `sync_now()` | `syncNow()` |
| `sync_resume(unmetered)` | `syncResume(unmetered: Bool)` |
| `sync_pause()` | `syncPause()` |
| `sync_set_unmetered(unmetered)` | `syncSetUnmetered(unmetered: Bool)` |
| `sync_mobile_data()` | `syncMobileData() throws -> Bool` |
| `set_sync_mobile_data(on)` | `setSyncMobileData(on: Bool) throws` |
| `sync_fetch_track(id)` | `syncFetchTrack(id: String) throws` |
| `sync_fetch_media(id)` | `syncFetchMedia(id: String) throws` |
| `account_unsynced()` | `accountUnsynced() throws -> UnsyncedInfo` |
| `account_sign_out(keep_entries)` | `accountSignOut(keepEntries: Bool) throws` (bisher ohne Parameter) |
| `SyncInfo` | `phase`, `problem: String`, `lastOkMs: Int64?`, `entries`, `uploads`, `downloads`, `elsewhere`, `problems`, `heldBack: UInt64` |
| `TrackView.points_here` | `pointsHere: Bool`, letztes Feld (false, solange der Track einer abgeglichenen Tour noch nicht geholt ist) |
| `UnsyncedInfo` | `tours`, `media`, `routes: UInt64` |
| `TrackSummary.sync` | `sync: String` (`""`, `synced`, `waiting`, `incomplete`, `error`), letztes Feld |
| `MediaItem.file_state` | `fileState: String` (`here`, `fetching`, `on_demand`, `not_uploaded`, `missing`), letztes Feld |
| `CoreListener` | neu `onSync(status: SyncInfo)`, `onToursChanged(tracks: [String])` |

## Schritte auf dem Mac

1. **Branch holen, Kern bauen, Bindings neu erzeugen.** `git fetch`, `git checkout
   feature/tour-sync`. Zur Sicherheit `cargo test -p core-sync -p core-storage -p core-app -p
   core-ffi`. Dann in `apps/trail`: `scripts/build-core.sh && xcodegen generate` (nimmt den neuen
   Ordner `Sync/` ins Projekt). Scheitert `build-core.sh` an `core-sync`, `core-storage`, `ring`
   oder `rusqlite`: die Meldung wörtlich notieren.
2. **Bauen.** Swift-Fehler in den oben genannten Dateien beheben, jede Korrektur im Commit nennen.
3. **Tests.** `scripts/test.sh` ganz (Unit- und UI-Tests). Die vorhandenen müssen weiter bestehen;
   ohne Konto darf sich nichts geändert haben.
4. **Testserver mit Wegwerf-`data` starten.** Das Serverprogramm dieses Branches
   (`cargo build -p zerogrid-server`), `server.toml` mit `data` in einem Wegwerf-Ordner (oder einer
   Kopie des gesicherten `data`), `listen` auf der Heimnetz-Adresse des Macs, `public_url`
   entsprechend, wie im README, Abschnitte „ZeroGrid Server“ und „Abgleich“. Ein Nutzer, z. B.
   `zerogrid-server --config server.toml user add alex --display Alex`; Base (Kopie des
   Datenordners) und Trail melden sich als `alex` an.

## Prüfliste auf dem iPhone

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu
sehen war).

1. Ohne Konto arbeitet Trail wie bisher; keine Zeichen an den Touren.
   - Ergebnis:
2. Angemeldet, im WLAN: vorhandene Touren gehen von selbst hoch, die Zeichen werden zu „am Server“; Base zeigt sie mit Fotos.
   - „Konto“ zeigt dabei „Abgleich läuft …“ und „… Änderungen werden hochgeladen“ / „… Dateien
     werden hochgeladen“, danach „✓ abgeglichen gerade eben“.
   - Ergebnis:
3. Neue Tour mit Foto, Sprachnotiz und Textnotiz aufzeichnen und beenden → erscheint in Base, ohne dass in Trail etwas gedrückt wird.
   - Ergebnis:
4. In Base umbenennen und eine Notiz schreiben → erscheint in Trail nach „Jetzt abgleichen“ und von selbst beim nächsten Öffnen der App.
   - Auch: Ist die Tour in Trail offen, während das ankommt, und tippt man dort gerade einen neuen
     Namen („Umbenennen“) oder eine Notiz („Abschnitte bearbeiten“ → „Notiz“), bleibt der getippte
     Text stehen; nach „Umbenennen“ bzw. „Sichern“ gilt er.
   - Ergebnis:
5. In Base ein Foto zu einer Tour hinzufügen → in Trail erst beim Öffnen der Tour geholt.
   - Vor dem Öffnen trägt die Tour das Zeichen „Dateien noch nicht vollständig“; nach dem Öffnen
     steht kurz der Fortschrittskreis an der Stelle des Fotos, dann das Bild.
   - Ergebnis:
6. WLAN aus, Schalter aus: neue Tour mit Foto → Tour und Texte sind in Base, das Foto steht dort als „noch nicht hochgeladen“; Trail zeigt „1 Foto oder Sprachnotiz wartet auf WLAN“. Schalter an → das Foto kommt. (Braucht das VPN über Mobilfunk; sonst als „nicht geprüft“ eintragen.)
   - Bei mehreren: „2 Fotos und Sprachnotizen warten auf WLAN“.
   - Ergebnis:
7. WLAN aus, Schalter aus, Tour mit fremdem Foto öffnen → „Jetzt laden“ holt es.
   - Ergebnis:
8. Tour in Trail löschen → verschwindet in Base; Tour in Base löschen → verschwindet in Trail.
   - Ist die Tour in Trail dabei offen, schließt sie sich mit „Diese Tour wurde auf einem anderen
     Gerät gelöscht.“
   - Ergebnis:
9. App während eines großen Uploads in den Hintergrund und zurück → der Upload setzt fort, nichts doppelt.
   - Ergebnis:
10. Abmelden mit „Vom iPhone löschen“, dann wieder anmelden → das iPhone füllt sich von selbst (Liste, Tracks, Texte; Fotos beim Öffnen).
    - Vorher einmal mit einer Tour, die noch nicht am Server ist (z. B. im Flugmodus
      aufgezeichnet): Der Dialog nennt „Noch nicht am Server: 1 Tour, … Das geht dabei verloren.“,
      und „Vom iPhone löschen“ fragt ein zweites Mal. Dort „Abbrechen“: nichts ist gelöscht.
    - Einmal „Behalten“: „Nicht mehr mit dem Server verbunden“, die Touren bleiben.
    - Eine Tour, deren Track noch nicht geholt ist, zeigt „Track wird geholt …“; „Tour
      exportieren“ und „An Base senden“ sind solange ausgegraut.
    - Ergebnis:
11. Direktes Senden an Base geht weiter, und eine so gesendete Tour steht danach nicht doppelt in Base.
    - Ergebnis:
12. Aufzeichnen während eines Abgleichs: Die Aufzeichnung verliert keine Punkte (Linie auf der Karte lückenlos).
    - Ergebnis:
13. Tour mit Foto, die schon vor dem Anmelden auf iPhone und in Base lag: nach dem ersten Abgleich auf beiden noch da, das Foto auf dem iPhone ohne erneutes Laden zu sehen.
    - Ergebnis:
14. **Fehler als Liste zurück nach Linux**, mit Schritt, erwartetem und tatsächlichem Verhalten,
    und jede Korrektur am Swift-Code.

## Offene Punkte, die nur das Gerät beantwortet

- **Wann die Zeichen wechseln:** Die Liste liest sich nach jeder Runde neu (und beim Öffnen). Ein
  Zeichen kann also bis zum Ende der laufenden Runde „Wird hochgeladen“ zeigen.
- **Hintergrund:** Der Abgleich läuft nur im Vordergrund. Geht die App in den Hintergrund, hält die
  Runde beim nächsten Schritt an und setzt beim Zurückkommen fort (Schritt 9).
- **Eine Notiz, die anderswo gelöscht wurde, während sie hier bearbeitet wird:** „Sichern“ findet
  sie nicht mehr; der getippte Text geht dann ohne Meldung verloren. Selten; nicht abgefangen.
- **„Neue an Base senden (n)“** in der Liste zählt auch Touren, deren Track noch nicht geholt ist;
  ausgegraut ist nur „An Base senden“ in der geöffneten Tour. Was der Kern dann sendet, zeigt
  Schritt 11 mit einer frisch geholten Tour.
- **Leeren der Serveradresse meldet nicht ab** (aus Meilenstein 1): ohne Adresse läuft kein
  Abgleich; „Konto“ sollte dann „Keine Serveradresse eingestellt“ zeigen.
