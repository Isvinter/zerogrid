# Übergabe Nachrichten, Meilenstein 2 (Trail) an den Mac

Stand: 2026-12-12 · Branch `feature/messages-trail` (von `main`) · Plan
`docs/superpowers/plans/2026-12-12-nachrichten-meilenstein-2-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` · Mockup
`design/mockups/trail-messages.html`

Meilenstein 2 ist erst fertig, wenn Trail auf dem Mac gebaut ist, seine Tests laufen und die
Prüfliste unten am iPhone und im Simulator durch ist. Gemerged wird erst danach.

**Wichtig: Der Swift-Code von Trail wurde unter Linux geschrieben und nie gebaut.** Kein
Swift-Test lief in Xcode, keine Seite wurde je angesehen. Übersetzungsfehler sind zu erwarten:
beheben und jede Korrektur notieren (Datei, Zeile, was geändert wurde). **Der Rust-Kern und seine
Schnittstelle zu Swift haben sich geändert**, und die Swift-Anbindung dazu entsteht erst auf dem
Mac. Deshalb zuerst `apps/trail/scripts/build-core.sh`, danach `apps/trail/scripts/test.sh`.

In dieser Datei stehen absichtlich keine echten Adressen, Namen oder Schlüssel. `alex` steht für
dein eigenes Konto, `kim` für das Testkonto, `<server>` für den Rechner zu Hause (SSH),
`<adresse>` für die Adresse des Servers über das VPN (wie in Trail unter „Verbindungen → Server“,
z. B. `192.0.2.45:8770`).

## Vorbereitung

- **Das ist der erste Trail-Build seit Meilenstein 1 der Nachrichten.** Beim ersten Start hebt
  die App die Datenbank des iPhones auf **Schema 15** (nur neue Tabellen für Kontakte,
  Nachrichten und Lesestand; Meilenstein 1 hat es in Base eingeführt). **Ein älteres Trail kann
  sie danach nicht mehr öffnen.** Ein Zurück auf einen Build von vor diesem Branch geht also
  nicht.
- **Abgleich-Stufe 5** (aus Meilenstein 1): In der ersten Runde nach dem Update holt Trail einmal
  alles vom Server neu, Touren, Routen, Packlisten und jetzt auch die Nachrichten des Kontos. Die
  erste Runde kann deshalb etwas länger dauern.
- **Nur Trail und der Kern ändern sich.** Server, Base und Sky bleiben, wie sie auf `main` sind.
  Neu im Kern ist nur die Schnittstelle zu Swift (`crates/core-ffi/src/messages.rs`); Base nutzt
  dieselben Regeln, seine Tests und sein Selbsttest der Nachrichten liefen unter Linux grün.
- **Den Server prüfen, bevor du etwas am Gerät erwartest.** Am Mac, mit eingeschaltetem VPN:

  ```sh
  curl http://<adresse>/api/v1/status
  ```

  Die Antwort muss `"messages":true` enthalten. Ein älterer Server verteilt keine Nachrichten;
  dann bleibt die Auswahl unter „Neue Nachricht“ leer („An deinem Server ist noch kein weiteres
  Konto.“), und alles Geschriebene bleibt „Wartet auf den Server“. So war es in Meilenstein 1, bis
  der Server ausgerollt war.
- **Das zweite Gerät** (deine Entscheidung): Trail im **iOS-Simulator** auf dem Mac mit dem
  **Testkonto `kim`** gegen den echten Server, über das VPN des Macs. Auf dem **iPhone** dein
  eigenes Konto `alex`. **Base** daneben, ebenfalls mit `alex` (wie bisher). Kurz: Base läuft mit
  deinem eigenen Konto, demselben wie auf dem iPhone; nur der Simulator läuft mit dem Testkonto.
  Die Prüfungen laufen nur gegen den echten Server.
  - Das Testkonto gibt es seit Meilenstein 1. Fehlt es oder ist sein Code abgelaufen, auf
    `<server>` einen neuen Code holen (als Benutzer des Dienstes, sonst gehören neue Dateien in
    `data` root):

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite kim
    ```

    (Für ein neues Konto `user add kim --display Kim` statt `user invite kim`.) Antwortet ein
    solcher Befehl (auch `user disable`/`user enable` in Schritt 15) mit „database is locked“,
    ihn einfach noch einmal ausführen (einmal in einem Test auf dem Linux-Rechner gesehen; der
    Server ist in diesem Branch nicht geändert).
  - Im Simulator: Trail aus Xcode starten (Schema „ZeroGridTrail“, Ziel iPhone 17), **Einstellungen
    → Verbindungen → Server → „Adresse eingeben“** mit `<adresse>`, dann **Konto** → „Einladungscode
    eingeben“, im Abschnitt „Einladung“ den Code und zweimal ein Passwort, dann „Einlösen“ (oder
    mit Name und Passwort anmelden, wenn `kim` schon eines hat). Eine Region braucht der Simulator
    dafür nicht; die Karte darf leer sein.
  - **`apps/trail/scripts/test.sh` setzt die App im Simulator zurück** (viele Tests beginnen mit
    `-resetData`). Erst alle Tests laufen lassen, dann `kim` im Simulator anmelden. Läuft
    `test.sh` später noch einmal, danach prüfen, ob `kim` noch angemeldet ist.
- **Kein Testkonto auf dem iPhone.** Ein Kontowechsel dort würde die Touren des Kontos vom Gerät
  nehmen; alles mit `kim` (auch der Kontowechsel, Punkt 17) läuft im Simulator.
- Das Repository ist öffentlich: in Fehlerberichten und Bildschirmfotos keine echten Namen,
  Adressen oder Schlüssel; als Beispielnamen `alex` und `kim`.

## Was unter Linux geprüft wurde und was nicht

Die Linux-Prüfungen liefen in Wegwerf-Ordnern außerhalb des Repositorys. Sie gehören nicht zum
Branch und sind später nicht mehr da; hier steht, was dort lief.

**Geprüft (Linux):**

- **Der Kern:** `crates/core-ffi/src/messages.rs` mit 9 Tests über die Schnittstelle, je zwei
  Kerne an einem Testserver: eine Nachricht kommt an (erst `pending`, dann `sent`), Lesen nimmt
  den Zähler weg, „Bei mir löschen“ und „Unterhaltung leeren“ nur bei sich, eine abgelehnte
  Nachricht sagt `no_recipient` und geht nach dem Entsperren mit `messageRetry` durch, die
  Fehlercodes (`message_text`, `no_such_contact`, `not_signed_in`, neu `contact_id` und
  `message_id` für ungültige Kennungen), die Regel für gültigen Text, der neue Rückruf
  `onMessagesChanged`, eine Nachricht im Vordergrund ohne Runde (über die offen gehaltene
  Anfrage) und `UnsyncedInfo.messages`. Gesamtprüfung am Ende des Meilensteins: `cargo fmt --check`
  und `cargo clippy --workspace --all-targets -- -D warnings` ohne Befund; `cargo test --workspace
  --no-fail-fast` 2732 bestanden, 0 gescheitert, 4 übersprungen. Ein erster Lauf (ohne
  `--no-fail-fast`) brach nach 2597 bestandenen Tests an einem Test des Servers ab, den dieser
  Branch nicht berührt (`code_from_cli_works_over_http_while_serving`, „database is locked“);
  derselbe Test lief danach zehnmal einzeln grün. `node --test` der Oberfläche von Base 48 von 48;
  Bases Selbsttest `OUTDOOR_SELFTEST_MESSAGES` „ok“ mit allen Schritten. Nach der Nachbesserung
  (nur ein Kommentar in `messages.rs` und der Test `summary_carries_the_sync_state` in `sync.rs`,
  der jetzt auch auf das Ende der Runde wartet) liefen `cargo test -p core-ffi` dreimal grün,
  `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` ohne Befund; die
  ganze Workspace-Prüfung lief danach nicht noch einmal.
- **Gegen die echte Anbindung:** Aus diesem Branch wurde unter Linux die Swift-Anbindung
  (`outdoor_core.swift`) erzeugt. Darin stehen die Records `MessageContact`, `ChatInfo` und
  `MessageInfo`, die Methoden `messageContacts()`, `messageChats()`, `messageList(peer:)`,
  `messageSend(peer:text:)`, `messageMarkRead(peer:)`, `messageDelete(id:)`, `messageClear(peer:)`,
  `messageRetry(id:)`, `messageUnread()` von `CoreApp`, die freie Funktion
  `messageTextOk(text:)`, `onMessagesChanged()` in `CoreListener` und das Feld `messages` in
  `UnsyncedInfo`.
- **Die reinen Swift-Dateien und der Controller** (`Messages/MessageTexts.swift`,
  `Messages/MessagesController.swift`, `Messages/MessageFakes.swift`): mit Swift 6.4.2 im
  Sprachmodus Swift 5 gegen die echte Anbindung übersetzt und gegen die echte Linux-Bibliothek des
  Kerns gelinkt; die echten Testdateien `MessageTextsTests` (14 Fälle) und
  `MessagesControllerTests` (25) liefen mit XCTest von Linux, 39 von 39, ohne Warnungen, nach der
  Nachbesserung fünfmal hintereinander.
  `MessageTextsTests` lief auch mit den Zeitzonen UTC, New York und Kiritimati grün. Für beide
  Dateien gab es vor der Nachbesserung eine Probe, in der jede Regel einzeln verändert wurde und
  ein Test scheiterte (6 Regeln der Texte, 33 des Controllers). Die Regeln der Nachbesserung (das
  Rollen nur bei einer neuen letzten Nachricht, der Zähler `restored` für einen zurückgelegten
  Entwurf, die Nachrichten eines geschlossenen Gesprächs nur für seine eigene Seite, `name(of:)`
  und `canWrite(to:)`, der Hinweis geht, sobald sein Gespräch gelesen ist) wurden zuerst als Tests
  geschrieben und scheiterten, bevor es sie im Code gab; eine Probe Regel für Regel lief für sie
  nicht.
  **Ersatz:** `Combine` (`ObservableObject`, `@Published`) war nur eine leere Attrappe; ob SwiftUI
  bei Änderungen neu zeichnet, ist damit nicht geprüft. `describe(_:)` aus `Core/CoreHost.swift`
  war eine Kopie. Im Test ist der Kern durch eingespeiste Funktionen ersetzt; die Zuordnung zu den
  echten Methoden (`MessageCalls(core:)`) ist übersetzt, aber nie aufgerufen. Die Daten rechnet
  `DateFormatter` mit festen Mustern (`dd.MM.yyyy`, `HH:mm`) unter Linux' Foundation, nicht unter
  Apples.
- **Herausgelöste reine Teile** der Verdrahtung, gegen die echte Anbindung übersetzt und mit einem
  kurzen Test gelaufen (5 von 5): `SheetStep` bis `SheetLayout` aus
  `Sheet/SheetModel.swift` (mit `MapChrome.messages`), `SyncTexts` aus `Sync/SyncController.swift`
  („1 Nachricht“, „3 Nachrichten“ in der Rückfrage beim Abmelden), die Klasse `Listener` aus
  `Core/CoreHost.swift` (sie erfüllt das echte `CoreListener`, auch mit `onMessagesChanged()`, und
  meldet vom Hintergrund-Thread), `NumberedMessage`/`NumberedDay` aus `Messages/ChatPage.swift`,
  dazu `testChrome` und `testChromeMessages` aus `SheetLayoutTests.swift` wörtlich. Das zeigt, dass
  diese Zeilen zur Anbindung passen; die Dateien selbst sind nicht übersetzt.
- **Die Schreibweise** jeder Swift-Datei von Trail (162 Dateien: 103 App, 39 Unit-Tests, 20
  UI-Tests) mit `swiftc -parse`. Er findet Syntaxfehler, aber keine Typfehler und keine falschen
  Namen aus SwiftUI, Combine oder XCTest.
- **Die Kennungen** (`accessibilityIdentifier`): Jede Kennung, die `MessagesUITests` sucht, und jede
  Kennung des Plans kommt in der App vor (per Skript im Code geprüft, ohne dass ein Test lief).
- **Durchsicht statt Übersetzen:** Die SwiftUI-Dateien wurden Zeile für Zeile gegen die echten
  Definitionen gelesen (Controller, `MessageTexts`, Anbindung, Bausteine aus `Design/`,
  Reihenfolge der Argumente jeder Ansicht). Das ist keine Übersetzung.

**Nie typgeprüft** (nur `swiftc -parse` und Durchsicht):

- Die Seiten: `Messages/MessagesEntry.swift` (Knopf, Zähler, Hinweis, `MessagesPresenter`),
  `Messages/MessagesPages.swift` (Liste, Auswahl eines Kontakts), `Messages/ChatPage.swift` (bis auf
  `NumberedDay`).
- Die geänderte Verdrahtung: `ZeroGridTrailApp.swift`, `AppStart.swift`, `Map/MapScreen.swift`,
  `Map/MapChrome.swift`, `Sheet/TrailSheet.swift`, `Sheet/SheetModel.swift` (die Klasse
  `SheetModel` mit `messagesShown`), `Core/CoreHost.swift` (die Klasse `CoreHost` mit
  `messagesChanges`) und `Sync/SyncController.swift` (die Klasse mit dem neuen Parameter
  `messages:` und `onMessagesChanged`).
- Die Tests: `ZeroGridTrailUITests/MessagesUITests.swift` und in `SheetLayoutTests.swift` alles
  außer den zwei Fällen oben (die drei `MapChrome(…)` mit dem neuen Argument `messages:`).

**Nicht geprüft, nur am Mac, im Simulator und auf dem iPhone möglich:**

- **Alles, was für iOS gebaut wird:** gebaut wurde nichts. Kein XCTest in Xcode und keiner der
  drei UI-Tests lief. Die Tests sind geschrieben, aber unter Xcode nie gelaufen.
- **Alles Sichtbare:** die Seiten, hell und dunkel, die Tastatur über dem Feld, das Rollen im
  Gespräch, der Hinweis über der Karte und im Blatt, der Knopf neben der Reihe der Medien.
- **Das Zusammenspiel mit dem echten Kern, dem Abgleich und dem Server** auf Gerät und Simulator:
  Ankunft in etwa einer Sekunde, Lesestand zwischen iPhone und Base, gesperrtes Konto, Flugmodus.

## Was neu ist

- **Der Einstieg** (`Messages/MessagesEntry.swift`, deine Wahl am Mockup, Vorschlag A): ein runder
  Knopf mit Sprechblase rechts über der Karte, über Kamera und Standort-Knopf, 48 pt wie die
  Kamera. Oben rechts daran die Zahl der ungelesenen Nachrichten (ab 100 „99+“). Er steht, wo der
  Standort-Knopf steht: Blatt unten und halb, auch bei offener Suche und während einer
  Aufzeichnung; ganz hochgezogen nicht. Kein sechster Reiter.
- **Die Seiten** öffnen sich als eigene Seite über dem Blatt (wie Statistik und Packliste):
  - **„Nachrichten“** (`Messages/MessagesPages.swift`): je Gespräch der runde Anfangsbuchstabe,
    Name, Vorschau (erste Zeile, nach 60 Zeichen „…“, eigene mit „Du: “), Zeit (heute die Uhrzeit,
    sonst „Gestern“ oder das Datum) und die Zahl der ungelesenen; neueste zuerst, wie der Kern sie
    ordnet. Links oben „Neue Nachricht“, rechts „Fertig“. Herunterziehen liest neu.
  - **„An wen möchtest du schreiben?“**: die Konten des Servers, mit denen es noch kein Gespräch
    gibt. Leer: „An deinem Server ist noch kein weiteres Konto.“ bzw. „Mit allen Konten an deinem
    Server hast du schon ein Gespräch.“ Die Wahl öffnet das leere Gespräch.
  - **Das Gespräch** (`Messages/ChatPage.swift`): die Nachrichten nach Tagen („Heute“, „Gestern“,
    Datum), eigene rechts in der Akzentfarbe, fremde links, darunter klein die Uhrzeit. Eine
    wartende zeigt eine kleine Uhr und „Wartet auf den Server“, eine abgelehnte ist hell mit rot
    gestricheltem Rand und „Nicht gesendet“ bzw. „Nicht gesendet – Empfänger nicht erreichbar“, mit
    „Erneut versuchen“ und „Löschen“ (ohne Rückfrage). Langes Drücken auf eine Blase: „Bei mir
    löschen“ (mit Rückfrage). „⋯“ oben rechts: „Unterhaltung leeren“ (mit Rückfrage), danach
    zurück in der Liste. Unten das Feld „Nachricht …“ (1 bis 5 Zeilen, **die Eingabetaste macht
    einen Zeilenumbruch**, gesendet wird nur mit „Senden“; „Senden“ ist gesperrt, solange der Kern
    den Text nicht nähme: leer, nur Leerzeichen oder über 4000 Zeichen). Ist das andere Konto nicht
    mehr am Server, steht statt des Felds „Dieses Konto gibt es am Server nicht mehr.“ Beim Öffnen
    steht das Ende im Bild; neue Nachrichten holen das Ende nur ins Bild, wenn man schon am Ende
    war oder die letzte Nachricht die eigene ist. Löschen und der Wechsel von wartend zu gesendet
    lassen die Stelle, wie sie ist. Ziehen an der Liste nimmt die Tastatur weg. Beim Zurückgehen
    zeigt das Gespräch Namen und Nachrichten, bis es aus dem Bild ist.
  - **Abgemeldet** (und bei einem Konto, dessen Zugang weg ist, „getrennt“): „Melde dich an einem
    Server an, um Nachrichten zu schreiben.“ und „Zum Konto“, das die Seite schließt und
    **Einstellungen → Konto** öffnet.
- **Der Hinweis** „Kim: Bin am Parkplatz“: Kommt bei offener App eine fremde Nachricht an, steht er
  8 Sekunden (oder bis sein Gespräch gelesen ist, auch auf einem anderen Gerät) unter der Suche
  über der Karte, bei ganz hochgezogenem Blatt oben im Blatt. Antippen
  öffnet das Gespräch. Kein Hinweis beim ersten Lesen nach dem Start oder einem Kontowechsel, keiner
  für die eigene Nachricht von einem anderen eigenen Gerät, keiner für das Gespräch, das gerade
  sichtbar offen ist. Kein Ton und keine Systembenachrichtigung in Trail (die kommt mit dem
  Weckruf, Meilenstein 5).
- **Gelesen** ist ein Gespräch, solange es offen, die Seite vorn und die App aktiv ist. Steht die
  App im Hintergrund oder liegt etwas anderes davor, bleibt Neues ungelesen; beim Zurückkommen
  rückt der Lesestand nach.
- **Entwürfe** bleiben je Gespräch, solange die App läuft; ein Kontowechsel verwirft sie. Scheitert
  das Senden, steht der Text wieder im Feld (wenn dort nicht schon Neues getippt ist), und oben
  steht der Grund.
- **Konto:** Nach einem Kontowechsel schließen die Seiten; nichts vom alten Konto ist zu sehen,
  auch kein Entwurf und kein Hinweis. Die Rückfrage beim Abmelden nennt auch Nachrichten, die noch
  nicht am Server sind („1 Nachricht“, „n Nachrichten“).
- **Alles rechnet der Kern:** Reihenfolge, Zustand einer Nachricht, ungelesen, ob ein Text gültig
  ist. Swift zeigt nur die letzte Antwort und liest nach jedem Schreibschritt neu.
- **An der Schnittstelle zu Swift** (`crates/core-ffi/src/messages.rs`): drei Records und neun
  Methoden `message…`, die freie Funktion `messageTextOk`. `CoreListener` hat die neue
  Pflicht-Methode **`onMessagesChanged()`**, `UnsyncedInfo` das neue Feld **`messages`**.
  Ungültige Kennungen aus Swift geben die neuen Fehlercodes `contact_id` bzw. `message_id`.
- **Für die UI-Tests** der Startschalter `-messageFakes` (nur mit `-selftest`, nur im
  Debug-Build): die Nachrichten kommen aus einem Ersatz im Arbeitsspeicher, angemeldet, mit den
  Kontakten Kim und Sam und einem Gespräch mit Kim (vier Nachrichten, die dritte nicht gesendet,
  die letzte ungelesen).
- **Neue Testdateien:** `ZeroGridTrailTests/MessageTextsTests.swift` (14 Fälle),
  `MessagesControllerTests.swift` (25), in `SheetLayoutTests.swift` der Fall `testChromeMessages`;
  `ZeroGridTrailUITests/MessagesUITests.swift` (`testSignedOutLeadsToTheAccount`,
  `testAConversation`, `testANewConversation`).

**Entscheidungen auf dem Weg, die du kennen solltest:**

- Die Vorschau schneidet nach 60 ganzen Zeichen (ein Emoji bleibt ganz); Base schneidet nach
  Unicode-Codepunkten. Die Auswahl „Neue Nachricht“ zeigt die Konten in der Reihenfolge des Kerns;
  Base sortiert sie nach Namen.
- Unter jeder gesendeten Nachricht steht die Uhrzeit (im Mockup nur unter manchen).
- Die Blasen haben ringsum dieselbe Rundung (eine einseitig andere Ecke bräuchte iOS 17).
- Der Hinweis erscheint auch, während die Seiten ein anderes Gespräch zeigen oder die App gerade
  nicht aktiv ist; ausgenommen ist nur das sichtbar offene Gespräch.
- Ein Konto mit Konto-Eintrag, aber ohne Zugang („getrennt“) zeigt in den Nachrichten denselben
  Text wie abgemeldet: Der Weg zurück ist, sich wieder anzumelden.
- Die Seiten schließen, wenn man sie mit „Fertig“ oder nach unten zieht; beim nächsten Öffnen
  beginnen sie in der Liste. Ein angetippter Hinweis öffnet das Gespräch direkt, „‹ Nachrichten“
  führt in die Liste.

**Bekannt und hingenommen (aus der Durchsicht, am Mac im Blick behalten):**

1. **Die Zeile eines Gesprächs ist kein `Button`**, sondern ein Element mit `.isButton` und
   `onTapGesture` (`ChatRow` in `MessagesPages.swift`), damit die Zahl `messages-chat-badge-N` für
   die Tests ein eigenes Element bleibt. VoiceOver kann die Zeile darum nicht als Ganzes
   auslösen, und ein Tipp eines UI-Tests könnte sie verfehlen (siehe unten).
2. **Der Hinweis** füllt die Breite (bis 480 pt) und darf zwei Zeilen haben; `Notice` ist so breit
   wie sein Text, der Plan sprach von einer Zeile.
3. **Die Seiten** ziehen ihren Pfad aus dem offenen Gespräch des Controllers (`NavigationStack` mit
   einem berechneten `Binding`, siehe unten).
4. Der Hinweis über der Karte liegt hinter den offenen Nachrichtenseiten (verdeckt, harmlos; er
   geht nach 8 Sekunden, wenn sein Gespräch geöffnet wird oder wenn es nichts Ungelesenes mehr
   hat).

## Schritte auf dem Mac

1. **Branch holen.** `git fetch`, `git checkout feature/messages-trail`.
2. **Den Kern bauen:** `apps/trail/scripts/build-core.sh`. Das erzeugt das XCFramework und die
   Swift-Anbindung (`apps/trail/Generated/`) neu; **ohne diesen Schritt passt nichts zusammen**
   (`onMessagesChanged()`, `UnsyncedInfo.messages`). Fehlen danach die Typen `MessageContact`,
   `ChatInfo`, `MessageInfo` oder die Methoden `messageChats()`, `messageSend(peer:text:)` dort, ist
   das der erste Fehler, den es zu melden gilt.
3. **Projekt erzeugen:** `(cd apps/trail && xcodegen generate)`. Neue Swift-Dateien (der Ordner
   `Messages/`) müssen nirgends eingetragen werden.
4. **Bauen und testen,** in dieser Reihenfolge, damit ein Fehler klein bleibt:
   1. `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/MessageTextsTests`
   2. `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests/MessagesControllerTests`
   3. `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/MessagesUITests`
   4. `apps/trail/scripts/test.sh` (alles; die übrigen Tests sollen grün bleiben, auch
      `SheetLayoutTests` mit `testChromeMessages`).

   Schon der erste Schritt baut die ganze App; die Übersetzungsfehler (siehe unten) kommen also
   dort. Erst sie beheben, dann weiter.
5. **Als Update auf das iPhone installieren,** über die vorhandene App (nicht vorher löschen).
6. **`kim` im Simulator anmelden** (siehe Vorbereitung), erst nach den Tests.

## Worauf der erste Build am ehesten stößt

Wo etwas anderes nötig ist, steht in Klammern, was zu versuchen ist. Texte und Controller sind
gegen die echte Anbindung übersetzt (siehe oben); die ersten Fehler sind in den nie typgeprüften
SwiftUI-Dateien und der Verdrahtung zu erwarten.

- **`ChatThread` in `ChatPage.swift`: `ScrollViewReader` mit `onChange`.**
  `.onChange(of: messages.messages(of: peer)) { list in … }` braucht, dass `[MessageInfo]`
  `Equatable` ist (in der unter Linux erzeugten Anbindung steht
  `public struct MessageInfo: Equatable, Hashable`; `build-core.sh` sollte dasselbe erzeugen).
  Darin merkt sich `@State lastId` die Kennung der letzten Nachricht, und `proxy.scrollTo` läuft in
  `DispatchQueue.main.async { … }`, damit die neuen Zeilen schon liegen. Neuere SDKs warnen vor der
  Form `onChange(of:) { neu in }` mit einem Argument (seit iOS 17 veraltet); das Projekt zielt auf
  iOS 16.4, eine Warnung ist hier kein Fehler. Bleibt das Rollen trotzdem kurz vor dem Ende stehen,
  bitte notieren.
- **`TextField(MessageTexts.placeholder, text: $text, axis: .vertical)` mit `.lineLimit(1...5)`**
  in `ChatComposer` (ab iOS 16). Für die UI-Tests kann das Feld ein `textView` statt eines
  `textField` sein; `messageInput` sucht darum über `descendants(matching: .any)`.
- **Das Blatt über dem Blatt:** `MessagesPresenter` (in `MessagesEntry.swift`), angehängt an
  `TrailSheet`: `.sheet(isPresented: $sheet.messagesShown, onDismiss: dismissed)` über dem Blatt,
  das selbst ein `.sheet` der Karte ist, wie `PackPresenter` und die Statistik. Öffnet sich die
  Seite nicht oder schließt sich das Blatt darunter, ist das die erste Stelle. „Zum Konto“ ruft
  `sheet.openSettings(.account)` erst in `onDismiss`; öffnet sich danach nicht „Konto“, weil das
  Blatt noch in Bewegung ist, den Aufruf in `DispatchQueue.main.async { … }` legen.
- **`contextMenu` mit Rückfrage:** Langes Drücken auf eine Blase setzt `deleting`, und
  `.confirmationDialog(…, isPresented: Binding(get:set:), presenting: deleting)` fragt. Erscheint
  die Rückfrage nicht oder sofort wieder weg, kann das Kontextmenü noch schließen, während der Dialog
  aufgeht (dann `deleting` mit `DispatchQueue.main.async` setzen). Ebenso „⋯“ → „Unterhaltung
  leeren“ (`Menu` → `askingClear = true` → `confirmationDialog`).
- **`NavigationStack(path:)` mit einem berechneten `Binding`** in `MessagesPages`: Der Pfad ist
  `[.chat(peer)]`, solange ein Gespräch offen ist, sonst `[.pick]` oder leer. Vielleicht meldet
  SwiftUI „NavigationAuthority bound path tried to update multiple times per frame“, oder der
  Wechsel von der Auswahl ins neue Gespräch ruckelt. (Dann `@State var path: [MessagesRoute]`
  halten, mit `.onChange(of: messages.openPeer)` und `picking` nachziehen und beim Zurückgehen aus
  `.onChange(of: path)` `closeChat()` rufen.)
- **Große Körper:** `ChatRow.body` (mehrere `? :` für Schrift und Farbe) und `MessageBubble.below`
  können „unable to type-check this expression in reasonable time“ auslösen. (Dann Teile in kleine
  eigene Ansichten ziehen.)
- **`send: send`** in `ChatPage` übergibt eine Methode der Ansicht als Abschluss. Beschwert sich
  Swift über die Isolation, `send: { send() }` schreiben.
- **`Core/CoreHost.swift`:** `onMessagesChanged()` im `Listener` und der neue
  `PassthroughSubject<Void, Never>`; in `Sync/SyncController.swift` der neue Parameter `messages:` und
  `onMessagesChanged`. Gewöhnliches Combine, aber unter Linux nur mit Attrappe.
- **`MessagesController`** (`@MainActor`, `ObservableObject`) wechselt mit `DispatchQueue.main.async`
  von seiner Warteschlange zurück und entfernt den Hinweis mit `DispatchQueue.main.asyncAfter`, wie
  `PackController`. `static var hintSeconds` ist ein veränderlicher statischer Wert in einer
  `@MainActor`-Klasse (die Tests setzen ihn kürzer). Meldet Swift etwas zu `Sendable` oder
  Main-Actor, im Controller notieren und nur so viel ändern, wie nötig ist (die Sprachstufe des
  Projekts ist Swift 5).

## Beim ersten Lauf der UI-Tests im Blick behalten

- **Die Zeile `messages-chat-1`** ist kein `Button` (siehe „Bekannt“ Punkt 1). Der Test sucht sie
  über `descendants(matching: .any)` und tippt `row.tap()`. Findet XCUI sie nicht oder kommt der
  Tipp nicht an, die Zeile zu einem `Button` machen und die Zahl über `accessibilityValue` der
  Zeile lesen; dann muss auch der Test statt `messages-chat-badge-N` den Wert der Zeile prüfen.
- **Die Blase `message-N` unter dem `contextMenu`:** Der Test erwartet `label == "Bin am Parkplatz"`
  bzw. `"Hallo"` und `value == "failed"` an `message-3`. Landen Kennung, Text oder Wert an einer
  Hülle, `.accessibilityIdentifier`/`.accessibilityValue` vor das `.contextMenu` setzen oder
  `.accessibilityElement(children: .combine)` ergänzen.
- **Der Menüpunkt `messages-clear`** in `Menu`: Unter iOS 16 erscheint die Kennung eines
  Menü-Buttons manchmal nicht. Der Test hat dafür keinen Ausweg; scheitert er dort,
  `app.buttons["Unterhaltung leeren"]` suchen. Die Rückfrage `messages-clear-confirm` nimmt schon
  `.firstMatch` (iOS 27 legt die Schaltfläche doppelt an, wie bei den Packlisten).
- **Zurück:** `messagesBack()` tippt `navigationBars.buttons["Nachrichten"]` (der Zurück-Knopf
  trägt den Titel der Liste). Heißt er anders, den Helfer anpassen, nicht die App.
- **Senden:** Nach „Hallo“ und „Senden“ erwartet der Test `message-5` mit „Hallo“, das Feld leer und
  „Senden“ gesperrt. Der Ersatz `-messageFakes` zeigt eine neue Nachricht beim ersten Lesen als
  wartend und erst beim nächsten als gesendet; der Test prüft den Zustand absichtlich nicht.
- Die Tests verlassen sich nicht auf „Heute“/„Gestern“ (die Zeiten des Ersatzes folgen der Uhr;
  in den ersten sechs Minuten nach Mitternacht stimmen die Tage nicht, die Tests aber schon).
- Eine Prüfung `XCTAssertFalse(… .exists)` kann auch dann bestehen, wenn das Element nur außerhalb
  des Bilds liegt; sie belegt allein nicht viel.

## Prüfliste am Gerät

Aufbau: **iPhone** mit Trail und `alex`, **Simulator** mit Trail und `kim`, **Base** mit `alex`.
Vorher `"messages":true` geprüft (Vorbereitung). Nach jedem Schritt das Ergebnis eintragen
(bestanden / nicht bestanden / nicht geprüft und was zu sehen war), in
`docs/superpowers/plans/2026-12-12-ergebnis-nachrichten-trail-mac.md` (Muster:
`2026-12-11-ergebnis-packlisten-trail-mac.md`).

1. **Update und Schema.** Trail über die vorhandene App spielen; sie startet, Konto, Regionen,
   Routen, Touren und Packlisten sind noch da. (Danach kann keine ältere Trail-Version die
   Datenbank mehr öffnen.) Rechts über der Karte steht der neue runde Knopf mit Sprechblase, über
   Kamera und Standort-Knopf.
   - Ergebnis:
2. **Erste Runde.** Nach der ersten Runde des Abgleichs (in **Einstellungen → Konto** „✓ abgeglichen
   …“) zeigt der Knopf → „Nachrichten“ die Gespräche, die `alex` in Base hat, mit denselben
   Nachrichten, in derselben Reihenfolge und mit denselben ungelesenen wie in Base.
   - Ergebnis:
3. **Text hin und zurück, bei offener App.** Ohne „Jetzt abgleichen“:
   (a) iPhone → `kim`: im Gespräch mit Kim „Hallo“ tippen, „Senden“. Die Nachricht ist kurz
   „Wartet auf den Server“, dann gesendet; im Simulator kommt sie in etwa einer Sekunde an, und in
   Base (`alex`) steht sie als eigene im selben Gespräch.
   (b) Simulator → iPhone: `kim` antwortet; auf dem iPhone ist sie in etwa einer Sekunde da.
   (c) Base → Simulator: in Base an Kim schreiben (Enter); der Simulator hat sie in etwa einer
   Sekunde, das iPhone zeigt sie als eigene.
   (d) Simulator → Base: `kim` antwortet; Base hat sie in etwa einer Sekunde.
   Wie lange es jeweils ungefähr dauerte, notieren.
   - Ergebnis:
4. **Zähler.** Die Nachrichtenseite auf dem iPhone geschlossen, `kim` schreibt zweimal: Am Knopf
   über der Karte steht „2“, in der Liste am Gespräch „2“, die Zeit in der Akzentfarbe. Gespräch
   öffnen: Zahl weg, auch am Knopf.
   - Ergebnis:
5. **Lesestand wandert.** (a) `kim` schreibt; Base (`alex`) zeigt „1“ am Knopf „Nachr.“. Auf dem
   iPhone das Gespräch öffnen: In Base geht die Zahl nach kurzer Zeit weg, ohne dass dort etwas
   getippt wurde. (b) Umgekehrt: `kim` schreibt, das iPhone zeigt die Zahl; in Base das Gespräch
   öffnen: Auf dem iPhone geht die Zahl am Knopf und in der Liste weg.
   - Ergebnis:
6. **Hinweis.** Auf dem iPhone die Seiten geschlossen, Blatt unten: `kim` schreibt „Bin am
   Parkplatz“ → unter der Suche steht etwa acht Sekunden lang „Kim: Bin am Parkplatz“; Antippen
   öffnet das Gespräch. Noch einmal mit ganz hochgezogenem Blatt: Der Hinweis steht oben im Blatt
   und öffnet beim Antippen ebenso das Gespräch. Eine lange Nachricht (mehrere Zeilen) zeigt im
   Hinweis nur die erste Zeile, abgeschnitten mit „…“.
   - Ergebnis:
7. **Kein Hinweis für das offene Gespräch.** Das Gespräch mit Kim offen und im Bild: `kim`
   schreibt → die Nachricht erscheint unten im Gespräch, aber kein Hinweis, und der Zähler am Knopf
   bleibt leer. Eine eigene Nachricht aus Base (`alex`) bringt auf dem iPhone ebenfalls keinen
   Hinweis.
   - Ergebnis:
8. **App im Hintergrund oder gesperrt.** Auf dem iPhone das Gespräch mit Kim offen lassen, dann
   (a) zum Home-Bildschirm wechseln, (b) in einem zweiten Versuch das iPhone sperren. `kim`
   schreibt. Base (`alex`) zeigt „1“ am Knopf und behält es, solange das iPhone im Hintergrund
   bzw. gesperrt ist. Trail wieder öffnen: Die Nachricht steht im Gespräch, und kurz danach ist
   die „1“ in Base weg.
   - Ergebnis:
9. **Ohne Netz.** Auf dem iPhone Flugmodus an, im Gespräch mit Kim „Offline geschrieben“ senden:
   Die Nachricht bleibt mit Uhr und „Wartet auf den Server“ stehen, kein Fehler. Währenddessen
   schreibt `kim` etwas. Flugmodus aus (WLAN bzw. VPN wieder da): Die Nachricht wird gesendet
   (Uhr weg, Uhrzeit darunter). Im Simulator steht sie **unten**, nach Kims Nachricht (die
   Reihenfolge folgt der Uhr des Servers), und ist dort ungelesen (Zahl am Knopf, wenn das Gespräch
   nicht offen ist).
   - Ergebnis:
10. **Tastatur und lange Nachrichten.** Im Gespräch ins Feld tippen: Die Tastatur verdeckt das Feld
    und „Senden“ nicht. Die Eingabetaste macht eine neue Zeile und sendet nicht; das Feld wächst
    bis fünf Zeilen und rollt dann in sich. Eine lange Nachricht mit vielen Zeilen und Emoji
    senden: Sie steht vollständig in der Blase, Emoji ganz, `**fett**` und `https://…` wörtlich.
    Ziehen an den Nachrichten nimmt die Tastatur weg. Ein Feld mit nur Leerzeichen lässt „Senden“
    gesperrt.
    - Ergebnis:
11. **Hochgescrollt bleibt die Stelle.** Ein Gespräch mit vielen Nachrichten weit hochrollen;
    `kim` schreibt: Die Stelle bleibt, nichts springt. Ans Ende rollen; `kim` schreibt: Die neue
    Nachricht kommt ins Bild. Eine eigene Nachricht senden: Das Ende kommt ins Bild. Danach (die
    letzte Nachricht ist die eigene) wieder weit hochrollen und dort eine ältere Nachricht „Bei mir
    löschen“: Die Stelle bleibt, nichts springt ans Ende. Bleibt das Rollen ans Ende kurz davor
    stehen, bitte notieren.
    - Ergebnis:
12. **Löschen nur bei sich.** Langes Drücken auf eine Nachricht → „Bei mir löschen“ → Rückfrage →
    weg auf dem iPhone und in Base (`alex`), im Simulator (`kim`) noch da. „⋯“ → „Unterhaltung
    leeren“ → Rückfrage → zurück in der Liste, das Gespräch ist weg (auch in Base); im Simulator
    hat `kim` alles noch. Schreibt `kim` wieder, steht das Gespräch neu in der Liste.
    - Ergebnis:
13. **Abmelden nennt wartende Nachrichten.** Flugmodus an, eine Nachricht senden (wartet), dann
    **Einstellungen → Konto → Abmelden**: Die Rückfrage nennt die Nachricht („Noch nicht am Server:
    1 Nachricht. Das geht dabei verloren.“, ggf. mit anderen Einträgen davor).
    **Abbrechen** (nicht abmelden), Flugmodus aus; die Nachricht geht hinaus.
    - Ergebnis:
14. **Systembenachrichtigung von Base** (aus Meilenstein 1 verschoben). Base minimieren (einmal
    auch nur ein anderes Fenster nach vorn holen). Im Simulator schreibt `kim` an Alex: Es erscheint
    eine Meldung von Base mit „Kim“ und dem Anfang des Texts. Notieren, ob ein Klick darauf Base nach
    vorn holt. Erscheint keine Meldung, notieren, ob Base minimiert oder nur im Hintergrund war.
    (Eine Nachricht vom iPhone bringt keine Meldung: sie ist die eigene von `alex`.)
    - Ergebnis:
15. **Gesperrtes Konto** (aus Meilenstein 1 verschoben). Auf `<server>`:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user disable kim
    ```

    (a) Vom iPhone an Kim schreiben → unter der Nachricht „Nicht gesendet – Empfänger nicht
    erreichbar“ mit „Erneut versuchen“ und „Löschen“, auch im schon bestehenden Gespräch.
    (b) Im Simulator (`kim`): **Einstellungen → Konto** zeigt nach der nächsten Runde (sonst „Jetzt
    abgleichen“ tippen) „Dieses Konto ist gesperrt.“; eine Nachricht, die `kim` jetzt schreibt,
    bleibt „Wartet auf den Server“ und kommt beim iPhone nicht an.
    (c) Noch gesperrt, auf dem iPhone: Trail liest die Kontakte des Kontos höchstens alle 10 Minuten
    neu, in der ersten Runde nach einem Start der App sofort, und nach einer Nachricht von
    jemandem, den das Gerät nicht kennt, in der Runde danach. Darum Trail auf dem iPhone ganz
    schließen und wieder öffnen (oder 10 Minuten warten und „Jetzt abgleichen“ tippen). Nach der
    ersten Runde ist das Gespräch mit Kim weiter lesbar, mit allen Nachrichten, aber statt des
    Felds steht „Dieses Konto gibt es am Server nicht mehr.“ Die nicht gesendete Nachricht aus (a)
    behält „Erneut versuchen“ und „Löschen“.
    (d) Entsperren:

    ```sh
    sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user enable kim
    ```

    Auf dem iPhone „Erneut versuchen“ → gesendet, und `kim` bekommt sie. Im Simulator „Jetzt
    abgleichen“ (nach „gesperrt“ wartet der Abgleich, bis man ihn anstößt): Die wartende Nachricht
    von `kim` geht hinaus und kommt beim iPhone an. Das Feld im Gespräch mit Kim kommt auf dem
    iPhone erst zurück, wenn die Kontakte wieder gelesen sind (wie in (c): Trail neu starten oder
    bis zu 10 Minuten).
    - Ergebnis:
16. **Keine Auswahl mehr.** Im Simulator (`kim`) „Neue Nachricht“: Hat `kim` mit jedem Konto am
    Server schon ein Gespräch (bei nur `alex` und `kim` am Server ist das seit Schritt 3 so), steht
    statt der Konten „Mit allen Konten an deinem Server hast du schon ein Gespräch.“ Gibt es am
    Server weitere Konten, den Schritt als nicht geprüft notieren (dafür keine Gespräche mit echten
    Konten beginnen).
    - Ergebnis:
17. **Kontowechsel im Simulator** (nur mit `kim`). Im Gespräch einen Entwurf tippen, nicht senden,
    die Seiten schließen. **Einstellungen → Konto → Abmelden**. Der Knopf über der Karte hat keine
    Zahl mehr; „Nachrichten“ zeigt „Melde dich an einem Server an, um Nachrichten zu schreiben.“
    mit „Zum Konto“, das die Seite schließt und „Konto“ öffnet. Nichts von `kim` ist zu sehen, auch
    nicht kurz. Wieder als `kim` anmelden: Die Gespräche kommen zurück, der Entwurf ist weg.
    - Ergebnis:
18. **Hell und dunkel.** In beiden Darstellungen (Einstellungen → Kartendarstellung) sind lesbar:
    Knopf mit Zahl, Hinweis, Liste, Auswahl, Gespräch mit eigenen, fremden, wartenden und nicht
    gesendeten Nachrichten, Feld und „Senden“ (gesperrt und frei). Querformat wird nicht verlangt.
    - Ergebnis:
19. **Kleines iPhone**, wenn zur Hand (sonst im Simulator ein iPhone SE, falls installiert): Der
    Knopf steht neben den anderen, „Neue Nachricht“ und „Fertig“ passen in die Leiste, Feld und
    „Senden“ passen nebeneinander.
    - Ergebnis:
20. **Während einer Aufzeichnung.** Auf dem iPhone eine Aufzeichnung starten: Rechts stehen der
    Knopf der Nachrichten oben und darunter die Reihe **Foto · Sprachnotiz · Text**. Eine
    Sprachnotiz beginnen: Ihr Knopf („Stopp“) bleibt erreichbar, der Knopf der Nachrichten liegt
    nicht darüber. Während der Aufzeichnung die Nachrichten öffnen, schreiben, schließen: Die
    Aufzeichnung läuft weiter. Danach verwerfen oder speichern, wie du magst.
    - Ergebnis:

## Was bei einem Fehler zurückmelden

- **Beim Bauen:** die Meldung des Übersetzers mit Datei und Zeile, und was du geändert hast,
  damit es baut (oder dass du nicht weiterkamst).
- **Bei einem Test:** den Namen des Tests, die Zeile der gescheiterten Prüfung und ihre Meldung;
  bei UI-Tests, wenn möglich, das Bild aus dem Testbericht von Xcode (darauf keine echten Namen
  oder Adressen).
- **Am Gerät:** den Schritt der Prüfliste, welches Gerät (iPhone, Simulator, Base), was zu sehen
  war und was erwartet war, mit Uhrzeit; ein Bildschirmfoto hilft (ohne echte Namen oder Adressen;
  Beispielnamen `alex` und `kim`). Die Nachrichten selbst nicht weitergeben.
- **Bei Ankunft und Lesestand:** wer was zuletzt geschrieben oder geöffnet hat, ob die App vorn
  war, ob das Netz bzw. VPN da war, und was **Einstellungen → Konto** zum Abgleich sagte.

## Danach

Funde und Korrekturen in `docs/superpowers/plans/2026-12-12-ergebnis-nachrichten-trail-mac.md`
schreiben (Muster: `2026-12-11-ergebnis-packlisten-trail-mac.md`), committen und pushen. Gemerged
wird auf dem Linux-Rechner, nachdem die Prüfliste durch ist.
